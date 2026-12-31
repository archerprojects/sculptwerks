//! SculptWerks — the Trim tools | v0.0.45 | Tuesday 8 December 2026
//!
//! Trim Box, Trim Lasso, Trim Line and Trim Polyline (production notes
//! §4.2, Insertion; M11): a shape drawn on the canvas, pushed straight
//! back along the view into a solid (in perspective it widens away from
//! the eye), acts on the active object as one undo step:
//!
//! * **Cut:** the exact Difference with the solid run from in front of the
//!   object to beyond its back.
//! * **Join:** a closed solid Depth deep, centred on the surface under the
//!   shape's middle, added to the object as its own shell; no Boolean.
//! * **Extrude:** a solid from the deepest surface under the shape out to
//!   Depth before the nearest, toward the eye, merged by the exact Union.
//!
//! **Trim Line** cuts away everything on the line's right as drawn, through
//! the object (Ctrl the left); it has no Join or Extrude. **Trim Polyline**
//! is clicked point by point (Enter, or a click on the first point, closes
//! it; Backspace takes back a point; Esc clears) and then works as Lasso.
//!
//! The caps are laid by ear clipping on the exact orientation test
//! (`werks_geom::predicates::orient2d`); a lasso or polyline that crosses
//! itself is refused. When the exact Boolean refuses, the shell asks the
//! Object Boolean's question: through the volume.

use egui::{Pos2, Rect};
use serde::{Deserialize, Serialize};
use werks_brush::engine::View;
use werks_geom::bvh::TriangleBvh;
use werks_geom::predicates::{Turn, orient2d};
use werks_geom::{DVec2, DVec3};
use werks_mesh::raw::RawMesh;
use werks_render::camera::Camera;

use crate::sculpt::CanvasView;

/// Points of a drawn shape closer than this, in pixels, are taken as one.
const MERGE_PX: f64 = 0.5;
/// A Trim Line shorter than this, in pixels, is not taken.
const SHORTEST_LINE_PX: f64 = 2.0;

/// The four Trim tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimTool {
    /// A dragged box.
    Box,
    /// A drawn loop.
    Lasso,
    /// A dragged straight line.
    Line,
    /// Points clicked one by one.
    Polyline,
}

impl TrimTool {
    /// Every tool, in the panel's order.
    pub const ALL: [TrimTool; 4] = [Self::Box, Self::Lasso, Self::Line, Self::Polyline];

    /// The tool's name, as on its button.
    pub fn name(self) -> &'static str {
        match self {
            Self::Box => "Trim Box",
            Self::Lasso => "Trim Lasso",
            Self::Line => "Trim Line",
            Self::Polyline => "Trim Polyline",
        }
    }

    /// The tool of a button's name.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The hint for the bottom line.
    pub fn hint(self, mode: TrimMode, polyline_started: bool) -> &'static str {
        match self {
            Self::Line => {
                "Drag A Line Across The Object: Cuts Away Its Right Side · Ctrl Its Left · Esc Stops"
            }
            Self::Polyline if polyline_started => {
                "Click To Add A Point · Enter Or A Click On The First Point Closes · Backspace Takes Back · Esc Clears"
            }
            Self::Polyline => "Click Points Around What To Trim · Esc Clears",
            Self::Box | Self::Lasso => match mode {
                TrimMode::Cut => "Drag Over The Object: Cuts Through It · Esc Stops",
                TrimMode::Join => "Drag Over The Object: Adds A Closed Piece · Esc Stops",
                TrimMode::Extrude => "Drag Over The Object: Pulls It Out · Esc Stops",
            },
        }
    }
}

/// What a Trim does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrimMode {
    /// The exact Difference, through the object.
    #[default]
    Cut,
    /// A closed piece added as its own shell.
    Join,
    /// A piece pulled out of the surface, merged by the exact Union.
    Extrude,
}

impl TrimMode {
    /// Every mode, in order.
    pub const ALL: [TrimMode; 3] = [Self::Cut, Self::Join, Self::Extrude];

    /// The mode's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cut => "Cut",
            Self::Join => "Join",
            Self::Extrude => "Extrude",
        }
    }
}

