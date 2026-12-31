//! SculptWerks — Scene Project and Shrinkwrap Mode | v0.0.44 | Monday 7 December 2026
//!
//! A sculpt conformed to other objects (production notes §4.2, Projection),
//! through the suite's Project (`werks_geom::project`, SD-SW-005):
//!
//! * **Scene Project**, a brush: the points under it move toward their
//!   place on the targets, each by its share (falloff, pressure, the mask,
//!   auto-masking), the strength and the dab's part of the effect. Ctrl
//!   does not invert it.
//! * **Shrinkwrap Mode**, on every surface brush: after each dab (and each
//!   capture brush's move) every point the brush moved is put on the
//!   target at the Offset.
//!
//! The place is the target's nearest point or the nearer hit along the
//! point's normal (with none, the nearest point); a point further than Max
//! Distance from it stays put (0: no limit); Offset leaves it that far off
//! the target along the target's face normal. A target is one or more
//! objects' own meshes, merged, with their BVH ([`Targets`]), made once and
//! kept by the app while they do not change.

use rayon::prelude::*;
use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_geom::project::{Mode, Target, Values};
use werks_mesh::modifier::WrapMode;
use werks_mesh::raw::RawMesh;
use werks_surface::mesh::{SculptMesh, fvec};
use werks_surface::undo::StrokeLog;

use crate::engine::Ctx;

/// Scene Project: the part of the way to its place a dab takes a point at
/// full strength and 10% spacing.
pub const PROJECT_GAIN: f64 = 0.5;

/// What Scene Project and Shrinkwrap Mode project onto: objects' meshes
/// merged, their triangles and BVH.
pub struct Targets {
    points: Vec<[f32; 3]>,
    triangles: Vec<u32>,
    bvh: TriangleBvh,
}

impl std::fmt::Debug for Targets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Targets")
            .field("points", &self.points.len())
            .field("triangles", &(self.triangles.len() / 3))
            .finish()
    }
}

impl Targets {
    /// `meshes` merged as one target; `None` when they hold no triangles.
    pub fn build(meshes: &[&RawMesh]) -> Option<Self> {
        let mut points = Vec::new();
        let mut triangles = Vec::new();
        for m in meshes {
            let base = points.len() as u32;
            points.extend_from_slice(m.positions());
            triangles.extend(m.triangles().into_iter().map(|v| v + base));
        }
        if triangles.is_empty() {
            return None;
        }
        let bvh = TriangleBvh::build(&points, &triangles);
        Some(Self {
            points,
            triangles,
            bvh,
        })
    }

    /// As a target for the Project.
    pub fn target(&self) -> Target<'_> {
        Target {
            points: &self.points,
            triangles: &self.triangles,
            bvh: &self.bvh,
        }
    }

    /// The triangles held.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len() / 3
    }
}

/// The Project's values from a mode, a Max Distance and an Offset (mm).
pub fn values(mode: WrapMode, max_distance: f32, offset: f32) -> Values {
    Values {
        mode: match mode {
            WrapMode::Nearest => Mode::Nearest,
            WrapMode::AlongNormal => Mode::AlongNormal,
        },
        max_distance: f64::from(max_distance.max(0.0)),
        offset: f64::from(offset),
    }
}

/// Scene Project's dab: each point with a share moves that part of the way
/// toward its place on the targets.
pub fn scene_project(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let Some(targets) = ctx.targets else {
        return Vec::new();
    };
    let s = ctx.settings;
    let values = values(s.project_mode, s.project_max_distance, s.project_offset);
    let target = targets.target();
    let pull = (ctx.strength * PROJECT_GAIN * ctx.rate).min(1.0);
    ctx.points
        .par_iter()
        .enumerate()
        .filter_map(|(i, &v)| {
            let k = ctx.share[i] * pull;
            if k <= 0.0 {
                return None;
            }
            let p = mesh.at(v);
            let n = normal_for(mesh, v, values.mode);
            let to = target.place(p, n, &values)?;
            Some((v, p + (to - p) * k.min(1.0)))
        })
        .collect()
}

