//! SculptWerks — corner normals | v0.0.64 | Tuesday 22 December 2026
//!
//! One normal per corner of each live face, for the canvas and for export
//! (production notes §4.4 Normals, §4.8 smooth angle):
//!
//! * a corner with a **custom normal** ([`RawMesh::custom_normal`]) takes
//!   it;
//! * otherwise the area-weighted normals (summed in `f64`) of the faces at
//!   the corner's place (points at one place as one) that are joined to the
//!   corner's face round the place without crossing a **sharp edge**, and
//!   whose normals lie within the **smooth angle** of the corner's own face
//!   (180° or more takes every such face). A face with no area takes every
//!   face joined to it there.
//!
//! [`split_by_normals`] gives a copy whose points are split where their
//! corners' normals differ, with one normal per point, for formats that
//! hold a normal per point (glTF).
//!
//! Moved here from the renderer's own working (0.0.43) so the canvas and
//! export shade alike.

use std::collections::HashMap;

use werks_geom::DVec3;

use crate::raw::{NOT_IN, RawMesh, edge_key};

/// The normals of the corners of `mesh`'s live faces, face by face in
/// order, corner by corner (see the module notes).
pub fn corner_normals(mesh: &RawMesh, smooth_angle: f32) -> Vec<DVec3> {
    let p = mesh.positions();
    let (place, places) = mesh.coincident_groups();
    let at = |i: u32| {
        let q = p[i as usize];
        DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
    };
    let live: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    let area: Vec<DVec3> = live
        .iter()
        .map(|&f| {
            let c = mesh.face(f);
            (1..c.len() - 1)
                .map(|i| (at(c[i]) - at(c[0])).cross(at(c[i + 1]) - at(c[0])))
                .sum()
        })
        .collect();
    let unit: Vec<DVec3> = area.iter().map(|a| a.normalize_or_zero()).collect();
    // Sharp edges between places.
    let sharp: std::collections::HashSet<[u32; 2]> = mesh
        .sharp_edges()
        .iter()
        .map(|e| edge_key(place[e[0] as usize], place[e[1] as usize]))
        .collect();
    let any_sharp = !sharp.is_empty();
    // The corners at each place: (face by its place in `live`, the places
    // before and after it round the face).
    let mut start = vec![0u32; places + 1];
    for &f in &live {
        for &v in mesh.face(f) {
            start[place[v as usize] as usize + 1] += 1;
        }
    }
    for g in 0..places {
        start[g + 1] += start[g];
    }
    let mut fill = start.clone();
    let mut around = vec![(0u32, 0u32, 0u32); start[places] as usize];
    for (k, &f) in live.iter().enumerate() {
        let c = mesh.face(f);
        let n = c.len();
        for i in 0..n {
            let g = place[c[i] as usize] as usize;
            let before = place[c[(i + n - 1) % n] as usize];
            let after = place[c[(i + 1) % n] as usize];
            around[fill[g] as usize] = (k as u32, before, after);
            fill[g] += 1;
        }
    }
    let cos = if smooth_angle >= 180.0 {
        -2.0
    } else {
        f64::from(smooth_angle.max(0.0)).to_radians().cos() - 1e-9
    };
    // Per place, which corners round it are joined (not across a sharp
    // edge): a small union-find over the corners there.
    let fan = |g: usize| -> Vec<u32> {
        let list = &around[start[g] as usize..start[g + 1] as usize];
        let mut parent: Vec<u32> = (0..list.len() as u32).collect();
        if !any_sharp {
            return vec![0; list.len()];
        }
        fn find(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                let up = parent[parent[i as usize] as usize];
                parent[i as usize] = up;
                i = up;
            }
            i
        }
        let mut by_edge: HashMap<u32, u32> = HashMap::new();
        for (i, &(_, before, after)) in list.iter().enumerate() {
            for x in [before, after] {
                if x == g as u32 || sharp.contains(&edge_key(g as u32, x)) {
                    continue;
                }
                match by_edge.get(&x) {
                    Some(&j) => {
                        let (a, b) = (find(&mut parent, i as u32), find(&mut parent, j));
                        if a != b {
                            parent[a.max(b) as usize] = a.min(b);
                        }
                    }
                    None => {
                        by_edge.insert(x, i as u32);
                    }
                }
            }
        }
        (0..list.len() as u32)
            .map(|i| find(&mut parent, i))
            .collect()
    };
    let mut fans: Vec<Option<Vec<u32>>> = vec![None; places];
    let mut out = Vec::with_capacity(mesh.corner_count());
    for (k, &f) in live.iter().enumerate() {
        let own = unit[k];
        for (i, &v) in mesh.face(f).iter().enumerate() {
            if let Some(n) = mesh.custom_normal(f, i) {
                out.push(DVec3::new(
                    f64::from(n[0]),
                    f64::from(n[1]),
                    f64::from(n[2]),
                ));
                continue;
            }
            let g = place[v as usize] as usize;
            let list = &around[start[g] as usize..start[g + 1] as usize];
            let comp = fans[g].get_or_insert_with(|| fan(g));
            let mine = list
                .iter()
                .position(|&(h, ..)| h == k as u32)
                .map_or(0, |j| comp[j]);
            let mut sum = DVec3::ZERO;
            let mut last = u32::MAX;
            for (j, &(h, ..)) in list.iter().enumerate() {
                // A face meeting the place twice counts once.
                if h == last || comp[j] != mine {
                    continue;
                }
                last = h;
                if own == DVec3::ZERO || own.dot(unit[h as usize]) >= cos {
                    sum += area[h as usize];
                }
            }
            out.push(sum.normalize_or_zero());
        }
    }
    out
}

