//! Dictation with an OpenAI model through the person's own Codex sign-in.
//!
//! Connecting is the person's consent: only then does Hex read Codex's
//! `auth.json`, and only a dictation that uses the model sends its audio.
//! The sign-in is read fresh for every request and never written or
//! refreshed here (Codex renews it), so Codex itself is never signed out.
//! It stands in for VoiceBuddy Cloud when that fails, if the person allows.
mod account;
pub(crate) mod buddy;
pub(crate) mod prompt;
mod request;
pub(crate) mod usage;

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::backend::{FailureReason, GptPreferences, GptSetup, VoiceBuddyPreferences};
use crate::app_settings::AppSettings;

/// How long a read of the sign-in answers `setup` before it is read again.
const SETUP_FRESH: Duration = Duration::from_secs(2);
/// The deadline: time to start plus half the clip's length, within limits.
/// GPT reads the whole clip and streams its text back, so a long dictation
/// may take about as long again as it lasted.
const MIN_DEADLINE: Duration = Duration::from_secs(45);
const MAX_DEADLINE: Duration = Duration::from_secs(600);

/// A dictation the model couldn't finish, with any text it had streamed.
#[derive(Debug)]
pub(crate) struct Failed {
    pub reason: FailureReason,
    pub heard: String,
}

#[derive(Clone, Default)]
struct Preferences {
    gpt: GptPreferences,
    voice: VoiceBuddyPreferences,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|error| error.into_inner())
}

fn preferences() -> &'static Mutex<Preferences> {
    static PREFERENCES: OnceLock<Mutex<Preferences>> = OnceLock::new();
    PREFERENCES.get_or_init(Default::default)
}

/// The last read of the sign-in: when, and its plan or why it can't be used.
type Checked = Option<(Instant, Result<Option<String>, account::AccountError>)>;

fn checked() -> &'static Mutex<Checked> {
    static CHECKED: OnceLock<Mutex<Checked>> = OnceLock::new();
    CHECKED.get_or_init(Default::default)
}

pub(crate) fn configure(settings: &AppSettings) {
    *lock(preferences()) = Preferences {
        gpt: settings.gpt.clone(),
        voice: settings.voice_buddy,
    };
}

/// The model's name as people write it.
/// Buddy rules: on with GPT dictation until turned off in its options.
pub(crate) fn buddy_on() -> bool {
    lock(preferences()).gpt.buddy
}

/// VoiceBuddy Cloud shows a GPT recording's words as they're heard.
pub(crate) fn live_words() -> bool {
    lock(preferences()).gpt.live_words
}

/// The model's ID, as usage is recorded under it.
pub(crate) fn model() -> String {
    lock(preferences()).gpt.model.clone()
}

pub(crate) fn name() -> String {
    super::backend::model_name(&lock(preferences()).gpt.model)
}

/// Whether the model can run: connected, and Codex signed in with ChatGPT.
pub(crate) fn setup() -> GptSetup {
    if !lock(preferences()).gpt.connected {
        return GptSetup::NotConnected;
    }
    match sign_in() {
        Ok(plan) => GptSetup::Ready { plan },
        Err(account::AccountError::SignedOut) => GptSetup::SignedOut,
        Err(account::AccountError::Expired) => GptSetup::Expired,
    }
}

/// Whether Connect would succeed: Codex is signed in with ChatGPT here.
pub(crate) fn signed_in() -> bool {
    sign_in().is_ok()
}

pub(crate) fn ready() -> bool {
    matches!(setup(), GptSetup::Ready { .. })
}

/// The model stands in when VoiceBuddy Cloud can't finish a dictation.
pub(crate) fn stands_in() -> bool {
    lock(preferences()).gpt.fallback && ready()
}

/// The plan of the current sign-in, briefly cached: the window and the
/// menu bar ask often, and the file only changes when Codex renews it.
fn sign_in() -> Result<Option<String>, account::AccountError> {
    let mut checked = lock(checked());
    if let Some((at, result)) = &*checked
        && at.elapsed() < SETUP_FRESH
    {
        return result.clone();
    }
    let result = account::read().map(|credentials| credentials.plan.map(plan_name));
    *checked = Some((Instant::now(), result.clone()));
    result
}

/// `pro` reads `ChatGPT Pro`.
fn plan_name(plan: String) -> String {
    let mut chars = plan.chars();
    let plan: String = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    format!("ChatGPT {plan}")
}

