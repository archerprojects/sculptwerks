//! SculptWerks — Insert Mesh and its library | v0.0.64 | Tuesday 22 December 2026
//!
//! The insert-mesh library (production notes §4.2, Insertion; M11):
//!
//! * **Placing:** a click on the active object puts the chosen part in at
//!   its own size as a new object, named after the part: its origin on the
//!   point clicked, its +Z along the surface's normal there, its +X along
//!   the view's right laid on the surface. Symmetry (the Sculpt panel's)
//!   puts a copy at every mirrored and turned place, all in the one new
//!   object; a mirrored copy is mirrored. The active object stays active,
//!   so the next click lands on it again. One undo step.
//! * **Adjusting:** Scale, Turn (about the normal) and Offset (along it)
//!   in Operation Inputs change the part just inserted, live, until
//!   another is placed or the scene changes otherwise; one undo step a
//!   change (a drag is one).
//! * **The library:** seven parts made in code, each 10 mm with its origin
//!   at the middle of its base (Sphere, Cube, Cylinder, Cone, Torus,
//!   Capsule, and Link, a chain's oval ring, 0.0.47); the user's parts, files in the library's folder (`.glb`,
//!   `.stl`, `.obj`, `.ply`; STL, OBJ and PLY read as millimetres), the
//!   file's zero their origin; Add Active Object saves the active object
//!   as drawn there as `.glb`, its origin the part's; Rename and Delete
//!   (after a question) as the Brush Library's.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use werks_geom::{DMat3, DVec3};
use werks_mesh::raw::RawMesh;

/// The parts made in code, in the library's order.
pub const BUILT_IN: [&str; 7] = [
    "Sphere", "Cube", "Cylinder", "Cone", "Torus", "Capsule", "Link",
];

/// Link's straight sides' half-length, the radius of its ends' centre
/// line and its wire's radius, mm: 10 mm long, 6.5 wide, 2 thick, its
/// opening 6 long and 2.5 wide, so links one turned from the next hang
/// together.
const LINK: (f64, f64, f64) = (1.75, 2.25, 1.0);

/// How far apart links' middles are in a chain, at Scale 1, mm: Link's
/// opening's length.
pub const LINK_PITCH: f64 = 2.0 * (LINK.0 + LINK.1 - LINK.2);

/// The file kinds the library reads.
const KINDS: [&str; 4] = ["glb", "stl", "obj", "ply"];

/// A built-in part's size, mm.
const SIZE: f64 = 10.0;

/// Insert Mesh's values, kept in the settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertValues {
    /// The part chosen: a built-in's name, or a saved part's file name.
    pub part: String,
    /// Times the part's own size.
    pub scale: f64,
    /// Turn about the surface's normal, degrees.
    pub turn: f64,
    /// Along the normal, mm.
    pub offset: f64,
}

impl Default for InsertValues {
    fn default() -> Self {
        Self {
            part: BUILT_IN[0].to_owned(),
            scale: 1.0,
            turn: 0.0,
            offset: 0.0,
        }
    }
}

/// Where a part goes: the point clicked, the surface's normal there and
/// the view's right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The point on the surface, mm.
    pub point: DVec3,
    /// The surface's normal there, toward the eye.
    pub normal: DVec3,
    /// The view's right.
    pub right: DVec3,
}

/// A part's name as shown: a saved part's file name without its kind.
pub fn shown(part: &str) -> &str {
    if BUILT_IN.contains(&part) {
        return part;
    }
    Path::new(part)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(part)
}

/// The placement's frame turned by `turn` degrees, and where the part's
/// origin goes (`offset` along the normal).
pub fn frame(at: &Placement, turn: f64, offset: f64) -> (DMat3, DVec3) {
    let z = at.normal.try_normalize().unwrap_or(DVec3::Z);
    let x = (at.right - z * at.right.dot(z))
        .try_normalize()
        .unwrap_or_else(|| z.any_orthonormal_vector());
    let y = z.cross(x);
    let (s, c) = turn.to_radians().sin_cos();
    let x2 = x * c + y * s;
    let y2 = z.cross(x2);
    (DMat3::from_cols(x2, y2, z), at.point + z * offset)
}

