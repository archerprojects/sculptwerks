//! SculptWerks — Hook | v0.0.42 | Thursday 3 December 2026
//!
//! A hook point held in the modifier and the place it has been pulled to
//! (production notes §4.4): points within the Radius of the hook move by
//! the pull times the Falloff from the radius's edge to the hook and the
//! Strength; a Radius of 0 pulls every point the whole way (limit it to a
//! vertex group, as a hook is in Blender).

use werks_geom::DVec3;
use werks_mesh::modifier::HookValues;
use werks_mesh::raw::RawMesh;

use crate::common::{darr, move_points};

/// Moves `mesh`'s points by the hook `v`, each by its share.
pub fn hook(mesh: &mut RawMesh, v: &HookValues, shares: Option<&[f64]>) {
    let (c, to) = (darr(v.centre), darr(v.moved));
    let pull = to - c;
    if pull == DVec3::ZERO {
        return;
    }
    let r = v.radius;
    move_points(mesh, shares, |_, p| {
        let w = if r <= 0.0 {
            1.0
        } else {
            let d = p.distance(c);
            if d >= r {
                return p;
            }
            v.falloff.at(1.0 - d / r)
        };
        p + pull * (w * v.strength)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::cube;

    #[test]
    fn a_hook_pulls_fully_at_its_centre_and_not_past_its_radius() {
        let m = start(&cube(10.0));
        let v = HookValues {
            centre: [0.0; 3],
            moved: [0.0, 0.0, -4.0],
            radius: 5.0,
            ..HookValues::default()
        };
        let mut out = m.clone();
        hook(&mut out, &v, None);
        let o = m
            .positions()
            .iter()
            .position(|p| *p == [0.0, 0.0, 0.0])
            .unwrap();
        assert_eq!(out.positions()[o], [0.0, 0.0, -4.0]);
        let far = m
            .positions()
            .iter()
            .position(|p| *p == [10.0, 10.0, 10.0])
            .unwrap();
        assert_eq!(out.positions()[far], m.positions()[far]);
        // Radius 0: every point the whole way.
        let mut all = m.clone();
        hook(&mut all, &HookValues { radius: 0.0, ..v }, None);
        assert_eq!(all.positions()[far], [10.0, 10.0, 6.0]);
    }
}
