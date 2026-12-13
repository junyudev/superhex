//! Hands-free captures. Only a physical Tap start can arm the main (or
//! second) shortcut's enhanced gestures. Control, HUD and double-tap locks
//! stay plain.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Lock {
    Plain,
    Tapped {
        released: CaptureInstant,
        hold: bool,
    },
    HoldToFinish,
    Ending(CaptureInstant),
    Enhanced,
}

impl Lock {
    pub(super) fn tapped(
        trigger: Option<EnhancedTrigger>,
        start: CaptureInstant,
        released: CaptureInstant,
    ) -> Self {
        use EnhancedTrigger::*;
        let short = released.duration_since(start) < MINIMUM_HOLD_DURATION;
        match trigger {
            Some(Both | DoubleTap) if short => Self::Tapped {
                released,
                hold: trigger == Some(Both),
            },
            Some(Both | HoldToFinish) => Self::HoldToFinish,
            _ => Self::Plain,
        }
    }
}

impl DictationHotkey {
    pub fn set_enhanced_trigger(&mut self, trigger: Option<EnhancedTrigger>) {
        self.enhanced = trigger;
    }

    fn finish_action(&self) -> HotkeyAction {
        if matches!(self.state, State::Locked(Lock::Enhanced)) {
            return HotkeyAction::FinishEnhanced;
        }
        HotkeyAction::Finish
    }

    /// The first tap already started capture. A second press only changes
    /// the destination. A later press waits for release if it can be held.
    pub(super) fn press_locked(&mut self, lock: Lock, now: CaptureInstant) -> Option<HotkeyAction> {
        self.state = match lock {
            Lock::Tapped { released, .. }
                if now
                    .checked_duration_since(released)
                    .is_some_and(|elapsed| elapsed < DOUBLE_TAP_WINDOW) =>
            {
                State::Locked(Lock::Enhanced)
            }
            Lock::Tapped { hold: true, .. } | Lock::HoldToFinish => {
                State::Locked(Lock::Ending(now))
            }
            Lock::Ending(_) => return None,
            _ => {
                let action = self.finish_action();
                self.state = State::Dirty;
                return Some(action);
            }
        };
        None
    }

    /// Display only. The release's own clock decides even if input was queued.
    pub fn enhancement(&self, now: CaptureInstant) -> u8 {
        match self.state {
            State::Locked(Lock::Enhanced) => 100,
            State::Locked(Lock::Ending(at)) => {
                let held = now.duration_since(at);
                (held.as_millis() * 100 / MINIMUM_HOLD_DURATION.as_millis()).min(100) as u8
            }
            _ => 0,
        }
    }

    /// Recording hands-free: locked by a double tap, a Toggle release, or
    /// `hex dictation start`.
    pub fn is_locked(&self) -> bool {
        matches!(self.state, State::Locked(_))
    }

    /// Recording while the trigger is physically held (`State::Recording`).
    pub fn is_holding(&self) -> bool {
        matches!(self.state, State::Recording { .. })
    }

    /// Labs › Stop phrase: ends a hands-free capture as its finishing press
    /// does. No key is down when the words finish it, so the machine goes
    /// idle as the Caps Lock finish and a suspend leave it, rather than
    /// waiting on a stale-key recovery. A held press records on, and an idle
    /// machine does nothing.
    pub fn finish_hands_free(&mut self) -> Option<HotkeyAction> {
        if !self.is_locked() || matches!(self.state, State::Locked(Lock::Ending(_))) {
            return None;
        }
        let action = self.finish_action();
        self.state = State::IDLE;
        self.stale_keys_neutral_since = None;
        self.chord_break_at = None;
        self.cancel_confirm.ended();
        Some(action)
    }

    /// Locks an idle machine without a press, as a `hex dictation start`
    /// does: the next shortcut press finishes it, the same as a double-tap
    /// lock. Returns false while a press is in flight.
    pub fn lock(&mut self) -> bool {
        if !matches!(self.state, State::Idle { .. }) && !self.state.is_pending_gesture() {
            return false;
        }
        self.state = State::Locked(Lock::Plain);
        self.held.clear();
        self.stale_keys_neutral_since = None;
        self.chord_break_at = None;
        self.cancel_confirm.started(std::time::Instant::now());
        true
    }

