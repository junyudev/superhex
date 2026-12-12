//! Presentation only. Keep the English lookup keys, protocol and user data intact.
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Match Latin words even beside Japanese and Chinese text. Keep file names,
/// module specifiers, URLs and the Annotate skill's identifier intact. Hex's
/// download page (`anoma.ly/hex`) and agent skill (`/skill.md`) are
/// VoiceBuddy's; its other docs below it stay.
pub(crate) fn text(input: &str) -> Cow<'_, str> {
    static PAGE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"anoma\.ly/hex(?-u:\b)(/skill\.md|/)?").unwrap());
    if !input.contains("ex") {
        return Cow::Borrowed(input);
    }
    let words = words(input);
    if !words.contains("anoma.ly/hex") {
        return words;
    }
    let page = PAGE.replace_all(&words, |caps: &regex::Captures<'_>| {
        match caps.get(1).map(|path| path.as_str()) {
            None => "voicebuddy.jyu.app",
            Some("/skill.md") => "voicebuddy.jyu.app/skill.md",
            Some(_) => &caps[0],
        }
        .to_owned()
    });
    Cow::Owned(page.into_owned())
}

fn words(input: &str) -> Cow<'_, str> {
    static WORD: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?-u:\b)[Hh]ex(?-u:\b)").unwrap());
    WORD.replace_all(input, |caps: &regex::Captures<'_>| {
        let word = caps.get(0).unwrap();
        if word.as_str() == "Hex" {
            return "VoiceBuddy";
        }
        let before = &input[..word.start()];
        let after = &input[word.end()..];
        if before.ends_with("/bin/") || before.ends_with("/MacOS/") || before.ends_with("/.config/")
        {
            return "voicebuddy";
        }
        if before.ends_with(['@', '/'])
            || [
                ".config",
                ".d.ts",
                "-annotate",
                " color",
                " code",
                " digits",
            ]
            .iter()
            .any(|s| after.starts_with(s))
        {
            return "hex";
        }
        "voicebuddy"
    })
}

/// Only UI templates need process-lifetime storage for tr's borrowed result.
/// Never intern CLI output or interpolated values.
pub(crate) fn label(input: &str) -> &str {
    static LABELS: LazyLock<Mutex<HashMap<String, &'static str>>> = LazyLock::new(Default::default);
    if !input.contains("Hex") && !input.contains("hex") {
        return input;
    }
    let mut labels = LABELS.lock().unwrap();
    if let Some(label) = labels.get(input) {
        return label;
    }
    let Cow::Owned(label) = text(input) else {
        return input;
    };
    let label: &'static str = label.leak();
    labels.insert(input.into(), label);
    label
}

pub(crate) fn clap_exit<T>(error: clap::Error) -> T {
    let rendered = error.to_string();
    let message = text(&rendered);
    if error.use_stderr() {
        eprint!("{message}");
    } else {
        print!("{message}");
    }
    std::process::exit(error.exit_code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::i18n::{tr, tr_fill, tr_named};

    #[test]
    fn branding_follows_translation_lookup() {
        crate::desktop::i18n::apply(Some("de"));
        assert_eq!(tr("Pause Hex"), "VoiceBuddy pausieren");
    }

    #[test]
    fn brand_copy_preserves_identifiers_and_template_arguments() {
        assert_eq!(
            tr("Hex's Hexagon · 打开Hex。"),
            "VoiceBuddy's Hexagon · 打开VoiceBuddy。"
        );
        assert_eq!(
            text("/Applications/Hex.app/Contents/MacOS/hex ~/.config/hex/hex.config.ts"),
            "/Applications/VoiceBuddy.app/Contents/MacOS/voicebuddy ~/.config/voicebuddy/hex.config.ts"
        );
        assert_eq!(tr_fill("Hex: {}", "Hex"), "VoiceBuddy: Hex");
        assert_eq!(tr_named("Hex {name}", &[("name", "hex")]), "VoiceBuddy hex");
        assert_eq!(
            text(
                "the hex commands: hex dictation cancel, hex.config.ts, @hex/commands, HEX_TEST_BUILD, anoma.ly/hex"
            ),
            "the voicebuddy commands: voicebuddy dictation cancel, hex.config.ts, @hex/commands, HEX_TEST_BUILD, voicebuddy.jyu.app"
        );
        assert_eq!(
            text("Install Hex from anoma.ly/hex. Read https://anoma.ly/hex/skill.md"),
            "Install VoiceBuddy from voicebuddy.jyu.app. Read https://voicebuddy.jyu.app/skill.md"
        );
        assert_eq!(
            text("See https://anoma.ly/hex/docs/transforms"),
            "See https://anoma.ly/hex/docs/transforms"
        );
    }
}
