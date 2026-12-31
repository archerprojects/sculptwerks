//! # werks-detail
//!
//! SculptWerks — detail tier (subdivision) | v0.0.61 | Tuesday 22 December 2026
//!
//! The detail tier builds smooth, high-resolution geometry over a quad base
//! by Catmull-Clark subdivision (production notes §4.1, §8). This crate holds
//! the subdivision algorithm; the level stack it fills is [`werks_mesh::detail`],
//! so the stack travels with the object through undo and the native file.
//!
//! Stage 1 (M08) is one subdivision step and the level stack. Per-level
//! displacement, reproject and sculpt layers follow in later stages; this
//! crate's public surface grows with them.
//!
//! Catmull-Clark rules (every computation in `f64`, production notes §2
//! item 8): each face gives a face point at its centroid; each edge gives an
//! edge point; each original vertex moves. An interior edge point is the
//! average of its two endpoints and the two neighbouring face points; a
//! boundary edge point (an edge on one face only) is the edge's midpoint, so
//! open borders stay a crease. An interior vertex of valence `n` moves to
//! `(F + 2R + (n − 3)P) / n`, where `F` is the average of the neighbouring
//! face points, `R` the average of the incident edge midpoints and `P` the
//! old position. A boundary vertex follows the cubic B-spline crease rule
//! `(A + 6P + B) / 8` through its two boundary neighbours `A` and `B`, so the
//! border curve stays put; a vertex with any other boundary count is held
//! fixed. Each face of `k` corners is then split into `k` quads, keeping the
//! winding, so a quad base stays all quads.

use std::collections::HashMap;
use werks_mesh::raw::RawMesh;

