//! VoiceBuddy Cloud configuration, capture sessions and failed dictations on macOS.
mod capture;
mod failed;
mod store;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use voice_buddy::{Config, Options};

use super::backend::{
    DictationBackend, FailedAction, FailedDictation, FailureReason, FoundConfig, Setup,
    VoiceBuddyPreferences,
};
use crate::app_settings::AppSettings;

// macOS's dictation jobs test their recovery with it.
#[cfg(all(test, target_os = "macos"))]
pub(crate) use capture::retry_once;
pub(crate) use capture::{Capture, Pending};
pub(crate) use failed::{Retry, RetryClip};
pub(crate) fn failure_reason(failure: &voice_buddy::Failure) -> FailureReason {
    reason(failure)
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|error| error.into_inner())
}

fn store() -> &'static Mutex<store::Store> {
    static STORE: OnceLock<Mutex<store::Store>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(store::Store::load(store_path())))
}

// Serializes durable changes without holding the cache lock the audio owner
// reads. A slow fsync must never stall microphone capture.
static STORE_WRITES: Mutex<()> = Mutex::new(());

#[cfg(test)]
fn store_path() -> std::path::PathBuf {
    // Caller tests never read imported credentials, even if their shell has
    // HEX_APPLICATION_SUPPORT_DIR set. Tests install synthetic stores explicitly.
    std::env::temp_dir()
        .join(format!("hex-voice-buddy-runtime-{}", std::process::id()))
        .join("voice-buddy.json")
}

#[cfg(not(test))]
fn store_path() -> std::path::PathBuf {
    crate::app_paths::voice_buddy_file().unwrap_or_default()
}

#[derive(Clone, Copy, Default)]
struct Preferences {
    backend: DictationBackend,
    voice: VoiceBuddyPreferences,
}

fn preferences() -> &'static Mutex<Preferences> {
    static PREFERENCES: OnceLock<Mutex<Preferences>> = OnceLock::new();
    PREFERENCES.get_or_init(Default::default)
}

pub(crate) fn configure(settings: &AppSettings) {
    *lock(preferences()) = Preferences {
        backend: settings.dictation_backend,
        voice: settings.voice_buddy,
    };
}

/// A saved, usable configuration (or a connected Codex sign-in) is the
/// person's consent to send audio; without one, dictation stays local.
pub(crate) fn effective_backend(settings: &AppSettings) -> DictationBackend {
    let gpt = settings.gpt.connected && super::gpt::signed_in();
    effective(settings.dictation_backend, &setup(), gpt)
}

fn effective(chosen: DictationBackend, setup: &Setup, gpt_ready: bool) -> DictationBackend {
    match chosen {
        DictationBackend::VoiceBuddy if matches!(setup, Setup::Ready { .. }) => chosen,
        DictationBackend::Gpt if gpt_ready => chosen,
        _ => DictationBackend::Local,
    }
}

pub(crate) fn current_backend() -> DictationBackend {
    effective(lock(preferences()).backend, &setup(), super::gpt::ready())
}

pub(crate) fn chosen_backend() -> DictationBackend {
    lock(preferences()).backend
}

pub(crate) fn setup() -> Setup {
    lock(store()).setup.clone()
}

pub(crate) fn found() -> Vec<FoundConfig> {
    crate::app_paths::home_dir()
        .map(|home| store::found_in(&home))
        .unwrap_or_default()
}

/// Creates this installation's own identity with the service and saves it.
/// Asking for one is the person's consent to send audio, so nothing here runs
/// unasked. Blocks; call it off the window's thread.
pub(crate) fn create_identity() -> Result<Setup, String> {
    let config = voice_buddy::register(None).map_err(|error| match error {
        voice_buddy::Failure::Rejected(_) => "The speech service refused to set up an identity",
        voice_buddy::Failure::Connection(_) => "Could not reach the speech service",
        voice_buddy::Failure::TimedOut => "The speech service did not answer in time",
        _ => "Could not set up the speech service",
    })?;
    save_imported(config)
}

/// Failed validation or saving preserves the last usable configuration.
pub(crate) fn import(path: &Path) -> Result<Setup, String> {
    let (config, _) = store::read_config(path)?;
    save_imported(config)
}