/// The Trim tools' values, kept in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrimValues {
    /// What a Trim does.
    pub mode: TrimMode,
    /// Join's and Extrude's depth, mm.
    pub depth: f64,
}

impl Default for TrimValues {
    fn default() -> Self {
        Self {
            mode: TrimMode::Cut,
            depth: 5.0,
        }
    }
}

/// A shape drawn, as the canvas hands it over: the tool, its points in
/// window pixels, Ctrl held, and the view it was drawn in.
pub struct TrimShape {
    /// The tool.
    pub tool: TrimTool,
    /// Its points, window physical pixels: a loop, or a line's two ends.
    pub points: Vec<[f64; 2]>,
    /// Ctrl held as it ended (Trim Line: the other side).
    pub flip: bool,
    /// The camera.
    pub camera: Camera,
    /// The canvas area, points.
    pub rect: Rect,
    /// Pixels per point.
    pub ppp: f32,
}

impl TrimShape {
    fn view(&self) -> CanvasView {
        let reach = self.camera.distance * 1e4 + 1e4;
        CanvasView::new(self.camera, self.rect, self.ppp, reach)
    }

    /// The mode this shape is used with: Trim Line always cuts.
    pub fn mode(&self, mode: TrimMode) -> TrimMode {
        if self.tool == TrimTool::Line {
            TrimMode::Cut
        } else {
            mode
        }
    }
}

/// The screen points of a shape as one loop, window points → pixels.
pub fn pixels(points: &[Pos2], ppp: f32) -> Vec<[f64; 2]> {
    points
        .iter()
        .map(|p| [f64::from(p.x * ppp), f64::from(p.y * ppp)])
        .collect()
}

