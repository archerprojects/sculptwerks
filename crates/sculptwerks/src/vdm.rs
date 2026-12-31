//! SculptWerks — Make VDM | v0.0.48 | Monday 14 December 2026
//!
//! Sculpting your own vector displacement map (production notes §4.2,
//! Insertion; M11), in the Vector Displacement brush's Operation Inputs:
//!
//! 1. **New VDM Plane** adds a flat square, Size across, a 128 × 128 grid
//!    lying on Z = 0 centred on the scene's origin, as the active object.
//!    Each point keeps where it lay on the grid in three vertex groups:
//!    `VDM U` and `VDM V` (0 to 1 across it, U along +X, V along +Y) and
//!    `VDM Size` (the Size over 1000 mm). Dynamic topology gives a new
//!    point the mean of its edge's weights, so a point it adds knows its
//!    place too.
//! 2. Sculpt it with any brushes, its edge left where it lay.
//! 3. **Save VDM** reads each point's move from its place, in radii (half
//!    the Size is one), laid on a 256-pixel image across the square (X
//!    along the tip's right, Y its up, Z out of the surface), and writes
//!    it as OpenEXR to the Brush Library's alphas folder.

use werks_brush::alpha::Image;
use werks_geom::DVec3;
use werks_mesh::raw::RawMesh;

/// The groups a VDM plane's points keep their place in.
pub const GROUP_U: &str = "VDM U";
/// See [`GROUP_U`].
pub const GROUP_V: &str = "VDM V";
/// The plane's Size over [`SIZE_SCALE`].
pub const GROUP_SIZE: &str = "VDM Size";
/// What the Size is divided by to keep it as a weight, mm.
const SIZE_SCALE: f64 = 1000.0;
/// The plane's quads across.
pub const GRID: u32 = 128;
/// The saved map's pixels across.
pub const PIXELS: usize = 256;
/// The largest Size, mm.
pub const MAX_SIZE: f64 = SIZE_SCALE;

/// A VDM plane `size` mm across (see the module notes).
pub fn plane(size: f64) -> RawMesh {
    let size = size.clamp(0.1, MAX_SIZE);
    let mut m = RawMesh::new("VDM Plane");
    let n = GRID + 1;
    for j in 0..n {
        for i in 0..n {
            let (u, v) = (
                f64::from(i) / f64::from(GRID),
                f64::from(j) / f64::from(GRID),
            );
            m.add_vertex([((u - 0.5) * size) as f32, ((v - 0.5) * size) as f32, 0.0]);
        }
    }
    for j in 0..GRID {
        for i in 0..GRID {
            let a = j * n + i;
            m.add_face(&[a, a + 1, a + n + 1, a + n]);
        }
    }
    for (name, weight) in [
        (
            GROUP_U,
            Box::new(move |i: u32| f64::from(i % n) / f64::from(GRID)) as Box<dyn Fn(u32) -> f64>,
        ),
        (
            GROUP_V,
            Box::new(move |i: u32| f64::from(i / n) / f64::from(GRID)),
        ),
        (GROUP_SIZE, Box::new(move |_| size / SIZE_SCALE)),
    ] {
        let g = m.insert_vertex_group(usize::MAX, name.to_owned());
        for p in 0..m.vertex_count() {
            m.set_weight(g, p, Some(weight(p as u32) as f32));
        }
    }
    m
}

/// Whether `mesh` is a VDM plane: it holds the three groups.
pub fn is_plane(mesh: &RawMesh) -> bool {
    [GROUP_U, GROUP_V, GROUP_SIZE]
        .iter()
        .all(|g| mesh.vertex_groups().iter().any(|x| x.name == *g))
}

