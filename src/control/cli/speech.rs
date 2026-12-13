//! Where dictation's speech goes, from the command line: `hex speech` shows
//! the person's choice and what each service needs, `hex speech use`
//! changes it in the running Hex, `hex speech test` checks a cloud service,
//! and `hex transcribe` sends a file where dictation would ([`resolve`]).
//! VoiceBuddy Cloud and GPT run on macOS; elsewhere speech stays local.

use clap::Subcommand;
use serde_json::{Value, json};

use super::{Output, print};
use crate::app_settings::AppSettings;
use crate::control::ControlReply;
use crate::dictation::backend::DictationBackend;

/// A speech service, as commands name it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
pub enum Speech {
    /// VoiceBuddy Cloud.
    #[value(alias = "voice_buddy")]
    Cloud,
    /// GPT, through the Codex sign-in.
    Gpt,
    /// This computer's model.
    Local,
}

impl From<Speech> for DictationBackend {
    fn from(speech: Speech) -> Self {
        match speech {
            Speech::Cloud => Self::VoiceBuddy,
            Speech::Gpt => Self::Gpt,
            Speech::Local => Self::Local,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum SpeechCommand {
    /// Dictate with this service from now on, in the running Hex. A cloud
    /// service has to be set up first.
    Use {
        speech: Speech,
        #[command(flatten)]
        output: Output,
    },
    /// Check that VoiceBuddy Cloud answers, or that GPT's Codex sign-in is
    /// usable (no audio is sent). Without a service, the one dictation uses.
    Test {
        speech: Option<Speech>,
        #[command(flatten)]
        output: Output,
    },
}

pub(super) fn run(command: Option<SpeechCommand>, output: Output) -> u8 {
    let settings = match AppSettings::read() {
        Ok(settings) => settings,
        Err(error) => {
            return print(
                ControlReply::error("failed", format!("couldn't read Hex's settings: {error:#}")),
                output,
            );
        }
    };
    // This process answers from the saved settings, as the running Hex does.
    #[cfg(target_os = "macos")]
    {
        crate::dictation::voice_buddy::configure(&settings);
        crate::dictation::gpt::configure(&settings);
    }
    match command {
        None => show(&settings, output),
        Some(SpeechCommand::Use { speech, output }) => print(choose(&settings, speech), output),
        Some(SpeechCommand::Test { speech, output }) => print(test(&settings, speech), output),
    }
}

/// The name people read.
pub(super) fn name(speech: DictationBackend) -> &'static str {
    match speech {
        DictationBackend::VoiceBuddy => "VoiceBuddy Cloud",
        DictationBackend::Gpt => "GPT",
        DictationBackend::Local => "the local model",
    }
}

/// `speech=` on the local API, and the `dictation_backend` setting's value.
pub(super) fn wire_name(speech: DictationBackend) -> &'static str {
    match speech {
        DictationBackend::VoiceBuddy => "voice_buddy",
        DictationBackend::Gpt => "gpt",
        DictationBackend::Local => "local",
    }
}

/// Where a recording goes: where `asked`, on this computer when a model is
/// named, else where dictation goes. A service asked for but not set up
/// refuses rather than quietly staying local.
pub(super) fn resolve(
    settings: &AppSettings,
    asked: Option<Speech>,
    model_named: bool,
) -> Result<DictationBackend, ControlReply> {
    let speech = match asked {
        Some(asked) => DictationBackend::from(asked),
        None if model_named => DictationBackend::Local,
        None => return Ok(chosen(settings)),
    };
    if ready(speech, settings) {
        Ok(speech)
    } else {
        Err(not_ready(speech))
    }
}

/// The service dictation uses now: the person's choice once it is set up.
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
fn ready(speech: DictationBackend, _settings: &AppSettings) -> bool {
    speech == DictationBackend::Local
}

pub(super) fn not_ready(speech: DictationBackend) -> ControlReply {
    let message = match speech {
        _ if cfg!(not(target_os = "macos")) => "VoiceBuddy Cloud and GPT run on macOS",
        DictationBackend::VoiceBuddy => {
            "VoiceBuddy Cloud isn't set up; set it up in Hex's Settings › General › Speech, or add --speech local"
        }
        DictationBackend::Gpt => {
            "GPT isn't connected; sign in to Codex with ChatGPT and connect GPT in Hex's Settings › General › Speech, or add --speech local"
        }
        DictationBackend::Local => "the local model isn't ready",
    };
    ControlReply::error("not-ready", message)
}

/// Why a speech service sent no transcript for a piece.
pub(super) fn refusal(status: u16, code: &str, speech: DictationBackend) -> ControlReply {
    let service = name(speech);
    match code {
        "speech-not-ready" => not_ready(speech),
        "speech-rejected" if speech == DictationBackend::Gpt => ControlReply::error(
            "rejected",
            "OpenAI refused the Codex sign-in; open Codex to sign in again",
        ),
        "speech-rejected" => ControlReply::error(
            "rejected",
            "VoiceBuddy Cloud refused this setup; set it up again in Hex's Settings › General › Speech",
        ),
        "speech-unreachable" => ControlReply::error(
            "unavailable",
            format!("couldn't reach {service}; check the connection and try again"),
        ),
        "speech-timeout" => ControlReply::error(
            "failed",
            format!("{service} didn't answer in time; try again"),
        ),
        "speech-failed" => ControlReply::error(
            "failed",
            format!("{service} couldn't transcribe it; try again"),
        ),
        "unsupported-speech" | "unknown-model" => ControlReply::error(
            "unsupported",
            format!("this Hex can't send audio to {service}; update Hex"),
        ),
        "queue-full" => {
            ControlReply::error("busy", "Hex is busy with another transcription; try again")
        }
        "resource-exhausted" => ControlReply::error(
            "resource-exhausted",
            "Hex says the audio is too large to transcribe",
        ),
        _ => ControlReply::error("failed", format!("Hex answered HTTP {status} ({code})")),
    }
}

/// Saves the choice in the running Hex, as General's Speech row does.
fn choose(settings: &AppSettings, speech: Speech) -> ControlReply {
    let speech = DictationBackend::from(speech);
    if !ready(speech, settings) {
        return not_ready(speech);
    }
    let Some(reply) = super::set_in_running_hex("dictation_backend", wire_name(speech)) else {
        return super::not_running();
    };
    match reply {
        ControlReply::Done { changed, .. } => ControlReply::Done {
            message: if changed {
                format!("Dictation uses {} now", label(speech))
            } else {
                format!("Dictation already uses {}", label(speech))
            },
            changed,
            id: None,
        },
        other => other,
    }
}

fn label(speech: DictationBackend) -> &'static str {
    match speech {
        DictationBackend::Local => "the local model",
        other => name(other),
    }
}

