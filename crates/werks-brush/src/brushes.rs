//! SculptWerks — the brushes | v0.0.48 | Monday 14 December 2026
//!
//! What each brush does with one dab at one place (`engine.rs` gives the
//! place, the points within the radius and each point's share). Each
//! returns new places for points, worked out on every core; the engine
//! writes them.
//!
//! * **Draw** raises the surface along its area normal (the normal of the
//!   surface within the normal radius, turned toward the camera); Ctrl
//!   lowers it.
//! * **Clay** sets a plane at the area's centre and normal, raised a
//!   quarter of the radius plus the plane offset, and pulls the points
//!   below it up toward it, so hollows fill before peaks build (production
//!   notes §4.2); Ctrl sets it below and pushes the points above it down.
//!   The plane trim, when on, leaves points farther from the plane than it
//!   alone.
//! * **Smooth** moves each point toward the middle of its neighbours; a
//!   point on an open edge moves toward the middle of its neighbours along
//!   that edge, so open edges keep their line. Shift turns any brush into
//!   Smooth while held.
//! * **Mask** raises each point's mask toward 1 (Ctrl: toward 0).
//! * **Scene Project** (0.0.44) moves each point toward its place on the
//!   other objects (`project.rs`).
//!
//! The Clay family (0.0.10): **Clay Buildup** is Clay with a square tip,
//! Accumulate on; **Clay Strips** Clay with a square tip turned along the
//! stroke and the plane trim on; **Clay Tubes** pulls points from both sides
//! to the plane within the trim, round tip, Sphere falloff; **Clay Thumb**
//! presses toward the plane where the stroke began, tilted 20° down toward
//! the stroke's way, as a thumb pushed through clay (Ctrl tilts it back).
//!
//! The Displacement family: **Layer** raises each point along its normal as
//! the stroke began toward a set height (a part of the radius, times its
//! falloff) and never past it, however often the stroke passes; **Inflate**
//! moves each point along its own normal (Ctrl deflates); **Blob** raises
//! and swells outward from the centre; **Crease** cuts along the area
//! normal and pinches toward the stroke's line (Ctrl raises a ridge);
//! **Draw Sharp** is Draw with the falloff measured where points were when
//! the stroke began, so a groove's edge stays crisp, Sharp falloff;
//! **Dam Standard** is Crease with a full pinch and Sharp falloff.
//!
//! The Plane family: the area's plane, moved by the plane offset; **Flatten**
//! brings points toward it from both sides (Ctrl: away, more contrast);
//! **Fill** raises what is below it (Ctrl: deepens it); **Scrape** lowers
//! what is above it (Ctrl: raises the peaks); **Polish** flattens but holds
//! points on edges and creases, by their curvature; **Multiplane Scrape**
//! scrapes to two planes through the centre meeting at the set angle along
//! the stroke, cutting a bevelled ridge (Ctrl: a valley).
//!
//! Form and move, dab by dab (0.0.11; the capture brushes are in
//! `form.rs`): **Snake Hook** moves the points under the dab with the
//! pointer's move since the last dab, so the surface follows the pointer out
//! (with dynamic topology on it gains triangles as it goes), the pinch
//! drawing it in toward the stroke; **Nudge** pushes along the surface by
//! that move; **Thumb** does so and flattens toward the area's plane.
//!
//! The Smooth family: **Relax** moves each point toward its neighbours'
//! middle along the surface only, evening the triangles without changing
//! the form; with Slide on it slides the points along the stroke instead;
//! **Surface Smooth** is the HC Laplacian (Vollmer, Mencl and Müller,
//! 1999): each pass smooths, then pushes back by how far each point and its
//! neighbours have drifted from where they started, so the form keeps its
//! volume.
//!
//! **How much a dab does.** Each dab does a part of the brush's effect in
//! proportion to the spacing (the gains are for 10%), so a stroke builds
//! about the same whatever the spacing: a point a Draw stroke passes over
//! at full strength rises by about a fifth of the radius.

use rayon::prelude::*;
use werks_geom::DVec3;
use werks_surface::mesh::{SculptMesh, dvec};
use werks_surface::undo::StrokeLog;

use crate::engine::Ctx;
use crate::settings::{BrushKind, BrushSettings};

