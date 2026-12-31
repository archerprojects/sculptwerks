//! SculptWerks — the hover-jitter filter | v0.0.6 | Friday 13 November 2026
//!
//! A pen held still above the tablet still reports small movements; the
//! filter lets a hovering pen's position change only once it has moved
//! more than a threshold (production notes §4.3), so the brush outline sits
//! still. A pen on the surface always passes: strokes are never filtered.

use crate::Sample;

/// Filters a hovering pen's small movements.
#[derive(Debug, Clone, Default)]
pub struct HoverFilter {
    /// Movement to pass, in pixels; 0 passes everything.
    threshold: f64,
    held: Option<(f64, f64)>,
}

impl HoverFilter {
    /// A filter passing hover movements over `threshold` pixels.
    pub fn new(threshold: f64) -> Self {
        Self {
            threshold: threshold.max(0.0),
            held: None,
        }
    }

    /// `s` with its position held while hovering within the threshold.
    pub fn filter(&mut self, mut s: Sample) -> Sample {
        if s.touching() {
            self.held = Some((s.x, s.y));
            return s;
        }
        match self.held {
            Some((x, y)) if (s.x - x).hypot(s.y - y) <= self.threshold => {
                s.x = x;
                s.y = y;
            }
            _ => self.held = Some((s.x, s.y)),
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hovering_holds_still_and_strokes_pass() {
        let mut f = HoverFilter::new(1.5);
        let hover = |x: f64| Sample {
            x,
            ..Sample::default()
        };
        assert_eq!(f.filter(hover(10.0)).x, 10.0);
        assert_eq!(f.filter(hover(10.8)).x, 10.0, "jitter held");
        assert_eq!(f.filter(hover(12.0)).x, 12.0, "a real move passes");
        let touch = Sample {
            x: 12.3,
            pressure: 0.2,
            ..Sample::default()
        };
        assert_eq!(f.filter(touch).x, 12.3, "strokes are never filtered");
    }
}
