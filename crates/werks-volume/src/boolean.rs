//! SculptWerks — the Boolean through the volume | v0.0.37 | Monday 30 November 2026
//!
//! The Boolean's fallback (production notes §4.5): when the exact Boolean
//! cannot give a whole result (an operand with holes, crossings that will
//! not come out whole), the operands are made fields and combined there,
//! which always answers.
//!
//! * Each operand becomes a field `voxel` mm apart, inside and outside by
//!   winding number ([`crate::convert::from_mesh`]), so open and broken
//!   meshes are read as the solid they nearly bound. Several cutters are
//!   joined first (their union).
//! * The fields are combined sharp, with no blend: **Union** the smaller
//!   value, **Difference** the larger of A and B turned inside out,
//!   **Intersect** the larger. Every sample is worked out in `f64` from the
//!   two fields' trilinear readings.
//! * The result is a field, whose surface ([`crate::extract`]) is closed
//!   and manifold; sharp edges soften to the voxel.

use crate::convert::from_mesh;
use crate::grid::Grid;
use werks_geom::DVec3;
use werks_mesh::raw::RawMesh;

/// What the volume Boolean keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combine {
    /// The inside of either.
    Union,
    /// A's inside outside B.
    Difference,
    /// The inside of both.
    Intersect,
}

/// `a` with `cutters` by `combine`, through fields `voxel` mm apart: the
/// result's field, or `None` when an operand holds nothing to fill.
pub fn boolean(a: &RawMesh, cutters: &[&RawMesh], combine: Combine, voxel: f64) -> Option<Grid> {
    let (first, rest) = cutters.split_first()?;
    let mut b = from_mesh(first, voxel)?;
    let mut b_box = mesh_box(first)?;
    for c in rest {
        let other = from_mesh(c, voxel)?;
        let o_box = mesh_box(c)?;
        let (lo, hi) = margin(&b, o_box);
        b.apply(lo, hi, |p, old| old.min(other.sample(p) as f32));
        b_box = (b_box.0.min(o_box.0), b_box.1.max(o_box.1));
    }
    let mut grid = from_mesh(a, voxel)?;
    let a_box = mesh_box(a)?;
    // Where the result can differ from A: B's box, or for Intersect all of
    // A (outside B nothing is left).
    let region = match combine {
        Combine::Union | Combine::Difference => b_box,
        Combine::Intersect => a_box,
    };
    let (lo, hi) = margin(&grid, region);
    grid.apply(lo, hi, |p, old| {
        let other = b.sample(p) as f32;
        match combine {
            Combine::Union => old.min(other),
            Combine::Difference => old.max(-other),
            Combine::Intersect => old.max(other),
        }
    });
    Some(grid)
}

/// `mesh`'s box, mm.
fn mesh_box(mesh: &RawMesh) -> Option<(DVec3, DVec3)> {
    let (lo, hi) = mesh.bounds()?;
    let v = |p: [f32; 3]| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    Some((v(lo), v(hi)))
}

/// `region` grown by `grid`'s band and two voxels, so the samples whose
/// value can change are all reached.
fn margin(grid: &Grid, (lo, hi): (DVec3, DVec3)) -> (DVec3, DVec3) {
    let m = DVec3::splat(grid.band() + grid.voxel * 2.0);
    (lo - m, hi + m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::Surface;
    use crate::extract::tests::closed_manifold;

    fn cube(size: f32, at: [f32; 3]) -> RawMesh {
        let mut m = werks_mesh::test_meshes::quad_box(size);
        for i in 0..m.vertex_count() {
            let p = m.positions()[i];
            m.set_position(i, [p[0] + at[0], p[1] + at[1], p[2] + at[2]]);
        }
        m
    }

    fn volume(m: &RawMesh) -> f64 {
        werks_mesh::statistics::statistics(m)
            .volume
            .unwrap_or(f64::NAN)
    }

    #[test]
    fn overlapping_boxes_each_way() {
        let (a, b) = (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 5.0, 5.0]));
        for (combine, want) in [
            (Combine::Union, 1875.0),
            (Combine::Difference, 875.0),
            (Combine::Intersect, 125.0),
        ] {
            let grid = boolean(&a, &[&b], combine, 0.25).unwrap();
            let m = Surface::of(&grid).mesh.compacted();
            closed_manifold(&m);
            let v = volume(&m);
            assert!(
                (v - want).abs() < 0.03 * want,
                "{combine:?}: {v} against {want}"
            );
        }
    }

    #[test]
    fn an_open_cutter_still_answers() {
        let a = cube(10.0, [0.0; 3]);
        let mut b = cube(10.0, [5.0, 5.0, 5.0]);
        b.set_removed(1, true);
        let grid = boolean(&a, &[&b], Combine::Difference, 0.25).unwrap();
        let m = Surface::of(&grid).mesh.compacted();
        closed_manifold(&m);
        assert!((volume(&m) - 875.0).abs() < 0.05 * 875.0, "{}", volume(&m));
        // Apart: an Intersect leaves nothing.
        let far = cube(10.0, [50.0, 0.0, 0.0]);
        let grid = boolean(&a, &[&far], Combine::Intersect, 0.25).unwrap();
        assert_eq!(Surface::of(&grid).mesh.live_face_count(), 0);
        assert!(boolean(&a, &[], Combine::Union, 0.25).is_none());
    }
}
