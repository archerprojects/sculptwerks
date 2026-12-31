//! SculptWerks — mask operations | v0.0.9 | Saturday 14 November 2026
//!
//! The sculpt mask set over the whole object, or grown from a point
//! (production notes §4.2, Masking):
//!
//! * **From Cavity**: how far each point sits below its neighbours'
//!   middle, along its normal, over the mean length of its edges; blurred
//!   over the neighbours a set number of times; times a factor, held to
//!   0–1. Hollows mask, ridges stay free.
//! * **From Curvature**: how far each point sits from its neighbours'
//!   middle either way, over its edge length; ridges and hollows both mask.
//! * **From Angle**: how far each point's normal turns from a direction
//!   (the camera's, toward the viewer): within the limit free, masked
//!   fully past the limit plus the falloff, a smooth step between.
//! * Each is put on the mask by Replace, Add, Subtract or Intersect
//!   ([`Combine`]); Clear and Invert too. Each is one undo step.
//! * **Mask Expand** ([`Expand`]): the mask grows from a point over the
//!   surface by distance along its edges (Dijkstra's shortest paths), as far
//!   as the point under the pointer, as Blender's Expand does by geodesic
//!   distance. The paths are worked out only as far as needed, so the first
//!   moves cost little on a large mesh. Ctrl at the start clears instead.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use werks_geom::DVec3;
use werks_surface::mesh::SculptMesh;
use werks_surface::undo::StrokeLog;

/// How new mask values go onto the mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Combine {
    /// The new values replace the mask.
    #[default]
    Replace,
    /// The higher of the two.
    Add,
    /// The mask less the new value.
    Subtract,
    /// The lower of the two.
    Intersect,
}

/// The settings of the masks made from the surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaskFromSettings {
    /// Cavity and curvature: how strongly the measure becomes mask.
    pub factor: f32,
    /// Cavity and curvature: blur passes over the neighbours.
    pub blur: u32,
    /// Angle: the turn within which points stay free, degrees.
    pub limit: f32,
    /// Angle: the turn over which the mask rises to full, degrees.
    pub falloff: f32,
    /// How the values go on.
    pub combine: Combine,
}

impl Default for MaskFromSettings {
    fn default() -> Self {
        Self {
            factor: 1.0,
            blur: 2,
            limit: 45.0,
            falloff: 20.0,
            combine: Combine::Replace,
        }
    }
}

/// Point `v`'s offset from its neighbours' middle along its normal, over
/// its mean edge length: above 0 in a hollow, below 0 on a ridge; 0 for an
/// unused point.
pub fn concavity(mesh: &SculptMesh, v: u32, near: &mut Vec<u32>) -> f64 {
    mesh.neighbours(v, near);
    if near.is_empty() {
        return 0.0;
    }
    let p = mesh.at(v);
    let mid = near.iter().map(|&w| mesh.at(w)).sum::<DVec3>() / near.len() as f64;
    let edge = near.iter().map(|&w| mesh.at(w).distance(p)).sum::<f64>() / near.len() as f64;
    if edge <= 0.0 {
        return 0.0;
    }
    (mid - p).dot(mesh.point_normal(v)) / edge
}

/// `values` blurred `passes` times over each point's neighbours.
fn blur(mesh: &SculptMesh, mut values: Vec<f64>, passes: u32) -> Vec<f64> {
    for _ in 0..passes {
        values = (0..mesh.point_count() as u32)
            .into_par_iter()
            .map_init(Vec::new, |near, v| {
                mesh.neighbours(v, near);
                if near.is_empty() {
                    return values[v as usize];
                }
                let sum: f64 = near.iter().map(|&w| values[w as usize]).sum();
                (values[v as usize] + sum) / (near.len() + 1) as f64
            })
            .collect();
    }
    values
}

/// The mask from cavity, one value per point.
pub fn from_cavity(mesh: &SculptMesh, s: &MaskFromSettings) -> Vec<f32> {
    let raw: Vec<f64> = (0..mesh.point_count() as u32)
        .into_par_iter()
        .map_init(Vec::new, |near, v| concavity(mesh, v, near))
        .collect();
    blur(mesh, raw, s.blur)
        .into_iter()
        .map(|c| (c * f64::from(s.factor) * 4.0).clamp(0.0, 1.0) as f32)
        .collect()
}

/// The mask from curvature, one value per point.
pub fn from_curvature(mesh: &SculptMesh, s: &MaskFromSettings) -> Vec<f32> {
    let raw: Vec<f64> = (0..mesh.point_count() as u32)
        .into_par_iter()
        .map_init(Vec::new, |near, v| concavity(mesh, v, near).abs())
        .collect();
    blur(mesh, raw, s.blur)
        .into_iter()
        .map(|c| (c * f64::from(s.factor) * 4.0).clamp(0.0, 1.0) as f32)
        .collect()
}