#[cfg(target_os = "macos")]
fn test(settings: &AppSettings, speech: Option<Speech>) -> ControlReply {
    use crate::dictation::backend::{FailureReason, GptSetup};
    use crate::dictation::{gpt, voice_buddy};

    let speech = speech.map_or_else(|| chosen(settings), DictationBackend::from);
    let unchanged = |message: String| ControlReply::Done {
        message,
        changed: false,
        id: None,
    };
    match speech {
        DictationBackend::Local => ControlReply::error(
            "not-ready",
            "the local model needs no connection; name a service: cloud or gpt",
        ),
        DictationBackend::VoiceBuddy => match voice_buddy::check_connection() {
            Ok(()) => unchanged("VoiceBuddy Cloud answered".into()),
            Err(FailureReason::NotSetUp) => not_ready(speech),
            Err(FailureReason::Rejected) => refusal(409, "speech-rejected", speech),
            Err(FailureReason::Connection) => refusal(502, "speech-unreachable", speech),
            Err(FailureReason::TimedOut) => refusal(504, "speech-timeout", speech),
            Err(FailureReason::Service) => ControlReply::error(
                "failed",
                "VoiceBuddy Cloud answered with an error; try again",
            ),
        },
        DictationBackend::Gpt => match gpt::setup() {
            GptSetup::Ready { plan } => unchanged(format!(
                "GPT can transcribe through the Codex sign-in{}; no audio was sent",
                plan.map(|plan| format!(" ({plan})")).unwrap_or_default()
            )),
            GptSetup::NotConnected => not_ready(speech),
            GptSetup::SignedOut => ControlReply::error(
                "not-ready",
                "Codex isn't signed in with ChatGPT on this Mac; sign in to Codex first",
            ),
            GptSetup::Expired => ControlReply::error(
                "not-ready",
                "the Codex sign-in expired; open Codex to renew it",
            ),
        },
    }
}

#[cfg(not(target_os = "macos"))]
fn test(_settings: &AppSettings, speech: Option<Speech>) -> ControlReply {
    not_ready(speech.map_or(DictationBackend::VoiceBuddy, DictationBackend::from))
}

/// `hex speech`: dictation's service, then each service's state.
fn show(settings: &AppSettings, output: Output) -> u8 {
    let report = report(settings);
    if output.json {
        match serde_json::to_string_pretty(&report) {
            Ok(json) => println!("{json}"),
            Err(error) => eprintln!("couldn't write the report: {error}"),
        }
        return 0;
    }
    print!("{}", crate::brand::text(&human(&report)));
    0
}

fn report(settings: &AppSettings) -> Value {
    let selection = &settings.transcription;
    let model = crate::transcription::models::definition(selection.model);
    let local = crate::transcription::readiness::is_ready(&model, &selection.language);
    json!({
        "version": 1,
        "dictation": chosen(settings),
        "chosen": settings.dictation_backend,
        "voice_buddy": cloud(),
        "gpt": gpt(settings),
        "local": {
            "state": if local { "ready" } else { "missing" },
            "model": selection.model.as_str(),
            "name": model.name,
            "language": selection.language,
        },
    })
}

