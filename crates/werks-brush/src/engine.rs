//! SculptWerks — the brush engine | v0.0.48 | Monday 14 December 2026
//!
//! A stroke from first touch to lift (production notes §4.2, §4.3):
//!
//! 1. **Samples** arrive in the window's physical pixels with their
//!    pressure, already calibrated and curved (`werks_input`); every sample
//!    the device sent, not one a frame.
//! 2. **The stabilizer** (when on) draws the stroke behind the pointer on a
//!    slack line (`werks_input::stabilizer`).
//! 3. **Dabs** are laid along it at the brush's spacing, a part of its
//!    radius on the screen, their positions and pressure interpolated from
//!    the samples on either side (`werks_input::spacing`).
//! 4. **Each dab** finds the surface under it by a ray through the spatial
//!    nodes; a dab off the surface does nothing. Its radius is the brush's,
//!    in millimetres there (a screen radius is turned to millimetres at the
//!    depth hit), times the pressure when pressure sets the size; its
//!    strength likewise.
//! 5. **Symmetry** (`symmetry.rs`): the dab is applied at each mirrored and
//!    turned copy of its place, its directions turned alike.
//! 6. **Dynamic topology**, when on and the mesh is all triangles, first
//!    splits, collapses and flips the edges under the dab toward the detail
//!    size (`werks_surface::dyntopo`); not under Grab or Mask.
//! 7. **Each point's share** of the dab: the falloff at its distance (for a
//!    square tip, the larger of its distances along and across the stroke
//!    in the area's plane), times
//!    one less its mask, times auto-masking (`automask.rs`); Front Faces
//!    Only leaves points facing away from the camera alone.
//! 8. **The brush** (`brushes.rs`) works out new places for the points on
//!    every core; they are written, each move noted for undo. The Mask
//!    brush sets the mask instead. With topology rake on, the points then
//!    slide along the surface to line their edges up with the stroke.
//!    With Shrinkwrap Mode on (0.0.44, `project.rs`), every point the brush
//!    moved is then put on the target at its Offset; so after each capture
//!    brush's move.
//! 9. **At the stroke's end** a node grown past twice its size is halved.
//!
//! **Stroke modes** (0.0.12): Space lays dabs at the spacing; Dots a dab
//! at every sample; Drag Dot one dab moved with the pointer; Drag Rect one
//! dab at the start, its radius the pointer's distance and its tip turned by
//! the pointer's direction as seen (from the view's right laid on the
//! surface, 0.0.48); Line dabs from the start straight to the
//! pointer. These three are laid again at each move from where the points
//! were at the start (so dynamic topology is off for them), and a single
//! dab does the brush's full effect ([`STAMP_RATE`]). Curve is laid by the
//! canvas along the curve through its points, as Space.
//!
//! **The tip** (`alpha.rs`): an alpha multiplies each point's share by its
//! height under the point, the image laid in the area's plane across the
//! brush's square (turned by the tip's angle, and with the stroke when set;
//! or tiled two radii wide, fixed to the scene). A vector displacement map
//! makes Draw move each point by its pixel's vector instead.
//!
//! **Capture brushes** (Grab, Elastic Grab, Rotate, Pose, Boundary;
//! `form.rs`) take their points where the stroke starts (at each symmetric
//! place) and move them with the pointer's move across the plane facing the
//! camera through the start; they follow every sample, not dabs, and add no
//! triangles. Snake Hook, Nudge and Thumb go dab by dab with the pointer's
//! move since the last dab ([`Ctx::drag`]).

use werks_geom::{DMat3, DVec3};
use werks_input::Sample;
use werks_input::spacing::{Dab, Spacer};
use werks_input::stabilizer::{Stabilizer, StabilizerSettings};
use werks_mesh::raw::RawMesh;
use werks_surface::mesh::{SculptMesh, fvec};
use werks_surface::undo::{Step, StrokeLog};

use crate::brushes;
use crate::settings::{BrushKind, BrushSettings, DetailSettings, RadiusUnit, StrokeMode};
use crate::symmetry::SymmetrySettings;

pub use crate::brushes::{CLAY_GAIN, DRAW_GAIN, MASK_GAIN, SMOOTH_GAIN};

/// The smallest part of the size pressure leaves.
const MIN_PRESSURE_SIZE: f32 = 0.05;

/// What a stroke needs of the canvas.
pub trait View {
    /// The ray through window position `(x, y)`, physical pixels: its
    /// origin and unit direction.
    fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3);
    /// Millimetres per physical pixel at point `at`.
    fn mm_per_pixel(&self, at: DVec3) -> f64;
    /// The camera's forward direction.
    fn forward(&self) -> DVec3;
}

/// What every stroke shares, whatever the brush.
#[derive(Debug, Clone, Default)]
pub struct StrokeSetup {
    /// The stabilizer.
    pub stabilizer: StabilizerSettings,
    /// Dynamic topology, when on.
    pub detail: Option<DetailSettings>,
    /// Symmetry.
    pub symmetry: SymmetrySettings,
    /// The brush's tip image, if any.
    pub tip: Option<std::sync::Arc<crate::alpha::Tip>>,
    /// Scene Project's targets, when it is the brush.
    pub targets: Option<std::sync::Arc<crate::project::Targets>>,
    /// Shrinkwrap Mode's target and values, when it is on.
    pub wrap: Option<(
        std::sync::Arc<crate::project::Targets>,
        werks_geom::project::Values,
    )>,
}

/// The part of a brush's effect one stamped dab does (Drag Dot, Drag
/// Rect): its full effect.
pub const STAMP_RATE: f64 = 10.0;

/// One dab at one place: what a brush works from.
pub struct Ctx<'a> {
    /// The centre, mm.
    pub c: DVec3,
    /// The radius, mm.
    pub r: f64,
    /// The strength after pressure, 0–1.
    pub strength: f64,
    /// The camera's forward direction, turned to this place.
    pub forward: DVec3,
    /// The points within the radius.
    pub points: &'a [u32],
    /// Each point's share: falloff, mask and auto-masking.
    pub share: &'a [f64],
    /// Ctrl held.
    pub invert: bool,
    /// The brush's settings.
    pub settings: &'a BrushSettings,
    /// The stroke's notes, for where points were at its start.
    pub log: &'a StrokeLog,
    /// The part of the brush's effect one dab does.
    pub rate: f64,
    /// The stroke's direction across the surface here, unit; zero before it
    /// has moved.
    pub dir: DVec3,
    /// The area normal and centre where the stroke began, at this place.
    pub start: (DVec3, DVec3),
    /// The area normal and centre under this dab.
    pub area: (DVec3, DVec3),
    /// The pointer's move since the last dab across the plane facing the
    /// camera through it, mm; zero at the first.
    pub drag: DVec3,
    /// The tip image, if any, and its right and up in the area's plane.
    pub tip: Option<(&'a crate::alpha::Tip, DVec3, DVec3)>,
    /// Scene Project's targets.
    pub targets: Option<&'a crate::project::Targets>,
}

/// A capture brush's take at one symmetric place.
struct Anchor {
    t: DMat3,
    cap: crate::form::Capture,
}

/// A stroke under way.
pub struct Stroke {
    kind: BrushKind,
    settings: BrushSettings,
    invert: bool,
    log: StrokeLog,
    stabilizer: Stabilizer,
    spacer: Spacer,
    transforms: Vec<DMat3>,
    anchors: Option<Vec<Anchor>>,
    dabs: Vec<Dab>,
    /// Where the last dab hit, and its radius in mm.
    last: Option<(DVec3, f64)>,
    /// Dabs applied.
    applied: usize,
    /// Dynamic topology, when on.
    detail: Option<DetailSettings>,
    /// The area normal and centre where the stroke began, per symmetric
    /// place.
    start_area: Vec<Option<(DVec3, DVec3)>>,
    /// The stroke's last direction across the screen's world, mm.
    dir: DVec3,
    /// Where a capture brush's stroke started.
    start: DVec3,
    /// The tip image.
    tip: Option<std::sync::Arc<crate::alpha::Tip>>,
    /// The first sample, for Drag Rect and Line.
    first: Sample,
    /// The spacing in pixels.
    spacing_px: f64,
    /// Drag Rect's radius in pixels and turn in degrees for the next dab.
    over: Option<(f64, f64)>,
    /// The part of the effect the next dab does, when not the spacing's.
    rate_over: Option<f64>,
    /// Scene Project's targets.
    targets: Option<std::sync::Arc<crate::project::Targets>>,
    /// Shrinkwrap Mode's target and values.
    wrap: Option<(
        std::sync::Arc<crate::project::Targets>,
        werks_geom::project::Values,
    )>,
}

