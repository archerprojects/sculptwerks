//! SculptWerks — what the modifiers share | v0.0.43 | Monday 7 December 2026
//!
//! The working copy a stack starts from (live faces only, the points they
//! use, groups and the sculpt mask with them, no selection), each point's
//! share by the modifier's limit, moving points by a share, point normals
//! that do not open at seams, appending a transformed copy of a mesh, and
//! joining points within a distance.
//!
//! Every computation is `f64` (production notes §2 item 8); points are
//! stored `f32`, millimetres.

use std::collections::HashMap;

use rayon::prelude::*;
use werks_geom::DVec3;
use werks_mesh::modifier::Limit;
use werks_mesh::raw::{NOT_IN, RawMesh};

/// A stored point in `f64`.
pub(crate) fn dvec(p: [f32; 3]) -> DVec3 {
    DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// A point to store.
pub(crate) fn fvec(p: DVec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// An array as a point.
pub(crate) fn darr(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

/// `mesh`'s live faces and the points they use, renumbered by first use,
/// with its groups (and their locks), mask, sharp edges and custom normals
/// (0.0.43); no selection. The points'
/// order is `mesh.packed_points()`.
pub(crate) fn start(mesh: &RawMesh) -> RawMesh {
    let order = mesh.packed_points();
    let mut used = vec![u32::MAX; mesh.vertex_count()];
    let mut out = RawMesh::with_capacity(mesh.name.clone(), order.len(), mesh.face_count(), 4);
    for (g, group) in mesh.vertex_groups().iter().enumerate() {
        out.insert_vertex_group(g, group.name.clone());
        out.set_vertex_group_locked(g, group.locked);
    }
    for &v in &order {
        used[v as usize] = out.add_vertex(mesh.positions()[v as usize]);
    }
    let mut corners = Vec::new();
    let custom = mesh.has_custom_normals();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        corners.clear();
        corners.extend(mesh.face(f).iter().map(|&v| used[v as usize]));
        if out.add_face(&corners) && custom {
            let last = out.face_count() - 1;
            for k in 0..corners.len() {
                out.set_custom_normal(last, k, mesh.custom_normal(f, k));
            }
        }
    }
    for e in mesh.sharp_edges() {
        let (a, b) = (used[e[0] as usize], used[e[1] as usize]);
        if a != u32::MAX && b != u32::MAX {
            out.set_sharp(a, b, true);
        }
    }
    for (g, group) in mesh.vertex_groups().iter().enumerate() {
        for (k, &v) in order.iter().enumerate() {
            let w = group.weights[v as usize];
            if w != NOT_IN {
                out.set_weight(g, k, Some(w));
            }
        }
    }
    if mesh.has_mask() {
        for (k, &v) in order.iter().enumerate() {
            let m = mesh.mask(v as usize);
            if m != 0.0 {
                out.set_mask(k, m);
            }
        }
    }
    out
}

/// Each point's share of a modifier limited by `limit` (turned round with
/// `invert`): `None` when every point takes it whole.
pub(crate) fn shares(mesh: &RawMesh, limit: &Limit, invert: bool) -> Option<Vec<f64>> {
    let n = mesh.vertex_count();
    let raw: Vec<f64> = match limit {
        Limit::None if !invert => return None,
        Limit::None => vec![1.0; n],
        Limit::Group { name } => match mesh.vertex_groups().iter().find(|g| &g.name == name) {
            Some(g) => (0..n)
                .map(|p| f64::from(g.weight(p).unwrap_or(0.0)))
                .collect(),
            // A group that is not there holds every point.
            None => vec![0.0; n],
        },
        Limit::Mask => (0..n).map(|p| 1.0 - f64::from(mesh.mask(p))).collect(),
    };
    Some(if invert {
        raw.into_iter().map(|s| 1.0 - s).collect()
    } else {
        raw
    })
}

/// Moves each point `p` to `f(p, at)`, blended by its share.
pub(crate) fn move_points(
    mesh: &mut RawMesh,
    shares: Option<&[f64]>,
    f: impl Fn(usize, DVec3) -> DVec3 + Sync,
) {
    let to: Vec<Option<[f32; 3]>> = mesh
        .positions()
        .par_iter()
        .enumerate()
        .map(|(p, &q)| {
            let s = shares.map_or(1.0, |s| s[p]);
            if s <= 0.0 {
                return None;
            }
            let at = dvec(q);
            let moved = f(p, at);
            Some(fvec(at + (moved - at) * s))
        })
        .collect();
    for (p, to) in to.into_iter().enumerate() {
        if let Some(to) = to {
            mesh.set_position(p, to);
        }
    }
}

/// Each point's normal: the area-weighted normals of the live faces round
/// it, points at one place taken as one (so seams stay closed).
pub(crate) fn point_normals(mesh: &RawMesh) -> Vec<DVec3> {
    let (place, places) = mesh.coincident_groups();
    let mut sum = vec![DVec3::ZERO; places];
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c = mesh.face(f);
        let mut area = DVec3::ZERO;
        let o = dvec(mesh.positions()[c[0] as usize]);
        for i in 1..c.len().saturating_sub(1) {
            let a = dvec(mesh.positions()[c[i] as usize]) - o;
            let b = dvec(mesh.positions()[c[i + 1] as usize]) - o;
            area += a.cross(b);
        }
        for &v in c {
            sum[place[v as usize] as usize] += area;
        }
    }
    place
        .iter()
        .map(|&g| sum[g as usize].normalize_or_zero())
        .collect()
}

/// A new empty mesh named as `like`, with its groups (names and locks).
pub(crate) fn empty_like(like: &RawMesh) -> RawMesh {
    let mut out = RawMesh::new(like.name.clone());
    for (g, group) in like.vertex_groups().iter().enumerate() {
        out.insert_vertex_group(g, group.name.clone());
        out.set_vertex_group_locked(g, group.locked);
    }
    out
}

/// Appends to `out` (made by [`empty_like`] from `src`, or from a mesh
/// with the same groups) a copy of `src`'s points through `f` and its live
/// faces, turned round when `reverse`; their weights and mask go with
/// them. Returns where the copy's points start.
pub(crate) fn append(
    out: &mut RawMesh,
    src: &RawMesh,
    f: impl Fn(DVec3) -> DVec3,
    reverse: bool,
) -> u32 {
    let first = out.vertex_count() as u32;
    for &p in src.positions() {
        out.add_vertex(fvec(f(dvec(p))));
    }
    for (g, group) in src.vertex_groups().iter().enumerate() {
        for (p, &w) in group.weights.iter().enumerate() {
            if w != NOT_IN {
                out.set_weight(g, first as usize + p, Some(w));
            }
        }
    }
    if src.has_mask() {
        for p in 0..src.vertex_count() {
            let m = src.mask(p);
            if m != 0.0 {
                out.set_mask(first as usize + p, m);
            }
        }
    }
    let mut corners = Vec::new();
    for face in (0..src.face_count()).filter(|&f| src.is_live(f)) {
        corners.clear();
        corners.extend(src.face(face).iter().map(|&v| v + first));
        if reverse {
            corners.reverse();
        }
        out.add_face(&corners);
    }
    // Sharp edges go with the copy (custom normals do not: a copy is
    // turned or mirrored, and its normals are worked out again).
    for e in src.sharp_edges() {
        out.set_sharp(e[0] + first, e[1] + first, true);
    }
    first
}

/// `mesh` with the points `candidate` lets through joined where they lie
/// within `distance` of each other (to the first of them), faces carried
/// through them; a face corner repeating the one before is dropped, and a
/// face left with fewer than three corners. A joined point takes each
/// group's highest weight and the highest mask.
pub(crate) fn merge_close(
    mesh: &RawMesh,
    distance: f64,
    candidate: impl Fn(usize, DVec3) -> bool,
) -> RawMesh {
    let n = mesh.vertex_count();
    let d = distance.max(1e-9);
    let cell = |p: DVec3| {
        [
            (p.x / d).floor() as i64,
            (p.y / d).floor() as i64,
            (p.z / d).floor() as i64,
        ]
    };
    let mut to: Vec<u32> = (0..n as u32).collect();
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for (v, &at) in mesh.positions().iter().enumerate() {
        let p = dvec(at);
        if !candidate(v, p) {
            continue;
        }
        let c = cell(p);
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &w in list {
                            if dvec(mesh.positions()[w as usize]).distance(p) <= distance {
                                found = Some(w);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        match found {
            Some(w) => to[v] = w,
            None => grid.entry(c).or_default().push(v as u32),
        }
    }
    // Number the points kept.
    let mut new_of = vec![u32::MAX; n];
    let mut out = empty_like(mesh);
    for v in 0..n {
        if to[v] as usize == v {
            new_of[v] = out.add_vertex(mesh.positions()[v]);
        }
    }
    for v in 0..n {
        new_of[v] = new_of[to[v] as usize];
    }
    for (g, group) in mesh.vertex_groups().iter().enumerate() {
        let mut w = vec![NOT_IN; out.vertex_count()];
        for v in 0..n {
            let at = &mut w[new_of[v] as usize];
            *at = at.max(group.weights[v]);
        }
        for (p, &x) in w.iter().enumerate() {
            if x != NOT_IN {
                out.set_weight(g, p, Some(x));
            }
        }
    }
    if mesh.has_mask() {
        let mut m = vec![0.0f32; out.vertex_count()];
        for v in 0..n {
            let at = &mut m[new_of[v] as usize];
            *at = at.max(mesh.mask(v));
        }
        for (p, &x) in m.iter().enumerate() {
            if x != 0.0 {
                out.set_mask(p, x);
            }
        }
    }
    let mut corners = Vec::new();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        corners.clear();
        for &v in mesh.face(f) {
            let p = new_of[v as usize];
            if corners.last() != Some(&p) {
                corners.push(p);
            }
        }
        while corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() >= 3 {
            out.add_face(&corners);
        }
    }
    out
}

/// The box round `mesh`'s points, or a point box at the origin.
pub(crate) fn bounds(mesh: &RawMesh) -> (DVec3, DVec3) {
    mesh.bounds()
        .map_or((DVec3::ZERO, DVec3::ZERO), |(lo, hi)| (dvec(lo), dvec(hi)))
}

/// `v` turned by `angle` radians about unit `axis` (Rodrigues).
pub(crate) fn turn(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    v * c + axis.cross(v) * s + axis * axis.dot(v) * (1.0 - c)
}

/// The scene axis `k` as a unit vector.
pub(crate) fn unit(k: usize) -> DVec3 {
    let mut a = [0.0; 3];
    a[k] = 1.0;
    DVec3::from_array(a)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A box of quads, `size` mm, from 0 to `size`, outward faces.
    pub fn cube(size: f32) -> RawMesh {
        let mut m = werks_mesh::test_meshes::quad_box(size);
        let h = f64::from(size) / 2.0;
        move_points(&mut m, None, |_, p| p + DVec3::new(h, h, 0.0));
        m
    }

    /// A UV sphere of radius `r`, `rings` × `segments`, quads and
    /// triangles, closed.
    pub fn sphere(r: f64, rings: usize, segments: usize) -> RawMesh {
        let mut m = RawMesh::new("sphere");
        m.add_vertex([0.0, 0.0, r as f32]);
        for i in 1..rings {
            let th = std::f64::consts::PI * i as f64 / rings as f64;
            for s in 0..segments {
                let ph = std::f64::consts::TAU * s as f64 / segments as f64;
                let p = DVec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()) * r;
                m.add_vertex(fvec(p));
            }
        }
        m.add_vertex([0.0, 0.0, -r as f32]);
        let ring = |i: usize, s: usize| (1 + (i - 1) * segments + s % segments) as u32;
        let south = (1 + (rings - 1) * segments) as u32;
        for s in 0..segments {
            m.add_face(&[0, ring(1, s), ring(1, s + 1)]);
            m.add_face(&[south, ring(rings - 1, s + 1), ring(rings - 1, s)]);
        }
        for i in 1..rings - 1 {
            for s in 0..segments {
                m.add_face(&[
                    ring(i, s),
                    ring(i + 1, s),
                    ring(i + 1, s + 1),
                    ring(i, s + 1),
                ]);
            }
        }
        m
    }

    /// Every edge of `m`'s live faces has exactly two faces, running
    /// opposite ways: closed and manifold.
    pub fn closed(m: &RawMesh) -> bool {
        let mut seen: HashMap<(u32, u32), usize> = HashMap::new();
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c = m.face(f);
            for k in 0..c.len() {
                *seen.entry((c[k], c[(k + 1) % c.len()])).or_default() += 1;
            }
        }
        seen.iter()
            .all(|(&(a, b), &n)| n == 1 && seen.get(&(b, a)) == Some(&1))
    }

    /// The volume a closed mesh holds, mm³.
    pub fn volume(m: &RawMesh) -> f64 {
        let mut v = 0.0;
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c = m.face(f);
            let o = dvec(m.positions()[c[0] as usize]);
            for i in 1..c.len() - 1 {
                let a = dvec(m.positions()[c[i] as usize]);
                let b = dvec(m.positions()[c[i + 1] as usize]);
                v += o.dot(a.cross(b)) / 6.0;
            }
        }
        v
    }

    #[test]
    fn the_start_keeps_groups_and_mask_and_drops_dead_faces() {
        let mut m = cube(10.0);
        let g = m.insert_vertex_group(0, "rim".into());
        m.set_weight(g, 2, Some(0.5));
        m.set_mask(3, 0.75);
        m.set_removed(0, true);
        let s = start(&m);
        assert_eq!(s.face_count(), 5);
        assert!(s.vertex_groups()[0].weights.contains(&0.5));
        assert!(s.has_mask());
        let sh = shares(&s, &Limit::Mask, false).unwrap();
        assert!(sh.contains(&0.25));
        assert!(shares(&s, &Limit::None, false).is_none());
    }

    #[test]
    fn close_points_join_and_faces_follow() {
        let mut m = cube(10.0);
        let copy = start(&m);
        append(&mut m, &copy, |p| p + DVec3::new(10.0, 0.0, 0.0), false);
        let merged = merge_close(&m, 0.001, |_, _| true);
        assert_eq!(merged.vertex_count(), 12);
        assert_eq!(merged.face_count(), 12);
    }
}
