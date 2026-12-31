//! SculptWerks — Array | v0.0.39 | Tuesday 1 December 2026
//!
//! Copies of the mesh, the original first (production notes §4.4). Copy
//! `k` is turned `k` steps about the radial axis through the centre (a
//! radial array), then moved `k` times the offset: the Relative offset, a
//! share of the mesh's size along each axis, and the Constant offset in
//! millimetres, added together. A radial array of 360° spaces the copies
//! evenly round; of less, from the first to the last. **Merge** joins
//! points of the copies within the merge distance of each other.

use std::f64::consts::TAU;

use werks_mesh::modifier::ArrayValues;
use werks_mesh::raw::RawMesh;

use crate::common::{append, bounds, darr, empty_like, merge_close, start, turn, unit};

/// `mesh` arrayed by `v`.
pub fn array(mesh: &RawMesh, v: &ArrayValues) -> RawMesh {
    let one = start(mesh);
    let count = v.count.max(1);
    let (lo, hi) = bounds(&one);
    let size = hi - lo;
    let mut offset = werks_geom::DVec3::ZERO;
    if v.relative {
        offset += size * darr(v.relative_offset);
    }
    if v.constant {
        offset += darr(v.constant_offset);
    }
    let axis = unit(v.radial_axis.index());
    let centre = darr(v.centre);
    let step = if !v.radial || count < 2 {
        0.0
    } else if v.radial_angle.abs() >= 360.0 - 1e-9 {
        v.radial_angle.to_radians() / f64::from(count)
    } else {
        v.radial_angle.to_radians() / f64::from(count - 1)
    };
    let mut out = empty_like(&one);
    for k in 0..count {
        let angle = step * f64::from(k);
        let shift = offset * f64::from(k);
        append(
            &mut out,
            &one,
            |p| {
                let q = if angle == 0.0 {
                    p
                } else {
                    centre + turn(p - centre, axis, angle % TAU)
                };
                q + shift
            },
            false,
        );
    }
    if v.merge {
        merge_close(&out, v.merge_distance.max(0.0), |_, _| true)
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::{closed, cube, volume};
    use werks_mesh::modifier::Axis;

    #[test]
    fn copies_line_up_and_merge_into_one_bar() {
        let m = cube(10.0);
        let v = ArrayValues {
            count: 4,
            ..ArrayValues::default()
        };
        let out = array(&m, &v);
        assert_eq!(out.face_count(), 24);
        let (lo, hi) = bounds(&out);
        assert!((hi.x - lo.x - 40.0).abs() < 1e-4);
        // Merged, the touching points join: 4 cubes share 3 faces' points.
        let merged = array(&m, &ArrayValues { merge: true, ..v });
        assert_eq!(merged.vertex_count(), 20);
    }

    #[test]
    fn a_radial_array_goes_round() {
        let m = cube(2.0);
        let v = ArrayValues {
            count: 6,
            relative: false,
            radial: true,
            radial_axis: Axis::Z,
            radial_angle: 360.0,
            centre: [-10.0, 0.0, 0.0],
            ..ArrayValues::default()
        };
        let out = array(&m, &v);
        assert_eq!(out.face_count(), 36);
        assert!(closed(&out));
        assert!((volume(&out) - 48.0).abs() < 1e-3);
        // The far copy sits across the centre.
        let (lo, _) = bounds(&out);
        assert!((lo.x - (-22.0)).abs() < 1e-3, "{}", lo.x);
    }
}
