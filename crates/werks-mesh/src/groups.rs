//! SculptWerks — vertex groups | v0.0.17 | Monday 16 November 2026
//!
//! Blender's vertex groups (production notes §2 item 11): named
//! groups of points, each point in a group with a weight from 0 to 1, a
//! point in as many groups as wanted (`raw.rs`), so a group made here can be
//! used in Blender (the Displace modifier, weight painting) and back. An
//! operation may take several groups at once. Every change here is an
//! [`Edit`] (`history.rs`), so it undoes in one step. The actions follow
//! Blender's; "the selected points" are the points selected and those of
//! the selected faces ([`selected_points`]):
//!
//! * [`create`] — a new group, the selected points in it at a weight;
//! * [`delete`] — the groups picked go;
//! * [`rename`];
//! * [`assign`] — the selected points join a group at a weight (a point
//!   already in it takes the new weight);
//! * [`remove`] — the selected points leave the groups picked;
//! * [`select`] — the points in the picked groups join the selection, and
//!   the faces they close; [`deselect`] — they leave it, and the faces with
//!   any of them (`selection::Flips`).
//!
//! The panel's own actions (the suite's UI standard §1.1–1.2; 0.0.17): [`add`]
//! (an empty group), [`move_group`], [`set_locked`] and [`lock_all`],
//! [`copy`], [`sort_by_name`], [`mirror`], [`remove_from_all`], [`clear`],
//! [`delete_unlocked`]. Which act on a locked active group is the panel's
//! rule, not these.
//!
//! **New points** ([`interpolate`], run by every edit that adds points): a
//! point on a face the same edit removed (a cut point, a split) takes the
//! weights blended from that face's corners by where it lies, as Blender
//! interpolates them; a point on no removed face (a fill's new point) takes
//! the average of the points it is joined to by the new faces, a group
//! counted as weight 0 at a point not in it. Either way it is in a group when
//! a point it was blended from is. Moved points keep their weights.

use std::collections::HashMap;

use werks_geom::DVec3;

use crate::history::{Edit, GroupChange};
use crate::raw::RawMesh;
use crate::selection::{self, Found, Mode};

