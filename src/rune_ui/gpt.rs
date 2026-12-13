//! GPT dictation in the window: connecting the person's Codex sign-in under
//! General's Speech choice, the switch that lets GPT stand in when
//! VoiceBuddy Cloud fails, and Buddy rules in its options. Connecting is the consent that audio goes to
//! OpenAI, so every way to it says so, and nothing connects by itself.

use rune::El;

use super::Ui;
use super::controls::{
    ButtonKind, CardRow, ModalWidth, Paint, button, card, described_row, icon_described_row,
    icon_toggle_row, modal_header, modal_panel_under, modal_sheet, toggle_row, value_button,
};
use super::icons::{REFRESH, SPARKLES};
use crate::desktop::i18n::{tr, tr_fill};
use crate::dictation::backend::{DictationBackend, GptSetup, Setup, model_name};
#[cfg(target_os = "macos")]
use crate::dictation::gpt as host;

/// Only macOS has GPT dictation; the panes draw it from fixtures everywhere.
#[cfg(not(target_os = "macos"))]
mod host {
    use super::GptSetup;

    pub(super) fn setup() -> GptSetup {
        GptSetup::NotConnected
    }

    pub(super) fn signed_in() -> bool {
        false
    }
}

#[derive(Default)]
pub(super) struct GptPane {
    pub(super) setup: GptSetup,
    #[cfg(target_os = "macos")]
    pub(super) rules: Option<Result<Vec<String>, &'static str>>,
    /// Today's and the last seven days' usage, read while the options are open.
    #[cfg(target_os = "macos")]
    pub(super) usage: Option<[crate::dictation::gpt::usage::Totals; 2]>,
    /// Connect found no ChatGPT sign-in in Codex.
    error: Option<String>,
    options_open: bool,
}

fn available(ui: &Ui) -> bool {
    ui.platform.caps.voice_buddy
}

/// The person chose GPT, whether or not it can run yet.
pub(super) fn chosen(ui: &Ui) -> bool {
    available(ui) && ui.settings.dictation_backend == DictationBackend::Gpt
}

/// Dictation goes through GPT now, so it needs no local model.
pub(super) fn in_effect(ui: &Ui) -> bool {
    chosen(ui) && matches!(ui.gpt.setup, GptSetup::Ready { .. })
}

/// Follows the connection and Codex's sign-in, which Codex renews on its own.
pub(super) fn poll(ui: &mut Ui) -> bool {
    if !available(ui) || !ui.live() {
        return false;
    }
    let setup = host::setup();
    if setup == ui.gpt.setup {
        return false;
    }
    ui.gpt.setup = setup;
    true
}

fn name(ui: &Ui) -> String {
    model_name(&ui.settings.gpt.model)
}

/// Under the choice of GPT: connecting it, or where it stands.
pub(super) fn status_row(ui: &Ui, p: Paint) -> CardRow {
    let name = name(ui);
    let enhanced = super::voice_buddy::in_effect(ui);
    let (title, copy, color, control) = match &ui.gpt.setup {
        GptSetup::NotConnected => (
            tr_fill("Connect {}", &name),
            ui.gpt.error.clone().unwrap_or_else(|| {
                if enhanced {
                    return tr("Dictate through your Codex sign-in. Your voice goes to OpenAI while you dictate.").to_owned();
                }
                format!(
                    "{} {}",
                    tr("Dictate through your Codex sign-in. Your voice goes to OpenAI while you dictate."),
                    super::voice_buddy::meanwhile(ui)
                )
            }),
            if ui.gpt.error.is_some() {
                p.danger()
            } else {
                p.muted()
            },
            button(p, "gpt-connect", tr("Connect"), ButtonKind::Primary, |ui: &mut Ui, _| {
                connect(ui)
            }),
        ),
        GptSetup::Ready { plan } => (
            name,
            match plan {
                Some(plan) => tr_fill(
                    "Uses your Codex sign-in ({}). Your voice goes to OpenAI while you dictate.",
                    plan,
                ),
                None => tr("Uses your Codex sign-in. Your voice goes to OpenAI while you dictate.")
                    .to_owned(),
            },
            p.muted(),
            value_button(
                p,
                "gpt-options",
                tr("Options"),
                tr("Options"),
                &rune_theme_opencode::icons::CHEVRON_RIGHT,
                open,
            ),
        ),
        GptSetup::SignedOut => (
            tr_fill("{} can't run", &name),
            tr("Codex isn't signed in with ChatGPT on this Mac.").to_owned(),
            p.danger(),
            disconnect_button(p),
        ),
        GptSetup::Expired => (
            tr_fill("{} can't run", &name),
            tr("Your Codex sign-in expired. Open Codex to renew it.").to_owned(),
            p.danger(),
            disconnect_button(p),
        ),
    };
    let (key, title) = if enhanced {
        ("enhanced-dictation", tr("Enhanced dictation"))
    } else {
        ("gpt", title.as_str())
    };
    icon_described_row(p, key, &SPARKLES, title, Some((copy, color)), control).into()
}

