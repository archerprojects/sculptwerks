//! SculptWerks — the Boolean near the cutters | v0.0.40 | Wednesday 2 December 2026
//!
//! The Boolean modifier's Boolean (production notes §4.4, §4.5; M10): the
//! same result as [`crate::boolean::boolean`], worked only where the
//! cutters are, so a live cutter updates fast on a large object:
//!
//! 1. **Prepared once** ([`prepare`]) for operand A, and kept by the caller
//!    until A changes: A packed, its points at one place joined, whether it
//!    is closed, its triangles and their BVH.
//! 2. **The region:** the cutters' box widened by 0.1 mm, well past the
//!    tidy's reach round the cut lines. A's
//!    faces whose boxes meet it are the **near** part; the rest, the **far**
//!    part, lie wholly outside the cutters, so the operation keeps them
//!    (Union, Difference) or drops them (Intersect) whole.
//! 3. **The near part with the cutters** is cut, judged and rounded as the
//!    whole Boolean is (`crate::resolve::resolve_operands_local`): its open
//!    edges, where it was taken from A, are allowed (A was checked closed),
//!    and every ray counts its crossings with the far part too, through
//!    A's BVH, so a cutter's pieces are judged inside or outside the whole
//!    of A.
//! 4. **Joined back:** the near part's result, its points at one place
//!    joined (as the whole Boolean joins them; A's own were joined when
//!    prepared), put in place of the near part, packed. The near part's
//!    open edges lie outside the region, where nothing moved, so its points
//!    there are A's own and meet the far part exactly.
//!
//! Refused as the whole Boolean is: an operand with holes, or no cutter.

use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_mesh::history::History;
use werks_mesh::raw::{NOT_IN, RawMesh};

use crate::boolean::{Booleaned, DEGENERATE_DISTANCE, Operation, WELD_DISTANCE};
use crate::classify::{Far, Operands};
use crate::cut::Refused;
use crate::resolve::{Local, resolve_operands_local};

/// How far past the cutters' box the near part reaches, mm: well past the
/// tidy's reach round the cut lines (about 0.011 mm), so the near part's
/// open edges are never moved.
const MARGIN: f64 = 0.1;

/// Operand A, prepared once (see the module notes).
pub struct Prepared {
    /// A, packed.
    mesh: RawMesh,
    /// Whether A is closed.
    closed: bool,
    /// A's display triangles, three points each.
    tris: Vec<u32>,
    /// Each triangle's face.
    tri_face: Vec<u32>,
    /// Their BVH.
    bvh: TriangleBvh,
    /// A's size (its box's diagonal), mm.
    size: f64,
}

impl Prepared {
    /// Whether A is closed.
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// A, packed.
    pub fn mesh(&self) -> &RawMesh {
        &self.mesh
    }
}

/// Whether `mesh` is closed: every edge, points at one place as one, has a
/// face either side.
pub fn closed(mesh: &RawMesh) -> bool {
    let (place, _) = mesh.coincident_groups();
    let key = |a: u32, b: u32| (u64::from(a.min(b)) << 32) | u64::from(a.max(b));
    let mut sides: Vec<u64> = Vec::new();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c: Vec<u32> = mesh.face(f).iter().map(|&v| place[v as usize]).collect();
        for k in 0..c.len() {
            if c[k] != c[(k + 1) % c.len()] {
                sides.push(key(c[k], c[(k + 1) % c.len()]));
            }
        }
    }
    sides.sort_unstable();
    !sides.chunk_by(|a, b| a == b).any(|run| run.len() == 1)
}

/// The box round points `ps`.
fn box_of(ps: impl Iterator<Item = [f32; 3]>) -> (DVec3, DVec3) {
    ps.fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| {
            let q = DVec3::from_array(p.map(f64::from));
            (lo.min(q), hi.max(q))
        },
    )
}

