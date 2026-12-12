//! A mouse button read from the HID Button page, for buttons macOS doesn't
//! deliver as ordinary mouse events. It names the button, not the mouse: the
//! same Mouse 5 works on any physical pointer, so a mouse that changes its
//! product ID between cable, receiver and Bluetooth keeps its shortcut.

use super::*;

/// Saved as `{"usage": 5}`. Older settings also carry the `vendor` and
/// `product` they were recorded on; they read the same and are dropped on save.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct NativeMouseButton {
    pub usage: u16,
}

impl NativeMouseButton {
    /// The standard path and native path share the same logical button code.
    pub fn key(self) -> Option<HotkeyKey> {
        let mut key = HotkeyKey::mouse(self.usage.checked_sub(1)?)?;
        if self.usage < 3 {
            return None;
        }
        key.native_mouse = Some(self);
        Some(key)
    }

    /// `mouse5@native`, or the older `mouse5@<vendor>:<product>`, which names
    /// the same button.
    pub fn parse(name: &str) -> Option<HotkeyKey> {
        let (button, source) = name.split_once('@')?;
        let legacy = source.split_once(':').is_some_and(|(vendor, product)| {
            vendor.parse::<u16>().is_ok() && product.parse::<u16>().is_ok()
        });
        if source != "native" && !legacy {
            return None;
        }
        Self {
            usage: HotkeyKey::mouse_number(button)?,
        }
        .key()
    }
}

impl HotkeyKey {
    /// Reject metadata on keyboard codes, primary clicks, and mismatched usages.
    pub(super) fn validate_native_mouse(&self) -> Result<(), String> {
        let Some(native) = self.native_mouse else {
            return Ok(());
        };
        let expected = native
            .key()
            .ok_or("native mouse usage must be 3 through 32")?;
        if self.code != expected.code || self.label != expected.label {
            return Err("native mouse identity must match its Mouse key".into());
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
static HAS_NATIVE_MOUSE: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
static NATIVE_MOUSE: RwLock<Vec<(NativeMouseButton, RuntimeHotkey)>> = RwLock::new(Vec::new());

#[cfg(target_os = "macos")]
pub(super) fn apply(settings: &AppSettings) {
    let bindings: Vec<_> = HotkeySlot::all_in(settings)
        .filter_map(|slot| slot.get(settings))
        .filter_map(|binding| Some((binding.key.as_ref()?.native_mouse?, binding.runtime())))
        .collect();
    let present = !bindings.is_empty();
    *NATIVE_MOUSE
        .write()
        .unwrap_or_else(|error| error.into_inner()) = bindings;
    HAS_NATIVE_MOUSE.store(present, Ordering::Release);
}

/// Only active native bindings reach the OS monitor. The ordinary runtime chord
/// stays unchanged, so keyboard matching and its consumers need no HID knowledge.
#[cfg(target_os = "macos")]
pub fn native_mouse_bindings() -> Vec<NativeMouseButton> {
    if !HAS_NATIVE_MOUSE.load(Ordering::Acquire) {
        return Vec::new();
    }
    let hotkeys = runtime_hotkeys();
    let active: Vec<_> = hotkeys
        .all()
        .into_iter()
        .chain([hotkeys.cancel])
        .flatten()
        .collect();
    NATIVE_MOUSE
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .iter()
        .filter_map(|(native, binding)| active.contains(binding).then_some(*native))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mouse_chords_round_trip_without_changing_older_readers_keys() {
        let native = NativeMouseButton { usage: 5 };
        let binding = HotkeyBinding {
            modifiers: HotkeyModifiers::option(),
            key: native.key(),
        };
        let value = serde_json::to_value(&binding).unwrap();
        assert_eq!(
            serde_json::from_value::<HotkeyBinding>(value.clone()).unwrap(),
            binding
        );
        let option = if cfg!(target_os = "macos") {
            "⌥"
        } else {
            "Alt"
        };
        assert_eq!(binding.keycaps(), [option, "Mouse 5"]);
        assert_eq!(
            binding.runtime().key_code,
            binding.key.as_ref().map(|key| key.code)
        );
        #[derive(Deserialize)]
        struct OlderKey {
            code: u16,
            label: String,
        }
        let old: OlderKey = serde_json::from_value(value["keys"][1].clone()).unwrap();
        assert_eq!(old.code, HotkeyKey::mouse(4).unwrap().code);
        assert_eq!(old.label, "Mouse 5");
        let legacy = serde_json::json!({ "modifiers": {"option": true}, "key": {"code": old.code, "label": old.label} });
        let old_binding: HotkeyBinding = serde_json::from_value(legacy).unwrap();
        assert_eq!(old_binding.key.as_ref().unwrap().native_mouse, None);
        assert!(binding.overlaps(&old_binding));
    }

    /// A mouse that changes its product ID between cable and wireless (or a
    /// second mouse) presses the same shortcut: older settings recorded on one
    /// device read as the button alone.
    #[test]
    fn a_native_button_is_the_same_on_every_mouse() {
        let recorded = serde_json::json!({
            "modifiers": {"option": true},
            "keys": [{"code": HotkeyKey::mouse(4).unwrap().code, "label": "Mouse 5",
                      "native_mouse": {"vendor": 1133, "product": 49297, "usage": 5}}],
        });
        let binding: HotkeyBinding = serde_json::from_value(recorded).unwrap();
        let key = binding.key.as_ref().unwrap();
        assert_eq!(key.native_mouse, Some(NativeMouseButton { usage: 5 }));
        assert_eq!(
            serde_json::to_value(key).unwrap()["native_mouse"],
            serde_json::json!({"usage": 5})
        );
        assert_eq!(
            NativeMouseButton::parse("mouse5@1133:49297"),
            NativeMouseButton::parse("mouse5@native")
        );
        assert_eq!(
            NativeMouseButton::parse("mouse5@native").and_then(|key| key.native_mouse),
            Some(NativeMouseButton { usage: 5 })
        );
        assert!(NativeMouseButton::parse("mouse5@wireless").is_none());
    }

    #[test]
    fn invalid_native_mouse_metadata_cannot_turn_a_keyboard_key_into_a_mouse() {
        let native = NativeMouseButton { usage: 5 };
        let binding = HotkeyBinding {
            modifiers: HotkeyModifiers::default(),
            key: native.key(),
        };
        for (field, value) in [
            ("code", serde_json::json!(49)),
            ("label", serde_json::json!("Space")),
        ] {
            let mut stored = serde_json::to_value(&binding).unwrap();
            stored["keys"][0][field] = value;
            assert!(serde_json::from_value::<HotkeyBinding>(stored).is_err());
        }
        for usage in [0, 1, 2, 33] {
            assert!(NativeMouseButton { usage }.key().is_none());
        }
    }
}
