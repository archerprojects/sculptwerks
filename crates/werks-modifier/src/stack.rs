//! SculptWerks — the modifier stack worked out | v0.0.43 | Monday 7 December 2026
//!
//! A stack runs top to bottom on a working copy of the object's mesh (its
//! live faces, the points they use, groups and mask; `common::start`),
//! never on the mesh itself (production notes §4.4):
//!
//! * [`evaluate`] — the stack's result for the canvas or for Export, each
//!   modifier taken when its toggle for that purpose is on;
//! * [`apply_one`] — one modifier alone on the mesh, for Apply (the result
//!   the stack shows when it is first);
//! * [`cage`] — the mesh's points as the modifiers up to the last with its
//!   cage toggle on leave them, for the select tools and weights, when
//!   every one of them only moves points;
//! * [`bind`] — the points as they reach a modifier, for Corrective
//!   Smooth's Bind.
//!
//! What a modifier could not do (no open edge for Screw, an image that will
//! not read, a rest shape that does not fit) is said in the notes and the
//! mesh passed on.

use werks_mesh::modifier::{Modifier, Values};
use werks_mesh::raw::RawMesh;

use crate::common::{shares, start};

/// Where a modifier's result goes: which of its toggles counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// The canvas.
    Canvas,
    /// Export.
    Export,
}

/// What a stack works about.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The object's origin, mm.
    pub origin: [f64; 3],
    /// The meshes of the objects its stack reads, by name: a Boolean's
    /// cutters (0.0.40), Shrinkwrap's and Surface Deform's target, Surface
    /// Array's source (0.0.41).
    pub objects: std::collections::HashMap<String, std::sync::Arc<RawMesh>>,
    /// Those objects' origins, mm.
    pub origins: std::collections::HashMap<String, [f64; 3]>,
}

/// The context of object `place` of `scene`: its origin and the meshes
/// (and origins) of the objects its stack names (each its own mesh, not its stack's
/// result); a name with no object, or the object itself, is left out.
pub fn context(scene: &werks_mesh::scene::Scene, place: usize) -> Context {
    let Some(o) = scene.objects.get(place) else {
        return Context::default();
    };
    let mut objects = std::collections::HashMap::new();
    let mut origins = std::collections::HashMap::new();
    for m in &o.modifiers {
        for name in m.values.objects() {
            if *name == o.mesh.name || objects.contains_key(name) {
                continue;
            }
            if let Some(c) = scene.objects.iter().find(|c| &c.mesh.name == name) {
                objects.insert(name.clone(), std::sync::Arc::new(c.mesh.clone()));
                origins.insert(name.clone(), c.origin);
            }
        }
    }
    Context {
        origin: o.origin,
        objects,
        origins,
    }
}

/// A stack's result.
#[derive(Debug, Clone)]
pub struct Evaluated {
    /// The mesh.
    pub mesh: RawMesh,
    /// What the modifiers could not do, for the bottom line.
    pub notes: Vec<String>,
}

/// Whether `m` is taken for `purpose`.
pub fn enabled(m: &Modifier, purpose: Purpose) -> bool {
    match purpose {
        Purpose::Canvas => m.canvas,
        Purpose::Export => m.export,
    }
}

/// Whether `stack` changes anything for `purpose`.
pub fn changes(stack: &[Modifier], purpose: Purpose) -> bool {
    stack.iter().any(|m| enabled(m, purpose))
}

/// `base` through `stack` for `purpose`.
pub fn evaluate(base: &RawMesh, stack: &[Modifier], ctx: &Context, purpose: Purpose) -> Evaluated {
    let mut mesh = start(base);
    let original = mesh.positions().to_vec();
    let mut notes = Vec::new();
    for m in stack.iter().filter(|m| enabled(m, purpose)) {
        mesh = run(mesh, m, ctx, &original, &mut notes);
    }
    mesh.name = base.name.clone();
    Evaluated { mesh, notes }
}

/// `base` through `m` alone, whatever its toggles: Apply.
pub fn apply_one(base: &RawMesh, m: &Modifier, ctx: &Context) -> Evaluated {
    let mesh = start(base);
    let original = mesh.positions().to_vec();
    let mut notes = Vec::new();
    let mut mesh = run(mesh, m, ctx, &original, &mut notes);
    mesh.name = base.name.clone();
    Evaluated { mesh, notes }
}