/// Prepares operand `a` (see the module notes).
pub fn prepare(a: &RawMesh) -> Prepared {
    // A's points at one place joined once here, as the whole Boolean joins
    // them in its result; after this only the near part's need joining.
    let (welded, _) = a.compacted().welded();
    let mesh = welded.compacted();
    let closed = closed(&mesh);
    let mut tris = Vec::with_capacity(mesh.triangle_count() * 3);
    let mut tri_face = Vec::with_capacity(mesh.triangle_count());
    for f in 0..mesh.face_count() {
        let c = mesh.face(f);
        for i in 1..c.len() - 1 {
            tris.extend([c[0], c[i], c[i + 1]]);
            tri_face.push(f as u32);
        }
    }
    let bvh = TriangleBvh::build(mesh.positions(), &tris);
    let (lo, hi) = box_of(mesh.positions().iter().copied());
    let size = if mesh.vertex_count() == 0 {
        1.0
    } else {
        (hi - lo).length().max(1e-9)
    };
    Prepared {
        mesh,
        closed,
        tris,
        tri_face,
        bvh,
        size,
    }
}

/// The far part of A: its triangles' crossings along a ray.
struct FarPart<'a> {
    prepared: &'a Prepared,
    /// Each of A's triangles is in the far part.
    far: Vec<bool>,
    /// Hits closer than this to the one before are one crossing (a ray
    /// through an edge meets both faces there).
    step: f64,
}

impl Far for FarPart<'_> {
    fn count(&self, origin: DVec3, dir: DVec3) -> (i64, f64) {
        let p = self.prepared;
        let Some(d) = dir.try_normalize() else {
            return (0, f64::INFINITY);
        };
        let mut hits: Vec<(f64, u32)> = p
            .bvh
            .ray_hits(p.mesh.positions(), &p.tris, origin, d)
            .into_iter()
            .filter(|&(_, t)| self.far[t as usize])
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut count = 0i64;
        let mut last = f64::NEG_INFINITY;
        for &(at, t) in &hits {
            if at - last < self.step {
                continue;
            }
            last = at;
            let k = t as usize * 3;
            let [a, b, c] = [p.tris[k], p.tris[k + 1], p.tris[k + 2]]
                .map(|v| DVec3::from_array(p.mesh.positions()[v as usize].map(f64::from)));
            let n = (b - a).cross(c - a).dot(d);
            count += if n > 0.0 {
                1
            } else if n < 0.0 {
                -1
            } else {
                0
            };
        }
        (count, hits.first().map_or(f64::INFINITY, |h| h.0))
    }
}

