//! SculptWerks — the transform gizmo | v0.0.42 | Thursday 3 December 2026
//!
//! The gizmo the Construct tools place and turn their shapes with
//! (production notes §4.2; M06 0.0.18): Primitives and Split's plane.
//!
//! * **Move:** an arrow along each of the scene's axes (X red, Y green, Z
//!   blue) moves along it; the dot at the centre moves across the view.
//! * **Turn:** a ring round each of the scene's axes turns about it.
//! * **Size** (Primitives only): a square on each of the shape's own axes
//!   sizes it along that axis; the white outer ring sizes it evenly.
//! * **Pivot** (0.0.30, SD-SW-010): it turns and sizes about the Pivot
//!   Point ([`Gizmo::pivot`]): the 3D cursor, or the active element's
//!   centre, the shape's centre carried round it; with none (Median Point,
//!   Bounding Box Center, Individual Origins, or no active element) about
//!   its own centre. A pivot away from the centre is drawn as a ringed dot.
//! * **Ctrl** while dragging steps: moves by whole millimetres, turns by
//!   15°, sizes by tenths. Esc during a drag puts it back.
//!
//! **Move only** ([`Gizmo::mover`], 0.0.42): the arrows and the centre
//! dot, no rings, for a modifier's handles (Curve, Lattice, Hook).
//!
//! It is drawn a fixed size on screen.

use egui::{Color32, Painter, Pos2, Stroke, pos2, vec2};
use werks_geom::{DQuat, DVec2, DVec3};
use werks_render::camera::Camera;

/// The arms' length on screen, points.
const ARM: f64 = 80.0;
/// How near the pointer must be to take a handle, points.
const REACH: f32 = 7.0;
/// The scene's axes' colours.
const AXIS_COLOURS: [Color32; 3] = [
    Color32::from_rgb(220, 60, 60),
    Color32::from_rgb(90, 175, 60),
    Color32::from_rgb(60, 110, 225),
];
/// A handle under the pointer or dragged.
const HOT: Color32 = Color32::from_rgb(255, 205, 40);

/// The view as the gizmo sees it: the camera over the canvas's rectangle.
#[derive(Debug, Clone, Copy)]
pub struct Lens {
    /// The camera.
    pub camera: Camera,
    /// The canvas, points.
    pub rect: egui::Rect,
}

impl Lens {
    fn aspect(&self) -> f64 {
        f64::from(self.rect.width()) / f64::from(self.rect.height().max(1.0))
    }

    fn ndc(&self, p: Pos2) -> DVec2 {
        let r = self.rect;
        DVec2::new(
            f64::from((p.x - r.min.x) / r.width()) * 2.0 - 1.0,
            1.0 - f64::from((p.y - r.min.y) / r.height()) * 2.0,
        )
    }

    /// Where `q` shows on screen, points; `None` behind the eye.
    pub fn screen_of(&self, q: DVec3) -> Option<Pos2> {
        let n = self.camera.project(q, self.aspect())?;
        let r = self.rect;
        Some(pos2(
            r.min.x + ((n.x + 1.0) * 0.5) as f32 * r.width(),
            r.min.y + ((1.0 - n.y) * 0.5) as f32 * r.height(),
        ))
    }

    /// The ray under screen point `p`: origin and unit direction.
    pub fn ray(&self, p: Pos2) -> (DVec3, DVec3) {
        self.camera.ray(self.ndc(p), self.aspect())
    }

    /// The point under `p` on the plane through `at` facing the camera.
    pub fn on_plane(&self, p: Pos2, at: DVec3) -> DVec3 {
        let (o, d) = self.ray(p);
        let n = self.camera.forward();
        let denom = d.dot(n);
        if denom.abs() < 1e-12 {
            return at;
        }
        o + d * ((at - o).dot(n) / denom)
    }

    /// Millimetres per point at `at`.
    pub fn mm_per_point(&self, at: DVec3) -> f64 {
        let Some(a) = self.screen_of(at) else {
            return 1.0;
        };
        let b = a + vec2(100.0, 0.0);
        (self.on_plane(b, at) - self.on_plane(a, at)).length() / 100.0
    }
}

