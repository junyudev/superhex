//! A gesture on the main Tap shortcut, or an independent GPT shortcut.
use super::*;
use crate::app_settings::EnhancedTrigger::{self, *};
use crate::dictation::backend::GptSetup;
use crate::rune_ui::{gpt, voice_buddy};

pub(super) fn rows(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> Vec<CardRow> {
    if !voice_buddy::in_effect(ui) || !crate::labs::Feature::EnhancedDictation.on(&ui.settings) {
        return Vec::new();
    }
    if !matches!(ui.gpt.setup, GptSetup::Ready { .. }) {
        return vec![gpt::status_row(ui, p)];
    }
    let choice = ui.settings.labs.enhanced_trigger;
    let title = tr("Enhanced dictation");
    let picker = pick_select(
        ui,
        p,
        "enhanced-dictation",
        title,
        vec![
            tr("Double-tap or hold"),
            tr("Double-tap to start"),
            tr("Hold to finish"),
            tr("Separate shortcut"),
        ],
        EnhancedTrigger::ALL
            .iter()
            .position(|&trigger| trigger == choice)
            .unwrap_or_default(),
        |ui, index| {
            let Some(&trigger) = EnhancedTrigger::ALL.get(index) else {
                return;
            };
            s::cancel_capture(ui);
            ui.update(|settings| settings.labs.enhanced_trigger = trigger);
        },
        layer,
    );
    let hint = if ui.settings.enhanced_trigger().is_none() {
        Some((
            tr("Set Shortcut mode to Tap to use gestures").to_owned(),
            p.warning(),
        ))
    } else if choice == Both {
        Some((
            tr("Double-tap to start or hold to finish with GPT").to_owned(),
            p.muted(),
        ))
    } else if choice == Shortcut {
        None
    } else {
        Some((tr("GPT dictation").to_owned(), p.muted()))
    };
    let mut rows =
        vec![icon_described_row(p, "enhanced-dictation", &SPARKLES, title, hint, picker).into()];
    if choice == Shortcut {
        let conflict = ui
            .settings
            .enhanced_dictation_hotkey
            .as_ref()
            .is_some_and(|key| {
                ui.settings
                    .hotkey_in_use(crate::app_settings::HotkeySlot::EnhancedDictation, key)
            });
        rows.extend(shortcut_rows(
            ui,
            p,
            "enhanced-shortcut",
            &KEYBOARD,
            tr("GPT dictation"),
            ShortcutTarget::EnhancedDictation,
            conflict.then(|| tr("Already in use")),
        ));
    }
    rows
}

pub(in crate::rune_ui) fn scene(ui: &mut Ui) {
    gpt::fallback_scene(ui);
    ui.settings.labs.enhanced_dictation = true;
    ui.settings.shortcut_mode = crate::dictation::ShortcutMode::Toggle;
    ui.settings.dictation_hotkey = crate::app_settings::HotkeyBinding {
        key: crate::app_settings::NativeMouseButton { usage: 5 }.key(),
        modifiers: Default::default(),
    };
}

pub(in crate::rune_ui) fn menu_scene(ui: &mut Ui) {
    scene(ui);
    ui.open = Some(Menu::Pick("enhanced-dictation"));
}

pub(in crate::rune_ui) fn shortcut_scene(ui: &mut Ui) {
    scene(ui);
    ui.settings.labs.enhanced_trigger = Shortcut;
    ui.settings.enhanced_dictation_hotkey = Some(crate::app_settings::HotkeyBinding {
        key: crate::app_settings::HotkeyKey::mouse(3),
        modifiers: Default::default(),
    });
}
