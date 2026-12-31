//! SculptWerks — Transform | v0.0.30 | Tuesday 24 November 2026
//!
//! Move, Rotate, Scale and Mirror of the selection's points, or of the whole
//! mesh with none (SD-SW-010; production notes §4.2). Free of UI: values
//! and a pivot in, one [`Edit`] out.
//!
//! * **Order:** scale (Mirror is a scale of −1), then rotate about X, then
//!   Y, then Z (Blender's XYZ Euler: the first axis applied first), both
//!   about the pivot; then move.
//! * **Pivot** ([`Pivot`]): the moving points' median, their box's centre, a
//!   given point (the 3D cursor, the active element's centre), or
//!   **Individual Origins**: each connected piece of what moves about its own
//!   median, points at one place counting as joined.
//! * **Locked vertex groups:** their points never move (Blender's lock).
//! * **Mirror:** a transform that turns the part inside out (negative
//!   determinant) turns round every face whose points all move, as new
//!   faces, their selection kept, so the part still faces out.
//!   [`Transformed::split`] counts the faces left half moved, inside out at
//!   a partly mirrored selection's edge, for the warning.

use werks_geom::{DMat3, DVec3};

use crate::history::Edit;
use crate::raw::RawMesh;

/// Transform's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    /// Move, mm.
    pub translate: [f64; 3],
    /// Rotate about X, Y, Z, degrees.
    pub rotate: [f64; 3],
    /// Scale on X, Y, Z.
    pub scale: [f64; 3],
    /// Mirror across X, Y, Z (a scale of −1).
    pub mirror: [bool; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translate: [0.0; 3],
            rotate: [0.0; 3],
            scale: [1.0; 3],
            mirror: [false; 3],
        }
    }
}

impl Transform {
    /// Whether it changes nothing.
    pub fn is_identity(&self) -> bool {
        *self == Transform::default()
    }

    /// The linear part: rotation times scale (mirror included).
    pub fn matrix(&self) -> DMat3 {
        let s =
            DVec3::from([0, 1, 2].map(|k| self.scale[k] * if self.mirror[k] { -1.0 } else { 1.0 }));
        let [x, y, z] = self.rotate.map(f64::to_radians);
        DMat3::from_rotation_z(z)
            * DMat3::from_rotation_y(y)
            * DMat3::from_rotation_x(x)
            * DMat3::from_diagonal(s)
    }
}

/// What rotate, scale and mirror turn about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pivot {
    /// The moving points' average.
    Median,
    /// The centre of the moving points' box.
    BoundingBox,
    /// A given point, mm (the 3D cursor, the active element's centre).
    At([f64; 3]),
    /// Each connected piece about its own median.
    Individual,
}

/// What [`transform`] made.
#[derive(Debug, Default)]
pub struct Transformed {
    /// The edit, one undo step.
    pub edit: Edit,
    /// Points moved.
    pub points: usize,
    /// Faces turned inside out but not turned round (half moved), when it
    /// mirrors.
    pub split: usize,
}

/// The points Transform moves: the selection's, or every point a live face
/// uses with none; never a locked group's.
pub fn moving(mesh: &RawMesh) -> Vec<u32> {
    let mut out = crate::selection::moving_points(mesh);
    if out.is_empty() {
        out = (0..mesh.face_count())
            .filter(|&f| mesh.is_live(f))
            .flat_map(|f| mesh.face(f).iter().copied())
            .collect();
        out.sort_unstable();
        out.dedup();
    }
    let locked: Vec<&crate::raw::VertexGroup> =
        mesh.vertex_groups().iter().filter(|g| g.locked).collect();
    out.retain(|&p| !locked.iter().any(|g| g.weight(p as usize).is_some()));
    out
}

