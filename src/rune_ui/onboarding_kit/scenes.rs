//! The first run's scenes: the tour state a scene starts from, then the
//! first run played to a page.

use super::super::{Ui, onboarding};
use super::live::Page;

/// The tour state a Linux first-run scene starts from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::rune_ui) enum FirstRun {
    /// Nothing installed; the recommended model just started downloading.
    Fresh,
    /// The download is a third of the way.
    Downloading,
    /// The download stopped.
    Failed,
    /// The model is installed.
    Ready,
    /// The model is installed, and the desktop asks before Hex's first
    /// paste (GNOME and KDE on Wayland).
    PasteAccess,
}

pub(in crate::rune_ui) fn first_run(ui: &mut Ui, state: FirstRun, page: Page) {
    *ui = super::super::portal_fixture();
    // The local model step as it is where VoiceBuddy Cloud isn't offered;
    // the speech list that leads with it is the same window on every OS
    // (`mac-onboarding-voice-buddy`).
    ui.platform.caps.voice_buddy = false;
    onboarding::fixture(ui, crate::desktop::onboarding::Step::Setup, true);
    match state {
        FirstRun::Fresh => onboarding::set_downloaded(ui, 8),
        FirstRun::Downloading => onboarding::set_downloaded(ui, 31),
        FirstRun::Failed => {
            if let Some(view) = &mut ui.view {
                view.transcription.preparing = None;
                view.transcription.error = Some("The connection was reset.".into());
            }
        }
        FirstRun::Ready | FirstRun::PasteAccess => {
            ui.picker.installed = Some(vec![ui.settings.transcription.model]);
            if let Some(view) = &mut ui.view {
                view.transcription.preparing = None;
            }
        }
    }
    if state == FirstRun::PasteAccess {
        ui.platform.paste = Some(super::super::paste_access::PasteAccess::Ask);
    }
    onboarding::poll(ui);
    super::live::fixture(ui, page);
}

pub(in crate::rune_ui) fn mac_first_run(ui: &mut Ui, step: onboarding::MacStep, page: Page) {
    *ui = super::super::mac_fixture();
    // These scenes follow the person who chose the recommended local model.
    ui.found.picked = Some(1);
    onboarding::mac_fixture(ui, step);
    super::live::fixture(ui, page);
}

pub(in crate::rune_ui) fn cloud(ui: &mut Ui, found: bool) {
    *ui = super::super::mac_fixture();
    super::super::voice_buddy::fixture(ui, crate::dictation::backend::Setup::Missing, found);
    onboarding::mac_fixture(ui, onboarding::MacStep::Setup);
    super::live::fixture(ui, Page::Download);
}