/// Draw: the height a dab adds at the centre, as a part of the radius, at
/// full strength and 10% spacing.
pub const DRAW_GAIN: f64 = 0.02;
/// Clay: the part of the way to the plane a dab moves a point at the
/// centre, at full strength and 10% spacing.
pub const CLAY_GAIN: f64 = 0.25;
/// Smooth: the part of the way to its neighbours' middle a dab moves a
/// point at the centre, at full strength and 10% spacing.
pub const SMOOTH_GAIN: f64 = 0.5;
/// Mask: the part of the way to full a dab takes a point's mask at the
/// centre, at full strength and 10% spacing.
pub const MASK_GAIN: f64 = 0.5;
/// How far above the area's centre Clay's plane sits, as a part of the
/// radius, before the plane offset.
const CLAY_LIFT: f64 = 0.25;
/// The plane brushes: the part of the way to the plane a dab moves a point
/// at the centre, at full strength and 10% spacing.
pub const PLANE_GAIN: f64 = 0.25;
/// Layer: the part of the way to its height a dab takes a point.
pub const LAYER_GAIN: f64 = 0.5;
/// Crease and Dam Standard: the part of the way to the stroke's line a dab
/// pinches a point at full pinch.
pub const PINCH_GAIN: f64 = 0.1;
/// Clay Thumb's tilt, degrees.
const THUMB_TILT: f64 = 20.0;

/// `f(i, points[i])` for every point, on every core.
pub fn par_map<T: Send>(points: &[u32], f: impl Fn(usize, u32) -> T + Sync) -> Vec<T> {
    points
        .par_iter()
        .enumerate()
        .map(|(i, &v)| f(i, v))
        .collect()
}

/// The new places of brush `kind`'s dab.
pub fn apply(kind: BrushKind, mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    match kind {
        BrushKind::Draw | BrushKind::Stamp | BrushKind::VectorDisplacement => draw(mesh, ctx),
        BrushKind::Clay => clay(mesh, ctx),
        BrushKind::Smooth => smooth(mesh, ctx),
        BrushKind::Grab | BrushKind::Mask => Vec::new(),
        BrushKind::ClayBuildup | BrushKind::ClayStrips => clay(mesh, ctx),
        BrushKind::ClayTubes => clay_tubes(mesh, ctx),
        BrushKind::ClayThumb => clay_thumb(mesh, ctx),
        BrushKind::Layer => layer(mesh, ctx),
        BrushKind::Inflate => inflate(mesh, ctx),
        BrushKind::Blob => blob(mesh, ctx),
        BrushKind::Crease | BrushKind::DamStandard => crease(mesh, ctx),
        BrushKind::DrawSharp => draw_sharp(mesh, ctx),
        BrushKind::Flatten => plane(mesh, ctx, Side::Both, 0.0),
        BrushKind::Fill => plane(mesh, ctx, Side::Below, 0.0),
        BrushKind::Scrape => plane(mesh, ctx, Side::Above, 0.0),
        BrushKind::Polish => plane(mesh, ctx, Side::Both, f64::from(ctx.settings.edge_hold)),
        BrushKind::MultiplaneScrape => multiplane(mesh, ctx),
        BrushKind::SnakeHook => snake_hook(mesh, ctx),
        BrushKind::Nudge => nudge(mesh, ctx, false),
        BrushKind::Thumb => nudge(mesh, ctx, true),
        BrushKind::Relax => relax(mesh, ctx),
        BrushKind::SurfaceSmooth => surface_smooth(mesh, ctx),
        BrushKind::ElasticGrab | BrushKind::Pose | BrushKind::Boundary | BrushKind::Rotate => {
            Vec::new()
        }
        // The volume brushes work on the field (`volume.rs`).
        BrushKind::Build
        | BrushKind::Muddy
        | BrushKind::VoxelClay
        | BrushKind::VolumeFill
        | BrushKind::Extrude
        | BrushKind::Spikes
        | BrushKind::Snake => Vec::new(),
        BrushKind::SceneProject => crate::project::scene_project(mesh, ctx),
    }
}

