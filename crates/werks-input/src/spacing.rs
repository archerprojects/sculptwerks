//! SculptWerks — dab spacing | v0.0.6 | Friday 13 November 2026
//!
//! A stroke becomes dabs set a fixed distance apart along it (production
//! notes §4.3), worked out from every sample the pen sent, none dropped
//! between frames: between two samples the dabs fall where the spacing
//! says, their pressure and tilt taken in proportion along the way, and the
//! distance left over carries to the next pair.

use crate::Sample;

/// One dab: where, and with what pressure and tilt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dab {
    /// Position, in the samples' pixels.
    pub x: f64,
    /// Position, in the samples' pixels.
    pub y: f64,
    /// Pressure, 0 to 1.
    pub pressure: f32,
    /// Tilt, as the samples give it.
    pub tilt: [f32; 2],
}

/// Spaces dabs along one stroke.
#[derive(Debug, Clone)]
pub struct Spacer {
    /// Distance between dabs, in pixels.
    spacing: f64,
    /// Distance since the last dab.
    since: f64,
    last: Option<Sample>,
}

impl Spacer {
    /// Dabs `spacing` pixels apart (at least a hundredth of a pixel).
    pub fn new(spacing: f64) -> Self {
        Self {
            spacing: spacing.max(0.01),
            since: 0.0,
            last: None,
        }
    }

    /// Takes the stroke's next sample, adding the dabs it brings to `out`.
    /// The first sample is a dab of its own.
    pub fn push(&mut self, s: Sample, out: &mut Vec<Dab>) {
        let Some(a) = self.last.replace(s) else {
            out.push(dab(&s, &s, 0.0));
            return;
        };
        let length = (s.x - a.x).hypot(s.y - a.y);
        if length == 0.0 {
            return;
        }
        let mut along = self.spacing - self.since;
        while along <= length {
            out.push(dab(&a, &s, along / length));
            along += self.spacing;
        }
        self.since = length - (along - self.spacing);
    }
}

/// The dab a fraction `t` of the way from `a` to `b`.
fn dab(a: &Sample, b: &Sample, t: f64) -> Dab {
    let mix = |p: f32, q: f32| p + (q - p) * t as f32;
    Dab {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        pressure: mix(a.pressure, b.pressure),
        tilt: [mix(a.tilt[0], b.tilt[0]), mix(a.tilt[1], b.tilt[1])],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, pressure: f32) -> Sample {
        Sample {
            x,
            pressure,
            ..Sample::default()
        }
    }

    #[test]
    fn dabs_fall_evenly_across_samples() {
        let mut s = Spacer::new(2.0);
        let mut out = Vec::new();
        // Uneven samples, as a pen sends them between frames.
        for (x, p) in [(0.0, 0.0), (0.7, 0.1), (3.1, 0.3), (3.2, 0.3), (9.0, 0.9)] {
            s.push(at(x, p), &mut out);
        }
        let xs: Vec<f64> = out.iter().map(|d| d.x).collect();
        assert_eq!(xs.len(), 5);
        for (i, x) in xs.iter().enumerate() {
            assert!((x - 2.0 * i as f64).abs() < 1e-9, "{xs:?}");
        }
        // Pressure in proportion, from 3.2 (0.3) to 9.0 (0.9), at 6.0.
        let p6 = out[3].pressure;
        assert!((p6 - (0.3 + 0.6 * (2.8 / 5.8)) as f32).abs() < 1e-5, "{p6}");
    }

    #[test]
    fn many_dabs_between_two_far_samples() {
        let mut s = Spacer::new(0.5);
        let mut out = Vec::new();
        s.push(at(0.0, 1.0), &mut out);
        s.push(at(10.0, 1.0), &mut out);
        assert_eq!(out.len(), 21);
    }
}
