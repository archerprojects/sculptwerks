//! SculptWerks — Curve Insert | v0.0.47 | Sunday 13 December 2026
//!
//! Curve Insert (production notes §4.2, Insertion; M11): tubes, links or
//! beads along a stroke dragged on the active object.
//!
//! * **The stroke:** the points under the pointer as it drags (its
//!   surface's normal at each), smoothed into a Catmull-Rom curve through
//!   them, laid out by length. **Closed** joins its end to its start.
//! * **Tube:** a round tube of Radius along the curve, rounded at open
//!   ends, resting on the surface (its middle a Radius plus the Offset off
//!   it).
//! * **Beads:** the part chosen in the Insert Mesh library, repeated along
//!   the curve end to end, Spacing apart: each copy's origin on the curve
//!   (the Offset off it), its +X along the curve and +Z along the
//!   surface's normal, at Scale.
//! * **Links:** the built-in Link repeated as a chain, each turned a
//!   quarter about the curve from the last, their middles Link's opening
//!   (times Scale) plus Spacing apart, the chain resting on the surface.
//!
//! The result is one new object, named after the kind, through the
//! symmetry (the Sculpt panel's) as Insert Mesh's; the shell lets the
//! values change it live until another is drawn.

use serde::{Deserialize, Serialize};
use werks_geom::{DMat3, DVec3};
use werks_mesh::raw::RawMesh;

use crate::insert::{LINK_PITCH, tube};

/// What goes along the curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CurveKind {
    /// A round tube.
    #[default]
    Tube,
    /// The chosen part, repeated.
    Beads,
    /// A chain of links.
    Links,
}

impl CurveKind {
    /// Every kind, in order.
    pub const ALL: [CurveKind; 3] = [Self::Tube, Self::Beads, Self::Links];

    /// The kind's name: the new object's too.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tube => "Tube",
            Self::Beads => "Beads",
            Self::Links => "Links",
        }
    }
}

/// Curve Insert's values, kept in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurveValues {
    /// What goes along the curve.
    pub kind: CurveKind,
    /// The tube's radius, mm.
    pub radius: f64,
    /// Times a bead's or link's own size.
    pub scale: f64,
    /// Added between beads or links, mm (may be less than 0 to overlap).
    pub spacing: f64,
    /// Off the surface along its normal, mm.
    pub offset: f64,
    /// The curve's end joined to its start.
    pub closed: bool,
}

impl Default for CurveValues {
    fn default() -> Self {
        Self {
            kind: CurveKind::Tube,
            radius: 1.0,
            scale: 1.0,
            spacing: 0.0,
            offset: 0.0,
            closed: false,
        }
    }
}

/// A point of the curve: where, which way it runs, the surface's normal
/// square to that, and how far along it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// The point, mm.
    pub point: DVec3,
    /// Along the curve.
    pub tangent: DVec3,
    /// The surface's normal, square to the tangent.
    pub normal: DVec3,
    /// Length along the curve to here, mm.
    pub at: f64,
}

/// The stroke as dragged: points on the surface and its normals there.
pub type Stroke = [(DVec3, DVec3)];

/// Catmull-Rom between `b` and `c` at `t` (0 to 1).
fn catmull(a: DVec3, b: DVec3, c: DVec3, d: DVec3, t: f64) -> DVec3 {
    let (t2, t3) = (t * t, t * t * t);
    ((2.0 * b)
        + (c - a) * t
        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
        + (3.0 * b - a - 3.0 * c + d) * t3)
        * 0.5
}