type V3 = [f64; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn f32_of(a: V3) -> [f32; 3] {
    [a[0] as f32, a[1] as f32, a[2] as f32]
}

fn edge_key(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

/// One undirected edge of the control mesh: how many faces use it and the
/// sum of those faces' face points.
struct Edge {
    faces: u32,
    face_sum: V3,
}

/// The number of triangles one Catmull-Clark step would make from `mesh`:
/// each live face of `k` corners becomes `k` quads, each two triangles. Used
/// to warn before a subdivision past the detail budget (M12, §4.10).
pub fn subdivided_tris(mesh: &RawMesh) -> u64 {
    (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .map(|f| 2 * mesh.face(f).len() as u64)
        .sum()
}

/// One Catmull-Clark subdivision of `mesh`, returning a finer mesh of quads
/// (see the module docs for the rules). Removed faces are dropped; the name
/// carries over. Geometry only: groups, mask, selection and sharp edges are
/// not carried in this stage.
pub fn subdivide(mesh: &RawMesh) -> RawMesh {
    let pos: Vec<V3> = mesh
        .positions()
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])
        .collect();
    let np = pos.len();
    let faces: Vec<Vec<usize>> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .map(|f| mesh.face(f).iter().map(|&i| i as usize).collect())
        .collect();

    // Face points: the centroid of each face.
    let face_pt: Vec<V3> = faces
        .iter()
        .map(|c| {
            scale(
                c.iter().fold([0.0; 3], |a, &v| add(a, pos[v])),
                1.0 / c.len() as f64,
            )
        })
        .collect();

    // Edges: face count and the sum of adjacent face points.
    let mut edges: HashMap<(usize, usize), Edge> = HashMap::new();
    for (fi, c) in faces.iter().enumerate() {
        let k = c.len();
        for i in 0..k {
            let e = edges.entry(edge_key(c[i], c[(i + 1) % k])).or_insert(Edge {
                faces: 0,
                face_sum: [0.0; 3],
            });
            e.faces += 1;
            e.face_sum = add(e.face_sum, face_pt[fi]);
        }
    }

    // Per-vertex accumulation for the vertex rule, and boundary neighbours
    // for the crease rule.
    let mut boundary = vec![false; np];
    let mut bnd_neighbours: Vec<Vec<usize>> = vec![Vec::new(); np];
    let mut v_face_sum = vec![[0.0; 3]; np];
    let mut v_face_n = vec![0u32; np];
    let mut v_mid_sum = vec![[0.0; 3]; np];
    let mut v_edge_n = vec![0u32; np];
    for (&(a, b), e) in &edges {
        let mid = scale(add(pos[a], pos[b]), 0.5);
        v_mid_sum[a] = add(v_mid_sum[a], mid);
        v_mid_sum[b] = add(v_mid_sum[b], mid);
        v_edge_n[a] += 1;
        v_edge_n[b] += 1;
        if e.faces == 1 {
            boundary[a] = true;
            boundary[b] = true;
            bnd_neighbours[a].push(b);
            bnd_neighbours[b].push(a);
        }
    }
    for (fi, c) in faces.iter().enumerate() {
        for &v in c {
            v_face_sum[v] = add(v_face_sum[v], face_pt[fi]);
            v_face_n[v] += 1;
        }
    }

    let mut out = RawMesh::new(mesh.name.clone());

    // Moved original vertices keep indices 0..np.
    for v in 0..np {
        let p = if boundary[v] {
            let n = &bnd_neighbours[v];
            if n.len() == 2 {
                scale(
                    add(add(pos[n[0]], pos[n[1]]), scale(pos[v], 6.0)),
                    1.0 / 8.0,
                )
            } else {
                pos[v]
            }
        } else if v_face_n[v] > 0 {
            let n = v_face_n[v] as f64;
            let f_avg = scale(v_face_sum[v], 1.0 / n);
            let r_avg = scale(v_mid_sum[v], 1.0 / v_edge_n[v] as f64);
            scale(
                add(add(f_avg, scale(r_avg, 2.0)), scale(pos[v], n - 3.0)),
                1.0 / n,
            )
        } else {
            pos[v]
        };
        out.add_vertex(f32_of(p));
    }

    // Face points next, so face `fi` is at `np + fi`.
    let face_base = np;
    for &fp in &face_pt {
        out.add_vertex(f32_of(fp));
    }

    // Edge points, in first-seen face order for a stable result.
    let mut edge_pt: HashMap<(usize, usize), u32> = HashMap::new();
    for c in &faces {
        let k = c.len();
        for i in 0..k {
            let a = c[i];
            let b = c[(i + 1) % k];
            let key = edge_key(a, b);
            if edge_pt.contains_key(&key) {
                continue;
            }
            let e = &edges[&key];
            let ends = add(pos[a], pos[b]);
            let p = if e.faces == 1 {
                scale(ends, 0.5)
            } else {
                // Endpoints plus every adjacent face point; the classic
                // `(a + b + f1 + f2) / 4` for a manifold edge.
                scale(add(ends, e.face_sum), 1.0 / (2.0 + e.faces as f64))
            };
            edge_pt.insert(key, out.add_vertex(f32_of(p)));
        }
    }

    // Split each face into one quad per corner, keeping the winding.
    for (fi, c) in faces.iter().enumerate() {
        let k = c.len();
        let fp = (face_base + fi) as u32;
        for i in 0..k {
            let prev = c[(i + k - 1) % k];
            let cur = c[i];
            let next = c[(i + 1) % k];
            let e_next = edge_pt[&edge_key(cur, next)];
            let e_prev = edge_pt[&edge_key(prev, cur)];
            out.add_face(&[cur as u32, e_next, fp, e_prev]);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::detail::DetailStack;
    use werks_mesh::test_meshes::quad_box;

    /// Catmull-Clark is affine-equivariant, so translating a quad base by
    /// `+5 mm` in x and recomputing moves every point of the top level by the
    /// same `+5 mm`: a broad edit at the base carries through the levels above
    /// it (production notes §4.1), tested here with the real subdivision.
    #[test]
    fn a_coarse_move_carries_through_every_level() {
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(subdivide(s.shown()));
        s.push(subdivide(s.shown()));
        let top_before: Vec<[f32; 3]> = s.shown().positions().to_vec();
        s.step_down();
        s.step_down();
        assert_eq!(s.current(), 0);
        let mut cage = s.shown().clone();
        for i in 0..cage.vertex_count() {
            let p = cage.positions()[i];
            cage.set_position(i, [p[0] + 5.0, p[1], p[2]]);
        }
        s.capture_shown(&cage, subdivide);
        s.recompute_above(subdivide);
        s.step_up();
        s.step_up();
        let top_after = s.shown().positions();
        assert_eq!(top_after.len(), top_before.len());
        for (b, a) in top_before.iter().zip(top_after) {
            assert!(
                (a[0] - (b[0] + 5.0)).abs() < 1e-3
                    && (a[1] - b[1]).abs() < 1e-3
                    && (a[2] - b[2]).abs() < 1e-3,
                "top point moved with the base: {b:?} -> {a:?}"
            );
        }
    }

    #[test]
    fn a_fresh_level_stack_matches_plain_subdivision() {
        // Two pushes with no edits reconstruct the plain double subdivision.
        let plain = subdivide(&subdivide(&quad_box(10.0)));
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(subdivide(s.shown()));
        s.push(subdivide(s.shown()));
        assert_eq!(s.shown().positions(), plain.positions());
        assert_eq!(s.shown().face_count(), plain.face_count());
    }

    #[test]
    fn reproject_leaves_the_shown_surface_in_place() {
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(subdivide(s.shown()));
        s.push(subdivide(s.shown()));
        // A detail bump at the top level.
        let mut top = s.shown().clone();
        let p = top.positions()[0];
        top.set_position(0, [p[0], p[1], p[2] + 1.5]);
        s.capture_shown(&top, subdivide);
        let before: Vec<[f32; 3]> = s.shown().positions().to_vec();
        s.reproject(subdivide);
        let after = s.shown().positions();
        for (b, a) in before.iter().zip(after) {
            for k in 0..3 {
                assert!((b[k] - a[k]).abs() < 1e-3, "reproject keeps the surface");
            }
        }
    }

    fn bounds(m: &RawMesh) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in m.positions() {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        (lo, hi)
    }

    /// A flat sheet of `n × n` quads in z = 0 from 0 to `n` in x and y.
    fn grid(n: usize) -> RawMesh {
        let mut m = RawMesh::new("grid");
        for y in 0..=n {
            for x in 0..=n {
                m.add_vertex([x as f32, y as f32, 0.0]);
            }
        }
        let at = |x: usize, y: usize| (y * (n + 1) + x) as u32;
        for y in 0..n {
            for x in 0..n {
                m.add_face(&[at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)]);
            }
        }
        m
    }

    #[test]
    fn closed_box_counts_follow_catmull_clark() {
        let m = quad_box(10.0);
        assert_eq!((m.vertex_count(), m.face_count()), (8, 6));
        let s = subdivide(&m);
        // 8 moved vertices + 6 face points + 12 edge points = 26; 6 × 4 quads.
        assert_eq!(s.vertex_count(), 26);
        assert_eq!(s.face_count(), 24);
        for f in 0..s.face_count() {
            assert_eq!(s.face(f).len(), 4, "every new face is a quad");
        }
    }

    #[test]
    fn subdivided_tris_counts_two_per_corner() {
        // Six quads → 24 corners → 48 triangles.
        assert_eq!(subdivided_tris(&quad_box(10.0)), 48);
        // One step gives 24 quads → 96 corners → 192 triangles.
        assert_eq!(subdivided_tris(&subdivide(&quad_box(10.0))), 192);
    }

    #[test]
    fn a_flat_grid_stays_flat_and_inside_its_border() {
        let m = grid(2);
        let (lo0, hi0) = bounds(&m);
        let s = subdivide(&m);
        for p in s.positions() {
            assert!(p[2].abs() < 1e-5, "z stays zero, was {}", p[2]);
        }
        let (lo, hi) = bounds(&s);
        for a in 0..3 {
            assert!(lo[a] >= lo0[a] - 1e-4 && hi[a] <= hi0[a] + 1e-4);
        }
    }

    #[test]
    fn an_open_face_keeps_its_border_a_crease() {
        // A single quad is all boundary: subdivision must leave it planar and
        // within the original square (the crease rule, not the smooth rule).
        let mut m = RawMesh::new("quad");
        for p in [
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 4.0, 0.0],
            [0.0, 4.0, 0.0],
        ] {
            m.add_vertex(p);
        }
        m.add_face(&[0, 1, 2, 3]);
        let s = subdivide(&m);
        assert_eq!(s.face_count(), 4);
        for p in s.positions() {
            assert!(p[2].abs() < 1e-5);
            assert!((0.0..=4.0).contains(&p[0]) && (0.0..=4.0).contains(&p[1]));
        }
    }

    #[test]
    fn removed_faces_are_dropped() {
        // quad_box without its first face subdivides into 5 × 4 = 20 quads.
        let mut m = quad_box(10.0);
        m.set_removed(0, true);
        let s = subdivide(&m);
        assert_eq!(s.face_count(), 20);
    }
}
