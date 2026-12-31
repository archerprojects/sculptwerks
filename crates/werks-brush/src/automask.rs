//! SculptWerks — auto-masking | v0.0.14 | Saturday 14 November 2026
//!
//! Each brush's auto-masking (production notes §4.2), worked out per dab
//! for the points within its radius:
//!
//! * **Connected**: only points joined by edges, within the radius, to the
//!   point nearest the dab's centre: a second piece of surface under the
//!   brush (a finger beside the one sculpted) is left alone, as Blender's
//!   Topology auto-masking does.
//! * **Cavity**: hollows held, by their concavity (`mask::concavity`)
//!   times the factor; inverted, only hollows move.
//! * **Vertex Group**: each point moves by its weight in the named group
//!   (Blender's weights, 0 to 1); a point not in the group, or a group the
//!   object does not have, is held.
//! * **Normal**: points turned from the area normal where the stroke began
//!   move freely within the limit and are held fully past the limit plus
//!   the falloff, a smooth step between.

use std::collections::HashSet;

use werks_geom::DVec3;
use werks_surface::mesh::SculptMesh;

use crate::settings::BrushSettings;

/// A dab's auto-masking.
pub struct AutoMask {
    /// Connected: whether each point (by its place in the dab's list) is
    /// joined; empty when off.
    joined: Vec<bool>,
    /// Cavity: the factor and whether inverted.
    cavity: Option<(f64, bool)>,
    /// Normal: the direction, the limit and falloff (radians).
    normal: Option<(DVec3, f64, f64)>,
    /// Vertex Group: the group's place, or `Some(None)` when the object has
    /// no group of that name (everything held).
    group: Option<Option<usize>>,
}

impl AutoMask {
    /// The auto-masking of a dab at `c` over `points` by settings `s`;
    /// `start` is the area normal where the stroke began.
    pub fn new(
        mesh: &SculptMesh,
        points: &[u32],
        c: DVec3,
        s: &BrushSettings,
        start: Option<DVec3>,
    ) -> Self {
        let joined = if s.auto_connected {
            connected(mesh, points, c)
        } else {
            Vec::new()
        };
        let group = (!s.auto_group.is_empty())
            .then(|| mesh.groups().iter().position(|g| g.name == s.auto_group));
        Self {
            joined,
            group,
            cavity: s
                .auto_cavity
                .then_some((f64::from(s.cavity_factor), s.cavity_invert)),
            normal: s.auto_normal.then_some(start).flatten().map(|n| {
                (
                    n,
                    f64::from(s.normal_limit).to_radians(),
                    f64::from(s.normal_falloff.max(0.01)).to_radians(),
                )
            }),
        }
    }

    /// The share point `v` (the dab's `i`th) keeps, 0–1.
    pub fn factor(&self, mesh: &SculptMesh, i: usize, v: u32) -> f64 {
        let mut f = 1.0;
        if !self.joined.is_empty() && !self.joined[i] {
            return 0.0;
        }
        if let Some(group) = self.group {
            let w = group.map_or(0.0, |g| mesh.groups()[g].weights[v as usize].max(0.0));
            if w <= 0.0 {
                return 0.0;
            }
            f *= f64::from(w);
        }
        if let Some((factor, invert)) = self.cavity {
            let c =
                (crate::mask::concavity(mesh, v, &mut Vec::new()) * factor * 4.0).clamp(0.0, 1.0);
            f *= if invert { c } else { 1.0 - c };
        }
        if let Some((n, limit, falloff)) = self.normal {
            let a = mesh.point_normal(v).dot(n).clamp(-1.0, 1.0).acos();
            let t = ((a - limit) / falloff).clamp(0.0, 1.0);
            f *= 1.0 - t * t * (3.0 - 2.0 * t);
        }
        f
    }
}