/// A name for a new group: "Group", then "Group.001" and on, the first not
/// taken (Blender's naming).
pub fn next_name(mesh: &RawMesh) -> String {
    let taken = |n: &str| mesh.vertex_groups().iter().any(|g| g.name == n);
    if !taken("Group") {
        return "Group".into();
    }
    (1..)
        .map(|n| format!("Group.{n:03}"))
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// A new group called `name`, the selected faces' points in it at
/// `weight`.
pub fn create(mesh: &RawMesh, name: String, weight: f32) -> Edit {
    let at = mesh.vertex_groups().len();
    let w = weight.clamp(0.0, 1.0);
    Edit {
        group_changes: vec![GroupChange::Add { at, name }],
        reweighted: selected_points(mesh)
            .into_iter()
            .map(|p| (at as u32, p, None, Some(w)))
            .collect(),
        ..Edit::default()
    }
}

/// The groups `picked` (numbered from 0) go.
pub fn delete(mesh: &RawMesh, picked: &[usize]) -> Edit {
    let mut picked: Vec<usize> = picked
        .iter()
        .copied()
        .filter(|&g| g < mesh.vertex_groups().len())
        .collect();
    picked.sort_unstable();
    picked.dedup();
    Edit {
        // From the last, so the numbers of those before hold.
        group_changes: picked
            .iter()
            .rev()
            .map(|&at| GroupChange::Remove {
                at,
                group: mesh.vertex_groups()[at].clone(),
            })
            .collect(),
        ..Edit::default()
    }
}

/// Group `g` renamed `name`.
pub fn rename(mesh: &RawMesh, g: usize, name: String) -> Edit {
    match mesh.vertex_groups().get(g) {
        Some(group) if group.name != name => Edit {
            group_changes: vec![GroupChange::Rename {
                at: g,
                before: group.name.clone(),
                after: name,
            }],
            ..Edit::default()
        },
        _ => Edit::default(),
    }
}

/// The selected faces' points in group `g` at `weight`.
pub fn assign(mesh: &RawMesh, g: usize, weight: f32) -> Edit {
    let Some(group) = mesh.vertex_groups().get(g) else {
        return Edit::default();
    };
    let w = weight.clamp(0.0, 1.0);
    Edit {
        reweighted: selected_points(mesh)
            .into_iter()
            .filter_map(|p| {
                let before = group.weight(p as usize);
                (before != Some(w)).then_some((g as u32, p, before, Some(w)))
            })
            .collect(),
        ..Edit::default()
    }
}

/// The selected faces' points taken out of the groups `picked`.
pub fn remove(mesh: &RawMesh, picked: &[usize]) -> Edit {
    let points = selected_points(mesh);
    let mut reweighted = Vec::new();
    for &g in picked {
        let Some(group) = mesh.vertex_groups().get(g) else {
            continue;
        };
        for &p in &points {
            if let Some(before) = group.weight(p as usize) {
                reweighted.push((g as u32, p, Some(before), None));
            }
        }
    }
    Edit {
        reweighted,
        ..Edit::default()
    }
}

/// The flips that add to the selection the points in the groups `picked`,
/// as Blender's Select does: the faces whose every point is in them follow.
pub fn select(mesh: &RawMesh, picked: &[usize]) -> selection::Flips {
    selection::change(mesh, &Found::Points(in_groups(mesh, picked)), Mode::Extend)
}

/// The flips that take out of the selection the points in the groups
/// `picked`: the faces with any point in them follow.
pub fn deselect(mesh: &RawMesh, picked: &[usize]) -> selection::Flips {
    selection::change(
        mesh,
        &Found::Points(in_groups(mesh, picked)),
        Mode::Subtract,
    )
}

/// The points in any of the groups `picked`.
fn in_groups(mesh: &RawMesh, picked: &[usize]) -> Vec<u32> {
    let inside = members(mesh, picked);
    (0..inside.len() as u32)
        .filter(|&p| inside[p as usize])
        .collect()
}

/// For each group, whether no point a live face uses is in it.
pub fn empty(mesh: &RawMesh) -> Vec<bool> {
    let used = mesh.packed_points();
    mesh.vertex_groups()
        .iter()
        .map(|g| used.iter().all(|&p| g.weight(p as usize).is_none()))
        .collect()
}

/// The selected points of live faces, with the points of the selected
/// faces, sorted, each once.
pub fn selected_points(mesh: &RawMesh) -> Vec<u32> {
    let mut out: Vec<u32> = live(mesh)
        .flat_map(|f| {
            let all = mesh.is_selected(f as usize);
            mesh.face(f as usize)
                .iter()
                .copied()
                .filter(move |&p| all || mesh.is_point_selected(p as usize))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// For each point, whether it is in any of the groups `picked`.
fn members(mesh: &RawMesh, picked: &[usize]) -> Vec<bool> {
    let mut inside = vec![false; mesh.vertex_count()];
    for g in picked.iter().filter_map(|&g| mesh.vertex_groups().get(g)) {
        for (p, i) in inside.iter_mut().enumerate() {
            *i |= g.weight(p).is_some();
        }
    }
    inside
}

/// Every live face.
fn live(mesh: &RawMesh) -> impl Iterator<Item = u32> + '_ {
    (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .map(|f| f as u32)
}

/// Gives the points from `first_point` on, just added by an edit that
/// removed the faces `removed` and added the faces from `first_face` on,
/// their weights: see the module notes. Does nothing while the mesh has no
/// vertex groups.
pub(crate) fn interpolate(
    mesh: &mut RawMesh,
    removed: &[u32],
    first_point: usize,
    first_face: usize,
) {
    let (points, groups) = (mesh.vertex_count(), mesh.vertex_groups().len());
    if groups == 0 || first_point >= points {
        return;
    }
    let new = points - first_point;
    let at = |m: &RawMesh, v: u32| {
        let p = m.positions()[v as usize];
        DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
    };
    // Each new point's blend: the points it comes from, with their shares.
    let mut blend: Vec<Option<Vec<(u32, f64)>>> = vec![None; new];

    // Points on a removed face, found through a grid over their boxes.
    if !removed.is_empty() {
        let boxes: Vec<(DVec3, DVec3)> = removed
            .iter()
            .map(|&r| {
                mesh.face(r as usize).iter().fold(
                    (DVec3::INFINITY, DVec3::NEG_INFINITY),
                    |(lo, hi), &v| {
                        let q = at(mesh, v);
                        (lo.min(q), hi.max(q))
                    },
                )
            })
            .collect();
        let cell = (boxes
            .iter()
            .map(|(lo, hi)| (*hi - *lo).length())
            .sum::<f64>()
            / boxes.len() as f64)
            .max(1e-6);
        let key = |q: DVec3| {
            let k = (q / cell).floor();
            (k.x as i64, k.y as i64, k.z as i64)
        };
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for (i, (lo, hi)) in boxes.iter().enumerate() {
            let (a, b) = (key(*lo), key(*hi));
            for x in a.0..=b.0 {
                for y in a.1..=b.1 {
                    for z in a.2..=b.2 {
                        grid.entry((x, y, z)).or_default().push(i);
                    }
                }
            }
        }
        for (k, slot) in blend.iter_mut().enumerate() {
            let q = at(mesh, (first_point + k) as u32);
            *slot = grid.get(&key(q)).and_then(|list| {
                list.iter().find_map(|&i| {
                    let corners = mesh.face(removed[i] as usize);
                    let c: Vec<DVec3> = corners.iter().map(|&v| at(mesh, v)).collect();
                    let (t, b) = on_face(&c, q)?;
                    Some(vec![
                        (corners[0], b[0]),
                        (corners[t], b[1]),
                        (corners[t + 1], b[2]),
                    ])
                })
            });
        }
    }

    // Each new point's neighbours along the new faces' edges.
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); new];
    for f in first_face..mesh.face_count() {
        let c = mesh.face(f);
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            for (x, y) in [(a, b), (b, a)] {
                if x as usize >= first_point {
                    neighbours[x as usize - first_point].push(y);
                }
            }
        }
    }
    let mut weights: Vec<Vec<Option<f32>>> = vec![Vec::new(); new];
    let weight_of = |mesh: &RawMesh, weights: &[Vec<Option<f32>>], v: u32, g: usize| {
        if (v as usize) < first_point {
            mesh.vertex_groups()[g].weight(v as usize)
        } else {
            weights[v as usize - first_point].get(g).copied().flatten()
        }
    };
    // Blended points first; then neighbour averages, round by round, from
    // points already settled.
    let mut settled = vec![false; new];
    for k in 0..new {
        if let Some(from) = &blend[k] {
            weights[k] = (0..groups)
                .map(|g| {
                    mix(from
                        .iter()
                        .map(|&(v, s)| (weight_of(mesh, &weights, v, g), s)))
                })
                .collect();
            settled[k] = true;
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for k in 0..new {
            if settled[k] {
                continue;
            }
            let ready: Vec<u32> = neighbours[k]
                .iter()
                .copied()
                .filter(|&v| (v as usize) < first_point || settled[v as usize - first_point])
                .collect();
            if ready.is_empty() {
                continue;
            }
            let share = 1.0 / ready.len() as f64;
            weights[k] = (0..groups)
                .map(|g| {
                    mix(ready
                        .iter()
                        .map(|&v| (weight_of(mesh, &weights, v, g), share)))
                })
                .collect();
            settled[k] = true;
            changed = true;
        }
    }
    for (k, w) in weights.into_iter().enumerate() {
        for (g, w) in w.into_iter().enumerate() {
            mesh.set_weight(g, first_point + k, w);
        }
    }
}

/// A group's weight blended from `(weight, share)` pairs: in the group if
/// any source with a share is, a source not in it counting as 0.
fn mix(from: impl Iterator<Item = (Option<f32>, f64)>) -> Option<f32> {
    let (mut sum, mut any) = (0.0, false);
    for (w, s) in from {
        if let Some(w) = w.filter(|_| s > 1e-12) {
            sum += f64::from(w) * s;
            any = true;
        }
    }
    any.then_some(sum.clamp(0.0, 1.0) as f32)
}

/// Where `p` lies on the face with corners `c` (a fan of triangles from the
/// first), within a hair of its plane (a thousandth of its longest edge):
/// the fan triangle `t` (corners 0, `t`, `t + 1`) and the shares of those
/// three corners.
fn on_face(c: &[DVec3], p: DVec3) -> Option<(usize, [f64; 3])> {
    let longest = (0..c.len())
        .map(|i| (c[(i + 1) % c.len()] - c[i]).length())
        .fold(0.0, f64::max);
    let tol = longest * 1e-3;
    (1..c.len().saturating_sub(1)).find_map(|t| {
        let (a, b, d) = (c[0], c[t], c[t + 1]);
        let n = (b - a).cross(d - a);
        let area2 = n.length();
        if area2 == 0.0 {
            return None;
        }
        let unit = n / area2;
        let off = (p - a).dot(unit);
        if off.abs() > tol {
            return None;
        }
        let q = p - unit * off;
        let share = |u: DVec3, v: DVec3| (v - u).cross(q - u).dot(unit) / area2;
        let s = [share(b, d), share(d, a), share(a, b)];
        let slack = -1e-3;
        s.iter().all(|&x| x >= slack).then(|| {
            let sum: f64 = s.iter().map(|x| x.max(0.0)).sum();
            (t, s.map(|x| x.max(0.0) / sum))
        })
    })
}

/// An empty group, named as [`next_name`], at the end of the list.
pub fn add(mesh: &RawMesh) -> Edit {
    Edit {
        group_changes: vec![GroupChange::Add {
            at: mesh.vertex_groups().len(),
            name: next_name(mesh),
        }],
        ..Edit::default()
    }
}

/// Group `g` moved one place up (`up`) or down the list; empty at an end.
pub fn move_group(mesh: &RawMesh, g: usize, up: bool) -> Edit {
    let n = mesh.vertex_groups().len();
    let to = if up {
        g.checked_sub(1)
    } else {
        (g + 1 < n).then_some(g + 1)
    };
    match to {
        Some(to) if g < n => Edit {
            group_changes: vec![GroupChange::Move { from: g, to }],
            ..Edit::default()
        },
        _ => Edit::default(),
    }
}

/// Group `g` locked or unlocked; empty if it already is.
pub fn set_locked(mesh: &RawMesh, g: usize, locked: bool) -> Edit {
    match mesh.vertex_groups().get(g) {
        Some(group) if group.locked != locked => Edit {
            group_changes: vec![GroupChange::Lock { at: g, locked }],
            ..Edit::default()
        },
        _ => Edit::default(),
    }
}

/// The specials menu's Lock All, Unlock All and Lock Invert All.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockAll {
    /// Every group locked.
    Lock,
    /// Every group unlocked.
    Unlock,
    /// Each group's lock turned over.
    Invert,
}

/// Every group's lock set as `how`.
pub fn lock_all(mesh: &RawMesh, how: LockAll) -> Edit {
    Edit {
        group_changes: mesh
            .vertex_groups()
            .iter()
            .enumerate()
            .filter_map(|(at, g)| {
                let locked = match how {
                    LockAll::Lock => true,
                    LockAll::Unlock => false,
                    LockAll::Invert => !g.locked,
                };
                (locked != g.locked).then_some(GroupChange::Lock { at, locked })
            })
            .collect(),
        ..Edit::default()
    }
}

/// A copy of group `g` at the end of the list, named `<name>_copy`, then
/// `<name>_copy.001` and on (Blender's naming), keeping its lock.
pub fn copy(mesh: &RawMesh, g: usize) -> Edit {
    let Some(group) = mesh.vertex_groups().get(g) else {
        return Edit::default();
    };
    let taken = |n: &str| mesh.vertex_groups().iter().any(|g| g.name == n);
    let base = format!("{}_copy", group.name);
    let name = if taken(&base) {
        (1..)
            .map(|n| format!("{base}.{n:03}"))
            .find(|n| !taken(n))
            .unwrap_or_default()
    } else {
        base
    };
    let at = mesh.vertex_groups().len();
    let mut group_changes = vec![GroupChange::Add { at, name }];
    if group.locked {
        group_changes.push(GroupChange::Lock { at, locked: true });
    }
    Edit {
        group_changes,
        reweighted: (0..mesh.vertex_count())
            .filter_map(|p| {
                group
                    .weight(p)
                    .map(|w| (at as u32, p as u32, None, Some(w)))
            })
            .collect(),
        ..Edit::default()
    }
}

/// The groups sorted A to Z by name, as moves.
pub fn sort_by_name(mesh: &RawMesh) -> Edit {
    let mut names: Vec<String> = mesh
        .vertex_groups()
        .iter()
        .map(|g| g.name.clone())
        .collect();
    let mut group_changes = Vec::new();
    for i in 0..names.len() {
        let (j, _) = names[i..]
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.cmp(b.1).then(a.0.cmp(&b.0)))
            .expect("a name");
        if j > 0 {
            group_changes.push(GroupChange::Move { from: i + j, to: i });
            let n = names.remove(i + j);
            names.insert(i, n);
        }
    }
    Edit {
        group_changes,
        ..Edit::default()
    }
}

