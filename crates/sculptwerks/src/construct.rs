//! SculptWerks — the Construct tools on the canvas | v0.0.30 | Tuesday 24 November 2026
//!
//! The Volume tab's Construct group at work on the canvas (production notes
//! §4.1, §4.2; M06 0.0.18). Each tool gathers its shape here; Enter (or
//! Apply in Operation Inputs) hands it to the shell as a [`Built`], which
//! joins it into the field (`werks_volume::construct`) as one undo step.
//! Ctrl + Enter does the other of Add and Subtract.
//!
//! * **Primitives:** a click on the surface (or the plane through the
//!   view's centre) places the chosen primitive there at the Size, square
//!   to the scene; the gizmo moves, turns and sizes it. Drawn as a wire.
//! * **Spline Sweep:** clicks lay points on the surface; Backspace takes the
//!   last back; the curve runs through them (Catmull-Rom), drawn with the
//!   profile at each point.
//! * **Lathe:** a drag draws the profile beside the axis, the view's
//!   vertical through the canvas's centre (drawn dashed); a new drag draws
//!   it again. Drawn with its mirror across the axis.
//! * **Split:** the gizmo holds the cutting plane, through the active
//!   object's median point and square to X to start; it moves and turns.
//!
//! Esc clears what is gathered (during a gizmo drag it puts the drag back).

use egui::{Color32, Painter, Pos2, Stroke};
use werks_geom::{DVec2, DVec3};
use werks_volume::construct::{Lathe, Placed, Profile, Sweep};

use crate::gizmo::{Gizmo, Lens};
use crate::settings::{ConstructValues, SweepProfile};

/// The preview's wire.
const WIRE: Color32 = Color32::from_rgb(255, 150, 30);
/// A wire for taking away.
const WIRE_SUBTRACT: Color32 = Color32::from_rgb(70, 190, 255);

/// A Construct tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructTool {
    /// Primitives.
    Primitives,
    /// Spline Sweep.
    Sweep,
    /// Lathe.
    Lathe,
    /// Split.
    Split,
}

impl ConstructTool {
    /// The tool of a panel button's name.
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "Primitives" => Self::Primitives,
            "Spline Sweep" => Self::Sweep,
            "Lathe" => Self::Lathe,
            "Split" => Self::Split,
            _ => return None,
        })
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Primitives => "Primitives",
            Self::Sweep => "Spline Sweep",
            Self::Lathe => "Lathe",
            Self::Split => "Split",
        }
    }

    /// The bottom line's hint.
    pub fn hint(self, started: bool) -> &'static str {
        match (self, started) {
            (Self::Primitives, false) => {
                "Click Places The Primitive · Then Move, Turn And Size It With The Gizmo"
            }
            (Self::Primitives, true) => {
                "Drag The Gizmo · Enter Applies · Ctrl + Enter Inverts · Esc Clears"
            }
            (Self::Sweep, false) => "Click Points Along The Curve",
            (Self::Sweep, true) => {
                "Click More Points · Backspace Takes One Back · Enter Lays The Sweep · Esc Clears"
            }
            (Self::Lathe, false) => "Drag Beside The Dashed Axis To Draw The Profile",
            (Self::Lathe, true) => {
                "Enter Revolves The Profile · Ctrl + Enter Inverts · Drag Again To Redraw · Esc Clears"
            }
            (Self::Split, _) => "Move And Turn The Plane With The Gizmo · Enter Splits",
        }
    }
}

/// A shape ready to join into the field.
#[derive(Debug, Clone, PartialEq)]
pub enum Built {
    /// A primitive.
    Primitive(Placed),
    /// A sweep.
    Sweep(Sweep),
    /// A lathe.
    Lathe(Lathe),
    /// A split: a point on the plane and its normal.
    Split(DVec3, DVec3),
}

/// The lathe's drawing: its frame (a point on the axis, the axis, the
/// view's right) and the profile drawn, as world points on the view's
/// plane.
#[derive(Debug, Clone, PartialEq)]
struct Drawing {
    origin: DVec3,
    axis: DVec3,
    right: DVec3,
    points: Vec<DVec3>,
}