/// Whether each of `points` is joined by edges, through `points`, to the
/// one nearest `c`.
pub fn connected(mesh: &SculptMesh, points: &[u32], c: DVec3) -> Vec<bool> {
    let Some(&start) = points
        .iter()
        .min_by(|&&a, &&b| mesh.at(a).distance(c).total_cmp(&mesh.at(b).distance(c)))
    else {
        return Vec::new();
    };
    let inside: HashSet<u32> = points.iter().copied().collect();
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    let mut near = Vec::new();
    while let Some(v) = todo.pop() {
        mesh.neighbours(v, &mut near);
        for &w in &near {
            if inside.contains(&w) && seen.insert(w) {
                todo.push(w);
            }
        }
    }
    points.iter().map(|v| seen.contains(v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_surface::mesh::SculptMesh;

    /// Two flat 10 × 10 sheets, 1 mm cells, 0.5 mm apart in Z.
    fn two_sheets() -> SculptMesh {
        let mut pos = Vec::new();
        let mut tris = Vec::new();
        for (k, z) in [0.0f32, 0.5].into_iter().enumerate() {
            let base = (k * 121) as u32;
            for j in 0..=10 {
                for i in 0..=10 {
                    pos.push([i as f32, j as f32, z]);
                }
            }
            for j in 0..10 {
                for i in 0..10 {
                    let a = base + j * 11 + i;
                    tris.push([a, a + 1, a + 12]);
                    tris.push([a, a + 12, a + 11]);
                }
            }
        }
        SculptMesh::from_triangles("sheets", pos, tris)
    }

    #[test]
    fn connected_keeps_to_the_sheet_under_the_brush() {
        let mut m = two_sheets();
        let c = DVec3::new(5.0, 5.0, 0.0);
        let points = m.points_near(c, 3.0);
        let joined = connected(&m, &points, c);
        for (i, &v) in points.iter().enumerate() {
            assert_eq!(joined[i], m.position(v)[2] == 0.0, "point {v}");
        }
        assert!(joined.iter().any(|&j| j) && joined.iter().any(|&j| !j));
        let s = BrushSettings {
            auto_connected: true,
            ..BrushSettings::default()
        };
        let a = AutoMask::new(&m, &points, c, &s, None);
        for (i, &v) in points.iter().enumerate() {
            let f = a.factor(&m, i, v);
            assert_eq!(f, if m.position(v)[2] == 0.0 { 1.0 } else { 0.0 });
        }
    }

    #[test]
    fn a_vertex_group_lets_only_its_points_move() {
        let mut raw = werks_mesh::raw::RawMesh::new("sheet");
        for i in 0..4 {
            raw.add_vertex([i as f32, 0.0, 0.0]);
            raw.add_vertex([i as f32, 1.0, 0.0]);
        }
        for i in 0..3u32 {
            raw.add_face(&[2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1]);
        }
        raw.insert_vertex_group(0, "left".into());
        raw.set_weight(0, 0, Some(1.0));
        raw.set_weight(0, 1, Some(0.5));
        let mut m = werks_surface::convert::from_raw(&raw);
        let points = m.points_near(DVec3::ZERO, 100.0);
        let s = BrushSettings {
            auto_group: "left".into(),
            ..BrushSettings::default()
        };
        let a = AutoMask::new(&m, &points, DVec3::ZERO, &s, None);
        for (i, &v) in points.iter().enumerate() {
            let raw_w = m.groups()[0].weights[v as usize];
            let f = a.factor(&m, i, v);
            assert_eq!(f, f64::from(raw_w.max(0.0)), "point {v}");
        }
        let none = BrushSettings {
            auto_group: "missing".into(),
            ..BrushSettings::default()
        };
        let a = AutoMask::new(&m, &points, DVec3::ZERO, &none, None);
        assert!((0..points.len()).all(|i| a.factor(&m, i, points[i]) == 0.0));
    }

    #[test]
    fn normal_holds_what_turns_away() {
        let m = two_sheets();
        let s = BrushSettings {
            auto_normal: true,
            ..BrushSettings::default()
        };
        let pts = [60u32];
        let along = AutoMask::new(&m, &pts, DVec3::ZERO, &s, Some(DVec3::Z));
        assert_eq!(along.factor(&m, 0, 60), 1.0);
        let across = AutoMask::new(&m, &pts, DVec3::ZERO, &s, Some(DVec3::X));
        assert_eq!(across.factor(&m, 0, 60), 0.0);
    }
}