/// The selected points taken out of every group, locked ones too (as
/// Blender's Remove from All Groups).
pub fn remove_from_all(mesh: &RawMesh) -> Edit {
    let all: Vec<usize> = (0..mesh.vertex_groups().len()).collect();
    remove(mesh, &all)
}

/// Every point taken out of group `g`.
pub fn clear(mesh: &RawMesh, g: usize) -> Edit {
    let Some(group) = mesh.vertex_groups().get(g) else {
        return Edit::default();
    };
    Edit {
        reweighted: (0..mesh.vertex_count())
            .filter_map(|p| group.weight(p).map(|w| (g as u32, p as u32, Some(w), None)))
            .collect(),
        ..Edit::default()
    }
}

/// Every unlocked group deleted; the locked ones stay.
pub fn delete_unlocked(mesh: &RawMesh) -> Edit {
    let unlocked: Vec<usize> = mesh
        .vertex_groups()
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.locked)
        .map(|(i, _)| i)
        .collect();
    delete(mesh, &unlocked)
}

/// `name` with its side turned over (`.L` and `.R`, `_L` and `_R`, `-L`
/// and `-R`, ` L` and ` R`, either case, at the end; `Left` and `Right`,
/// `left` and `right` anywhere), as Blender's flip of side names; `None`
/// when it names no side.
pub fn flip_side_name(name: &str) -> Option<String> {
    let b = name.as_bytes();
    if b.len() >= 2 && matches!(b[b.len() - 2], b'.' | b'_' | b'-' | b' ') {
        let side = match b[b.len() - 1] {
            b'L' => Some('R'),
            b'R' => Some('L'),
            b'l' => Some('r'),
            b'r' => Some('l'),
            _ => None,
        };
        if let Some(c) = side {
            return Some(format!("{}{c}", &name[..name.len() - 1]));
        }
    }
    for (a, z) in [
        ("Left", "Right"),
        ("Right", "Left"),
        ("left", "right"),
        ("right", "left"),
    ] {
        if name.contains(a) {
            return Some(name.replacen(a, z, 1));
        }
    }
    None
}