/// A Construct tool at work.
#[derive(Debug, Clone, PartialEq)]
pub struct Construct {
    /// Which.
    pub tool: ConstructTool,
    gizmo: Option<Gizmo>,
    points: Vec<DVec3>,
    drawing: Option<Drawing>,
    drawing_now: bool,
    /// The values, set by the shell each frame.
    pub values: ConstructValues,
    /// The view's up when the sweep began (the rectangle's height).
    up: DVec3,
    apply: Option<(Built, bool)>,
}

impl Construct {
    /// Tool `tool`, nothing gathered yet.
    pub fn new(tool: ConstructTool, values: ConstructValues) -> Self {
        Self {
            tool,
            gizmo: None,
            points: Vec::new(),
            drawing: None,
            drawing_now: false,
            values,
            up: DVec3::Z,
            apply: None,
        }
    }

    /// Whether something is gathered.
    pub fn started(&self) -> bool {
        match self.tool {
            ConstructTool::Primitives | ConstructTool::Split => self.gizmo.is_some(),
            ConstructTool::Sweep => !self.points.is_empty(),
            ConstructTool::Lathe => self.drawing.is_some(),
        }
    }

    /// Clears what is gathered.
    pub fn clear(&mut self) {
        self.gizmo = None;
        self.points.clear();
        self.drawing = None;
        self.drawing_now = false;
    }

    /// Split's plane: placed at `median`, square to X, if not yet placed.
    pub fn place_plane(&mut self, median: DVec3, size: f64) {
        if self.tool == ConstructTool::Split && self.gizmo.is_none() {
            self.gizmo = Some(Gizmo::new(median, DVec3::splat(size), false));
        }
    }

    /// What the gizmo turns and sizes about, from the Pivot Point: a point,
    /// or `None` for its own centre (0.0.30, SD-SW-010).
    pub fn set_pivot(&mut self, pivot: Option<DVec3>) {
        if let Some(g) = &mut self.gizmo
            && !g.dragging()
        {
            g.pivot = pivot;
        }
    }

    /// Takes the shape Enter (or Apply) asked for, with whether to invert.
    pub fn take_apply(&mut self) -> Option<(Built, bool)> {
        self.apply.take()
    }

    /// Asks for the shape gathered (Apply in Operation Inputs).
    pub fn request(&mut self, invert: bool) {
        if let Some(b) = self.built() {
            self.apply = Some((b, invert));
            if self.tool != ConstructTool::Split {
                self.clear();
            } else {
                // The plane is placed again on the parts next frame.
                self.gizmo = None;
            }
        }
    }

    /// The shape gathered, if there is one.
    pub fn built(&self) -> Option<Built> {
        let v = &self.values;
        match self.tool {
            ConstructTool::Primitives => self.gizmo.as_ref().map(|g| {
                Built::Primitive(Placed {
                    kind: v.primitive.primitive(),
                    centre: g.centre,
                    rotation: g.rotation,
                    size: g.size,
                })
            }),
            ConstructTool::Sweep => (!self.points.is_empty()).then(|| {
                Built::Sweep(Sweep {
                    points: curve(&self.points, self.step()),
                    profile: self.profile(),
                    up: self.up,
                })
            }),
            ConstructTool::Lathe => self.lathe().map(Built::Lathe),
            ConstructTool::Split => self
                .gizmo
                .as_ref()
                .map(|g| Built::Split(g.centre, g.rotation * DVec3::X)),
        }
    }

    fn profile(&self) -> Profile {
        let v = &self.values;
        match v.profile {
            SweepProfile::Circle => Profile::Circle(v.radius.max(1e-3)),
            SweepProfile::Rectangle => Profile::Rectangle(v.width.max(1e-3), v.height.max(1e-3)),
        }
    }

    /// The curve's step: a quarter of the profile, so its joins stay close.
    fn step(&self) -> f64 {
        let v = &self.values;
        match v.profile {
            SweepProfile::Circle => v.radius,
            SweepProfile::Rectangle => v.width.min(v.height),
        }
        .max(1e-3)
            * 0.25
    }

    fn lathe(&self) -> Option<Lathe> {
        let d = self.drawing.as_ref()?;
        let up = d.axis;
        let drawn: Vec<DVec2> = d
            .points
            .iter()
            .map(|&q| DVec2::new((q - d.origin).dot(d.right), (q - d.origin).dot(up)))
            .collect();
        Lathe::closed(d.origin, up, &drawn)
    }

