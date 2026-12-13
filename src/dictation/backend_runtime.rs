//! macOS runtime choices for the dictation backend; no window pane code.
use super::runtime::Runtime;
use super::*;

pub(crate) fn open_settings() {
    with_window(|window| show(window, Destination::Settings));
}
impl Pump {
    /// The menu bar's choice of a cloud backend. One that can't run yet opens
    /// Settings, where it is set up, instead of choosing it silently.
    pub(super) fn select_cloud(&mut self, backend: crate::dictation::backend::DictationBackend) {
        use crate::dictation::backend::{DictationBackend, Setup};
        let ready = match backend {
            DictationBackend::VoiceBuddy => {
                matches!(crate::dictation::voice_buddy::setup(), Setup::Ready { .. })
            }
            DictationBackend::Gpt => crate::dictation::gpt::ready(),
            DictationBackend::Local => false,
        };
        if !ready {
            show(&self.window, Destination::Settings);
            return;
        }
        self.runtime_cancel();
        if let Ok(previous) = AppSettings::load() {
            let mut settings = previous.clone();
            settings.dictation_backend = backend;
            if previous.update(&settings).is_ok() {
                let _ = self.runtime.send(Request::ReloadSettings);
            }
        }
    }
}

impl Runtime {
    /// A newer backend choice supersedes a model preparation just like a
    /// newer model does. Selecting Local warms through the listener revision.
    pub(super) fn reconcile_backend(&mut self, settings: &AppSettings) {
        use crate::dictation::backend::DictationBackend;
        if settings.dictation_backend == DictationBackend::Local
            || self.settings.dictation_backend != DictationBackend::Local
        {
            return;
        }
        self.manual_choice();
        self.preparation.cancel();
    }
}