/// The plane's moves as a vector map `pixels` square, in radii.
pub fn capture(mesh: &RawMesh, pixels: usize) -> Result<Image<[f32; 3]>, String> {
    let group = |name: &str| {
        mesh.vertex_groups()
            .iter()
            .find(|g| g.name == name)
            .ok_or("Not A VDM Plane: Make One With New VDM Plane")
    };
    let (gu, gv, gs) = (group(GROUP_U)?, group(GROUP_V)?, group(GROUP_SIZE)?);
    let size = (0..mesh.vertex_count())
        .find_map(|p| gs.weight(p))
        .map(|w| f64::from(w) * SIZE_SCALE)
        .filter(|s| *s > 0.0)
        .ok_or("The Plane Has Lost Its Size")?;
    let half = size / 2.0;
    // Each point: where it lies on the image (pixels) and its move (radii).
    let mut at: Vec<Option<(f64, f64, DVec3)>> = Vec::with_capacity(mesh.vertex_count());
    let last = (pixels - 1) as f64;
    for p in 0..mesh.vertex_count() {
        at.push(match (gu.weight(p), gv.weight(p)) {
            (Some(u), Some(v)) => {
                let (u, v) = (f64::from(u), f64::from(v));
                let q = mesh.positions()[p];
                let now = DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]));
                let was = DVec3::new((u - 0.5) * size, (v - 0.5) * size, 0.0);
                Some((u * last, (1.0 - v) * last, (now - was) / half))
            }
            _ => None,
        });
    }
    let mut data = vec![[0.0f32; 3]; pixels * pixels];
    let tris = mesh.triangles();
    for t in tris.as_chunks::<3>().0 {
        let (Some(a), Some(b), Some(c)) = (at[t[0] as usize], at[t[1] as usize], at[t[2] as usize])
        else {
            continue;
        };
        let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
        if area.abs() < 1e-12 {
            continue;
        }
        let x0 = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
        let x1 = (a.0.max(b.0).max(c.0).ceil() as usize).min(pixels - 1);
        let y0 = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
        let y1 = (a.1.max(b.1).max(c.1).ceil() as usize).min(pixels - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f64, y as f64);
                let wa = ((b.0 - px) * (c.1 - py) - (c.0 - px) * (b.1 - py)) / area;
                let wb = ((c.0 - px) * (a.1 - py) - (a.0 - px) * (c.1 - py)) / area;
                let wc = 1.0 - wa - wb;
                const EDGE: f64 = -1e-9;
                if wa < EDGE || wb < EDGE || wc < EDGE {
                    continue;
                }
                let d = a.2 * wa + b.2 * wb + c.2 * wc;
                data[y * pixels + x] = d.as_vec3().to_array();
            }
        }
    }
    Ok(Image {
        width: pixels,
        height: pixels,
        data,
    })
}

/// What Make VDM's inputs asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Add a VDM plane.
    New,
    /// Save the active VDM plane under this name.
    Save(String),
}

/// Make VDM's inputs: Size, New VDM Plane, the name, Save VDM.
/// `can_save` whether the active object is a VDM plane.
pub fn inputs(
    ui: &mut egui::Ui,
    size: &mut f64,
    name: &mut String,
    can_save: bool,
) -> (Option<Action>, bool) {
    let mut action = None;
    let mut changed = false;
    ui.separator();
    ui.strong("Make VDM");
    ui.horizontal(|ui| {
        ui.label("Size");
        changed |= ui
            .add(
                egui::DragValue::new(size)
                    .range(0.1..=MAX_SIZE)
                    .speed(0.1)
                    .suffix(" mm"),
            )
            .on_hover_text("The Plane's Width: Two Radii Of The Stamp")
            .changed();
        if ui
            .button("New VDM Plane")
            .on_hover_text("A Flat Grid At The Scene's Origin To Sculpt")
            .clicked()
        {
            action = Some(Action::New);
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(name)
                .hint_text("Name")
                .desired_width(120.0),
        );
        if ui
            .add_enabled(
                can_save && !name.trim().is_empty(),
                egui::Button::new("Save VDM"),
            )
            .on_disabled_hover_text("Make A VDM Plane Active And Type A Name")
            .on_hover_text("Saves The Plane's Shape As This Brush's Tip")
            .clicked()
        {
            action = Some(Action::Save(name.trim().to_owned()));
        }
    });
    ui.weak("Sculpt The Plane, Its Edge Left Flat, Then Save");
    (action, changed)
}

