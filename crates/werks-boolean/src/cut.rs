//! SculptWerks — the exact cut | v0.0.40 | Wednesday 2 December 2026
//!
//! The first stage of the Boolean (production notes §4.5):
//! every crossing between triangles is found and cut in, exactly, so the
//! surface meets itself only along shared edges. The inside pieces are
//! removed by the next stage; this one removes nothing.
//!
//! * **Closed meshes only:** with any open edge the cut is refused, as
//!   inside and outside are not defined across a hole.
//! * **Finding:** the display triangles (a face of more corners as a fan
//!   from its first) whose boxes meet, through the BVH; an exact sign test
//!   (`werks_geom::predicates`) drops pairs on one side of each other's
//!   plane. Given boxes, a group of linked crossings (pairs sharing a
//!   triangle) is cut only when every crossing in it lies inside them;
//!   the groups left are counted.
//! * **Crossing lines, exactly** ([`crate::exact`]): two triangles not in
//!   one plane meet along the overlap of the segments where each crosses
//!   the other's plane; sharing an edge, they meet only along it; sharing a
//!   corner, only beyond it counts. Triangles in one plane that overlap
//!   (folded flat onto each other) take each other's edges, clipped to
//!   them, as crossing lines. A corner touching a face is a crossing point.
//! * **Cutting:** each crossed triangle is cut in its own plane: its
//!   crossing lines split where they cross each other or pass through a
//!   point, the points inserted, then each line made an edge by turning the
//!   edges across it (Sloan's method). Every test is exact, so no piece is
//!   folded or turned round; the pieces keep the triangle's winding.
//! * **No cracks:** a point that falls on a triangle's edge is put into the
//!   neighbours on that edge too.
//!
//! Points at exactly one place count as one
//! ([`RawMesh::coincident_groups`]). The result is an [`Edit`]: cut faces
//! removed, their pieces added, the new points added (rounded to `f32`),
//! with every new point kept exactly for the next stage.

use crate::exact::{self, Flat, P2, P3, Q};
use num_traits::{Signed, Zero};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_geom::predicates::{Side, orient3d};
use werks_mesh::history::Edit;
use werks_mesh::raw::RawMesh;

/// Why the cut was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The mesh has open edges.
    Open,
}

impl Refused {
    /// The reason, as the status line gives it.
    pub fn reason(self) -> &'static str {
        match self {
            Refused::Open => "Not A Closed Solid: The Mesh Has Holes",
        }
    }
}

/// What [`cut`] did.
#[derive(Debug, Default)]
pub struct Cut {
    /// The edit: cut faces removed, their pieces and the new points added.
    pub edit: Edit,
    /// Each added point, exactly, in the order of `edit.added_points`.
    pub exact: Vec<P3>,
    /// Pairs of triangles found crossing.
    pub pairs: usize,
    /// The crossing lines, as pieces between points (mesh point numbers,
    /// added points after the mesh's own).
    pub lines: Vec<[u32; 2]>,
    /// Triangles where a crossing line could not be made an edge (should
    /// be none).
    pub failed: usize,
    /// The face each added face was cut from, in the order of
    /// `edit.added_faces`.
    pub added_from: Vec<u32>,
    /// Groups of linked crossings left uncut, as not all their crossings
    /// were selected.
    pub groups_left: usize,
    /// Groups left uncut as asked (a point of theirs inside a box to skip).
    pub groups_skipped: usize,
    /// Faces in the groups left or skipped.
    pub left_faces: Vec<u32>,
}

/// The fixed lines each of two triangles takes from the other.
type Lines = Vec<(P3, P3)>;