/// The curve through `stroke` (closed: back to its start), laid out
/// every `step` mm or less, and its length. Empty when the stroke is
/// under two points apart.
pub fn frames(stroke: &Stroke, closed: bool, step: f64) -> (Vec<Frame>, f64) {
    let mut pts: Vec<(DVec3, DVec3)> = Vec::with_capacity(stroke.len());
    for &(p, n) in stroke {
        if pts.last().is_none_or(|q| q.0.distance(p) > 1e-4) {
            pts.push((p, n));
        }
    }
    if closed && pts.len() > 2 && pts[0].0.distance(pts[pts.len() - 1].0) < 1e-4 {
        pts.pop();
    }
    let count = pts.len();
    if count < 2 {
        return (Vec::new(), 0.0);
    }
    let closed = closed && count > 2;
    let get = |i: isize| -> (DVec3, DVec3) {
        if closed {
            pts[i.rem_euclid(count as isize) as usize]
        } else if i < 0 {
            (2.0 * pts[0].0 - pts[1].0, pts[0].1)
        } else if i as usize >= count {
            let (p, q) = (pts[count - 1], pts[count - 2]);
            (2.0 * p.0 - q.0, p.1)
        } else {
            pts[i as usize]
        }
    };
    // Dense samples of the curve, then laid out by length.
    const SUB: usize = 8;
    let spans = if closed { count } else { count - 1 };
    let mut dense: Vec<(DVec3, DVec3)> = Vec::with_capacity(spans * SUB + 1);
    for i in 0..spans as isize {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for k in 0..SUB {
            let t = k as f64 / SUB as f64;
            let n = (b.1 * (1.0 - t) + c.1 * t).try_normalize().unwrap_or(b.1);
            dense.push((catmull(a.0, b.0, c.0, d.0, t), n));
        }
    }
    dense.push(if closed { dense[0] } else { pts[count - 1] });
    let mut along = vec![0.0];
    for w in dense.windows(2) {
        along.push(along[along.len() - 1] + w[0].0.distance(w[1].0));
    }
    let length = along[along.len() - 1];
    if length < 1e-6 {
        return (Vec::new(), 0.0);
    }
    let samples = (length / step.max(length / 100_000.0)).ceil().max(1.0) as usize;
    let last = if closed { samples - 1 } else { samples };
    let mut out = Vec::with_capacity(last + 1);
    let mut j = 0;
    for k in 0..=last {
        let s = length * k as f64 / samples as f64;
        while j + 2 < along.len() && along[j + 1] < s {
            j += 1;
        }
        let span = (along[j + 1] - along[j]).max(1e-12);
        let t = ((s - along[j]) / span).clamp(0.0, 1.0);
        let point = dense[j].0.lerp(dense[j + 1].0, t);
        let normal = dense[j].1.lerp(dense[j + 1].1, t);
        let tangent = (dense[j + 1].0 - dense[j].0)
            .try_normalize()
            .unwrap_or(DVec3::X);
        out.push(Frame {
            point,
            tangent,
            normal,
            at: s,
        });
    }
    // Tangents across neighbours, normals square to them.
    let n = out.len();
    for k in 0..n {
        let (prev, next) = if closed {
            (out[(k + n - 1) % n].point, out[(k + 1) % n].point)
        } else {
            (
                out[k.saturating_sub(1)].point,
                out[(k + 1).min(n - 1)].point,
            )
        };
        if let Some(t) = (next - prev).try_normalize() {
            out[k].tangent = t;
        }
        let t = out[k].tangent;
        let normal = out[k].normal;
        out[k].normal = (normal - t * normal.dot(t))
            .try_normalize()
            .unwrap_or_else(|| t.any_orthonormal_vector());
    }
    (out, length)
}

/// The frame `s` mm along (frames laid out by length).
fn frame_at(frames: &[Frame], s: f64) -> Frame {
    let i = frames.partition_point(|f| f.at < s).min(frames.len() - 1);
    if i == 0 {
        return frames[0];
    }
    let (a, b) = (frames[i - 1], frames[i]);
    if (s - a.at).abs() < (b.at - s).abs() {
        a
    } else {
        b
    }
}