/// The box from `a` to `b` as a loop.
pub fn box_loop(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let r = Rect::from_two_pos(a, b);
    vec![
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
}

/// Where the ray through pixel `p` of `view` is `s` along the view's
/// forward direction (measured from the world origin).
fn at_depth(view: &CanvasView, p: [f64; 2], s: f64) -> DVec3 {
    let (o, d) = view.ray(p[0], p[1]);
    let n = view.forward();
    let t = (s - o.dot(n)) / d.dot(n).max(1e-12);
    o + d * t
}

/// The loop with near-duplicate points dropped (the closing one too).
fn tidy(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &p in points {
        if out
            .last()
            .is_none_or(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > MERGE_PX)
        {
            out.push(p);
        }
    }
    while out.len() > 1 {
        let (a, b) = (out[0], out[out.len() - 1]);
        if (a[0] - b[0]).hypot(a[1] - b[1]) > MERGE_PX {
            break;
        }
        out.pop();
    }
    out
}

fn v2(p: [f64; 2]) -> DVec2 {
    // Screen y runs down; turned up so the usual turns hold.
    DVec2::new(p[0], -p[1])
}

/// Whether segments `a b` and `c d` cross or touch (sharing no end).
fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (d1, d2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (d3, d4) = (orient2d(c, d, a), orient2d(c, d, b));
    let opposite = |x: Turn, y: Turn| {
        matches!(
            (x, y),
            (Turn::Left, Turn::Right) | (Turn::Right, Turn::Left)
        )
    };
    if opposite(d1, d2) && opposite(d3, d4) {
        return true;
    }
    let on = |p: DVec2, q: DVec2, r: DVec2| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (d1 == Turn::Collinear && on(a, b, c))
        || (d2 == Turn::Collinear && on(a, b, d))
        || (d3 == Turn::Collinear && on(c, d, a))
        || (d4 == Turn::Collinear && on(c, d, b))
}

/// Whether the closed loop `p` crosses itself.
pub fn crosses_itself(p: &[DVec2]) -> bool {
    let n = p.len();
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        for j in i + 1..n {
            // Neighbouring edges share an end.
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if segments_meet(a, b, p[j], p[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

/// The loop's signed area, positive anticlockwise.
fn area(p: &[DVec2]) -> f64 {
    (0..p.len())
        .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]))
        .sum::<f64>()
        * 0.5
}

/// Triangles filling the simple loop `p` (any turn), by ear clipping:
/// indices into `p`, each triangle anticlockwise.
pub fn ear_clip(p: &[DVec2]) -> Option<Vec<[usize; 3]>> {
    if p.len() < 3 {
        return None;
    }
    let mut ring: Vec<usize> = (0..p.len()).collect();
    if area(p) < 0.0 {
        ring.reverse();
    }
    let mut out = Vec::with_capacity(p.len() - 2);
    let inside = |a: DVec2, b: DVec2, c: DVec2, q: DVec2| {
        orient2d(a, b, q) != Turn::Right
            && orient2d(b, c, q) != Turn::Right
            && orient2d(c, a, q) != Turn::Right
    };
    let mut misses = 0;
    let mut i = 0;
    while ring.len() > 3 {
        let n = ring.len();
        let (ia, ib, ic) = (ring[(i + n - 1) % n], ring[i % n], ring[(i + 1) % n]);
        let (a, b, c) = (p[ia], p[ib], p[ic]);
        let turn = orient2d(a, b, c);
        let ear = turn == Turn::Left
            && !ring.iter().any(|&k| {
                k != ia && k != ib && k != ic && p[k] != a && p[k] != b && p[k] != c && {
                    inside(a, b, c, p[k])
                }
            });
        if ear {
            out.push([ia, ib, ic]);
            ring.remove(i % n);
            misses = 0;
        } else if turn == Turn::Collinear && misses >= n {
            // A straight run left: the middle point taken out.
            ring.remove(i % n);
            misses = 0;
        } else {
            i += 1;
            misses += 1;
            if misses > 2 * n {
                return None;
            }
        }
        i %= ring.len().max(1);
    }
    let (a, b, c) = (ring[0], ring[1], ring[2]);
    if orient2d(p[a], p[b], p[c]) == Turn::Left {
        out.push([a, b, c]);
    }
    Some(out)
}

/// A mesh's signed volume.
fn volume(m: &RawMesh) -> f64 {
    let t = m.triangles();
    let p = |i: u32| DVec3::from(m.positions()[i as usize].map(f64::from));
    t.as_chunks::<3>()
        .0
        .iter()
        .map(|c| p(c[0]).dot(p(c[1]).cross(p(c[2]))))
        .sum::<f64>()
        / 6.0
}

/// The solid of loop `points` (pixels) of `view` between depths `near` and
/// `far` along its forward direction: closed, faces out.
fn prism(view: &CanvasView, points: &[[f64; 2]], near: f64, far: f64) -> Result<RawMesh, String> {
    let mut points = tidy(points);
    if points.len() < 3 {
        return Err("The Shape Is Too Small".into());
    }
    let mut flat: Vec<DVec2> = points.iter().map(|&p| v2(p)).collect();
    // Anticlockwise, so the sides turn as the caps do.
    if area(&flat) < 0.0 {
        points.reverse();
        flat.reverse();
    }
    if crosses_itself(&flat) {
        return Err("The Shape Crosses Itself".into());
    }
    let tris = ear_clip(&flat).ok_or("The Shape Could Not Be Filled")?;
    let n = points.len() as u32;
    let mut m = RawMesh::new("Trim");
    for s in [near, far] {
        for &p in &points {
            m.add_vertex(at_depth(view, p, s).as_vec3().to_array());
        }
    }
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for t in &tris {
        let [a, b, c] = t.map(|i| i as u32);
        faces.push(vec![a, b, c]);
        faces.push(vec![n + c, n + b, n + a]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![j, i, n + i]);
        faces.push(vec![j, n + i, n + j]);
    }
    for f in &faces {
        m.add_face(f);
    }
    if volume(&m) < 0.0 {
        let mut flipped = RawMesh::new("Trim");
        for &p in m.positions() {
            flipped.add_vertex(p);
        }
        for f in &faces {
            let r: Vec<u32> = f.iter().rev().copied().collect();
            flipped.add_face(&r);
        }
        m = flipped;
    }
    Ok(m)
}

/// The depths `a`'s box spans along `view`'s forward direction, padded,
/// the near one kept in front of the eye.
fn span(view: &CanvasView, a: &RawMesh) -> Option<(f64, f64)> {
    let (lo, hi) = a.bounds()?;
    let n = view.forward();
    let (lo, hi) = (
        DVec3::from(lo.map(f64::from)),
        DVec3::from(hi.map(f64::from)),
    );
    let mut s = (f64::MAX, f64::MIN);
    for k in 0..8 {
        let c = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        s = (s.0.min(c.dot(n)), s.1.max(c.dot(n)));
    }
    let pad = lo.distance(hi) * 0.01 + 0.5;
    let (eye, _) = view.ray(0.0, 0.0);
    let front = eye.dot(n) + 1e-3;
    Some(((s.0 - pad).max(front), s.1 + pad))
}

/// The depths along `view` at which the rays through `points` (and their
/// middle) first meet `a`: none when they all miss.
fn hits(view: &CanvasView, a: &RawMesh, points: &[[f64; 2]]) -> Vec<f64> {
    let tris = a.triangles();
    let bvh = TriangleBvh::build(a.positions(), &tris);
    let n = view.forward();
    let mid = points
        .iter()
        .fold([0.0, 0.0], |m, p| [m[0] + p[0], m[1] + p[1]]);
    let k = points.len().max(1) as f64;
    let mut rays: Vec<[f64; 2]> = vec![[mid[0] / k, mid[1] / k]];
    // The loop's points and the points between them and the middle.
    for p in points {
        rays.push(*p);
        rays.push([(p[0] + mid[0] / k) * 0.5, (p[1] + mid[1] / k) * 0.5]);
    }
    rays.iter()
        .filter_map(|&p| {
            let (o, d) = view.ray(p[0], p[1]);
            bvh.ray_cast(a.positions(), &tris, o, d)
                .map(|h| h.point.dot(n))
        })
        .collect()
}

/// The solid a Trim of `shape` with `values` uses on object `a`.
pub fn solid(a: &RawMesh, shape: &TrimShape, values: TrimValues) -> Result<RawMesh, String> {
    let view = shape.view();
    let (near, far) = span(&view, a).ok_or("The Object Is Empty")?;
    if shape.tool == TrimTool::Line {
        return line_solid(&view, a, shape, near, far);
    }
    let found = hits(&view, a, &shape.points);
    if found.is_empty() {
        return Err("The Shape Misses The Object".into());
    }
    let depth = values.depth.max(1e-3);
    let (lo, hi) = found
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), &s| (l.min(s), h.max(s)));
    match shape.mode(values.mode) {
        TrimMode::Cut => prism(&view, &shape.points, near, far),
        TrimMode::Join => {
            let middle = found[0];
            prism(
                &view,
                &shape.points,
                middle - depth * 0.5,
                middle + depth * 0.5,
            )
        }
        TrimMode::Extrude => {
            // Into the surface a little past its deepest point under the
            // shape, so the piece always meets it.
            let into = (depth * 0.05).max(0.05);
            prism(&view, &shape.points, lo - depth, hi + into)
        }
    }
}