/// Shrinkwrap Mode: puts each of `points` on the targets at the Offset.
/// Returns the points it moved.
pub fn wrap(
    mesh: &mut SculptMesh,
    points: &[u32],
    targets: &Targets,
    values: &Values,
    log: &mut StrokeLog,
) -> Vec<u32> {
    let target = targets.target();
    let places: Vec<(u32, DVec3)> = points
        .par_iter()
        .filter_map(|&v| {
            let p = mesh.at(v);
            let to = target.place(p, normal_for(mesh, v, values.mode), values)?;
            (to.distance_squared(p) > 0.0).then_some((v, to))
        })
        .collect();
    let mut moved = Vec::with_capacity(places.len());
    for (v, p) in places {
        mesh.move_point(v, fvec(p), log);
        moved.push(v);
    }
    moved
}

/// The point's normal when the mode looks along it.
fn normal_for(mesh: &SculptMesh, v: u32, mode: Mode) -> DVec3 {
    match mode {
        Mode::AlongNormal => mesh.point_normal(v),
        Mode::Nearest => DVec3::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::test_meshes::wavy_surface;

    /// A closed ball of radius `r` about `c`: a UV sphere.
    pub(crate) fn ball(r: f64, c: DVec3) -> RawMesh {
        let (rings, segs) = (24usize, 48usize);
        let mut pts = vec![(c + DVec3::Z * r).as_vec3().to_array()];
        for i in 1..rings {
            let th = std::f64::consts::PI * i as f64 / rings as f64;
            for j in 0..segs {
                let ph = std::f64::consts::TAU * j as f64 / segs as f64;
                let d = DVec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
                pts.push((c + d * r).as_vec3().to_array());
            }
        }
        pts.push((c - DVec3::Z * r).as_vec3().to_array());
        let at = |i: usize, j: usize| (1 + (i - 1) * segs + j % segs) as u32;
        let last = pts.len() as u32 - 1;
        let mut faces: Vec<Vec<u32>> = Vec::new();
        for j in 0..segs {
            faces.push(vec![0, at(1, j), at(1, j + 1)]);
            faces.push(vec![last, at(rings - 1, j + 1), at(rings - 1, j)]);
        }
        for i in 1..rings - 1 {
            for j in 0..segs {
                faces.push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        let mut m = RawMesh::new("Ball");
        for p in pts {
            m.add_vertex(p);
        }
        for f in &faces {
            m.add_face(f);
        }
        m
    }

    #[test]
    fn targets_merge_meshes_and_place_points() {
        let a = ball(5.0, DVec3::new(-20.0, 0.0, 0.0));
        let b = ball(5.0, DVec3::new(20.0, 0.0, 0.0));
        let t = Targets::build(&[&a, &b]).expect("triangles");
        assert_eq!(t.triangle_count(), a.triangles().len() / 3 * 2);
        let v = values(WrapMode::Nearest, 0.0, 0.0);
        for (p, c) in [
            (DVec3::new(-20.0, 0.0, 12.0), DVec3::new(-20.0, 0.0, 0.0)),
            (DVec3::new(20.0, 9.0, 0.0), DVec3::new(20.0, 0.0, 0.0)),
        ] {
            let at = t.target().place(p, DVec3::ZERO, &v).expect("in reach");
            assert!((at.distance(c) - 5.0).abs() < 0.1, "{}", at.distance(c));
        }
        // Max Distance holds a far point.
        let near = values(WrapMode::Nearest, 2.0, 0.0);
        assert!(
            t.target()
                .place(DVec3::new(0.0, 0.0, 40.0), DVec3::ZERO, &near)
                .is_none()
        );
        let empty = RawMesh::new("Empty");
        assert!(Targets::build(&[&empty]).is_none());
    }

    #[test]
    fn wrap_puts_points_on_the_target_at_the_offset() {
        let raw = wavy_surface(800);
        let mut mesh = werks_surface::convert::from_raw(&raw);
        let target = Targets::build(&[&ball(150.0, DVec3::new(10.0, 10.0, -200.0))]).unwrap();
        for (mode, offset) in [(WrapMode::Nearest, 0.5), (WrapMode::AlongNormal, 0.0)] {
            let v = values(mode, 0.0, offset);
            let mut log = StrokeLog::start(&mesh);
            let all: Vec<u32> = (0..mesh.point_count() as u32).collect();
            let moved = wrap(&mut mesh, &all, &target, &v, &mut log);
            assert!(!moved.is_empty());
            for &p in &moved {
                let d = mesh.at(p).distance(DVec3::new(10.0, 10.0, -200.0));
                assert!((d - 150.0 - f64::from(offset)).abs() < 0.6, "{mode:?} {d}");
            }
        }
    }
}
