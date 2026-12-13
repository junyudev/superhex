//! Which service transcribes a `POST /transcriptions` upload:
//! `speech=voice_buddy` (or `cloud`), `gpt` or `local`, and `raw=true` for
//! the words as spoken. A named `model` means this computer's model; with
//! neither, the person's choice in General › Speech decides, as it does for
//! dictation. VoiceBuddy Cloud and GPT run on macOS.

use std::net::TcpStream;
use std::sync::atomic::Ordering;

use super::HttpContext;
use super::http::HttpResponse;
use super::processing;
use crate::app_settings::AppSettings;
use crate::dictation::backend::DictationBackend;
use crate::transcription::models::TranscriptionSelection;
use crate::transcription::service::AudioClip;

/// What transcribes one upload.
pub(super) enum Engine {
    Local(TranscriptionSelection),
    Speech { speech: DictationBackend, raw: bool },
}

#[derive(Debug, Default, Eq, PartialEq)]
struct Query {
    speech: Option<DictationBackend>,
    raw: bool,
    model: bool,
    language: Option<String>,
}

fn query(path: &str) -> Result<Query, &'static str> {
    let query = path
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or_default();
    let mut parsed = Query::default();
    let mut seen = Vec::new();
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if ["speech", "raw"].contains(&name.as_ref()) && seen.contains(&name) {
            return Err("invalid-request");
        }
        match name.as_ref() {
            "speech" => {
                parsed.speech = Some(match value.as_ref() {
                    "voice_buddy" | "cloud" => DictationBackend::VoiceBuddy,
                    "gpt" => DictationBackend::Gpt,
                    "local" => DictationBackend::Local,
                    _ => return Err("unsupported-speech"),
                });
            }
            "raw" => parsed.raw = matches!(value.as_ref(), "true" | "1"),
            "model" => parsed.model = true,
            "language" => parsed.language = Some(value.clone().into_owned()),
            _ => {}
        }
        seen.push(name);
    }
    if parsed.model
        && parsed
            .speech
            .is_some_and(|speech| speech != DictationBackend::Local)
    {
        return Err("invalid-request");
    }
    Ok(parsed)
}

/// The engine `path` asks for; `named` reads a request's own `model`.
pub(super) fn engine(
    path: &str,
    named: impl FnOnce(&str) -> Result<TranscriptionSelection, &'static str>,
) -> Result<Engine, (u16, &'static str)> {
    let query = query(path).map_err(|code| (400, code))?;
    if query.model {
        return named(path).map(Engine::Local).map_err(|code| (400, code));
    }
    let settings = AppSettings::read().map_err(|_| (503, "settings-unreadable"))?;
    let speech = query.speech.unwrap_or_else(|| chosen(&settings));
    if speech == DictationBackend::Local {
        let mut selection = settings.transcription.clone();
        if let Some(language) = query.language {
            selection.language = language;
        }
        return Ok(Engine::Local(selection));
    }
    if !ready(speech, &settings) {
        return Err((409, "speech-not-ready"));
    }
    Ok(Engine::Speech {
        speech,
        raw: query.raw,
    })
}

#[cfg(target_os = "macos")]
fn chosen(settings: &AppSettings) -> DictationBackend {
    crate::dictation::voice_buddy::effective_backend(settings)
}

#[cfg(not(target_os = "macos"))]
fn chosen(_settings: &AppSettings) -> DictationBackend {
    DictationBackend::Local
}

#[cfg(target_os = "macos")]
fn ready(speech: DictationBackend, settings: &AppSettings) -> bool {
    crate::dictation::recording::ready(speech, settings)
}

#[cfg(not(target_os = "macos"))]
fn ready(_speech: DictationBackend, _settings: &AppSettings) -> bool {
    false
}

/// Transcribes `clip` with `speech` and answers as a local model's
/// transcript does, naming the service that wrote it. `None` when the
/// client left or the service is shutting down.
#[cfg(target_os = "macos")]
pub(super) fn respond(
    stream: &TcpStream,
    clip: AudioClip,
    speech: DictationBackend,
    raw: bool,
    guard: Option<&processing::Guard>,
    context: &HttpContext,
) -> Option<HttpResponse> {
    use crate::dictation::backend::FailureReason;

    let shutdown = &context.shutdown;
    let cancelled = || shutdown.load(Ordering::Acquire) || super::client_aborted(stream);
    let heard = match crate::dictation::recording::transcribe(
        &clip.samples,
        speech,
        raw,
        &cancelled,
    ) {
        Ok(heard) => heard,
        Err(_) if cancelled() => return None,
        Err(refused) => {
            tracing::warn!(speech = ?refused.speech, reason = ?refused.reason, "speech service could not transcribe an upload");
            return Some(match refused.reason {
                FailureReason::NotSetUp => HttpResponse::code(409, "speech-not-ready"),
                FailureReason::Rejected => HttpResponse::code(409, "speech-rejected"),
                FailureReason::Connection => HttpResponse::code(502, "speech-unreachable"),
                FailureReason::TimedOut => HttpResponse::code(504, "speech-timeout"),
                FailureReason::Service => HttpResponse::code(502, "speech-failed"),
            });
        }
    };
    let mut response = serde_json::json!({
        "transcript": &heard.text,
        "durationMs": clip.duration_ms,
        "speech": heard.speech,
    });
    processing::attach(
        &mut response,
        guard,
        &heard.text,
        crate::transcription::models::AUTO_LANGUAGE,
        shutdown,
    );
    Some(HttpResponse::json(200, &response))
}

#[cfg(not(target_os = "macos"))]
pub(super) fn respond(
    _stream: &TcpStream,
    _clip: AudioClip,
    _speech: DictationBackend,
    _raw: bool,
    _guard: Option<&processing::Guard>,
    _context: &HttpContext,
) -> Option<HttpResponse> {
    Some(HttpResponse::code(400, "unsupported-speech"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_names_its_speech_or_leaves_it_to_the_person() {
        assert_eq!(query("/transcriptions"), Ok(Query::default()));
        let cloud = query("/transcriptions?speech=cloud&raw=true").unwrap();
        assert_eq!(cloud.speech, Some(DictationBackend::VoiceBuddy));
        assert!(cloud.raw);
        assert_eq!(
            query("/transcriptions?speech=voice_buddy").unwrap().speech,
            Some(DictationBackend::VoiceBuddy)
        );
        let named = query("/transcriptions?model=parakeet_unified_en&speech=local").unwrap();
        assert!(named.model);
        assert_eq!(
            query("/transcriptions?speech=gpt&model=x"),
            Err("invalid-request")
        );
        assert_eq!(
            query("/transcriptions?speech=gpt&speech=local"),
            Err("invalid-request")
        );
        assert_eq!(
            query("/transcriptions?speech=whisper"),
            Err("unsupported-speech")
        );
    }
}