/// What two triangles (corners exact, `tg` and `ug` their places) share
/// beyond what they share by their places: the lines each must take as
/// edges, `t`'s then `u`'s (a point as a line from it to itself); `None`
/// when they meet only where they share.
pub fn meeting(t: &[P3; 3], tg: [u32; 3], u: &[P3; 3], ug: [u32; 3]) -> Option<(Lines, Lines)> {
    let shared = tg.iter().filter(|g| ug.contains(g)).count();
    if shared == 3 {
        return None;
    }
    let nt = exact::normal(t);
    let nu = exact::normal(u);
    if nt.iter().all(Zero::is_zero) || nu.iter().all(Zero::is_zero) {
        // A triangle of no area: a Zero-Area Face, left to Degenerate.
        return None;
    }
    let du: Vec<Q> = u.iter().map(|p| exact::side(&nt, &t[0], p)).collect();
    if du.iter().all(Zero::is_zero) {
        return coplanar(t, u, &nt);
    }
    let one_side = |d: &[Q]| d.iter().all(Signed::is_positive) || d.iter().all(Signed::is_negative);
    if one_side(&du) {
        return None;
    }
    let dt: Vec<Q> = t.iter().map(|p| exact::side(&nu, &u[0], p)).collect();
    if one_side(&dt) {
        return None;
    }
    if shared == 2 {
        return None;
    }
    // Where each crosses the other's plane: points on the planes' line.
    let on_plane = |tri: &[P3; 3], d: &[Q]| {
        let mut out: Vec<P3> = Vec::new();
        for i in 0..3 {
            if d[i].is_zero() {
                out.push(tri[i].clone());
            }
            let j = (i + 1) % 3;
            if (d[i].is_positive() && d[j].is_negative())
                || (d[i].is_negative() && d[j].is_positive())
            {
                out.push(exact::meet(&tri[i], &tri[j], &d[i], &d[j]));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup();
        out
    };
    let (su, st) = (on_plane(u, &du), on_plane(t, &dt));
    if su.is_empty() || st.is_empty() {
        return None;
    }
    let k = exact::longest_axis(&exact::cross(&nt, &nu));
    let ends = |s: &[P3]| {
        let lo = s
            .iter()
            .min_by(|a, b| a.0[k].cmp(&b.0[k]))
            .cloned()
            .unwrap();
        let hi = s
            .iter()
            .max_by(|a, b| a.0[k].cmp(&b.0[k]))
            .cloned()
            .unwrap();
        (lo, hi)
    };
    let ((ulo, uhi), (tlo, thi)) = (ends(&su), ends(&st));
    let lo = if ulo.0[k] >= tlo.0[k] { ulo } else { tlo };
    let hi = if uhi.0[k] <= thi.0[k] { uhi } else { thi };
    match lo.0[k].cmp(&hi.0[k]) {
        Ordering::Greater => None,
        Ordering::Equal => {
            // Touching at one point: nothing beyond a shared corner.
            let corner = (0..3).any(|i| ug.contains(&tg[i]) && t[i] == lo);
            (!corner).then(|| (vec![(lo.clone(), lo.clone())], vec![(lo.clone(), lo)]))
        }
        Ordering::Less => Some((vec![(lo.clone(), hi.clone())], vec![(lo, hi)])),
    }
}

/// Two triangles in one plane: each takes the other's edges, clipped to
/// it, when they overlap in area.
fn coplanar(t: &[P3; 3], u: &[P3; 3], n: &exact::V3) -> Option<(Lines, Lines)> {
    let (flat, _) = Flat::new(n);
    let (t2, u2) = (
        t.clone().map(|p| flat.of(&p)),
        u.clone().map(|p| flat.of(&p)),
    );
    let ccw = |a: &[P2; 3]| exact::turn(&a[0], &a[1], &a[2]) == Ordering::Greater;
    let strictly_in = |tri: &[P2; 3], p: &P2| {
        let s = if ccw(tri) {
            Ordering::Greater
        } else {
            Ordering::Less
        };
        (0..3).all(|i| exact::turn(&tri[i], &tri[(i + 1) % 3], p) == s)
    };
    let edges_cross = (0..3).any(|i| {
        (0..3)
            .any(|j| exact::crossing(&t2[i], &t2[(i + 1) % 3], &u2[j], &u2[(j + 1) % 3]).is_some())
    });
    let overlap = edges_cross
        || u2.iter().any(|p| strictly_in(&t2, p))
        || t2.iter().any(|p| strictly_in(&u2, p))
        || (ccw(&t2) != ccw(&u2) && t2.iter().all(|p| u2.contains(p)));
    if !overlap {
        return None;
    }
    let clip_all = |into: &[P3; 3], into2: &[P2; 3], from: &[P3; 3], from2: &[P2; 3]| {
        (0..3)
            .filter_map(|j| {
                clip(
                    into2,
                    &from[j],
                    &from[(j + 1) % 3],
                    &from2[j],
                    &from2[(j + 1) % 3],
                )
            })
            .filter(|(a, b)| !on_edge_of(into, into2, a, b, &flat))
            .collect::<Lines>()
    };
    Some((clip_all(t, &t2, u, &u2), clip_all(u, &u2, t, &t2)))
}

/// Whether the segment `a`–`b` lies along an edge of the triangle.
fn on_edge_of(_tri: &[P3; 3], tri2: &[P2; 3], a: &P3, b: &P3, flat: &Flat) -> bool {
    let (a2, b2) = (flat.of(a), flat.of(b));
    (0..3).any(|i| {
        let (x, y) = (&tri2[i], &tri2[(i + 1) % 3]);
        exact::turn(x, y, &a2) == Ordering::Equal && exact::turn(x, y, &b2) == Ordering::Equal
    })
}

/// The part of the segment from `a` to `b` (`a2`, `b2` in the plane's
/// view) inside the triangle `tri` (closed), if it has length.
fn clip(tri: &[P2; 3], a: &P3, b: &P3, a2: &P2, b2: &P2) -> Option<(P3, P3)> {
    let sign = if exact::turn(&tri[0], &tri[1], &tri[2]) == Ordering::Greater {
        Q::from_integer(1.into())
    } else {
        Q::from_integer((-1).into())
    };
    let (mut lo, mut hi) = (Q::zero(), Q::from_integer(1.into()));
    for i in 0..3 {
        let (x, y) = (&tri[i], &tri[(i + 1) % 3]);
        let f =
            |p: &P2| (&(&y.0 - &x.0) * &(&p.1 - &x.1) - &(&y.1 - &x.1) * &(&p.0 - &x.0)) * &sign;
        let (f0, f1) = (f(a2), f(b2));
        if f0.is_negative() && f1.is_negative() {
            return None;
        }
        if f0.is_negative() != f1.is_negative() {
            let s = &f0 / (&f0 - &f1);
            if f0.is_negative() {
                lo = lo.max(s);
            } else {
                hi = hi.min(s);
            }
        }
    }
    if lo >= hi {
        return None;
    }
    let ab = b.sub(a);
    Some((a.along(&ab, &lo), a.along(&ab, &hi)))
}

/// A triangle cut along its lines: its points (corners first), its pieces
/// by point (wound as the triangle), and the lines' pieces.
struct Pieces {
    points: Vec<P3>,
    triangles: Vec<[usize; 3]>,
    lines: Vec<(usize, usize)>,
    failed: bool,
}

/// Cuts the triangle `corners` along `lines`, with `extra` points (on its
/// edges) put in too.
fn cut_triangle(corners: &[P3; 3], lines: &[(P3, P3)], extra: &[P3]) -> Pieces {
    let n = exact::normal(corners);
    let (flat, reversed) = Flat::new(&n);
    let mut points: Vec<P3> = corners.to_vec();
    let mut index: HashMap<P3, usize> = corners
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, p)| (p, i))
        .collect();
    let mut add = |p: &P3, points: &mut Vec<P3>| -> usize {
        *index.entry(p.clone()).or_insert_with(|| {
            points.push(p.clone());
            points.len() - 1
        })
    };
    // Segments: the triangle's edges, then its lines.
    let mut segs: Vec<(usize, usize, bool)> = vec![(0, 1, false), (1, 2, false), (2, 0, false)];
    for (a, b) in lines {
        let (i, j) = (add(a, &mut points), add(b, &mut points));
        if i != j {
            segs.push((i, j, true));
        }
    }
    for p in extra {
        add(p, &mut points);
    }
    // Where lines cross each other.
    let mut flat2: Vec<P2> = points.iter().map(|p| flat.of(p)).collect();
    let mut crossings = Vec::new();
    for x in 0..segs.len() {
        for y in x + 1..segs.len() {
            let ((a, b, _), (c, d, _)) = (segs[x], segs[y]);
            if let Some(s) = exact::crossing(&flat2[a], &flat2[b], &flat2[c], &flat2[d]) {
                crossings.push(points[a].along(&points[b].sub(&points[a]), &s));
            }
        }
    }
    for p in &crossings {
        add(p, &mut points);
    }
    flat2 = points.iter().map(|p| flat.of(p)).collect();
    // Each segment split at the points on it, in order along it.
    let mut pieces: BTreeSet<(usize, usize, bool)> = BTreeSet::new();
    for &(a, b, line) in &segs {
        let mut on: Vec<usize> = (0..points.len())
            .filter(|&v| exact::within(&flat2[a], &flat2[b], &flat2[v]))
            .collect();
        let dir = points[b].sub(&points[a]);
        on.sort_by(|&x, &y| {
            exact::dot(&dir, &points[x].sub(&points[a]))
                .cmp(&exact::dot(&dir, &points[y].sub(&points[a])))
        });
        let chain: Vec<usize> = std::iter::once(a).chain(on).chain([b]).collect();
        for w in chain.windows(2) {
            let (x, y) = (w[0].min(w[1]), w[0].max(w[1]));
            pieces.insert((x, y, line));
        }
    }

    // Triangulate: the triangle, then each point put in.
    let turn = |a: usize, b: usize, c: usize| exact::turn(&flat2[a], &flat2[b], &flat2[c]);
    let mut tris: Vec<[usize; 3]> = vec![if turn(0, 1, 2) == Ordering::Less {
        [0, 2, 1]
    } else {
        [0, 1, 2]
    }];
    for p in 3..points.len() {
        let mut placed = false;
        for ti in 0..tris.len() {
            let [a, b, c] = tris[ti];
            let o = [turn(a, b, p), turn(b, c, p), turn(c, a, p)];
            if o.contains(&Ordering::Less) {
                continue;
            }
            let zeros: Vec<usize> = (0..3).filter(|&i| o[i] == Ordering::Equal).collect();
            match zeros[..] {
                [] => {
                    tris[ti] = [a, b, p];
                    tris.push([b, c, p]);
                    tris.push([c, a, p]);
                }
                [e] => {
                    // On the edge from the e-th corner: split both sides.
                    let k = tris[ti];
                    let (x, y, z) = (k[e], k[(e + 1) % 3], k[(e + 2) % 3]);
                    tris[ti] = [x, p, z];
                    tris.push([p, y, z]);
                    if let Some(tj) = tris
                        .iter()
                        .position(|t| (0..3).any(|i| t[i] == y && t[(i + 1) % 3] == x))
                    {
                        let t = tris[tj];
                        let i = (0..3).find(|&i| t[i] == y).unwrap_or(0);
                        let w = t[(i + 2) % 3];
                        tris[tj] = [y, p, w];
                        tris.push([p, x, w]);
                    }
                }
                _ => {}
            }
            placed = true;
            break;
        }
        debug_assert!(placed, "a point outside its triangle");
    }

    // Make each line an edge, turning the edges across it.
    let has_edge = |tris: &[[usize; 3]], a: usize, b: usize| {
        tris.iter().any(|t| {
            (0..3).any(|i| (t[i] == a && t[(i + 1) % 3] == b) || (t[i] == b && t[(i + 1) % 3] == a))
        })
    };
    let mut failed = false;
    let lines_out: Vec<(usize, usize)> =
        pieces.iter().filter(|p| p.2).map(|p| (p.0, p.1)).collect();
    for &(a, b) in &lines_out {
        if has_edge(&tris, a, b) {
            continue;
        }
        let opposite = |x: Ordering, y: Ordering| {
            (x == Ordering::Greater && y == Ordering::Less)
                || (x == Ordering::Less && y == Ordering::Greater)
        };
        let crosses = |c: usize, d: usize| {
            opposite(turn(a, b, c), turn(a, b, d)) && opposite(turn(c, d, a), turn(c, d, b))
        };
        // Sloan's method: the edges crossing the line in a queue; each is
        // turned when its quad is convex, else put back; an edge that still
        // crosses after turning goes to the back.
        let mut queue: std::collections::VecDeque<(usize, usize)> = tris
            .iter()
            .flat_map(|t| (0..3).map(move |i| (t[i], t[(i + 1) % 3])))
            .filter(|&(c, d)| c < d && crosses(c, d))
            .collect();
        let mut guard = 0;
        while let Some((c, d)) = queue.pop_front() {
            guard += 1;
            if guard > 100_000 {
                failed = true;
                break;
            }
            let find = |tris: &[[usize; 3]], x: usize, y: usize| {
                tris.iter()
                    .position(|t| (0..3).any(|j| t[j] == x && t[(j + 1) % 3] == y))
            };
            let (Some(t1), Some(t2)) = (find(&tris, c, d), find(&tris, d, c)) else {
                continue;
            };
            let third = |t: [usize; 3]| t.iter().copied().find(|&v| v != c && v != d).unwrap_or(c);
            let (x, y) = (third(tris[t1]), third(tris[t2]));
            if !opposite(turn(x, y, c), turn(x, y, d)) {
                queue.push_back((c, d));
                continue;
            }
            // t1 runs c → d → x, t2 runs d → c → y.
            tris[t1] = [c, y, x];
            tris[t2] = [y, d, x];
            if crosses(x, y) {
                queue.push_back((x.min(y), x.max(y)));
            }
        }
        if !has_edge(&tris, a, b) {
            failed = true;
        }
    }
    if reversed {
        for t in &mut tris {
            t.swap(1, 2);
        }
    }
    Pieces {
        points,
        triangles: tris,
        lines: lines_out,
        failed,
    }
}