/// Saves `config` as the one in use, adopting its voice options once. A failed
/// save leaves the last usable configuration and its options alone.
fn save_imported(config: Config) -> Result<Setup, String> {
    let _write = lock(&STORE_WRITES);
    let previous_backend = current_backend();
    let options = config.options();
    let previous = AppSettings::load().map_err(|_| "Could not read settings")?;
    let mut settings = previous.clone();
    settings.voice_buddy = VoiceBuddyPreferences {
        polish: options.polish,
        traditional: options.traditional,
        paragraph: options.paragraph,
        reduce_redundancy: options.reduce_redundancy,
    };
    let saved = previous
        .update(&settings)
        .map_err(|_| "Could not save voice options")?;
    let mut candidate = lock(store()).clone();
    if let Err(error) = candidate.import_config(config) {
        if saved.update(&previous).is_err() {
            tracing::warn!("could not restore voice options after a failed import");
        }
        return Err(error);
    }
    *lock(store()) = candidate;
    refresh_hotkeys();
    // A model still loading for Local has nothing left to do.
    #[cfg(target_os = "macos")]
    if previous_backend == DictationBackend::Local
        && current_backend() == DictationBackend::VoiceBuddy
        && let Some(runtime) = crate::macos_rune::runtime()
    {
        let _ = runtime.send(crate::macos_rune::Request::CancelModel);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = previous_backend;
    Ok(setup())
}

pub(crate) fn forget() -> Result<(), String> {
    let _write = lock(&STORE_WRITES);
    let mut candidate = lock(store()).clone();
    candidate.forget()?;
    *lock(store()) = candidate;
    refresh_hotkeys();
    Ok(())
}

pub(crate) fn check_connection() -> Result<(), FailureReason> {
    let config = config().ok_or(FailureReason::NotSetUp)?;
    voice_buddy::check(&config).map_err(|error| {
        reject(&config, &error);
        persist_rejection(&config, &error);
        reason(&error)
    })
}

/// A whole recording outside a dictation, with dictation's one retry unless
/// GPT stands in; `raw` turns polishing and repetition removal off. `None`
/// when VoiceBuddy Cloud isn't set up. Blocks.
pub(crate) fn transcribe_recording(
    samples: &[f32],
    raw: bool,
    stands_in: bool,
    cancel: &voice_buddy::Canceller,
    cancelled: &dyn Fn() -> bool,
) -> Option<Result<String, voice_buddy::Failed>> {
    let config = config()?;
    let mut options = options(&config);
    if raw {
        options.polish = false;
        options.reduce_redundancy = false;
    }
    let run = || voice_buddy::transcribe(config.clone(), options, samples, Some(cancel), |_| {});
    let result = if stands_in {
        run()
    } else {
        capture::retry_once(run(), cancelled, run)
    };
    if let Err(failed) = &result {
        reject(&config, &failed.failure);
        persist_rejection(&config, &failed.failure);
    }
    Some(result)
}

#[cfg(test)]
pub(crate) fn failed() -> Vec<FailedDictation> {
    failed::list()
}
pub(crate) fn watch_failed(watcher: impl Fn(&[FailedDictation]) + Send + Sync + 'static) {
    failed::watch(watcher);
}
pub(crate) fn act_on_failed(id: u64, action: FailedAction) {
    failed::act(id, action);
}
pub(crate) fn retry_newest() -> bool {
    failed::retry_newest()
}
pub(crate) fn take_retry(ready: bool) -> Option<Retry> {
    failed::take_retry(ready)
}
pub(crate) fn hold(clip: RetryClip, reason: FailureReason, heard: String) {
    failed::hold(clip, reason, heard);
}
pub(crate) fn clear_failed() {
    failed::clear();
}

/// Enhanced dictation's gestures follow whether Cloud is set up (macOS).
fn refresh_hotkeys() {
    #[cfg(target_os = "macos")]
    crate::app_settings::refresh_hotkeys();
}

fn config() -> Option<Arc<Config>> {
    lock(store()).usable()
}
fn options(config: &Config) -> Options {
    let voice = lock(preferences()).voice;
    Options {
        polish: voice.polish,
        traditional: voice.traditional,
        paragraph: voice.paragraph,
        reduce_redundancy: voice.reduce_redundancy,
        ..config.options()
    }
}
fn reject(config: &Arc<Config>, failure: &voice_buddy::Failure) {
    if matches!(failure, voice_buddy::Failure::Rejected(_)) {
        lock(store()).reject(config);
        refresh_hotkeys();
    }
}
fn persist_rejection(config: &Arc<Config>, failure: &voice_buddy::Failure) {
    if matches!(failure, voice_buddy::Failure::Rejected(_)) {
        let _write = lock(&STORE_WRITES);
        let snapshot = lock(store()).clone();
        snapshot.persist_rejection(config);
    }
}
fn reason(failure: &voice_buddy::Failure) -> FailureReason {
    match failure {
        voice_buddy::Failure::Connection(_) => FailureReason::Connection,
        voice_buddy::Failure::TimedOut => FailureReason::TimedOut,
        voice_buddy::Failure::Rejected(_) => FailureReason::Rejected,
        voice_buddy::Failure::Service(_) | voice_buddy::Failure::Internal(_) => {
            FailureReason::Service
        }
    }
}

/// The log's and a printing stop's words for a failed dictation, naming the
/// service that failed and never what was said.
pub(crate) fn failure_message(backend: DictationBackend, reason: FailureReason) -> &'static str {
    match (backend, reason) {
        (DictationBackend::Gpt, FailureReason::Connection) => "Could not connect to OpenAI",
        (DictationBackend::Gpt, FailureReason::TimedOut) => "OpenAI did not answer in time",
        (DictationBackend::Gpt, FailureReason::Rejected) => "OpenAI refused the Codex sign-in",
        (DictationBackend::Gpt, FailureReason::Service) => {
            "GPT could not transcribe this dictation"
        }
        (DictationBackend::Gpt, FailureReason::NotSetUp) => {
            "GPT is not connected and no local model is ready"
        }
        (_, FailureReason::Connection) => "Could not connect to the speech service",
        (_, FailureReason::TimedOut) => "The speech service did not answer in time",
        (_, FailureReason::Rejected) => "The speech service refused this configuration",
        (_, FailureReason::Service) => "The speech service could not transcribe this dictation",
        (_, FailureReason::NotSetUp) => {
            "VoiceBuddy Cloud is not set up and no local model is ready"
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
