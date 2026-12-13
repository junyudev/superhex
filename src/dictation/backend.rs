//! Where dictation's speech goes, as plain data every OS's window can draw.
//! Only macOS has the cloud backends today (`rune_ui::capability("voice_buddy")`;
//! [`crate::dictation::voice_buddy`] and [`crate::dictation::gpt`] carry them
//! out), but the panes' scenes render on every OS, so what they show lives here.

use serde::{Deserialize, Serialize};

/// Who turns a dictation's audio into text.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationBackend {
    /// The VoiceBuddy Cloud speech service: the audio leaves this computer.
    #[serde(alias = "mouse_voice")]
    VoiceBuddy,
    /// An OpenAI model through the person's own Codex sign-in: the audio
    /// leaves this computer.
    Gpt,
    /// The selected model (`transcription`) on this computer.
    Local,
}

impl DictationBackend {
    /// Every backend, in the order General's Speech choice shows them.
    pub const ALL: [Self; 3] = [Self::VoiceBuddy, Self::Gpt, Self::Local];
}

impl Default for DictationBackend {
    fn default() -> Self {
        if cfg!(target_os = "macos") {
            Self::VoiceBuddy
        } else {
            Self::Local
        }
    }
}

/// What the person asks of the service. A configuration's own `voice_options`
/// fill these in once, when it is imported.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct VoiceBuddyPreferences {
    /// The service polishes the final text.
    pub polish: bool,
    /// The text comes back in Traditional Chinese.
    pub traditional: bool,
    /// The service breaks long text into paragraphs.
    pub paragraph: bool,
    /// The service removes repetition.
    pub reduce_redundancy: bool,
}

impl Default for VoiceBuddyPreferences {
    fn default() -> Self {
        Self {
            polish: true,
            traditional: false,
            paragraph: false,
            reduce_redundancy: false,
        }
    }
}

/// Dictation with an OpenAI model through the person's Codex sign-in.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct GptPreferences {
    /// The person allowed Hex to use their Codex sign-in: their consent to
    /// send audio to OpenAI.
    pub connected: bool,
    /// When VoiceBuddy Cloud can't finish a dictation, the model transcribes
    /// the recording instead.
    pub fallback: bool,
    /// The model's ID, as the Codex service names it.
    pub model: String,
    /// Buddy rules: saying “Buddy” in a GPT dictation edits it or teaches a
    /// rule. On with GPT until turned off in its options.
    pub buddy: bool,
    /// While a GPT dictation records, VoiceBuddy Cloud (when set up) shows
    /// the words heard so far; GPT still writes the text.
    pub live_words: bool,
    /// How OpenAI schedules each request.
    pub service_tier: GptServiceTier,
}

/// OpenAI's service tier for GPT dictation. Fast (the priority tier) answers
/// about twice as quickly and uses more of the ChatGPT plan's usage.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GptServiceTier {
    #[default]
    Fast,
    Standard,
}

impl GptServiceTier {
    pub const ALL: [Self; 2] = [Self::Fast, Self::Standard];

    /// The request's `service_tier`, as Codex sends it.
    pub fn request_value(self) -> &'static str {
        match self {
            Self::Fast => "priority",
            Self::Standard => "default",
        }
    }
}

impl Default for GptPreferences {
    fn default() -> Self {
        Self {
            connected: false,
            fallback: true,
            model: GPT_MODEL.into(),
            buddy: true,
            live_words: true,
            service_tier: GptServiceTier::Fast,
        }
    }
}

/// The model GPT dictation uses unless `gpt.model` names another.
pub const GPT_MODEL: &str = "gpt-6.3-astra";

/// A model ID as people write it: `gpt-6.3-astra` reads `GPT-6.3-Astra`.
pub fn model_name(id: &str) -> String {
    id.split('-')
        .map(|part| match part {
            "gpt" => "GPT".to_owned(),
            part => {
                let mut chars = part.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// Whether GPT dictation can run.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum GptSetup {
    /// The person hasn't connected their Codex sign-in.
    #[default]
    NotConnected,
    /// Connected, and Codex is signed in; `plan` is the ChatGPT plan's name.
    Ready { plan: Option<String> },
    /// Connected, but Codex isn't signed in with ChatGPT on this computer.
    SignedOut,
    /// Connected, but the sign-in expired. Opening Codex renews it.
    Expired,
}

/// Whether VoiceBuddy Cloud can run.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Setup {
    /// No configuration saved.
    #[default]
    Missing,
    /// A valid configuration is saved; the audio goes to `host`.
    Ready { host: String },
    /// The saved configuration can't be used, or the service refused it.
    Broken { reason: String },
}

/// A valid configuration the MouseVoice app saved. Offering it reads that app's
/// file; only the person's choice copies it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FoundConfig {
    pub path: std::path::PathBuf,
    pub host: String,
}

/// Why a dictation has no text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureReason {
    /// The network or the service could not be reached.
    Connection,
    /// The service did not answer in time.
    TimedOut,
    /// The service refused the configuration: another must be imported.
    Rejected,
    /// The service reported an error for this dictation.
    Service,
    /// VoiceBuddy Cloud isn't set up and no local model can take over.
    NotSetUp,
}

impl FailureReason {
    /// Whether sending the same audio again may succeed.
    pub fn retryable(self) -> bool {
        matches!(self, Self::Connection | Self::TimedOut | Self::Service)
    }
}

/// A dictation that failed after its automatic retry. Its audio is held in
/// memory only, until it is retried, dismissed, or expires.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FailedDictation {
    pub id: u64,
    pub audio_ms: u64,
    /// Who couldn't finish it.
    pub backend: DictationBackend,
    pub reason: FailureReason,
    /// GPT already stood in for VoiceBuddy Cloud and failed too.
    pub gpt_tried: bool,
    /// The last text the service showed, which may be pasted instead. Empty
    /// when it showed none.
    pub heard: String,
}

/// What the person chose for a failed dictation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailedAction {
    /// Send it to the service again.
    Retry,
    /// Transcribe it with GPT instead.
    RetryGpt,
    /// Transcribe it with the local model instead.
    RetryLocal,
    /// Paste the text the service last showed.
    PasteHeard,
    /// Forget it and its audio.
    Dismiss,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ids_read_as_people_write_them() {
        assert_eq!(model_name("gpt-6.3-astra"), "GPT-6.3-Astra");
        assert_eq!(model_name("gpt-7-mini"), "GPT-7-Mini");
    }

    #[test]
    fn the_backend_saves_as_a_snake_case_word() {
        assert_eq!(
            serde_json::to_string(&DictationBackend::Gpt).unwrap(),
            "\"gpt\""
        );
        assert_eq!(
            serde_json::from_str::<DictationBackend>("\"mouse_voice\"").unwrap(),
            DictationBackend::VoiceBuddy
        );
    }
}
