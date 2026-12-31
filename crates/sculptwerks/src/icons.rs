//! SculptWerks — tool icons | v0.0.37 | Monday 30 November 2026
//!
//! Line icons for the Operations Bar and its panels, drawn as vectors with
//! the egui painter. Drawing them in code (rather than shipping image files)
//! keeps them sharp at any display scale, lets them follow the theme colour
//! and the disabled state, and adds no dependencies.
//!
//! A tool without an icon yet shows a short text label.
//!
//! Each icon is described in a unit square (0..1, y down) and scaled into the
//! button. [`paint`] returns `false` for an unknown name so the caller can fall
//! back to its label.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2};

/// Draws the icon `name` into `rect`. Returns `false` if there is no icon.
pub fn paint(painter: &Painter, rect: Rect, name: &str, color: Color32) -> bool {
    let p = Pen {
        painter,
        rect: rect.shrink(rect.width() * 0.16),
        stroke: Stroke::new(1.5, color),
        color,
    };
    match name {
        // ----- tools -----
        "Orbit" => {
            p.ellipse((0.5, 0.5), 0.42, 0.22);
            p.dot((0.5, 0.5));
            p.poly(&[(0.78, 0.18), (0.92, 0.5), (0.68, 0.36)], false);
        }
        "Pan" => {
            p.line((0.5, 0.15), (0.5, 0.85));
            p.line((0.15, 0.5), (0.85, 0.5));
            p.circle((0.5, 0.5), 0.12);
        }
        "Zoom" => {
            p.circle((0.42, 0.42), 0.28);
            p.line((0.62, 0.62), (0.9, 0.9));
        }
        "Zoom Extents" => {
            p.circle((0.45, 0.45), 0.22);
            p.line((0.61, 0.61), (0.8, 0.8));
            for (a, b, c) in [
                ((0.05, 0.25), (0.05, 0.05), (0.25, 0.05)),
                ((0.75, 0.05), (0.95, 0.05), (0.95, 0.25)),
                ((0.05, 0.75), (0.05, 0.95), (0.25, 0.95)),
            ] {
                p.poly(&[a, b, c], false);
            }
        }
        "Undo" => {
            p.poly(
                &[(0.85, 0.8), (0.85, 0.5), (0.65, 0.35), (0.15, 0.35)],
                false,
            );
            p.line((0.15, 0.35), (0.35, 0.15));
            p.line((0.15, 0.35), (0.35, 0.55));
        }
        "Redo" => {
            p.poly(
                &[(0.15, 0.8), (0.15, 0.5), (0.35, 0.35), (0.85, 0.35)],
                false,
            );
            p.line((0.85, 0.35), (0.65, 0.15));
            p.line((0.85, 0.35), (0.65, 0.55));
        }
        // The select modes as the suite draws them (SD-SW-001).
        "Select Vertices" => {
            // Four points, nothing joining them.
            for c in [(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)] {
                p.blob(c, 0.09);
            }
        }
        "Select Edges" => {
            // The same four points, joined.
            p.poly(&[(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)], true);
            for c in [(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)] {
                p.blob(c, 0.09);
            }
        }
        "Select Faces" => {
            // A face alone, no points.
            p.face(&[(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)]);
        }
        "Mirror" => {
            p.dashed((0.5, 0.05), (0.5, 0.95));
            p.poly(&[(0.4, 0.25), (0.08, 0.75), (0.4, 0.75)], true);
            p.poly(&[(0.6, 0.25), (0.92, 0.75), (0.6, 0.75)], true);
        }
        "Smooth" => {
            // A jagged line and the smooth one it becomes.
            p.line((0.08, 0.4), (0.3, 0.2));
            p.line((0.3, 0.2), (0.5, 0.45));
            p.line((0.5, 0.45), (0.7, 0.18));
            p.line((0.7, 0.18), (0.92, 0.4));
            p.curve(|t| (0.08 + 0.84 * t, 0.75 - 0.08 * (t * PI).sin()));
        }
        "Hollow" => {
            p.poly(
                &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
                true,
            );
            p.poly(&[(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)], true);
        }
        // The Pivot Point choices and the Object group (0.0.30, SD-SW-010).
        "Bounding Box Center" => {
            // A dashed box round its centre point.
            p.dashed_rect((0.1, 0.1), (0.9, 0.9));
            p.dot((0.5, 0.5));
        }
        "3D Cursor" => {
            // Blender's cursor: a ring with cross hairs.
            p.circle((0.5, 0.5), 0.26);
            p.line((0.5, 0.05), (0.5, 0.3));
            p.line((0.5, 0.7), (0.5, 0.95));
            p.line((0.05, 0.5), (0.3, 0.5));
            p.line((0.7, 0.5), (0.95, 0.5));
        }
        "Individual Origins" => {
            // Two pieces, each with its own point.
            p.poly(
                &[(0.08, 0.15), (0.45, 0.15), (0.45, 0.52), (0.08, 0.52)],
                true,
            );
            p.poly(
                &[(0.55, 0.48), (0.92, 0.48), (0.92, 0.85), (0.55, 0.85)],
                true,
            );
            p.dot((0.265, 0.335));
            p.dot((0.735, 0.665));
        }
        "Median Point" => {
            // Three points and their middle.
            p.dot((0.15, 0.8));
            p.dot((0.85, 0.75));
            p.dot((0.45, 0.15));
            p.circle((0.48, 0.57), 0.09);
        }
        "Active Element" => {
            // A face with one corner filled bright.
            p.poly(
                &[(0.12, 0.12), (0.88, 0.12), (0.88, 0.88), (0.12, 0.88)],
                true,
            );
            p.blob((0.88, 0.12), 0.12);
        }
        "Transform" => {
            p.line((0.5, 0.08), (0.5, 0.92));
            p.line((0.08, 0.5), (0.92, 0.5));
            for (a, b, c) in [
                ((0.4, 0.18), (0.5, 0.08), (0.6, 0.18)),
                ((0.4, 0.82), (0.5, 0.92), (0.6, 0.82)),
                ((0.18, 0.4), (0.08, 0.5), (0.18, 0.6)),
                ((0.82, 0.4), (0.92, 0.5), (0.82, 0.6)),
            ] {
                p.poly(&[a, b, c], false);
            }
        }
        "Set Origin" => {
            // A box with its origin dot moved to the middle.
            p.dashed_rect((0.1, 0.1), (0.9, 0.9));
            p.dot((0.5, 0.5));
            p.line((0.2, 0.8), (0.42, 0.58));
            p.poly(&[(0.3, 0.58), (0.42, 0.58), (0.42, 0.7)], false);
        }
        "Object Boolean" => {
            // Two solids overlapping (0.0.37).
            p.circle((0.37, 0.5), 0.3);
            p.circle((0.63, 0.5), 0.3);
        }
        // ----- selection -----
        "Tweak" => {
            // A pointer.
            pointer(&p, (0.3, 0.12), 0.75);
        }
        "Select Box" => {
            // A dashed box, a pointer at its far corner.
            p.dashed_rect((0.08, 0.08), (0.62, 0.62));
            pointer(&p, (0.55, 0.55), 0.42);
        }
        "Select Lasso" => {
            // A dashed loop with its tail.
            let ring: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * TAU;
                    (0.5 + 0.38 * a.cos(), 0.38 + 0.25 * a.sin())
                })
                .collect();
            for pair in ring.chunks(2) {
                if let [a, b] = pair {
                    p.line(*a, *b);
                }
            }
            p.poly(&[(0.5, 0.63), (0.42, 0.78), (0.52, 0.92)], false);
        }
        "Vertex Groups" => {
            // Faces in two sets, one outlined round.
            p.dashed_rect((0.08, 0.08), (0.56, 0.56));
            for (x, y) in [(0.14f32, 0.14f32), (0.32, 0.14), (0.14, 0.32), (0.32, 0.32)] {
                p.square((x + 0.09, y + 0.09), 0.07);
            }
            for (x, y) in [(0.62f32, 0.62f32), (0.8, 0.62), (0.62, 0.8)] {
                p.square((x + 0.05, y + 0.05), 0.06);
            }
        }
        "Select Circle" => {
            // A brush circle round a dot.
            p.circle((0.5, 0.5), 0.38);
            p.dot((0.5, 0.5));
        }
        "Select All" => {
            p.dashed_rect((0.1, 0.1), (0.9, 0.9));
            for y in [0.3f32, 0.43, 0.57, 0.7] {
                p.line((0.25, y), (0.75, y));
            }
        }
        "Select None" => {
            p.dashed_rect((0.1, 0.1), (0.9, 0.9));
        }
        "Invert" => {
            p.dashed_rect((0.1, 0.1), (0.9, 0.9));
            p.line((0.5, 0.1), (0.5, 0.9));
            for y in [0.3f32, 0.43, 0.57, 0.7] {
                p.line((0.55, y), (0.8, y));
            }
        }
        // ----- the top bar's display switch -----
        "Display Wireframe" => {
            // A cube, every edge, the hidden ones too.
            cube(&p);
            hidden_edges(&p);
        }
        "Display Solid" => {
            // A cube, its faces shaded by lines.
            cube(&p);
            for y in [0.5f32, 0.62, 0.74] {
                p.line((0.22, y), (0.58, y));
            }
        }
        "Display Solid + Edges" => {
            // A cube, shaded, its faces divided.
            cube(&p);
            for y in [0.56f32, 0.7] {
                p.line((0.22, y), (0.58, y));
            }
            p.line((0.4, 0.4), (0.4, 0.92));
        }
        "Shade Flat" => {
            // A sphere of flat facets.
            p.poly(
                &[
                    (0.5, 0.1),
                    (0.85, 0.3),
                    (0.85, 0.7),
                    (0.5, 0.9),
                    (0.15, 0.7),
                    (0.15, 0.3),
                ],
                true,
            );
            p.line((0.15, 0.3), (0.85, 0.7));
            p.line((0.5, 0.1), (0.5, 0.9));
        }
        "Shade Smooth" => {
            // A sphere, a soft highlight.
            p.circle((0.5, 0.5), 0.4);
            p.arc((0.5, 0.5), 0.26, PI * 1.05, PI * 1.45);
        }
        "Shade Matcap" => {
            // A sphere, a bright spot and a rim.
            p.circle((0.5, 0.5), 0.4);
            p.dot((0.38, 0.36));
            p.arc((0.5, 0.5), 0.32, FRAC_PI_2 * 0.1, FRAC_PI_2 * 1.4);
        }
        "X-Ray" => {
            // A cube seen through: its hidden edges dashed, an eye.
            cube(&p);
            hidden_edges(&p);
            p.ellipse((0.66, 0.66), 0.22, 0.12);
            p.dot((0.66, 0.66));
        }
        "Subdivide" => {
            // One triangle split into four.
            p.poly(&[(0.08, 0.88), (0.92, 0.88), (0.5, 0.12)], true);
            p.poly(&[(0.29, 0.5), (0.71, 0.5), (0.5, 0.88)], true);
        }
        // ----- the strip and the display switch -----
        "Statistics" => {
            // A bar chart.
            p.line((0.1, 0.9), (0.9, 0.9));
            for (x, top) in [(0.25f32, 0.55f32), (0.45, 0.25), (0.65, 0.4), (0.85, 0.15)] {
                p.poly(
                    &[
                        (x - 0.07, 0.9),
                        (x - 0.07, top),
                        (x + 0.05, top),
                        (x + 0.05, 0.9),
                    ],
                    false,
                );
            }
        }
        "View Pie" => {
            // A ring cut into eight choices round a small centre.
            p.circle((0.5, 0.5), 0.44);
            p.circle((0.5, 0.5), 0.12);
            for i in 0..8 {
                let a = TAU * (i as f32 + 0.5) / 8.0;
                let (s, c) = a.sin_cos();
                p.line(
                    (0.5 + 0.12 * c, 0.5 + 0.12 * s),
                    (0.5 + 0.44 * c, 0.5 + 0.44 * s),
                );
            }
        }
        "Perspective" => {
            // A box whose far face is smaller: its sides converge.
            p.poly(
                &[(0.08, 0.38), (0.62, 0.38), (0.62, 0.92), (0.08, 0.92)],
                true,
            );
            p.poly(
                &[(0.5, 0.12), (0.84, 0.12), (0.84, 0.46), (0.5, 0.46)],
                true,
            );
            p.line((0.08, 0.38), (0.5, 0.12));
            p.line((0.62, 0.38), (0.84, 0.12));
            p.line((0.62, 0.92), (0.84, 0.46));
        }
        "Parallel" => {
            // A box whose far face is the same size: its sides stay parallel.
            p.poly(&[(0.08, 0.4), (0.6, 0.4), (0.6, 0.92), (0.08, 0.92)], true);
            p.poly(&[(0.4, 0.08), (0.92, 0.08), (0.92, 0.6), (0.4, 0.6)], true);
            p.line((0.08, 0.4), (0.4, 0.08));
            p.line((0.6, 0.4), (0.92, 0.08));
            p.line((0.6, 0.92), (0.92, 0.6));
        }
        _ => return false,
    }
    true
}

