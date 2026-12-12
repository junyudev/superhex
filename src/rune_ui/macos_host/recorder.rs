use super::*;
/// What the panes say about direct mouse access.
pub(super) fn mouse_access_view() -> super::super::platform::MouseAccessView {
    use super::super::platform::{MouseAccessNeeded, MouseAccessView};
    use crate::suppression::mouse::{Access, MonitorStatus, status};
    let status = status();
    MouseAccessView {
        needed: match status.access {
            Access::Granted => None,
            Access::NotDetermined => Some(MouseAccessNeeded::Ask),
            Access::Denied => Some(MouseAccessNeeded::Settings),
        },
        shortcut_stopped: status.runtime == MonitorStatus::AccessRequired,
    }
}

/// Records chords from the window's keyboard events while Settings listens,
/// with the listener's event tap suspended. Removing the monitor ends it.
pub(super) struct ChordWatch {
    /// The monitor's chords, and the listener's microphone-key presses once
    /// they are read.
    pub(super) results: Receiver<Chord>,
    pub(super) sender: Sender<Chord>,
    /// The same recorder the monitor feeds, for presses the listener's session
    /// tap took instead (Labs › Microphone key alone).
    pub(super) capture: Rc<RefCell<ChordCapture>>,
    /// This watch's registration with the session tap's recorder feed.
    watching: u64,
    monitor: Retained<AnyObject>,
    _mouse: Recorder,
}

impl ChordWatch {
    pub(super) fn start(wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self> {
        crate::app_settings::set_hotkey_capture_active(true);
        // A press the listener took for an earlier watch is not this one's.
        crate::suppression::dictation_key::clear_captured();

        let (sender, results) = mpsc::channel();
        let chord_sender = sender.clone();
        // Labs › Left and right keys is read once, as recording starts.
        let capture = Rc::new(RefCell::new(ChordCapture::with_sides(
            crate::labs::sided_modifier_chords(),
        )));
        let mouse_sender = sender.clone();
        let mouse_wake = wake.clone();
        let mouse_capture = capture.clone();
        let mouse = Recorder::start(
            move |binding| {
                if mouse_sender.send(Chord::Captured(Ok(binding))).is_ok() {
                    mouse_wake();
                }
            },
            move |button, flags| {
                mouse_capture
                    .borrow_mut()
                    .mouse_down(button as isize, flags);
            },
        )
        .inspect_err(|_| crate::app_settings::set_hotkey_capture_active(false))?;
        let pending_mouse = mouse.pending_input();
        let watching = crate::suppression::dictation_key::watch(wake.clone());
        let events = capture.clone();
        let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit passes a live event for the handler's duration.
            let event_ref = unsafe { event.as_ref() };
            // NSEvent's flags carry the same device-dependent side bits, and
            // macOS's filter can rewrite a remapped Caps Lock there too.
            let flags = crate::app_settings::normalized_modifier_flags(
                event_ref.modifierFlags().bits() as u64,
                crate::suppression::physical_keys::snapshot(),
            );
            let chord = match event_ref.r#type() {
                NSEventType::KeyDown if event_ref.keyCode() == ESCAPE_KEY_CODE => events
                    .borrow_mut()
                    .key_down(ESCAPE_KEY_CODE, event_ref.isARepeat(), None, flags),
                _ if pending_mouse() => return event.as_ptr(),
                NSEventType::KeyDown => {
                    let characters = event_ref
                        .charactersIgnoringModifiers()
                        .map(|characters| characters.to_string());
                    events.borrow_mut().key_down(
                        event_ref.keyCode(),
                        event_ref.isARepeat(),
                        characters.as_deref(),
                        flags,
                    )
                }
                NSEventType::FlagsChanged => events.borrow_mut().flags_changed(flags),
                // Key releases still reach the window so its key state
                // stays balanced.
                _ => return event.as_ptr(),
            };
            if let Some(chord) = chord
                && sender.send(chord).is_ok()
            {
                wake();
            }
            std::ptr::null_mut()
        });
        // SAFETY: the block lives as long as AppKit retains it; the monitor
        // is removed on drop, on the main thread that installed it.
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::KeyDown | NSEventMask::FlagsChanged,
                &block,
            )
        };
        match monitor {
            Some(monitor) => Ok(Self {
                results,
                sender: chord_sender,
                capture,
                watching,
                monitor,
                _mouse: mouse,
            }),
            None => {
                crate::suppression::dictation_key::stop_watching(watching);
                crate::app_settings::set_hotkey_capture_active(false);
                Err(eyre!("could not watch the keyboard to record a shortcut"))
            }
        }
    }
}

impl Drop for ChordWatch {
    fn drop(&mut self) {
        // SAFETY: the monitor came from addLocalMonitor on this thread.
        unsafe { NSEvent::removeMonitor(&self.monitor) };
        crate::suppression::dictation_key::stop_watching(self.watching);
        crate::suppression::dictation_key::clear_captured();
        crate::app_settings::set_hotkey_capture_active(false);
    }
}
