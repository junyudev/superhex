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
    #[cfg(target_os = "macos")]
    VoiceBuddy,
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
            #[cfg(target_os = "macos")]
            Self::VoiceBuddy => "voice-buddy",
            Self::Stream => "stream",
            Self::Chunked => "chunked",
            Self::Offline => "offline",
            Self::Fallback(_) => "fallback",
        }
    }
}