/// The area normal and centre of the surface within the normal radius of
/// `c`, turned toward the camera; from where points were at the stroke's
/// start unless Accumulate is on.
pub fn area(
    mesh: &SculptMesh,
    points: &[u32],
    c: DVec3,
    r: f64,
    forward: DVec3,
    s: &BrushSettings,
    log: &StrokeLog,
) -> (DVec3, DVec3) {
    let at = |v: u32| {
        if s.accumulate {
            mesh.at(v)
        } else {
            dvec(log.original(mesh, v))
        }
    };
    let reach = r * f64::from(s.normal_radius.clamp(0.05, 1.0));
    let near: Vec<u32> = points
        .iter()
        .copied()
        .filter(|&v| at(v).distance(c) <= reach)
        .collect();
    let near = if near.is_empty() {
        points.to_vec()
    } else {
        near
    };
    if near.is_empty() {
        return (-forward, c);
    }
    let (normal, centre) = near
        .par_iter()
        .map(|&v| {
            let n: DVec3 = mesh
                .point_triangles(v)
                .iter()
                .map(|&t| {
                    let [a, b, c] = mesh.triangle(t);
                    (at(b) - at(a)).cross(at(c) - at(a))
                })
                .sum();
            (n.normalize_or_zero(), at(v))
        })
        .reduce(
            || (DVec3::ZERO, DVec3::ZERO),
            |(n1, c1), (n2, c2)| (n1 + n2, c1 + c2),
        );
    let mut n = normal.normalize_or_zero();
    if n == DVec3::ZERO {
        n = -forward;
    } else if n.dot(forward) > 0.0 {
        n = -n;
    }
    (n, centre / near.len() as f64)
}

/// The area of a dab.
fn area_of(mesh: &SculptMesh, ctx: &Ctx) -> (DVec3, DVec3) {
    area(
        mesh,
        ctx.points,
        ctx.c,
        ctx.r,
        ctx.forward,
        ctx.settings,
        ctx.log,
    )
}

/// 1, or −1 with Ctrl.
fn sign(ctx: &Ctx) -> f64 {
    if ctx.invert { -1.0 } else { 1.0 }
}

/// Points moved by `f(i, v, p)`, those with a share only.
fn moved(
    mesh: &SculptMesh,
    ctx: &Ctx,
    f: impl Fn(usize, u32, DVec3) -> Option<DVec3> + Sync,
) -> Vec<(u32, DVec3)> {
    par_map(ctx.points, |i, v| {
        if ctx.share[i] <= 0.0 {
            return None;
        }
        f(i, v, mesh.at(v)).map(|p| (v, p))
    })
    .into_iter()
    .flatten()
    .collect()
}

/// Draw with a vector displacement map: the part of each pixel's vector a
/// dab moves a point, at full strength and 10% spacing.
pub const VDM_GAIN: f64 = 0.1;

fn draw(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, _) = area_of(mesh, ctx);
    if let Some((tip, right, up)) = ctx.tip
        && tip.is_vector()
    {
        let k = ctx.r * ctx.strength * (ctx.rate * VDM_GAIN).min(1.0) * sign(ctx);
        return moved(mesh, ctx, |i, _, p| {
            let o = p - ctx.c;
            let d = tip.vector(o.dot(right) / ctx.r, o.dot(up) / ctx.r);
            Some(p + (right * d.x + up * d.y + n * d.z) * (k * ctx.share[i]))
        });
    }
    let step = n * (ctx.r * ctx.strength * DRAW_GAIN * ctx.rate * sign(ctx));
    moved(mesh, ctx, |i, _, p| Some(p + step * ctx.share[i]))
}

fn clay(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, centre) = area_of(mesh, ctx);
    let sign = sign(ctx);
    let lift = ctx.r * (CLAY_LIFT + f64::from(ctx.settings.plane_offset)) * sign;
    let plane = centre + n * lift;
    let trim = ctx
        .settings
        .use_plane_trim
        .then(|| ctx.r * f64::from(ctx.settings.plane_trim));
    let pull = (ctx.strength * CLAY_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        // Distance below the plane (above it, inverted).
        let below = (plane - p).dot(n) * sign;
        if below <= 0.0 || trim.is_some_and(|t| below > t) {
            return None;
        }
        Some(p + n * (below * sign * (pull * ctx.share[i]).min(1.0)))
    })
}

fn clay_tubes(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, centre) = area_of(mesh, ctx);
    let sign = sign(ctx);
    let lift = ctx.r * (CLAY_LIFT + f64::from(ctx.settings.plane_offset)) * sign;
    let plane = centre + n * lift;
    let trim = ctx.r * f64::from(ctx.settings.plane_trim);
    let pull = (ctx.strength * CLAY_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        let off = (plane - p).dot(n);
        if off.abs() > trim {
            return None;
        }
        Some(p + n * (off * (pull * ctx.share[i]).min(1.0)))
    })
}

