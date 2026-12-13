//! A held recording's recovery on Linux: the failed-dictation capsule's
//! Try again, Try GPT, Use local model or Paste heard text becomes an
//! output job like a finished capture's.

use std::sync::mpsc::{SyncSender, TrySendError};

use color_eyre::eyre::{Result, eyre};

use super::{Job, OutputJob};
use crate::dictation::DictationFlavour;
use crate::transcription::engine::TranscriptionEngine;

/// Queues the recovery the capsule asked for once nothing records or waits
/// (`idle`); it lands in the app in front now. Answers whether it queued.
pub(super) fn queue_retry(
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    pending: &mut usize,
    idle: bool,
) -> Result<bool> {
    let Some(retry) = crate::dictation::remote::retry(engine, idle && *pending == 0) else {
        return Ok(false);
    };
    let job = OutputJob::Dictation(Box::new(Job {
        transcript: retry.transcript,
        context: crate::linux::context::begin_capture(false),
        audio_ms: retry.audio_ms,
        language: retry.language,
        recording: None,
        print: None,
        flavour: if retry.target.processes() {
            DictationFlavour::Normal
        } else {
            DictationFlavour::Raw
        },
        typing: None,
        by_shortcut: false,
        stop_phrase: None,
    }));
    match jobs.try_send(job) {
        Ok(()) => {
            *pending += 1;
            Ok(true)
        }
        Err(TrySendError::Full(_)) => Ok(false),
        Err(TrySendError::Disconnected(_)) => Err(eyre!("dictation worker is unavailable")),
    }
}