/// `part` placed at `at` with `values`, once through each of `copies` (the
/// symmetry's maps about the scene's origin, the identity first), as one
/// mesh named after the part; a mirroring copy has its faces turned so
/// they still face out. Returns it and its origin.
pub fn placed(
    part: &RawMesh,
    at: &Placement,
    values: &InsertValues,
    copies: &[DMat3],
) -> (RawMesh, DVec3) {
    let (turn, origin) = frame(at, values.turn, values.offset);
    let scale = values.scale.max(1e-6);
    let mut out = RawMesh::new(shown(&values.part));
    let identity = [DMat3::IDENTITY];
    let copies = if copies.is_empty() {
        &identity[..]
    } else {
        copies
    };
    for t in copies {
        let base = out.vertex_count() as u32;
        for p in part.positions() {
            let local = DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])) * scale;
            let w = *t * (origin + turn * local);
            out.add_vertex(w.as_vec3().to_array());
        }
        let flip = t.determinant() < 0.0;
        for f in (0..part.face_count()).filter(|&f| part.is_live(f)) {
            let mut c: Vec<u32> = part.face(f).iter().map(|&v| v + base).collect();
            if flip {
                c.reverse();
            }
            out.add_face(&c);
        }
    }
    (out, origin)
}

/// Built-in part `name`, or `None`.
pub fn built_in(name: &str) -> Option<RawMesh> {
    let r = SIZE / 2.0;
    let mut m = match name {
        "Sphere" => revolve(
            &(0..=24)
                .map(|i| {
                    let th = std::f64::consts::PI * f64::from(i) / 24.0;
                    (r * th.sin(), r - r * th.cos())
                })
                .collect::<Vec<_>>(),
        ),
        "Cylinder" => revolve(&[(0.0, 0.0), (r, 0.0), (r, SIZE), (0.0, SIZE)]),
        "Cone" => revolve(&[(0.0, 0.0), (r, 0.0), (0.0, SIZE)]),
        "Capsule" => {
            // 5 mm across, 10 mm long.
            let c = r / 2.0;
            let mut p: Vec<(f64, f64)> = (0..=12)
                .map(|i| {
                    let th = std::f64::consts::FRAC_PI_2 * f64::from(i) / 12.0;
                    (c * th.sin(), c - c * th.cos())
                })
                .collect();
            p.extend((0..=12).map(|i| {
                let th = std::f64::consts::FRAC_PI_2 * f64::from(i) / 12.0;
                (c * th.cos(), SIZE - c + c * th.sin())
            }));
            revolve(&p)
        }
        "Torus" => torus(r - 1.5, 1.5),
        "Link" => link(),
        "Cube" => cube(),
        _ => return None,
    };
    m.name = name.to_owned();
    Some(m)
}

/// A closed solid of revolution about Z: `profile` (radius, height) from
/// the bottom pole (radius 0) to the top one, 48 sides.
fn revolve(profile: &[(f64, f64)]) -> RawMesh {
    const SIDES: u32 = 48;
    let mut m = RawMesh::new("Part");
    let (first, last) = (profile[0], profile[profile.len() - 1]);
    let rings: Vec<(f64, f64)> = profile[1..profile.len() - 1].to_vec();
    let bottom = m.add_vertex([0.0, 0.0, first.1 as f32]);
    for &(r, z) in &rings {
        for j in 0..SIDES {
            let a = std::f64::consts::TAU * f64::from(j) / f64::from(SIDES);
            m.add_vertex([(r * a.cos()) as f32, (r * a.sin()) as f32, z as f32]);
        }
    }
    let top = m.add_vertex([0.0, 0.0, last.1 as f32]);
    let at = |k: usize, j: u32| 1 + k as u32 * SIDES + j % SIDES;
    for j in 0..SIDES {
        m.add_face(&[bottom, at(0, j + 1), at(0, j)]);
        for k in 0..rings.len() - 1 {
            m.add_face(&[at(k, j), at(k, j + 1), at(k + 1, j + 1), at(k + 1, j)]);
        }
        m.add_face(&[top, at(rings.len() - 1, j), at(rings.len() - 1, j + 1)]);
    }
    m
}

