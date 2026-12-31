//! SculptWerks — stroke undo | v0.0.12 | Saturday 14 November 2026
//!
//! Each stroke is one undo step (production notes §3, M03). While it goes
//! on, a [`StrokeLog`] notes what it changes, the first time it changes
//! it: each point's place before it moved, and each triangle there before
//! the stroke that it made dead. Points and triangles the stroke adds go
//! on the end of the mesh's arrays, so the mesh's sizes before the stroke
//! are enough to find them.
//!
//! When the stroke ends, [`StrokeLog::finish`] makes the [`Step`]: the
//! notes with what each thing became, so the stroke can be taken back
//! ([`Step::undo`]) and done again ([`Step::redo`]). A step holds only what
//! the stroke reached, so it costs in proportion to the stroke, not to the
//! mesh, and taking it back marks only the nodes it touched for upload.
//!
//! The steps of one sculpting session are kept in [`Strokes`]; a new stroke
//! forgets what was undone.

use werks_mesh::raw::RawMesh;

use crate::mesh::{DEAD, SculptMesh};

/// What a stroke has changed so far.
#[derive(Debug, Clone, Default)]
pub struct StrokeLog {
    points_before: usize,
    tris_before: usize,
    /// Points there before the stroke that moved: where each was.
    moved: Vec<(u32, [f32; 3])>,
    /// Per point there before the stroke: 0, or its place in `moved` plus
    /// one.
    first: Vec<u32>,
    /// Points there before the stroke whose mask changed: its value before.
    masked: Vec<(u32, f32)>,
    /// Per point: 0, or its place in `masked` plus one.
    mask_first: Vec<u32>,
    /// Triangles there before the stroke that it made dead: corners, node.
    killed: Vec<(u32, [u32; 3], u32)>,
}

impl StrokeLog {
    /// Starts a stroke on `m`.
    pub fn start(m: &SculptMesh) -> Self {
        Self {
            points_before: m.point_count(),
            tris_before: m.triangle_count(),
            first: vec![0; m.point_count()],
            mask_first: vec![0; m.point_count()],
            ..Self::default()
        }
    }

    /// Notes that point `v` is about to move from `was`.
    pub fn note_move(&mut self, v: u32, was: [f32; 3]) {
        if let Some(f) = self.first.get_mut(v as usize)
            && *f == 0
        {
            self.moved.push((v, was));
            *f = self.moved.len() as u32;
        }
    }

    /// Notes that point `v`'s mask is about to change from `was`.
    pub fn note_mask(&mut self, v: u32, was: f32) {
        if let Some(f) = self.mask_first.get_mut(v as usize)
            && *f == 0
        {
            self.masked.push((v, was));
            *f = self.masked.len() as u32;
        }
    }

    /// Every point moved so far that was there before the stroke, with
    /// where it was.
    pub fn originals(&self) -> Vec<(u32, [f32; 3])> {
        self.moved.clone()
    }

    /// Every mask changed so far, with its value before.
    pub fn mask_originals(&self) -> Vec<(u32, f32)> {
        self.masked.clone()
    }

    /// The points there before the stroke whose mask changed.
    pub fn masked_points(&self) -> impl Iterator<Item = u32> + '_ {
        self.masked.iter().map(|&(v, _)| v)
    }

    /// Point `v`'s mask when the stroke started.
    pub fn original_mask(&self, m: &SculptMesh, v: u32) -> f32 {
        match self.mask_first.get(v as usize) {
            Some(&i) if i > 0 => self.masked[i as usize - 1].1,
            _ => m.mask(v),
        }
    }

    /// Notes that triangle `t` (corners `corners`, in node `node`) is about
    /// to be made dead.
    pub fn note_kill(&mut self, t: u32, corners: [u32; 3], node: u32) {
        if (t as usize) < self.tris_before {
            self.killed.push((t, corners, node));
        }
    }

    /// Where point `v` was when the stroke started.
    pub fn original(&self, m: &SculptMesh, v: u32) -> [f32; 3] {
        match self.first.get(v as usize) {
            Some(&i) if i > 0 => self.moved[i as usize - 1].1,
            _ => m.position(v),
        }
    }

    /// Whether the stroke has changed nothing.
    pub fn is_empty(&self, m: &SculptMesh) -> bool {
        self.moved.is_empty()
            && self.masked.is_empty()
            && self.killed.is_empty()
            && m.point_count() == self.points_before
            && m.triangle_count() == self.tris_before
    }

    /// The mesh's number of points when the stroke started.
    pub fn points_before(&self) -> usize {
        self.points_before
    }

    /// The mesh's number of triangles when the stroke started.
    pub fn tris_before(&self) -> usize {
        self.tris_before
    }

    /// The triangles there before the stroke that it made dead: corners
    /// and node before.
    pub fn killed(&self) -> &[(u32, [u32; 3], u32)] {
        &self.killed
    }

    /// The points moved so far that were there before the stroke.
    pub fn moved_points(&self) -> impl Iterator<Item = u32> + '_ {
        self.moved.iter().map(|&(v, _)| v)
    }

    /// The stroke as an undo step, with what each change became.
    pub fn finish(self, m: &SculptMesh) -> Step {
        let moved = self
            .moved
            .iter()
            .map(|&(v, before)| (v, before, m.position(v)))
            .collect();
        let added_points = (self.points_before..m.point_count())
            .map(|v| AddedPoint {
                at: m.pos[v],
                weights: m.weights_of(v as u32),
                mask: m.mask[v],
                raw: m.raw_point[v],
            })
            .collect();
        let added_tris = (self.tris_before..m.triangle_count())
            .map(|t| AddedTri {
                corners: m.tris[t],
                node: m.tri_node[t],
                raw: m.raw_face[t],
            })
            .collect();
        let masked = self
            .masked
            .iter()
            .map(|&(v, before)| (v, before, m.mask(v)))
            .collect();
        Step {
            points_before: self.points_before,
            tris_before: self.tris_before,
            moved,
            masked,
            killed: self.killed,
            added_points,
            added_tris,
        }
    }
}

