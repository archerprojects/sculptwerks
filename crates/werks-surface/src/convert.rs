//! SculptWerks — to and from the raw mesh | v0.0.39 | Tuesday 1 December 2026
//!
//! The scene keeps each object as a raw mesh (`werks_mesh::raw`): faces of
//! any size. Sculpting works on triangles (`mesh.rs`):
//!
//! * [`from_raw`] makes the sculpt mesh of an object: each live face fanned
//!   into triangles, which remember the face's real edges (so the canvas
//!   still draws a quad as a quad) and the face they came from; each point
//!   remembers its raw point; the vertex groups come along. Points are
//!   renumbered node by node, so the points a stroke moves sit together and
//!   go up to the GPU in few pieces.
//! * [`carry`] puts what a stroke changed into the raw mesh as it ends:
//!   points moved there too; points and triangles added go on its end;
//!   triangles made dead have their faces marked removed. The raw mesh is
//!   so always the object as sculpted, for saving, exporting and the
//!   statistics, without being made again from the sculpt mesh. Undo and
//!   redo carry themselves (`undo.rs`).
//! * [`to_raw`] (0.0.39) is the sculpt mesh as a raw mesh of its live
//!   triangles, its groups and mask with it: the modifier stack's input
//!   while a stroke runs, and Displace's refined mesh.
//! * [`triangulated`] is the raw mesh with every face fanned into
//!   triangles, for dynamic topology, which works only on triangles.

use werks_mesh::raw::{NOT_IN, RawMesh};

use crate::mesh::{DEAD, Group, SculptMesh};
use crate::undo::StrokeLog;

/// The sculpt mesh of `raw`'s live faces.
pub fn from_raw(raw: &RawMesh) -> SculptMesh {
    let mut tris = Vec::with_capacity(raw.triangle_count());
    let mut real = Vec::with_capacity(raw.triangle_count());
    let mut raw_face = Vec::with_capacity(raw.triangle_count());
    let mut triangulated = true;
    for f in (0..raw.face_count()).filter(|&f| raw.is_live(f)) {
        let c = raw.face(f);
        let n = c.len();
        triangulated &= n == 3;
        for i in 1..n - 1 {
            tris.push([c[0], c[i], c[i + 1]]);
            // The fan's outer edge always; the edge back to the first
            // corner on the last triangle; the edge from it on the first.
            real.push(1 | if i == n - 2 { 2 } else { 0 } | if i == 1 { 4 } else { 0 });
            raw_face.push(f as u32);
        }
    }
    let groups = raw
        .vertex_groups()
        .iter()
        .map(|g| Group {
            name: g.name.clone(),
            weights: g.weights.clone(),
        })
        .collect();
    let raw_point = (0..raw.vertex_count() as u32).collect();
    let mask = (0..raw.vertex_count()).map(|p| raw.mask(p)).collect();
    let mut m = SculptMesh::assemble(
        &raw.name,
        raw.positions().to_vec(),
        tris,
        real,
        raw_point,
        raw_face,
        groups,
        mask,
        triangulated,
    );
    renumber_by_node(&mut m);
    m
}

/// Renumbers the points in the order the nodes first use them, unused
/// points last.
fn renumber_by_node(m: &mut SculptMesh) {
    let count = m.pos.len();
    let mut new_of = vec![u32::MAX; count];
    let mut next = 0u32;
    for node in &m.nodes {
        for &t in &node.tris {
            for &v in &m.tris[t as usize] {
                if new_of[v as usize] == u32::MAX {
                    new_of[v as usize] = next;
                    next += 1;
                }
            }
        }
    }
    for n in &mut new_of {
        if *n == u32::MAX {
            *n = next;
            next += 1;
        }
    }
    let permute = |old: &[f32]| {
        let mut out = vec![0.0f32; old.len()];
        for (v, &x) in old.iter().enumerate() {
            out[new_of[v] as usize] = x;
        }
        out
    };
    let mut pos = vec![[0.0f32; 3]; count];
    let mut raw_point = vec![0u32; count];
    for v in 0..count {
        pos[new_of[v] as usize] = m.pos[v];
        raw_point[new_of[v] as usize] = m.raw_point[v];
    }
    m.pos = pos;
    m.raw_point = raw_point;
    for g in &mut m.groups {
        g.weights = permute(&g.weights);
    }
    m.mask = permute(&m.mask);
    for t in &mut m.tris {
        if t[0] != DEAD {
            for v in t.iter_mut() {
                *v = new_of[*v as usize];
            }
        }
    }
    m.rebuild_point_tris();
}

/// Puts what the stroke `log` notes into `raw`, the mesh `m` was made
/// from: before [`StrokeLog::finish`], so the step keeps the raw points and
/// faces added.
pub fn carry(m: &mut SculptMesh, log: &StrokeLog, raw: &mut RawMesh) {
    for v in log.moved_points() {
        raw.set_position(m.raw_point[v as usize] as usize, m.pos[v as usize]);
    }
    for v in log.masked_points() {
        raw.set_mask(m.raw_point[v as usize] as usize, m.mask[v as usize]);
    }
    for v in log.points_before()..m.pos.len() {
        let p = raw.add_vertex(m.pos[v]);
        m.raw_point[v] = p;
        raw.set_mask(p as usize, m.mask[v]);
        for (g, group) in m.groups.iter().enumerate() {
            let w = group.weights[v];
            if w != NOT_IN {
                raw.set_weight(g, p as usize, Some(w));
            }
        }
    }
    for &(t, _, _) in log.killed() {
        let f = m.raw_face[t as usize];
        if f != u32::MAX {
            raw.set_removed(f as usize, true);
        }
    }
    for t in log.tris_before()..m.tris.len() {
        let c = m.tris[t];
        if c[0] == DEAD {
            continue;
        }
        let corners = c.map(|v| m.raw_point[v as usize]);
        if raw.add_face(&corners) {
            m.raw_face[t] = (raw.face_count() - 1) as u32;
        }
    }
}

