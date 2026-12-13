//! The Speech Model menu's cloud choices above the local models: VoiceBuddy
//! Cloud and GPT. Each is checked while dictation goes through it; choosing
//! one that can't run yet opens Settings (`Pump::select_cloud`).
use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

use super::StatusItemTarget;
use super::items::add_item;
use crate::dictation::backend::DictationBackend;

pub(super) struct Clouds {
    voice_buddy: Retained<NSMenuItem>,
    gpt: Retained<NSMenuItem>,
}

impl Clouds {
    pub(super) fn add(menu: &NSMenu, target: &StatusItemTarget, mtm: MainThreadMarker) -> Self {
        let voice_buddy = add_item(
            menu,
            target,
            "VoiceBuddy Cloud",
            sel!(selectVoiceBuddy:),
            mtm,
        );
        let gpt = add_item(
            menu,
            target,
            &crate::dictation::gpt::name(),
            sel!(selectGpt:),
            mtm,
        );
        Self { voice_buddy, gpt }
    }

    /// Checks the one in effect; the model's name follows `gpt.model`.
    pub(super) fn show(&self, backend: DictationBackend) {
        for (item, own) in [
            (&self.voice_buddy, DictationBackend::VoiceBuddy),
            (&self.gpt, DictationBackend::Gpt),
        ] {
            item.setState(isize::from(backend == own));
            item.setEnabled(backend != own);
        }
        self.gpt
            .setTitle(&NSString::from_str(&crate::dictation::gpt::name()));
    }
}
