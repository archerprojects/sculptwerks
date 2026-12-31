//! SculptWerks — Thicken Shell, for Extract Shell | v0.0.18 | Monday 16 November 2026
//!
//! An open, single-sided sheet given a thickness and closed into a part:
//! Extract Shell's solid, made from the masked area (production notes §4.2;
//! the suite's one implementation, SD-SW-005). The sheet
//! is the **constant surface**: it never moves, so its points, detail and
//! weights are kept exactly. A second surface is made from it, each point
//! copied along its normal by its thickness, and every open edge of the
//! sheet (its border and every hole in it) is joined to the copy's by a rim
//! of quads; nothing is filled first (holes become openings through the
//! part).
//!
//! * **Thickness by vertex group:** a row per group and one for the points
//!   in none ([`Values`]), blended by each point's weights, then smoothed
//!   over the Meld so group borders change gently.
//! * **Side**, one for the whole sheet: **Out** (the copy along the normals)
//!   or **In** (against them). Per group it cannot be: where two sides met
//!   the copy would cross the constant surface.
//! * **Facing out:** the part's faces face away from its inside; for Out
//!   the sheet's own faces are turned round to do so (their points do not
//!   move), for In the copy's are.
//! * The copy's points take the sheet's vertex-group weights, so groups
//!   cover both faces of the part. Crossings in tight curves show as
//!   faces crossing each other.
//!
//! Refused: a mesh with no open edge (nothing to thicken) or with an edge
//! of three or more faces.

use std::collections::HashMap;

use crate::history::Edit;
use crate::raw::RawMesh;
use werks_geom::DVec3;

/// Which way the copy goes from the sheet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    /// Along the normals.
    #[default]
    Out,
    /// Against them.
    In,
}

/// One row of the table: a thickness, and its own Meld.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Row {
    /// Thickness, mm.
    pub thickness: f64,
    /// The row's own Meld, mm, or the table's.
    pub meld: Option<f64>,
}

/// Thicken Shell's table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    /// One row per vertex group, in the mesh's order; `None` for a group
    /// that takes no part.
    pub rows: Vec<Option<Row>>,
    /// The row for points in no group taking part.
    pub ungrouped: Row,
    /// The table's Meld, mm.
    pub meld: f64,
    /// Which way the copy goes.
    pub side: Side,
}

/// What Thicken Shell made.
#[derive(Debug, Clone, Default)]
pub struct Shelled {
    /// The copy, the rims and the sheet's faces turned (for Out): one undo
    /// step.
    pub edit: Edit,
    /// Open-edge loops given a rim.
    pub rims: usize,
    /// Faces in the rims.
    pub rim_faces: usize,
}