/// A torus lying on Z = 0: ring radius `big`, tube radius `small`.
fn torus(big: f64, small: f64) -> RawMesh {
    const AROUND: u32 = 48;
    const TUBE: u32 = 24;
    let mut m = RawMesh::new("Part");
    for i in 0..AROUND {
        let u = std::f64::consts::TAU * f64::from(i) / f64::from(AROUND);
        for j in 0..TUBE {
            let v = std::f64::consts::TAU * f64::from(j) / f64::from(TUBE);
            let w = big + small * v.cos();
            m.add_vertex([
                (w * u.cos()) as f32,
                (w * u.sin()) as f32,
                (small + small * v.sin()) as f32,
            ]);
        }
    }
    let at = |i: u32, j: u32| (i % AROUND) * TUBE + j % TUBE;
    for i in 0..AROUND {
        for j in 0..TUBE {
            m.add_face(&[at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    m
}

/// Link: a wire round an oval (two straight sides, round ends) lying on
/// Z = 0, long along X.
fn link() -> RawMesh {
    const ENDS: u32 = 16;
    const WIRE: u32 = 24;
    let (a, big, small) = LINK;
    // The oval's centre line, anticlockwise from the right end's start.
    let mut line: Vec<(f64, f64, f64)> = Vec::new(); // x, y, outward angle
    for (cx, from) in [
        (a, -std::f64::consts::FRAC_PI_2),
        (-a, std::f64::consts::FRAC_PI_2),
    ] {
        for i in 0..=ENDS {
            let t = from + std::f64::consts::PI * f64::from(i) / f64::from(ENDS);
            line.push((cx + big * t.cos(), big * t.sin(), t));
        }
    }
    let rings: Vec<Vec<DVec3>> = line
        .iter()
        .map(|&(x, y, t)| {
            let out = DVec3::new(t.cos(), t.sin(), 0.0);
            (0..WIRE)
                .map(|j| {
                    let v = std::f64::consts::TAU * f64::from(j) / f64::from(WIRE);
                    DVec3::new(x, y, small) + (out * v.cos() + DVec3::Z * v.sin()) * small
                })
                .collect()
        })
        .collect();
    tube(&rings, None, None, true)
}

/// A closed surface through `rings` (each the same count of points, going
/// round the same way), each joined to the next (and the last to the
/// first when `cyclic`), the ends fanned to `start` and `end`; faced
/// outward.
pub fn tube(
    rings: &[Vec<DVec3>],
    start: Option<DVec3>,
    end: Option<DVec3>,
    cyclic: bool,
) -> RawMesh {
    let mut m = RawMesh::new("Part");
    let n = rings.first().map_or(0, Vec::len) as u32;
    for r in rings {
        for p in r {
            m.add_vertex(p.as_vec3().to_array());
        }
    }
    let at = |k: usize, j: u32| k as u32 * n + j % n;
    let count = rings.len();
    let joins = if cyclic {
        count
    } else {
        count.saturating_sub(1)
    };
    for k in 0..joins {
        let k2 = (k + 1) % count;
        for j in 0..n {
            m.add_face(&[at(k, j), at(k, j + 1), at(k2, j + 1), at(k2, j)]);
        }
    }
    if let Some(p) = start {
        let pole = m.add_vertex(p.as_vec3().to_array());
        for j in 0..n {
            m.add_face(&[pole, at(0, j + 1), at(0, j)]);
        }
    }
    if let Some(p) = end {
        let pole = m.add_vertex(p.as_vec3().to_array());
        for j in 0..n {
            m.add_face(&[pole, at(count - 1, j), at(count - 1, j + 1)]);
        }
    }
    if signed_volume(&m) < 0.0 {
        let faces: Vec<Vec<u32>> = (0..m.face_count()).map(|f| m.face(f).to_vec()).collect();
        let mut flipped = RawMesh::new("Part");
        for p in m.positions() {
            flipped.add_vertex(*p);
        }
        for mut f in faces {
            f.reverse();
            flipped.add_face(&f);
        }
        return flipped;
    }
    m
}

/// A closed mesh's volume, negative when it faces in.
pub fn signed_volume(m: &RawMesh) -> f64 {
    let p = |i: u32| {
        let q = m.positions()[i as usize];
        DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
    };
    let mut v = 0.0;
    for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
        let c = m.face(f);
        for k in 1..c.len().saturating_sub(1) {
            v += p(c[0]).dot(p(c[k]).cross(p(c[k + 1]))) / 6.0;
        }
    }
    v
}

/// A cube standing on Z = 0, centred on Z.
fn cube() -> RawMesh {
    let mut m = RawMesh::new("Part");
    let r = SIZE / 2.0;
    for b in 0..8u32 {
        m.add_vertex([
            if b & 1 == 0 { -r } else { r } as f32,
            if b & 2 == 0 { -r } else { r } as f32,
            if b & 4 == 0 { 0.0 } else { SIZE } as f32,
        ]);
    }
    for f in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        m.add_face(&f);
    }
    m
}

/// A name made safe as a file name.
fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The user's parts: files in a folder.
pub struct Library {
    dir: PathBuf,
}

impl Library {
    /// The library in `dir` (made when a part is first saved).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Its folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The saved parts' file names, in order.
    pub fn saved(&self) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let kind = Path::new(&name).extension()?.to_str()?.to_ascii_lowercase();
                KINDS.contains(&kind.as_str()).then_some(name)
            })
            .collect();
        out.sort_by_key(|n| n.to_lowercase());
        out
    }

    /// Saved part `file`'s path, refused when it reaches out of the folder.
    fn path(&self, file: &str) -> Result<PathBuf, String> {
        if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
            return Err("No Such Part".into());
        }
        Ok(self.dir.join(file))
    }

    /// When saved part `file` last changed; `None` for a built-in.
    pub fn changed(&self, part: &str) -> Option<std::time::SystemTime> {
        if BUILT_IN.contains(&part) {
            return None;
        }
        std::fs::metadata(self.path(part).ok()?)
            .ok()?
            .modified()
            .ok()
    }

    /// Part `part`: a built-in, or a saved part read from its file.
    pub fn load(&self, part: &str) -> Result<RawMesh, String> {
        if let Some(m) = built_in(part) {
            return Ok(m);
        }
        let path = self.path(part)?;
        let opened = werks_io::open(&path, 1.0, None).map_err(|e| e.to_string())?;
        let mut m = opened.mesh.compacted();
        if m.live_face_count() == 0 {
            return Err("The Part Has No Faces".into());
        }
        m.name = shown(part).to_owned();
        Ok(m)
    }

    /// Saves `mesh` as part `name` (`.glb`), `origin` its origin. Returns
    /// its file name.
    pub fn save(&self, name: &str, mesh: &RawMesh, origin: DVec3) -> Result<String, String> {
        let stem = file_name(name);
        if stem.is_empty() {
            return Err("No Name".into());
        }
        let mut shifted = mesh.compacted();
        if shifted.live_face_count() == 0 {
            return Err("The Object Has No Faces".into());
        }
        for v in 0..shifted.vertex_count() {
            let p = shifted.positions()[v];
            shifted.set_position(v, [0, 1, 2].map(|k| (f64::from(p[k]) - origin[k]) as f32));
        }
        shifted.name = stem.clone();
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let file = format!("{stem}.glb");
        werks_io::export(
            &shifted,
            werks_io::Format::Glb,
            1.0,
            [0.0; 3],
            &self.dir.join(&file),
            &[],
        )
        .map_err(|e| e.to_string())?;
        Ok(file)
    }

    /// Renames saved part `file` to `name`, its kind kept. Returns its new
    /// file name.
    pub fn rename(&self, file: &str, name: &str) -> Result<String, String> {
        let from = self.path(file)?;
        let stem = file_name(name);
        if stem.is_empty() {
            return Err("No Name".into());
        }
        let kind = from
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("glb")
            .to_owned();
        let to = format!("{stem}.{kind}");
        if to == file {
            return Ok(to);
        }
        let path = self.dir.join(&to);
        if path.exists() {
            return Err("A Part Of That Name Exists".into());
        }
        std::fs::rename(from, path).map_err(|e| e.to_string())?;
        Ok(to)
    }

    /// Deletes saved part `file`.
    pub fn delete(&self, file: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(file)?).map_err(|e| e.to_string())
    }
}

