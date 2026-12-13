#[derive(Debug)]
pub struct Transcribed {
    pub model: Option<crate::transcription::models::TranscriptionModelId>,
    pub text: String,
    /// The language every piece of the clip was heard in; none for a stream.
    pub language: Option<String>,
    pub source: Source,
    /// Time from the finish request to the final text.
    pub finish_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    VoiceBuddy,
    /// GPT, for a dictation that chose it or one VoiceBuddy Cloud couldn't finish.
    Gpt,
    /// A completed edit. No downstream handler should interpret it as a command.
    BuddyEdit,
    Stream,
    /// Completed pause-separated chunks decoded offline during capture, joined
    /// with the final tail chunk at release.
    Chunked,
    Offline,
    /// The stream could not be used; the reason is logged with the result.
    Fallback(String),
}

impl Source {
    pub fn label(&self) -> &str {
        match self {
            Self::VoiceBuddy => "voice-buddy",
            Self::Gpt => "gpt",
            Self::BuddyEdit => "buddy-edit",
            Self::Stream => "stream",
            Self::Chunked => "chunked",
            Self::Offline => "offline",
            Self::Fallback(_) => "fallback",
        }
    }
}