/// A point a stroke added, as it was at the stroke's end.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedPoint {
    at: [f32; 3],
    weights: Vec<f32>,
    mask: f32,
    raw: u32,
}

/// A triangle a stroke added, as it was at the stroke's end ([`DEAD`]
/// corners if the stroke also made it dead).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AddedTri {
    corners: [u32; 3],
    node: u32,
    raw: u32,
}

/// One stroke, to take back or do again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    points_before: usize,
    tris_before: usize,
    moved: Vec<(u32, [f32; 3], [f32; 3])>,
    masked: Vec<(u32, f32, f32)>,
    killed: Vec<(u32, [u32; 3], u32)>,
    added_points: Vec<AddedPoint>,
    added_tris: Vec<AddedTri>,
}

impl Step {
    /// Whether the step changed only where points are, not the triangles.
    pub fn keeps_topology(&self) -> bool {
        self.killed.is_empty() && self.added_points.is_empty() && self.added_tris.is_empty()
    }

    /// The points the step moved or added.
    fn points(&self) -> impl Iterator<Item = u32> + '_ {
        self.moved
            .iter()
            .map(|&(v, _, _)| v)
            .chain((0..self.added_points.len()).map(|i| (self.points_before + i) as u32))
    }

    /// Takes the step back from `m` (and from `raw`, the mesh it was
    /// carried to), marking the nodes it reaches for upload.
    pub fn undo(&self, m: &mut SculptMesh, raw: &mut RawMesh) {
        let mut nodes = Vec::new();
        for t in self.tris_before..m.triangle_count() {
            let t = t as u32;
            if m.is_live(t) {
                nodes.push(m.tri_node[t as usize]);
                m.unlink(t);
                if let Some(&f) = m.raw_face.get(t as usize)
                    && f != u32::MAX
                {
                    raw.set_removed(f as usize, true);
                }
            }
        }
        m.tris.truncate(self.tris_before);
        m.real.truncate(self.tris_before);
        m.tri_node.truncate(self.tris_before);
        m.tri_slot.truncate(self.tris_before);
        m.raw_face.truncate(self.tris_before);
        for &(t, corners, node) in &self.killed {
            m.tris[t as usize] = corners;
            m.tri_node[t as usize] = node;
            m.link(t);
            nodes.push(node);
            raw.set_removed(m.raw_face[t as usize] as usize, false);
        }
        for &(v, before, _) in &self.moved {
            m.pos[v as usize] = before;
            raw.set_position(m.raw_point[v as usize] as usize, before);
        }
        for &(v, before, _) in &self.masked {
            m.put_mask(v, before);
            raw.set_mask(m.raw_point[v as usize] as usize, before);
        }
        m.truncate_points(self.points_before);
        let moved: Vec<u32> = self.moved.iter().map(|&(v, _, _)| v).collect();
        m.touch_points(&moved);
        m.touch_nodes(&nodes);
    }

    /// Does the step again on `m` (and on `raw`).
    pub fn redo(&self, m: &mut SculptMesh, raw: &mut RawMesh) {
        for &(v, _, after) in &self.moved {
            m.pos[v as usize] = after;
            raw.set_position(m.raw_point[v as usize] as usize, after);
        }
        for &(v, _, after) in &self.masked {
            m.put_mask(v, after);
            raw.set_mask(m.raw_point[v as usize] as usize, after);
        }
        for p in &self.added_points {
            let v = m.add_point(p.at, &p.weights, p.mask);
            m.raw_point[v as usize] = p.raw;
        }
        let mut nodes = Vec::new();
        for &(t, _, node) in &self.killed {
            if m.is_live(t) {
                m.unlink(t);
                m.tris[t as usize] = [DEAD; 3];
                raw.set_removed(m.raw_face[t as usize] as usize, true);
            }
            nodes.push(node);
        }
        for a in &self.added_tris {
            let t = m.tris.len() as u32;
            m.tris.push(a.corners);
            m.real.push(crate::mesh::ALL_REAL);
            m.tri_node.push(a.node);
            m.tri_slot.push(0);
            m.raw_face.push(a.raw);
            if a.corners[0] != DEAD {
                m.link(t);
                if a.raw != u32::MAX {
                    raw.set_removed(a.raw as usize, false);
                }
            }
            nodes.push(a.node);
        }
        let points: Vec<u32> = self.points().collect();
        m.touch_points(&points);
        m.touch_nodes(&nodes);
    }
}