/// The mask from the angle each point's normal turns from `toward`.
pub fn from_angle(mesh: &SculptMesh, toward: DVec3, s: &MaskFromSettings) -> Vec<f32> {
    let toward = toward.normalize_or_zero();
    let (limit, falloff) = (
        f64::from(s.limit).to_radians(),
        f64::from(s.falloff.max(0.01)).to_radians(),
    );
    (0..mesh.point_count() as u32)
        .into_par_iter()
        .map(|v| {
            let n = mesh.point_normal(v);
            if n == DVec3::ZERO {
                return 0.0;
            }
            let a = n.dot(toward).clamp(-1.0, 1.0).acos();
            let t = ((a - limit) / falloff).clamp(0.0, 1.0);
            (t * t * (3.0 - 2.0 * t)) as f32
        })
        .collect()
}

/// Puts `values` (one per point) onto the mask by `combine`, noting
/// changes in `log`.
pub fn put(mesh: &mut SculptMesh, values: &[f32], combine: Combine, log: &mut StrokeLog) {
    for v in 0..mesh.point_count().min(values.len()) as u32 {
        if mesh.point_triangles(v).is_empty() {
            continue;
        }
        let (old, new) = (mesh.mask(v), values[v as usize]);
        let m = match combine {
            Combine::Replace => new,
            Combine::Add => old.max(new),
            Combine::Subtract => old - new,
            Combine::Intersect => old.min(new),
        };
        mesh.set_mask(v, m, log);
    }
}

/// Clears the mask.
pub fn clear(mesh: &mut SculptMesh, log: &mut StrokeLog) {
    for v in 0..mesh.point_count() as u32 {
        mesh.set_mask(v, 0.0, log);
    }
}

/// Inverts the mask.
pub fn invert(mesh: &mut SculptMesh, log: &mut StrokeLog) {
    for v in 0..mesh.point_count() as u32 {
        if !mesh.point_triangles(v).is_empty() {
            mesh.set_mask(v, 1.0 - mesh.mask(v), log);
        }
    }
}

/// Mask Expand under way.
pub struct Expand {
    /// Each point's distance from the start along the edges, as found.
    dist: Vec<f64>,
    heap: BinaryHeap<Reverse<(u64, u32)>>,
    /// Points in the order their distance became final.
    order: Vec<u32>,
    /// Whether each point's distance is final.
    done: Vec<bool>,
    /// How many of `order` are masked.
    shown: usize,
    /// The value the grown area takes: 1, or 0 when clearing.
    value: f32,
    log: StrokeLog,
}

impl Expand {
    /// Starts growing from point `from`; `clear` (Ctrl) clears instead.
    pub fn start(mesh: &SculptMesh, from: u32, clear: bool) -> Self {
        let mut dist = vec![f64::INFINITY; mesh.point_count()];
        dist[from as usize] = 0.0;
        let mut heap = BinaryHeap::new();
        heap.push(Reverse((0f64.to_bits(), from)));
        Self {
            dist,
            heap,
            order: Vec::new(),
            done: vec![false; mesh.point_count()],
            shown: 0,
            value: if clear { 0.0 } else { 1.0 },
            log: StrokeLog::start(mesh),
        }
    }

    /// Settles points by distance until `to` is settled and every point as
    /// near as it too, or none are left.
    fn settle_to(&mut self, mesh: &SculptMesh, to: u32) {
        let mut near = Vec::new();
        while let Some(&Reverse((bits, v))) = self.heap.peek() {
            let d = f64::from_bits(bits);
            if self.done[to as usize] && d > self.dist[to as usize] {
                return;
            }
            self.heap.pop();
            if self.done[v as usize] || d > self.dist[v as usize] {
                continue;
            }
            self.done[v as usize] = true;
            self.order.push(v);
            mesh.neighbours(v, &mut near);
            let p = mesh.at(v);
            for &w in &near {
                let e = d + p.distance(mesh.at(w));
                if e < self.dist[w as usize] {
                    self.dist[w as usize] = e;
                    self.heap.push(Reverse((e.to_bits(), w)));
                }
            }
        }
    }

    /// Point `v`'s distance from the start, once settled.
    pub fn distance(&self, v: u32) -> f64 {
        self.dist[v as usize]
    }

