//! SculptWerks — taps | v0.0.67 | Wednesday 23 December 2026
//!
//! The lone-tap primitives the keymap builds on ([`keymap`](crate::keymap)).
//! A **tap** is a right-hand modifier pressed and released with no other key,
//! click or wheel turn between; held with anything else it does nothing.
//! egui does not tell left from right modifiers, so taps are read from the
//! window's own key events (`app.rs`) by [`TapDetector`] and resolved to an
//! action through the active keymap. In the SculptWerks preset Right Alt
//! opens the view pie and Right Ctrl the panel; a preset may bind neither.

/// A key whose lone tap can be bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapKey {
    /// The right Alt key (AltGr on some layouts).
    RightAlt,
    /// The right Ctrl key.
    RightCtrl,
}

impl TapKey {
    /// Every tap key, in the order lists show them.
    pub const ALL: [TapKey; 2] = [TapKey::RightAlt, TapKey::RightCtrl];

    /// The key's name as shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            TapKey::RightAlt => "Right Alt",
            TapKey::RightCtrl => "Right Ctrl",
        }
    }

    /// Its name in keymap files.
    pub fn file_name(self) -> &'static str {
        match self {
            TapKey::RightAlt => "RightAlt",
            TapKey::RightCtrl => "RightCtrl",
        }
    }

    /// The tap key `text` names, if any (`RightAlt`, `RightCtrl`).
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|t| t.file_name().eq_ignore_ascii_case(text.trim()))
    }
}

/// Finds lone taps in the stream of key and pointer events.
#[derive(Debug, Default)]
pub struct TapDetector {
    /// The tap key held down with nothing else since, if any.
    down: Option<TapKey>,
}

impl TapDetector {
    /// Takes a key event: `key` is the tap key it is, or `None` for any
    /// other key. Returns the tap completed by this release, if any.
    pub fn key(&mut self, key: Option<TapKey>, pressed: bool, repeat: bool) -> Option<TapKey> {
        if repeat {
            return None;
        }
        if pressed {
            // Another key pressed while one is held spoils the tap.
            self.down = if self.down.is_none() { key } else { None };
            return None;
        }
        match key {
            Some(k) if self.down == Some(k) => self.down.take(),
            _ => {
                self.down = None;
                None
            }
        }
    }

    /// A click or wheel turn: whatever is held is no longer a tap.
    pub fn interrupt(&mut self) {
        self.down = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_tap_counts() {
        let mut t = TapDetector::default();
        assert_eq!(t.key(Some(TapKey::RightAlt), true, false), None);
        assert_eq!(t.key(Some(TapKey::RightAlt), true, true), None, "repeat");
        assert_eq!(
            t.key(Some(TapKey::RightAlt), false, false),
            Some(TapKey::RightAlt)
        );
    }

    #[test]
    fn another_key_or_a_click_spoils_it() {
        let mut t = TapDetector::default();
        t.key(Some(TapKey::RightCtrl), true, false);
        t.key(None, true, false);
        t.key(None, false, false);
        assert_eq!(t.key(Some(TapKey::RightCtrl), false, false), None);

        t.key(Some(TapKey::RightCtrl), true, false);
        t.interrupt();
        assert_eq!(t.key(Some(TapKey::RightCtrl), false, false), None);

        // Both tap keys together: neither counts.
        t.key(Some(TapKey::RightCtrl), true, false);
        t.key(Some(TapKey::RightAlt), true, false);
        assert_eq!(t.key(Some(TapKey::RightAlt), false, false), None);
        assert_eq!(t.key(Some(TapKey::RightCtrl), false, false), None);
    }

    #[test]
    fn tap_names_round_trip() {
        for t in TapKey::ALL {
            assert_eq!(TapKey::parse(t.file_name()), Some(t));
        }
        assert_eq!(TapKey::parse("rightalt"), Some(TapKey::RightAlt));
        assert_eq!(TapKey::parse("nope"), None);
    }
}