    /// Takes the pointer and keys. `surface` finds the point under a screen
    /// position (the surface, else the view's plane). Returns whether the
    /// tool used the pointer (the canvas leaves it alone).
    pub fn input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        lens: &Lens,
        surface: &dyn Fn(Pos2) -> DVec3,
    ) -> bool {
        let mut used = false;
        if let Some(g) = &mut self.gizmo {
            used = g.input(ui, response, lens);
        }
        let dragging = self.gizmo.as_ref().is_some_and(Gizmo::dragging);
        if !dragging {
            let (enter, ctrl, esc, back) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.modifiers.ctrl,
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Backspace),
                )
            });
            if enter {
                self.request(ctrl);
            } else if esc && self.tool != ConstructTool::Split {
                self.clear();
            } else if back && self.tool == ConstructTool::Sweep {
                self.points.pop();
            }
        }
        if used {
            return true;
        }
        let pointer = ui.input(|i| i.pointer.hover_pos());
        match self.tool {
            ConstructTool::Primitives => {
                if response.clicked_by(egui::PointerButton::Primary)
                    && let Some(p) = pointer
                {
                    let at = surface(p);
                    self.gizmo = Some(Gizmo::new(
                        at,
                        DVec3::splat(self.values.size.max(1e-3)),
                        true,
                    ));
                    return true;
                }
            }
            ConstructTool::Sweep => {
                if response.clicked_by(egui::PointerButton::Primary)
                    && let Some(p) = pointer
                {
                    if self.points.is_empty() {
                        self.up = lens.camera.up();
                    }
                    self.points.push(surface(p));
                    return true;
                }
            }
            ConstructTool::Lathe => {
                if response.drag_started_by(egui::PointerButton::Primary) {
                    let c = lens.camera;
                    self.drawing = Some(Drawing {
                        origin: c.target,
                        axis: c.up(),
                        right: c.right(),
                        points: Vec::new(),
                    });
                    self.drawing_now = true;
                }
                if self.drawing_now
                    && let (Some(d), Some(p)) = (&mut self.drawing, pointer)
                {
                    let q = lens.on_plane(p, d.origin);
                    let far = d
                        .points
                        .last()
                        .is_none_or(|&l| lens.screen_of(l).is_none_or(|s| (s - p).length() > 3.0));
                    if far {
                        d.points.push(q);
                    }
                }
                if self.drawing_now && !ui.input(|i| i.pointer.primary_down()) {
                    self.drawing_now = false;
                    if self.lathe().is_none() {
                        self.drawing = None;
                    }
                }
                return self.drawing_now || response.dragged_by(egui::PointerButton::Primary);
            }
            ConstructTool::Split => {}
        }
        false
    }

    /// Draws what is gathered: the wire and the gizmo.
    pub fn draw(&self, painter: &Painter, lens: &Lens) {
        let colour = if self.values.subtract {
            WIRE_SUBTRACT
        } else {
            WIRE
        };
        let stroke = Stroke::new(1.4, colour);
        let line = |pts: &[DVec3]| {
            let s: Vec<Pos2> = pts.iter().filter_map(|&q| lens.screen_of(q)).collect();
            painter.add(egui::Shape::line(s, stroke));
        };
        match (self.tool, self.built()) {
            (ConstructTool::Primitives, Some(Built::Primitive(p))) => {
                for l in primitive_wire(&p) {
                    line(&l);
                }
            }
            (ConstructTool::Sweep, built) => {
                for &q in &self.points {
                    if let Some(s) = lens.screen_of(q) {
                        painter.circle_filled(s, 3.5, colour);
                    }
                }
                if let Some(Built::Sweep(s)) = built {
                    line(&s.points);
                    let r = match s.profile {
                        Profile::Circle(r) => r,
                        Profile::Rectangle(w, h) => w.max(h) * 0.5,
                    };
                    for w in s.points.windows(2).step_by(4) {
                        let t = (w[1] - w[0]).normalize_or_zero();
                        line(&circle(w[0], t, r));
                    }
                }
            }
            (ConstructTool::Lathe, _) => {
                let c = lens.camera;
                let (o, up) = self
                    .drawing
                    .as_ref()
                    .map_or((c.target, c.up()), |d| (d.origin, d.axis));
                let half = lens.mm_per_point(o) * f64::from(lens.rect.height());
                if let (Some(a), Some(b)) =
                    (lens.screen_of(o - up * half), lens.screen_of(o + up * half))
                {
                    painter.add(egui::Shape::dashed_line(
                        &[a, b],
                        Stroke::new(1.0, Color32::from_gray(90)),
                        6.0,
                        5.0,
                    ));
                }
                if let Some(d) = &self.drawing {
                    line(&d.points);
                    let mirrored: Vec<DVec3> = d
                        .points
                        .iter()
                        .map(|&q| q - d.right * (2.0 * (q - d.origin).dot(d.right)))
                        .collect();
                    painter.add(egui::Shape::line(
                        mirrored.iter().filter_map(|&q| lens.screen_of(q)).collect(),
                        Stroke::new(1.0, colour.gamma_multiply(0.5)),
                    ));
                }
            }
            (ConstructTool::Split, Some(Built::Split(at, n))) => {
                let size = self.gizmo.as_ref().map_or(10.0, |g| g.size.x);
                let (u, v) = (
                    n.any_orthonormal_vector(),
                    n.cross(n.any_orthonormal_vector()),
                );
                let corners: Vec<DVec3> = [
                    (-1.0, -1.0),
                    (1.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, 1.0),
                    (-1.0, -1.0),
                ]
                .iter()
                .map(|&(a, b)| at + (u * a + v * b) * size * 0.5)
                .collect();
                line(&corners);
            }
            _ => {}
        }
        if let Some(g) = &self.gizmo {
            g.draw(painter, lens);
        }
    }
}