/// Whether two triangles not in one plane (corners `p`, `q`, places `pg`,
/// `qg`) clearly meet at most where they share, by floating point with a
/// wide margin: the pairs dropped here are only those far from crossing,
/// so the exact test decides every pair near it. Which edges cross which
/// plane comes from the exact signs (`orient3d`); only where along the
/// planes' line they do is reckoned in `f64`.
fn clearly_apart(p: [DVec3; 3], pg: [u32; 3], q: [DVec3; 3], qg: [u32; 3]) -> bool {
    let np = (p[1] - p[0]).cross(p[2] - p[0]);
    let nq = (q[1] - q[0]).cross(q[2] - q[0]);
    let dir = np.cross(nq);
    let longest = p
        .iter()
        .chain(&q)
        .flat_map(|a| p.iter().chain(&q).map(move |b| (*a - *b).length()))
        .fold(0.0, f64::max);
    // Planes nearly parallel, or in one plane: leave it to the exact test.
    if dir.length() <= 1e-6 * np.length() * nq.length() || longest == 0.0 {
        return false;
    }
    let side = |a: [DVec3; 3], x: DVec3| orient3d(a[0], a[1], a[2], x);
    // Where `tri` crosses the plane of `other`, as places along the line.
    let along = |tri: [DVec3; 3], other: [DVec3; 3], n: DVec3| -> Vec<f64> {
        let s = tri.map(|x| side(other, x));
        let d = tri.map(|x| n.dot(x - other[0]));
        let mut out = Vec::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            if s[i] == Side::On {
                out.push(dir.dot(tri[i]));
            }
            if (s[i] == Side::Above && s[j] == Side::Below)
                || (s[i] == Side::Below && s[j] == Side::Above)
            {
                let x = tri[i] + (tri[j] - tri[i]) * (d[i] / (d[i] - d[j]));
                out.push(dir.dot(x));
            }
        }
        out
    };
    let (sp, sq) = (along(p, q, nq), along(q, p, np));
    if sp.is_empty() || sq.is_empty() {
        return true;
    }
    let span = |v: &[f64]| {
        (
            v.iter().copied().fold(f64::MAX, f64::min),
            v.iter().copied().fold(f64::MIN, f64::max),
        )
    };
    let ((plo, phi), (qlo, qhi)) = (span(&sp), span(&sq));
    let margin = 1e-7 * dir.length() * longest;
    let shared: Vec<usize> = (0..3).filter(|&i| qg.contains(&pg[i])).collect();
    match shared[..] {
        [] => qhi < plo - margin || phi < qlo - margin,
        [i] => {
            // Both lie along the line from the shared corner: apart unless
            // they go the same way from it.
            let v = dir.dot(p[i]);
            let far = |lo: f64, hi: f64| {
                if (hi - v).abs() > (lo - v).abs() {
                    hi - v
                } else {
                    lo - v
                }
            };
            let (a, b) = (far(plo, phi), far(qlo, qhi));
            (a.abs() <= margin && b.abs() <= margin)
                || (a.abs() > margin && b.abs() > margin && a.signum() != b.signum())
        }
        _ => false,
    }
}