/// The tube along `frames` at `radius`, `lift` off the surface (its
/// middle): rounded at the ends unless `closed`.
fn tube_along(frames: &[Frame], radius: f64, lift: f64, closed: bool) -> RawMesh {
    const SIDES: u32 = 16;
    const CAP: u32 = 4;
    let ring = |c: DVec3, t: DVec3, n: DVec3, r: f64| -> Vec<DVec3> {
        let b = t.cross(n);
        (0..SIDES)
            .map(|j| {
                let a = std::f64::consts::TAU * f64::from(j) / f64::from(SIDES);
                c + (b * a.cos() + n * a.sin()) * r
            })
            .collect()
    };
    let middle = |f: &Frame| f.point + f.normal * lift;
    let mut rings: Vec<Vec<DVec3>> = Vec::new();
    let (first, last) = (frames[0], frames[frames.len() - 1]);
    if !closed {
        for i in (1..CAP).rev() {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(CAP);
            rings.push(ring(
                middle(&first) - first.tangent * radius * a.sin(),
                first.tangent,
                first.normal,
                radius * a.cos(),
            ));
        }
    }
    for f in frames {
        rings.push(ring(middle(f), f.tangent, f.normal, radius));
    }
    if !closed {
        for i in 1..CAP {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(CAP);
            rings.push(ring(
                middle(&last) + last.tangent * radius * a.sin(),
                last.tangent,
                last.normal,
                radius * a.cos(),
            ));
        }
    }
    let (start, end) = if closed {
        (None, None)
    } else {
        (
            Some(middle(&first) - first.tangent * radius),
            Some(middle(&last) + last.tangent * radius),
        )
    };
    tube(&rings, start, end, closed)
}

/// Where along a curve of `length` copies `pitch` apart go, each `size`
/// long: centred on an open curve; evenly round a closed one.
fn places(length: f64, size: f64, pitch: f64, closed: bool) -> Vec<f64> {
    let pitch = pitch.max(1e-3);
    if closed {
        let n = (length / pitch).floor().max(1.0) as usize;
        return (0..n).map(|k| length * k as f64 / n as f64).collect();
    }
    if length < size {
        return vec![length / 2.0];
    }
    let n = ((length - size) / pitch).floor() as usize + 1;
    let used = size + (n - 1) as f64 * pitch;
    let first = (length - used) / 2.0 + size / 2.0;
    (0..n).map(|k| first + k as f64 * pitch).collect()
}

/// Adds `part` to `out` turned by `turn`, then by `map`, scaled by
/// `scale` about the part's own origin, which goes to `origin`; faces
/// turned when `map` mirrors.
fn add(out: &mut RawMesh, part: &RawMesh, turn: DMat3, origin: DVec3, scale: f64, map: DMat3) {
    let base = out.vertex_count() as u32;
    for p in part.positions() {
        let local = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])) * scale;
        out.add_vertex((map * (origin + turn * local)).as_vec3().to_array());
    }
    let flip = map.determinant() < 0.0;
    for f in (0..part.face_count()).filter(|&f| part.is_live(f)) {
        let mut c: Vec<u32> = part.face(f).iter().map(|&v| v + base).collect();
        if flip {
            c.reverse();
        }
        out.add_face(&c);
    }
}