/// The connected pieces of `points` (joined through live faces whose points
/// all move, points at one place as one), as lists of points.
fn pieces(mesh: &RawMesh, points: &[u32]) -> Vec<Vec<u32>> {
    let (place, places) = mesh.coincident_groups();
    let mut parent: Vec<u32> = (0..places as u32).collect();
    fn root(parent: &mut [u32], mut x: u32) -> u32 {
        while parent[x as usize] != x {
            parent[x as usize] = parent[parent[x as usize] as usize];
            x = parent[x as usize];
        }
        x
    }
    let mut on = vec![false; mesh.vertex_count()];
    for &p in points {
        on[p as usize] = true;
    }
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c = mesh.face(f);
        if !c.iter().all(|&v| on[v as usize]) {
            continue;
        }
        let a = root(&mut parent, place[c[0] as usize]);
        for &v in &c[1..] {
            let b = root(&mut parent, place[v as usize]);
            parent[b as usize] = a;
        }
    }
    let mut by: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
    for &p in points {
        let r = root(&mut parent, place[p as usize]);
        by.entry(r).or_default().push(p);
    }
    by.into_values().collect()
}

fn pos(mesh: &RawMesh, v: u32) -> DVec3 {
    DVec3::from(mesh.positions()[v as usize].map(f64::from))
}