/// Whether `q` lies inside a box of `regions` (all of space with `None`).
fn inside(q: DVec3, regions: Option<&[(DVec3, DVec3)]>) -> bool {
    regions.is_none_or(|boxes| {
        boxes.iter().any(|(lo, hi)| {
            let slack = DVec3::splat(1e-6 * (1.0 + (*hi - *lo).length()));
            q.cmpge(*lo - slack).all() && q.cmple(*hi + slack).all()
        })
    })
}

/// Cuts every crossing of `mesh` in: everywhere with `None`, else only
/// crossings inside a box of `regions`. Refused when the mesh has holes.
pub fn cut(mesh: &RawMesh, regions: Option<&[(DVec3, DVec3)]>) -> Result<Cut, Refused> {
    cut_skipping(mesh, regions, &[])
}

/// As [`cut`], but leaving uncut every group of linked crossings with a
/// point inside a box of `skip` (the rounds leave so the groups that
/// cannot come out whole).
pub fn cut_skipping(
    mesh: &RawMesh,
    regions: Option<&[(DVec3, DVec3)]>,
    skip: &[(DVec3, DVec3)],
) -> Result<Cut, Refused> {
    cut_in(mesh, regions, skip, None)
}

/// As [`cut_skipping`], searching for crossings only among triangles
/// whose boxes meet a box of `search`. For Resolve's own retries and
/// re-cuts, whose boxes wholly cover the groups they look at; a selection
/// must search the whole mesh, so a group is never taken in part.
pub fn cut_in(
    mesh: &RawMesh,
    regions: Option<&[(DVec3, DVec3)]>,
    skip: &[(DVec3, DVec3)],
    search: Option<&[(DVec3, DVec3)]>,
) -> Result<Cut, Refused> {
    cut_with(mesh, regions, skip, search, None, false)
}