impl Stroke {
    /// Starts a stroke of brush `kind` at sample `first`, if the surface is
    /// under it. `invert` is Ctrl held.
    pub fn start(
        mesh: &mut SculptMesh,
        view: &dyn View,
        kind: BrushKind,
        settings: &BrushSettings,
        invert: bool,
        setup: &StrokeSetup,
        first: Sample,
    ) -> Option<Self> {
        let (o, d) = view.ray(first.x, first.y);
        let hit = mesh.ray_cast(o, d)?;
        let px = match settings.unit {
            RadiusUnit::Screen => f64::from(settings.radius_px),
            RadiusUnit::Scene => {
                f64::from(settings.radius_mm) / view.mm_per_pixel(hit.point).max(1e-12)
            }
        };
        let spacing = (px * f64::from(settings.spacing) / 100.0).max(0.5);
        let transforms = setup.symmetry.transforms();
        let mut stroke = Self {
            kind,
            settings: settings.clone(),
            invert,
            log: StrokeLog::start(mesh),
            stabilizer: Stabilizer::new(setup.stabilizer),
            spacer: Spacer::new(spacing),
            start_area: vec![None; transforms.len()],
            dir: DVec3::ZERO,
            start: DVec3::ZERO,
            transforms,
            anchors: None,
            dabs: Vec::new(),
            last: None,
            applied: 0,
            detail: setup
                .detail
                .filter(|d| d.on && kind.changes_topology() && !settings.stroke.replaces()),
            tip: setup.tip.clone(),
            first,
            spacing_px: spacing,
            over: None,
            rate_over: None,
            targets: setup.targets.clone(),
            wrap: if kind.paints_mask() || kind.is_volume() {
                None
            } else {
                setup.wrap.clone()
            },
        };
        stroke.stabilizer.start([first.x, first.y]);
        if kind.captures() {
            let radius = stroke.radius_at(view, hit.point, first.pressure);
            let forward = view.forward();
            let mut anchors = Vec::new();
            for i in 0..stroke.transforms.len() {
                let t = stroke.transforms[i];
                let c = t * hit.point;
                let points = stroke.gather(mesh, c, radius, t * forward);
                let share = stroke.shares(mesh, i, &points, c, radius, t * forward, None, None);
                let pairs: Vec<(u32, f64)> = points.into_iter().zip(share).collect();
                let cap = crate::form::capture(
                    kind,
                    mesh,
                    c,
                    radius,
                    t * forward,
                    &stroke.settings,
                    &pairs,
                );
                anchors.push(Anchor { t, cap });
            }
            stroke.anchors = Some(anchors);
            stroke.start = hit.point;
            stroke.last = Some((hit.point, radius));
        } else {
            stroke.push(mesh, view, first);
        }
        Some(stroke)
    }

    /// The brush.
    pub fn kind(&self) -> BrushKind {
        self.kind
    }

    /// Where the last dab hit and its radius, mm.
    pub fn last(&self) -> Option<(DVec3, f64)> {
        self.last
    }

    /// Dabs applied so far.
    pub fn applied(&self) -> usize {
        self.applied
    }

    /// Takes sample `s` (pressure calibrated and curved).
    pub fn push(&mut self, mesh: &mut SculptMesh, view: &dyn View, s: Sample) {
        let steady = self.stabilizer.follow([s.x, s.y]);
        let mut s = s;
        s.x = steady[0];
        s.y = steady[1];
        if let Some(mut anchors) = self.anchors.take() {
            self.drag(mesh, view, &mut anchors, s);
            self.anchors = Some(anchors);
            return;
        }
        let at = |s: &Sample| Dab {
            x: s.x,
            y: s.y,
            pressure: s.pressure,
            tilt: s.tilt,
        };
        match self.settings.stroke {
            StrokeMode::Space | StrokeMode::Curve => {
                let mut dabs = std::mem::take(&mut self.dabs);
                dabs.clear();
                self.spacer.push(s, &mut dabs);
                for d in &dabs {
                    self.dab(mesh, view, d);
                }
                self.dabs = dabs;
            }
            StrokeMode::Dots => self.dab(mesh, view, &at(&s)),
            StrokeMode::DragDot => {
                self.revert(mesh);
                self.rate_over = Some(STAMP_RATE);
                self.dab(mesh, view, &at(&s));
            }
            StrokeMode::DragRect => {
                self.revert(mesh);
                let (dx, dy) = (s.x - self.first.x, s.y - self.first.y);
                // Screen y runs down; the turn is anticlockwise as seen.
                self.over = Some((dx.hypot(dy), (-dy).atan2(dx).to_degrees()));
                self.rate_over = Some(STAMP_RATE);
                let first = self.first;
                self.dab(mesh, view, &at(&first));
            }
            StrokeMode::Line => {
                self.revert(mesh);
                let mut spacer = Spacer::new(self.spacing_px);
                let mut dabs = Vec::new();
                spacer.push(self.first, &mut dabs);
                spacer.push(s, &mut dabs);
                for d in &dabs {
                    self.dab(mesh, view, d);
                }
            }
        }
    }

    /// Puts every point and mask the stroke changed back where it began
    /// (the stroke laid again from the start).
    fn revert(&mut self, mesh: &mut SculptMesh) {
        let mut moved = Vec::new();
        for (v, p) in self.log.originals() {
            mesh.move_point(v, p, &mut self.log);
            moved.push(v);
        }
        mesh.touch_points(&moved);
        for (v, m) in self.log.mask_originals() {
            mesh.set_mask(v, m, &mut self.log);
        }
        self.last = None;
    }

    /// The stroke's end: its changes carried to `raw` (the mesh `mesh` was
    /// made from), and the undo step.
    pub fn finish(self, mesh: &mut SculptMesh, raw: &mut RawMesh) -> Step {
        werks_surface::convert::carry(mesh, &self.log, raw);
        mesh.tighten();
        werks_surface::nodes::split_full(mesh);
        self.log.finish(mesh)
    }

    /// The radius in mm at `at` for `pressure`.
    fn radius_at(&self, view: &dyn View, at: DVec3, pressure: f32) -> f64 {
        dab_radius(&self.settings, view, at, pressure)
    }

    /// The part of a brush's full effect one dab does.
    fn rate(&self) -> f64 {
        dab_rate(&self.settings)
    }

    /// The points within `r` of `c`, less those facing away under Front
    /// Faces Only.
    fn gather(&self, mesh: &mut SculptMesh, c: DVec3, r: f64, forward: DVec3) -> Vec<u32> {
        let points = mesh.points_near(c, r);
        if self.settings.front_faces_only {
            points
                .into_iter()
                .filter(|&v| mesh.point_normal(v).dot(forward) <= 0.0)
                .collect()
        } else {
            points
        }
    }

    /// Each point's share at symmetric place `place`: falloff, mask (not
    /// for the Mask brush) and auto-masking.
    #[allow(clippy::too_many_arguments)]
    fn shares(
        &mut self,
        mesh: &SculptMesh,
        place: usize,
        points: &[u32],
        c: DVec3,
        r: f64,
        forward: DVec3,
        square: Option<(DVec3, DVec3)>,
        tip: Option<(&crate::alpha::Tip, DVec3, DVec3)>,
    ) -> Vec<f64> {
        let s = &self.settings;
        if self.start_area[place].is_none() {
            self.start_area[place] = Some(brushes::area(mesh, points, c, r, forward, s, &self.log));
        }
        let start = self.start_area[place].map(|(n, _)| n);
        let auto = crate::automask::AutoMask::new(mesh, points, c, s, start);
        let masks = !self.kind.paints_mask();
        crate::brushes::par_map(points, |i, v| {
            let p = mesh.at(v);
            let d = match square {
                Some((along, across)) => {
                    let o = p - c;
                    o.dot(along).abs().max(o.dot(across).abs())
                }
                None => p.distance(c),
            };
            let mut w = s.fade(d / r);
            if w <= 0.0 {
                return 0.0;
            }
            if masks {
                w *= 1.0 - f64::from(mesh.mask(v));
            }
            if let Some((tip, right, up)) = tip {
                let (u, t) = if s.alpha_tiled {
                    let wrap = |x: f64| (x + 1.0).rem_euclid(2.0) - 1.0;
                    (wrap(p.dot(right) / r), wrap(p.dot(up) / r))
                } else {
                    let o = p - c;
                    (o.dot(right) / r, o.dot(up) / r)
                };
                w *= tip.height(u, t);
            }
            w * auto.factor(mesh, i, v)
        })
    }