/// The points of `base` (all of them, in its own numbering) as the
/// canvas's modifiers up to the last with its cage toggle on leave them;
/// `None` when no modifier has it on, or one of them makes new geometry.
pub fn cage(base: &RawMesh, stack: &[Modifier], ctx: &Context) -> Option<Vec<[f32; 3]>> {
    let last = stack.iter().rposition(|m| m.cage && m.canvas)?;
    let run_of: Vec<&Modifier> = stack[..=last].iter().filter(|m| m.canvas).collect();
    if run_of.iter().any(|m| !m.values.keeps_points()) {
        return None;
    }
    let mut mesh = start(base);
    let original = mesh.positions().to_vec();
    let mut notes = Vec::new();
    for m in run_of {
        mesh = run(mesh, m, ctx, &original, &mut notes);
    }
    let mut out = base.positions().to_vec();
    for (k, &v) in base.packed_points().iter().enumerate() {
        out[v as usize] = mesh.positions()[k];
    }
    Some(out)
}

/// The points (in the working copy's numbering) as they reach the
/// modifier at `index` on the canvas: Corrective Smooth's Bind.
pub fn bind(base: &RawMesh, stack: &[Modifier], index: usize, ctx: &Context) -> Vec<[f32; 3]> {
    let upto = &stack[..index.min(stack.len())];
    evaluate(base, upto, ctx, Purpose::Canvas)
        .mesh
        .positions()
        .to_vec()
}

/// Surface Deform's Bind for the modifier at `index`: the points as they
/// reach it on the canvas, bound to its target; `None` with no target.
pub fn bind_surface(
    base: &RawMesh,
    stack: &[Modifier],
    index: usize,
    ctx: &Context,
) -> Option<werks_mesh::modifier::Binding> {
    let Values::SurfaceDeform(v) = &stack.get(index)?.values else {
        return None;
    };
    let target = ctx.objects.get(&v.target)?;
    let upto = &stack[..index];
    let at = evaluate(base, upto, ctx, Purpose::Canvas).mesh;
    Some(crate::surface_deform::bind(&at, target))
}