/// Trim Line's solid: the side right of the line as drawn (left when
/// flipped), wide enough to hold the object, through it.
fn line_solid(
    view: &CanvasView,
    a: &RawMesh,
    shape: &TrimShape,
    near: f64,
    far: f64,
) -> Result<RawMesh, String> {
    let [p, q] = match shape.points.as_slice() {
        [p, .., q] => [*p, *q],
        _ => return Err("Drag A Line".into()),
    };
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let len = dx.hypot(dy);
    if len < SHORTEST_LINE_PX {
        return Err("Drag A Line".into());
    }
    let (ux, uy) = (dx / len, dy / len);
    // Right of the way drawn, screen y down.
    let (mut rx, mut ry) = (-uy, ux);
    if shape.flip {
        (rx, ry) = (-rx, -ry);
    }
    // Long and wide enough to hold the object's box as seen, and no more,
    // so the volume Boolean's field for it stays small.
    let (lo, hi) = a.bounds().ok_or("The Object Is Empty")?;
    let lo = DVec3::from(lo.map(f64::from));
    let hi = DVec3::from(hi.map(f64::from));
    let mut k: f64 = 0.0;
    for c in 0..8 {
        let corner = DVec3::new(
            if c & 1 == 0 { lo.x } else { hi.x },
            if c & 2 == 0 { lo.y } else { hi.y },
            if c & 4 == 0 { lo.z } else { hi.z },
        );
        match pixel_of(shape, corner) {
            Some(px) => k = k.max((px[0] - p[0]).hypot(px[1] - p[1])),
            None => {
                // Behind the eye: wide by the object's size instead.
                let mpp = view.mm_per_pixel((lo + hi) * 0.5).max(1e-9);
                k = k.max(4.0 * lo.distance(hi) / mpp);
            }
        }
    }
    let k = k * 1.5 + 16.0;
    let quad = [
        [p[0] - ux * k, p[1] - uy * k],
        [q[0] + ux * k, q[1] + uy * k],
        [q[0] + ux * k + rx * k, q[1] + uy * k + ry * k],
        [p[0] - ux * k + rx * k, p[1] - uy * k + ry * k],
    ];
    prism(view, &quad, near, far)
}

