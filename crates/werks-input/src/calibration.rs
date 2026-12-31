//! SculptWerks — per-device calibration | v0.0.6 | Friday 13 November 2026
//!
//! Each pen device is calibrated on its own, kept by its name (production
//! notes §4.3): the pressure where response starts (a light pen resting on
//! its own weight gives nothing) and where it reaches full (a stiff nib
//! reaches full without pressing hard), and whether tilt is read.

use serde::{Deserialize, Serialize};

/// One device's calibration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    /// Pressure (0 to 1, as reported) where response starts.
    pub start: f32,
    /// Pressure where response reaches full.
    pub full: f32,
    /// Tilt is read; off, it is taken as upright.
    pub tilt: bool,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            start: 0.0,
            full: 1.0,
            tilt: true,
        }
    }
}

impl Calibration {
    /// `pressure` as reported, rescaled from `start`–`full` to 0–1.
    pub fn pressure(&self, pressure: f32) -> f32 {
        if pressure <= 0.0 {
            return 0.0;
        }
        let (s, f) = (self.start.clamp(0.0, 1.0), self.full.clamp(0.0, 1.0));
        if f <= s {
            return if pressure >= s { 1.0 } else { 0.0 };
        }
        ((pressure - s) / (f - s)).clamp(0.0, 1.0)
    }

    /// `tilt` as reported, or upright when tilt is off.
    pub fn tilt(&self, tilt: [f32; 2]) -> [f32; 2] {
        if self.tilt { tilt } else { [0.0; 2] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_and_full_rescale() {
        let c = Calibration {
            start: 0.1,
            full: 0.6,
            tilt: false,
        };
        assert_eq!(c.pressure(0.05), 0.0);
        assert!((c.pressure(0.35) - 0.5).abs() < 1e-6);
        assert_eq!(c.pressure(0.9), 1.0);
        assert_eq!(c.pressure(0.0), 0.0);
        assert_eq!(c.tilt([0.5, -0.2]), [0.0, 0.0]);
        let d = Calibration::default();
        assert_eq!(d.pressure(0.42), 0.42);
        assert_eq!(d.tilt([0.5, -0.2]), [0.5, -0.2]);
    }
}