fn clay_thumb(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n0, centre0) = ctx.start;
    let along = if ctx.dir == DVec3::ZERO {
        n0.any_orthonormal_vector()
    } else {
        ctx.dir
    };
    let axis = along.cross(n0).normalize_or_zero();
    let tilt = THUMB_TILT.to_radians() * sign(ctx);
    let n = werks_geom::DMat3::from_axis_angle(axis, -tilt) * n0;
    // The plane through where the stroke began, moved to this dab.
    let q = ctx.c + n0 * (centre0 - ctx.c).dot(n0);
    let pull = (ctx.strength * PLANE_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        let off = (q - p).dot(n);
        Some(p + n * (off * (pull * ctx.share[i]).min(1.0)))
    })
}

/// Point `v`'s normal from where points were when the stroke began.
fn normal_at_start(mesh: &SculptMesh, log: &StrokeLog, v: u32) -> DVec3 {
    let at = |w: u32| dvec(log.original(mesh, w));
    mesh.point_triangles(v)
        .iter()
        .map(|&t| {
            let [a, b, c] = mesh.triangle(t);
            (at(b) - at(a)).cross(at(c) - at(a))
        })
        .sum::<DVec3>()
        .normalize_or_zero()
}

fn layer(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let height = ctx.r * f64::from(ctx.settings.height) * sign(ctx);
    let pull = (ctx.strength * LAYER_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, v, p| {
        let from = dvec(ctx.log.original(mesh, v));
        let mut on = normal_at_start(mesh, ctx.log, v);
        if on.dot(ctx.area.0) < 0.0 {
            on = -on;
        }
        let now = (p - from).dot(on);
        let goal = height * ctx.share[i];
        // Toward the goal, never past it, never back from beyond it.
        if goal.abs() <= now.abs() && goal.signum() == now.signum() {
            return None;
        }
        let next = now + (goal - now) * pull;
        Some(p + on * (next - now))
    })
}

fn inflate(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let h = ctx.r * ctx.strength * DRAW_GAIN * ctx.rate * sign(ctx);
    moved(mesh, ctx, |i, v, p| {
        Some(p + mesh.point_normal(v) * (h * ctx.share[i]))
    })
}

fn blob(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, _) = area_of(mesh, ctx);
    let h = ctx.r * ctx.strength * DRAW_GAIN * ctx.rate * sign(ctx);
    let swell = f64::from(ctx.settings.pinch) * 2.0 * h / ctx.r;
    moved(mesh, ctx, |i, _, p| {
        let o = p - ctx.c;
        let flat = o - n * o.dot(n);
        Some(p + (n * h + flat * swell) * ctx.share[i])
    })
}

fn crease(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, _) = area_of(mesh, ctx);
    let h = ctx.r * ctx.strength * DRAW_GAIN * ctx.rate * sign(ctx);
    let pinch = (f64::from(ctx.settings.pinch) * ctx.strength * PINCH_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        // Toward the stroke's line (toward the centre before it moves).
        let o = ctx.c - p;
        let mut toward = o - n * o.dot(n);
        if ctx.dir != DVec3::ZERO {
            toward -= ctx.dir * toward.dot(ctx.dir);
        }
        let w = ctx.share[i];
        Some(p - n * (h * w) + toward * (pinch * w))
    })
}

fn draw_sharp(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, _) = area_of(mesh, ctx);
    let step = n * (ctx.r * ctx.strength * DRAW_GAIN * ctx.rate * sign(ctx));
    moved(mesh, ctx, |i, v, p| {
        let now = ctx.settings.fade(p.distance(ctx.c) / ctx.r);
        if now <= 0.0 {
            return None;
        }
        let from = dvec(ctx.log.original(mesh, v));
        let then = ctx.settings.fade(from.distance(ctx.c) / ctx.r);
        Some(p + step * (ctx.share[i] * then / now))
    })
}

/// Which side of the plane a plane brush works on.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Both,
    Below,
    Above,
}