    /// Transitions an actively held recording (`State::Recording`) into
    /// hands-free `State::Locked` so releasing the key keeps recording.
    /// Leaves `self.held` intact so the physical release is tracked normally.
    pub fn lock_active(&mut self) -> bool {
        if !matches!(self.state, State::Recording { .. }) {
            return false;
        }
        self.state = State::Locked(Lock::Plain);
        self.stale_keys_neutral_since = None;
        self.chord_break_at = None;
        self.cancel_confirm.started(std::time::Instant::now());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EnhancedTrigger::*;
    use HotkeyAction::*;

    fn at(ms: u64) -> CaptureInstant {
        CaptureInstant::from_nanos(ms * 1_000_000)
    }

    fn mouse(down: bool) -> InputEvent {
        InputEvent::Key {
            code: crate::app_settings::HotkeyKey::mouse_code(4).unwrap(),
            down,
            flags: 0,
        }
    }

    fn start(trigger: EnhancedTrigger) -> DictationHotkey {
        let key = crate::app_settings::NativeMouseButton { usage: 5 }.key();
        let binding = HotkeyBinding {
            modifiers: Default::default(),
            key,
        }
        .runtime();
        let mut hotkey = DictationHotkey::new(at(0), true, binding);
        hotkey.set_toggle(true);
        hotkey.set_enhanced_trigger(Some(trigger));
        hotkey.set_cancel(Some(HotkeyBinding::cancel_default().runtime()));
        assert_eq!(hotkey.process(mouse(true), at(0)), Some(Start));
        assert_eq!(hotkey.process(mouse(false), at(70)), None);
        hotkey
    }

    #[test]
    fn enhanced_double_tap_keeps_the_first_press_and_changes_only_one_clip() {
        for trigger in [Both, DoubleTap] {
            let mut key = start(trigger);
            assert_eq!(key.process(mouse(true), at(369)), None);
            assert_eq!(key.process(mouse(false), at(430)), None);
            assert_eq!(key.enhancement(at(510)), 100);
            assert_eq!(key.process(mouse(true), at(2000)), Some(FinishEnhanced));
            assert_eq!(key.process(mouse(false), at(2060)), None);
            assert_eq!(key.process(mouse(true), at(2090)), Some(Start));
            assert_eq!(key.process(mouse(false), at(2150)), None);
            assert_eq!(key.enhancement(at(2200)), 0);
            assert_eq!(key.finish_hands_free(), Some(Finish));
        }
    }

    #[test]
    fn enhanced_hold_uses_the_release_time_even_after_a_late_feedback_tick() {
        for (ms, expected) in [(299, Finish), (300, FinishEnhanced)] {
            let mut key = start(Both);
            assert_eq!(key.process(mouse(true), at(370)), None);
            assert_eq!(key.process(mouse(true), at(470)), None);
            assert_eq!(key.enhancement(at(520)), 50);
            assert_eq!(key.finish_hands_free(), None);
            assert_eq!(key.enhancement(at(990)), 100);
            assert_eq!(key.process(mouse(false), at(370 + ms)), Some(expected));
            assert!(!key.is_recording());
            assert_eq!(key.enhancement(at(1000)), 0);
        }
    }

    #[test]
    fn enhanced_gestures_respect_the_selected_trigger_and_cancellation() {
        let mut key = start(DoubleTap);
        assert_eq!(key.process(mouse(true), at(370)), Some(Finish));
        let mut key = start(HoldToFinish);
        assert_eq!(key.process(mouse(true), at(150)), None);
        assert_eq!(key.process(mouse(false), at(190)), Some(Finish));
        let mut key = start(Shortcut);
        assert_eq!(key.process(mouse(true), at(150)), Some(Finish));

        let mut key = start(Both);
        assert_eq!(key.process(mouse(true), at(500)), None);
        let escape = InputEvent::Key {
            code: ESCAPE_KEY_CODE,
            down: true,
            flags: 0,
        };
        assert_eq!(key.process(escape, at(830)), Some(CancelShortcut));
        assert_eq!(key.process(mouse(false), at(890)), None);
        assert_eq!(key.enhancement(at(900)), 0);
        assert!(!key.is_recording());
    }

    #[test]
    fn enhanced_gestures_leave_control_and_push_to_talk_captures_alone() {
        let mut key = start(Both);
        key.suspend();
        assert!(key.lock());
        assert_eq!(key.process(mouse(true), at(120)), Some(Finish));
        assert_eq!(key.process(mouse(false), at(800)), None);
        key.tap_or_hold = || true;
        assert_eq!(key.process(mouse(true), at(900)), Some(Start));
        assert_eq!(key.process(mouse(false), at(1400)), Some(Finish));
    }
}