    /// Grows or shrinks the masked area to reach point `to`.
    pub fn reach(&mut self, mesh: &mut SculptMesh, to: u32) {
        self.settle_to(mesh, to);
        let limit = self.dist[to as usize];
        if limit.is_infinite() {
            return;
        }
        let want = self
            .order
            .partition_point(|&v| self.dist[v as usize] <= limit);
        while self.shown < want {
            let v = self.order[self.shown];
            mesh.set_mask(v, self.value, &mut self.log);
            self.shown += 1;
        }
        while self.shown > want {
            self.shown -= 1;
            let v = self.order[self.shown];
            let before = self.log.original_mask(mesh, v);
            mesh.set_mask(v, before, &mut self.log);
        }
    }

    /// The expansion's changes so far, to carry and keep as one step.
    pub fn into_log(self) -> StrokeLog {
        self.log
    }

    /// Puts the mask back as it was before the expansion.
    pub fn cancel(mut self, mesh: &mut SculptMesh) {
        while self.shown > 0 {
            self.shown -= 1;
            let v = self.order[self.shown];
            let before = self.log.original_mask(mesh, v);
            mesh.set_mask(v, before, &mut self.log);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::test_meshes::wavy_surface;
    use werks_surface::convert::from_raw;

    fn flat(n: usize) -> SculptMesh {
        let mut raw = wavy_surface(n);
        for i in 0..raw.vertex_count() {
            let p = raw.positions()[i];
            raw.set_position(i, [p[0], p[1], 0.0]);
        }
        from_raw(&raw)
    }

    #[test]
    fn expand_follows_the_distance_along_the_surface() {
        let mut m = flat(5_000);
        let near = |m: &SculptMesh, x: f64, y: f64| {
            (0..m.point_count() as u32)
                .min_by(|&a, &b| {
                    let d = |v: u32| m.at(v).distance(DVec3::new(x, y, 0.0));
                    d(a).total_cmp(&d(b))
                })
                .unwrap()
        };
        let from = near(&m, 0.0, 0.0);
        let to = near(&m, 30.0, 0.0);
        let mut e = Expand::start(&m, from, false);
        e.reach(&mut m, to);
        let limit = e.distance(to);
        // Along edges, never shorter than straight, and close to it on a
        // fine flat grid.
        let straight = m.at(from).distance(m.at(to));
        assert!(
            limit >= straight - 1e-9 && limit < straight * 1.1,
            "{limit} {straight}"
        );
        for v in 0..m.point_count() as u32 {
            let masked = m.mask(v) == 1.0;
            let d = e.distance(v);
            assert_eq!(masked, d <= limit, "point {v} at {d}");
        }
        // Shrinks back, and Cancel leaves no mask.
        let half = near(&m, 10.0, 0.0);
        e.reach(&mut m, half);
        let n = m.masks().iter().filter(|&&x| x > 0.0).count();
        assert!(n > 0 && (n as f64) < 0.5 * m.point_count() as f64);
        e.cancel(&mut m);
        assert!(!m.has_mask());
    }

    #[test]
    fn masks_from_the_surface() {
        let m = flat(2_000);
        let s = MaskFromSettings::default();
        // A flat sheet has no cavity or curvature.
        assert!(from_cavity(&m, &s).iter().all(|&x| x == 0.0));
        assert!(from_curvature(&m, &s).iter().all(|&x| x == 0.0));
        // Facing the camera: free; facing away: masked.
        assert!(from_angle(&m, DVec3::Z, &s).iter().all(|&x| x == 0.0));
        assert!(from_angle(&m, -DVec3::Z, &s).iter().all(|&x| x == 1.0));
        // A hollow masks its bottom.
        let mut raw = wavy_surface(20_000);
        for i in 0..raw.vertex_count() {
            let p = raw.positions()[i];
            raw.set_position(i, [p[0], p[1], 0.0]);
        }
        let mut m = from_raw(&raw);
        let mut log = StrokeLog::start(&m);
        let pit = (0..m.point_count() as u32)
            .min_by(|&a, &b| m.at(a).length().total_cmp(&m.at(b).length()))
            .unwrap();
        m.move_point(
            pit,
            [m.position(pit)[0], m.position(pit)[1], -2.0],
            &mut log,
        );
        let c = from_cavity(&m, &MaskFromSettings { blur: 0, ..s });
        assert!(c[pit as usize] > 0.5);
        let mut log = StrokeLog::start(&m);
        put(&mut m, &c, Combine::Replace, &mut log);
        assert!(m.mask(pit) > 0.5);
        invert(&mut m, &mut log);
        assert!(m.mask(pit) < 0.5);
        clear(&mut m, &mut log);
        assert!(!m.has_mask());
    }
}
