//! SculptWerks — Shrinkwrap | v0.0.41 | Thursday 3 December 2026
//!
//! The object pulled onto a target object, named in the modifier and taken
//! as its own mesh (production notes §4.4), through the suite's Project
//! (`werks_geom::project`, SD-SW-005): each point to the target's nearest
//! point, or along its normal (either way, the nearer hit; with none, the
//! nearest point). Max Distance leaves points further than it where they
//! are (0: no limit); Offset leaves each point that far off the target
//! along the target's normal. Limited by a vertex group or the mask as the
//! other deforms are.
//!
//! The target's triangles and their BVH are kept ([`target`]) until the
//! target changes, so a stroke on the object does not rebuild them.

use std::sync::{Arc, Mutex, OnceLock};

use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_geom::project::{Mode, Target, Values, project};
use werks_mesh::modifier::{ShrinkwrapValues, WrapMode};
use werks_mesh::raw::RawMesh;

use crate::common::{dvec, move_points, point_normals};
use crate::stack::Context;

/// What Shrinkwrap says with no target.
pub const NO_TARGET: &str = "Shrinkwrap: Choose A Target";

/// A target's points, display triangles and their BVH.
pub struct Prepared {
    /// Its points.
    pub points: Vec<[f32; 3]>,
    /// Its display triangles, three points each.
    pub triangles: Vec<u32>,
    /// Their BVH.
    pub bvh: TriangleBvh,
}

impl Prepared {
    /// As a target for the Project.
    pub fn target(&self) -> Target<'_> {
        Target {
            points: &self.points,
            triangles: &self.triangles,
            bvh: &self.bvh,
        }
    }
}

/// Targets prepared, newest last, by a fingerprint of their mesh.
type Cache = Vec<(u64, Arc<Prepared>)>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

/// `mesh` prepared as a target, from the cache while it has not changed.
pub fn target(mesh: &RawMesh) -> Arc<Prepared> {
    let key = crate::boolean::fingerprint(mesh);
    if let Ok(c) = cache().lock()
        && let Some((_, p)) = c.iter().find(|(k, _)| *k == key)
    {
        return p.clone();
    }
    let points = mesh.positions().to_vec();
    let triangles = mesh.triangles();
    let bvh = TriangleBvh::build(&points, &triangles);
    let p = Arc::new(Prepared {
        points,
        triangles,
        bvh,
    });
    if let Ok(mut c) = cache().lock() {
        c.retain(|(k, _)| *k != key);
        c.push((key, p.clone()));
        if c.len() > 4 {
            c.remove(0);
        }
    }
    p
}

/// Moves `mesh`'s points onto the target by `v`, each by its share.
pub fn shrinkwrap(
    mesh: &mut RawMesh,
    v: &ShrinkwrapValues,
    ctx: &Context,
    shares: Option<&[f64]>,
    notes: &mut Vec<String>,
) {
    let Some(t) = ctx.objects.get(&v.target) else {
        notes.push(NO_TARGET.into());
        return;
    };
    let prepared = target(t);
    let values = Values {
        mode: match v.mode {
            WrapMode::Nearest => Mode::Nearest,
            WrapMode::AlongNormal => Mode::AlongNormal,
        },
        max_distance: v.max_distance.max(0.0),
        offset: v.offset,
    };
    let points: Vec<DVec3> = mesh.positions().iter().map(|&p| dvec(p)).collect();
    let normals = match v.mode {
        WrapMode::AlongNormal => point_normals(mesh),
        WrapMode::Nearest => Vec::new(),
    };
    let to = project(&prepared.target(), &points, &normals, &values);
    move_points(mesh, shares, |p, at| to[p].unwrap_or(at));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{cube, sphere};

    #[test]
    fn a_cube_wraps_onto_a_ball_and_max_distance_holds_far_points() {
        let mut ctx = Context::default();
        ctx.objects
            .insert("Ball".into(), Arc::new(start(&sphere(10.0, 24, 48))));
        let mut m = start(&cube(4.0));
        crate::common::move_points(&mut m, None, |_, p| p - DVec3::new(2.0, 2.0, 2.0));
        let v = ShrinkwrapValues {
            target: "Ball".into(),
            ..ShrinkwrapValues::default()
        };
        let mut notes = Vec::new();
        let mut wrapped = m.clone();
        shrinkwrap(&mut wrapped, &v, &ctx, None, &mut notes);
        assert!(notes.is_empty());
        for &p in wrapped.positions() {
            assert!(
                (dvec(p).length() - 10.0).abs() < 0.1,
                "{}",
                dvec(p).length()
            );
        }
        // Max Distance 1: every corner is 8 mm or more from the ball.
        let mut held = m.clone();
        let near = ShrinkwrapValues {
            max_distance: 1.0,
            ..v.clone()
        };
        shrinkwrap(&mut held, &near, &ctx, None, &mut notes);
        assert_eq!(held.positions(), m.positions());
        // No target: unchanged, with the note.
        let mut none = m.clone();
        let gone = ShrinkwrapValues {
            target: "Gone".into(),
            ..v
        };
        shrinkwrap(&mut none, &gone, &ctx, None, &mut notes);
        assert_eq!(none.positions(), m.positions());
        assert_eq!(notes, vec![NO_TARGET.to_string()]);
    }
}