/// What the library's inputs asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Choose this part.
    Choose(String),
    /// Rename saved part (file) to (name).
    Rename(String, String),
    /// Ask before deleting saved part (file).
    Delete(String),
    /// Save the active object as part (name).
    Save(String),
}

/// What Scale, Turn and Offset did this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Changed {
    /// A value changed.
    pub changed: bool,
    /// One is being dragged.
    pub dragging: bool,
}

/// Insert Mesh's inputs in Operation Inputs: the library, then Scale, Turn
/// and Offset. `renaming` is a rename under way (file, name); `save_name`
/// the name typed to save under; `can_save` whether there is an active
/// object to save.
pub fn inputs(
    ui: &mut egui::Ui,
    library: &Library,
    v: &mut InsertValues,
    renaming: &mut Option<(String, String)>,
    save_name: &mut String,
    can_save: bool,
) -> (Option<Action>, Changed) {
    let mut action = None;
    ui.separator();
    ui.strong("Insert Mesh");
    egui::ScrollArea::vertical()
        .id_salt("insert_parts")
        .max_height(180.0)
        .show(ui, |ui| {
            ui.weak("Built In");
            ui.horizontal_wrapped(|ui| {
                for p in BUILT_IN {
                    if ui.add(egui::Button::new(p).selected(v.part == p)).clicked() {
                        action = Some(Action::Choose(p.to_owned()));
                    }
                }
            });
            let saved = library.saved();
            if !saved.is_empty() {
                ui.weak("Saved");
            }
            for file in saved {
                ui.horizontal(|ui| {
                    if let Some((from, to)) = renaming
                        && *from == file
                    {
                        let r = ui.text_edit_singleline(to);
                        if r.lost_focus() {
                            action = Some(Action::Rename(from.clone(), to.clone()));
                            *renaming = None;
                        }
                        return;
                    }
                    if ui
                        .add(egui::Button::new(shown(&file)).selected(v.part == file))
                        .on_hover_text(&file)
                        .clicked()
                    {
                        action = Some(Action::Choose(file.clone()));
                    }
                    if ui.small_button("Rename").clicked() {
                        *renaming = Some((file.clone(), shown(&file).to_owned()));
                    }
                    if ui.small_button("Delete").clicked() {
                        action = Some(Action::Delete(file.clone()));
                    }
                });
            }
        });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(save_name)
                .hint_text("Name")
                .desired_width(120.0),
        );
        if ui
            .add_enabled(
                can_save && !save_name.trim().is_empty(),
                egui::Button::new("Add Active Object"),
            )
            .on_disabled_hover_text("Make An Object Active And Type A Name")
            .on_hover_text("Saves It As Drawn, Its Origin The Part's")
            .clicked()
        {
            action = Some(Action::Save(save_name.trim().to_owned()));
        }
    });
    ui.weak(format!("{}", library.dir().display()));
    let mut changed = Changed::default();
    let mut row = |ui: &mut egui::Ui, label: &str, drag: egui::DragValue<'_>, tip: &str| {
        ui.horizontal(|ui| {
            ui.label(label);
            let r = ui.add(drag).on_hover_text(tip);
            changed.changed |= r.changed();
            changed.dragging |= r.dragged();
        });
    };
    let (mut scale, mut turn, mut offset) = (v.scale, v.turn, v.offset);
    row(
        ui,
        "Scale",
        egui::DragValue::new(&mut scale)
            .range(0.001..=1000.0)
            .speed(0.01)
            .suffix(" ×"),
        "Times The Part's Own Size",
    );
    row(
        ui,
        "Turn",
        egui::DragValue::new(&mut turn)
            .range(-360.0..=360.0)
            .speed(1.0)
            .suffix("°"),
        "About The Surface's Normal",
    );
    row(
        ui,
        "Offset",
        egui::DragValue::new(&mut offset)
            .range(-10_000.0..=10_000.0)
            .speed(0.05)
            .suffix(" mm"),
        "Along The Surface's Normal",
    );
    v.scale = scale;
    v.turn = turn;
    v.offset = offset;
    ui.weak("These Change The Part Just Inserted");
    (action, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Signed volume by the divergence theorem over the fanned faces.
    fn volume(m: &RawMesh) -> f64 {
        let p = |i: u32| {
            let q = m.positions()[i as usize];
            DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
        };
        let mut v = 0.0;
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c = m.face(f);
            for k in 1..c.len() - 1 {
                v += p(c[0]).dot(p(c[k]).cross(p(c[k + 1]))) / 6.0;
            }
        }
        v
    }

    #[test]
    fn the_built_in_parts_are_closed_outward_and_stand_on_their_origin() {
        let pi = std::f64::consts::PI;
        for (name, expected) in [
            ("Sphere", 4.0 / 3.0 * pi * 125.0),
            ("Cube", 1000.0),
            ("Cylinder", pi * 25.0 * 10.0),
            ("Cone", pi * 25.0 * 10.0 / 3.0),
            ("Torus", 2.0 * pi * pi * 3.5 * 1.5 * 1.5),
            (
                "Capsule",
                pi * 2.5 * 2.5 * 5.0 + 4.0 / 3.0 * pi * 2.5 * 2.5 * 2.5,
            ),
            ("Link", pi * (4.0 * 1.75 + 2.0 * pi * 2.25)),
        ] {
            let m = built_in(name).expect(name);
            assert_eq!(m.name, name);
            assert_eq!(open_edges(&m), 0, "{name} is closed");
            let v = volume(&m);
            assert!(v > 0.0, "{name} faces out");
            assert!(
                (v - expected).abs() / expected < 0.02,
                "{name}: {v} not {expected}"
            );
            let (lo, hi) = m.bounds().unwrap();
            assert!(lo[2].abs() < 1e-5, "{name} stands on Z = 0");
            assert!((lo[0] + hi[0]).abs() < 1e-4 && (lo[1] + hi[1]).abs() < 1e-4);
            let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max);
            assert!((size - 10.0).abs() < 1e-3, "{name} is 10 mm: {size}");
        }
        assert!(built_in("Teapot").is_none());
    }

    #[test]
    fn a_part_lands_on_the_point_along_the_normal_scaled_turned_and_offset() {
        let at = Placement {
            point: DVec3::new(5.0, -3.0, 2.0),
            normal: DVec3::X,
            right: DVec3::new(0.0, 1.0, 0.3),
        };
        let cone = built_in("Cone").unwrap();
        let v = InsertValues {
            part: "Cone".into(),
            scale: 2.0,
            turn: 90.0,
            offset: 1.0,
        };
        let (m, origin) = placed(&cone, &at, &v, &[DMat3::IDENTITY]);
        assert_eq!(m.name, "Cone");
        assert!(origin.distance(DVec3::new(6.0, -3.0, 2.0)) < 1e-9);
        // The tip, 10 mm up the part's Z, is 20 mm along the normal.
        let (lo, hi) = m.bounds().unwrap();
        assert!((f64::from(hi[0]) - 26.0).abs() < 1e-4, "{hi:?}");
        assert!((f64::from(lo[0]) - 6.0).abs() < 1e-4, "{lo:?}");
        // Diameter 20 across the surface.
        assert!((f64::from(hi[1] - lo[1]) - 20.0).abs() < 0.1);
        assert!(volume(&m) > 0.0);
        // Turned: the cube's +X face goes to the frame's turned X.
        let (r, _) = frame(&at, 90.0, 0.0);
        let x0 = frame(&at, 0.0, 0.0).0.x_axis;
        assert!(r.x_axis.dot(x0).abs() < 1e-9);
        assert!(r.z_axis.distance(DVec3::X) < 1e-9);
        assert!((r.determinant() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn symmetry_copies_land_in_one_mesh_still_facing_out() {
        let at = Placement {
            point: DVec3::new(20.0, 0.0, 0.0),
            normal: DVec3::X,
            right: DVec3::Y,
        };
        let s = werks_brush::symmetry::SymmetrySettings {
            mirror: [true, false, false],
            ..Default::default()
        };
        let copies = s.transforms();
        assert_eq!(copies.len(), 2);
        let cube = built_in("Cube").unwrap();
        let (m, _) = placed(&cube, &at, &InsertValues::default(), &copies);
        assert_eq!(m.vertex_count(), 16);
        assert_eq!(open_edges(&m), 0);
        assert!((volume(&m) - 2000.0).abs() < 1e-3, "{}", volume(&m));
        let (lo, hi) = m.bounds().unwrap();
        assert!((lo[0] + 30.0).abs() < 1e-4 && (hi[0] - 30.0).abs() < 1e-4);
    }

    #[test]
    fn the_library_saves_renames_loads_and_deletes_parts() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-inserts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let lib = Library::new(dir.clone());
        assert!(lib.saved().is_empty());
        let mut ball = built_in("Sphere").unwrap();
        for v in 0..ball.vertex_count() {
            let p = ball.positions()[v];
            ball.set_position(v, [p[0] + 100.0, p[1], p[2] + 50.0]);
        }
        let file = lib
            .save("My Bead!", &ball, DVec3::new(100.0, 0.0, 50.0))
            .unwrap();
        assert_eq!(file, "My Bead_.glb");
        assert_eq!(lib.saved(), vec![file.clone()]);
        let back = lib.load(&file).unwrap();
        assert_eq!(back.name, "My Bead_");
        let (lo, hi) = back.bounds().unwrap();
        assert!(
            lo[2].abs() < 1e-3 && (hi[2] - 10.0).abs() < 1e-3,
            "{lo:?} {hi:?}"
        );
        assert!((lo[0] + 5.0).abs() < 1e-3);
        let renamed = lib.rename(&file, "Bead").unwrap();
        assert_eq!(renamed, "Bead.glb");
        assert!(lib.changed(&renamed).is_some());
        assert!(lib.load(&file).is_err());
        lib.save("Other", &ball, DVec3::ZERO).unwrap();
        assert!(lib.rename("Other.glb", "Bead").is_err());
        assert!(lib.load("../etc").is_err());
        lib.delete(&renamed).unwrap();
        assert_eq!(lib.saved(), vec!["Other.glb".to_owned()]);
        assert!(lib.save("  ", &ball, DVec3::ZERO).is_err());
        assert_eq!(shown("Other.glb"), "Other");
        assert_eq!(shown("Torus"), "Torus");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
