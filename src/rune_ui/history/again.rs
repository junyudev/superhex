//! Labs › Keep recordings: what Transcribe again can run an entry's saved
//! audio through. VoiceBuddy Cloud and GPT come first once they are set up
//! (macOS), then every model installed for the language it would run in.
use std::borrow::Cow;
use std::path::Path;

use super::Ui;
use crate::dictation::backend::DictationBackend;
use crate::transcription::models::{TranscriptionModelId, TranscriptionSelection};

/// One choice in Transcribe again's menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Redo {
    Speech(DictationBackend),
    Model(TranscriptionModelId),
}

/// A chosen run, ready to leave the UI thread.
pub(super) enum Run {
    Speech(DictationBackend),
    Model(TranscriptionSelection),
}

/// Transcribes the recording at `path` again. Blocks.
pub(super) fn run(path: &Path, run: Run) -> Result<String, String> {
    match run {
        Run::Speech(speech) => with_speech(path, speech),
        Run::Model(selection) => crate::history::recordings::retranscribe(path, selection),
    }
}

/// The choices and the names the menu shows.
pub(super) fn choices(ui: &Ui) -> Vec<(Redo, Cow<'static, str>)> {
    let services = speech_services(ui)
        .into_iter()
        .map(|(speech, name)| (Redo::Speech(speech), Cow::Borrowed(name)));
    let models = crate::transcription::models::all_models()
        .into_iter()
        .filter(|model| model.available())
        .filter(|model| {
            let selection = ui.settings.transcription_for_model(model.id);
            crate::transcription::models::is_installed(model, &selection.language)
        })
        .map(|model| (Redo::Model(model.id), model.name.clone()));
    services.chain(models).collect()
}

#[cfg(target_os = "macos")]
fn speech_services(ui: &Ui) -> Vec<(DictationBackend, &'static str)> {
    [
        (DictationBackend::VoiceBuddy, "VoiceBuddy Cloud"),
        (DictationBackend::Gpt, "GPT"),
    ]
    .into_iter()
    .filter(|(speech, _)| crate::dictation::recording::ready(*speech, &ui.settings))
    .collect()
}

#[cfg(not(target_os = "macos"))]
fn speech_services(_ui: &Ui) -> Vec<(DictationBackend, &'static str)> {
    Vec::new()
}

/// Runs the recording at `path` through `speech`, polished as dictation
/// polishes. Blocks; the failure reads as the failure capsule says it.
#[cfg(target_os = "macos")]
fn with_speech(path: &Path, speech: DictationBackend) -> Result<String, String> {
    let clip = crate::history::recordings::read_clip(path)?;
    crate::dictation::recording::transcribe(&clip.samples, speech, false, &|| false)
        .map(|heard| heard.text.trim().to_owned())
        .map_err(|refused| {
            match refused.speech {
                DictationBackend::Gpt => super::super::gpt::reason_copy(refused.reason),
                _ => super::super::voice_buddy::reason_copy(refused.reason),
            }
            .to_owned()
        })
}

#[cfg(not(target_os = "macos"))]
fn with_speech(_path: &Path, _speech: DictationBackend) -> Result<String, String> {
    Err("Transcription stopped.".into())
}