/// A plane brush: points on `side` of the area's plane toward it (Ctrl:
/// away); `hold` holds points on edges by their curvature (Polish).
fn plane(mesh: &SculptMesh, ctx: &Ctx, side: Side, hold: f64) -> Vec<(u32, DVec3)> {
    let (n, centre) = area_of(mesh, ctx);
    let q = centre + n * (ctx.r * f64::from(ctx.settings.plane_offset));
    let pull = (ctx.strength * PLANE_GAIN * ctx.rate).min(1.0);
    let trim = ctx
        .settings
        .use_plane_trim
        .then(|| ctx.r * f64::from(ctx.settings.plane_trim));
    ctx.points
        .par_iter()
        .enumerate()
        .map_init(Vec::new, |near, (i, &v)| {
            let w = ctx.share[i];
            if w <= 0.0 {
                return None;
            }
            let p = mesh.at(v);
            let off = (q - p).dot(n); // > 0: below the plane
            let works = match side {
                Side::Both => true,
                Side::Below => off > 0.0,
                Side::Above => off < 0.0,
            };
            if !works || trim.is_some_and(|t| off.abs() > t) {
                return None;
            }
            let held = if hold > 0.0 {
                1.0 - (crate::mask::concavity(mesh, v, near).abs() * 4.0 * hold).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let k = (pull * w * held).min(1.0);
            Some((
                v,
                if ctx.invert {
                    p - n * (off * k)
                } else {
                    p + n * (off * k)
                },
            ))
        })
        .flatten()
        .collect()
}

fn multiplane(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let (n, centre) = area_of(mesh, ctx);
    let along = if ctx.dir == DVec3::ZERO {
        n.any_orthonormal_vector()
    } else {
        ctx.dir
    };
    let side = n.cross(along).normalize_or_zero();
    // Each plane's normal turns from the area's toward its own side by half
    // of what the angle leaves of 180°; Ctrl turns them the other way.
    let phi = (180.0 - f64::from(ctx.settings.plane_angle).clamp(1.0, 179.0)).to_radians() / 2.0
        * sign(ctx);
    let q = centre + n * (ctx.r * f64::from(ctx.settings.plane_offset));
    let pull = (ctx.strength * PLANE_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        let s = if (p - q).dot(side) >= 0.0 { 1.0 } else { -1.0 };
        let m = n * phi.cos() + side * (s * phi.sin());
        let off = (q - p).dot(m);
        if off >= 0.0 {
            return None; // below its plane: left alone
        }
        Some(p + m * (off * (pull * ctx.share[i]).min(1.0)))
    })
}

fn snake_hook(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let pinch = (f64::from(ctx.settings.pinch) * PINCH_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        let w = ctx.share[i];
        let o = ctx.c - p;
        let toward = o - ctx.area.0 * o.dot(ctx.area.0);
        Some(p + ctx.drag * (w * ctx.strength) + toward * (pinch * w))
    })
}

fn nudge(mesh: &SculptMesh, ctx: &Ctx, flatten: bool) -> Vec<(u32, DVec3)> {
    let (n, centre) = ctx.area;
    let push = ctx.drag - n * ctx.drag.dot(n);
    let pull = (ctx.strength * PLANE_GAIN * ctx.rate).min(1.0);
    moved(mesh, ctx, |i, _, p| {
        let w = ctx.share[i];
        let mut q = p + push * (w * ctx.strength * 0.5);
        if flatten {
            q += n * ((centre - p).dot(n) * (pull * w).min(1.0));
        }
        Some(q)
    })
}

fn relax(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let pull = (ctx.strength * SMOOTH_GAIN * ctx.rate).min(1.0);
    let slide = ctx.settings.slide;
    ctx.points
        .par_iter()
        .enumerate()
        .map_init(Vec::new, |near, (i, &v)| {
            let w = ctx.share[i];
            if w <= 0.0 {
                return None;
            }
            let p = mesh.at(v);
            let n = mesh.point_normal(v);
            let along = |d: DVec3| d - n * d.dot(n);
            if slide {
                return Some((v, p + along(ctx.drag) * (w * ctx.strength * 0.5)));
            }
            let mid = neighbour_middle(mesh, v, near)?;
            Some((v, p + along(mid - p) * (pull * w).min(1.0)))
        })
        .flatten()
        .collect()
}