/// A part of the gizmo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// Move along scene axis `k`.
    Move(usize),
    /// Move across the view.
    Free,
    /// Turn about scene axis `k`.
    Turn(usize),
    /// Size along the shape's axis `k`.
    Size(usize),
    /// Size evenly.
    SizeAll,
}

/// A drag under way: the handle and the gizmo as it began.
#[derive(Debug, Clone, Copy)]
struct Drag {
    handle: Handle,
    from: Pos2,
    centre: DVec3,
    rotation: DQuat,
    size: DVec3,
    /// Where the drag began on the handle: along a Move axis, or on the
    /// view's plane for Free.
    start: DVec3,
}

/// The gizmo and what it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Gizmo {
    /// The centre: the pivot, the plain median.
    pub centre: DVec3,
    /// The turn from the scene's axes.
    pub rotation: DQuat,
    /// The size along each of the shape's axes, mm.
    pub size: DVec3,
    /// Whether it sizes (Primitives) or only moves and turns (Split).
    pub sizes: bool,
    /// What it turns and sizes about, when not its own centre (0.0.30).
    pub pivot: Option<DVec3>,
    /// Whether it turns (else it only moves; 0.0.42).
    pub turns: bool,
    hover: Option<Handle>,
    drag: Option<(Handle, Pos2, DVec3, DQuat, DVec3, DVec3)>,
}

impl Gizmo {
    /// A gizmo at `centre`, square to the scene, of `size`.
    pub fn new(centre: DVec3, size: DVec3, sizes: bool) -> Self {
        Self {
            centre,
            rotation: DQuat::IDENTITY,
            size,
            sizes,
            pivot: None,
            turns: true,
            hover: None,
            drag: None,
        }
    }

    /// A gizmo at `centre` that only moves: a modifier's handle (0.0.42).
    pub fn mover(centre: DVec3) -> Self {
        Self {
            turns: false,
            ..Self::new(centre, DVec3::ONE, false)
        }
    }