fn disconnect_button(p: Paint) -> El {
    button(
        p,
        "gpt-disconnect",
        tr("Disconnect"),
        ButtonKind::Secondary,
        |ui: &mut Ui, _| {
            ui.gpt.error = None;
            ui.gpt.options_open = false;
            ui.update(|settings| {
                settings.gpt.connected = false;
                if settings.dictation_backend == DictationBackend::Gpt {
                    settings.dictation_backend = DictationBackend::Local;
                }
            });
        },
    )
}

/// Connects only when Codex is signed in with ChatGPT here, so a connected
/// GPT always has a sign-in to use.
fn connect(ui: &mut Ui) {
    if !ui.live() {
        return;
    }
    if !host::signed_in() {
        ui.gpt.error = Some(tr("Sign in to Codex with ChatGPT on this Mac first.").to_owned());
        return;
    }
    ui.gpt.error = None;
    ui.update(|settings| {
        settings.gpt.connected = true;
        // When connecting from Enhanced dictation, Cloud stays the default.
        if settings.dictation_backend != DictationBackend::VoiceBuddy {
            settings.dictation_backend = DictationBackend::Gpt;
        }
    });
}

/// Under VoiceBuddy Cloud, once GPT is connected: whether GPT transcribes a
/// recording VoiceBuddy Cloud couldn't finish.
pub(super) fn fallback_row(ui: &Ui, p: Paint) -> Option<CardRow> {
    if !available(ui) || !ui.settings.gpt.connected {
        return None;
    }
    let on = ui.settings.gpt.fallback;
    Some(
        icon_toggle_row(
            p,
            "gpt-fallback",
            &REFRESH,
            &tr_fill("Fall back to {}", &name(ui)),
            tr("When VoiceBuddy Cloud can't finish a dictation, GPT transcribes the recording."),
            on,
            move |ui: &mut Ui| {
                ui.update(|settings| settings.gpt.fallback = !on);
            },
        )
        .into(),
    )
}

/// What a GPT failure reads as on the failure capsule.
pub(crate) fn reason_copy(reason: crate::dictation::backend::FailureReason) -> &'static str {
    use crate::dictation::backend::FailureReason;
    match reason {
        FailureReason::Connection => tr("Couldn't reach OpenAI"),
        FailureReason::TimedOut => tr("OpenAI didn't answer in time"),
        FailureReason::Rejected => tr("OpenAI refused the Codex sign-in"),
        FailureReason::Service => tr("GPT couldn't finish this one"),
        FailureReason::NotSetUp => tr("Connect GPT or set up a local model"),
    }
}

/// Opens the options sheet.
fn open(ui: &mut Ui) {
    super::settings::cancel_capture(ui);
    super::picker::close(ui);
    super::explainer::close(ui);
    super::sound_sets::close(ui);
    super::vocabulary::close(ui);
    super::voice_buddy::close(ui);
    ui.open = None;
    ui.gpt.options_open = true;
}

fn close(ui: &mut Ui) {
    ui.gpt.options_open = false;
}

/// The options sheet is up, so its Buddy rules follow the saved file.
pub(super) fn options_open(ui: &Ui) -> bool {
    ui.gpt.options_open
}

/// Once VoiceBuddy Cloud is set up: whether it shows a GPT recording's words
/// while it records.
fn live_words_row(ui: &Ui, p: Paint) -> Option<El> {
    if !matches!(ui.voice_buddy.setup, Setup::Ready { .. }) {
        return None;
    }
    let on = ui.settings.gpt.live_words;
    Some(toggle_row(
        p,
        "gpt-live-words",
        tr("Live words from VoiceBuddy Cloud"),
        tr("Shows the words as you speak. GPT still writes the text."),
        on,
        move |ui: &mut Ui| {
            ui.update(|settings| settings.gpt.live_words = !on);
        },
    ))
}

