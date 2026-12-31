//! SculptWerks — Curve | v0.0.42 | Thursday 3 December 2026
//!
//! The object laid along a curve held in the modifier (production notes
//! §4.4): a Catmull-Rom curve through its points (uniform, the ends
//! carried on straight), measured by length along it.
//!
//! A point's distance along the Axis from the first curve point becomes
//! its distance along the curve; what lies across the axis from the
//! straight line through the first point is carried on a frame that
//! travels the curve without twisting (each step turned by the least
//! turn between the curve's directions there: parallel transport, Bishop
//! 1975). Before the curve's start and past its end the object goes on
//! straight along the end's direction. A straight curve along the axis
//! changes nothing. Limited by a vertex group or the mask.

use werks_geom::{DQuat, DVec3};
use werks_mesh::modifier::CurveValues;
use werks_mesh::raw::RawMesh;

use crate::common::{darr, move_points, unit};

/// Samples per curve span.
const SAMPLES: usize = 32;

/// The curve as samples: places, lengths along it, and frames.
struct Path {
    at: Vec<DVec3>,
    length: Vec<f64>,
    frame: Vec<DQuat>,
    tangent: Vec<DVec3>,
}

/// The uniform Catmull-Rom point between `p1` and `p2` at `t`.
fn catmull(p0: DVec3, p1: DVec3, p2: DVec3, p3: DVec3, t: f64) -> DVec3 {
    let (t2, t3) = (t * t, t * t * t);
    ((p1 * 2.0)
        + (p2 - p0) * t
        + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2
        + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3)
        * 0.5
}

/// The curve through `points`, its frames starting from the turn that
/// takes `axis` onto its first direction.
fn path(points: &[DVec3], axis: DVec3) -> Option<Path> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len();
    let get = |i: isize| -> DVec3 {
        if i < 0 {
            points[0] * 2.0 - points[1]
        } else if i as usize >= n {
            points[n - 1] * 2.0 - points[n - 2]
        } else {
            points[i as usize]
        }
    };
    let mut at = Vec::with_capacity((n - 1) * SAMPLES + 1);
    for s in 0..n - 1 {
        let i = s as isize;
        for k in 0..SAMPLES {
            at.push(catmull(
                get(i - 1),
                get(i),
                get(i + 1),
                get(i + 2),
                k as f64 / SAMPLES as f64,
            ));
        }
    }
    at.push(points[n - 1]);
    at.dedup_by(|a, b| a.distance(*b) < 1e-12);
    if at.len() < 2 {
        return None;
    }
    let mut length = vec![0.0];
    let mut tangent = Vec::with_capacity(at.len());
    for w in at.windows(2) {
        length.push(length.last().copied().unwrap_or(0.0) + w[0].distance(w[1]));
        tangent.push((w[1] - w[0]).normalize_or_zero());
    }
    tangent.push(*tangent.last().unwrap_or(&axis));
    let mut frame = Vec::with_capacity(at.len());
    let mut q = DQuat::from_rotation_arc(axis, tangent[0]);
    frame.push(q);
    for k in 1..at.len() {
        q = (DQuat::from_rotation_arc(tangent[k - 1], tangent[k]) * q).normalize();
        frame.push(q);
    }
    Some(Path {
        at,
        length,
        frame,
        tangent,
    })
}

impl Path {
    /// The place and frame at length `s` along the curve.
    fn at_length(&self, s: f64) -> (DVec3, DQuat) {
        let last = self.at.len() - 1;
        if s <= 0.0 {
            return (self.at[0] + self.tangent[0] * s, self.frame[0]);
        }
        let total = self.length[last];
        if s >= total {
            return (
                self.at[last] + self.tangent[last - 1] * (s - total),
                self.frame[last],
            );
        }
        let k = self.length.partition_point(|&l| l <= s).clamp(1, last) - 1;
        let span = (self.length[k + 1] - self.length[k]).max(1e-12);
        let f = (s - self.length[k]) / span;
        (
            self.at[k].lerp(self.at[k + 1], f),
            self.frame[k].slerp(self.frame[k + 1], f),
        )
    }
}

/// Moves `mesh`'s points along the curve `v`, each by its share.
pub fn curve(mesh: &mut RawMesh, v: &CurveValues, shares: Option<&[f64]>) {
    let points: Vec<DVec3> = v.points.iter().map(|&p| darr(p)).collect();
    let a = v.axis.index();
    let axis = unit(a);
    let Some(path) = path(&points, axis) else {
        return;
    };
    let start = points[0];
    move_points(mesh, shares, |_, p| {
        let s = p[a] - start[a];
        let across = p - (start + axis * s);
        let (at, q) = path.at_length(s);
        at + q * across
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{closed, cube};
    use werks_mesh::modifier::Axis;

    #[test]
    fn a_straight_curve_changes_nothing() {
        let m = start(&cube(10.0));
        let mut out = m.clone();
        let v = CurveValues {
            points: vec![
                [0.0, 5.0, 5.0],
                [3.0, 5.0, 5.0],
                [7.0, 5.0, 5.0],
                [10.0, 5.0, 5.0],
            ],
            axis: Axis::X,
        };
        curve(&mut out, &v, None);
        for (a, b) in out.positions().iter().zip(m.positions()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_quarter_circle_bends_a_bar_through_90_degrees() {
        // A bar 1 × 1 along X, its length the quarter circle's (r = 20).
        let r = 20.0;
        let len = std::f64::consts::FRAC_PI_2 * r;
        let mut bar = RawMesh::new("bar");
        let n = 40;
        for i in 0..=n {
            let x = (len * i as f64 / n as f64) as f32;
            for (y, z) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                bar.add_vertex([x, y, z]);
            }
        }
        for i in 0..n {
            let b = 4 * i as u32;
            for k in 0..4u32 {
                let j = (k + 1) % 4;
                bar.add_face(&[b + k, b + j, b + 4 + j, b + 4 + k]);
            }
        }
        bar.add_face(&[3, 2, 1, 0]);
        let t = 4 * n as u32;
        bar.add_face(&[t, t + 1, t + 2, t + 3]);
        let bar = start(&bar);
        // A quarter circle in the XY plane from (0, 0) round to (r, r).
        let points = (0..=12)
            .map(|i| {
                let a = std::f64::consts::FRAC_PI_2 * i as f64 / 12.0;
                [r * a.sin(), r - r * a.cos(), 0.0]
            })
            .collect();
        let mut out = bar.clone();
        curve(
            &mut out,
            &CurveValues {
                points,
                axis: Axis::X,
            },
            None,
        );
        assert!(closed(&out));
        // The far end's middle is near (r, r) and the bar there runs along Y.
        let ends: Vec<DVec3> = out
            .positions()
            .iter()
            .map(|&p| crate::common::dvec(p))
            .collect();
        let far: DVec3 = ends
            .iter()
            .filter(|p| p.y > r - 1.5)
            .copied()
            .fold(DVec3::ZERO, |a, b| a + b);
        let count = ends.iter().filter(|p| p.y > r - 1.5).count() as f64;
        let mid = far / count;
        assert!(
            (mid.x - r).abs() < 0.3 && (mid.y - r).abs() < 0.8,
            "{mid:?}"
        );
    }
}