/// The sculpt mesh's live triangles as a raw mesh: every point, its
/// groups and mask; points no triangle uses are left loose.
pub fn to_raw(m: &SculptMesh) -> RawMesh {
    let mut out = RawMesh::with_capacity(m.name.clone(), m.pos.len(), m.tris.len(), 3);
    for &p in &m.pos {
        out.add_vertex(p);
    }
    for t in &m.tris {
        if t[0] != DEAD {
            out.add_face(t);
        }
    }
    for (g, group) in m.groups.iter().enumerate() {
        out.insert_vertex_group(g, group.name.clone());
        for (p, &w) in group.weights.iter().enumerate() {
            if w != NOT_IN {
                out.set_weight(g, p, Some(w));
            }
        }
    }
    for (p, &k) in m.mask.iter().enumerate() {
        if k != 0.0 {
            out.set_mask(p, k);
        }
    }
    out
}

/// Each sculpt point's raw mesh point (`u32::MAX`: none yet, added since
/// the stroke began).
pub fn raw_points(m: &SculptMesh) -> &[u32] {
    &m.raw_point
}

/// `raw` packed, with every face fanned into triangles; groups go with the
/// points.
pub fn triangulated(raw: &RawMesh) -> RawMesh {
    let packed = raw.compacted();
    let mut out = RawMesh::new(packed.name.clone());
    for &p in packed.positions() {
        out.add_vertex(p);
    }
    for f in 0..packed.face_count() {
        let c = packed.face(f);
        for i in 1..c.len() - 1 {
            out.add_face(&[c[0], c[i], c[i + 1]]);
        }
    }
    for (g, group) in packed.vertex_groups().iter().enumerate() {
        out.insert_vertex_group(g, group.name.clone());
        for (p, &w) in group.weights.iter().enumerate() {
            if w != NOT_IN {
                out.set_weight(g, p, Some(w));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_geom::DVec3;
    use werks_mesh::test_meshes::{quad_box, wavy_surface};

    #[test]
    fn a_box_of_quads_keeps_its_faces_and_groups() {
        let mut raw = quad_box(10.0);
        raw.insert_vertex_group(0, "lid".into());
        raw.set_weight(0, 3, Some(0.75));
        let m = from_raw(&raw);
        assert_eq!(m.live_triangle_count(), 12);
        assert!(!m.is_triangulated());
        // Each quad's two triangles together hold its four real edges.
        let real: u32 = (0..12).map(|t| m.real_edges(t).count_ones()).sum();
        assert_eq!(real, 24);
        // Points renumbered; each still at its raw point, weights with it.
        for v in 0..m.point_count() as u32 {
            let r = m.raw_point[v as usize] as usize;
            assert_eq!(m.position(v), raw.positions()[r]);
            assert_eq!(
                m.groups()[0].weights[v as usize],
                raw.vertex_groups()[0].weights[r]
            );
        }
        let t = triangulated(&raw);
        assert_eq!(t.face_count(), 12);
        assert!(from_raw(&t).is_triangulated());
        // Packing renumbers the points; the weight stays with its place.
        let lid = raw.positions()[3];
        let at = t
            .positions()
            .iter()
            .position(|&p| p == lid)
            .expect("the point");
        assert_eq!(t.vertex_groups()[0].weight(at), Some(0.75));
    }

    #[test]
    fn a_stroke_carries_into_the_raw_mesh() {
        let mut raw = wavy_surface(200);
        let mut m = from_raw(&raw);
        let mut log = StrokeLog::start(&m);
        let v = 5;
        let to = (m.at(v) + DVec3::Z).as_vec3().to_array();
        m.move_point(v, to, &mut log);
        let t = m.point_triangles(v)[0];
        let node = m.node_of(t);
        let [a, b, c] = m.triangle(t);
        m.kill_triangle(t, &mut log);
        let mid = (m.at(a) + m.at(b)) * 0.5;
        let p = m.add_point(mid.as_vec3().to_array(), &[], 0.0);
        m.add_triangle([a, p, c], node);
        m.add_triangle([p, b, c], node);
        let faces = raw.live_face_count();
        carry(&mut m, &log, &mut raw);
        assert_eq!(raw.positions()[m.raw_point[v as usize] as usize], to);
        assert_eq!(raw.live_face_count(), faces + 1);
        assert_eq!(raw.vertex_count(), m.point_count());
    }

    #[test]
    fn the_mask_comes_and_goes_with_the_raw_mesh() {
        let mut raw = wavy_surface(200);
        raw.set_mask(7, 0.5);
        let mut m = from_raw(&raw);
        let v = (0..m.point_count() as u32)
            .find(|&v| m.raw_point[v as usize] == 7)
            .unwrap();
        assert_eq!(m.mask(v), 0.5);
        let mut log = StrokeLog::start(&m);
        m.set_mask(v, 1.0, &mut log);
        m.set_mask(0, 0.25, &mut log);
        carry(&mut m, &log, &mut raw);
        assert_eq!(raw.mask(7), 1.0);
        assert_eq!(raw.mask(m.raw_point[0] as usize), 0.25);
        let mut strokes = crate::undo::Strokes::default();
        assert!(strokes.push(log.finish(&m)));
        assert!(strokes.undo(&mut m, &mut raw));
        assert_eq!((m.mask(v), raw.mask(7)), (0.5, 0.5));
        assert!(strokes.redo(&mut m, &mut raw));
        assert_eq!((m.mask(v), raw.mask(7)), (1.0, 1.0));
    }
}