/// Where world point `p` shows in `shape`'s view, window pixels; `None`
/// behind the eye.
fn pixel_of(shape: &TrimShape, p: DVec3) -> Option<[f64; 2]> {
    let r = shape.rect;
    let aspect = f64::from(r.width()) / f64::from(r.height().max(1.0));
    let clip = shape.camera.view_proj(aspect, DVec3::ZERO) * p.extend(1.0);
    if clip.w <= 1e-12 {
        return None;
    }
    let ppp = f64::from(shape.ppp);
    let (x, y) = (clip.x / clip.w, clip.y / clip.w);
    Some([
        ((x + 1.0) * 0.5 * f64::from(r.width()) + f64::from(r.min.x)) * ppp,
        ((1.0 - y) * 0.5 * f64::from(r.height()) + f64::from(r.min.y)) * ppp,
    ])
}

/// `a` with `piece` added as its own shell: Join.
pub fn joined(a: &RawMesh, piece: &RawMesh) -> RawMesh {
    let mut m = a.compacted();
    let base = m.vertex_count() as u32;
    for &p in piece.positions() {
        m.add_vertex(p);
    }
    for f in (0..piece.face_count()).filter(|&f| piece.is_live(f)) {
        let c: Vec<u32> = piece.face(f).iter().map(|&v| v + base).collect();
        m.add_face(&c);
    }
    m
}