/// Unit-square drawing helper.
struct Pen<'a> {
    painter: &'a Painter,
    rect: Rect,
    stroke: Stroke,
    color: Color32,
}

impl Pen<'_> {
    fn at(&self, (x, y): (f32, f32)) -> Pos2 {
        pos2(
            self.rect.min.x + x * self.rect.width(),
            self.rect.min.y + y * self.rect.height(),
        )
    }

    fn scale(&self, r: f32) -> f32 {
        r * self.rect.width()
    }

    fn line(&self, a: (f32, f32), b: (f32, f32)) {
        self.painter
            .line_segment([self.at(a), self.at(b)], self.stroke);
    }

    fn poly(&self, pts: &[(f32, f32)], closed: bool) {
        let mut v: Vec<Pos2> = pts.iter().map(|p| self.at(*p)).collect();
        if closed && let Some(first) = v.first().copied() {
            v.push(first);
        }
        self.painter.add(egui::Shape::line(v, self.stroke));
    }

    /// A filled point of radius `r` (unit square).
    fn blob(&self, c: (f32, f32), r: f32) {
        self.painter
            .circle_filled(self.at(c), self.scale(r), self.color);
    }

    /// A shaded face with its outline (convex points, unit square).
    fn face(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|p| self.at(*p)).collect();
        self.painter.add(egui::Shape::convex_polygon(
            v,
            self.color.gamma_multiply(0.45),
            self.stroke,
        ));
    }

    fn dot(&self, c: (f32, f32)) {
        self.painter
            .circle_filled(self.at(c), self.stroke.width * 1.4, self.color);
    }

    fn square(&self, c: (f32, f32), h: f32) {
        self.poly(
            &[
                (c.0 - h, c.1 - h),
                (c.0 + h, c.1 - h),
                (c.0 + h, c.1 + h),
                (c.0 - h, c.1 + h),
            ],
            true,
        );
    }

    fn circle(&self, c: (f32, f32), r: f32) {
        self.painter
            .circle_stroke(self.at(c), self.scale(r), self.stroke);
    }

    fn arc(&self, c: (f32, f32), r: f32, a0: f32, a1: f32) {
        self.curve(|t| {
            let a = a0 + (a1 - a0) * t;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        });
    }

    fn ellipse(&self, c: (f32, f32), rx: f32, ry: f32) {
        self.curve(|t| {
            let a = TAU * t;
            (c.0 + rx * a.cos(), c.1 + ry * a.sin())
        });
    }

    fn curve(&self, f: impl Fn(f32) -> (f32, f32)) {
        let v: Vec<Pos2> = (0..=24).map(|i| self.at(f(i as f32 / 24.0))).collect();
        self.painter.add(egui::Shape::line(v, self.stroke));
    }

    fn dashed(&self, a: (f32, f32), b: (f32, f32)) {
        self.painter.extend(egui::Shape::dashed_line(
            &[self.at(a), self.at(b)],
            self.stroke,
            self.scale(0.1),
            self.scale(0.07),
        ));
    }

    fn dashed_rect(&self, a: (f32, f32), b: (f32, f32)) {
        let pts = [
            self.at(a),
            self.at((b.0, a.1)),
            self.at(b),
            self.at((a.0, b.1)),
            self.at(a),
        ];
        self.painter.extend(egui::Shape::dashed_line(
            &pts,
            self.stroke,
            self.scale(0.1),
            self.scale(0.07),
        ));
    }
}