/// What Curve Insert makes from `stroke` with `values`: one mesh named
/// after the kind (`part` the bead for Beads), once through each of
/// `copies`, and its origin (the curve's start). `None` when the stroke
/// is too short.
pub fn made(
    stroke: &Stroke,
    values: &CurveValues,
    part: &RawMesh,
    copies: &[DMat3],
) -> Option<(RawMesh, DVec3)> {
    let identity = [DMat3::IDENTITY];
    let copies = if copies.is_empty() {
        &identity[..]
    } else {
        copies
    };
    let scale = values.scale.max(1e-6);
    let radius = values.radius.max(1e-3);
    let step = match values.kind {
        CurveKind::Tube => radius * 0.5,
        _ => 0.05 * scale,
    };
    let (frames, length) = frames(stroke, values.closed, step);
    let first = *frames.first()?;
    let closed = values.closed && stroke.len() > 2;
    let one = match values.kind {
        CurveKind::Tube => tube_along(&frames, radius, radius + values.offset, closed),
        CurveKind::Beads | CurveKind::Links => {
            let links = values.kind == CurveKind::Links;
            let link;
            let part = if links {
                link = crate::insert::built_in("Link")?;
                &link
            } else {
                part
            };
            let (lo, hi) = part.bounds()?;
            let size = f64::from(hi[0] - lo[0]) * scale;
            let pitch = if links {
                LINK_PITCH * scale + values.spacing
            } else {
                size + values.spacing
            };
            // A link turns about its middle; the chain's middle rests a
            // half-width off the surface, so links of either turn clear it.
            let middle = DVec3::new(
                f64::from(lo[0] + hi[0]) / 2.0,
                f64::from(lo[1] + hi[1]) / 2.0,
                f64::from(lo[2] + hi[2]) / 2.0,
            );
            let half_width = f64::from(hi[1] - lo[1]) / 2.0 * scale;
            let mut m = RawMesh::new("Part");
            for (k, s) in places(length, size, pitch, closed).into_iter().enumerate() {
                let f = frame_at(&frames, s);
                let axes = DMat3::from_cols(f.tangent, f.normal.cross(f.tangent), f.normal);
                if links {
                    let quarter = if k % 2 == 1 {
                        DMat3::from_rotation_x(std::f64::consts::FRAC_PI_2)
                    } else {
                        DMat3::IDENTITY
                    };
                    let centre = f.point + f.normal * (values.offset + half_width);
                    // Each point p goes to centre + axes·quarter·(p − middle)·scale.
                    let turn = axes * quarter;
                    let origin = centre - turn * (middle * scale);
                    add(&mut m, part, turn, origin, scale, DMat3::IDENTITY);
                } else {
                    add(
                        &mut m,
                        part,
                        axes,
                        f.point + f.normal * values.offset,
                        scale,
                        DMat3::IDENTITY,
                    );
                }
            }
            m
        }
    };
    let mut out = RawMesh::new(values.kind.name());
    for &t in copies {
        add(&mut out, &one, DMat3::IDENTITY, DVec3::ZERO, 1.0, t);
    }
    Some((out, first.point))
}

