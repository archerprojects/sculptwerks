//! SculptWerks — Weld, the tidy's first step | v0.0.36 | Monday 30 November 2026
//!
//! Joins points closer than the Weld Distance (production notes §4.5),
//! over the whole mesh or only inside given boxes (round the cut lines). Each group of points within the distance of one another
//! becomes one point, at the group's middle. Then, among the faces using
//! those points:
//!
//! * a face left with fewer than three different corners goes (Zero-Length
//!   Edges and the Zero-Area Faces they made);
//! * faces left on the same corners as others: those wound opposite ways
//!   cancel in pairs, both going (a fin folded flat); of those wound the
//!   same way one stays (Duplicate Faces).
//!
//! Loose points (used by no face) are left in place and dropped when the
//! mesh is packed for saving.
//!
//! The result is an [`Edit`] for the undo history: moved points, removed
//! faces, faces added in place of changed ones; the mesh is not touched
//! here. Points at exactly one place join first, by sorting; the places
//! left are then searched through a grid of Weld Distance cells, sorted,
//! not a map per point; distances in `f64`.

use werks_geom::DVec3;
use werks_mesh::history::Edit;
use werks_mesh::raw::RawMesh;

/// The Weld Distance offered first, in mm.
pub const DEFAULT_DISTANCE: f64 = 0.001;

/// Union-find with path halving.
struct Sets(Vec<u32>);

impl Sets {
    fn find(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let up = self.0[self.0[i as usize] as usize];
            self.0[i as usize] = up;
            i = up;
        }
        i
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b) as usize] = a.min(b);
        }
    }
}