/// Transcribes a 16 kHz clip, calling `on_text` with the text so far as it
/// streams. Blocks; runs on the dictation job thread. `cancelled` ends the
/// wait at once.
pub(crate) fn transcribe(
    samples: &[f32],
    buddy: bool,
    cancelled: impl Fn() -> bool,
    on_text: impl FnMut(&str),
) -> Result<buddy::Answer, Failed> {
    let preferences = lock(preferences()).clone();
    // A queued job or a manual retry can outlive Disconnect.
    if !preferences.gpt.connected {
        return Err(Failed {
            reason: FailureReason::NotSetUp,
            heard: String::new(),
        });
    }
    let credentials = account::read().map_err(|_| Failed {
        reason: FailureReason::Rejected,
        heard: String::new(),
    })?;
    let terms = super::vocabulary::terms();
    let base = crate::prompts::Prompt::Dictation.current(preferences.voice);
    // An unreadable file must not break dictation. The Labs card shows
    // the error, and confirming a change still requires a fresh, valid read.
    let rules = (buddy && preferences.gpt.buddy).then(|| buddy::rules().unwrap_or_default());
    let instructions = match &rules {
        Some(rules) => buddy::instructions(&base, rules),
        None => base,
    };
    let instructions = prompt::with_vocabulary(&instructions, &terms);
    let text = send(
        credentials,
        &preferences.gpt,
        instructions,
        rules.is_some(),
        samples,
        cancelled,
        on_text,
    )?;
    match rules {
        Some(rules) => buddy::decode(&text, rules),
        None => Ok(buddy::Answer::Dictation(text)),
    }
}

/// Transcribes a whole recording outside a dictation (`voicebuddy
/// transcribe`, History's Transcribe again): never Buddy, and with `raw` word
/// for word, whatever the voice options or the person's own instructions say.
/// Blocks.
pub(crate) fn transcribe_recording(
    samples: &[f32],
    raw: bool,
    cancelled: impl Fn() -> bool,
) -> Result<String, Failed> {
    let preferences = lock(preferences()).clone();
    if !preferences.gpt.connected {
        return Err(Failed {
            reason: FailureReason::NotSetUp,
            heard: String::new(),
        });
    }
    let credentials = account::read().map_err(|_| Failed {
        reason: FailureReason::Rejected,
        heard: String::new(),
    })?;
    let terms = super::vocabulary::terms();
    let instructions = if raw {
        let voice = VoiceBuddyPreferences {
            polish: false,
            ..preferences.voice
        };
        prompt::instructions(voice, &terms)
    } else {
        let base = crate::prompts::Prompt::Dictation.current(preferences.voice);
        prompt::with_vocabulary(&base, &terms)
    };
    send(
        credentials,
        &preferences.gpt,
        instructions,
        false,
        samples,
        cancelled,
        |_| {},
    )
}

/// One request for `samples`, noting its usage for the caller to record.
fn send(
    credentials: account::Credentials,
    gpt: &GptPreferences,
    instructions: String,
    structured: bool,
    samples: &[f32],
    cancelled: impl Fn() -> bool,
    on_text: impl FnMut(&str),
) -> Result<String, Failed> {
    let request = request::Request {
        model: gpt.model.clone(),
        instructions,
        samples_16k: samples.to_vec(),
        structured,
        tier: gpt.service_tier,
    };
    let reply = request::send(
        credentials,
        request,
        deadline(samples.len()),
        cancelled,
        on_text,
    )?;
    if let Some(usage) = reply.usage {
        usage::note(usage);
    }
    Ok(reply.text)
}

fn deadline(samples_16k: usize) -> Duration {
    let audio = Duration::from_secs_f64(samples_16k as f64 / 16_000.0);
    (MIN_DEADLINE + audio).min(MAX_DEADLINE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_read_as_chatgpt_plans() {
        assert_eq!(plan_name("pro".into()), "ChatGPT Pro");
        assert_eq!(plan_name("plus".into()), "ChatGPT Plus");
    }

    #[test]
    fn the_deadline_grows_with_the_clip_within_limits() {
        assert_eq!(deadline(0), MIN_DEADLINE);
        assert_eq!(deadline(16_000 * 60), Duration::from_secs(105));
        assert_eq!(deadline(16_000 * 3_600), MAX_DEADLINE);
    }
}