    /// Whether a drag is under way.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Takes the pointer: finds the handle under it, starts, moves and
    /// ends drags. Returns whether the gizmo has the pointer (the canvas
    /// leaves it alone).
    pub fn input(&mut self, ui: &egui::Ui, response: &egui::Response, lens: &Lens) -> bool {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        if let Some(d) = self.drag.map(drag_of) {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.centre = d.centre;
                self.rotation = d.rotation;
                self.size = d.size;
                self.drag = None;
                return true;
            }
            if response.dragged_by(egui::PointerButton::Primary)
                && let Some(p) = pointer
            {
                self.follow(&d, p, lens, ctrl);
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
            }
            return true;
        }
        self.hover = pointer.and_then(|p| self.handle_at(p, lens));
        if let Some(h) = self.hover
            && response.drag_started_by(egui::PointerButton::Primary)
        {
            let from = ui
                .input(|i| i.pointer.press_origin())
                .or(pointer)
                .unwrap_or_default();
            let start = match h {
                Handle::Move(k) => self.centre + axis(k) * along(lens, from, self.centre, axis(k)),
                _ => lens.on_plane(from, self.centre),
            };
            self.drag = Some((h, from, self.centre, self.rotation, self.size, start));
            return true;
        }
        self.hover.is_some()
    }

    /// Sets the gizmo from drag `d` with the pointer at `p`.
    fn follow(&mut self, d: &Drag, p: Pos2, lens: &Lens, ctrl: bool) {
        let Some(s) = lens.screen_of(d.centre) else {
            return;
        };
        match d.handle {
            Handle::Move(k) => {
                let a = axis(k);
                let t = along(lens, p, d.centre, a) - a.dot(d.start - d.centre);
                let t = if ctrl { t.round() } else { t };
                self.centre = d.centre + a * t;
            }
            Handle::Free => {
                let mut m = lens.on_plane(p, d.centre) - d.start;
                if ctrl {
                    m = m.round();
                }
                self.centre = d.centre + m;
            }
            Handle::Turn(k) => {
                let a = axis(k);
                let angle = |q: Pos2| f64::from((q.y - s.y).atan2(q.x - s.x));
                let facing = if a.dot(-lens.camera.forward()) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let mut turn = -(angle(p) - angle(d.from)) * facing;
                if ctrl {
                    let step = 15f64.to_radians();
                    turn = (turn / step).round() * step;
                }
                let q = DQuat::from_axis_angle(a, turn);
                self.rotation = (q * d.rotation).normalize();
                if let Some(c) = self.pivot {
                    self.centre = c + q * (d.centre - c);
                }
            }
            Handle::Size(k) => {
                let tip = lens.screen_of(d.centre + d.rotation * axis(k) * self.arm(lens));
                let Some(tip) = tip else { return };
                let u = (tip - s).normalized();
                let was = (d.from - s).dot(u);
                if was.abs() < 1.0 {
                    return;
                }
                let r = snap(f64::from((p - s).dot(u) / was), ctrl);
                let mut size = d.size;
                size[k] = (d.size[k] * r).max(1e-3);
                self.size = size;
                if let Some(c) = self.pivot {
                    let mut local = d.rotation.inverse() * (d.centre - c);
                    local[k] *= size[k] / d.size[k];
                    self.centre = c + d.rotation * local;
                }
            }
            Handle::SizeAll => {
                let was = (d.from - s).length();
                if was < 1.0 {
                    return;
                }
                let r = snap(f64::from((p - s).length() / was), ctrl);
                self.size = (d.size * r).max(DVec3::splat(1e-3));
                if let Some(c) = self.pivot {
                    self.centre = c + (d.centre - c) * (self.size.x / d.size.x);
                }
            }
        }
    }

    /// The arms' length at the centre, mm.
    fn arm(&self, lens: &Lens) -> f64 {
        ARM * lens.mm_per_point(self.centre)
    }

    /// The handle under screen point `p`, if any; the nearest first.
    fn handle_at(&self, p: Pos2, lens: &Lens) -> Option<Handle> {
        let s = lens.screen_of(self.centre)?;
        if (p - s).length() < REACH + 2.0 {
            return Some(Handle::Free);
        }
        let arm = self.arm(lens);
        if self.sizes {
            for k in 0..3 {
                if let Some(q) = lens.screen_of(self.centre + self.rotation * axis(k) * arm * 0.6)
                    && (p - q).length() < REACH
                {
                    return Some(Handle::Size(k));
                }
            }
        }
        for k in 0..3 {
            if let Some(q) = lens.screen_of(self.centre + axis(k) * arm)
                && segment_distance(p, s, q) < REACH
                && (p - s).length() > REACH * 2.0
            {
                return Some(Handle::Move(k));
            }
        }
        for k in (0..3).filter(|_| self.turns) {
            let ring = self.ring(lens, k, arm * 0.85);
            if polyline_distance(p, &ring) < REACH * 0.8 {
                return Some(Handle::Turn(k));
            }
        }
        if self.sizes && ((p - s).length() - ARM as f32 * 1.1).abs() < REACH * 0.8 {
            return Some(Handle::SizeAll);
        }
        None
    }

    /// The ring about scene axis `k` of radius `r` mm, on screen.
    fn ring(&self, lens: &Lens, k: usize, r: f64) -> Vec<Pos2> {
        let (u, v) = (axis((k + 1) % 3), axis((k + 2) % 3));
        (0..=48)
            .filter_map(|i| {
                let a = i as f64 / 48.0 * std::f64::consts::TAU;
                lens.screen_of(self.centre + (u * a.cos() + v * a.sin()) * r)
            })
            .collect()
    }

    /// Draws the gizmo.
    pub fn draw(&self, painter: &Painter, lens: &Lens) {
        let Some(s) = lens.screen_of(self.centre) else {
            return;
        };
        let hot = self.drag.map(|d| d.0).or(self.hover);
        let colour = |h: Handle, base: Color32| if hot == Some(h) { HOT } else { base };
        let arm = self.arm(lens);
        for (k, base) in AXIS_COLOURS.iter().enumerate().filter(|_| self.turns) {
            let ring = self.ring(lens, k, arm * 0.85);
            let c = colour(Handle::Turn(k), base.gamma_multiply(0.8));
            painter.add(egui::Shape::line(ring, Stroke::new(1.5, c)));
        }
        if self.sizes {
            painter.circle_stroke(
                s,
                ARM as f32 * 1.1,
                Stroke::new(1.2, colour(Handle::SizeAll, Color32::from_gray(235))),
            );
        }
        for (k, &base) in AXIS_COLOURS.iter().enumerate() {
            let Some(q) = lens.screen_of(self.centre + axis(k) * arm) else {
                continue;
            };
            let c = colour(Handle::Move(k), base);
            painter.line_segment([s, q], Stroke::new(2.5, c));
            let dir = (q - s).normalized();
            let side = vec2(-dir.y, dir.x) * 5.0;
            painter.add(egui::Shape::convex_polygon(
                vec![q + dir * 10.0, q + side, q - side],
                c,
                Stroke::NONE,
            ));
        }
        if self.sizes {
            for (k, &base) in AXIS_COLOURS.iter().enumerate() {
                if let Some(q) = lens.screen_of(self.centre + self.rotation * axis(k) * arm * 0.6) {
                    let c = colour(Handle::Size(k), base);
                    painter.rect_filled(egui::Rect::from_center_size(q, vec2(9.0, 9.0)), 1.0, c);
                }
            }
        }
        painter.circle_filled(s, 5.0, colour(Handle::Free, Color32::from_gray(245)));
        painter.circle_stroke(s, 5.0, Stroke::new(1.0, Color32::from_gray(40)));
        if let Some(c) = self.pivot.filter(|c| (*c - self.centre).length() > 1e-9)
            && let Some(q) = lens.screen_of(c)
        {
            painter.circle_stroke(q, 4.0, Stroke::new(1.5, HOT));
            painter.circle_filled(q, 1.5, HOT);
        }
    }
}

