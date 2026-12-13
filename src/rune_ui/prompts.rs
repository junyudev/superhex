//! The same built-in text drives both the editor and the next model call.
//! Restore only changes the draft. Saving the default clears the override.
use rune::{El, TextEdit, text};
use rune_kit::TextArea;

use super::Ui;
use super::controls::{
    ButtonKind, ModalWidth, Paint, button, button_enabled, card, described_row, modal_header,
    modal_panel, modal_panel_under, modal_scroll_body, modal_sheet, value_button,
};
use crate::desktop::i18n::tr;
use crate::prompts::{MAX_BYTES, Prompt};

#[derive(Default)]
pub(super) struct Editor {
    open: bool,
    active: Option<Prompt>,
    previous: Option<String>,
    draft: TextEdit,
    error: Option<&'static str>,
}

pub(super) fn open(ui: &mut Ui) {
    ui.open = None;
    ui.prompts = Editor {
        open: true,
        ..Default::default()
    };
}

fn select(ui: &mut Ui, prompt: Prompt) {
    let previous = if ui.live() { prompt.custom() } else { Ok(None) };
    let Ok(previous) = previous else {
        ui.prompts.error = Some("Couldn’t read this prompt");
        return;
    };
    let draft = previous
        .clone()
        .unwrap_or_else(|| prompt.original(ui.settings.voice_buddy));
    ui.prompts = Editor {
        open: true,
        active: Some(prompt),
        previous,
        draft: TextEdit::new(draft),
        error: None,
    };
}

fn save(ui: &mut Ui, prompt: Prompt) {
    let value = &ui.prompts.draft.text;
    let custom = (value != &prompt.original(ui.settings.voice_buddy)).then_some(value.as_str());
    if ui.live() && prompt.save(ui.prompts.previous.as_deref(), custom).is_err() {
        ui.prompts.error = Some("Couldn’t save. Reopen the prompt to check for changes.");
        return;
    }
    open(ui);
}

fn error(p: Paint, message: &'static str) -> El {
    text(tr(message))
        .key("prompt-error")
        .color(p.danger())
        .font(p.description())
        .wrap()
}

fn edit(ui: &Ui, p: Paint, prompt: Prompt) -> [El; 2] {
    let editor = &ui.prompts;
    let title = tr(prompt.label());
    let original = prompt.original(ui.settings.voice_buddy);
    let value = &editor.draft.text;
    let default = *value == original;
    let changed = editor.previous.as_deref().unwrap_or(&original) != value
        || default && editor.previous.is_some();
    let invalid = value.trim().is_empty() || value.len() > MAX_BYTES;
    let restore = button_enabled(
        p,
        "prompt-restore",
        tr("Restore default"),
        ButtonKind::Secondary,
        !default,
        move |ui, _| {
            ui.prompts.draft = TextEdit::new(prompt.original(ui.settings.voice_buddy));
            ui.prompts.error = None;
        },
    );
    let heading = modal_header(
        p,
        title,
        if default { tr("Default") } else { tr("Custom") },
        Some(restore),
    );
    let mut body = vec![
        TextArea::new(&editor.draft)
            .label(title)
            .rows(15)
            .width(None)
            .wrap_anywhere()
            .invalid(invalid)
            .return_inserts_newline(true)
            .on_edit(|ui: &mut Ui| &mut ui.prompts.draft)
            .build(p.k)
            .key("prompt-text"),
    ];
    if value.len() > MAX_BYTES {
        body.push(error(p, "Keep the prompt under 64 KB"));
    } else if let Some(message) = editor.error {
        body.push(error(p, message));
    }
    let footer = vec![
        button(
            p,
            "prompt-cancel",
            tr("Cancel"),
            ButtonKind::Secondary,
            |ui, _| open(ui),
        ),
        button_enabled(
            p,
            "prompt-save",
            tr("Save"),
            ButtonKind::Primary,
            changed && !invalid,
            move |ui, _| save(ui, prompt),
        ),
    ];
    let panel = modal_panel_under(
        p,
        "prompt-sheet",
        title,
        heading,
        ModalWidth::Wide,
        vec![modal_scroll_body(p, "prompt-scroll", body)],
        footer,
    );
    modal_sheet(p, "prompt", panel, open)
}

fn close(ui: &mut Ui) {
    ui.prompts = Editor::default();
}

pub(super) fn modal(ui: &Ui, p: Paint) -> Option<[El; 2]> {
    if !ui.prompts.open {
        return None;
    }
    if let Some(prompt) = ui.prompts.active {
        return Some(edit(ui, p, prompt));
    }
    let rows = Prompt::ALL
        .iter()
        .map(|&prompt| {
            let title = tr(prompt.label());
            described_row(
                p,
                prompt.file(),
                title,
                None,
                value_button(
                    p,
                    &format!("open-{}", prompt.file()),
                    title,
                    tr("Edit"),
                    &rune_theme_opencode::icons::CHEVRON_RIGHT,
                    move |ui| select(ui, prompt),
                ),
            )
        })
        .collect();
    let mut body = vec![card(p, "prompts", rows)];
    if let Some(message) = ui.prompts.error {
        body.push(error(p, message));
    }
    let panel = modal_panel(
        p,
        "prompts-sheet",
        tr("Prompts"),
        ModalWidth::Medium,
        vec![modal_scroll_body(p, "prompts-scroll", body)],
        vec![button(
            p,
            "prompts-done",
            tr("Done"),
            ButtonKind::Secondary,
            |ui, _| close(ui),
        )],
    );
    Some(modal_sheet(p, "prompts", panel, close))
}

pub(super) fn list_scene(ui: &mut Ui) {
    super::gpt::ready_scene(ui);
    open(ui);
}

pub(super) fn edit_scene(ui: &mut Ui) {
    list_scene(ui);
    select(ui, Prompt::ALL[0]);
}
