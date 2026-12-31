//! SculptWerks — Cast and Warp | v0.0.39 | Tuesday 1 December 2026
//!
//! **Cast** (production notes §4.4) draws the mesh toward a sphere, a
//! cylinder along Z or a cube about the centre, by the factor: 0 leaves it,
//! 1 lies on the shape, beyond goes past and below 0 pushes away. Each
//! point moves along the line from the centre; the axes not chosen keep
//! their coordinates. A radius or size of 0 takes the points' mean distance
//! from the centre.
//!
//! **Warp** pulls the mesh round the From point toward the To point: each
//! point within the radius of From moves by the From-to-To offset times
//! the falloff from the radius's edge to From, and the strength.

use werks_geom::DVec3;
use werks_mesh::modifier::{CastShape, CastValues, WarpValues};
use werks_mesh::raw::RawMesh;

use crate::common::{darr, dvec, move_points};

/// Moves `mesh`'s points by Cast `v`, each by its share.
pub fn cast(mesh: &mut RawMesh, v: &CastValues, shares: Option<&[f64]>) {
    let centre = darr(v.centre);
    let mask = |d: DVec3| {
        DVec3::new(
            if v.axes[0] { d.x } else { 0.0 },
            if v.axes[1] { d.y } else { 0.0 },
            if v.axes[2] && v.shape != CastShape::Cylinder {
                d.z
            } else {
                0.0
            },
        )
    };
    let reach = |d: DVec3| match v.shape {
        CastShape::Cuboid => d.abs().max_element(),
        _ => d.length(),
    };
    let n = mesh.vertex_count().max(1) as f64;
    let mean = mesh
        .positions()
        .iter()
        .map(|&p| reach(mask(dvec(p) - centre)))
        .sum::<f64>()
        / n;
    let target = match v.shape {
        CastShape::Cuboid if v.size > 0.0 => v.size,
        CastShape::Sphere | CastShape::Cylinder if v.radius > 0.0 => v.radius,
        _ => mean,
    };
    let f = v.factor;
    move_points(mesh, shares, |_, p| {
        let d = p - centre;
        let part = mask(d);
        let r = reach(part);
        if r < 1e-12 {
            return p;
        }
        let on = part * (target / r);
        p + (on - part) * f
    });
}

/// Moves `mesh`'s points by Warp `v`, each by its share.
pub fn warp(mesh: &mut RawMesh, v: &WarpValues, shares: Option<&[f64]>) {
    let (from, to) = (darr(v.from), darr(v.to));
    let pull = to - from;
    let r = v.radius.max(1e-9);
    move_points(mesh, shares, |_, p| {
        let d = p.distance(from);
        if d >= r {
            return p;
        }
        p + pull * (v.falloff.at(1.0 - d / r) * v.strength)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{cube, sphere};

    #[test]
    fn cast_factor_0_changes_nothing_and_1_lies_on_the_sphere() {
        let m = start(&cube(10.0));
        let mut same = m.clone();
        cast(
            &mut same,
            &CastValues {
                factor: 0.0,
                centre: [5.0; 3],
                ..CastValues::default()
            },
            None,
        );
        assert_eq!(same.positions(), m.positions());
        let mut round = m.clone();
        cast(
            &mut round,
            &CastValues {
                factor: 1.0,
                radius: 4.0,
                centre: [5.0; 3],
                ..CastValues::default()
            },
            None,
        );
        for &p in round.positions() {
            assert!((dvec(p).distance(DVec3::splat(5.0)) - 4.0).abs() < 1e-5);
        }
        // A sphere cast to a cube of its own radius has its poles on the
        // cube's faces.
        let mut boxy = start(&sphere(10.0, 8, 12));
        cast(
            &mut boxy,
            &CastValues {
                shape: CastShape::Cuboid,
                factor: 1.0,
                size: 10.0,
                ..CastValues::default()
            },
            None,
        );
        for &p in boxy.positions() {
            assert!((dvec(p).abs().max_element() - 10.0).abs() < 1e-4);
        }
    }

    #[test]
    fn warp_pulls_within_its_radius_only() {
        let m = start(&cube(10.0));
        let mut w = m.clone();
        let v = WarpValues {
            from: [0.0; 3],
            to: [0.0, 0.0, -3.0],
            radius: 5.0,
            ..WarpValues::default()
        };
        warp(&mut w, &v, None);
        // The corner at From moves the whole way, the far ones not at all.
        assert_eq!(w.positions()[0][2], m.positions()[0][2] - 3.0);
        let far = m
            .positions()
            .iter()
            .position(|p| p[0] > 9.0 && p[1] > 9.0 && p[2] > 9.0)
            .unwrap();
        assert_eq!(w.positions()[far], m.positions()[far]);
        // A share of 0 holds a point.
        let mut held = m.clone();
        let shares = vec![0.0; m.vertex_count()];
        warp(&mut held, &v, Some(&shares));
        assert_eq!(held.positions(), m.positions());
    }
}