/// The strokes of one sculpting session, to undo and redo.
#[derive(Debug, Clone, Default)]
pub struct Strokes {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl Strokes {
    /// Keeps `step` as the last stroke, forgetting what was undone. An
    /// empty step is not kept; returns whether it was.
    pub fn push(&mut self, step: Step) -> bool {
        if step == Step::default()
            || (step.moved.is_empty() && step.masked.is_empty() && step.keeps_topology())
        {
            return false;
        }
        self.done.push(step);
        self.undone.clear();
        true
    }

    /// Takes the last stroke back. Returns whether there was one.
    pub fn undo(&mut self, m: &mut SculptMesh, raw: &mut RawMesh) -> bool {
        let Some(step) = self.done.pop() else {
            return false;
        };
        step.undo(m, raw);
        self.undone.push(step);
        true
    }

    /// Does the last stroke taken back again. Returns whether there was
    /// one.
    pub fn redo(&mut self, m: &mut SculptMesh, raw: &mut RawMesh) -> bool {
        let Some(step) = self.undone.pop() else {
            return false;
        };
        step.redo(m, raw);
        self.done.push(step);
        true
    }

    /// Whether there is a stroke to take back.
    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    /// Whether there is a stroke to do again.
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The bytes the kept strokes hold, roughly.
    pub fn bytes(&self) -> usize {
        self.done
            .iter()
            .chain(&self.undone)
            .map(|s| {
                s.moved.len() * 28
                    + s.killed.len() * 20
                    + s.added_points.len()
                        * (24 + s.added_points.first().map_or(0, |p| p.weights.len() * 4))
                    + s.added_tris.len() * 20
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{carry, from_raw};
    use werks_geom::DVec3;
    use werks_mesh::test_meshes::wavy_surface;

    /// The live faces of `raw` as sorted corner positions, for comparing.
    fn shape(raw: &RawMesh) -> Vec<Vec<[u32; 3]>> {
        let mut faces: Vec<Vec<[u32; 3]>> = (0..raw.face_count())
            .filter(|&f| raw.is_live(f))
            .map(|f| {
                let mut c: Vec<[u32; 3]> = raw
                    .face(f)
                    .iter()
                    .map(|&v| raw.positions()[v as usize].map(f32::to_bits))
                    .collect();
                c.sort_unstable();
                c
            })
            .collect();
        faces.sort();
        faces
    }

    #[test]
    fn a_stroke_undoes_and_redoes_exactly() {
        let mut raw = wavy_surface(5_000);
        let original = shape(&raw);
        let mut m = from_raw(&raw);
        let before_points: Vec<[f32; 3]> = m.positions().to_vec();
        let mut strokes = Strokes::default();

        let mut log = StrokeLog::start(&m);
        for v in [3u32, 4, 5, 40] {
            let to = (m.at(v) + DVec3::new(0.0, 0.0, 2.5)).as_vec3().to_array();
            m.move_point(v, to, &mut log);
            // A second move keeps the first place.
            m.move_point(v, to, &mut log);
        }
        let t = m.point_triangles(7)[0];
        let node = m.node_of(t);
        let [a, b, c] = m.triangle(t);
        m.kill_triangle(t, &mut log);
        let mid = (m.at(a) + m.at(b)) * 0.5;
        let p = m.add_point(mid.as_vec3().to_array(), &[], 0.0);
        m.add_triangle([a, p, c], node);
        m.add_triangle([p, b, c], node);
        assert_eq!(log.original(&m, 3), before_points[3]);
        carry(&mut m, &log, &mut raw);
        let after = shape(&raw);
        assert!(strokes.push(log.finish(&m)));

        assert!(strokes.undo(&mut m, &mut raw));
        assert_eq!(shape(&raw), original);
        assert_eq!(m.positions(), &before_points[..]);
        assert_eq!(m.live_triangle_count(), 5_000);
        assert!(strokes.redo(&mut m, &mut raw));
        assert_eq!(shape(&raw), after);
        assert_eq!(m.live_triangle_count(), 5_001);
        assert!(!strokes.redo(&mut m, &mut raw));
        assert!(strokes.undo(&mut m, &mut raw) && !strokes.undo(&mut m, &mut raw));
        assert!(strokes.can_redo());
        // Each node's list and every point's triangles agree after it all.
        for (i, n) in m.nodes().iter().enumerate() {
            for &t in &n.tris {
                assert_eq!(m.node_of(t), i as u32);
                for v in m.triangle(t) {
                    assert!(m.point_triangles(v).contains(&t));
                }
            }
        }
        // An empty stroke is not kept.
        let log = StrokeLog::start(&m);
        assert!(!strokes.push(log.finish(&m)));
        assert!(strokes.can_redo());
    }
}
