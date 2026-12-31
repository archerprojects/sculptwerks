//! SculptWerks — selection tools on the canvas | v0.0.19 | Tuesday 17 November 2026
//!
//! Blender's select tools (production notes §5 item 4):
//! **Tweak** (click), **Select Box**, **Select Lasso** and **Select
//! Circle**, picking points, edges or faces by the select mode
//! (`werks_mesh::selection::Kind`).
//! Each finds what lies under a shape on screen; the mode in
//! Operation Inputs says how they join the selection
//! (`werks_mesh::selection::Mode`), and while dragging, as the suite's keys
//! (SD-SW-003), Ctrl adds and Shift takes away;
//! Ctrl + Shift keeps the mode in Operation Inputs, whose icons also reach
//! Difference and Intersect. A Tweak drag (SD-SW-015)
//! begun on empty canvas or on what is not selected boxes as Select Box;
//! begun on the selection, it moves the selection in the plane facing the
//! camera, one undo step (a surface object only: on a volume object the
//! field would be left behind); Select Box never moves. A Tweak click: Ctrl adds,
//! Shift takes away,
//! Ctrl + Shift selects the shortest path from the last item picked. Circle
//! has Set, Extend and Subtract only, as Blender's has.
//!
//! **By direction, as SketchUp's** (SD-SW-011; the suite's UI standard §3.3):
//! a Box dragged left to right, or a Lasso drawn counterclockwise on
//! screen, is a **window** and takes only what lies wholly inside; dragged
//! right to left, or drawn clockwise, a **crossing**, and takes what it
//! touches ([`box_crossing`], [`lasso_crossing`]). Points are taken inside
//! either way; edges and faces wholly inside, or touched. Circle takes what
//! it touches. This replaces Blender's rule below for Box and Lasso edges.
//!
//! What a shape takes, as Blender takes it:
//!
//! * **Faces, Solid:** every face with a pixel showing inside the shape,
//!   read from the canvas's face-ID image (`werks_render::renderer`), so
//!   faces hidden behind others are never taken; **X-Ray and Wireframe:**
//!   every face whose centre lies inside the shape, front and back alike.
//! * **Points:** every point inside the shape; in Solid only points that
//!   show, a face of theirs in the face-ID image at the point
//!   ([`IdImage::shows`]).
//! * **Edges:** Box and Lasso take the edges with both ends inside, or if
//!   there are none, the edges crossing the shape, as Blender's do; Circle
//!   takes the edges it touches ([`Shape::crosses`]). In Solid only edges
//!   that show along their length.
//!
//! Tweak takes the face under the cursor, or the point or edge nearest it
//! within [`TWEAK_REACH`] ([`nearest`]).
//!
//! The canvas (`canvas.rs`) drives the drags and keeps the images; this
//! file holds the shapes and the finding, apart from the GPU, so they can
//! be tested. A select tool works on the active object's raw mesh, which the
//! canvas then shows in place of the sculpt mesh.

use egui::{Pos2, Rect};
use werks_mesh::selection::Mode;

/// How far from the cursor Tweak reaches for a point or edge, in points.
pub const TWEAK_REACH: f32 = 12.0;

/// A select tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectTool {
    /// A click picks the face under the cursor.
    Tweak,
    /// A dragged box.
    Box,
    /// A drawn loop.
    Lasso,
    /// A circle painted across the surface.
    Circle,
}

impl SelectTool {
    /// The tool of a button's name.
    pub fn of(name: &str) -> Option<Self> {
        [Self::Tweak, Self::Box, Self::Lasso, Self::Circle]
            .into_iter()
            .find(|t| t.name() == name)
    }

