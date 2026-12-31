//! SculptWerks — statistics | v0.0.2 | Friday 13 November 2026
//!
//! The figures the statistics overlay shows (production notes §4.9, as
//! SketchSmith's and MeshForge's Statistics): faces,
//! the points they use, shells (faces joined through shared edges, points at
//! one place counting as one), the box's size, and the volume when the mesh
//! is closed (every edge in exactly two faces), from the divergence theorem:
//! the signed volumes of the tetrahedra from the origin to each face, summed
//! in `f64`.

use crate::raw::RawMesh;
use werks_geom::DVec3;

/// A mesh's figures.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Statistics {
    /// Live faces.
    pub faces: usize,
    /// Points live faces use.
    pub points: usize,
    /// Pieces: faces joined through shared edges.
    pub shells: usize,
    /// The box's size along X, Y and Z, mm.
    pub size: [f64; 3],
    /// The enclosed volume, mm³, when the mesh is closed.
    pub volume: Option<f64>,
}

/// Works out `mesh`'s figures.
pub fn statistics(mesh: &RawMesh) -> Statistics {
    let (place, _) = mesh.coincident_groups();
    let live: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    let p = |v: u32| {
        let q = mesh.positions()[v as usize];
        DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
    };
    let mut used = vec![false; mesh.vertex_count()];
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let mut volume = 0.0;
    // Every side of every face by its two places, with its face.
    let mut sides: Vec<(u32, u32, usize)> = Vec::with_capacity(mesh.corner_count());
    for (k, &f) in live.iter().enumerate() {
        let c = mesh.face(f);
        for i in 0..c.len() {
            used[c[i] as usize] = true;
            let q = p(c[i]);
            lo = lo.min(q);
            hi = hi.max(q);
            let (a, b) = (place[c[i] as usize], place[c[(i + 1) % c.len()] as usize]);
            if a != b {
                sides.push((a.min(b), a.max(b), k));
            }
        }
        for i in 1..c.len() - 1 {
            volume += p(c[0]).dot(p(c[i]).cross(p(c[i + 1]))) / 6.0;
        }
    }
    sides.sort_unstable();
    // Shells by union-find over faces sharing a side; closed when every
    // side is in exactly two faces.
    let mut parent: Vec<usize> = (0..live.len()).collect();
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut closed = true;
    let mut i = 0;
    while i < sides.len() {
        let mut j = i + 1;
        while j < sides.len() && (sides[j].0, sides[j].1) == (sides[i].0, sides[i].1) {
            let (a, b) = (root(&mut parent, sides[i].2), root(&mut parent, sides[j].2));
            parent[b] = a;
            j += 1;
        }
        closed &= j - i == 2;
        i = j;
    }
    let shells = (0..live.len())
        .filter(|&k| root(&mut parent, k) == k)
        .count();
    Statistics {
        faces: live.len(),
        points: used.iter().filter(|u| **u).count(),
        shells,
        size: if live.is_empty() {
            [0.0; 3]
        } else {
            (hi - lo).to_array()
        },
        volume: (closed && !live.is_empty()).then_some(volume),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_one_closed_shell_of_its_volume() {
        let s = statistics(&crate::test_meshes::quad_box(10.0));
        assert_eq!((s.faces, s.points, s.shells), (6, 8, 1));
        assert_eq!(s.size, [10.0, 10.0, 10.0]);
        assert!(s.volume.is_some_and(|v| (v - 1000.0).abs() < 1e-9));
    }

    #[test]
    fn an_open_sheet_has_no_volume_and_two_boxes_are_two_shells() {
        let mut open = crate::test_meshes::quad_box(10.0);
        open.set_removed(1, true);
        let s = statistics(&open);
        assert_eq!((s.faces, s.shells, s.volume), (5, 1, None));
        // A second box 30 mm along X, apart from the first.
        let mut two = crate::test_meshes::quad_box(10.0);
        let other = crate::test_meshes::quad_box(10.0);
        let base = two.vertex_count() as u32;
        for p in other.positions() {
            two.add_vertex([p[0] + 30.0, p[1], p[2]]);
        }
        for f in 0..other.face_count() {
            let corners: Vec<u32> = other.face(f).iter().map(|&v| base + v).collect();
            two.add_face(&corners);
        }
        let s = statistics(&two);
        assert_eq!(s.shells, 2);
        assert!(s.volume.is_some_and(|v| (v - 2000.0).abs() < 1e-9));
    }
}
