//! A whole recording through the person's cloud speech, outside a dictation:
//! `voicebuddy transcribe`, `POST /transcriptions?speech=` and History's
//! Transcribe again. No HUD, Buddy, held retry or History entry. GPT stands
//! in for VoiceBuddy Cloud as it does for dictation, and its tokens count.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::backend::{DictationBackend, FailureReason};
use super::{gpt, voice_buddy};
use crate::app_settings::AppSettings;

/// How often a cancellation is looked for while VoiceBuddy Cloud works.
const WATCH: Duration = Duration::from_millis(50);

/// The text, and the service that wrote it.
#[derive(Debug)]
pub(crate) struct Heard {
    pub text: String,
    pub speech: DictationBackend,
}

/// Why `speech` wrote nothing.
#[derive(Debug)]
pub(crate) struct Refused {
    pub speech: DictationBackend,
    pub reason: FailureReason,
}

/// Whether `speech` can take a recording now, read from disk as any process
/// may: a usable VoiceBuddy Cloud identity, or a connected Codex sign-in.
pub(crate) fn ready(speech: DictationBackend, settings: &AppSettings) -> bool {
    match speech {
        DictationBackend::VoiceBuddy => {
            matches!(voice_buddy::setup(), super::backend::Setup::Ready { .. })
        }
        DictationBackend::Gpt => settings.gpt.connected && gpt::signed_in(),
        DictationBackend::Local => true,
    }
}

/// Transcribes `samples` (16 kHz mono) with VoiceBuddy Cloud or GPT; `raw`
/// asks for the words as spoken. Blocks until done or `cancelled`.
pub(crate) fn transcribe(
    samples: &[f32],
    speech: DictationBackend,
    raw: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Heard, Refused> {
    match speech {
        DictationBackend::VoiceBuddy => cloud(samples, raw, cancelled),
        DictationBackend::Gpt => with_gpt(samples, raw, cancelled)
            .map(|text| Heard { text, speech })
            .map_err(|reason| Refused { speech, reason }),
        DictationBackend::Local => Err(Refused {
            speech,
            reason: FailureReason::NotSetUp,
        }),
    }
}

fn cloud(
    samples: &[f32],
    raw: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Heard, Refused> {
    let refused = |reason| Refused {
        speech: DictationBackend::VoiceBuddy,
        reason,
    };
    let stands_in = gpt::stands_in();
    let cancel = ::voice_buddy::Canceller::new();
    let done = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Acquire) {
                if cancelled() {
                    cancel.cancel();
                    return;
                }
                std::thread::sleep(WATCH);
            }
        });
        let result =
            voice_buddy::transcribe_recording(samples, raw, stands_in, &cancel, &cancelled);
        done.store(true, Ordering::Release);
        result
    });
    let failed = match result {
        None => return Err(refused(FailureReason::NotSetUp)),
        Some(Ok(text)) => {
            return Ok(Heard {
                text,
                speech: DictationBackend::VoiceBuddy,
            });
        }
        Some(Err(failed)) => failed,
    };
    let reason = voice_buddy::failure_reason(&failed.failure);
    if !stands_in || cancelled() {
        return Err(refused(reason));
    }
    tracing::info!(
        ?reason,
        "VoiceBuddy Cloud failed; GPT transcribes the recording"
    );
    with_gpt(samples, raw, cancelled)
        .map(|text| Heard {
            text,
            speech: DictationBackend::Gpt,
        })
        .map_err(|_| refused(reason))
}

/// GPT's text, its tokens recorded against no History entry.
fn with_gpt(
    samples: &[f32],
    raw: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<String, FailureReason> {
    let result = gpt::transcribe_recording(samples, raw, cancelled);
    if let Some(usage) = gpt::usage::take() {
        gpt::usage::record(usage, None, &gpt::model(), crate::desktop::events::now_ms());
    }
    result.map_err(|failed| failed.reason)
}