/// Every icon name (used to choose icon or text label, and by the tests).
pub const NAMES: &[&str] = &[
    "Orbit",
    "Pan",
    "Zoom",
    "Zoom Extents",
    "Undo",
    "Redo",
    "Select Vertices",
    "Select Edges",
    "Select Faces",
    "Mirror",
    "Smooth",
    "Hollow",
    "Select All",
    "Select None",
    "Invert",
    "Tweak",
    "Select Box",
    "Select Lasso",
    "Select Circle",
    "Vertex Groups",
    "Display Wireframe",
    "Display Solid",
    "Display Solid + Edges",
    "Shade Flat",
    "Shade Smooth",
    "Shade Matcap",
    "X-Ray",
    "Subdivide",
    "Statistics",
    "View Pie",
    "Perspective",
    "Parallel",
    "Bounding Box Center",
    "3D Cursor",
    "Individual Origins",
    "Median Point",
    "Active Element",
    "Transform",
    "Set Origin",
    "Object Boolean",
];

/// A cube in a three-quarter view: front square, back square up and right,
/// their visible corners joined.
fn cube(p: &Pen<'_>) {
    p.poly(&[(0.2, 0.35), (0.6, 0.35), (0.6, 0.92), (0.2, 0.92)], true);
    p.poly(
        &[(0.4, 0.12), (0.85, 0.12), (0.85, 0.69), (0.6, 0.92)],
        false,
    );
    p.line((0.2, 0.35), (0.4, 0.12));
    p.line((0.6, 0.35), (0.85, 0.12));
}