/// `mesh` through `m`.
fn run(
    mut mesh: RawMesh,
    m: &Modifier,
    ctx: &Context,
    original: &[[f32; 3]],
    notes: &mut Vec<String>,
) -> RawMesh {
    let share = |mesh: &RawMesh| shares(mesh, &m.limit, m.invert);
    match &m.values {
        Values::Mirror(v) => crate::mirror::mirror(&mesh, v, ctx.origin),
        Values::Array(v) => crate::array::array(&mesh, v),
        Values::Screw(v) => match crate::screw::screw(&mesh, v) {
            Some(out) => out,
            None => {
                notes.push(crate::screw::NO_OPEN_EDGES.into());
                mesh
            }
        },
        Values::SimpleDeform(v) => {
            let s = share(&mesh);
            crate::simple_deform::simple_deform(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::Displace(v) => {
            if v.refine_to > 0.0 {
                let s = share(&mesh);
                let (refined, stopped) = crate::displace::refine(&mesh, v.refine_to, s.as_deref());
                if stopped {
                    notes.push(crate::displace::REFINE_STOPPED.into());
                }
                mesh = refined;
            }
            let s = share(&mesh);
            crate::displace::displace(&mut mesh, v, s.as_deref(), notes);
            mesh
        }
        Values::Cast(v) => {
            let s = share(&mesh);
            crate::cast::cast(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::Warp(v) => {
            let s = share(&mesh);
            crate::cast::warp(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::Smooth(v) => {
            let s = share(&mesh);
            crate::corrective::smooth_modifier(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::LaplacianSmooth(v) => {
            let s = share(&mesh);
            crate::corrective::laplacian_smooth(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::Boolean(v) => match crate::boolean::run(&mesh, v, ctx) {
            Ok(out) => out,
            Err(why) => {
                notes.push(why);
                mesh
            }
        },
        Values::Shrinkwrap(v) => {
            let s = share(&mesh);
            crate::shrinkwrap::shrinkwrap(&mut mesh, v, ctx, s.as_deref(), notes);
            mesh
        }
        Values::SurfaceDeform(v) => {
            let s = share(&mesh);
            crate::surface_deform::surface_deform(&mut mesh, v, ctx, s.as_deref(), notes);
            mesh
        }
        Values::SurfaceArray(v) => {
            let s = share(&mesh);
            crate::surface_array::surface_array(&mesh, v, ctx, s.as_deref(), notes)
        }
        Values::RingBend(v) => crate::ring_bend::ring_bend(&mesh, v, notes),
        Values::Curve(v) => {
            let s = share(&mesh);
            crate::curve::curve(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::Lattice(v) => {
            let s = share(&mesh);
            crate::lattice::lattice(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::Hook(v) => {
            let s = share(&mesh);
            crate::hook::hook(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::SmoothByAngle(v) => {
            let s = share(&mesh);
            crate::normals::smooth_by_angle(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::WeightedNormal(v) => {
            let s = share(&mesh);
            crate::normals::weighted_normal(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::NormalEdit(v) => {
            let s = share(&mesh);
            crate::normals::normal_edit(&mut mesh, v, s.as_deref());
            mesh
        }
        Values::CorrectiveSmooth(v) => {
            let s = share(&mesh);
            crate::corrective::corrective_smooth(&mut mesh, v, original, s.as_deref(), notes);
            mesh
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::{closed, cube, sphere};
    use werks_mesh::modifier::{
        ArrayValues, Kind, Limit, MirrorValues, SimpleDeformValues, WarpValues,
    };

    fn ctx() -> Context {
        Context::default()
    }

    #[test]
    fn apply_matches_the_preview_point_for_point() {
        let base = sphere(10.0, 12, 16);
        for kind in werks_mesh::modifier::Kind::ALL {
            let mut m = Modifier::new(kind);
            if let Values::Warp(w) = &mut m.values {
                *w = WarpValues {
                    from: [10.0, 0.0, 0.0],
                    ..WarpValues::default()
                };
            }
            let stack = vec![m.clone()];
            let shown = evaluate(&base, &stack, &ctx(), Purpose::Canvas).mesh;
            let applied = apply_one(&base, &m, &ctx()).mesh;
            assert_eq!(shown, applied, "{}", kind.name());
        }
    }

    #[test]
    fn order_matters_and_toggles_count() {
        let base = cube(10.0);
        let twist = Modifier::with_values(
            Kind::SimpleDeform,
            Values::SimpleDeform(SimpleDeformValues {
                angle: 90.0,
                centre: [5.0, 5.0, 0.0],
                ..SimpleDeformValues::default()
            }),
        );
        let array = Modifier::with_values(
            Kind::Array,
            Values::Array(ArrayValues {
                count: 3,
                ..ArrayValues::default()
            }),
        );
        let ab = evaluate(
            &base,
            &[twist.clone(), array.clone()],
            &ctx(),
            Purpose::Canvas,
        );
        let ba = evaluate(
            &base,
            &[array.clone(), twist.clone()],
            &ctx(),
            Purpose::Canvas,
        );
        assert_eq!(ab.mesh.face_count(), ba.mesh.face_count());
        assert_ne!(ab.mesh.positions(), ba.mesh.positions());
        let mut off = array.clone();
        off.export = false;
        let exported = evaluate(&base, &[off.clone()], &ctx(), Purpose::Export);
        assert_eq!(exported.mesh.face_count(), 6);
        let shown = evaluate(&base, &[off], &ctx(), Purpose::Canvas);
        assert_eq!(shown.mesh.face_count(), 18);
    }

    #[test]
    fn a_group_weight_of_0_holds_points_and_the_cage_follows_deforms_only() {
        let mut base = crate::common::start(&cube(10.0));
        let g = base.insert_vertex_group(0, "top".into());
        for p in 0..base.vertex_count() {
            let w = if base.positions()[p][2] > 5.0 {
                1.0
            } else {
                0.0
            };
            base.set_weight(g, p, Some(w));
        }
        let mut warp = Modifier::with_values(
            Kind::Warp,
            Values::Warp(WarpValues {
                from: [5.0, 5.0, 5.0],
                to: [5.0, 5.0, 8.0],
                radius: 100.0,
                ..WarpValues::default()
            }),
        );
        warp.limit = Limit::Group { name: "top".into() };
        let out = evaluate(&base, &[warp.clone()], &ctx(), Purpose::Canvas).mesh;
        for p in 0..base.vertex_count() {
            if base.positions()[p][2] < 5.0 {
                assert_eq!(out.positions()[p], base.positions()[p]);
            } else {
                assert!(out.positions()[p][2] > base.positions()[p][2]);
            }
        }
        warp.cage = true;
        let cage = cage(&base, &[warp.clone()], &ctx()).unwrap();
        assert_eq!(cage, out.positions());
        let mirror = Modifier::with_values(Kind::Mirror, Values::Mirror(MirrorValues::default()));
        assert!(cage_none(&base, &[mirror, warp]));
        assert!(closed(&out));
    }

    fn cage_none(base: &RawMesh, stack: &[Modifier]) -> bool {
        cage(base, stack, &ctx()).is_none()
    }
}
