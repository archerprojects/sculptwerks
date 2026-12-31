//! SculptWerks — the Boolean operation | v0.0.40 | Wednesday 2 December 2026
//!
//! Union, Difference and Intersect of closed meshes, exact (production
//! notes §4.5, M09):
//!
//! 1. **The cutters are combined first**, then applied once: two or more
//!    are joined into one solid by their Union.
//! 2. **The operands are put into one mesh**, A's faces and points first,
//!    each face labelled by its operand. A keeps its name and vertex
//!    groups; B's points join no group.
//! 3. **Cut and judged** ([`resolve_operands`]): every crossing cut in
//!    exactly, each piece judged by its winding number in A and in B, and
//!    kept by the operation:
//!    - **Union** keeps the outside of both;
//!    - **Difference** keeps A outside B, plus B inside A, turned round;
//!    - **Intersect** keeps the inside of both.
//!
//!    Where faces of A and B lie on each other, A's alone is kept. Points
//!    are rounded to `f32` and the result cut again where rounding made new
//!    crossings, at most three rounds; a group of crossings that would not
//!    come out whole is left as it was and counted, so the result is never
//!    left non-manifold; short edges and slivers round the cut lines are
//!    tidied, and points at one place joined.
//! 4. **Refused** with the reason when an operand has holes (inside and
//!    outside are not defined across one).
//!
//! Every computation is `f64` or exact; the result is stored `f32`
//! (production notes §2 item 8).

use crate::classify::Operands;
use crate::resolve::{Resolved, resolve_operands};
use werks_mesh::history::History;
use werks_mesh::raw::RawMesh;

/// The Weld Distance of the tidy round the cut lines, mm.
pub const WELD_DISTANCE: f64 = crate::weld::DEFAULT_DISTANCE;
/// The Degenerate Distance of the tidy, mm.
pub const DEGENERATE_DISTANCE: f64 = crate::degenerate::DEFAULT_DISTANCE;

/// What a Boolean keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// The outside of both.
    Union,
    /// A outside B, and B inside A turned round.
    Difference,
    /// The inside of both.
    Intersect,
}

impl Operation {
    /// Every operation, in the panel's order.
    pub const ALL: [Operation; 3] = [
        Operation::Union,
        Operation::Difference,
        Operation::Intersect,
    ];

    /// Whether a place inside A (`a`) and inside B (`b`) is in the result.
    pub fn keeps(self, a: bool, b: bool) -> bool {
        match self {
            Operation::Union => a || b,
            Operation::Difference => a && !b,
            Operation::Intersect => a && b,
        }
    }

    /// The operation's name, as the panel shows it.
    pub fn name(self) -> &'static str {
        match self {
            Operation::Union => "Union",
            Operation::Difference => "Difference",
            Operation::Intersect => "Intersect",
        }
    }
}

/// A Boolean's result.
#[derive(Debug)]
pub struct Booleaned {
    /// The result: A's name and vertex groups, packed.
    pub mesh: RawMesh,
    /// What the cut and judging did.
    pub resolved: Resolved,
}

/// `a` with `cutters` by `operation`: the result, or why not.
pub fn boolean(
    a: &RawMesh,
    cutters: &[&RawMesh],
    operation: Operation,
) -> Result<Booleaned, &'static str> {
    let Some((first, rest)) = cutters.split_first() else {
        return Err("Choose A Cutter");
    };
    // The cutters combined first (their Union), then applied once.
    let mut b = first.compacted();
    for c in rest {
        b = pair(&b, c, Operation::Union)?.mesh;
    }
    let mut done = pair(a, &b, operation)?;
    done.mesh.name = a.name.clone();
    Ok(done)
}

/// `a` with `b` by `operation`.
fn pair(a: &RawMesh, b: &RawMesh, operation: Operation) -> Result<Booleaned, &'static str> {
    let mut joined = a.compacted();
    let first_b = joined.face_count();
    append(&mut joined, b);
    let mut labels = vec![0u8; joined.face_count()];
    labels[first_b..].fill(1);
    let resolved = resolve_operands(
        &joined,
        Operands {
            labels: &labels,
            operation,
        },
        WELD_DISTANCE,
        DEGENERATE_DISTANCE,
    )?;
    History::default().apply(&mut joined, resolved.edit.clone());
    // Points at one place joined, so the result is connected through them.
    let (mesh, _) = joined.welded();
    Ok(Booleaned {
        mesh: mesh.compacted(),
        resolved,
    })
}