/// Points along a Catmull-Rom curve through `points`, about `step` mm
/// apart; the ends repeated so it passes through them.
pub fn curve(points: &[DVec3], step: f64) -> Vec<DVec3> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = vec![points[0]];
    for i in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let n = ((p2 - p1).length() / step).ceil().clamp(1.0, 2000.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                (p1 * 2.0
                    + (p2 - p0) * t
                    + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2
                    + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3)
                    * 0.5,
            );
        }
    }
    out
}

/// A circle of radius `r` about `c`, square to `n`.
fn circle(c: DVec3, n: DVec3, r: f64) -> Vec<DVec3> {
    let n = if n == DVec3::ZERO { DVec3::Z } else { n };
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    (0..=24)
        .map(|i| {
            let a = i as f64 / 24.0 * std::f64::consts::TAU;
            c + (u * a.cos() + v * a.sin()) * r
        })
        .collect()
}

/// A primitive's wire: lines in the scene, mm.
pub fn primitive_wire(p: &Placed) -> Vec<Vec<DVec3>> {
    use werks_volume::construct::Primitive as K;
    let to = |q: DVec3| p.centre + p.rotation * (q * p.size);
    let ring = |z: f64, r: f64| -> Vec<DVec3> {
        (0..=32)
            .map(|i| {
                let a = i as f64 / 32.0 * std::f64::consts::TAU;
                to(DVec3::new(r * a.cos(), r * a.sin(), z))
            })
            .collect()
    };
    let side = |a: f64, z0: f64, r0: f64, z1: f64, r1: f64| {
        vec![
            to(DVec3::new(r0 * a.cos(), r0 * a.sin(), z0)),
            to(DVec3::new(r1 * a.cos(), r1 * a.sin(), z1)),
        ]
    };
    let quarter = |k: usize| k as f64 * std::f64::consts::FRAC_PI_2;
    match p.kind {
        K::Sphere => {
            let mut out = vec![ring(0.0, 0.5)];
            for turn in [0.0, std::f64::consts::FRAC_PI_2] {
                out.push(
                    (0..=32)
                        .map(|i| {
                            let a = i as f64 / 32.0 * std::f64::consts::TAU;
                            let (s, c) = turn.sin_cos();
                            to(DVec3::new(
                                0.5 * a.cos() * c,
                                0.5 * a.cos() * s,
                                0.5 * a.sin(),
                            ))
                        })
                        .collect(),
                );
            }
            out
        }
        K::Box => {
            let c = |x: f64, y: f64, z: f64| to(DVec3::new(x, y, z) * 0.5);
            let mut out = Vec::new();
            for z in [-1.0, 1.0] {
                out.push(vec![
                    c(-1.0, -1.0, z),
                    c(1.0, -1.0, z),
                    c(1.0, 1.0, z),
                    c(-1.0, 1.0, z),
                    c(-1.0, -1.0, z),
                ]);
            }
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                out.push(vec![c(x, y, -1.0), c(x, y, 1.0)]);
            }
            out
        }
        K::Cylinder => {
            let mut out = vec![ring(-0.5, 0.5), ring(0.5, 0.5)];
            out.extend((0..4).map(|k| side(quarter(k), -0.5, 0.5, 0.5, 0.5)));
            out
        }
        K::Cone => {
            let mut out = vec![ring(-0.5, 0.5)];
            out.extend((0..4).map(|k| side(quarter(k), -0.5, 0.5, 0.5, 0.0)));
            out
        }
        K::Torus => {
            vec![
                ring(0.0, 0.5),
                ring(0.0, 0.3),
                ring(0.1, 0.4),
                ring(-0.1, 0.4),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::PrimitiveKind;
    use werks_geom::DQuat;

    #[test]
    fn the_curve_passes_through_its_points() {
        let pts = [
            DVec3::ZERO,
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, 10.0, 0.0),
        ];
        let c = curve(&pts, 1.0);
        assert_eq!(c[0], pts[0]);
        assert!(c.iter().any(|&q| (q - pts[1]).length() < 1e-9));
        assert_eq!(*c.last().unwrap(), pts[2]);
        // Spans a little past the step where the curve bends.
        assert!(c.windows(2).all(|w| (w[1] - w[0]).length() <= 1.6));
        assert_eq!(curve(&pts[..1], 1.0), vec![DVec3::ZERO]);
    }

    #[test]
    fn each_tool_builds_its_shape() {
        let values = ConstructValues::default();
        let mut c = Construct::new(ConstructTool::Primitives, values);
        assert!(c.built().is_none());
        c.gizmo = Some(Gizmo::new(DVec3::ONE, DVec3::splat(4.0), true));
        c.values.primitive = PrimitiveKind::Cone;
        match c.built() {
            Some(Built::Primitive(p)) => {
                assert_eq!(p.kind, werks_volume::construct::Primitive::Cone);
                assert_eq!((p.centre, p.size), (DVec3::ONE, DVec3::splat(4.0)));
            }
            other => panic!("{other:?}"),
        }
        c.request(true);
        assert!(matches!(c.take_apply(), Some((Built::Primitive(_), true))));
        assert!(!c.started(), "cleared once applied");

        let mut s = Construct::new(ConstructTool::Sweep, values);
        s.points = vec![DVec3::ZERO, DVec3::X * 10.0];
        let Some(Built::Sweep(sweep)) = s.built() else {
            panic!()
        };
        assert!(sweep.points.len() > 20, "laid close together");

        let mut l = Construct::new(ConstructTool::Lathe, values);
        l.drawing = Some(Drawing {
            origin: DVec3::ZERO,
            axis: DVec3::Z,
            right: DVec3::X,
            points: vec![DVec3::new(3.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 8.0)],
        });
        let Some(Built::Lathe(lathe)) = l.built() else {
            panic!()
        };
        assert!(lathe.distance(DVec3::new(0.0, 3.0, 4.0)) < 0.0);

        let mut p = Construct::new(ConstructTool::Split, values);
        p.place_plane(DVec3::ONE, 20.0);
        p.gizmo.as_mut().unwrap().rotation = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
        let Some(Built::Split(at, n)) = p.built() else {
            panic!()
        };
        assert_eq!(at, DVec3::ONE);
        assert!((n - DVec3::Y).length() < 1e-9, "turned a quarter: Y");
    }

    #[test]
    fn every_primitive_has_a_wire() {
        for kind in PrimitiveKind::ALL {
            let p = Placed {
                kind: kind.primitive(),
                centre: DVec3::ZERO,
                rotation: DQuat::IDENTITY,
                size: DVec3::splat(10.0),
            };
            let wire = primitive_wire(&p);
            assert!(!wire.is_empty());
            for l in wire {
                assert!(l.len() >= 2);
                assert!(l.iter().all(|q| q.abs().max_element() <= 5.0 + 1e-9));
            }
        }
    }
}