    /// One dab.
    fn dab(&mut self, mesh: &mut SculptMesh, view: &dyn View, d: &Dab) {
        let (o, dir) = view.ray(d.x, d.y);
        let Some(hit) = mesh.ray_cast(o, dir) else {
            return;
        };
        let over = self.over.take();
        let rate = self.rate_over.take().unwrap_or_else(|| self.rate());
        let radius = match over {
            Some((px, _)) => px * view.mm_per_pixel(hit.point),
            None => self.radius_at(view, hit.point, d.pressure),
        };
        let turn = over.map_or(0.0, |(_, a)| a);
        // Drag Rect turns the tip from the view's right as seen, laid on
        // the surface, so it follows the drag (0.0.48).
        let screen_right = over.and_then(|_| {
            let a = plane_move(view, hit.point, d.x, d.y)?;
            let b = plane_move(view, hit.point, d.x + 1.0, d.y)?;
            (b - a).try_normalize()
        });
        let before = self.last.map(|(p, _)| p);
        let drag = before
            .and_then(|b| plane_move(view, b, d.x, d.y))
            .unwrap_or(DVec3::ZERO);
        if let Some(b) = before
            && hit.point.distance(b) > 1e-9
        {
            self.dir = hit.point - b;
        }
        let strength = dab_strength(&self.settings, d.pressure);
        self.last = Some((hit.point, radius));
        if radius <= 0.0 || strength <= 0.0 {
            return;
        }
        let forward = view.forward();
        let edge = self
            .detail
            .filter(|_| mesh.is_triangulated())
            .map(|detail| detail.edge(radius, view.mm_per_pixel(hit.point)));
        for place in 0..self.transforms.len() {
            let t = self.transforms[place];
            let c = t * hit.point;
            let fwd = t * forward;
            if let Some(edge) = edge {
                let touched = werks_surface::dyntopo::remesh(mesh, c, radius, edge, &mut self.log);
                mesh.touch_points(&touched);
            }
            let tip = self.tip.clone();
            let square = self.settings.square;
            let wide = square || tip.as_ref().is_some_and(|t| t.is_vector());
            let reach = if wide {
                radius * std::f64::consts::SQRT_2
            } else {
                radius
            };
            let points = self.gather(mesh, c, reach, fwd);
            if points.is_empty() {
                continue;
            }
            // The stroke's direction in the area's plane here.
            let area = brushes::area(mesh, &points, c, radius, fwd, &self.settings, &self.log);
            let n = area.0;
            let mut along = t * self.dir;
            along -= n * along.dot(n);
            let along = along.normalize_or_zero();
            let frame = square.then(|| {
                let a = if along == DVec3::ZERO {
                    n.any_orthonormal_vector()
                } else {
                    along
                };
                (a, n.cross(a))
            });
            // The tip's right and up in the area's plane.
            let tip_frame = tip.as_deref().map(|tip| {
                let base = if let Some(r) = screen_right {
                    t * r
                } else if self.settings.alpha_follow && along != DVec3::ZERO {
                    along
                } else {
                    t * n.any_orthonormal_vector()
                };
                let base = (base - n * base.dot(n)).normalize_or(n.any_orthonormal_vector());
                let q = werks_geom::DQuat::from_axis_angle(
                    n,
                    (f64::from(self.settings.alpha_angle) + turn).to_radians(),
                );
                let right = q * base;
                (tip, right, n.cross(right))
            });
            let share = self.shares(mesh, place, &points, c, radius, fwd, frame, tip_frame);
            let start = self.start_area[place].unwrap_or((n, c));
            let ctx = Ctx {
                c,
                r: radius,
                strength,
                forward: fwd,
                points: &points,
                share: &share,
                invert: self.invert,
                settings: &self.settings,
                log: &self.log,
                rate,
                dir: along,
                start,
                area,
                drag: t * drag,
                tip: tip_frame,
                targets: self.targets.as_deref(),
            };
            if self.kind.paints_mask() {
                let values = brushes::mask(mesh, &ctx);
                for (v, m) in values {
                    mesh.set_mask(v, m, &mut self.log);
                }
                continue;
            }
            let moves = brushes::apply(self.kind, mesh, &ctx);
            let moved: Vec<u32> = moves.iter().map(|&(v, _)| v).collect();
            for (v, p) in moves {
                mesh.move_point(v, fvec(p), &mut self.log);
            }
            mesh.touch_points(&moved);
            if let Some((target, values)) = &self.wrap {
                let wrapped = crate::project::wrap(mesh, &moved, target, values, &mut self.log);
                mesh.touch_points(&wrapped);
            }
            if let Some(detail) = self.detail
                && detail.rake > 0.0
                && let Some(from) = before
            {
                let dir = t * (hit.point - from);
                let settings = &self.settings;
                let raked = werks_surface::dyntopo::rake(
                    mesh,
                    &points,
                    dir,
                    f64::from(detail.rake.clamp(0.0, 1.0)) * 0.5,
                    |p| settings.fade(p.distance(c) / radius),
                    &mut self.log,
                );
                mesh.touch_points(&raked);
            }
        }
        self.applied += 1;
    }

    /// A capture brush: its points follow sample `s` across the plane
    /// facing the camera through the start, at each symmetric place the
    /// move turned alike.
    fn drag(&mut self, mesh: &mut SculptMesh, view: &dyn View, anchors: &mut [Anchor], s: Sample) {
        let Some(delta) = plane_move(view, self.start, s.x, s.y) else {
            return;
        };
        let forward = view.forward();
        let mut moved = Vec::new();
        for a in anchors.iter_mut() {
            let pull = crate::form::Pull {
                delta: a.t * delta,
                forward: a.t * forward,
                settings: &self.settings,
                invert: self.invert,
            };
            for (v, p) in crate::form::follow(&mut a.cap, mesh, &pull) {
                mesh.move_point(v, fvec(p), &mut self.log);
                moved.push(v);
            }
        }
        mesh.touch_points(&moved);
        if let Some((target, values)) = &self.wrap {
            let wrapped = crate::project::wrap(mesh, &moved, target, values, &mut self.log);
            mesh.touch_points(&wrapped);
        }
        if let Some((_, r)) = self.last {
            self.last = Some((self.start + delta, r));
        }
        self.applied += 1;
    }
}

/// A dab's radius in mm at `at` for `pressure`: the brush's, a screen
/// radius turned to millimetres there, times the pressure when pressure
/// sets the size. Shared by the volume brushes (`volume.rs`).
pub(crate) fn dab_radius(
    settings: &BrushSettings,
    view: &dyn View,
    at: DVec3,
    pressure: f32,
) -> f64 {
    let r = match settings.unit {
        RadiusUnit::Screen => f64::from(settings.radius_px) * view.mm_per_pixel(at),
        RadiusUnit::Scene => f64::from(settings.radius_mm),
    };
    if settings.pressure_size {
        r * f64::from(pressure.clamp(MIN_PRESSURE_SIZE, 1.0))
    } else {
        r
    }
}

/// A dab's strength for `pressure`: the brush's, times the pressure when
/// pressure sets the strength.
pub(crate) fn dab_strength(settings: &BrushSettings, pressure: f32) -> f64 {
    f64::from(settings.strength)
        * if settings.pressure_strength {
            f64::from(pressure.clamp(0.0, 1.0))
        } else {
            1.0
        }
}

/// The part of a brush's full effect one dab does, by its spacing.
pub(crate) fn dab_rate(settings: &BrushSettings) -> f64 {
    (f64::from(settings.spacing) / 100.0 * 10.0).clamp(0.01, 10.0)
}