/// The edit that welds `mesh` at `distance` mm: everywhere with `None`,
/// else only points inside the boxes of `regions` (each widened by the
/// distance).
pub fn weld(mesh: &RawMesh, distance: f64, regions: Option<&[(DVec3, DVec3)]>) -> Edit {
    let distance = distance.max(0.0);
    let p = |i: usize| {
        let q = mesh.positions()[i];
        DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
    };
    let live = |f: &usize| mesh.is_live(*f);
    // The points live faces use, and of those the ones to weld.
    let mut used = vec![false; mesh.vertex_count()];
    for f in (0..mesh.face_count()).filter(live) {
        for &v in mesh.face(f) {
            used[v as usize] = true;
        }
    }
    let inside = |q: DVec3| {
        regions.is_none_or(|boxes| {
            boxes.iter().any(|(lo, hi)| {
                q.cmpge(*lo - DVec3::splat(distance)).all()
                    && q.cmple(*hi + DVec3::splat(distance)).all()
            })
        })
    };
    let candidates: Vec<u32> = (0..mesh.vertex_count())
        .filter(|&i| used[i] && inside(p(i)))
        .map(|i| i as u32)
        .collect();
    let mut is_candidate = vec![false; mesh.vertex_count()];
    for &c in &candidates {
        is_candidate[c as usize] = true;
    }

    // Points at exactly one place join at once; one point stands for each
    // place in the grid search.
    let (place, places) = mesh.coincident_groups();
    let mut sets = Sets((0..mesh.vertex_count() as u32).collect());
    let mut first = vec![u32::MAX; places];
    for &c in &candidates {
        let f = &mut first[place[c as usize] as usize];
        if *f == u32::MAX {
            *f = c;
        } else {
            sets.join(*f, c);
        }
    }
    let reps: Vec<u32> = first.into_iter().filter(|&f| f != u32::MAX).collect();

    // Join places each with every other within the distance, through a
    // grid of cells one distance wide, sorted by cell.
    if distance > 0.0 {
        let cell = |q: DVec3| {
            let c = (q / distance).floor();
            (c.x as i64, c.y as i64, c.z as i64)
        };
        let mut keyed: Vec<((i64, i64, i64), u32)> =
            reps.iter().map(|&i| (cell(p(i as usize)), i)).collect();
        keyed.sort_unstable();
        for (n, &(c, i)) in keyed.iter().enumerate() {
            let pi = p(i as usize);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let k = (c.0 + dx, c.1 + dy, c.2 + dz);
                        // Each pair once: cells after this one, and later
                        // points in this one.
                        if k < c {
                            continue;
                        }
                        let start = if k == c {
                            n + 1
                        } else {
                            keyed.partition_point(|e| e.0 < k)
                        };
                        for &(kk, j) in &keyed[start..] {
                            if kk != k {
                                break;
                            }
                            if (p(j as usize) - pi).length() <= distance {
                                sets.join(i, j);
                            }
                        }
                    }
                }
            }
        }
    }

    // Each group's first point stands for it, at the group's middle.
    let mut edit = Edit::default();
    let mut members: Vec<(u32, u32)> = candidates.iter().map(|&i| (sets.find(i), i)).collect();
    members.sort_unstable();
    let mut remap: Vec<u32> = (0..mesh.vertex_count() as u32).collect();
    for group in members.chunk_by(|a, b| a.0 == b.0) {
        if group.len() < 2 {
            continue;
        }
        let rep = group[0].1;
        let mid = group.iter().map(|g| p(g.1 as usize)).sum::<DVec3>() / group.len() as f64;
        let mid = mid.as_vec3().to_array();
        let before = mesh.positions()[rep as usize];
        if mid != before {
            edit.moved.push((rep, before, mid));
        }
        for g in group {
            remap[g.1 as usize] = rep;
        }
    }

    // The faces touching candidates, as they will be.
    let mut touched: Vec<(Vec<u32>, u32, bool)> = Vec::new();
    for f in (0..mesh.face_count()).filter(live) {
        let old = mesh.face(f);
        if !old.iter().any(|&v| is_candidate[v as usize]) {
            continue;
        }
        let mut new: Vec<u32> = old.iter().map(|&v| remap[v as usize]).collect();
        new.dedup();
        while new.len() > 1 && new.first() == new.last() {
            new.pop();
        }
        let changed = new.as_slice() != old;
        let mut distinct = new.clone();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() < 3 {
            edit.removed.push(f as u32);
            continue;
        }
        touched.push((new, f as u32, changed));
    }
    // Faces on the same corners: opposite windings cancel in pairs; of
    // the rest, wound one way, the first stays.
    let mut keys: Vec<(Vec<u32>, usize)> = touched
        .iter()
        .enumerate()
        .map(|(n, (c, _, _))| {
            let mut k = c.clone();
            k.sort_unstable();
            (k, n)
        })
        .collect();
    keys.sort_unstable();
    let mut gone = vec![false; touched.len()];
    for run in keys.chunk_by(|a, b| a.0 == b.0) {
        if run.len() < 2 {
            continue;
        }
        let lead = &touched[run[0].1].0;
        let (same, opposite): (Vec<usize>, Vec<usize>) = run
            .iter()
            .map(|e| e.1)
            .partition(|&n| same_winding(lead, &touched[n].0));
        let keep = match same.len().cmp(&opposite.len()) {
            std::cmp::Ordering::Greater => Some(same[0]),
            std::cmp::Ordering::Less => Some(opposite[0]),
            std::cmp::Ordering::Equal => None,
        };
        for e in run {
            gone[e.1] = Some(e.1) != keep;
        }
    }
    for (n, (corners, f, changed)) in touched.into_iter().enumerate() {
        if gone[n] || changed {
            edit.removed.push(f);
        }
        if changed && !gone[n] {
            edit.added_faces.push(corners);
        }
    }
    edit.removed.sort_unstable();
    edit
}