/// A (prepared) with `cutters` by `operation`, worked near the cutters
/// only (see the module notes): the result, or why not.
pub fn boolean_local(
    prepared: &Prepared,
    cutters: &[&RawMesh],
    operation: Operation,
) -> Result<Booleaned, &'static str> {
    let Some((first, rest)) = cutters.split_first() else {
        return Err("Choose A Cutter");
    };
    if !prepared.closed {
        return Err(Refused::Open.reason());
    }
    // The cutters combined first (their Union), then applied once.
    let mut b = first.compacted();
    for c in rest {
        b = crate::boolean::boolean(&b, &[c], Operation::Union)?.mesh;
    }
    if !closed(&b) {
        return Err(Refused::Open.reason());
    }
    let a = &prepared.mesh;
    let (blo, bhi) = box_of(b.positions().iter().copied());
    let margin = MARGIN;
    let (lo, hi) = (blo - DVec3::splat(margin), bhi + DVec3::splat(margin));
    // The near part: A's faces whose boxes meet the region.
    let near: Vec<bool> = (0..a.face_count())
        .map(|f| {
            let (flo, fhi) = box_of(a.face(f).iter().map(|&v| a.positions()[v as usize]));
            flo.cmple(hi).all() && lo.cmple(fhi).all()
        })
        .collect();
    // The near part with the cutters, in one mesh, labelled by operand.
    let mut used = vec![u32::MAX; a.vertex_count()];
    let mut joined = RawMesh::new(a.name.clone());
    for (g, group) in a.vertex_groups().iter().enumerate() {
        joined.insert_vertex_group(g, group.name.clone());
        joined.set_vertex_group_locked(g, group.locked);
    }
    let mut corners = Vec::new();
    for f in (0..a.face_count()).filter(|&f| near[f]) {
        corners.clear();
        for &v in a.face(f) {
            if used[v as usize] == u32::MAX {
                used[v as usize] = joined.add_vertex(a.positions()[v as usize]);
                for (g, group) in a.vertex_groups().iter().enumerate() {
                    let w = group.weights[v as usize];
                    if w != NOT_IN {
                        joined.set_weight(g, used[v as usize] as usize, Some(w));
                    }
                }
            }
            corners.push(used[v as usize]);
        }
        joined.add_face(&corners);
    }
    let first_b = joined.face_count();
    crate::boolean::append(&mut joined, &b);
    let mut labels = vec![0u8; joined.face_count()];
    labels[first_b..].fill(1);
    let far = FarPart {
        prepared,
        far: prepared
            .tri_face
            .iter()
            .map(|&f| !near[f as usize])
            .collect(),
        step: (prepared.size * 1e-9).max(1e-12),
    };
    let keeps_far = operation != Operation::Intersect;
    let resolved = resolve_operands_local(
        &joined,
        Operands {
            labels: &labels,
            operation,
        },
        WELD_DISTANCE,
        DEGENERATE_DISTANCE,
        &Local {
            far: &far,
            far_after: keeps_far,
        },
    )?;
    History::default().apply(&mut joined, resolved.edit.clone());
    // The near part's result, its points at one place joined; those that
    // are A's points (by place: A's are each at their own) map back.
    let (part, _) = joined.welded();
    let bits = |p: [f32; 3]| p.map(|x| if x == 0.0 { 0 } else { x.to_bits() });
    let mut of_a: std::collections::HashMap<[u32; 3], u32> = std::collections::HashMap::new();
    for (v, &u) in used.iter().enumerate() {
        if u != u32::MAX {
            of_a.insert(bits(a.positions()[v]), v as u32);
        }
    }
    // The far part, kept or dropped whole, with the near part's result.
    let mut out = a.clone();
    for (f, &n) in near.iter().enumerate() {
        if n || !keeps_far {
            out.set_removed(f, true);
        }
    }
    let to: Vec<u32> = part
        .positions()
        .iter()
        .enumerate()
        .map(|(p, &q)| match of_a.get(&bits(q)) {
            Some(&v) => v,
            None => {
                let v = out.add_vertex(q);
                for (g, group) in part.vertex_groups().iter().enumerate() {
                    let w = group.weights[p];
                    if w != NOT_IN {
                        out.set_weight(g, v as usize, Some(w));
                    }
                }
                v
            }
        })
        .collect();
    for f in (0..part.face_count()).filter(|&f| part.is_live(f)) {
        corners.clear();
        corners.extend(part.face(f).iter().map(|&v| to[v as usize]));
        out.add_face(&corners);
    }
    let mut mesh = out.compacted();
    mesh.name = a.name.clone();
    Ok(Booleaned { mesh, resolved })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::boolean;
    use crate::testcheck::{faults, volume};

    /// A UV ball of radius `r` at `c`, triangles, closed.
    fn ball(r: f64, c: [f64; 3], rings: usize) -> RawMesh {
        let mut m = RawMesh::new("ball");
        let seg = rings * 2;
        let at = |th: f64, ph: f64| {
            [
                (c[0] + r * th.sin() * ph.cos()) as f32,
                (c[1] + r * th.sin() * ph.sin()) as f32,
                (c[2] + r * th.cos()) as f32,
            ]
        };
        let top = m.add_vertex(at(0.0, 0.0));
        for i in 1..rings {
            let th = std::f64::consts::PI * i as f64 / rings as f64;
            for j in 0..seg {
                m.add_vertex(at(th, std::f64::consts::TAU * j as f64 / seg as f64));
            }
        }
        let bottom = m.add_vertex(at(std::f64::consts::PI, 0.0));
        let v = |i: usize, j: usize| (1 + (i - 1) * seg + j % seg) as u32;
        for j in 0..seg {
            m.add_face(&[top, v(1, j), v(1, j + 1)]);
            m.add_face(&[bottom, v(rings - 1, j + 1), v(rings - 1, j)]);
            for i in 1..rings - 1 {
                m.add_face(&[v(i, j), v(i + 1, j), v(i + 1, j + 1)]);
                m.add_face(&[v(i, j), v(i + 1, j + 1), v(i, j + 1)]);
            }
        }
        m
    }

    /// A box from `lo` to `hi`, as quads split finely along X (`n` slices),
    /// so most of it lies far from a small cutter.
    fn long_box(lo: [f32; 3], hi: [f32; 3], n: usize) -> RawMesh {
        let mut m = RawMesh::new("bar");
        let x = |i: usize| lo[0] + (hi[0] - lo[0]) * i as f32 / n as f32;
        for i in 0..=n {
            for (y, z) in [
                (lo[1], lo[2]),
                (hi[1], lo[2]),
                (hi[1], hi[2]),
                (lo[1], hi[2]),
            ] {
                m.add_vertex([x(i), y, z]);
            }
        }
        for i in 0..n {
            let b = 4 * i as u32;
            for k in 0..4u32 {
                let j = (k + 1) % 4;
                m.add_face(&[b + k, b + j, b + 4 + j, b + 4 + k]);
            }
        }
        m.add_face(&[3, 2, 1, 0]);
        let t = 4 * n as u32;
        m.add_face(&[t, t + 1, t + 2, t + 3]);
        m
    }

    fn same(a: &RawMesh, b: &RawMesh) {
        assert_eq!(a.face_count(), b.face_count());
        assert_eq!(a.vertex_count(), b.vertex_count());
        assert!((volume(a) - volume(b)).abs() < 1e-6 * volume(a).abs().max(1.0));
        assert_eq!(faults(a)[..3], [0, 0, 0]);
    }

    #[test]
    fn near_the_cutter_gives_the_whole_booleans_result() {
        let bar = long_box([0.0, -2.0, -2.0], [40.0, 2.0, 2.0], 40);
        assert_eq!(faults(&bar)[..3], [0, 0, 0]);
        let prepared = prepare(&bar);
        assert!(prepared.closed());
        for cutter in [
            // Into the side.
            ball(1.5, [10.3, 2.0, 0.1], 12),
            // Wholly inside: a cavity.
            ball(1.0, [25.0, 0.0, 0.0], 10),
            // Off to one side, touching nothing.
            ball(1.0, [20.0, 10.0, 0.0], 8),
        ] {
            for op in Operation::ALL {
                let whole = boolean(&bar, &[&cutter], op).unwrap();
                let near = boolean_local(&prepared, &[&cutter], op).unwrap();
                same(&whole.mesh, &near.mesh);
                assert_eq!(whole.resolved.pairs, near.resolved.pairs);
            }
        }
    }

    #[test]
    fn coplanar_faces_cut_as_the_whole_boolean_does() {
        let bar = long_box([0.0, 0.0, 0.0], [40.0, 4.0, 4.0], 40);
        let prepared = prepare(&bar);
        // A cube sharing the bar's top face's plane.
        let cube = long_box([10.0, 1.0, 2.0], [12.0, 3.0, 4.0], 1);
        for op in Operation::ALL {
            let whole = boolean(&bar, &[&cube], op).unwrap();
            let near = boolean_local(&prepared, &[&cube], op).unwrap();
            same(&whole.mesh, &near.mesh);
        }
    }

    #[test]
    fn open_operands_and_no_cutter_are_refused() {
        let bar = long_box([0.0, -2.0, -2.0], [40.0, 2.0, 2.0], 10);
        let prepared = prepare(&bar);
        let mut open = ball(1.5, [10.0, 2.0, 0.0], 8);
        open.set_removed(0, true);
        assert_eq!(
            boolean_local(&prepared, &[&open], Operation::Difference).unwrap_err(),
            Refused::Open.reason()
        );
        assert!(boolean_local(&prepared, &[], Operation::Difference).is_err());
        let mut holed = bar.clone();
        holed.set_removed(3, true);
        let p = prepare(&holed);
        assert!(!p.closed());
        let b = ball(1.5, [10.0, 2.0, 0.0], 8);
        assert!(boolean_local(&p, &[&b], Operation::Union).is_err());
    }
}