/// Curve Insert's inputs in Operation Inputs; `parts` the library's parts
/// (value, shown name) for Beads, `part` the one chosen. Returns what
/// changed.
pub fn inputs(
    ui: &mut egui::Ui,
    v: &mut CurveValues,
    parts: &[(String, String)],
    part: &mut String,
) -> crate::insert::Changed {
    let mut changed = crate::insert::Changed::default();
    fn note(c: &mut crate::insert::Changed, r: &egui::Response) {
        c.changed |= r.changed();
        c.dragging |= r.dragged();
    }
    ui.separator();
    ui.strong("Curve Insert");
    ui.horizontal(|ui| {
        ui.label("Kind");
        for k in CurveKind::ALL {
            if ui
                .add(egui::Button::new(k.name()).selected(v.kind == k))
                .clicked()
                && v.kind != k
            {
                v.kind = k;
                changed.changed = true;
            }
        }
    });
    if v.kind == CurveKind::Beads {
        ui.horizontal(|ui| {
            ui.label("Part");
            let shown = crate::insert::shown(part).to_owned();
            egui::ComboBox::from_id_salt("curve_part")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (value, name) in parts {
                        if ui.selectable_label(part == value, name).clicked() && part != value {
                            part.clone_from(value);
                            changed.changed = true;
                        }
                    }
                });
        });
    }
    ui.horizontal(|ui| {
        if v.kind == CurveKind::Tube {
            ui.label("Radius");
            let r = ui
                .add(
                    egui::DragValue::new(&mut v.radius)
                        .range(0.01..=1000.0)
                        .speed(0.01)
                        .suffix(" mm"),
                )
                .on_hover_text("The Tube's Radius");
            note(&mut changed, &r);
        } else {
            ui.label("Scale");
            let r = ui
                .add(
                    egui::DragValue::new(&mut v.scale)
                        .range(0.001..=1000.0)
                        .speed(0.01)
                        .suffix(" ×"),
                )
                .on_hover_text("Times Each Part's Own Size");
            note(&mut changed, &r);
        }
    });
    if v.kind != CurveKind::Tube {
        ui.horizontal(|ui| {
            ui.label("Spacing");
            let r = ui
                .add(
                    egui::DragValue::new(&mut v.spacing)
                        .range(-1000.0..=1000.0)
                        .speed(0.01)
                        .suffix(" mm"),
                )
                .on_hover_text("Added Between Each Part And The Next");
            note(&mut changed, &r);
        });
    }
    ui.horizontal(|ui| {
        ui.label("Offset");
        let r = ui
            .add(
                egui::DragValue::new(&mut v.offset)
                    .range(-10_000.0..=10_000.0)
                    .speed(0.05)
                    .suffix(" mm"),
            )
            .on_hover_text("Off The Surface, Along Its Normal");
        note(&mut changed, &r);
    });
    let r = ui
        .checkbox(&mut v.closed, "Closed")
        .on_hover_text("Joins The Curve's End To Its Start");
    note(&mut changed, &r);
    ui.weak("These Change The Curve Just Drawn");
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::insert::{built_in, signed_volume};

    /// Edges used other than twice.
    fn open_edges(m: &RawMesh) -> usize {
        let mut e = std::collections::HashMap::<(u32, u32), u32>::new();
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c = m.face(f);
            for k in 0..c.len() {
                let (a, b) = (c[k], c[(k + 1) % c.len()]);
                *e.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        e.values().filter(|&&n| n != 2).count()
    }

    /// A stroke along X on the plane Z = 0, `n` points over `length` mm.
    fn straight(n: usize, length: f64) -> Vec<(DVec3, DVec3)> {
        (0..n)
            .map(|i| {
                (
                    DVec3::new(length * i as f64 / (n - 1) as f64, 0.0, 0.0),
                    DVec3::Z,
                )
            })
            .collect()
    }

    /// A circle of radius `r` on the plane Z = 0.
    fn circle(n: usize, r: f64) -> Vec<(DVec3, DVec3)> {
        (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / n as f64;
                (DVec3::new(r * a.cos(), r * a.sin(), 0.0), DVec3::Z)
            })
            .collect()
    }

    #[test]
    fn frames_follow_the_stroke_by_length() {
        let (f, len) = frames(&straight(7, 30.0), false, 1.0);
        assert!((len - 30.0).abs() < 1e-6, "{len}");
        assert_eq!(f.len(), 31);
        for (k, fr) in f.iter().enumerate() {
            assert!((fr.at - k as f64).abs() < 1e-9);
            assert!(fr.point.distance(DVec3::new(k as f64, 0.0, 0.0)) < 1e-6);
            assert!(fr.tangent.distance(DVec3::X) < 1e-6);
            assert!(fr.normal.distance(DVec3::Z) < 1e-6);
        }
        let (c, len) = frames(&circle(24, 10.0), true, 0.5);
        assert!((len - std::f64::consts::TAU * 10.0).abs() < 0.05, "{len}");
        // Closed: no frame repeats the first at the end.
        assert!(c[c.len() - 1].point.distance(c[0].point) > 0.3);
        assert!(frames(&straight(2, 0.0), false, 1.0).0.is_empty());
    }

    #[test]
    fn a_tube_is_closed_outward_and_rests_on_the_surface() {
        let pi = std::f64::consts::PI;
        let v = CurveValues::default();
        let part = built_in("Sphere").unwrap();
        let (m, origin) = made(&straight(5, 20.0), &v, &part, &[]).unwrap();
        assert_eq!(m.name, "Tube");
        assert!(origin.distance(DVec3::ZERO) < 1e-9);
        assert_eq!(open_edges(&m), 0);
        let expected = pi * 20.0 + 4.0 / 3.0 * pi;
        let vol = signed_volume(&m);
        assert!(
            (vol - expected).abs() / expected < 0.04,
            "{vol} not {expected}"
        );
        let (lo, hi) = m.bounds().unwrap();
        assert!(
            lo[2].abs() < 1e-4 && (hi[2] - 2.0).abs() < 1e-4,
            "{lo:?} {hi:?}"
        );
        // A closed ring: no ends.
        let ring = CurveValues {
            closed: true,
            radius: 0.5,
            ..v
        };
        let (m, _) = made(&circle(32, 10.0), &ring, &part, &[]).unwrap();
        assert_eq!(open_edges(&m), 0);
        let expected = pi * 0.25 * std::f64::consts::TAU * 10.0;
        assert!((signed_volume(&m) - expected).abs() / expected < 0.04);
    }

    #[test]
    fn beads_go_end_to_end_along_the_curve() {
        let part = built_in("Sphere").unwrap();
        let v = CurveValues {
            kind: CurveKind::Beads,
            spacing: 2.0,
            ..Default::default()
        };
        // 10 mm beads 12 mm apart on 50 mm: 4 of them, centred.
        let (m, _) = made(&straight(6, 50.0), &v, &part, &[]).unwrap();
        assert_eq!(m.name, "Beads");
        assert_eq!(m.vertex_count(), part.vertex_count() * 4);
        let (lo, hi) = m.bounds().unwrap();
        assert!((f64::from(lo[0]) - 2.0).abs() < 1e-3 && (f64::from(hi[0]) - 48.0).abs() < 1e-3);
        assert!(lo[2].abs() < 1e-4, "on the surface");
        assert!(signed_volume(&m) > 0.0);
        // Round a closed curve they spread evenly.
        let ring = CurveValues {
            closed: true,
            spacing: 0.0,
            ..v
        };
        let (m, _) = made(&circle(48, 20.0), &ring, &part, &[]).unwrap();
        let n = m.vertex_count() / part.vertex_count();
        assert_eq!(n, (std::f64::consts::TAU * 20.0 / 10.0).floor() as usize);
    }

    #[test]
    fn links_alternate_and_rest_on_the_surface() {
        let part = built_in("Sphere").unwrap();
        let v = CurveValues {
            kind: CurveKind::Links,
            ..Default::default()
        };
        let link = built_in("Link").unwrap();
        let (m, _) = made(&straight(4, 40.0), &v, &part, &[]).unwrap();
        assert_eq!(m.name, "Links");
        let n = m.vertex_count() / link.vertex_count();
        assert_eq!(n, ((40.0 - 10.0) / LINK_PITCH).floor() as usize + 1);
        assert_eq!(open_edges(&m), 0);
        let (lo, hi) = m.bounds().unwrap();
        // Lying links 2 mm thick, standing ones 6.5 tall, all about 3.25 up.
        assert!(lo[2] >= -1e-4, "{lo:?}");
        assert!((f64::from(hi[2]) - 6.5).abs() < 1e-3, "{hi:?}");
        // The second link stands: its points reach 6.5 high near its middle.
        let k = link.vertex_count();
        let second = &m.positions()[k..2 * k];
        let top = second.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!((f64::from(top) - 6.5).abs() < 1e-3);
        assert!((signed_volume(&m) - n as f64 * signed_volume(&link)).abs() < 1e-3);
    }

    #[test]
    fn symmetry_copies_join_the_one_object() {
        let s = werks_brush::symmetry::SymmetrySettings {
            mirror: [false, true, false],
            ..Default::default()
        };
        let stroke: Vec<(DVec3, DVec3)> = straight(5, 20.0)
            .into_iter()
            .map(|(p, n)| (p + DVec3::Y * 10.0, n))
            .collect();
        let part = built_in("Sphere").unwrap();
        let (m, _) = made(&stroke, &CurveValues::default(), &part, &s.transforms()).unwrap();
        assert_eq!(open_edges(&m), 0);
        let (one, _) = made(&stroke, &CurveValues::default(), &part, &[]).unwrap();
        assert!((signed_volume(&m) - 2.0 * signed_volume(&one)).abs() < 1e-6);
        assert!(made(&straight(2, 0.0), &CurveValues::default(), &part, &[]).is_none());
    }
}