/// Where the ray through `(x, y)` meets the plane facing the camera through
/// `through`, less `through`.
pub(crate) fn plane_move(view: &dyn View, through: DVec3, x: f64, y: f64) -> Option<DVec3> {
    let (o, dir) = view.ray(x, y);
    let n = view.forward();
    let den = dir.dot(n);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (through - o).dot(n) / den;
    Some(o + dir * t - through)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symmetry::SymmetrySettings;
    use werks_mesh::test_meshes::wavy_surface;
    use werks_surface::convert::from_raw;

    /// A view straight down the −Z axis, 0.1 mm a pixel, pixel (0, 0) over
    /// the origin, y down the screen toward −Y.
    struct Down;

    impl View for Down {
        fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
            (DVec3::new(x * 0.1, -y * 0.1, 100.0), DVec3::NEG_Z)
        }
        fn mm_per_pixel(&self, _: DVec3) -> f64 {
            0.1
        }
        fn forward(&self) -> DVec3 {
            DVec3::NEG_Z
        }
    }

    /// A flat 200 mm square of about `n` triangles at z = 0.
    fn flat(n: usize) -> (RawMesh, SculptMesh) {
        let mut raw = wavy_surface(n);
        for i in 0..raw.vertex_count() {
            let p = raw.positions()[i];
            raw.set_position(i, [p[0], p[1], 0.0]);
        }
        let m = from_raw(&raw);
        (raw, m)
    }

    fn sample(x: f64, y: f64) -> Sample {
        Sample {
            x,
            y,
            pressure: 1.0,
            buttons: 1,
            ..Sample::default()
        }
    }

    fn line(kind: BrushKind, settings: &BrushSettings, invert: bool, m: &mut SculptMesh) -> Stroke {
        let mut s = Stroke::start(
            m,
            &Down,
            kind,
            settings,
            invert,
            &StrokeSetup {
                detail: None,
                ..StrokeSetup::default()
            },
            sample(-200.0, 0.0),
        )
        .expect("on the surface");
        for i in -199..=200 {
            s.push(m, &Down, sample(f64::from(i), 0.0));
        }
        s
    }

    #[test]
    fn draw_raises_only_under_the_brush_and_undoes() {
        let (mut raw, mut m) = flat(20_000);
        let settings = BrushSettings::for_kind(BrushKind::Draw);
        let stroke = line(BrushKind::Draw, &settings, false, &mut m);
        assert!(stroke.applied() > 50);
        let step = stroke.finish(&mut m, &mut raw);
        let r = 5.0; // 50 px at 0.1 mm
        let mut raised = 0;
        for v in 0..m.point_count() as u32 {
            let p = m.at(v);
            // Distance from the stroke's line, x from −20 to 20 mm.
            let off =
                DVec3::new(p.x.clamp(-20.0, 20.0), 0.0, 0.0).distance(DVec3::new(p.x, p.y, 0.0));
            if p.z > 1e-6 {
                raised += 1;
                assert!(off < r + 1e-6, "raised outside the brush: {p}");
            }
            assert!(p.z >= -1e-9, "nothing lowered");
        }
        assert!(raised > 20);
        // The middle of the line rises by about the expected height.
        let top = (0..m.point_count() as u32)
            .map(|v| m.at(v).z)
            .fold(0.0, f64::max);
        assert!(top > 0.1 && top < r, "{top}");
        // Raw mesh follows.
        let rv = raw
            .positions()
            .iter()
            .map(|p| f64::from(p[2]))
            .fold(0.0, f64::max);
        assert!((rv - top).abs() < 1e-5);
        let mut strokes = werks_surface::undo::Strokes::default();
        assert!(strokes.push(step));
        assert!(strokes.undo(&mut m, &mut raw));
        assert!(raw.positions().iter().all(|p| p[2] == 0.0));
    }

    #[test]
    fn ctrl_draw_lowers_and_clay_fills_toward_a_plane() {
        let (mut raw, mut m) = flat(20_000);
        let settings = BrushSettings::for_kind(BrushKind::Draw);
        line(BrushKind::Draw, &settings, true, &mut m).finish(&mut m, &mut raw);
        let low = (0..m.point_count() as u32)
            .map(|v| m.at(v).z)
            .fold(0.0, f64::min);
        assert!(low < -0.1);
        // Clay on the flat: the plane sits a quarter radius up, and no point
        // passes it.
        let (mut raw, mut m) = flat(20_000);
        let clay = BrushSettings::for_kind(BrushKind::Clay);
        line(BrushKind::Clay, &clay, false, &mut m).finish(&mut m, &mut raw);
        let top = (0..m.point_count() as u32)
            .map(|v| m.at(v).z)
            .fold(0.0, f64::max);
        assert!(top > 0.05 && top <= 5.0 * 0.25 + 1e-6, "{top}");
    }

    #[test]
    fn smooth_evens_a_bump_and_grab_moves_with_the_pointer() {
        let (mut raw, mut m) = flat(20_000);
        let draw = BrushSettings::for_kind(BrushKind::Draw);
        line(BrushKind::Draw, &draw, false, &mut m).finish(&mut m, &mut raw);
        let peak = |m: &SculptMesh| {
            (0..m.point_count() as u32)
                .map(|v| m.at(v).z)
                .fold(0.0, f64::max)
        };
        let before = peak(&m);
        let smooth = BrushSettings::for_kind(BrushKind::Smooth);
        line(BrushKind::Smooth, &smooth, false, &mut m).finish(&mut m, &mut raw);
        assert!(peak(&m) < before * 0.9, "{} {}", peak(&m), before);

        let (mut raw, mut m) = flat(20_000);
        let grab = BrushSettings::for_kind(BrushKind::Grab);
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Grab,
            &grab,
            false,
            &StrokeSetup {
                detail: None,
                ..StrokeSetup::default()
            },
            sample(0.0, 0.0),
        )
        .expect("on the surface");
        s.push(&mut m, &Down, sample(20.0, 0.0));
        s.finish(&mut m, &mut raw);
        // The point under the start moved 2 mm along +X, fully.
        let centre = (0..m.point_count() as u32)
            .min_by(|&a, &b| {
                let d = |v: u32| (m.at(v) - DVec3::new(2.0, 0.0, 0.0)).length();
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        assert!((m.at(centre) - DVec3::new(2.0, 0.0, 0.0)).length() < 0.5);
        assert_eq!(m.at(centre).z, 0.0);
    }

    /// The same as [`Down`] but from below, looking up +Z.
    struct Up;

    impl View for Up {
        fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
            (DVec3::new(x * 0.1, -y * 0.1, -100.0), DVec3::Z)
        }
        fn mm_per_pixel(&self, _: DVec3) -> f64 {
            0.1
        }
        fn forward(&self) -> DVec3 {
            DVec3::Z
        }
    }

    #[test]
    fn front_faces_only_leaves_the_far_side() {
        // The surface faces +Z; seen from below it faces away.
        let (_, mut m) = flat(5_000);
        let mut settings = BrushSettings::for_kind(BrushKind::Draw);
        settings.front_faces_only = true;
        let mut s = Stroke::start(
            &mut m,
            &Up,
            BrushKind::Draw,
            &settings,
            false,
            &StrokeSetup {
                detail: None,
                ..StrokeSetup::default()
            },
            sample(0.0, 0.0),
        )
        .expect("on the surface");
        s.push(&mut m, &Up, sample(30.0, 0.0));
        assert!(m.positions().iter().all(|p| p[2] == 0.0));
        settings.front_faces_only = false;
        let mut s = Stroke::start(
            &mut m,
            &Up,
            BrushKind::Draw,
            &settings,
            false,
            &StrokeSetup {
                detail: None,
                ..StrokeSetup::default()
            },
            sample(0.0, 0.0),
        )
        .expect("on the surface");
        s.push(&mut m, &Up, sample(30.0, 0.0));
        // Raised toward the camera: down.
        assert!(m.positions().iter().any(|p| p[2] < 0.0));
        assert!(m.positions().iter().all(|p| p[2] <= 0.0));
    }

    #[test]
    fn dynamic_topology_adds_triangles_under_the_stroke_only() {
        let (mut raw, mut m) = flat(2_000); // about 6 mm cells
        let start = m.live_triangle_count();
        let detail = DetailSettings {
            on: true,
            mode: crate::settings::DetailMode::Constant,
            constant_mm: 1.0,
            rake: 0.5,
            ..DetailSettings::default()
        };
        let settings = BrushSettings::for_kind(BrushKind::Draw);
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Draw,
            &settings,
            false,
            &StrokeSetup {
                detail: Some(detail),
                ..StrokeSetup::default()
            },
            sample(-100.0, 0.0),
        )
        .expect("on the surface");
        for i in -99..=100 {
            s.push(&mut m, &Down, sample(f64::from(i), 0.0));
        }
        let step = s.finish(&mut m, &mut raw);
        assert!(!step.keeps_topology());
        assert!(m.live_triangle_count() > start + 100);
        assert_eq!(raw.live_face_count(), m.live_triangle_count());
        // New triangles lie near the line, x −10…10 mm, radius 5 mm, with a
        // cell's reach for the split triangles' far corners.
        for n in m.nodes() {
            for &t in &n.tris {
                if (t as usize) >= start {
                    let [a, b, c] = m.triangle(t);
                    let centre = (m.at(a) + m.at(b) + m.at(c)) / 3.0;
                    assert!(centre.x.abs() < 25.0 && centre.y.abs() < 15.0, "{centre}");
                }
            }
        }
        let mut strokes = werks_surface::undo::Strokes::default();
        assert!(strokes.push(step));
        assert!(strokes.undo(&mut m, &mut raw));
        assert_eq!(m.live_triangle_count(), start);
        assert_eq!(raw.live_face_count(), start);
        // Grab never changes topology.
        let grab = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Grab,
            &BrushSettings::for_kind(BrushKind::Grab),
            false,
            &StrokeSetup {
                detail: Some(detail),
                ..StrokeSetup::default()
            },
            sample(0.0, 0.0),
        )
        .expect("on the surface");
        assert!(grab.detail.is_none());
    }

    #[test]
    fn radial_symmetry_at_12_mirrors_every_stroke() {
        let (_, mut m) = flat(200_000);
        let settings = BrushSettings::for_kind(BrushKind::Draw);
        let setup = StrokeSetup {
            symmetry: SymmetrySettings {
                radial: true,
                count: 12,
                ..SymmetrySettings::default()
            },
            ..StrokeSetup::default()
        };
        // One dab, 40 mm out along X.
        let s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Draw,
            &settings,
            false,
            &setup,
            sample(400.0, 0.0),
        )
        .expect("on the surface");
        assert_eq!(s.applied(), 1);
        let peaks: Vec<f64> = (0..12)
            .map(|k| {
                let a = std::f64::consts::TAU * f64::from(k) / 12.0;
                let c = DVec3::new(40.0 * a.cos(), 40.0 * a.sin(), 0.0);
                (0..m.point_count() as u32)
                    .filter(|&v| (m.at(v) - c).truncate().length() < 1.5)
                    .map(|v| m.at(v).z)
                    .fold(0.0, f64::max)
            })
            .collect();
        let top = peaks.iter().copied().fold(0.0, f64::max);
        assert!(top > 0.0);
        for (k, p) in peaks.iter().enumerate() {
            assert!((p - top).abs() < top * 0.05, "copy {k}: {p} of {top}");
        }
        // Nothing raised away from the twelve places.
        for v in 0..m.point_count() as u32 {
            let p = m.at(v);
            if p.z > 0.0 {
                assert!((p.truncate().length() - 40.0).abs() < 5.1, "{p}");
            }
        }
    }

    #[test]
    fn a_masked_point_never_moves() {
        let (mut raw, mut m) = flat(20_000);
        let mut log = StrokeLog::start(&m);
        let held: Vec<(u32, [f32; 3])> = (0..m.point_count() as u32)
            .filter(|&v| m.at(v).x < 0.0)
            .map(|v| (v, m.position(v)))
            .collect();
        for &(v, _) in &held {
            m.set_mask(v, 1.0, &mut log);
        }
        for kind in [BrushKind::Draw, BrushKind::Clay, BrushKind::Smooth] {
            let settings = BrushSettings::for_kind(kind);
            line(kind, &settings, false, &mut m).finish(&mut m, &mut raw);
        }
        for &(v, was) in &held {
            assert_eq!(m.position(v), was, "masked point {v} moved");
        }
        assert!(
            m.positions().iter().any(|p| p[2] > 0.0),
            "the free half moved"
        );
        // The Mask brush paints, and Ctrl clears.
        let mask = BrushSettings::for_kind(BrushKind::Mask);
        line(BrushKind::Mask, &mask, true, &mut m).finish(&mut m, &mut raw);
        let cleared = (0..m.point_count() as u32)
            .filter(|&v| (-15.0..-1.0).contains(&m.at(v).x) && m.at(v).y.abs() < 1.0)
            .all(|v| m.mask(v) < 1.0);
        assert!(cleared);
    }

    /// A stroke of `kind` (its own settings, changed by `set`) along the X
    /// axis from −20 to 20 mm on mesh `m`, kept.
    fn run(
        kind: BrushKind,
        invert: bool,
        m: &mut SculptMesh,
        raw: &mut RawMesh,
        set: impl Fn(&mut BrushSettings),
    ) {
        let mut b = BrushSettings::for_kind(kind);
        set(&mut b);
        line(kind, &b, invert, m).finish(m, raw);
    }

    /// Height of the highest and lowest points near `(x, y)`.
    fn z_near(m: &SculptMesh, x: f64, y: f64, within: f64) -> (f64, f64) {
        let within = within.max(1.5);
        let r = (0..m.point_count() as u32)
            .map(|v| m.at(v))
            .filter(|p| (p.x - x).hypot(p.y - y) < within)
            .fold((f64::MIN, f64::MAX), |(hi, lo), p| {
                (hi.max(p.z), lo.min(p.z))
            });
        assert!(r.0 > f64::MIN, "no points near ({x}, {y})");
        r
    }

    #[test]
    fn clay_strips_are_square_where_clay_is_round() {
        let corner = |kind| {
            let (mut raw, mut m) = flat(80_000);
            run(kind, false, &mut m, &mut raw, |_| {});
            // Past the line's end, off to the side: inside a square tip's
            // corner, outside a round tip.
            let v = (0..m.point_count() as u32)
                .min_by(|&a, &b| {
                    let d = |v: u32| (m.at(v).x - 24.0).hypot(m.at(v).y - 4.0);
                    d(a).total_cmp(&d(b))
                })
                .unwrap();
            m.at(v).z
        };
        assert_eq!(corner(BrushKind::Clay), 0.0);
        assert!(corner(BrushKind::ClayStrips) > 0.0);
        assert!(corner(BrushKind::ClayBuildup) > 0.0);
        for kind in [BrushKind::ClayTubes, BrushKind::ClayThumb] {
            let (mut raw, mut m) = flat(20_000);
            run(kind, kind == BrushKind::ClayThumb, &mut m, &mut raw, |_| {});
            assert!(
                m.positions().iter().any(|p| p[2] != 0.0),
                "{kind:?} moved nothing"
            );
            for p in m.positions() {
                if p[2] != 0.0 {
                    assert!(p[0].abs() < 26.0 && p[1].abs() < 6.0, "{kind:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn layer_stops_at_its_height() {
        // One stroke passing back and forth six times.
        let (mut raw, mut m) = flat(20_000);
        let mut b = BrushSettings::for_kind(BrushKind::Layer);
        b.strength = 1.0;
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Layer,
            &b,
            false,
            &StrokeSetup::default(),
            sample(-200.0, 0.0),
        )
        .expect("on the surface");
        for pass in 0..6 {
            for i in -199..=200 {
                let x = if pass % 2 == 0 { i } else { -i };
                s.push(&mut m, &Down, sample(f64::from(x), 0.0));
            }
        }
        s.finish(&mut m, &mut raw);
        let cap = 5.0 * 0.3;
        let top = m
            .positions()
            .iter()
            .map(|p| f64::from(p[2]))
            .fold(0.0, f64::max);
        assert!(top <= cap + 1e-4 && top > cap * 0.5, "{top} of {cap}");
    }

    #[test]
    fn displacement_brushes_go_their_ways() {
        // Inflate raises along the normals, Ctrl lowers.
        let (mut raw, mut m) = flat(20_000);
        run(BrushKind::Inflate, false, &mut m, &mut raw, |_| {});
        assert!(z_near(&m, 0.0, 0.0, 1.0).0 > 0.0);
        run(BrushKind::Inflate, true, &mut m, &mut raw, |_| {});
        run(BrushKind::Inflate, true, &mut m, &mut raw, |_| {});
        assert!(z_near(&m, 0.0, 0.0, 1.0).1 < 0.0);
        // Crease and Dam Standard cut a groove and pinch toward it; Blob
        // raises and swells away.
        for (kind, down, inward) in [
            (BrushKind::Crease, true, true),
            (BrushKind::DamStandard, true, true),
            (BrushKind::Blob, false, false),
        ] {
            let (mut raw, mut m) = flat(20_000);
            let before: Vec<[f32; 3]> = m.positions().to_vec();
            run(kind, false, &mut m, &mut raw, |_| {});
            let (hi, lo) = z_near(&m, 0.0, 0.0, 1.5);
            if down {
                assert!(lo < 0.0, "{kind:?}");
            } else {
                assert!(hi > 0.0, "{kind:?}");
            }
            // Points 2–3 mm off the line move toward it (or away).
            let mut toward = 0.0;
            for (v, b) in before.iter().enumerate() {
                let (y0, y1) = (f64::from(b[1]), f64::from(m.positions()[v][1]));
                if b[0].abs() < 10.0 && (2.0..3.0).contains(&y0.abs()) {
                    toward += y0.abs() - y1.abs();
                }
            }
            assert_eq!(toward > 0.0, inward, "{kind:?} {toward}");
        }
        // Draw Sharp raises under the stroke only.
        let (mut raw, mut m) = flat(20_000);
        run(BrushKind::DrawSharp, false, &mut m, &mut raw, |_| {});
        assert!(z_near(&m, 0.0, 0.0, 1.0).0 > 0.0);
        assert_eq!(z_near(&m, 0.0, 7.0, 1.0).0, 0.0);
    }

    #[test]
    fn plane_brushes_keep_to_their_sides() {
        // A flat sheet with ripples 0.3 mm high, 3 mm apart.
        let wavy = || {
            let mut raw = wavy_surface(40_000);
            for i in 0..raw.vertex_count() {
                let p = raw.positions()[i];
                raw.set_position(
                    i,
                    [p[0], p[1], 0.3 * (p[0] * 2.0).sin() * (p[1] * 2.0).cos()],
                );
            }
            let m = from_raw(&raw);
            (raw, m)
        };
        let spread = |m: &SculptMesh| {
            let zs: Vec<f64> = (0..m.point_count() as u32)
                .map(|v| m.at(v))
                .filter(|p| p.x.abs() < 15.0 && p.y.abs() < 2.0)
                .map(|p| p.z)
                .collect();
            let mean = zs.iter().sum::<f64>() / zs.len() as f64;
            zs.iter().map(|z| (z - mean).powi(2)).sum::<f64>() / zs.len() as f64
        };
        let (mut raw, mut m) = wavy();
        let before = spread(&m);
        for _ in 0..4 {
            run(BrushKind::Flatten, false, &mut m, &mut raw, |b| {
                b.strength = 1.0
            });
        }
        assert!(spread(&m) < before * 0.7, "{} {before}", spread(&m));
        for (kind, up) in [(BrushKind::Fill, true), (BrushKind::Scrape, false)] {
            let (mut raw, mut m) = wavy();
            let was: Vec<[f32; 3]> = m.positions().to_vec();
            run(kind, false, &mut m, &mut raw, |_| {});
            let mut moved = false;
            for (p, q) in was.iter().zip(m.positions()) {
                if p != q {
                    moved = true;
                    assert_eq!(q[2] > p[2], up, "{kind:?} {p:?} → {q:?}");
                }
            }
            assert!(moved, "{kind:?}");
        }
    }

    #[test]
    fn polish_holds_a_crease_that_flatten_takes() {
        // A V: z = |y|, folded along the X axis.
        let vee = || {
            let mut raw = wavy_surface(20_000);
            for i in 0..raw.vertex_count() {
                let p = raw.positions()[i];
                raw.set_position(i, [p[0], p[1], p[1].abs() * 0.5]);
            }
            let m = from_raw(&raw);
            (raw, m)
        };
        let crease = |m: &SculptMesh| z_near(m, 0.0, 0.0, 0.6).1;
        let (mut raw, mut m) = vee();
        run(BrushKind::Flatten, false, &mut m, &mut raw, |_| {});
        let flatten = crease(&m);
        let (mut raw, mut m) = vee();
        run(BrushKind::Polish, false, &mut m, &mut raw, |_| {});
        let polish = crease(&m);
        assert!(flatten > 0.0, "flatten lifts the fold: {flatten}");
        assert!(
            polish < flatten * 0.5,
            "polish holds it: {polish} vs {flatten}"
        );
    }

    #[test]
    fn multiplane_scrape_cuts_a_ridge() {
        let (mut raw, mut m) = flat(40_000);
        let was: Vec<[f32; 3]> = m.positions().to_vec();
        for _ in 0..3 {
            run(BrushKind::MultiplaneScrape, false, &mut m, &mut raw, |b| {
                b.strength = 1.0
            });
        }
        // Heights by where points started: on the line, and 3 mm either side.
        let band = |lo: f32, hi: f32| {
            was.iter()
                .zip(m.positions())
                .filter(|(p, _)| p[0].abs() < 10.0 && (lo..hi).contains(&p[1]))
                .map(|(_, q)| f64::from(q[2]))
                .collect::<Vec<f64>>()
        };
        let middle = band(-0.8, 0.8).into_iter().fold(f64::MIN, f64::max);
        let left = band(2.5, 3.5).into_iter().fold(f64::MAX, f64::min);
        let right = band(-3.5, -2.5).into_iter().fold(f64::MAX, f64::min);
        assert!(
            left < middle - 0.1 && right < middle - 0.1,
            "{left} {middle} {right}"
        );
        assert!(
            m.positions().iter().all(|p| p[2] <= 1e-6),
            "scraping only lowers"
        );
    }

    /// A stroke of `kind` from pixel `a` to `b` in `steps` samples through
    /// `view`, with settings changed by `set`; kept.
    #[allow(clippy::too_many_arguments)]
    fn drag_stroke(
        kind: BrushKind,
        view: &dyn View,
        m: &mut SculptMesh,
        raw: &mut RawMesh,
        path: &[(f64, f64)],
        invert: bool,
        set: impl Fn(&mut BrushSettings),
    ) {
        let mut b = BrushSettings::for_kind(kind);
        set(&mut b);
        let mut s = Stroke::start(
            m,
            view,
            kind,
            &b,
            invert,
            &StrokeSetup::default(),
            sample(path[0].0, path[0].1),
        )
        .expect("on the surface");
        for w in path.windows(2) {
            for k in 1..=20 {
                let t = f64::from(k) / 20.0;
                s.push(
                    m,
                    view,
                    sample(
                        w[0].0 + (w[1].0 - w[0].0) * t,
                        w[0].1 + (w[1].1 - w[0].1) * t,
                    ),
                );
            }
        }
        s.finish(m, raw);
    }

    /// The point nearest `at`.
    fn nearest(m: &SculptMesh, at: DVec3) -> u32 {
        (0..m.point_count() as u32)
            .min_by(|&a, &b| m.at(a).distance(at).total_cmp(&m.at(b).distance(at)))
            .unwrap()
    }

    #[test]
    fn elastic_grab_pulls_its_centre_and_spreads() {
        let (mut raw, mut m) = flat(20_000);
        let c = nearest(&m, DVec3::ZERO);
        let far = nearest(&m, DVec3::new(0.0, 9.0, 0.0));
        let before = (m.at(c), m.at(far));
        drag_stroke(
            BrushKind::ElasticGrab,
            &Down,
            &mut m,
            &mut raw,
            &[(0.0, 0.0), (20.0, 0.0)],
            false,
            |_| {},
        );
        let moved = m.at(c) - before.0;
        assert!(
            (moved.x - 2.0).abs() < 0.3 && moved.y.abs() < 0.1,
            "{moved}"
        );
        let spread = m.at(far) - before.1;
        assert!(spread.x > 0.01 && spread.x < moved.x, "{spread}");
    }

    #[test]
    fn snake_hook_nudge_and_thumb_move_with_the_pointer() {
        for kind in [BrushKind::SnakeHook, BrushKind::Nudge, BrushKind::Thumb] {
            let (mut raw, mut m) = flat(20_000);
            let was: Vec<[f32; 3]> = m.positions().to_vec();
            drag_stroke(
                kind,
                &Down,
                &mut m,
                &mut raw,
                &[(-50.0, 0.0), (50.0, 0.0)],
                false,
                |_| {},
            );
            let push: f64 = was
                .iter()
                .zip(m.positions())
                .map(|(a, b)| f64::from(b[0] - a[0]))
                .sum();
            assert!(push > 0.0, "{kind:?} moved along the stroke: {push}");
            assert!(
                m.positions().iter().all(|p| p[2].abs() < 1e-6),
                "{kind:?} stays on the plane"
            );
        }
    }

    #[test]
    fn rotate_turns_with_the_pointer_round_the_start() {
        let (mut raw, mut m) = flat(20_000);
        let v = nearest(&m, DVec3::new(2.0, 0.0, 0.0));
        let p0 = m.at(v);
        // Out to the right, then a quarter turn round to below on the screen.
        drag_stroke(
            BrushKind::Rotate,
            &Down,
            &mut m,
            &mut raw,
            &[(0.0, 0.0), (30.0, 0.0), (0.0, 30.0)],
            false,
            |_| {},
        );
        let p1 = m.at(v);
        let turned = p0.truncate().angle_to(p1.truncate()).abs().to_degrees();
        assert!(turned > 30.0, "{turned}°");
        assert!(
            (p1.length() - p0.length()).abs() < 1e-6,
            "turned, not moved out"
        );
    }

    /// Looking along −Y, 0.1 mm a pixel, pixel y down the screen toward −Z.
    struct Side;

    impl View for Side {
        fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
            (DVec3::new(x * 0.1, 100.0, -y * 0.1), DVec3::NEG_Y)
        }
        fn mm_per_pixel(&self, _: DVec3) -> f64 {
            0.1
        }
        fn forward(&self) -> DVec3 {
            DVec3::NEG_Y
        }
    }

    /// An open tube 2 mm round from z = 0 to 20, faces outward.
    fn tube() -> (RawMesh, SculptMesh) {
        let (around, up) = (48u32, 120u32);
        let mut raw = RawMesh::new("tube");
        for j in 0..=up {
            for i in 0..around {
                let a = std::f32::consts::TAU * i as f32 / around as f32;
                raw.add_vertex([2.0 * a.cos(), 2.0 * a.sin(), 20.0 * j as f32 / up as f32]);
            }
        }
        for j in 0..up {
            for i in 0..around {
                let a = j * around + i;
                let b = j * around + (i + 1) % around;
                raw.add_face(&[a, b, b + around]);
                raw.add_face(&[a, b + around, a + around]);
            }
        }
        let m = from_raw(&raw);
        (raw, m)
    }

    #[test]
    fn pose_bends_the_tip_and_keeps_the_base() {
        let (mut raw, mut m) = tube();
        let was: Vec<[f32; 3]> = m.positions().to_vec();
        // From the front of the tube near its top, 5 mm sideways.
        drag_stroke(
            BrushKind::Pose,
            &Side,
            &mut m,
            &mut raw,
            &[(0.0, -180.0), (50.0, -180.0)],
            false,
            |b| b.radius_px = 60.0,
        );
        let mut top = 0.0f32;
        for (a, b) in was.iter().zip(m.positions()) {
            if a[2] > 19.0 {
                top = top.max(b[0] - a[0]);
            }
            if a[2] < 5.0 {
                assert_eq!(a, b, "the base stays");
            }
        }
        assert!(top > 1.0, "the tip swings: {top}");
    }

    #[test]
    fn boundary_bends_and_expands_the_open_edge_only() {
        for (mode, check) in [
            (crate::settings::BoundaryMode::Bend, 2usize),
            (crate::settings::BoundaryMode::Expand, 0usize),
        ] {
            let (mut raw, mut m) = flat(20_000);
            let was: Vec<[f32; 3]> = m.positions().to_vec();
            // At the sheet's edge, x = 100 mm.
            drag_stroke(
                BrushKind::Boundary,
                &Down,
                &mut m,
                &mut raw,
                &[(990.0, 0.0), (990.0, -40.0)],
                false,
                |b| b.boundary = mode,
            );
            let mut moved = 0;
            for (a, b) in was.iter().zip(m.positions()) {
                if a != b {
                    moved += 1;
                    // Within one radius (5 mm) of an edge of the sheet.
                    let edge = (100.0 - a[0].abs()).min(100.0 - a[1].abs());
                    assert!(edge <= 5.0 + 1e-3, "{mode:?} moved {a:?}");
                }
            }
            assert!(moved > 0, "{mode:?}");
            let v = nearest(&m, DVec3::new(100.0, 0.0, 0.0));
            let d = m.at(v) - DVec3::from_array(was[v as usize].map(f64::from));
            assert!(d[check].abs() > 0.05, "{mode:?} {d}");
        }
    }

    #[test]
    fn relax_evens_without_lifting_and_slide_slides() {
        // A flat sheet with its points jostled across it.
        let (mut raw, mut m) = flat(20_000);
        let mut log = StrokeLog::start(&m);
        for v in 0..m.point_count() as u32 {
            let p = m.position(v);
            let j = ((v * 7919) % 100) as f32 / 100.0 - 0.5;
            if p[0].abs() < 99.0 && p[1].abs() < 99.0 {
                m.move_point(v, [p[0] + j * 0.8, p[1] - j * 0.6, 0.0], &mut log);
            }
        }
        let rough = |m: &SculptMesh| {
            let mut n = Vec::new();
            let pts: Vec<u32> = (0..m.point_count() as u32)
                .filter(|&v| m.at(v).truncate().length() < 3.0)
                .collect();
            pts.iter()
                .map(|&v| {
                    m.neighbours(v, &mut n);
                    let mid = n.iter().map(|&w| m.at(w)).sum::<DVec3>() / n.len() as f64;
                    m.at(v).distance(mid)
                })
                .sum::<f64>()
        };
        let before = rough(&m);
        for _ in 0..3 {
            run(BrushKind::Relax, false, &mut m, &mut raw, |b| {
                b.strength = 1.0
            });
        }
        assert!(rough(&m) < before * 0.8, "{} {before}", rough(&m));
        assert!(m.positions().iter().all(|p| p[2].abs() < 1e-6));
        let was: Vec<[f32; 3]> = m.positions().to_vec();
        run(BrushKind::Relax, false, &mut m, &mut raw, |b| {
            b.slide = true
        });
        let push: f32 = was
            .iter()
            .zip(m.positions())
            .map(|(a, b)| b[0] - a[0])
            .sum();
        assert!(push > 0.0);
    }

    #[test]
    fn surface_smooth_keeps_the_volume_smooth_loses() {
        // A rough ball 20 mm round.
        let ball = || {
            let (around, up) = (96u32, 48u32);
            let mut raw = RawMesh::new("ball");
            let top = raw.add_vertex([0.0, 0.0, 20.0]);
            for j in 1..up {
                for i in 0..around {
                    let (a, b) = (
                        std::f32::consts::TAU * i as f32 / around as f32,
                        std::f32::consts::PI * j as f32 / up as f32,
                    );
                    let r = 20.0 + 0.4 * (((i * 31 + j * 17) % 7) as f32 / 7.0 - 0.5);
                    raw.add_vertex([r * b.sin() * a.cos(), r * b.sin() * a.sin(), r * b.cos()]);
                }
            }
            let bottom = raw.add_vertex([0.0, 0.0, -20.0]);
            let ring = |j: u32, i: u32| 1 + (j - 1) * around + i % around;
            for i in 0..around {
                raw.add_face(&[top, ring(1, i), ring(1, i + 1)]);
                raw.add_face(&[bottom, ring(up - 1, i + 1), ring(up - 1, i)]);
            }
            for j in 1..up - 1 {
                for i in 0..around {
                    raw.add_face(&[ring(j, i), ring(j + 1, i), ring(j + 1, i + 1)]);
                    raw.add_face(&[ring(j, i), ring(j + 1, i + 1), ring(j, i + 1)]);
                }
            }
            let m = from_raw(&raw);
            (raw, m)
        };
        let volume = |m: &SculptMesh| {
            (0..m.triangle_count() as u32)
                .filter(|&t| m.is_live(t))
                .map(|t| {
                    let [a, b, c] = m.triangle(t);
                    m.at(a).dot(m.at(b).cross(m.at(c))) / 6.0
                })
                .sum::<f64>()
                .abs()
        };
        let lost = |kind| {
            let (mut raw, mut m) = ball();
            let v0 = volume(&m);
            for _ in 0..4 {
                drag_stroke(
                    kind,
                    &Down,
                    &mut m,
                    &mut raw,
                    &[(-150.0, 0.0), (150.0, 0.0)],
                    false,
                    |b| {
                        b.radius_px = 120.0;
                        b.strength = 1.0;
                    },
                );
            }
            (v0 - volume(&m)).abs()
        };
        let plain = lost(BrushKind::Smooth);
        let kept = lost(BrushKind::SurfaceSmooth);
        assert!(
            plain > 0.0 && kept < plain * 0.5,
            "smooth lost {plain}, surface smooth {kept}"
        );
    }

    /// A stroke through the samples at `xs` (pixels, y = 0) with `setup`.
    fn stroke_through(
        kind: BrushKind,
        b: &BrushSettings,
        setup: &StrokeSetup,
        m: &mut SculptMesh,
        raw: &mut RawMesh,
        xs: &[f64],
    ) -> usize {
        let mut s = Stroke::start(m, &Down, kind, b, false, setup, sample(xs[0], 0.0))
            .expect("on the surface");
        for &x in &xs[1..] {
            s.push(m, &Down, sample(x, 0.0));
        }
        let n = s.applied();
        s.finish(m, raw);
        n
    }

    #[test]
    fn stroke_modes_lay_their_dabs() {
        use crate::settings::StrokeMode;
        let mut b = BrushSettings::for_kind(BrushKind::Draw);
        let setup = StrokeSetup::default();
        // Dots: a dab at every sample.
        b.stroke = StrokeMode::Dots;
        let (mut raw, mut m) = flat(20_000);
        let xs: Vec<f64> = (0..10).map(f64::from).collect();
        assert_eq!(
            stroke_through(BrushKind::Draw, &b, &setup, &mut m, &mut raw, &xs),
            10
        );
        // Drag Dot: one dab, where the pointer was let go.
        b.stroke = StrokeMode::DragDot;
        let (mut raw, mut m) = flat(20_000);
        stroke_through(
            BrushKind::Draw,
            &b,
            &setup,
            &mut m,
            &mut raw,
            &[0.0, 50.0, 100.0],
        );
        assert_eq!(z_near(&m, 0.0, 0.0, 1.0).0, 0.0, "the first place put back");
        assert!(z_near(&m, 10.0, 0.0, 1.0).0 > 0.3, "stamped at the last");
        // Drag Rect: one dab at the start, as wide as the drag.
        b.stroke = StrokeMode::DragRect;
        let (mut raw, mut m) = flat(20_000);
        stroke_through(BrushKind::Draw, &b, &setup, &mut m, &mut raw, &[0.0, 30.0]);
        assert!(z_near(&m, 0.0, 0.0, 1.0).0 > 0.2);
        for p in m.positions() {
            if p[2] > 0.0 {
                assert!(p[0].hypot(p[1]) <= 3.0 + 1e-3, "{p:?}");
            }
        }
        // Line: laid again at each move, the same as laid once.
        b.stroke = StrokeMode::Line;
        let (mut raw, mut m) = flat(20_000);
        let steps: Vec<f64> = (0..=40).map(|k| -200.0 + 10.0 * f64::from(k)).collect();
        stroke_through(BrushKind::Draw, &b, &setup, &mut m, &mut raw, &steps);
        let (mut raw2, mut m2) = flat(20_000);
        stroke_through(
            BrushKind::Draw,
            &b,
            &setup,
            &mut m2,
            &mut raw2,
            &[-200.0, 200.0],
        );
        for (p, q) in m.positions().iter().zip(m2.positions()) {
            assert!((p[2] - q[2]).abs() < 1e-5, "{p:?} {q:?}");
        }
        assert!(z_near(&m, 0.0, 0.0, 1.0).0 > 0.0);
    }

    #[test]
    fn tips_shape_the_dab() {
        use crate::alpha::{Image, Tip};
        use crate::settings::StrokeMode;
        let mut b = BrushSettings::for_kind(BrushKind::Draw);
        b.falloff = crate::settings::falloff_preset("Constant");
        b.stroke = StrokeMode::DragDot;
        // No tip: a constant falloff raises every point inside alike.
        let heights = |setup: &StrokeSetup, b: &BrushSettings| {
            let (mut raw, mut m) = flat(80_000);
            stroke_through(BrushKind::Draw, b, setup, &mut m, &mut raw, &[0.0]);
            m.positions()
                .iter()
                .filter(|p| p[0].hypot(p[1]) < 3.5)
                .map(|p| f64::from(p[2]))
                .collect::<Vec<f64>>()
        };
        let plain = heights(&StrokeSetup::default(), &b);
        let spread = |h: &[f64]| {
            h.iter().copied().fold(f64::MIN, f64::max) - h.iter().copied().fold(f64::MAX, f64::min)
        };
        assert!(spread(&plain) < 1e-6);
        let rings = StrokeSetup {
            tip: crate::alpha::made("Rings").map(std::sync::Arc::new),
            ..StrokeSetup::default()
        };
        assert!(spread(&heights(&rings, &b)) > 0.2);
        b.alpha_tiled = true;
        assert!(spread(&heights(&rings, &b)) > 0.2);
        // A vector map moves points by its vectors: here straight out, then
        // sideways.
        for (vec, axis) in [([0.0f32, 0.0, 1.0], 2usize), ([1.0, 0.0, 0.0], 9)] {
            let setup = StrokeSetup {
                tip: Some(std::sync::Arc::new(Tip::Vector(Image {
                    width: 1,
                    height: 1,
                    data: vec![vec],
                }))),
                ..StrokeSetup::default()
            };
            let (mut raw, mut m) = flat(20_000);
            let was: Vec<[f32; 3]> = m.positions().to_vec();
            b.alpha_tiled = false;
            stroke_through(BrushKind::Draw, &b, &setup, &mut m, &mut raw, &[0.0]);
            let v = nearest(&m, DVec3::ZERO);
            let d = m.at(v) - DVec3::from_array(was[v as usize].map(f64::from));
            if axis == 2 {
                // Full strength stamp of half a radius (strength 0.5).
                assert!((d.z - 2.5).abs() < 1e-3, "{d}");
            } else {
                assert!(d.truncate().length() > 1.0 && d.z.abs() < 1e-6, "{d}");
            }
        }
    }

    #[test]
    fn vector_displacement_stamps_horn_where_the_drag_starts() {
        // Its own settings: Drag Rect, Constant falloff, full strength.
        let b = BrushSettings::for_kind(BrushKind::VectorDisplacement);
        assert_eq!(b.stroke, crate::settings::StrokeMode::DragRect);
        assert_eq!(b.alpha, "Horn");
        let setup = StrokeSetup {
            tip: crate::alpha::made("Horn").map(std::sync::Arc::new),
            ..StrokeSetup::default()
        };
        let (mut raw, mut m) = flat(80_000);
        // A 30-pixel drag along +x: radius 3 mm, the tip's right along +x.
        stroke_through(
            BrushKind::VectorDisplacement,
            &b,
            &setup,
            &mut m,
            &mut raw,
            &[0.0, 30.0],
        );
        let top = m
            .positions()
            .iter()
            .copied()
            .max_by(|p, q| p[2].total_cmp(&q[2]))
            .unwrap();
        // Horn: 1.5 radii high, its tip bent 0.6 radii toward the right.
        assert!((f64::from(top[2]) - 4.5).abs() < 0.3, "{top:?}");
        assert!(top[0] > 1.0 && top[1].abs() < 0.5, "{top:?}");
        // Dragged down the screen (toward −Y here) it leans that way.
        let (mut raw, mut m) = flat(80_000);
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::VectorDisplacement,
            &b,
            false,
            &setup,
            sample(0.0, 0.0),
        )
        .expect("on the surface");
        s.push(&mut m, &Down, sample(0.0, 30.0));
        s.finish(&mut m, &mut raw);
        let top = m
            .positions()
            .iter()
            .copied()
            .max_by(|p, q| p[2].total_cmp(&q[2]))
            .unwrap();
        assert!(top[1] < -1.0 && top[0].abs() < 0.5, "{top:?}");
        // Stamp is Draw's raise shaped by its alpha alone.
        let s = BrushSettings::for_kind(BrushKind::Stamp);
        assert_eq!(
            (s.stroke, s.alpha.as_str()),
            (crate::settings::StrokeMode::DragRect, "Rings")
        );
    }

    /// A flat target at height `z`, wider than the flat surface.
    fn plane_target(z: f32) -> std::sync::Arc<crate::project::Targets> {
        let mut raw = wavy_surface(2_000);
        for i in 0..raw.vertex_count() {
            let p = raw.positions()[i];
            raw.set_position(i, [p[0] * 1.5, p[1] * 1.5, z]);
        }
        std::sync::Arc::new(crate::project::Targets::build(&[&raw]).expect("triangles"))
    }

    /// A stroke along y = 0 from x = −20 to 20 mm with `setup`.
    fn line_with(
        kind: BrushKind,
        settings: &BrushSettings,
        setup: &StrokeSetup,
        m: &mut SculptMesh,
    ) -> Stroke {
        let mut s =
            Stroke::start(m, &Down, kind, settings, false, setup, sample(-200.0, 0.0)).unwrap();
        for i in -199..=200 {
            s.push(m, &Down, sample(f64::from(i), 0.0));
        }
        s
    }

    #[test]
    fn scene_project_pulls_toward_the_target_and_max_distance_holds() {
        use werks_mesh::modifier::WrapMode;
        let (mut raw, mut m) = flat(20_000);
        let setup = StrokeSetup {
            targets: Some(plane_target(2.0)),
            ..StrokeSetup::default()
        };
        let mut settings = BrushSettings::for_kind(BrushKind::SceneProject);
        settings.strength = 1.0;
        line_with(BrushKind::SceneProject, &settings, &setup, &mut m).finish(&mut m, &mut raw);
        let mut pulled = 0;
        for v in 0..m.point_count() as u32 {
            let p = m.at(v);
            assert!(
                p.z <= 2.0 + 1e-6 && p.z >= -1e-9,
                "never past the target: {p}"
            );
            if p.z > 1e-6 {
                pulled += 1;
                assert!(p.y.abs() < 5.0 + 1e-6, "only under the brush: {p}");
            }
        }
        assert!(pulled > 20);
        let top = (0..m.point_count() as u32)
            .map(|v| m.at(v).z)
            .fold(0.0, f64::max);
        assert!(top > 1.9, "the middle reaches the target: {top}");

        // Max Distance under the gap holds every point; Along Normal reaches.
        for (mode, max, moves) in [
            (WrapMode::Nearest, 1.0, false),
            (WrapMode::AlongNormal, 3.0, true),
        ] {
            let (mut raw, mut m) = flat(20_000);
            settings.project_mode = mode;
            settings.project_max_distance = max;
            line_with(BrushKind::SceneProject, &settings, &setup, &mut m).finish(&mut m, &mut raw);
            let top = (0..m.point_count() as u32)
                .map(|v| m.at(v).z)
                .fold(0.0, f64::max);
            assert_eq!(top > 1.0, moves, "{mode:?} {top}");
        }

        // With no targets, nothing moves.
        let (mut raw, mut m) = flat(20_000);
        line_with(
            BrushKind::SceneProject,
            &settings,
            &StrokeSetup::default(),
            &mut m,
        )
        .finish(&mut m, &mut raw);
        assert!((0..m.point_count() as u32).all(|v| m.at(v).z == 0.0));
    }

    #[test]
    fn shrinkwrap_mode_keeps_every_moved_point_on_the_target() {
        use werks_mesh::modifier::WrapMode;
        let wrap = Some((
            plane_target(2.0),
            crate::project::values(WrapMode::Nearest, 0.0, 0.5),
        ));
        // Draw, mirrored across X = 0, from x = 5 to 20 mm.
        let (mut raw, mut m) = flat(20_000);
        let mut symmetry = SymmetrySettings::default();
        symmetry.mirror[0] = true;
        let setup = StrokeSetup {
            wrap: wrap.clone(),
            symmetry,
            ..StrokeSetup::default()
        };
        let draw = BrushSettings::for_kind(BrushKind::Draw);
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Draw,
            &draw,
            false,
            &setup,
            sample(50.0, 0.0),
        )
        .unwrap();
        for i in 51..=200 {
            s.push(&mut m, &Down, sample(f64::from(i), 0.0));
        }
        s.finish(&mut m, &mut raw);
        let (mut left, mut right) = (0, 0);
        for v in 0..m.point_count() as u32 {
            let p = m.at(v);
            if p.z != 0.0 {
                assert!((p.z - 2.5).abs() < 1e-4, "on the target at the offset: {p}");
                if p.x < 0.0 {
                    left += 1;
                } else {
                    right += 1;
                }
            }
        }
        assert!(left > 20 && right > 20, "{left} {right}");

        // A Grab's move is wrapped too.
        let (mut raw, mut m) = flat(20_000);
        let setup = StrokeSetup {
            wrap,
            ..StrokeSetup::default()
        };
        let grab = BrushSettings::for_kind(BrushKind::Grab);
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Grab,
            &grab,
            false,
            &setup,
            sample(0.0, 0.0),
        )
        .unwrap();
        s.push(&mut m, &Down, sample(20.0, 0.0));
        s.finish(&mut m, &mut raw);
        let moved: Vec<DVec3> = (0..m.point_count() as u32)
            .map(|v| m.at(v))
            .filter(|p| p.z != 0.0)
            .collect();
        assert!(moved.len() > 20);
        assert!(moved.iter().all(|p| (p.z - 2.5).abs() < 1e-4));
    }
}