fn surface_smooth(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    use std::collections::HashMap;
    let alpha = f64::from(ctx.settings.hc_alpha.clamp(0.0, 1.0));
    let beta = f64::from(ctx.settings.hc_beta.clamp(0.0, 1.0));
    let passes = ctx.settings.passes.clamp(1, 20);
    let pull = (ctx.strength * SMOOTH_GAIN * ctx.rate * 2.0).min(1.0);
    // The points worked on: those under the dab and their neighbours.
    let mut near = Vec::new();
    let mut all: Vec<u32> = ctx.points.to_vec();
    for &v in ctx.points {
        mesh.neighbours(v, &mut near);
        all.extend_from_slice(&near);
    }
    all.sort_unstable();
    all.dedup();
    let mut now: HashMap<u32, DVec3> = all.iter().map(|&v| (v, mesh.at(v))).collect();
    let start: HashMap<u32, DVec3> = all
        .iter()
        .map(|&v| (v, dvec(ctx.log.original(mesh, v))))
        .collect();
    let share: HashMap<u32, f64> = ctx
        .points
        .iter()
        .zip(ctx.share)
        .map(|(&v, &w)| (v, (w * pull).min(1.0)))
        .collect();
    let at = |now: &HashMap<u32, DVec3>, w: u32| now.get(&w).copied().unwrap_or_else(|| mesh.at(w));
    for _ in 0..passes {
        // Smooth, and how far each point has drifted.
        let mut q: HashMap<u32, DVec3> = HashMap::new();
        let mut drift: HashMap<u32, DVec3> = HashMap::new();
        for &v in &all {
            let p = at(&now, v);
            mesh.neighbours(v, &mut near);
            let mid = if near.is_empty() {
                p
            } else {
                near.iter().map(|&w| at(&now, w)).sum::<DVec3>() / near.len() as f64
            };
            q.insert(v, mid);
            drift.insert(v, mid - (start[&v] * alpha + p * (1.0 - alpha)));
        }
        for (&v, &w) in &share {
            if w <= 0.0 {
                continue;
            }
            mesh.neighbours(v, &mut near);
            let around = if near.is_empty() {
                DVec3::ZERO
            } else {
                near.iter()
                    .map(|u| drift.get(u).copied().unwrap_or(DVec3::ZERO))
                    .sum::<DVec3>()
                    / near.len() as f64
            };
            let target = q[&v] - (drift[&v] * beta + around * (1.0 - beta));
            let p = now[&v];
            now.insert(v, p + (target - p) * w);
        }
    }
    share
        .keys()
        .map(|&v| (v, now[&v]))
        .filter(|&(v, p)| p != mesh.at(v))
        .collect()
}

/// A point's neighbours' middle; on an open edge, of its neighbours along
/// it. A point inside the surface has as many neighbours as triangles, so
/// only the others are looked at edge by edge.
pub fn neighbour_middle(mesh: &SculptMesh, v: u32, near: &mut Vec<u32>) -> Option<DVec3> {
    mesh.neighbours(v, near);
    let inside = near.len() == mesh.point_triangles(v).len();
    let along: Vec<u32> = if inside {
        Vec::new()
    } else {
        near.iter()
            .copied()
            .filter(|&w| mesh.edge_triangles(v, w) == 1)
            .collect()
    };
    let from: &[u32] = if along.is_empty() { near } else { &along };
    if from.is_empty() {
        return None;
    }
    Some(from.iter().map(|&w| mesh.at(w)).sum::<DVec3>() / from.len() as f64)
}

fn smooth(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, DVec3)> {
    let pull = (ctx.strength * SMOOTH_GAIN * ctx.rate).min(1.0);
    ctx.points
        .par_iter()
        .enumerate()
        .map_init(Vec::new, |near, (i, &v)| {
            let f = ctx.share[i];
            if f <= 0.0 {
                return None;
            }
            let p = mesh.at(v);
            let mid = neighbour_middle(mesh, v, near)?;
            Some((v, p + (mid - p) * (pull * f).min(1.0)))
        })
        .flatten()
        .collect()
}

/// The Mask brush: new mask values.
pub fn mask(mesh: &SculptMesh, ctx: &Ctx) -> Vec<(u32, f32)> {
    let target = if ctx.invert { 0.0 } else { 1.0 };
    let pull = (ctx.strength * MASK_GAIN * ctx.rate).min(1.0);
    par_map(ctx.points, |i, v| {
        let f = ctx.share[i];
        if f <= 0.0 {
            return None;
        }
        let m = f64::from(mesh.mask(v));
        Some((v, (m + (target - m) * (pull * f).min(1.0)) as f32))
    })
    .into_iter()
    .flatten()
    .collect()
}