/// `mesh` transformed by `t` about `pivot`: the points [`moving`] gives,
/// one edit.
pub fn transform(mesh: &RawMesh, t: &Transform, pivot: Pivot) -> Transformed {
    let points = moving(mesh);
    if points.is_empty() || t.is_identity() {
        return Transformed::default();
    }
    let m = t.matrix();
    let shift = DVec3::from(t.translate);
    let median = |ps: &[u32]| ps.iter().map(|&p| pos(mesh, p)).sum::<DVec3>() / ps.len() as f64;
    let groups: Vec<(Vec<u32>, DVec3)> = match pivot {
        Pivot::Individual => pieces(mesh, &points)
            .into_iter()
            .map(|ps| {
                let c = median(&ps);
                (ps, c)
            })
            .collect(),
        Pivot::Median => vec![(points.clone(), median(&points))],
        Pivot::BoundingBox => {
            let (lo, hi) = points.iter().fold(
                (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                |(lo, hi), &p| (lo.min(pos(mesh, p)), hi.max(pos(mesh, p))),
            );
            vec![(points.clone(), (lo + hi) / 2.0)]
        }
        Pivot::At(c) => vec![(points.clone(), DVec3::from(c))],
    };
    let mut edit = Edit::default();
    for (ps, c) in &groups {
        for &p in ps {
            let before = mesh.positions()[p as usize];
            let q = m * (pos(mesh, p) - *c) + *c + shift;
            let after = [q.x as f32, q.y as f32, q.z as f32];
            if after != before {
                edit.moved.push((p, before, after));
            }
        }
    }
    // A mirror: faces wholly moved turned round, their selection kept.
    let mut split = 0;
    if m.determinant() < 0.0 {
        let mut on = vec![false; mesh.vertex_count()];
        for &p in &points {
            on[p as usize] = true;
        }
        let mut next = mesh.face_count() as u32;
        for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
            let c = mesh.face(f);
            let moved = c.iter().filter(|&&v| on[v as usize]).count();
            if moved == c.len() {
                let mut r = c.to_vec();
                r.reverse();
                edit.removed.push(f as u32);
                edit.added_faces.push(r);
                if mesh.is_selected(f) {
                    edit.toggled.push(next);
                }
                next += 1;
            } else if moved > 0 {
                split += 1;
            }
        }
    }
    Transformed {
        points: edit.moved.len(),
        edit,
        split,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;

    /// A closed box of quads from `lo` to `hi`, facing out.
    fn add_box(m: &mut RawMesh, lo: [f32; 3], hi: [f32; 3]) {
        let base = m.vertex_count() as u32;
        for i in 0..8u32 {
            let b = |k: u32| {
                if i & (1 << k) != 0 {
                    hi[k as usize]
                } else {
                    lo[k as usize]
                }
            };
            m.add_vertex([b(0), b(1), b(2)]);
        }
        for f in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            m.add_face(&f.map(|k| base + k));
        }
    }

    fn volume(m: &RawMesh) -> f64 {
        let p = |v: u32| pos(m, v);
        m.triangles()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0)
            .sum()
    }

    fn run(m: &RawMesh, t: Transform, pivot: Pivot) -> RawMesh {
        let mut out = m.clone();
        History::default().apply(&mut out, transform(m, &t, pivot).edit);
        out
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4)
    }

    #[test]
    fn move_rotate_and_scale_about_the_pivot() {
        let mut m = RawMesh::new("box");
        add_box(&mut m, [0.0; 3], [2.0; 3]);
        let moved = run(
            &m,
            Transform {
                translate: [1.0, 2.0, 3.0],
                ..Default::default()
            },
            Pivot::Median,
        );
        assert!(near(moved.positions()[0], [1.0, 2.0, 3.0]));
        // 90° about Z about the cursor at the origin: (2, 0, 0) → (0, 2, 0).
        let turn = Transform {
            rotate: [0.0, 0.0, 90.0],
            ..Default::default()
        };
        let out = run(&m, turn, Pivot::At([0.0; 3]));
        assert!(near(out.positions()[1], [0.0, 2.0, 0.0]));
        // 90° about X about the median (1, 1, 1): (0, 0, 0) → (0, 2, 0).
        let out = run(
            &m,
            Transform {
                rotate: [90.0, 0.0, 0.0],
                ..Default::default()
            },
            Pivot::Median,
        );
        assert!(near(out.positions()[0], [0.0, 2.0, 0.0]));
        // 90° about Y about the box centre: (0, 0, 0) → (0, 0, 2).
        let out = run(
            &m,
            Transform {
                rotate: [0.0, 90.0, 0.0],
                ..Default::default()
            },
            Pivot::BoundingBox,
        );
        assert!(near(out.positions()[0], [0.0, 0.0, 2.0]));
        // Scale 2 about the box centre: (0, 0, 0) → (−1, −1, −1).
        let out = run(
            &m,
            Transform {
                scale: [2.0; 3],
                ..Default::default()
            },
            Pivot::BoundingBox,
        );
        assert!(near(out.positions()[0], [-1.0, -1.0, -1.0]));
        assert!((volume(&out) - 64.0).abs() < 1e-6);
    }

    #[test]
    fn a_mirror_keeps_the_part_facing_out_and_one_undo_takes_it_back() {
        let mut m = RawMesh::new("box");
        add_box(&mut m, [0.0; 3], [2.0; 3]);
        m.set_selected(0, true);
        for f in 0..6 {
            m.set_selected(f, true);
        }
        let t = Transform {
            mirror: [true, false, false],
            ..Default::default()
        };
        let mut out = m.clone();
        let mut history = History::default();
        let done = transform(&m, &t, Pivot::At([0.0; 3]));
        assert_eq!(done.split, 0);
        history.apply(&mut out, done.edit);
        assert!(volume(&out) > 7.99, "outward: {}", volume(&out));
        assert!(out.positions()[1][0] < 0.0, "mirrored across X");
        assert_eq!(out.selected_count(), 6, "selection kept");
        assert!(history.undo(&mut out));
        assert_eq!(out.positions(), m.positions());
        assert!((volume(&out) - 8.0).abs() < 1e-9);
    }

    #[test]
    fn individual_origins_turn_each_piece_in_place_and_locks_hold() {
        let mut m = RawMesh::new("two");
        add_box(&mut m, [0.0; 3], [2.0; 3]);
        add_box(&mut m, [10.0, 0.0, 0.0], [12.0, 2.0, 2.0]);
        let t = Transform {
            rotate: [0.0, 0.0, 90.0],
            ..Default::default()
        };
        let out = run(&m, t, Pivot::Individual);
        // Each box turns about its own middle: it stays in its own place.
        let centre = |m: &RawMesh, r: std::ops::Range<usize>| {
            r.clone().map(|v| pos(m, v as u32)).sum::<DVec3>() / r.len() as f64
        };
        assert!((centre(&out, 0..8) - DVec3::splat(1.0)).length() < 1e-5);
        assert!((centre(&out, 8..16) - DVec3::new(11.0, 1.0, 1.0)).length() < 1e-5);
        // A locked group's points stay put.
        let mut locked = m.clone();
        let g = locked.insert_vertex_group(0, "hold".into());
        locked.set_weight(g, 0, Some(1.0));
        locked.set_vertex_group_locked(g, true);
        let out = run(
            &locked,
            Transform {
                translate: [5.0, 0.0, 0.0],
                ..Default::default()
            },
            Pivot::Median,
        );
        assert_eq!(out.positions()[0], [0.0, 0.0, 0.0]);
        assert_eq!(out.positions()[1], [7.0, 0.0, 0.0]);
    }
}
