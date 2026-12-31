//! SculptWerks — Surface Deform | v0.0.41 | Thursday 3 December 2026
//!
//! The object follows a target object as the target changes (production
//! notes §4.4). **Bind** ([`bind`]) ties each point to the target's nearest
//! triangle (its display triangles): where on it (its shares of the three
//! corners) and its offset from there in the triangle's own frame (along
//! its first edge, across it in its plane, along its normal), so a point
//! whose nearest place is an edge or corner is held too. Afterwards each
//! point goes to the same place on the same triangle of the target as it
//! now stands, the same offset in the triangle's frame now, blended by the
//! Strength and the point's share.
//!
//! The target is its own mesh. The binding holds while the target keeps its
//! points and triangles (moved points are followed); when they change in
//! number (dynamic topology, an Apply) the object passes through and says
//! Bind Again. The binding is saved with the file.

use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_mesh::modifier::{Binding, SurfaceDeformValues};
use werks_mesh::raw::RawMesh;

use crate::common::{dvec, move_points};
use crate::stack::Context;

/// What Surface Deform says with no target.
pub const NO_TARGET: &str = "Surface Deform: Choose A Target";
/// What it says before a Bind.
pub const NOT_BOUND: &str = "Surface Deform: Press Bind";
/// What it says when the binding no longer fits.
pub const BIND_AGAIN: &str = "Surface Deform: The Object Or Its Target Changed; Bind Again";

/// A triangle's corners on `points`.
fn corners(points: &[[f32; 3]], tris: &[u32], t: u32) -> [DVec3; 3] {
    let k = t as usize * 3;
    [tris[k], tris[k + 1], tris[k + 2]].map(|v| dvec(points[v as usize]))
}

/// Triangle `[a, b, c]`'s frame: along its first edge, across it in its
/// plane, its normal (all zero with no area).
fn frame([a, b, c]: [DVec3; 3]) -> [DVec3; 3] {
    let n = (b - a).cross(c - a).normalize_or_zero();
    let u = (b - a).normalize_or_zero();
    [u, n.cross(u), n]
}

/// Binds `mesh`'s points to `target` (see the module notes).
pub fn bind(mesh: &RawMesh, target: &RawMesh) -> Binding {
    let points = target.positions();
    let tris = target.triangles();
    let bvh = TriangleBvh::build(points, &tris);
    let mut out = Binding {
        target_points: target.vertex_count() as u32,
        target_triangles: (tris.len() / 3) as u32,
        ..Binding::default()
    };
    for &p in mesh.positions() {
        let q = dvec(p);
        match bvh.nearest(points, &tris, q, f64::INFINITY) {
            Some(n) => {
                let f = frame(corners(points, &tris, n.triangle));
                let d = q - n.point;
                out.triangle.push(n.triangle);
                out.shares.push(n.shares.map(|x| x as f32));
                out.offset.push(f.map(|axis| d.dot(axis) as f32));
            }
            None => {
                out.triangle.push(u32::MAX);
                out.shares.push([0.0; 3]);
                out.offset.push([0.0; 3]);
            }
        }
    }
    out
}

/// Moves `mesh`'s points with the target by `v`, each by its share.
pub fn surface_deform(
    mesh: &mut RawMesh,
    v: &SurfaceDeformValues,
    ctx: &Context,
    shares: Option<&[f64]>,
    notes: &mut Vec<String>,
) {
    let Some(target) = ctx.objects.get(&v.target) else {
        notes.push(NO_TARGET.into());
        return;
    };
    let b = &v.binding;
    if b.is_empty() {
        notes.push(NOT_BOUND.into());
        return;
    }
    let tris = target.triangles();
    if b.triangle.len() != mesh.vertex_count()
        || b.target_points as usize != target.vertex_count()
        || b.target_triangles as usize != tris.len() / 3
    {
        notes.push(BIND_AGAIN.into());
        return;
    }
    let points = target.positions();
    let strength = v.strength.clamp(0.0, 1.0);
    let blended: Option<Vec<f64>> = match shares {
        Some(s) => Some(s.iter().map(|&x| x * strength).collect()),
        None if strength < 1.0 => Some(vec![strength; mesh.vertex_count()]),
        None => None,
    };
    move_points(mesh, blended.as_deref(), |p, at| {
        let t = b.triangle[p];
        if t == u32::MAX {
            return at;
        }
        let k = corners(points, &tris, t);
        let s = b.shares[p].map(f64::from);
        let [u, w, n] = frame(k);
        let o = b.offset[p].map(f64::from);
        k[0] * s[0] + k[1] * s[1] + k[2] * s[2] + u * o[0] + w * o[1] + n * o[2]
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{cube, sphere};
    use std::sync::Arc;

    #[test]
    fn the_object_follows_its_target_and_asks_to_bind_again() {
        let target = start(&sphere(10.0, 12, 24));
        let mut shell = start(&sphere(11.0, 8, 16));
        crate::common::move_points(&mut shell, None, |_, p| p * 1.0);
        let binding = bind(&shell, &target);
        // Unchanged target: the object stays where it was.
        let mut ctx = Context::default();
        ctx.objects.insert("Ball".into(), Arc::new(target.clone()));
        let v = SurfaceDeformValues {
            target: "Ball".into(),
            strength: 1.0,
            binding,
        };
        let mut same = shell.clone();
        let mut notes = Vec::new();
        surface_deform(&mut same, &v, &ctx, None, &mut notes);
        assert!(notes.is_empty());
        for (a, b) in same.positions().iter().zip(shell.positions()) {
            assert!((dvec(*a) - dvec(*b)).length() < 1e-3);
        }
        // The target moved 5 mm up: so does the object.
        let mut moved = target.clone();
        crate::common::move_points(&mut moved, None, |_, p| p + DVec3::Z * 5.0);
        ctx.objects.insert("Ball".into(), Arc::new(moved));
        let mut up = shell.clone();
        surface_deform(&mut up, &v, &ctx, None, &mut notes);
        for (a, b) in up.positions().iter().zip(shell.positions()) {
            assert!((dvec(*a) - dvec(*b) - DVec3::Z * 5.0).length() < 1e-3);
        }
        // A target of other faces: through, Bind Again.
        ctx.objects
            .insert("Ball".into(), Arc::new(start(&cube(5.0))));
        let mut other = shell.clone();
        surface_deform(&mut other, &v, &ctx, None, &mut notes);
        assert_eq!(other.positions(), shell.positions());
        assert_eq!(notes, vec![BIND_AGAIN.to_string()]);
    }
}
