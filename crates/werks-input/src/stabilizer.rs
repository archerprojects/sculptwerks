//! SculptWerks — the stroke stabilizer | v0.0.6 | Friday 13 November 2026
//!
//! Steadies a stroke (production notes §4.3), as a string pulled behind the
//! pen: the stroke point stays put until the pen is `distance` pixels away,
//! then follows at that distance; `strength` then smooths what is left, 0
//! taking each step whole and near 1 easing in slowly. Switched off, every
//! point passes as it came.

use serde::{Deserialize, Serialize};

/// The stabilizer's settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StabilizerSettings {
    /// On or off.
    pub on: bool,
    /// Smoothing, 0 to 0.95.
    pub strength: f32,
    /// The string's length, in pixels.
    pub distance: f32,
}

impl Default for StabilizerSettings {
    fn default() -> Self {
        Self {
            on: false,
            strength: 0.5,
            distance: 10.0,
        }
    }
}

/// A stabilizer following one stroke.
#[derive(Debug, Clone, Default)]
pub struct Stabilizer {
    settings: StabilizerSettings,
    at: Option<[f64; 2]>,
}

impl Stabilizer {
    /// A stabilizer with `settings`, before any stroke.
    pub fn new(settings: StabilizerSettings) -> Self {
        Self { settings, at: None }
    }

    /// Starts a new stroke at `p`, which is returned as is.
    pub fn start(&mut self, p: [f64; 2]) -> [f64; 2] {
        self.at = Some(p);
        p
    }

    /// The stroke point for the pen at `p`.
    pub fn follow(&mut self, p: [f64; 2]) -> [f64; 2] {
        let Some(at) = self.at else {
            return self.start(p);
        };
        if !self.settings.on {
            self.at = Some(p);
            return p;
        }
        let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
        let d = dx.hypot(dy);
        let slack = f64::from(self.settings.distance.max(0.0));
        if d <= slack {
            return at;
        }
        let pull = (d - slack) / d;
        let target = [at[0] + dx * pull, at[1] + dy * pull];
        let keep = f64::from(self.settings.strength.clamp(0.0, 0.95));
        let next = [
            at[0] + (target[0] - at[0]) * (1.0 - keep),
            at[1] + (target[1] - at[1]) * (1.0 - keep),
        ];
        self.at = Some(next);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_passes_every_point() {
        let mut s = Stabilizer::new(StabilizerSettings::default());
        s.start([0.0, 0.0]);
        assert_eq!(s.follow([3.5, 1.25]), [3.5, 1.25]);
    }

    #[test]
    fn the_string_holds_then_follows_smoothly() {
        let mut s = Stabilizer::new(StabilizerSettings {
            on: true,
            strength: 0.0,
            distance: 10.0,
        });
        s.start([0.0, 0.0]);
        assert_eq!(s.follow([6.0, 0.0]), [0.0, 0.0], "inside the string");
        let p = s.follow([25.0, 0.0]);
        assert!((p[0] - 15.0).abs() < 1e-9, "pulled to the string's length");
        let mut smooth = Stabilizer::new(StabilizerSettings {
            on: true,
            strength: 0.5,
            distance: 0.0,
        });
        smooth.start([0.0, 0.0]);
        assert!((smooth.follow([10.0, 0.0])[0] - 5.0).abs() < 1e-9);
        // A jagged line comes out with smaller steps across it.
        let mut jag = Stabilizer::new(StabilizerSettings {
            on: true,
            strength: 0.7,
            distance: 2.0,
        });
        jag.start([0.0, 0.0]);
        let mut biggest: f64 = 0.0;
        for i in 1..50 {
            let y = if i % 2 == 0 { 4.0 } else { -4.0 };
            biggest = biggest.max(jag.follow([i as f64 * 3.0, y])[1].abs());
        }
        assert!(biggest < 2.0, "{biggest}");
    }
}
