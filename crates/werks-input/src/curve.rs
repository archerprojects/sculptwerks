//! SculptWerks — the pressure curve | v0.0.6 | Friday 13 November 2026
//!
//! Maps the pen's pressure (0 to 1) to the response the brush gets
//! (production notes §4.3). The curve runs through points the user places,
//! from x = 0 to x = 1, joined by a monotone cubic (Fritsch and Carlson,
//! 1980), so between two points it never overshoots: pressing harder never
//! gives less.

use serde::{Deserialize, Serialize};

/// The pressure curve: its points, by pressure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PressureCurve {
    /// `[pressure, response]` pairs, 0 to 1, in pressure order; the first
    /// at pressure 0 and the last at 1.
    pub points: Vec<[f32; 2]>,
}

impl Default for PressureCurve {
    fn default() -> Self {
        Self {
            points: vec![[0.0, 0.0], [1.0, 1.0]],
        }
    }
}

impl PressureCurve {
    /// Puts the points right: inside 0 to 1, in pressure order, no two at
    /// one pressure, the ends at pressure 0 and 1.
    pub fn tidy(&mut self) {
        for p in &mut self.points {
            p[0] = p[0].clamp(0.0, 1.0);
            p[1] = p[1].clamp(0.0, 1.0);
        }
        self.points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        self.points.dedup_by(|b, a| (b[0] - a[0]).abs() < 1e-4);
        match self.points.first_mut() {
            Some(p) => p[0] = 0.0,
            None => *self = Self::default(),
        }
        if self.points.len() == 1 {
            let y = self.points[0][1];
            self.points.push([1.0, y]);
        }
        if let Some(p) = self.points.last_mut() {
            p[0] = 1.0;
        }
    }

    /// The response to `pressure`.
    pub fn eval(&self, pressure: f32) -> f32 {
        let p = &self.points;
        let x = pressure.clamp(0.0, 1.0);
        match p.len() {
            0 => return x,
            1 => return p[0][1],
            _ => {}
        }
        let k = p.partition_point(|q| q[0] <= x).clamp(1, p.len() - 1) - 1;
        let (x0, y0, x1, y1) = (p[k][0], p[k][1], p[k + 1][0], p[k + 1][1]);
        let h = x1 - x0;
        if h <= 0.0 {
            return y1;
        }
        let (m0, m1) = (self.slope(k), self.slope(k + 1));
        let t = (x - x0) / h;
        let (t2, t3) = (t * t, t * t * t);
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * y0
            + (t3 - 2.0 * t2 + t) * h * m0
            + (-2.0 * t3 + 3.0 * t2) * y1
            + (t3 - t2) * h * m1;
        y.clamp(y0.min(y1), y0.max(y1))
    }

    /// The tangent at point `i`, limited so the curve stays monotone.
    fn slope(&self, i: usize) -> f32 {
        let p = &self.points;
        let secant = |a: usize| {
            let h = p[a + 1][0] - p[a][0];
            if h > 0.0 {
                (p[a + 1][1] - p[a][1]) / h
            } else {
                0.0
            }
        };
        let n = p.len();
        if i == 0 {
            return secant(0);
        }
        if i == n - 1 {
            return secant(n - 2);
        }
        let (a, b) = (secant(i - 1), secant(i));
        if a * b <= 0.0 {
            return 0.0;
        }
        // The harmonic mean keeps the cubic inside its neighbours.
        2.0 * a * b / (a + b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_by_default_and_through_its_points() {
        let c = PressureCurve::default();
        for x in [0.0, 0.25, 0.5, 1.0] {
            assert!((c.eval(x) - x).abs() < 1e-6);
        }
        let soft = PressureCurve {
            points: vec![[0.0, 0.0], [0.3, 0.6], [1.0, 1.0]],
        };
        assert!((soft.eval(0.3) - 0.6).abs() < 1e-6);
        assert!(soft.eval(0.15) > 0.15, "a soft curve answers a light touch");
    }

    #[test]
    fn harder_never_gives_less() {
        let c = PressureCurve {
            points: vec![[0.0, 0.1], [0.2, 0.15], [0.5, 0.9], [0.6, 0.9], [1.0, 1.0]],
        };
        let mut last = -1.0;
        for i in 0..=1000 {
            let y = c.eval(i as f32 / 1000.0);
            assert!(y >= last - 1e-6, "dips at {i}");
            assert!((0.0..=1.0).contains(&y));
            last = y;
        }
    }

    #[test]
    fn tidy_puts_points_right() {
        let mut c = PressureCurve {
            points: vec![[0.7, 2.0], [0.2, 0.3], [0.2, 0.4], [-1.0, 0.1]],
        };
        c.tidy();
        assert_eq!(c.points.first().unwrap()[0], 0.0);
        assert_eq!(c.points.last().unwrap(), &[1.0, 1.0]);
        assert_eq!(c.points.len(), 3);
        let mut empty = PressureCurve { points: Vec::new() };
        empty.tidy();
        assert_eq!(empty, PressureCurve::default());
    }
}