fn drag_of(d: (Handle, Pos2, DVec3, DQuat, DVec3, DVec3)) -> Drag {
    Drag {
        handle: d.0,
        from: d.1,
        centre: d.2,
        rotation: d.3,
        size: d.4,
        start: d.5,
    }
}

/// Scene axis `k`.
pub fn axis(k: usize) -> DVec3 {
    match k {
        0 => DVec3::X,
        1 => DVec3::Y,
        _ => DVec3::Z,
    }
}

/// How far along the line through `at` in direction `a` the ray under `p`
/// passes nearest it, mm.
fn along(lens: &Lens, p: Pos2, at: DVec3, a: DVec3) -> f64 {
    let (o, d) = lens.ray(p);
    // The nearest points of two lines.
    let w = at - o;
    let (b, dd, e) = (a.dot(d), d.dot(d), a.dot(w));
    let f = d.dot(w);
    let denom = dd - b * b;
    if denom.abs() < 1e-12 {
        return 0.0;
    }
    (b * f - dd * e) / denom
}

/// A size ratio, in tenths with `ctrl`, never below a hundredth.
fn snap(r: f64, ctrl: bool) -> f64 {
    let r = if ctrl { (r * 10.0).round() / 10.0 } else { r };
    r.max(0.01)
}

/// Distance from `p` to the segment `a`–`b`, points.
fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length()
}

