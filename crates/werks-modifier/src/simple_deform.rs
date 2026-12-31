//! SculptWerks — Simple Deform | v0.0.39 | Tuesday 1 December 2026
//!
//! Twist, Bend, Taper and Stretch about an axis through the centre
//! (production notes §4.4). Each works along the mesh's length on the axis
//! (for Bend, along the next axis round: Z bends X, X bends Y, Y bends Z)
//! between the limits, given as shares of that length from its start (0)
//! to its end (1); beyond them the mesh is carried along unchanged in
//! shape, so nothing tears at a limit.
//!
//! * **Twist:** turned about the axis, from none at the lower limit to the
//!   angle at the upper.
//! * **Bend:** the length between the limits curled through the angle
//!   round a line parallel to the axis, a radius of length over angle from
//!   the centre's plane (the published bend of a beam: points across the
//!   length keep their distance from that line's circle).
//! * **Taper:** scaled across the axis from 1 at the lower limit to
//!   1 + factor at the upper.
//! * **Stretch:** the length between the limits scaled by 1 + factor, and
//!   the mesh across the axis by its inverse square root, so the volume is
//!   kept.

use werks_geom::DVec3;
use werks_mesh::modifier::{DeformMode, SimpleDeformValues};
use werks_mesh::raw::RawMesh;

use crate::common::{bounds, darr, move_points, turn, unit};

/// Moves `mesh`'s points by `v`, each by its share.
pub fn simple_deform(mesh: &mut RawMesh, v: &SimpleDeformValues, shares: Option<&[f64]>) {
    let a = v.axis.index();
    // The coordinate the deform runs along.
    let along = match v.mode {
        DeformMode::Bend => (a + 1) % 3,
        _ => a,
    };
    let centre = darr(v.centre);
    let (lo_box, hi_box) = bounds(mesh);
    let (lo, hi) = (lo_box[along] - centre[along], hi_box[along] - centre[along]);
    let [l0, l1] = [v.limits[0].min(v.limits[1]), v.limits[0].max(v.limits[1])];
    let (from, to) = (lo + (hi - lo) * l0, lo + (hi - lo) * l1);
    let span = (to - from).max(1e-12);
    let axis = unit(a);
    match v.mode {
        DeformMode::Twist => {
            let angle = v.angle.to_radians();
            move_points(mesh, shares, |_, p| {
                let d = p - centre;
                let t = ((d[a].clamp(from, to) - from) / span).clamp(0.0, 1.0);
                centre + turn(d, axis, angle * t)
            });
        }
        DeformMode::Taper => {
            let f = v.factor;
            move_points(mesh, shares, |_, p| {
                let d = p - centre;
                let t = ((d[a].clamp(from, to) - from) / span).clamp(0.0, 1.0);
                let s = 1.0 + f * t;
                let mut q = d * s;
                q[a] = d[a];
                centre + q
            });
        }
        DeformMode::Stretch => {
            let f = v.factor.max(-0.999);
            let across = 1.0 / (1.0 + f).sqrt();
            move_points(mesh, shares, |_, p| {
                let d = p - centre;
                let c = d[a].clamp(from, to);
                let mut q = d * across;
                q[a] = if d[a] < from {
                    d[a]
                } else {
                    from + (c - from) * (1.0 + f) + (d[a] - c)
                };
                centre + q
            });
        }
        DeformMode::Bend => {
            let angle = v.angle.to_radians();
            // `x` runs along the bend, `y` is the radius's direction, `a`
            // the axis the bend turns about.
            let x = along;
            let y = (a + 2) % 3;
            let factor = angle / span;
            move_points(mesh, shares, |_, p| {
                let d = p - centre;
                if factor.abs() < 1e-12 {
                    return p;
                }
                let c = d[x].clamp(from, to);
                let theta = (c - from) * factor;
                let (s, co) = theta.sin_cos();
                let r = 1.0 / factor;
                let mut q = DVec3::ZERO;
                q[a] = d[a];
                // Bent about the line at y = r, from the lower limit on.
                q[x] = from + (r - d[y]) * s;
                q[y] = r - (r - d[y]) * co;
                // Past the limits: carried on along the tangent there.
                let past = d[x] - c;
                q[x] += past * co;
                q[y] += past * s;
                centre + q
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{closed, cube, volume};
    use werks_mesh::modifier::Axis;

    fn bar() -> RawMesh {
        // A 2 × 2 × 20 bar along Z, split along its length.
        let mut m = RawMesh::new("bar");
        let n = 20;
        for k in 0..=n {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.add_vertex([x, y, k as f32]);
            }
        }
        for k in 0..n {
            let b = 4 * k as u32;
            for i in 0..4u32 {
                let j = (i + 1) % 4;
                m.add_face(&[b + i, b + j, b + 4 + j, b + 4 + i]);
            }
        }
        m.add_face(&[3, 2, 1, 0]);
        let t = 4 * n as u32;
        m.add_face(&[t, t + 1, t + 2, t + 3]);
        m
    }

    #[test]
    fn a_twist_undoes_with_the_opposite_twist() {
        let m = start(&bar());
        let mut out = m.clone();
        let v = SimpleDeformValues {
            angle: 90.0,
            axis: Axis::Z,
            ..SimpleDeformValues::default()
        };
        simple_deform(&mut out, &v, None);
        assert_ne!(out.positions(), m.positions());
        // The top's (−1, −1) corner turned 90°.
        let k = m
            .positions()
            .iter()
            .position(|p| *p == [-1.0, -1.0, 20.0])
            .unwrap();
        let top = out.positions()[k];
        assert!(
            (top[0] - 1.0).abs() < 1e-5 && (top[1] + 1.0).abs() < 1e-5,
            "{top:?}"
        );
        let back = SimpleDeformValues { angle: -90.0, ..v };
        simple_deform(&mut out, &back, None);
        for (a, b) in out.positions().iter().zip(m.positions()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn stretch_keeps_volume_and_bend_curls() {
        let m = start(&bar());
        let mut s = m.clone();
        simple_deform(
            &mut s,
            &SimpleDeformValues {
                mode: DeformMode::Stretch,
                factor: 0.5,
                ..SimpleDeformValues::default()
            },
            None,
        );
        assert!((volume(&s) - volume(&m)).abs() < 1e-3 * volume(&m));
        let (lo, hi) = bounds(&s);
        assert!((hi.z - lo.z - 30.0).abs() < 1e-4);
        // A 180° bend about Y of the bar (lying along X for the bend):
        // the ends come round to face each other.
        let mut lying = start(&bar());
        crate::common::move_points(&mut lying, None, |_, p| DVec3::new(p.z, p.y, p.x));
        let mut b = lying.clone();
        simple_deform(
            &mut b,
            &SimpleDeformValues {
                mode: DeformMode::Bend,
                angle: 180.0,
                axis: Axis::Z,
                ..SimpleDeformValues::default()
            },
            None,
        );
        assert!(closed(&lying));
        let (lo, hi) = bounds(&b);
        // 20 mm curled into a half circle of radius 20/π: about 12.7 wide.
        assert!((hi.x - lo.x) < 15.0, "{}", hi.x - lo.x);
        // A taper of 0 changes nothing.
        let mut t = m.clone();
        simple_deform(
            &mut t,
            &SimpleDeformValues {
                mode: DeformMode::Taper,
                factor: 0.0,
                ..SimpleDeformValues::default()
            },
            None,
        );
        assert_eq!(t.positions(), m.positions());
        let _ = cube(1.0);
    }
}