/// Buddy rules come on with GPT: one card with the switch, and the saved
/// rules under it while it's on.
#[cfg(target_os = "macos")]
fn buddy(ui: &Ui, p: Paint) -> El {
    let on = ui.settings.gpt.buddy;
    let switch = toggle_row(
        p,
        "gpt-buddy",
        tr("Buddy rules"),
        tr(
            "Say “Buddy” to edit a GPT dictation or teach a rule. Saved rules go to OpenAI with each GPT dictation.",
        ),
        on,
        move |ui: &mut Ui| {
            ui.update(|settings| settings.gpt.buddy = !on);
            if on {
                super::buddy_rule::dismiss();
            }
        },
    );
    let mut rows = vec![switch];
    if on {
        rows.extend(super::buddy_rule::rows(ui, p));
    }
    card(p, "gpt-buddy-card", rows)
}

/// The options sheet: the voice options GPT shares with VoiceBuddy Cloud,
/// and the sign-in behind it.
pub(super) fn modal(ui: &Ui, p: Paint) -> Option<[El; 2]> {
    let GptSetup::Ready { plan } = &ui.gpt.setup else {
        return None;
    };
    if !ui.gpt.options_open {
        return None;
    }
    let title = name(ui);
    let heading = modal_header(
        p,
        &title,
        &super::voice_buddy::audio_goes_to("OpenAI"),
        None,
    );
    let sign_in = described_row(
        p,
        "gpt-sign-in",
        tr("Codex sign-in"),
        plan.clone().map(|plan| (plan, p.muted())),
        disconnect_button(p),
    );
    let mut choices = super::voice_buddy::option_rows(ui, p);
    choices.extend(live_words_row(ui, p));
    let mut body = vec![card(p, "gpt-choices", choices)];
    #[cfg(target_os = "macos")]
    body.push(buddy(ui, p));
    body.push(super::gpt_usage::card_for(ui, p));
    body.push(card(p, "gpt-account", vec![sign_in]));
    let done = button(
        p,
        "gpt-done",
        tr("Done"),
        ButtonKind::Secondary,
        |ui: &mut Ui, _| close(ui),
    )
    .default_button();
    let panel = modal_panel_under(
        p,
        "gpt-sheet",
        &title,
        heading,
        ModalWidth::Medium,
        body,
        vec![
            button(
                p,
                "gpt-prompts",
                tr("Prompts"),
                ButtonKind::Secondary,
                |ui, _| super::prompts::open(ui),
            ),
            done,
        ],
    );
    Some(modal_sheet(p, "gpt", panel, close))
}

fn fixture(ui: &mut Ui, setup: GptSetup) {
    *ui = super::scenes::mac_fixture();
    ui.settings.dictation_backend = DictationBackend::Gpt;
    ui.settings.gpt.connected = setup != GptSetup::NotConnected;
    ui.gpt.setup = setup;
}

fn ready() -> GptSetup {
    GptSetup::Ready {
        plan: Some("ChatGPT Pro".into()),
    }
}

pub(super) fn connect_scene(ui: &mut Ui) {
    fixture(ui, GptSetup::NotConnected);
}

pub(super) fn ready_scene(ui: &mut Ui) {
    fixture(ui, ready());
}

/// GPT's options with VoiceBuddy Cloud also set up, so its live words show.
pub(super) fn options_scene(ui: &mut Ui) {
    ready_scene(ui);
    ui.voice_buddy.setup = super::voice_buddy::fixture_ready();
    ui.gpt.options_open = true;
    #[cfg(target_os = "macos")]
    {
        use crate::dictation::gpt::usage::Totals;
        ui.gpt.usage = Some([
            Totals {
                requests: 14,
                tokens: 9_412,
            },
            Totals {
                requests: 86,
                tokens: 61_830,
            },
        ]);
    }
}

pub(super) fn expired_scene(ui: &mut Ui) {
    fixture(ui, GptSetup::Expired);
}

/// VoiceBuddy Cloud chosen with GPT connected: the fallback switch shows.
pub(super) fn fallback_scene(ui: &mut Ui) {
    super::voice_buddy::ready_scene(ui);
    ui.settings.gpt.connected = true;
    ui.gpt.setup = ready();
}