/// Thickens the open sheet `mesh` by `values`.
pub fn shell(mesh: &RawMesh, values: &Values) -> Result<Shelled, &'static str> {
    let points = mesh.positions();
    let (place, places) = mesh.coincident_groups();
    let live: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    if live.is_empty() {
        return Err("Nothing To Thicken");
    }
    let v = |p: [f32; 3]| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));

    // Edges by their places: how many faces, and the one way round they run.
    let mut edges: HashMap<(u32, u32), (u32, (u32, u32))> = HashMap::new();
    for &f in &live {
        let c = mesh.face(f);
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            let (pa, pb) = (place[a as usize], place[b as usize]);
            if pa == pb {
                continue;
            }
            let e = edges.entry((pa.min(pb), pa.max(pb))).or_insert((0, (a, b)));
            e.0 += 1;
            e.1 = (a, b);
        }
    }
    if edges.values().any(|e| e.0 > 2) {
        return Err("An Edge Has Three Or More Faces");
    }
    let open: Vec<(u32, u32)> = edges.values().filter(|e| e.0 == 1).map(|e| e.1).collect();
    if open.is_empty() {
        return Err("Nothing Open To Thicken");
    }

    // Each place's normal, area-weighted, and the points live faces use.
    let mut normal = vec![DVec3::ZERO; places];
    let mut used = vec![false; mesh.vertex_count()];
    for &f in &live {
        let c = mesh.face(f);
        let n = (1..c.len() - 1)
            .map(|i| {
                (v(points[c[i] as usize]) - v(points[c[0] as usize]))
                    .cross(v(points[c[i + 1] as usize]) - v(points[c[0] as usize]))
            })
            .sum::<DVec3>();
        for &p in c {
            normal[place[p as usize] as usize] += n;
            used[p as usize] = true;
        }
    }
    let normal: Vec<DVec3> = normal.iter().map(|n| n.normalize_or_zero()).collect();

    // Each place's thickness and Meld, from its groups' rows.
    let groups = mesh.vertex_groups();
    let mut first = vec![u32::MAX; places];
    for (i, &g) in place.iter().enumerate().rev() {
        first[g as usize] = i as u32;
    }
    let mut thickness = vec![values.ungrouped.thickness; places];
    let mut meld = vec![values.ungrouped.meld.unwrap_or(values.meld); places];
    for g in 0..places {
        let p = first[g] as usize;
        if p >= mesh.vertex_count() {
            continue;
        }
        let (mut sum, mut weights, mut heaviest) = (0.0, 0.0, -1.0f32);
        for (k, group) in groups.iter().enumerate() {
            let (Some(w), Some(Some(row))) = (group.weight(p), values.rows.get(k)) else {
                continue;
            };
            sum += f64::from(w) * row.thickness;
            weights += f64::from(w);
            if w > heaviest {
                heaviest = w;
                meld[g] = row.meld.unwrap_or(values.meld);
            }
        }
        if weights > 0.0 {
            thickness[g] = sum / weights;
        }
    }
    // Meld: each thickness the average of those within its Meld, weighted
    // by nearness, so a border between groups changes gently.
    let varies = thickness.iter().any(|&t| (t - thickness[0]).abs() > 1e-12);
    let reach = meld.iter().copied().fold(0.0, f64::max);
    let mut pos = vec![DVec3::ZERO; places];
    for (i, &g) in place.iter().enumerate() {
        pos[g as usize] = v(points[i]);
    }
    if varies && reach > 0.0 {
        let key = |x: DVec3| {
            let k = (x / reach).floor();
            (k.x as i64, k.y as i64, k.z as i64)
        };
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for (g, &p) in pos.iter().enumerate() {
            grid.entry(key(p)).or_default().push(g);
        }
        let smooth: Vec<f64> = (0..places)
            .map(|g| {
                let m = meld[g];
                if m <= 0.0 {
                    return thickness[g];
                }
                let k = key(pos[g]);
                let (mut sum, mut weight) = (0.0, 0.0);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            for &q in grid
                                .get(&(k.0 + dx, k.1 + dy, k.2 + dz))
                                .into_iter()
                                .flatten()
                            {
                                let r = (pos[q] - pos[g]).length();
                                if r < m {
                                    let w = 1.0 - r / m;
                                    sum += w * thickness[q];
                                    weight += w;
                                }
                            }
                        }
                    }
                }
                if weight > 0.0 {
                    sum / weight
                } else {
                    thickness[g]
                }
            })
            .collect();
        thickness = smooth;
    }

    // The copy: one point for each point a live face uses.
    let sign = if values.side == Side::Out { 1.0 } else { -1.0 };
    let base = mesh.vertex_count() as u32;
    let mut copy = vec![u32::MAX; mesh.vertex_count()];
    let mut edit = Edit::default();
    for p in (0..mesh.vertex_count()).filter(|&p| used[p]) {
        let g = place[p] as usize;
        let at = v(points[p]) + normal[g] * (sign * thickness[g]);
        copy[p] = base + edit.added_points.len() as u32;
        edit.added_points
            .push([at.x as f32, at.y as f32, at.z as f32]);
        for (k, group) in groups.iter().enumerate() {
            if let Some(w) = group.weight(p) {
                edit.reweighted.push((k as u32, copy[p], None, Some(w)));
            }
        }
    }
    // Faces: for Out the sheet's turn round (its points stay) and the copy
    // keeps the sheet's winding; for In the copy's are turned.
    let turn = |c: &[u32]| c.iter().rev().copied().collect::<Vec<u32>>();
    for &f in &live {
        let c = mesh.face(f);
        let copied: Vec<u32> = c.iter().map(|&p| copy[p as usize]).collect();
        match values.side {
            Side::Out => {
                edit.removed.push(f as u32);
                edit.added_faces.push(turn(c));
                edit.added_faces.push(copied);
            }
            Side::In => edit.added_faces.push(turn(&copied)),
        }
    }
    // Rims: an open edge running a → b on the sheet's final faces gets
    // the quad b, a, a′, b′.
    let mut rim_faces = 0;
    for &(a, b) in &open {
        let (a, b) = if values.side == Side::Out {
            (b, a)
        } else {
            (a, b)
        };
        edit.added_faces
            .push(vec![b, a, copy[a as usize], copy[b as usize]]);
        rim_faces += 1;
    }
    let rims = loops(&open, &place);
    Ok(Shelled {
        edit,
        rims,
        rim_faces,
    })
}