/// Adds `other`'s live faces and the points they use to `mesh`; its vertex
/// groups are left behind.
pub(crate) fn append(mesh: &mut RawMesh, other: &RawMesh) {
    let other = other.compacted();
    let base = mesh.vertex_count() as u32;
    for p in other.positions() {
        mesh.add_vertex(*p);
    }
    for f in 0..other.face_count() {
        let c: Vec<u32> = other.face(f).iter().map(|&v| v + base).collect();
        mesh.add_face(&c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testcheck::{faults, volume, zero_area};
    use werks_mesh::statistics::statistics;

    /// A box `size` across, its floor's middle at `at`.
    fn cube(size: f32, at: [f32; 3]) -> RawMesh {
        let mut m = werks_mesh::test_meshes::quad_box(size);
        let moved: Vec<[f32; 3]> = m
            .positions()
            .iter()
            .map(|p| [p[0] + at[0], p[1] + at[1], p[2] + at[2]])
            .collect();
        for (i, p) in moved.into_iter().enumerate() {
            m.set_position(i, p);
        }
        m
    }

    /// A ball of `radius` round `c`, `rings` latitudes and twice as many
    /// longitudes, triangles.
    fn ball(radius: f64, c: [f64; 3], rings: usize) -> RawMesh {
        let mut m = RawMesh::new("ball");
        let seg = rings * 2;
        let at = |th: f64, ph: f64| {
            [
                (c[0] + radius * th.sin() * ph.cos()) as f32,
                (c[1] + radius * th.sin() * ph.sin()) as f32,
                (c[2] + radius * th.cos()) as f32,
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

    /// An upright cylinder of `radius` from `z0` to `z1` round the Z axis,
    /// `n` sides.
    fn cylinder(radius: f64, z0: f32, z1: f32, n: usize) -> RawMesh {
        let mut m = RawMesh::new("cylinder");
        for z in [z0, z1] {
            for j in 0..n {
                let a = std::f64::consts::TAU * j as f64 / n as f64;
                m.add_vertex([(radius * a.cos()) as f32, (radius * a.sin()) as f32, z]);
            }
        }
        let n32 = n as u32;
        let bottom: Vec<u32> = (0..n32).rev().collect();
        let top: Vec<u32> = (n32..2 * n32).collect();
        m.add_face(&bottom);
        m.add_face(&top);
        for j in 0..n32 {
            let k = (j + 1) % n32;
            m.add_face(&[j, k, n32 + k, n32 + j]);
        }
        m
    }

    fn run(a: &RawMesh, b: &RawMesh, op: Operation) -> RawMesh {
        let done = boolean(a, &[b], op).unwrap();
        assert_eq!(done.resolved.left, 0, "{op:?}: crossings left");
        assert_eq!(done.resolved.rounding_groups, 0, "{op:?}: rounding groups");
        assert_eq!(
            done.resolved.groups_skipped, 0,
            "{op:?}: groups left as they were"
        );
        done.mesh
    }

    /// Whether `v` is `want` to within the rounding of summing it.
    fn about(v: f64, want: f64) -> bool {
        (v - want).abs() <= 1e-9 * want.abs().max(1.0)
    }

    fn whole(m: &RawMesh, what: &str) {
        assert_eq!(
            faults(m),
            [0; 5],
            "{what}: crossings, open, over-shared, non-manifold points, flipped"
        );
        let z = zero_area(m);
        if z > 0 {
            let p = |v: u32| m.positions()[v as usize];
            for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
                let c: Vec<_> = m.face(f).iter().map(|&v| p(v)).collect();
                eprintln!("{what} face {f}: {c:?}");
                if f > 400 {
                    break;
                }
            }
        }
        assert_eq!(z, 0, "{what}: zero-area faces");
    }

    #[test]
    fn overlapping_boxes_each_operation() {
        let (a, b) = (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 5.0, 5.0]));
        // 1000 + 1000 − 125, 1000 − 125 and 125 mm³, exactly: every point
        // is on the half-mm grid.
        for (op, v) in [
            (Operation::Union, 1875.0),
            (Operation::Difference, 875.0),
            (Operation::Intersect, 125.0),
        ] {
            let m = run(&a, &b, op);
            whole(&m, op.name());
            assert!(about(volume(&m), v), "{op:?}: {}", volume(&m));
            assert_eq!(statistics(&m).shells, 1, "{op:?}");
            assert_eq!(m.name, a.name);
        }
    }

    #[test]
    fn coplanar_faces_cut_cleanly() {
        // B shares A's floor, roof and two sides' planes.
        let (a, b) = (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 0.0, 0.0]));
        for (op, v) in [
            (Operation::Union, 1500.0),
            (Operation::Difference, 500.0),
            (Operation::Intersect, 500.0),
        ] {
            let m = run(&a, &b, op);
            whole(&m, op.name());
            assert!(about(volume(&m), v), "{op:?}: {}", volume(&m));
            assert_eq!(statistics(&m).shells, 1, "{op:?}");
        }
        // Face to face: the wall between goes in a Union; A is left as it
        // was by a Difference; nothing is in both.
        let b = cube(10.0, [10.0, 0.0, 0.0]);
        let m = run(&a, &b, Operation::Union);
        whole(&m, "touching union");
        assert!(about(volume(&m), 2000.0) && statistics(&m).shells == 1);
        let m = run(&a, &b, Operation::Difference);
        whole(&m, "touching difference");
        assert!(about(volume(&m), 1000.0));
        let m = run(&a, &b, Operation::Intersect);
        assert_eq!(m.live_face_count(), 0);
    }

    #[test]
    fn a_cutter_wholly_inside_or_apart() {
        let (a, b) = (cube(20.0, [0.0; 3]), cube(10.0, [0.0, 0.0, 5.0]));
        let m = run(&a, &b, Operation::Difference);
        whole(&m, "cavity");
        assert!(
            about(volume(&m), 7000.0) && statistics(&m).shells == 2,
            "a cavity, faced inward"
        );
        let m = run(&a, &b, Operation::Union);
        assert!(about(volume(&m), 8000.0) && statistics(&m).shells == 1);
        let m = run(&a, &b, Operation::Intersect);
        assert!(about(volume(&m), 1000.0) && statistics(&m).shells == 1);
        // Apart: a Union keeps both, an Intersect nothing.
        let far = cube(10.0, [50.0, 0.0, 0.0]);
        let m = run(&a, &far, Operation::Union);
        assert!(about(volume(&m), 9000.0) && statistics(&m).shells == 2);
        assert_eq!(run(&a, &far, Operation::Intersect).live_face_count(), 0);
        assert!(about(volume(&run(&a, &far, Operation::Difference)), 8000.0));
    }

    #[test]
    fn a_ball_cut_by_a_cylinder() {
        let a = ball(10.0, [0.0, 0.0, 0.0], 24);
        let b = cylinder(4.0, -15.0, 15.0, 32);
        let (va, vb) = (volume(&a), volume(&b));
        let u = run(&a, &b, Operation::Union);
        let d = run(&a, &b, Operation::Difference);
        let i = run(&a, &b, Operation::Intersect);
        for (m, what) in [(&u, "union"), (&d, "difference"), (&i, "intersect")] {
            whole(m, what);
        }
        // Each part's volume adds up, to the rounding of the cut points.
        let (vu, vd, vi) = (volume(&u), volume(&d), volume(&i));
        assert!((vd + vi - va).abs() < 1e-3 * va, "{vd} + {vi} against {va}");
        assert!((vu - (va + vb - vi)).abs() < 1e-3 * vu, "{vu}");
        // The bore goes through: one shell, a ring.
        assert_eq!(statistics(&d).shells, 1);
    }

    #[test]
    fn the_operand_search_finds_the_same_crossings() {
        let cases = [
            (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 5.0, 5.0])),
            (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 0.0, 0.0])),
            (ball(10.0, [0.0; 3], 16), cylinder(4.0, -15.0, 15.0, 24)),
        ];
        for (a, b) in &cases {
            let mut j = a.compacted();
            let first_b = j.face_count();
            append(&mut j, b);
            let labels: Vec<u8> = (0..j.face_count())
                .map(|f| u8::from(f >= first_b))
                .collect();
            let all = crate::cut::cut(&j, None).unwrap();
            let across = crate::cut::cut_operands(&j, &labels, None, &[], None).unwrap();
            assert_eq!(across.pairs, all.pairs);
            assert_eq!(across.exact.len(), all.exact.len());
            assert_eq!(across.lines.len(), all.lines.len());
        }
    }

    #[test]
    fn several_cutters_are_combined_first() {
        let a = cube(20.0, [0.0; 3]);
        let b1 = cube(10.0, [10.0, 0.0, 5.0]);
        let b2 = cube(10.0, [15.0, 0.0, 5.0]);
        let done = boolean(&a, &[&b1, &b2], Operation::Difference).unwrap();
        whole(&done.mesh, "two cutters");
        // A notch 5 deep into the side, 10 × 10 across: 8000 − 500.
        assert!(about(volume(&done.mesh), 7500.0));
    }

    #[test]
    fn an_open_operand_is_refused_and_groups_are_kept() {
        let mut open = cube(10.0, [0.0; 3]);
        open.set_removed(0, true);
        let b = cube(10.0, [5.0, 5.0, 5.0]);
        assert!(boolean(&open, &[&b], Operation::Union).is_err());
        assert!(boolean(&b, &[&open], Operation::Union).is_err());
        assert_eq!(
            boolean(&b, &[], Operation::Union).unwrap_err(),
            "Choose A Cutter"
        );
        // A's group comes through; B's points are in none.
        let mut a = cube(10.0, [0.0; 3]);
        let g = a.insert_vertex_group(0, "top".into());
        for p in 0..a.vertex_count() {
            a.set_weight(g, p, Some(1.0));
        }
        let m = run(&a, &b, Operation::Union);
        assert_eq!(m.vertex_groups()[0].name, "top");
        let held = (0..m.vertex_count())
            .filter(|&p| m.vertex_groups()[0].weight(p).is_some())
            .count();
        assert!(
            held >= 7 && held < m.vertex_count(),
            "{held} of {}",
            m.vertex_count()
        );
    }
}