/// Whether `mesh` carries anything that splits its normals: a sharp edge
/// or a custom normal.
pub fn has_split_normals(mesh: &RawMesh) -> bool {
    !mesh.sharp_edges().is_empty() || mesh.has_custom_normals()
}

/// `mesh`'s live faces with their points split where their corners'
/// normals differ (angle 180°: only sharp edges and custom normals split),
/// each new point's normal, and each new point's source point in `mesh`
/// (so a caller can carry per-point data, such as sculpt-layer deltas,
/// through the split); groups go with the points.
pub fn split_by_normals(mesh: &RawMesh) -> (RawMesh, Vec<[f32; 3]>, Vec<u32>) {
    let normals = corner_normals(mesh, 180.0);
    let mut out = RawMesh::new(mesh.name.clone());
    for (g, group) in mesh.vertex_groups().iter().enumerate() {
        out.insert_vertex_group(g, group.name.clone());
        out.set_vertex_group_locked(g, group.locked);
    }
    let mut made: HashMap<(u32, [u32; 3]), u32> = HashMap::new();
    let mut points_normals: Vec<[f32; 3]> = Vec::new();
    let mut source: Vec<u32> = Vec::new();
    let mut corners = Vec::new();
    let mut c = 0;
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        corners.clear();
        for &v in mesh.face(f) {
            let n = normals[c];
            c += 1;
            let nf = [n.x as f32, n.y as f32, n.z as f32];
            let key = (v, nf.map(f32::to_bits));
            let p = *made.entry(key).or_insert_with(|| {
                let p = out.add_vertex(mesh.positions()[v as usize]);
                for (g, group) in mesh.vertex_groups().iter().enumerate() {
                    let w = group.weights[v as usize];
                    if w != NOT_IN {
                        out.set_weight(g, p as usize, Some(w));
                    }
                }
                points_normals.push(nf);
                source.push(v);
                p
            });
            corners.push(p);
        }
        out.add_face(&corners);
    }
    (out, points_normals, source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_meshes::quad_box;

    #[test]
    fn sharp_edges_split_the_shading_and_custom_normals_win() {
        let mut m = quad_box(10.0);
        // No sharp edges, 180°: every corner the mean of its three faces.
        let smooth = corner_normals(&m, 180.0);
        assert!(smooth.iter().all(|n| (n.x.abs() - n.y.abs()).abs() < 1e-9));
        // Every edge sharp: each corner its own face's normal (flat).
        for f in 0..m.face_count() {
            let c = m.face(f).to_vec();
            for k in 0..c.len() {
                m.set_sharp(c[k], c[(k + 1) % c.len()], true);
            }
        }
        let flat = corner_normals(&m, 180.0);
        let mut k = 0;
        for f in 0..m.face_count() {
            for _ in m.face(f) {
                let n = flat[k];
                k += 1;
                assert!(
                    [n.x, n.y, n.z].iter().filter(|c| c.abs() > 0.999).count() == 1,
                    "{n:?}"
                );
            }
        }
        let (split, normals, source) = split_by_normals(&m);
        assert_eq!(split.vertex_count(), 24);
        assert_eq!(normals.len(), 24);
        // One source point per split point, each a point of the original box.
        assert_eq!(source.len(), 24);
        assert!(source.iter().all(|&s| (s as usize) < m.vertex_count()));
        // A custom normal wins.
        m.set_custom_normal(0, 0, Some([0.0, 1.0, 0.0]));
        assert_eq!(corner_normals(&m, 30.0)[0], DVec3::Y);
    }
}