/// Whether faces `a` and `b`, on the same corners, run round them the same
/// way.
fn same_winding(a: &[u32], b: &[u32]) -> bool {
    let start = |f: &[u32]| (0..f.len()).min_by_key(|&i| f[i]).unwrap_or(0);
    let (sa, sb) = (start(a), start(b));
    let n = a.len();
    (0..n).all(|k| a[(sa + k) % n] == b[(sb + k) % n])
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::history::History;

    /// A closed box of 12 triangles, each with its own points (an STL).
    fn stl_box(size: f32) -> RawMesh {
        let quad = werks_mesh::test_meshes::quad_box(size);
        let mut m = RawMesh::new("box");
        for t in quad.triangles().chunks(3) {
            let c: Vec<u32> = t
                .iter()
                .map(|&v| m.add_vertex(quad.positions()[v as usize]))
                .collect();
            m.add_face(&c);
        }
        m
    }

    #[test]
    fn an_stl_box_welds_to_eight_points() {
        let mut m = stl_box(10.0);
        assert_eq!(m.vertex_count(), 36);
        let edit = weld(&m, DEFAULT_DISTANCE, None);
        History::default().apply(&mut m, edit);
        let packed = m.compacted();
        assert_eq!((packed.vertex_count(), packed.face_count()), (8, 12));
        assert_eq!(crate::testcheck::faults(&packed), [0; 5]);
        assert_eq!(crate::testcheck::zero_area(&packed), 0);
        // Welding again changes nothing.
        assert!(weld(&m, DEFAULT_DISTANCE, None).is_empty());
    }

    #[test]
    fn short_edges_collapse_and_duplicates_go() {
        let mut m = RawMesh::new("t");
        for p in [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [10.0, 0.0005, 0.0],
            [10.0, 10.0, 0.0],
        ] {
            m.add_vertex(p);
        }
        m.add_face(&[0, 1, 2]);
        m.add_face(&[1, 3, 4]); // collapses: 1 and 3 are 0.0005 mm apart
        m.add_face(&[2, 0, 3]); // becomes 2, 0, 1: a duplicate of the first
        let mut h = History::default();
        let original = m.clone();
        let edit = weld(&m, DEFAULT_DISTANCE, None);
        h.apply(&mut m, edit);
        assert_eq!(m.live_face_count(), 1);
        assert!(h.undo(&mut m));
        assert_eq!(m, original);
    }

    #[test]
    fn a_fin_folded_flat_cancels_and_true_copies_keep_one() {
        assert!(same_winding(&[1, 2, 3], &[3, 1, 2]));
        assert!(!same_winding(&[1, 2, 3], &[3, 2, 1]));
        // Two faces back to back on one triangle's corners (a fin), and a
        // third face on another, copied the same way round.
        let mut m = RawMesh::new("t");
        for p in [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [10.0, 10.0, 0.0],
        ] {
            m.add_vertex(p);
        }
        m.add_face(&[0, 1, 2]);
        m.add_face(&[0, 2, 1]);
        m.add_face(&[1, 3, 2]);
        m.add_face(&[3, 2, 1]);
        let mut h = History::default();
        let edit = weld(&m, DEFAULT_DISTANCE, None);
        h.apply(&mut m, edit);
        assert_eq!(m.live_face_count(), 1);
        assert_eq!(m.compacted().face(0), [0, 1, 2]);
    }

    #[test]
    fn a_region_welds_only_inside_it() {
        let mut m = stl_box(10.0);
        let lo = m.bounds().map(|b| b.0).unwrap();
        let c = DVec3::new(f64::from(lo[0]), f64::from(lo[1]), f64::from(lo[2]));
        let corner = (c - DVec3::splat(0.1), c + DVec3::splat(0.1));
        let edit = weld(&m, DEFAULT_DISTANCE, Some(&[corner]));
        History::default().apply(&mut m, edit);
        // Only the points at that corner joined.
        let packed = m.compacted();
        let at_corner = packed.positions().iter().filter(|p| **p == lo).count();
        assert_eq!(at_corner, 1);
        assert!(packed.vertex_count() > 8);
    }
}