/// Mirror Vertex Group (Blender's defaults: weights mirrored, side names
/// flipped, the active group only): each point's weight goes to the point
/// mirrored across X (found by position, to a thousandth of a millimetre;
/// a point with none keeps its own). With a group of the other side's name,
/// the two groups' weights cross over; else the group's own weights are
/// mirrored onto themselves.
pub fn mirror(mesh: &RawMesh, g: usize) -> Edit {
    let groups = mesh.vertex_groups();
    let Some(group) = groups.get(g) else {
        return Edit::default();
    };
    let key = |p: [f32; 3]| [p[0], p[1], p[2]].map(|x| (f64::from(x) * 1000.0).round() as i64);
    let pos = mesh.positions();
    let mut at: HashMap<[i64; 3], u32> = HashMap::new();
    for (i, &p) in pos.iter().enumerate() {
        at.entry(key(p)).or_insert(i as u32);
    }
    let twin = |p: usize| {
        let q = pos[p];
        at.get(&key([-q[0], q[1], q[2]])).copied()
    };
    let other = flip_side_name(&group.name).and_then(|n| groups.iter().position(|x| x.name == n));
    let mut reweighted = Vec::new();
    let mut set = |gi: usize, src: &crate::raw::VertexGroup, dst: &crate::raw::VertexGroup| {
        for p in 0..mesh.vertex_count() {
            if let Some(q) = twin(p) {
                let (before, after) = (dst.weight(q as usize), src.weight(p));
                if before != after {
                    reweighted.push((gi as u32, q, before, after));
                }
            }
        }
    };
    match other {
        Some(o) if o != g => {
            set(g, &groups[o], group);
            set(o, group, &groups[o]);
        }
        _ => set(g, group, group),
    }
    Edit {
        reweighted,
        ..Edit::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    /// The six-quad box with face 0 (the bottom, points 0–3) selected.
    fn boxed() -> (RawMesh, History) {
        let mut m = crate::test_meshes::quad_box(10.0);
        m.set_selected(0, true);
        (m, History::default())
    }

    fn weights(m: &RawMesh, g: usize) -> Vec<Option<f32>> {
        (0..m.vertex_count())
            .map(|p| m.vertex_groups()[g].weight(p))
            .collect()
    }

    #[test]
    fn the_panels_actions_each_undo_in_one_step() {
        let (mut m, mut h) = boxed();
        for _ in 0..3 {
            let e = add(&m);
            h.apply(&mut m, e);
        }
        let names = |m: &RawMesh| {
            m.vertex_groups()
                .iter()
                .map(|g| g.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&m), ["Group", "Group.001", "Group.002"]);
        assert!(
            weights(&m, 0).iter().all(Option::is_none),
            "+ adds an empty group"
        );
        let e = assign(&m, 2, 1.0);
        h.apply(&mut m, e);
        let e = move_group(&m, 2, true);
        h.apply(&mut m, e);
        assert_eq!(names(&m), ["Group", "Group.002", "Group.001"]);
        assert!(move_group(&m, 0, true).is_empty());
        h.undo(&mut m);
        assert_eq!(names(&m), ["Group", "Group.001", "Group.002"]);
        let e = set_locked(&m, 2, true);
        h.apply(&mut m, e);
        let e = copy(&m, 2);
        h.apply(&mut m, e);
        assert_eq!(m.vertex_groups()[3].name, "Group.002_copy");
        assert!(m.vertex_groups()[3].locked, "the copy keeps the lock");
        assert_eq!(weights(&m, 3), weights(&m, 2));
        let e = copy(&m, 2);
        h.apply(&mut m, e);
        assert_eq!(m.vertex_groups()[4].name, "Group.002_copy.001");
        let e = delete_unlocked(&m);
        h.apply(&mut m, e);
        assert_eq!(
            names(&m),
            ["Group.002", "Group.002_copy", "Group.002_copy.001"]
        );
        h.undo(&mut m);
        assert_eq!(m.vertex_groups().len(), 5);
        let e = lock_all(&m, LockAll::Invert);
        h.apply(&mut m, e);
        assert!(m.vertex_groups()[0].locked && !m.vertex_groups()[2].locked);
        h.undo(&mut m);
        assert!(!m.vertex_groups()[0].locked && m.vertex_groups()[2].locked);
        let e = clear(&m, 2);
        h.apply(&mut m, e);
        assert!(weights(&m, 2).iter().all(Option::is_none));
        h.undo(&mut m);
        let e = remove_from_all(&m);
        h.apply(&mut m, e);
        assert!(weights(&m, 2)[0].is_none() && weights(&m, 3)[0].is_none());
    }

    #[test]
    fn sort_and_mirror_as_blender() {
        let (mut m, mut h) = boxed();
        for name in ["b", "Rim.R", "a", "Rim.L"] {
            let at = m.vertex_groups().len();
            let e = Edit {
                group_changes: vec![GroupChange::Add {
                    at,
                    name: name.into(),
                }],
                ..Edit::default()
            };
            h.apply(&mut m, e);
        }
        let e = sort_by_name(&m);
        h.apply(&mut m, e);
        let names: Vec<_> = m.vertex_groups().iter().map(|g| g.name.clone()).collect();
        assert_eq!(names, ["Rim.L", "Rim.R", "a", "b"]);
        h.undo(&mut m);
        assert_eq!(m.vertex_groups()[0].name, "b");
        assert_eq!(flip_side_name("Rim.L").as_deref(), Some("Rim.R"));
        assert_eq!(flip_side_name("LeftArm").as_deref(), Some("RightArm"));
        assert_eq!(flip_side_name("Group"), None);
        // The box centred on X = 0, so each side has a twin.
        let xs: Vec<f32> = m.positions().iter().map(|p| p[0]).collect();
        let mid = (xs.iter().copied().fold(f32::INFINITY, f32::min)
            + xs.iter().copied().fold(f32::NEG_INFINITY, f32::max))
            / 2.0;
        for i in 0..m.vertex_count() {
            let p = m.positions()[i];
            m.set_position(i, [p[0] - mid, p[1], p[2]]);
        }
        let low: Vec<usize> = (0..m.vertex_count())
            .filter(|&i| m.positions()[i][0] < 0.0)
            .collect();
        let rim_l = 3;
        for &p in &low {
            m.set_weight(rim_l, p, Some(0.75));
        }
        let e = mirror(&m, rim_l);
        h.apply(&mut m, e);
        for i in 0..m.vertex_count() {
            let high = m.positions()[i][0] > 0.0;
            assert_eq!(
                m.vertex_groups()[1].weight(i).is_some(),
                high,
                "Rim.R takes Rim.L's side"
            );
            assert!(
                m.vertex_groups()[rim_l].weight(i).is_none(),
                "Rim.L takes Rim.R's (none)"
            );
        }
    }

    #[test]
    fn create_assign_remove_rename_delete_each_undo_in_one_step() {
        let (mut m, mut h) = boxed();
        let original = m.clone();
        let e = create(&m, next_name(&m), 0.5);
        h.apply(&mut m, e);
        assert_eq!(m.vertex_groups()[0].name, "Group");
        let half = Some(0.5);
        assert_eq!(
            weights(&m, 0),
            [half, half, half, half, None, None, None, None]
        );
        // A second group overlaps the first: a point may be in both.
        m.set_selected(2, true); // a side: points 0 1 5 4
        let e = create(&m, next_name(&m), 1.0);
        h.apply(&mut m, e);
        assert_eq!(m.vertex_groups()[1].name, "Group.001");
        assert_eq!(weights(&m, 1)[0], Some(1.0));
        assert_eq!(weights(&m, 0)[0], half, "still in the first");
        let e = assign(&m, 0, 0.25);
        h.apply(&mut m, e);
        assert_eq!(weights(&m, 0)[5], Some(0.25));
        m.set_selected(0, false);
        let e = remove(&m, &[0, 1]);
        h.apply(&mut m, e);
        assert_eq!(weights(&m, 0)[5], None);
        assert_eq!(weights(&m, 0)[2], Some(0.25), "not on the side face");
        let e = rename(&m, 1, "valve seat".into());
        h.apply(&mut m, e);
        assert_eq!(m.vertex_groups()[1].name, "valve seat");
        let e = delete(&m, &[0, 1]);
        h.apply(&mut m, e);
        assert!(m.vertex_groups().is_empty());
        while h.undo(&mut m) {}
        m.set_selected(2, false);
        m.set_selected(0, true);
        assert_eq!(m, original);
    }

    #[test]
    fn select_takes_whole_faces_deselect_any_point() {
        let (mut m, mut h) = boxed();
        let e = create(&m, "bottom".into(), 1.0);
        h.apply(&mut m, e);
        m.set_selected(0, false);
        m.set_selected(0, false);
        // Only the bottom has every point in the group.
        assert_eq!(select(&m, &[0]).faces, [0]);
        let all = crate::selection::all(&m, crate::selection::Kind::Faces);
        h.apply(&mut m, all.into_edit());
        // Every side touches the bottom's points; the top does not.
        assert_eq!(deselect(&m, &[0]).faces, [0, 2, 3, 4, 5]);
        assert_eq!(empty(&m), [false]);
    }

    #[test]
    fn a_cut_point_blends_its_faces_weights() {
        // A square, corners weighted 0, 1, 1 and not in the group along x;
        // a point added inside it splits it into four triangles.
        let mut m = RawMesh::new("cut");
        for p in [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
        ] {
            m.add_vertex(p);
        }
        m.add_face(&[0, 1, 2, 3]);
        let g = m.insert_vertex_group(0, "x".into());
        for (p, w) in [(0, 0.0), (1, 1.0), (2, 1.0)] {
            m.set_weight(g, p, Some(w));
        }
        History::default().apply(
            &mut m,
            Edit {
                removed: vec![0],
                added_points: vec![[1.5, 0.5, 0.0]],
                added_faces: vec![vec![0, 1, 4], vec![1, 2, 4], vec![2, 3, 4], vec![3, 0, 4]],
                ..Edit::default()
            },
        );
        // In the fan triangle 0 1 2: shares 0.25, 0.5, 0.25 of weights
        // 0, 1, 1.
        let w = m.vertex_groups()[0].weight(4).unwrap();
        assert!((w - 0.75).abs() < 1e-6, "{w}");
    }

    #[test]
    fn a_fill_point_averages_its_neighbours() {
        let mut m = RawMesh::new("fill");
        for p in [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ] {
            m.add_vertex(p);
        }
        let g = m.insert_vertex_group(0, "g".into());
        for p in 0..4 {
            m.set_weight(g, p, Some(if p < 2 { 1.0 } else { 0.5 }));
        }
        // A hole's ring filled round a new point lifted off the plane.
        History::default().apply(
            &mut m,
            Edit {
                added_points: vec![[0.5, 0.5, 0.3]],
                added_faces: vec![vec![0, 1, 4], vec![1, 2, 4], vec![2, 3, 4], vec![3, 0, 4]],
                ..Edit::default()
            },
        );
        assert_eq!(m.vertex_groups()[0].weight(4), Some(0.75));
    }
}