#[cfg(target_os = "macos")]
fn cloud() -> Value {
    use crate::dictation::backend::Setup;
    match crate::dictation::voice_buddy::setup() {
        Setup::Missing => json!({"state": "missing"}),
        Setup::Ready { host } => json!({"state": "ready", "host": host}),
        Setup::Broken { reason } => json!({"state": "broken", "reason": reason}),
    }
}

#[cfg(not(target_os = "macos"))]
fn cloud() -> Value {
    json!({"state": "unsupported"})
}

#[cfg(target_os = "macos")]
fn gpt(settings: &AppSettings) -> Value {
    use crate::dictation::backend::GptSetup;
    let (state, plan) = match crate::dictation::gpt::setup() {
        GptSetup::NotConnected => ("not-connected", None),
        GptSetup::Ready { plan } => ("connected", plan),
        GptSetup::SignedOut => ("signed-out", None),
        GptSetup::Expired => ("expired", None),
    };
    json!({
        "state": state,
        "plan": plan,
        "model": settings.gpt.model,
        "service_tier": settings.gpt.service_tier,
        "stands_in": settings.gpt.fallback,
    })
}

#[cfg(not(target_os = "macos"))]
fn gpt(_settings: &AppSettings) -> Value {
    json!({"state": "unsupported"})
}

fn human(report: &Value) -> String {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let service = |value: &Value| match value.as_str() {
        Some("voice_buddy") => "VoiceBuddy Cloud",
        Some("gpt") => "GPT",
        _ => "Local model",
    };
    let mut dictation = service(&report["dictation"]).to_owned();
    if report["dictation"] != report["chosen"] {
        dictation.push_str(&format!(" ({} isn't ready)", service(&report["chosen"])));
    }
    let cloud = &report["voice_buddy"];
    let cloud = match cloud["state"].as_str() {
        Some("ready") => format!("ready · audio goes to {}", text(&cloud["host"])),
        Some("broken") => format!("needs setting up again ({})", text(&cloud["reason"])),
        Some("missing") => "not set up".into(),
        _ => "macOS only".into(),
    };
    let gpt = &report["gpt"];
    let gpt = match gpt["state"].as_str() {
        Some("connected") => {
            let mut parts = vec![match gpt["plan"].as_str() {
                Some(plan) => format!("connected ({plan})"),
                None => "connected".into(),
            }];
            parts.push(text(&gpt["model"]));
            parts.push(match gpt["service_tier"].as_str() {
                Some("standard") => "Standard".into(),
                _ => "Fast".into(),
            });
            if gpt["stands_in"].as_bool() == Some(true) {
                parts.push("stands in for VoiceBuddy Cloud".into());
            }
            parts.join(" · ")
        }
        Some("signed-out") => "connected, but Codex isn't signed in".into(),
        Some("expired") => "connected, but the Codex sign-in expired".into(),
        Some("not-connected") => "not connected".into(),
        _ => "macOS only".into(),
    };
    let local = &report["local"];
    format!(
        "Dictation         {dictation}\n\
         VoiceBuddy Cloud  {cloud}\n\
         GPT               {gpt}\n\
         Local model       {} ({}) · {}\n",
        text(&local["name"]),
        text(&local["language"]),
        if local["state"] == "ready" {
            "ready"
        } else {
            "not downloaded"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_reads_as_one_line_per_service() {
        let report = json!({
            "dictation": "local",
            "chosen": "gpt",
            "voice_buddy": {"state": "missing"},
            "gpt": {"state": "expired"},
            "local": {"state": "ready", "name": "Parakeet", "language": "en"},
        });
        assert_eq!(
            human(&report),
            "Dictation         Local model (GPT isn't ready)\n\
             VoiceBuddy Cloud  not set up\n\
             GPT               connected, but the Codex sign-in expired\n\
             Local model       Parakeet (en) · ready\n"
        );
        let report = json!({
            "dictation": "voice_buddy",
            "chosen": "voice_buddy",
            "voice_buddy": {"state": "ready", "host": "speech.example"},
            "gpt": {"state": "connected", "plan": "ChatGPT Pro", "model": "gpt-x",
                "service_tier": "standard", "stands_in": true},
            "local": {"state": "missing", "name": "Parakeet", "language": "en"},
        });
        let text = human(&report);
        assert!(text.contains("VoiceBuddy Cloud  ready · audio goes to speech.example"));
        assert!(text.contains(
            "GPT               connected (ChatGPT Pro) · gpt-x · Standard · stands in for VoiceBuddy Cloud"
        ));
        assert!(text.contains("Local model       Parakeet (en) · not downloaded"));
    }

    #[test]
    fn a_file_goes_where_asked_else_where_a_model_or_dictation_says() {
        let settings = AppSettings::default();
        assert_eq!(
            resolve(&settings, Some(Speech::Local), false).unwrap(),
            DictationBackend::Local
        );
        assert_eq!(
            resolve(&settings, None, true).unwrap(),
            DictationBackend::Local
        );
    }
}