    /// The tool's name, as on its button.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tweak => "Tweak",
            Self::Box => "Select Box",
            Self::Lasso => "Select Lasso",
            Self::Circle => "Select Circle",
        }
    }

    /// The modes the tool offers, as Blender's: five for Box and Lasso,
    /// three for Circle, none for Tweak (a click sets, Shift flips).
    pub fn modes(self) -> &'static [Mode] {
        match self {
            Self::Tweak => &[],
            Self::Box | Self::Lasso => &[
                Mode::Set,
                Mode::Extend,
                Mode::Subtract,
                Mode::Difference,
                Mode::Intersect,
            ],
            Self::Circle => &[Mode::Set, Mode::Extend, Mode::Subtract],
        }
    }

    /// The mode a drag uses: `mode` from Operation Inputs, unless Ctrl
    /// (Extend) or Shift (Subtract) is held (SD-SW-003); both together keep
    /// `mode`.
    pub fn mode_with(self, mode: Mode, shift: bool, ctrl: bool) -> Mode {
        match (shift, ctrl) {
            (false, true) => Mode::Extend,
            (true, false) => Mode::Subtract,
            _ => mode,
        }
    }

    /// The hint for the status line.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Tweak => {
                "Click To Select · Drag Boxes (Left To Right Wholly Inside, Right To Left Touching) · Drag The Selection To Move It · Ctrl Adds · Shift Takes Away · Ctrl + Shift + Click Selects The Path · Click Nothing Clears"
            }
            Self::Box => {
                "Drag Left To Right: What Is Wholly Inside · Right To Left: What It Touches · Ctrl Adds · Shift Takes Away"
            }
            Self::Lasso => {
                "Draw Counterclockwise: What Is Wholly Inside · Clockwise: What It Touches · Ctrl Adds · Shift Takes Away"
            }
            Self::Circle => "Paint Over The Mesh · Ctrl Adds · Shift Takes Away",
        }
    }
}

/// A mode's label on its button and its hover text.
pub fn mode_label(mode: Mode) -> (&'static str, &'static str) {
    match mode {
        Mode::Set => ("Set", "Set A New Selection"),
        Mode::Extend => ("+", "Extend: Add To The Selection"),
        Mode::Subtract => ("−", "Subtract: Take Away From The Selection"),
        Mode::Difference => ("Diff", "Difference: Flip What Is Found"),
        Mode::Intersect => ("Int", "Intersect: Keep Only What Is Also Found"),
    }
}

/// A shape on screen, in pixels of the face-ID image.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A box.
    Box(Rect),
    /// A closed loop through these points.
    Lasso(Vec<Pos2>),
    /// A circle: centre and radius.
    Circle(Pos2, f32),
}

impl Shape {
    /// Whether `p` lies inside.
    pub fn contains(&self, p: Pos2) -> bool {
        match self {
            Self::Box(r) => r.contains(p),
            Self::Lasso(points) => inside_loop(points, p),
            Self::Circle(c, r) => (p - *c).length_sq() <= r * r,
        }
    }

    /// Whether the segment from `a` to `b` lies partly inside.
    pub fn crosses(&self, a: Pos2, b: Pos2) -> bool {
        if self.contains(a) || self.contains(b) {
            return true;
        }
        match self {
            Self::Box(r) => {
                let c = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                ];
                (0..4).any(|i| segments_cross(a, b, c[i], c[(i + 1) % 4]))
            }
            Self::Lasso(points) => {
                let n = points.len();
                (0..n).any(|i| segments_cross(a, b, points[i], points[(i + 1) % n]))
            }
            Self::Circle(c, r) => segment_distance(*c, a, b) <= *r,
        }
    }

    /// The smallest box holding the shape.
    pub fn bounds(&self) -> Rect {
        match self {
            Self::Box(r) => *r,
            Self::Lasso(points) => Rect::from_points(points),
            Self::Circle(c, r) => Rect::from_center_size(*c, egui::vec2(2.0 * r, 2.0 * r)),
        }
    }
}

/// Whether a Box dragged from `from` to `to` is a crossing: right to left
/// (SketchUp's; a straight up or down drag is a window).
pub fn box_crossing(from: Pos2, to: Pos2) -> bool {
    to.x < from.x
}