/// How many loops the open edges `open` make, joined at places.
fn loops(open: &[(u32, u32)], place: &[u32]) -> usize {
    let mut parent: HashMap<u32, u32> = HashMap::new();
    fn root(parent: &mut HashMap<u32, u32>, x: u32) -> u32 {
        let mut r = x;
        while let Some(&p) = parent.get(&r).filter(|&&p| p != r) {
            r = p;
        }
        parent.insert(x, r);
        r
    }
    for &(a, b) in open {
        let (pa, pb) = (place[a as usize], place[b as usize]);
        parent.entry(pa).or_insert(pa);
        parent.entry(pb).or_insert(pb);
        let (ra, rb) = (root(&mut parent, pa), root(&mut parent, pb));
        parent.insert(rb, ra);
    }
    let keys: Vec<u32> = parent.keys().copied().collect();
    let mut roots: Vec<u32> = keys.into_iter().map(|k| root(&mut parent, k)).collect();
    roots.sort_unstable();
    roots.dedup();
    roots.len()
}

/// Extract Shell's sheet (SculptWerks' own, 0.0.18): the live faces of
/// `mesh` whose every corner is masked at least half, as a new mesh named
/// `name`, their points and vertex-group weights copied. `None` when no
/// face is masked.
pub fn masked_sheet(mesh: &RawMesh, name: &str) -> Option<RawMesh> {
    let mut out = RawMesh::new(name);
    for g in mesh.vertex_groups() {
        out.insert_vertex_group(usize::MAX, g.name.clone());
    }
    let mut to = vec![u32::MAX; mesh.vertex_count()];
    let positions = mesh.positions();
    let mut any = false;
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c = mesh.face(f);
        if !c.iter().all(|&p| mesh.mask(p as usize) >= 0.5) {
            continue;
        }
        let corners: Vec<u32> = c
            .iter()
            .map(|&p| {
                let p = p as usize;
                if to[p] == u32::MAX {
                    to[p] = out.add_vertex(positions[p]);
                    for (k, g) in mesh.vertex_groups().iter().enumerate() {
                        if let Some(w) = g.weight(p) {
                            out.set_weight(k, to[p] as usize, Some(w));
                        }
                    }
                }
                to[p]
            })
            .collect();
        any |= out.add_face(&corners);
    }
    any.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    /// A flat 20 mm sheet of `n × n` quads in z = 0, facing up, with a
    /// square hole of one quad at its middle when `hole`.
    fn sheet(n: u32, hole: bool) -> RawMesh {
        let mut m = RawMesh::new("sheet");
        let s = 20.0 / n as f32;
        for j in 0..=n {
            for i in 0..=n {
                m.add_vertex([i as f32 * s, j as f32 * s, 0.0]);
            }
        }
        let at = |i: u32, j: u32| j * (n + 1) + i;
        for j in 0..n {
            for i in 0..n {
                if hole && i == n / 2 && j == n / 2 {
                    continue;
                }
                m.add_face(&[at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        m
    }

    fn values(t: f64, side: Side) -> Values {
        Values {
            rows: Vec::new(),
            ungrouped: Row {
                thickness: t,
                meld: None,
            },
            meld: 0.0,
            side,
        }
    }

    /// The signed volume of `m`'s live faces, and whether every edge is in
    /// exactly two faces, once each way.
    fn closed_volume(m: &RawMesh) -> (f64, bool) {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        let mut volume = 0.0;
        let p = |i: u32| {
            let q = m.positions()[i as usize];
            DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
        };
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c = m.face(f);
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
            for i in 1..c.len() - 1 {
                volume += p(c[0]).dot(p(c[i]).cross(p(c[i + 1]))) / 6.0;
            }
        }
        (volume, edges.values().all(|&n| n == 0))
    }

    #[test]
    fn a_flat_sheet_becomes_a_closed_slab_facing_out() {
        for side in [Side::Out, Side::In] {
            let original = sheet(4, false);
            let mut m = original.clone();
            let done = shell(&m, &values(2.0, side)).unwrap();
            assert_eq!((done.rims, done.rim_faces), (1, 16));
            let mut h = History::default();
            h.apply(&mut m, done.edit);
            let (volume, closed) = closed_volume(&m);
            assert!(closed, "{side:?}");
            assert!((volume - 800.0).abs() < 1e-3, "{side:?}: {volume}");
            // The sheet's points did not move; the copy went the right way.
            assert_eq!(&m.positions()[..25], original.positions());
            let z = m.positions()[25][2];
            assert_eq!(z, if side == Side::Out { 2.0 } else { -2.0 });
            assert!(h.undo(&mut m));
            assert_eq!(m, original);
        }
    }

    #[test]
    fn a_hole_becomes_an_opening_with_its_own_rim() {
        let mut m = sheet(4, true);
        let done = shell(&m, &values(1.0, Side::Out)).unwrap();
        assert_eq!(done.rims, 2, "the border and the hole");
        assert_eq!(done.rim_faces, 16 + 4);
        History::default().apply(&mut m, done.edit);
        let (volume, closed) = closed_volume(&m);
        assert!(closed);
        assert!((volume - (400.0 - 25.0)).abs() < 1e-3, "{volume}");
    }

    #[test]
    fn groups_set_the_thickness_and_meld_blends_their_border() {
        let mut m = sheet(10, false);
        let thin = m.insert_vertex_group(0, "thin".into());
        let thick = m.insert_vertex_group(1, "thick".into());
        for p in 0..m.vertex_count() {
            let x = m.positions()[p][0];
            m.set_weight(if x < 10.0 { thin } else { thick }, p, Some(1.0));
        }
        let mut v = values(5.0, Side::Out);
        v.rows = vec![
            Some(Row {
                thickness: 1.0,
                meld: None,
            }),
            Some(Row {
                thickness: 3.0,
                meld: None,
            }),
        ];
        // Without Meld: 1 mm and 3 mm, a step at x = 10.
        let sharp = shell(&m, &v).unwrap().edit;
        let z = |e: &Edit, x: f32| {
            let i = (0..m.vertex_count())
                .find(|&p| m.positions()[p][0] == x && m.positions()[p][1] == 10.0)
                .unwrap();
            e.added_points[i][2]
        };
        assert_eq!(
            (
                z(&sharp, 0.0),
                z(&sharp, 8.0),
                z(&sharp, 12.0),
                z(&sharp, 20.0)
            ),
            (1.0, 1.0, 3.0, 3.0)
        );
        // With a 6 mm Meld: in between near the border, as before far off.
        v.meld = 6.0;
        let soft = shell(&m, &v).unwrap().edit;
        let (a, b) = (z(&soft, 8.0), z(&soft, 12.0));
        assert!(a > 1.2 && a < 2.0 && b > 2.0 && b < 2.8, "{a} {b}");
        assert!((z(&soft, 0.0) - 1.0).abs() < 1e-6 && (z(&soft, 20.0) - 3.0).abs() < 1e-6);
        // The copy carries the sheet's weights.
        let mut done = m.clone();
        History::default().apply(&mut done, soft);
        let first_copy = m.vertex_count();
        assert_eq!(
            done.vertex_groups()[thin].weight(first_copy),
            m.vertex_groups()[thin].weight(0)
        );
    }

    #[test]
    fn closed_and_non_manifold_meshes_are_refused() {
        let closed = crate::test_meshes::quad_box(10.0);
        assert_eq!(
            shell(&closed, &values(1.0, Side::Out)).unwrap_err(),
            "Nothing Open To Thicken"
        );
        let mut fin = sheet(2, false);
        let a = fin.add_vertex([0.0, 0.0, 5.0]);
        fin.add_face(&[0, 1, a]);
        fin.add_face(&[1, 0, a]);
        let extra = fin.add_vertex([0.0, 0.0, -5.0]);
        fin.add_face(&[0, 1, extra]);
        assert_eq!(
            shell(&fin, &values(1.0, Side::Out)).unwrap_err(),
            "An Edge Has Three Or More Faces"
        );
    }

    #[test]
    fn the_masked_faces_make_the_sheet() {
        let mut m = crate::test_meshes::quad_box(10.0);
        assert!(masked_sheet(&m, "Shell").is_none(), "nothing masked");
        // The corners of face 0 masked: one face, its four points.
        for &p in m.face(0).to_vec().iter() {
            m.set_mask(p as usize, 1.0);
        }
        let sheet = masked_sheet(&m, "Shell").unwrap();
        assert_eq!((sheet.face_count(), sheet.vertex_count()), (1, 4));
        assert_eq!(sheet.name, "Shell");
        let made = shell(&sheet, &values(2.0, Side::Out)).unwrap();
        let mut solid = sheet.clone();
        crate::history::History::default().apply(&mut solid, made.edit);
        let (vol, closed) = closed_volume(&solid.compacted());
        assert!(closed && (vol - 200.0).abs() < 1e-6, "{vol}");
    }
}