/// The Trim tools' values as Operation Inputs shows them; `line` greys
/// Join and Extrude. Returns whether anything changed.
pub fn inputs(ui: &mut egui::Ui, tool: TrimTool, v: &mut TrimValues) -> bool {
    let before = *v;
    ui.separator();
    ui.strong(tool.name());
    let line = tool == TrimTool::Line;
    ui.horizontal(|ui| {
        ui.label("Mode");
        for m in TrimMode::ALL {
            let allowed = !line || m == TrimMode::Cut;
            let shown = if line { TrimMode::Cut } else { v.mode };
            if ui
                .add_enabled(allowed, egui::Button::new(m.name()).selected(shown == m))
                .clicked()
            {
                v.mode = m;
            }
        }
    });
    if !line && v.mode != TrimMode::Cut {
        ui.horizontal(|ui| {
            ui.label("Depth");
            ui.add(
                egui::DragValue::new(&mut v.depth)
                    .range(0.001..=100_000.0)
                    .speed(0.1)
                    .suffix(" mm"),
            )
            .on_hover_text(match v.mode {
                TrimMode::Join => "How Deep The Piece Is, Centred On The Surface",
                _ => "How Far It Comes Out Past The Surface",
            });
        });
    }
    if line {
        ui.weak("A Line Cuts Only");
    }
    *v != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_boolean::boolean::{Operation, boolean};

    /// A closed ball of radius `r` at the origin.
    fn ball(r: f64) -> RawMesh {
        let (rings, segs) = (24usize, 48usize);
        let mut m = RawMesh::new("Ball");
        let at = |th: f64, ph: f64| {
            [
                (r * th.sin() * ph.cos()) as f32,
                (r * th.sin() * ph.sin()) as f32,
                (r * th.cos()) as f32,
            ]
        };
        let top = m.add_vertex(at(0.0, 0.0));
        for i in 1..rings {
            let th = std::f64::consts::PI * i as f64 / rings as f64;
            for j in 0..segs {
                m.add_vertex(at(th, std::f64::consts::TAU * j as f64 / segs as f64));
            }
        }
        let bottom = m.add_vertex(at(std::f64::consts::PI, 0.0));
        let v = |i: usize, j: usize| (1 + (i - 1) * segs + j % segs) as u32;
        for j in 0..segs {
            m.add_face(&[top, v(1, j), v(1, j + 1)]);
            m.add_face(&[bottom, v(rings - 1, j + 1), v(rings - 1, j)]);
            for i in 1..rings - 1 {
                m.add_face(&[v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1)]);
            }
        }
        m
    }

    /// Looking down on the origin, 800 × 800 pixels; about 0.24 mm a pixel.
    fn shape(tool: TrimTool, points: &[[f64; 2]], flip: bool) -> TrimShape {
        TrimShape {
            tool,
            points: points.to_vec(),
            flip,
            camera: Camera::default(),
            rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 800.0)),
            ppp: 1.0,
        }
    }

    /// Edges used other than twice, after joining points at one place.
    fn bad_edges(m: &RawMesh) -> usize {
        let (place, _) = m.coincident_groups();
        let mut e = std::collections::HashMap::<(u32, u32), u32>::new();
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c: Vec<u32> = m.face(f).iter().map(|&v| place[v as usize]).collect();
            for k in 0..c.len() {
                let (a, b) = (c[k], c[(k + 1) % c.len()]);
                if a != b {
                    *e.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
        }
        e.values().filter(|&&n| n != 2).count()
    }

    // Off the ball's axes, so no face of the piece lies along its meridians.
    const SQUARE: [[f64; 2]; 4] = [
        [381.3, 378.7],
        [421.9, 380.2],
        [420.6, 419.4],
        [379.8, 421.1],
    ];

    #[test]
    fn ear_clipping_fills_a_concave_loop_and_crossings_are_found() {
        // An L, either way round.
        let l = [
            DVec2::new(0.0, 0.0),
            DVec2::new(4.0, 0.0),
            DVec2::new(4.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 3.0),
            DVec2::new(0.0, 3.0),
        ];
        for pts in [l.to_vec(), l.iter().rev().copied().collect()] {
            let t = ear_clip(&pts).expect("filled");
            assert_eq!(t.len(), 4);
            let sum: f64 = t
                .iter()
                .map(|&[a, b, c]| (pts[b] - pts[a]).perp_dot(pts[c] - pts[a]) * 0.5)
                .sum();
            assert!((sum - 6.0).abs() < 1e-12, "{sum}");
        }
        assert!(!crosses_itself(&l));
        let bow = [
            DVec2::new(0.0, 0.0),
            DVec2::new(2.0, 2.0),
            DVec2::new(2.0, 0.0),
            DVec2::new(0.0, 2.0),
        ];
        assert!(crosses_itself(&bow));
    }

    #[test]
    fn prisms_are_closed_and_face_out() {
        let view = shape(TrimTool::Box, &SQUARE, false).view();
        let lasso: Vec<[f64; 2]> = (0..40)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 40.0;
                let r = if i % 2 == 0 { 40.0 } else { 20.0 };
                [400.0 + r * a.cos(), 400.0 + r * a.sin()]
            })
            .collect();
        let back: Vec<[f64; 2]> = SQUARE.iter().rev().copied().collect();
        for pts in [SQUARE.to_vec(), back, lasso] {
            let m = prism(&view, &pts, 250.0, 350.0).unwrap();
            assert_eq!(bad_edges(&m), 0);
            assert!(volume(&m) > 0.0);
            // Every edge runs once each way: the faces turn alike.
            let mut seen = std::collections::HashSet::new();
            for f in 0..m.face_count() {
                let c = m.face(f);
                for k in 0..c.len() {
                    assert!(seen.insert((c[k], c[(k + 1) % c.len()])), "turned alike");
                }
            }
        }
        let bow = [[0.0, 0.0], [20.0, 20.0], [20.0, 0.0], [0.0, 20.0]];
        assert!(prism(&view, &bow, 250.0, 350.0).is_err());
    }

    #[test]
    fn a_box_cut_bores_through_a_join_adds_a_shell_and_an_extrude_grows() {
        let a = ball(10.0);
        let before = volume(&a);
        let s = shape(TrimTool::Box, &SQUARE, false);
        let cut = solid(&a, &s, TrimValues::default()).unwrap();
        let done = boolean(&a, &[&cut], Operation::Difference).unwrap();
        assert_eq!(done.resolved.groups_skipped, 0);
        assert_eq!(bad_edges(&done.mesh), 0);
        let after = volume(&done.mesh);
        // A bore about 9.5 mm square through a 20 mm ball.
        assert!(
            after < before - 1000.0 && after > before * 0.3,
            "{before} {after}"
        );

        let join = TrimValues {
            mode: TrimMode::Join,
            depth: 4.0,
        };
        let piece = solid(&a, &s, join).unwrap();
        let j = joined(&a, &piece);
        assert_eq!(bad_edges(&j), 0);
        assert_eq!(werks_mesh::statistics::statistics(&j).shells, 2);

        let extrude = TrimValues {
            mode: TrimMode::Extrude,
            depth: 4.0,
        };
        let piece = solid(&a, &s, extrude).unwrap();
        let grown = boolean(&a, &[&piece], Operation::Union).unwrap();
        assert_eq!(grown.resolved.groups_skipped, 0);
        assert_eq!(bad_edges(&grown.mesh), 0);
        assert_eq!(werks_mesh::statistics::statistics(&grown.mesh).shells, 1);
        assert!(volume(&grown.mesh) > before + 100.0);

        // A shape off the object is refused.
        let off = shape(
            TrimTool::Box,
            &[[10.0, 10.0], [30.0, 10.0], [30.0, 30.0]],
            false,
        );
        assert!(solid(&a, &off, TrimValues::default()).is_err());
    }

    #[test]
    fn a_line_cuts_away_its_right_side_and_ctrl_its_left() {
        let a = ball(10.0);
        // Drawn left to right across the middle: its right is down the
        // screen, toward −Y in this top view.
        for (flip, kept_y) in [(false, 1.0), (true, -1.0)] {
            // A pixel off the middle, so no point of the ball lies on the
            // cut (y about −0.24 mm).
            let s = shape(TrimTool::Line, &[[300.0, 401.0], [500.0, 401.0]], flip);
            let half = solid(&a, &s, TrimValues::default()).unwrap();
            let done = boolean(&a, &[&half], Operation::Difference).unwrap();
            assert_eq!(bad_edges(&done.mesh), 0);
            assert_eq!(done.resolved.groups_skipped, 0);
            for p in done.mesh.positions() {
                assert!((f64::from(p[1]) + 0.2366) * kept_y > -0.01, "{p:?}");
            }
            // Half the ball, and the slab the line sits off the middle.
            let v = volume(&done.mesh);
            let want = volume(&a) / 2.0 + kept_y * std::f64::consts::PI * 100.0 * 0.2366;
            assert!((v - want).abs() < 15.0, "{v} {want}");
        }
        // The Line's solid is sized to the object, not the screen.
        let s = shape(TrimTool::Line, &[[300.0, 401.0], [500.0, 401.0]], false);
        let half = solid(&a, &s, TrimValues::default()).unwrap();
        let (lo, hi) = half.bounds().unwrap();
        assert!(
            lo[0] > -150.0 && hi[0] < 150.0 && lo[1] > -150.0,
            "{lo:?} {hi:?}"
        );
        assert!(pixel_of(&s, DVec3::ZERO).is_some_and(|p| (p[0] - 400.0).abs() < 1e-6));
        // Join and Extrude are not a Line's.
        let s = shape(TrimTool::Line, &[[300.0, 400.0], [500.0, 400.0]], false);
        assert_eq!(s.mode(TrimMode::Join), TrimMode::Cut);
    }
}
