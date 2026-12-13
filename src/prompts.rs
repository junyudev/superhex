//! Editable model instructions. Each call reads its own override, so a saved
//! edit takes effect on the next request. Runtime data never enters the editor.
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::dictation::backend::VoiceBuddyPreferences;

pub(crate) const MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Prompt {
    #[cfg(target_os = "macos")]
    Dictation,
    #[cfg(target_os = "macos")]
    Buddy,
    Rewrite,
    #[cfg(target_os = "macos")]
    Cleanup,
    #[cfg(target_os = "macos")]
    Neutral,
    #[cfg(target_os = "macos")]
    Coding,
    Notes,
    Title,
    Chapters,
    Refine,
}

impl Prompt {
    pub(crate) const ALL: &[Self] = &[
        #[cfg(target_os = "macos")]
        Self::Dictation,
        #[cfg(target_os = "macos")]
        Self::Buddy,
        Self::Rewrite,
        #[cfg(target_os = "macos")]
        Self::Cleanup,
        #[cfg(target_os = "macos")]
        Self::Neutral,
        #[cfg(target_os = "macos")]
        Self::Coding,
        Self::Notes,
        Self::Title,
        Self::Chapters,
        Self::Refine,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            #[cfg(target_os = "macos")]
            Self::Dictation => "GPT dictation",
            #[cfg(target_os = "macos")]
            Self::Buddy => "Buddy rules",
            Self::Rewrite => "OpenCode rewrite",
            #[cfg(target_os = "macos")]
            Self::Cleanup => "Clean up with Apple Intelligence",
            #[cfg(target_os = "macos")]
            Self::Neutral => "Neutral voice",
            #[cfg(target_os = "macos")]
            Self::Coding => "Rewrite as a prompt",
            Self::Notes => "Meeting summary",
            Self::Title => "Meeting title",
            Self::Chapters => "Live chapters",
            Self::Refine => "Final chapters",
        }
    }

    pub(crate) fn file(self) -> &'static str {
        match self {
            #[cfg(target_os = "macos")]
            Self::Dictation => "gpt-instructions.md",
            #[cfg(target_os = "macos")]
            Self::Buddy => "buddy-instructions.md",
            Self::Rewrite => "opencode-rewrite.md",
            #[cfg(target_os = "macos")]
            Self::Cleanup => "apple-cleanup.md",
            #[cfg(target_os = "macos")]
            Self::Neutral => "neutral-voice.md",
            #[cfg(target_os = "macos")]
            Self::Coding => "prompt-rewrite.md",
            Self::Notes => "meeting-summary.md",
            Self::Title => "meeting-title.md",
            Self::Chapters => "live-chapters.md",
            Self::Refine => "final-chapters.md",
        }
    }

    fn path(self) -> io::Result<PathBuf> {
        crate::app_paths::personal_commands_workspace()
            .map(|dir| dir.join(self.file()))
            .map_err(|_| io::Error::other("config folder unavailable"))
    }

    pub(crate) fn original(self, _voice: VoiceBuddyPreferences) -> String {
        use crate::{dictation, meeting};
        match self {
            #[cfg(target_os = "macos")]
            Self::Dictation => return dictation::gpt::prompt::instructions(_voice, &[]),
            #[cfg(target_os = "macos")]
            Self::Buddy => dictation::gpt::buddy::INSTRUCTIONS,
            Self::Rewrite => dictation::processor::PROTOCOL_PROMPT,
            #[cfg(target_os = "macos")]
            Self::Cleanup => dictation::apple_cleanup::INSTRUCTIONS,
            #[cfg(target_os = "macos")]
            Self::Neutral => dictation::neutral_voice::INSTRUCTIONS,
            #[cfg(target_os = "macos")]
            Self::Coding => dictation::prompt_rewrite::INSTRUCTIONS,
            Self::Notes => meeting::notes::NOTES_INSTRUCTIONS,
            Self::Title => meeting::notes::TITLE_INSTRUCTIONS,
            Self::Chapters => meeting::chapters::INSTRUCTIONS,
            Self::Refine => meeting::chapters::REFINE_INSTRUCTIONS,
        }
        .to_owned()
    }

    pub(crate) fn current(self, voice: VoiceBuddyPreferences) -> String {
        self.custom()
            .ok()
            .flatten()
            .unwrap_or_else(|| self.original(voice))
    }

    pub(crate) fn text(self) -> String {
        self.current(VoiceBuddyPreferences::default())
    }

    pub(crate) fn custom(self) -> io::Result<Option<String>> {
        if cfg!(test) {
            return Ok(None);
        }
        read(&self.path()?)
    }

    pub(crate) fn save(self, previous: Option<&str>, edit: Option<&str>) -> io::Result<()> {
        save(&self.path()?, previous, edit)
    }
}

fn read(path: &Path) -> io::Result<Option<String>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("expected a prompt file"));
    }
    let mut text = String::new();
    file.take(MAX_BYTES as u64 + 1).read_to_string(&mut text)?;
    if text.len() > MAX_BYTES {
        return Err(io::Error::other("prompt too large"));
    }
    Ok((!text.trim().is_empty()).then_some(text))
}

fn save(path: &Path, previous: Option<&str>, edit: Option<&str>) -> io::Result<()> {
    if read(path)?.as_deref() != previous {
        return Err(io::Error::other("prompt changed outside the editor"));
    }
    // Empty overrides select the dynamic default, including future option changes.
    let text = edit.unwrap_or_default();
    if text.len() > MAX_BYTES || edit.is_some_and(|s| s.trim().is_empty()) {
        return Err(io::Error::other("invalid prompt"));
    }
    std::fs::create_dir_all(path.parent().unwrap())?;
    crate::durable::write_private(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_follows_new_defaults_and_edits_cannot_clobber_external_changes() {
        let path = std::env::temp_dir().join(format!("buddy-prompt-{}.md", std::process::id()));
        save(&path, None, Some("First")).unwrap();
        assert_eq!(read(&path).unwrap().as_deref(), Some("First"));
        std::fs::write(&path, "外部修改").unwrap();
        assert!(save(&path, Some("First"), None).is_err());
        assert_eq!(read(&path).unwrap().as_deref(), Some("外部修改"));
        save(&path, Some("外部修改"), None).unwrap();
        assert!(read(&path).unwrap().is_none());
        assert!(save(&path, None, Some(&"a".repeat(MAX_BYTES + 1))).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