/// Whether a Lasso through `points` (screen, y down) was drawn clockwise as
/// seen on screen: a crossing (SketchUp's). The shoelace sum is positive
/// for a clockwise loop when y runs down.
pub fn lasso_crossing(points: &[Pos2]) -> bool {
    let n = points.len();
    let sum: f32 = (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    sum > 0.0
}

/// Whether a face with corners `corners` (on screen; `None` for a corner
/// not on screen) is taken by `shape`: wholly inside for a window, or
/// touched (a corner inside, a side crossing, or its middle inside) for a
/// crossing.
pub fn face_taken(
    corners: &[Option<Pos2>],
    middle: Option<Pos2>,
    shape: &Shape,
    crossing: bool,
) -> bool {
    if crossing {
        let n = corners.len();
        middle.is_some_and(|m| shape.contains(m))
            || (0..n).any(|i| match (corners[i], corners[(i + 1) % n]) {
                (Some(a), Some(b)) => shape.crosses(a, b),
                (Some(a), None) | (None, Some(a)) => shape.contains(a),
                _ => false,
            })
    } else {
        !corners.is_empty() && corners.iter().all(|c| c.is_some_and(|c| shape.contains(c)))
    }
}

/// How far `p` lies from the segment from `a` to `b`.
pub fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len = ab.length_sq();
    let t = if len > 0.0 {
        ((p - a).dot(ab) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length()
}

/// Whether the segments `a`–`b` and `c`–`d` cross.
fn segments_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let side = |p: Pos2, q: Pos2, r: Pos2| (q - p).x * (r - p).y - (q - p).y * (r - p).x;
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// The candidate nearest the cursor within `reach`: each candidate with
/// its distance.
pub fn nearest<T>(candidates: impl Iterator<Item = (T, f32)>, reach: f32) -> Option<T> {
    candidates
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}

/// Whether `p` lies inside the closed loop through `points`, by the
/// even-odd rule (a loop crossing itself takes what it wraps once).
fn inside_loop(points: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    let n = points.len();
    for i in 0..n {
        let (a, b) = (points[i], points[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

/// A face-ID image: the display triangle nearest the camera at each pixel,
/// plus one (0: none), row by row from the top.
pub struct IdImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// One entry per pixel.
    pub ids: Vec<u32>,
}

impl IdImage {
    /// The display triangle at pixel `p`, if any.
    pub fn at(&self, p: Pos2) -> Option<u32> {
        let (x, y) = (p.x.floor(), p.y.floor());
        if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
            return None;
        }
        let id = self.ids[y as usize * self.width as usize + x as usize];
        id.checked_sub(1)
    }

    /// The display triangles showing within `reach` pixels of `p` (a
    /// square), sorted, each once.
    pub fn near(&self, p: Pos2, reach: f32) -> Vec<u32> {
        self.triangles_in(&Shape::Box(Rect::from_center_size(
            p,
            egui::vec2(2.0 * reach, 2.0 * reach),
        )))
    }

    /// Whether a display triangle `wanted` says yes to shows within `reach`
    /// pixels of `p`.
    pub fn shows(&self, p: Pos2, reach: f32, wanted: impl Fn(u32) -> bool) -> bool {
        self.near(p, reach).into_iter().any(wanted)
    }

    /// The display triangles with a pixel inside `shape` (a pixel counts
    /// by its centre), sorted, each once.
    pub fn triangles_in(&self, shape: &Shape) -> Vec<u32> {
        let b = shape.bounds();
        let x0 = b.min.x.floor().max(0.0) as u32;
        let y0 = b.min.y.floor().max(0.0) as u32;
        let x1 = (b.max.x.ceil().max(0.0) as u32).min(self.width);
        let y1 = (b.max.y.ceil().max(0.0) as u32).min(self.height);
        let mut out = Vec::new();
        for y in y0..y1 {
            for x in x0..x1 {
                let id = self.ids[y as usize * self.width as usize + x as usize];
                if id != 0 && shape.contains(egui::pos2(x as f32 + 0.5, y as f32 + 0.5)) {
                    out.push(id - 1);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The faces of the display triangles `triangles`, given each triangle's
/// face; sorted, each once.
pub fn faces_of(triangles: &[u32], triangle_face: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = triangles
        .iter()
        .filter_map(|&t| triangle_face.get(t as usize).copied())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The faces whose centre (`centres[f]`, on screen; `None` for a removed
/// face or one behind the camera) lies inside `shape`.
pub fn faces_by_centre(centres: &[Option<Pos2>], shape: &Shape) -> Vec<u32> {
    let b = shape.bounds();
    centres
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_some_and(|p| b.contains(p) && shape.contains(p)))
        .map(|(f, _)| f as u32)
        .collect()
}

/// The display triangles of the face that triangle `t` belongs to: the run
/// of triangles with its face, first and one past the last.
pub fn face_triangles(t: u32, triangle_face: &[u32]) -> (u32, u32) {
    let Some(&face) = triangle_face.get(t as usize) else {
        return (0, 0);
    };
    let mut first = t as usize;
    while first > 0 && triangle_face[first - 1] == face {
        first -= 1;
    }
    let mut end = t as usize + 1;
    while end < triangle_face.len() && triangle_face[end] == face {
        end += 1;
    }
    (first as u32, end as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn shapes_hold_what_they_wrap() {
        let r = Shape::Box(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        assert!(r.contains(pos2(5.0, 5.0)) && !r.contains(pos2(11.0, 5.0)));
        let c = Shape::Circle(pos2(0.0, 0.0), 5.0);
        assert!(c.contains(pos2(3.0, 4.0)) && !c.contains(pos2(4.0, 4.0)));
        // An L-shaped loop: its notch is outside.
        let l = Shape::Lasso(vec![
            pos2(0.0, 0.0),
            pos2(10.0, 0.0),
            pos2(10.0, 4.0),
            pos2(4.0, 4.0),
            pos2(4.0, 10.0),
            pos2(0.0, 10.0),
        ]);
        assert!(l.contains(pos2(2.0, 8.0)) && l.contains(pos2(8.0, 2.0)));
        assert!(!l.contains(pos2(8.0, 8.0)), "the notch");
        assert_eq!(
            l.bounds(),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0))
        );
    }

    #[test]
    fn the_image_gives_only_triangles_showing_inside() {
        // 4 × 2 pixels: triangles 0 and 1 on the left, 5 on the right,
        // nothing in one pixel.
        let image = IdImage {
            width: 4,
            height: 2,
            ids: vec![1, 2, 6, 0, 1, 1, 6, 6],
        };
        assert_eq!(image.at(pos2(1.5, 0.5)), Some(1));
        assert_eq!(image.at(pos2(3.5, 0.5)), None);
        assert_eq!(image.at(pos2(-1.0, 0.5)), None);
        let left = Shape::Box(Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0)));
        assert_eq!(image.triangles_in(&left), [0, 1]);
        let all = Shape::Box(Rect::from_min_max(pos2(-5.0, -5.0), pos2(50.0, 50.0)));
        assert_eq!(image.triangles_in(&all), [0, 1, 5]);
        // Faces: triangles 0 and 1 are one quad.
        let tri_face = [7, 7, 8, 8, 9, 9];
        assert_eq!(faces_of(&image.triangles_in(&all), &tri_face), [7, 9]);
        assert_eq!(face_triangles(1, &tri_face), (0, 2));
        assert_eq!(face_triangles(4, &tri_face), (4, 6));
    }

    #[test]
    fn x_ray_takes_faces_by_their_centres() {
        let centres = [
            Some(pos2(1.0, 1.0)),
            None,
            Some(pos2(20.0, 1.0)),
            Some(pos2(2.0, 2.0)),
        ];
        let shape = Shape::Circle(pos2(0.0, 0.0), 5.0);
        assert_eq!(faces_by_centre(&centres, &shape), [0, 3]);
    }

    #[test]
    fn segments_cross_shapes_and_the_nearest_is_found() {
        let b = Shape::Box(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        assert!(
            b.crosses(pos2(-5.0, 5.0), pos2(15.0, 5.0)),
            "straight through"
        );
        assert!(!b.crosses(pos2(-5.0, -5.0), pos2(15.0, -5.0)), "past");
        let c = Shape::Circle(pos2(0.0, 0.0), 2.0);
        assert!(c.crosses(pos2(-5.0, 1.0), pos2(5.0, 1.0)));
        assert!(!c.crosses(pos2(-5.0, 3.0), pos2(5.0, 3.0)));
        assert_eq!(
            segment_distance(pos2(5.0, 3.0), pos2(0.0, 0.0), pos2(10.0, 0.0)),
            3.0
        );
        assert_eq!(
            segment_distance(pos2(13.0, 4.0), pos2(0.0, 0.0), pos2(10.0, 0.0)),
            5.0
        );
        let found = nearest([(7, 4.0), (8, 1.5), (9, 20.0)].into_iter(), 12.0);
        assert_eq!(found, Some(8));
        assert_eq!(nearest([(9, 20.0)].into_iter(), 12.0), None);
    }

    #[test]
    fn the_direction_decides_window_or_crossing() {
        assert!(!box_crossing(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        assert!(box_crossing(pos2(10.0, 0.0), pos2(0.0, 10.0)));
        // On screen (y down): right, down, left is clockwise.
        let cw = [
            pos2(0.0, 0.0),
            pos2(10.0, 0.0),
            pos2(10.0, 10.0),
            pos2(0.0, 10.0),
        ];
        assert!(lasso_crossing(&cw));
        let ccw: Vec<_> = cw.iter().rev().copied().collect();
        assert!(!lasso_crossing(&ccw));
        let shape = Shape::Box(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        let inside = [
            Some(pos2(1.0, 1.0)),
            Some(pos2(3.0, 1.0)),
            Some(pos2(2.0, 3.0)),
        ];
        let half = [
            Some(pos2(5.0, 5.0)),
            Some(pos2(15.0, 5.0)),
            Some(pos2(15.0, 8.0)),
        ];
        let over = [
            Some(pos2(-5.0, -5.0)),
            Some(pos2(20.0, -5.0)),
            Some(pos2(5.0, 30.0)),
        ];
        assert!(face_taken(&inside, None, &shape, false));
        assert!(
            !face_taken(&half, None, &shape, false),
            "a window takes only what is wholly inside"
        );
        assert!(face_taken(&half, None, &shape, true));
        assert!(
            face_taken(&over, Some(pos2(5.0, 5.0)), &shape, true),
            "a face over the whole box is touched"
        );
        assert!(!face_taken(&over, Some(pos2(5.0, 5.0)), &shape, false));
    }

    #[test]
    fn keys_change_the_mode_as_the_suites_do() {
        let b = SelectTool::Box;
        assert_eq!(
            b.mode_with(Mode::Difference, false, false),
            Mode::Difference
        );
        // (shift, ctrl): Ctrl adds, Shift takes away, both keep the mode.
        assert_eq!(b.mode_with(Mode::Set, false, true), Mode::Extend);
        assert_eq!(b.mode_with(Mode::Set, true, false), Mode::Subtract);
        assert_eq!(b.mode_with(Mode::Intersect, true, true), Mode::Intersect);
        assert_eq!(
            SelectTool::Circle.mode_with(Mode::Set, true, true),
            Mode::Set
        );
        assert_eq!(SelectTool::Circle.modes().len(), 3);
        assert_eq!(b.modes().len(), 5);
    }
}