/// Distance from `p` to the polyline `line`, points.
fn polyline_distance(p: Pos2, line: &[Pos2]) -> f32 {
    line.windows(2)
        .map(|w| segment_distance(p, w[0], w[1]))
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens() -> Lens {
        Lens {
            camera: Camera::default(),
            rect: egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
        }
    }

    #[test]
    fn the_lens_goes_to_the_screen_and_back() {
        let l = lens();
        let q = l.camera.target + DVec3::new(3.0, -2.0, 1.0);
        let s = l.screen_of(q).unwrap();
        let back = l.on_plane(s, q);
        assert!((back - q).length() < 1e-3, "{back} {q}");
        assert!(l.mm_per_point(q) > 0.0);
    }

    #[test]
    fn a_move_arrow_follows_the_pointer_along_its_axis() {
        let l = lens();
        let mut g = Gizmo::new(l.camera.target, DVec3::splat(10.0), true);
        let s = l.screen_of(g.centre).unwrap();
        let tip = l.screen_of(g.centre + DVec3::X * g.arm(&l)).unwrap();
        // Take the X arrow half way, and drag it on.
        let from = s + (tip - s) * 0.7;
        assert_eq!(g.handle_at(from, &l), Some(Handle::Move(0)));
        let start = g.centre + DVec3::X * along(&l, from, g.centre, DVec3::X);
        let d = drag_of((Handle::Move(0), from, g.centre, g.rotation, g.size, start));
        let to = s + (tip - s) * 1.4;
        g.follow(&d, to, &l, false);
        let moved = g.centre - d.centre;
        assert!(moved.x > 0.0 && moved.y.abs() < 1e-9 && moved.z.abs() < 1e-9);
        g.follow(&d, to, &l, true);
        assert_eq!(
            (g.centre - d.centre).x.fract(),
            0.0,
            "Ctrl moves by whole mm"
        );
    }

    #[test]
    fn a_size_handle_sizes_its_own_axis() {
        let l = lens();
        let mut g = Gizmo::new(l.camera.target, DVec3::new(10.0, 6.0, 4.0), true);
        let s = l.screen_of(g.centre).unwrap();
        let q = l.screen_of(g.centre + DVec3::X * g.arm(&l) * 0.6).unwrap();
        assert_eq!(g.handle_at(q, &l), Some(Handle::Size(0)));
        let d = drag_of((Handle::Size(0), q, g.centre, g.rotation, g.size, g.centre));
        g.follow(&d, s + (q - s) * 2.0, &l, false);
        assert!((g.size.x - 20.0).abs() < 1e-3, "{}", g.size.x);
        assert_eq!((g.size.y, g.size.z), (6.0, 4.0));
    }

    #[test]
    fn a_ring_turns_and_ctrl_steps_by_15_degrees() {
        let l = lens();
        let mut g = Gizmo::new(l.camera.target, DVec3::splat(10.0), false);
        let s = l.screen_of(g.centre).unwrap();
        let d = drag_of((
            Handle::Turn(2),
            s + vec2(50.0, 0.0),
            g.centre,
            g.rotation,
            g.size,
            g.centre,
        ));
        g.follow(&d, s + vec2(50.0, -20.0), &l, true);
        let (ax, angle) = g.rotation.to_axis_angle();
        let deg = angle.to_degrees();
        assert!((deg / 15.0 - (deg / 15.0).round()).abs() < 1e-6, "{deg}");
        assert!(deg > 1.0 && ax.z.abs() > 0.99);
        assert!(g.handle_at(pos2(5.0, 5.0), &l).is_none());
    }

    #[test]
    fn about_a_pivot_the_centre_turns_and_sizes_round_it() {
        let l = lens();
        let mut g = Gizmo::new(l.camera.target, DVec3::splat(10.0), true);
        let c = g.centre - DVec3::new(5.0, 0.0, 0.0);
        g.pivot = Some(c);
        let s = l.screen_of(g.centre).unwrap();
        let d = drag_of((
            Handle::Turn(2),
            s + vec2(50.0, 0.0),
            g.centre,
            g.rotation,
            g.size,
            g.centre,
        ));
        g.follow(&d, s + vec2(0.0, -50.0), &l, true);
        // The centre keeps its distance from the pivot and has moved.
        assert!(((g.centre - c).length() - 5.0).abs() < 1e-9);
        assert!((g.centre - d.centre).length() > 0.1);
        let (ax, angle) = g.rotation.to_axis_angle();
        let back = c + DQuat::from_axis_angle(ax, angle) * (d.centre - c);
        assert!((back - g.centre).length() < 1e-9);
        // Sized evenly by 2 about the pivot: twice as far from it.
        let mut g = Gizmo::new(l.camera.target, DVec3::splat(10.0), true);
        g.pivot = Some(c);
        let s = l.screen_of(g.centre).unwrap();
        let from = s + vec2(80.0, 0.0);
        let d = drag_of((
            Handle::SizeAll,
            from,
            g.centre,
            g.rotation,
            g.size,
            g.centre,
        ));
        g.follow(&d, s + vec2(160.0, 0.0), &l, false);
        assert!((g.size.x - 20.0).abs() < 1e-6);
        assert!(((g.centre - c).length() - 10.0).abs() < 1e-6);
    }
}