/// As [`cut_in`], for a Boolean: only crossings between a face of one
/// operand and a face of the other are sought (`labels`, each face's
/// operand, 0 or 1), each B triangle against the A triangles its box
/// meets. An operand's crossings with itself are not the Boolean's and
/// are left as they were.
pub fn cut_operands(
    mesh: &RawMesh,
    labels: &[u8],
    regions: Option<&[(DVec3, DVec3)]>,
    skip: &[(DVec3, DVec3)],
    search: Option<&[(DVec3, DVec3)]>,
) -> Result<Cut, Refused> {
    cut_with(mesh, regions, skip, search, Some(labels), false)
}

/// As [`cut_in`] or [`cut_operands`] (with `labels`), with `open_ok` for a
/// part of a mesh whose open edges are where it was taken from the rest
/// (the local Boolean, 0.0.40: the whole was checked closed first).
pub(crate) fn cut_open(
    mesh: &RawMesh,
    regions: Option<&[(DVec3, DVec3)]>,
    skip: &[(DVec3, DVec3)],
    search: Option<&[(DVec3, DVec3)]>,
    labels: Option<&[u8]>,
    open_ok: bool,
) -> Result<Cut, Refused> {
    cut_with(mesh, regions, skip, search, labels, open_ok)
}

fn cut_with(
    mesh: &RawMesh,
    regions: Option<&[(DVec3, DVec3)]>,
    skip: &[(DVec3, DVec3)],
    search: Option<&[(DVec3, DVec3)]>,
    labels: Option<&[u8]>,
    open_ok: bool,
) -> Result<Cut, Refused> {
    // Each display triangle's operand, by its face (0 without labels).
    let operand = |f: u32| labels.map_or(0, |l| l.get(f as usize).copied().unwrap_or(0).min(1));
    let (place, places) = mesh.coincident_groups();
    let mut at = vec![0u32; places];
    for (i, &g) in place.iter().enumerate().rev() {
        at[g as usize] = i as u32;
    }
    let live: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    let key = |a: u32, b: u32| (u64::from(a.min(b)) << 32) | u64::from(a.max(b));

    // Closed only.
    let mut sides: Vec<u64> = Vec::new();
    for &f in &live {
        let c: Vec<u32> = mesh.face(f).iter().map(|&v| place[v as usize]).collect();
        for k in 0..c.len() {
            if c[k] != c[(k + 1) % c.len()] {
                sides.push(key(c[k], c[(k + 1) % c.len()]));
            }
        }
    }
    sides.sort_unstable();
    if !open_ok && sides.chunk_by(|a, b| a == b).any(|run| run.len() == 1) {
        return Err(Refused::Open);
    }
    drop(sides);

    // Display triangles: points (mesh numbers), places, face.
    let mut tri_v: Vec<[u32; 3]> = Vec::new();
    let mut tri_face: Vec<u32> = Vec::new();
    for &f in &live {
        let c = mesh.face(f);
        for i in 1..c.len() - 1 {
            tri_v.push([c[0], c[i], c[i + 1]]);
            tri_face.push(f as u32);
        }
    }
    let tri_g = |t: usize| tri_v[t].map(|v| place[v as usize]);
    let points: Vec<[f32; 3]> = at.iter().map(|&i| mesh.positions()[i as usize]).collect();
    let flat_tris: Vec<u32> = (0..tri_v.len()).flat_map(tri_g).collect();
    let bvh = TriangleBvh::build(&points, &flat_tris);
    let d3 = |g: u32| DVec3::from_array(points[g as usize].map(f64::from));

    // Candidate pairs: boxes meeting, not one side of each other's plane.
    let mut candidates: Vec<(u32, u32)> = Vec::new();
    for t in 0..tri_v.len() {
        // A Boolean looks from each B triangle only.
        if labels.is_some() && operand(tri_face[t]) != 1 {
            continue;
        }
        let g = tri_g(t);
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for &x in &g {
            for k in 0..3 {
                lo[k] = lo[k].min(points[x as usize][k]);
                hi[k] = hi[k].max(points[x as usize][k]);
            }
        }
        if let Some(area) = search {
            let (l, h) = (
                DVec3::from_array(lo.map(f64::from)),
                DVec3::from_array(hi.map(f64::from)),
            );
            if !area
                .iter()
                .any(|(a, b)| l.cmple(*b).all() && a.cmple(h).all())
            {
                continue;
            }
        }
        let p = g.map(d3);
        bvh.overlapping(&points, &flat_tris, lo, hi, |u| {
            let u = u as usize;
            if labels.is_some() {
                if operand(tri_face[u]) != 0 {
                    return;
                }
            } else if u <= t {
                return;
            }
            if tri_face[u] == tri_face[t] {
                return;
            }
            // Corners shared lie in both planes: test only the others. All
            // of them strictly one side means the two meet only where they
            // share.
            let ug = tri_g(u);
            if ug.iter().filter(|x| g.contains(x)).count() == 3 {
                return;
            }
            let q = ug.map(d3);
            let one_side = |plane: [DVec3; 3], pts: &[DVec3]| {
                let s: Vec<Side> = pts
                    .iter()
                    .map(|&x| orient3d(plane[0], plane[1], plane[2], x))
                    .collect();
                !s.is_empty()
                    && (s.iter().all(|&x| x == Side::Above) || s.iter().all(|&x| x == Side::Below))
            };
            let own_q: Vec<DVec3> = (0..3)
                .filter(|&i| !g.contains(&ug[i]))
                .map(|i| q[i])
                .collect();
            let own_p: Vec<DVec3> = (0..3)
                .filter(|&i| !ug.contains(&g[i]))
                .map(|i| p[i])
                .collect();
            if one_side(p, &own_q) || one_side(q, &own_p) || clearly_apart(p, g, q, ug) {
                return;
            }
            candidates.push(((t.min(u)) as u32, (t.max(u)) as u32));
        });
    }

    candidates.sort_unstable();
    candidates.dedup();

    // The exact lines of each triangle.
    let mut exact_of: HashMap<u32, P3> = HashMap::new();
    let corner = |g: u32, exact_of: &mut HashMap<u32, P3>| {
        exact_of
            .entry(g)
            .or_insert_with(|| P3::from_f32(points[g as usize]))
            .clone()
    };
    let mut out = Cut::default();
    // Every crossing pair, with its lines and whether it is selected.
    let mut found: Vec<(u32, u32, Lines, Lines, bool)> = Vec::new();
    for (t, u) in candidates {
        let (tg, ug) = (tri_g(t as usize), tri_g(u as usize));
        let tp = tg.map(|g| corner(g, &mut exact_of));
        let up = ug.map(|g| corner(g, &mut exact_of));
        let Some((lt, lu)) = meeting(&tp, tg, &up, ug) else {
            continue;
        };
        if lt.is_empty() && lu.is_empty() {
            continue;
        }
        let selected = lt.iter().chain(&lu).all(|(a, b)| {
            inside(DVec3::from_array(a.to_f64()), regions)
                && inside(DVec3::from_array(b.to_f64()), regions)
        });
        found.push((t, u, lt, lu, selected));
    }
    // Linked crossings (sharing a triangle) are cut together or not at all.
    let mut group: HashMap<u32, u32> = HashMap::new();
    let find = |group: &mut HashMap<u32, u32>, mut x: u32| {
        while let Some(&up) = group.get(&x) {
            if up == x {
                break;
            }
            x = up;
        }
        x
    };
    for (t, u, ..) in &found {
        for x in [*t, *u] {
            group.entry(x).or_insert(x);
        }
        let (a, b) = (find(&mut group, *t), find(&mut group, *u));
        if a != b {
            group.insert(a.max(b), a.min(b));
        }
    }
    let mut unselected: BTreeSet<u32> = BTreeSet::new();
    let mut skipped: BTreeSet<u32> = BTreeSet::new();
    let in_skip = |p: &P3| {
        let q = DVec3::from_array(p.to_f64());
        skip.iter()
            .any(|(lo, hi)| q.cmpge(*lo).all() && q.cmple(*hi).all())
    };
    for (t, _, lt, lu, selected) in &found {
        let g = find(&mut group, *t);
        if !selected {
            unselected.insert(g);
        } else if lt.iter().chain(lu).any(|(a, b)| in_skip(a) || in_skip(b)) {
            skipped.insert(g);
        }
    }
    out.groups_left = unselected.len();
    out.groups_skipped = skipped.difference(&unselected).count();
    unselected.extend(skipped);
    let mut lines: HashMap<u32, Lines> = HashMap::new();
    let mut left: BTreeSet<u32> = BTreeSet::new();
    for (t, u, lt, lu, _) in found {
        if unselected.contains(&find(&mut group, t)) {
            left.insert(tri_face[t as usize]);
            left.insert(tri_face[u as usize]);
            continue;
        }
        out.pairs += 1;
        lines.entry(t).or_default().extend(lt);
        lines.entry(u).or_default().extend(lu);
    }
    out.left_faces = left.into_iter().collect();

    // Points on edges, passed to the neighbours there.
    let mut by_edge: Vec<(u64, u32)> = Vec::new();
    for t in 0..tri_v.len() {
        let g = tri_g(t);
        for i in 0..3 {
            by_edge.push((key(g[i], g[(i + 1) % 3]), t as u32));
        }
    }
    by_edge.sort_unstable();
    let mut on_edge: HashMap<u64, Vec<P3>> = HashMap::new();
    let mut cut_set: Vec<u32> = lines.keys().copied().collect();
    cut_set.sort_unstable();
    for &t in &cut_set {
        let g = tri_g(t as usize);
        let c = g.map(|x| corner(x, &mut exact_of));
        // A line meets the triangle's edges only at its ends (lines are
        // clipped to the triangle), so the ends are the points to pass on.
        let (flat, _) = Flat::new(&exact::normal(&c));
        let c2 = c.clone().map(|p| flat.of(&p));
        for p in lines[&t].iter().flat_map(|(a, b)| [a, b]) {
            let p2 = flat.of(p);
            for i in 0..3 {
                if exact::within(&c2[i], &c2[(i + 1) % 3], &p2) {
                    on_edge
                        .entry(key(g[i], g[(i + 1) % 3]))
                        .or_default()
                        .push(p.clone());
                }
            }
        }
    }
    let mut touched: BTreeSet<u32> = cut_set.iter().copied().collect();
    for k in on_edge.keys() {
        let first = by_edge.partition_point(|e| e.0 < *k);
        touched.extend(
            by_edge[first..]
                .iter()
                .take_while(|e| e.0 == *k)
                .map(|e| e.1),
        );
    }

    // Every point already in the mesh, by its exact value, so new points
    // that land on one take it.
    let mut known: HashMap<P3, u32> = HashMap::new();
    for &t in &touched {
        for (k, &v) in tri_v[t as usize].iter().enumerate() {
            let g = tri_g(t as usize)[k];
            known.entry(corner(g, &mut exact_of)).or_insert(v);
        }
    }
    let base = mesh.vertex_count() as u32;
    let mut pieces_of: HashMap<u32, Vec<[u32; 3]>> = HashMap::new();
    let mut line_set: BTreeSet<[u32; 2]> = BTreeSet::new();
    for &t in &touched {
        let g = tri_g(t as usize);
        let c = g.map(|x| corner(x, &mut exact_of));
        let extra: Vec<P3> = (0..3)
            .flat_map(|i| {
                on_edge
                    .get(&key(g[i], g[(i + 1) % 3]))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        let empty = Vec::new();
        let pieces = cut_triangle(&c, lines.get(&t).unwrap_or(&empty), &extra);
        out.failed += usize::from(pieces.failed);
        let id: Vec<u32> = pieces
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if i < 3 {
                    tri_v[t as usize][i]
                } else {
                    *known.entry(p.clone()).or_insert_with(|| {
                        out.exact.push(p.clone());
                        out.edit.added_points.push(p.to_f32());
                        base + out.exact.len() as u32 - 1
                    })
                }
            })
            .collect();
        pieces_of.insert(
            t,
            pieces.triangles.iter().map(|k| k.map(|i| id[i])).collect(),
        );
        for (a, b) in pieces.lines {
            let (a, b) = (id[a], id[b]);
            line_set.insert([a.min(b), a.max(b)]);
        }
    }
    out.lines = line_set.into_iter().collect();

    // Each face with a cut triangle goes; its triangles come back cut or
    // whole.
    let mut faces: Vec<u32> = touched.iter().map(|&t| tri_face[t as usize]).collect();
    faces.sort_unstable();
    faces.dedup();
    for f in faces {
        out.edit.removed.push(f);
        let first = tri_face.partition_point(|&x| x < f);
        for t in (first..tri_face.len()).take_while(|&t| tri_face[t] == f) {
            match pieces_of.get(&(t as u32)) {
                Some(ps) => {
                    out.edit.added_faces.extend(ps.iter().map(|p| p.to_vec()));
                    out.added_from.extend(std::iter::repeat_n(f, ps.len()));
                }
                None => {
                    out.edit.added_faces.push(tri_v[t].to_vec());
                    out.added_from.push(f);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::history::History;

    /// Two boxes of `size`, the second shifted by `shift`, in one mesh,
    /// as triangles.
    fn two_boxes(size: f32, shift: [f32; 3]) -> RawMesh {
        let one = werks_mesh::test_meshes::quad_box(size);
        let mut m = RawMesh::new("two boxes");
        for s in [[0.0; 3], shift] {
            let base = m.vertex_count() as u32;
            for p in one.positions() {
                m.add_vertex([p[0] + s[0], p[1] + s[1], p[2] + s[2]]);
            }
            for f in 0..one.face_count() {
                let c: Vec<u32> = one.face(f).iter().map(|&v| v + base).collect();
                m.add_face(&[c[0], c[1], c[2]]);
                m.add_face(&[c[0], c[2], c[3]]);
            }
        }
        m
    }

    /// The live triangles with their exact corners, after `cut` applied:
    /// the mesh's points exact from `f32`, the added ones from `exact`.
    fn exact_triangles(before: &RawMesh, done: &Cut) -> Vec<[P3; 3]> {
        let mut m = before.clone();
        let base = m.vertex_count();
        History::default().apply(
            &mut m,
            Edit {
                ..done.edit.clone()
            },
        );
        let at = |v: u32| -> P3 {
            if (v as usize) < base {
                P3::from_f32(m.positions()[v as usize])
            } else {
                done.exact[v as usize - base].clone()
            }
        };
        (0..m.face_count())
            .filter(|&f| m.is_live(f))
            .flat_map(|f| {
                let c = m.face(f).to_vec();
                (1..c.len() - 1)
                    .map(move |i| [c[0], c[i], c[i + 1]])
                    .collect::<Vec<_>>()
            })
            .map(|t| t.map(at))
            .collect()
    }

    /// Pairs of triangles that still cross, tested exactly.
    fn still_crossing(tris: &[[P3; 3]]) -> usize {
        let mut ids: HashMap<P3, u32> = HashMap::new();
        let g: Vec<[u32; 3]> = tris
            .iter()
            .map(|t| {
                t.clone().map(|p| {
                    let n = ids.len() as u32;
                    *ids.entry(p).or_insert(n)
                })
            })
            .collect();
        let mut n = 0;
        for i in 0..tris.len() {
            for j in i + 1..tris.len() {
                if let Some((a, b)) = meeting(&tris[i], g[i], &tris[j], g[j]) {
                    // Lines along a shared edge are not crossings.
                    let real = a.iter().chain(&b).any(|(x, y)| {
                        let corner_of = |p: &P3| tris[i].contains(p) && tris[j].contains(p);
                        !(corner_of(x) && corner_of(y))
                    });
                    n += usize::from(real);
                }
            }
        }
        n
    }

    fn area(t: &[P3; 3]) -> f64 {
        let n = exact::normal(t);
        let v = DVec3::new(
            exact::to_f64(&n[0]),
            exact::to_f64(&n[1]),
            exact::to_f64(&n[2]),
        );
        v.length() / 2.0
    }

    #[test]
    fn two_overlapping_boxes_are_cut_where_they_cross() {
        let m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let done = cut(&m, None).unwrap();
        assert!(done.pairs > 0 && !done.lines.is_empty());
        assert_eq!(done.failed, 0);
        let before: f64 = exact_triangles(&m, &Cut::default()).iter().map(area).sum();
        let after = exact_triangles(&m, &done);
        assert_eq!(still_crossing(&after), 0);
        let total: f64 = after.iter().map(area).sum();
        assert!((total - before).abs() < 1e-9 * before, "{total} {before}");
        // The crossing lines: two squares' worth of edges round the overlap.
        assert!(done.lines.len() >= 6);
    }

    #[test]
    fn a_surface_folded_through_itself_is_cut() {
        // An octahedron whose top is pulled down through its bottom, off
        // to one side, so its upper faces pass through the lower ones.
        let mut m = RawMesh::new("octahedron");
        for p in [
            [0.75, 0.25, -2.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
        ] {
            m.add_vertex(p);
        }
        for f in [
            [0, 1, 2],
            [0, 2, 3],
            [0, 3, 4],
            [0, 4, 1],
            [5, 2, 1],
            [5, 3, 2],
            [5, 4, 3],
            [5, 1, 4],
        ] {
            m.add_face(&f);
        }
        let before = exact_triangles(&m, &Cut::default());
        assert!(still_crossing(&before) > 0);
        let done = cut(&m, None).unwrap();
        assert_eq!(done.failed, 0);
        let after = exact_triangles(&m, &done);
        assert_eq!(still_crossing(&after), 0);
        // Every new point lies exactly on the triangles that made it.
        for p in &done.exact {
            assert!(
                before
                    .iter()
                    .filter(|t| {
                        let n = exact::normal(t);
                        exact::side(&n, &t[0], p).is_zero()
                    })
                    .count()
                    >= 2
            );
        }
    }

    #[test]
    fn only_crossings_inside_the_regions_are_cut_and_open_meshes_are_refused() {
        let m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let far = (DVec3::splat(100.0), DVec3::splat(101.0));
        let none = cut(&m, Some(&[far])).unwrap();
        assert!(none.edit.is_empty() && none.pairs == 0);
        let mut open = m.clone();
        open.set_removed(0, true);
        assert_eq!(cut(&open, None).unwrap_err(), Refused::Open);
        assert!(
            cut(&werks_mesh::test_meshes::quad_box(5.0), None)
                .unwrap()
                .edit
                .is_empty()
        );
    }

    #[test]
    fn a_group_inside_a_box_to_skip_is_left_uncut() {
        // Two pairs of overlapping boxes far apart: two groups of crossings.
        let mut m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let far = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let base = m.vertex_count() as u32;
        for p in far.positions() {
            m.add_vertex([p[0] + 100.0, p[1], p[2]]);
        }
        for f in 0..far.face_count() {
            let c: Vec<u32> = far.face(f).iter().map(|&v| v + base).collect();
            m.add_face(&c);
        }
        let all = cut(&m, None).unwrap();
        let skip = (
            DVec3::new(90.0, -20.0, -20.0),
            DVec3::new(130.0, 30.0, 30.0),
        );
        let one = cut_skipping(&m, None, &[skip]).unwrap();
        assert_eq!(one.groups_skipped, 1);
        assert_eq!(one.pairs * 2, all.pairs);
        assert!(!one.left_faces.is_empty());
        // Nothing near the skipped pair was touched.
        let n = m.face_count() / 2;
        assert!(one.edit.removed.iter().all(|&f| (f as usize) < n));
    }
}