/// A name made safe as a file name, `.exr` added.
pub fn file_name(name: &str) -> Option<String> {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_owned();
    (!stem.is_empty()).then(|| format!("{stem}.exr"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_brush::alpha::{Tip, made};

    #[test]
    fn a_plane_keeps_its_place_and_a_flat_one_captures_nothing() {
        let m = plane(20.0);
        assert_eq!(m.vertex_count(), ((GRID + 1) * (GRID + 1)) as usize);
        assert!(is_plane(&m));
        assert!(!is_plane(&RawMesh::new("x")));
        let (lo, hi) = m.bounds().unwrap();
        assert!((lo[0] + 10.0).abs() < 1e-5 && (hi[1] - 10.0).abs() < 1e-5);
        let img = capture(&m, 64).unwrap();
        assert!(img.data.iter().all(|d| d.iter().all(|c| c.abs() < 1e-5)));
        assert!(capture(&RawMesh::new("x"), 64).is_err());
        assert_eq!(file_name("My Horn!").as_deref(), Some("My Horn_.exr"));
        assert!(file_name(" ").is_none());
    }

    #[test]
    fn a_sculpted_plane_saves_the_shape_it_was_given() {
        // Move every point by Horn's vector at its place: the capture is
        // Horn again.
        let size = 30.0;
        let mut m = plane(size);
        let Some(horn) = made("Horn") else {
            panic!("Horn");
        };
        let n = GRID + 1;
        for p in 0..m.vertex_count() {
            let (i, j) = (p as u32 % n, p as u32 / n);
            let (u, v) = (
                f64::from(i) / f64::from(GRID) * 2.0 - 1.0,
                f64::from(j) / f64::from(GRID) * 2.0 - 1.0,
            );
            let d = horn.vector(u, v) * (size / 2.0);
            let q = m.positions()[p];
            m.set_position(p, [q[0] + d.x as f32, q[1] + d.y as f32, q[2] + d.z as f32]);
        }
        let img = capture(&m, PIXELS).unwrap();
        let got = Tip::Vector(img);
        let mut worst: f64 = 0.0;
        for k in 0..=20 {
            for l in 0..=20 {
                let (u, v) = (-1.0 + 0.1 * f64::from(k), -1.0 + 0.1 * f64::from(l));
                worst = worst.max(got.vector(u, v).distance(horn.vector(u, v)));
            }
        }
        // The grid is 128 across and the horn's tip is sharp.
        assert!(worst < 0.05, "worst {worst}");
        let mid = got.vector(0.0, 0.0);
        // No pixel lies exactly on the sharp tip.
        assert!((mid.z - 1.5).abs() < 0.05, "{mid}");
    }

    #[test]
    fn a_point_added_between_two_keeps_its_place() {
        // As dynamic topology adds one: the mean of its edge's weights.
        let mut m = plane(10.0);
        let (a, b) = (0usize, 1usize);
        let mid: Vec<Option<f32>> = m
            .vertex_groups()
            .iter()
            .map(|g| Some((g.weight(a).unwrap() + g.weight(b).unwrap()) / 2.0))
            .collect();
        let qa = m.positions()[a];
        let qb = m.positions()[b];
        let p = m.add_vertex([(qa[0] + qb[0]) / 2.0, (qa[1] + qb[1]) / 2.0, 0.0]) as usize;
        for (g, w) in mid.into_iter().enumerate() {
            m.set_weight(g, p, w);
        }
        m.add_face(&[a as u32, p as u32, GRID + 1]);
        let img = capture(&m, 64).unwrap();
        assert!(img.data.iter().all(|d| d.iter().all(|c| c.abs() < 1e-5)));
    }
}
