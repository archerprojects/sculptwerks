//! SculptWerks — the Boolean modifier | v0.0.41 | Thursday 3 December 2026
//!
//! Union, Difference (to start) or Intersect of the object with its
//! cutters, other objects named in the modifier, each cut with its own mesh
//! (Overwatch, Wednesday 2 December 2026; production notes §4.4, §4.5).
//! Exact, through `werks_boolean::local`: worked only near the cutters,
//! the object prepared once and kept here while it does not change, so a
//! cutter that moves or is sculpted updates fast.
//!
//! When the exact Boolean is refused (an operand has holes) or groups of
//! crossings would not come out whole, the object passes through uncut and
//! the reason is said ([`run`] gives it); Apply then asks whether to make it
//! through the volume, as Object Boolean does.

use std::sync::{Arc, Mutex, OnceLock};

use werks_boolean::boolean::Operation;
use werks_boolean::local::{Prepared, boolean_local, prepare};
use werks_mesh::modifier::{BooleanOperation, BooleanValues};
use werks_mesh::raw::RawMesh;

use crate::stack::Context;

/// The operation in the Boolean's own terms.
pub fn operation(o: BooleanOperation) -> Operation {
    match o {
        BooleanOperation::Union => Operation::Union,
        BooleanOperation::Difference => Operation::Difference,
        BooleanOperation::Intersect => Operation::Intersect,
    }
}

/// How many objects' preparations are kept.
const KEPT: usize = 4;

/// Objects prepared, newest last, by a fingerprint of their mesh.
type Cache = Vec<(u64, Arc<Prepared>)>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

/// A fingerprint of `mesh`'s points and faces.
pub(crate) fn fingerprint(mesh: &RawMesh) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |x: u64| {
        h ^= x;
        h = h.wrapping_mul(0x0000_0100_0000_01B3).rotate_left(7);
    };
    eat(mesh.vertex_count() as u64);
    eat(mesh.face_count() as u64);
    for p in mesh.positions() {
        eat(u64::from(p[0].to_bits()) | (u64::from(p[1].to_bits()) << 32));
        eat(u64::from(p[2].to_bits()));
    }
    for f in 0..mesh.face_count() {
        if mesh.is_live(f) {
            for &v in mesh.face(f) {
                eat(u64::from(v));
            }
        } else {
            eat(u64::MAX);
        }
    }
    for g in mesh.vertex_groups() {
        for w in &g.weights {
            eat(u64::from(w.to_bits()));
        }
    }
    h
}

/// `mesh` prepared, from the cache when it has not changed.
fn prepared(mesh: &RawMesh) -> Arc<Prepared> {
    let key = fingerprint(mesh);
    if let Ok(c) = cache().lock()
        && let Some((_, p)) = c.iter().find(|(k, _)| *k == key)
    {
        return p.clone();
    }
    let p = Arc::new(prepare(mesh));
    if let Ok(mut c) = cache().lock() {
        c.retain(|(k, _)| *k != key);
        c.push((key, p.clone()));
        if c.len() > KEPT {
            c.remove(0);
        }
    }
    p
}

/// `mesh` through the Boolean `v`, its cutters from `ctx`: the result, or
/// why it passes through.
pub fn run(mesh: &RawMesh, v: &BooleanValues, ctx: &Context) -> Result<RawMesh, String> {
    let cutters: Vec<&RawMesh> = v
        .cutters
        .iter()
        .filter_map(|name| ctx.objects.get(name).map(AsRef::as_ref))
        .collect();
    if cutters.is_empty() {
        return Err("Boolean: Choose A Cutter".into());
    }
    let p = prepared(mesh);
    let done = boolean_local(&p, &cutters, operation(v.operation))
        .map_err(|r| format!("Boolean: Not Exact: {r}"))?;
    if done.resolved.groups_skipped > 0 {
        return Err(format!(
            "Boolean: Not Exact: {} Groups Of Crossings Would Not Come Out Whole",
            done.resolved.groups_skipped
        ));
    }
    let mut out = done.mesh;
    out.name = mesh.name.clone();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{closed, cube, volume};

    fn ctx_with(name: &str, m: RawMesh) -> Context {
        let mut c = Context::default();
        c.objects.insert(name.into(), Arc::new(m));
        c
    }

    #[test]
    fn a_boolean_cuts_and_passes_through_with_its_reason() {
        let a = start(&cube(10.0));
        let mut b = start(&cube(4.0));
        crate::common::move_points(&mut b, None, |_, p| {
            p + werks_geom::DVec3::new(8.0, 3.0, 3.0)
        });
        let ctx = ctx_with("Cutter", b.clone());
        let v = BooleanValues {
            operation: BooleanOperation::Difference,
            cutters: vec!["Cutter".into()],
        };
        let out = run(&a, &v, &ctx).unwrap();
        assert!(closed(&out));
        // 1000 less the 2 × 4 × 4 corner inside.
        assert!((volume(&out) - 968.0).abs() < 1e-3, "{}", volume(&out));
        // Again, from the cache: the same.
        assert_eq!(run(&a, &v, &ctx).unwrap(), out);
        // No cutter, or an open one: through, with the reason.
        let none = BooleanValues {
            cutters: vec!["Gone".into()],
            ..v.clone()
        };
        assert!(
            run(&a, &none, &ctx)
                .unwrap_err()
                .contains("Choose A Cutter")
        );
        b.set_removed(0, true);
        let open = ctx_with("Cutter", b);
        assert!(run(&a, &v, &open).unwrap_err().contains("Holes"));
    }
}