/// The cube's three hidden edges, dashed, from its hidden back corner.
fn hidden_edges(p: &Pen<'_>) {
    let corner = (0.4, 0.69);
    p.dashed(corner, (0.4, 0.12));
    p.dashed(corner, (0.85, 0.69));
    p.dashed(corner, (0.2, 0.92));
}

/// A pointer with its tip at `tip`, `size` tall.
fn pointer(p: &Pen<'_>, tip: (f32, f32), size: f32) {
    let at = |x: f32, y: f32| (tip.0 + x * size, tip.1 + y * size);
    p.poly(
        &[
            at(0.0, 0.0),
            at(0.0, 0.75),
            at(0.18, 0.58),
            at(0.3, 0.85),
            at(0.4, 0.8),
            at(0.28, 0.54),
            at(0.52, 0.54),
        ],
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_name_draws_and_others_do_not() {
        let ctx = egui::Context::default();
        let painter = Painter::new(
            ctx,
            egui::LayerId::background(),
            Rect::from_min_size(Pos2::ZERO, egui::vec2(34.0, 34.0)),
        );
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(34.0, 34.0));
        for name in NAMES {
            assert!(paint(&painter, rect, name, Color32::BLACK), "{name}");
        }
        assert!(!paint(&painter, rect, "No Such Tool", Color32::BLACK));
    }
}
