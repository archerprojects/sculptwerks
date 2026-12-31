//! SculptWerks — sculpting a volume object | v0.0.39 | Tuesday 1 December 2026
//!
//! The Volume tab's brushes at work on the canvas (production notes §4.1,
//! §4.2; M06):
//!
//! * **The session.** Choosing a volume brush on a volume object makes its
//!   grid and surface (`werks_volume`) on a worker thread, or takes them as
//!   Surface To Volume left them; the session lasts while that object stays
//!   active, a volume, and unchanged from outside.
//! * **Strokes** go to `werks_brush::volume`: each dab edits the field and
//!   the surface is worked out again round the bricks it changed. As a
//!   stroke ends its surface and field are carried into the scene's object,
//!   so saving, exporting and the statistics see it, and its bricks, as they
//!   were and became, are one undo step (`werks_volume::grid::BrickEdit`),
//!   which outlives the session.
//! * **Upload.** The surface is drawn from the renderer's sculpt buffers
//!   (as the surface tier's, `sculpt.rs`), laid out in slots, one per chunk
//!   (a brick's faces) with a quarter more room. Each frame of a stroke
//!   writes again only the chunks the edits touched, and the points added
//!   since; a chunk grown past its slot moves into spare room. Only when
//!   that runs out, or the surface is compacted, is it all sent again.

use std::collections::HashMap;
use std::time::Instant;

use rayon::prelude::*;
use werks_brush::engine::{StrokeSetup, View};
use werks_brush::settings::{BrushKind, BrushSettings};
use werks_brush::volume::VolumeStroke;
use werks_geom::DVec3;
use werks_input::Sample;
use werks_mesh::scene::Scene;
use werks_render::mesh::{EDGE_BITS_PER_WORD, SculptArrays, pack_normal};
use werks_render::renderer::CanvasRenderer;
use werks_volume::extract::Surface;
use werks_volume::grid::{BrickEdit, BrickKey, Grid};

/// Every edge of a volume triangle is a real edge (drawn as wire).
const ALL_EDGES: u32 = 0b111;

/// Where each chunk's triangles sit in the GPU buffers.
struct ChunkSlots {
    index: HashMap<BrickKey, usize>,
    base: Vec<usize>,
    room: Vec<usize>,
    used: usize,
    total: usize,
    point_room: usize,
    angle: f32,
}

impl ChunkSlots {
    fn room_for(len: usize) -> usize {
        (len * 5 / 4 + 50).next_multiple_of(EDGE_BITS_PER_WORD)
    }

    /// A slot of `room` for chunk `c` in the spare room; its place, or
    /// `None` with no room left.
    fn take(&mut self, c: BrickKey, room: usize) -> Option<usize> {
        if self.used + room > self.total {
            return None;
        }
        let i = self.base.len();
        self.index.insert(c, i);
        self.base.push(self.used);
        self.room.push(room);
        self.used += room;
        Some(i)
    }
}

/// A slot's corners, normals and edge bits.
type Arrays = (Vec<u32>, Vec<u32>, Vec<u32>);

/// A chunk's slot: corners, normals and edge bits, `room` triangles.
fn chunk_arrays(surface: &Surface, faces: &[u32], room: usize, cos: f64) -> Arrays {
    let mut tris = vec![0u32; room * 3];
    let mut normals = vec![0u32; room * 3];
    let mut edges = vec![0u32; room / EDGE_BITS_PER_WORD];
    for (i, &f) in faces.iter().enumerate().take(room) {
        let c = surface.mesh.face(f as usize);
        tris[i * 3..i * 3 + 3].copy_from_slice(&c[..3]);
        let own = surface.area_vector(f).normalize_or_zero();
        for k in 0..3 {
            normals[i * 3 + k] = pack_normal(surface.corner_normal(f, k, own, cos));
        }
        edges[i / EDGE_BITS_PER_WORD] |= ALL_EDGES << (3 * (i % EDGE_BITS_PER_WORD));
    }
    (tris, normals, edges)
}

/// The cosine for a smooth angle in degrees; below −1 at 180 or more.
fn smooth_cos(angle: f32) -> f64 {
    if angle >= 180.0 {
        -2.0
    } else {
        f64::from(angle.max(0.0)).to_radians().cos() - 1e-9
    }
}

/// One volume object being sculpted.
pub struct VolumeSession {
    /// The object, by its place in the scene.
    pub object: usize,
    grid: Grid,
    surface: Surface,
    stroke: Option<VolumeStroke>,
    /// The stroke is the pen's (else the mouse's).
    pub pen_stroke: bool,
    slots: Option<ChunkSlots>,
    /// Points uploaded so far.
    points_up: usize,
    /// The scene object's points and faces when last carried to.
    counts: (usize, usize),
}

impl VolumeSession {
    /// A session on the object at `object`, from its grid and surface.
    pub fn new(object: usize, grid: Grid, surface: Surface, scene: &Scene) -> Self {
        let m = &scene.objects[object].mesh;
        Self {
            object,
            grid,
            surface,
            stroke: None,
            pen_stroke: false,
            slots: None,
            points_up: 0,
            counts: (m.vertex_count(), m.face_count()),
        }
    }

    /// Whether `scene` still has this session's object active, a volume,
    /// unchanged from outside.
    pub fn matches(&self, scene: &Scene) -> bool {
        scene.active == Some(self.object)
            && scene.objects.get(self.object).is_some_and(|o| {
                o.volume.is_some() && (o.mesh.vertex_count(), o.mesh.face_count()) == self.counts
            })
    }

    /// Whether a stroke is under way.
    pub fn stroking(&self) -> bool {
        self.stroke.is_some()
    }

    /// The field's surface as it stands, mid-stroke included (0.0.39: the
    /// modifier stack follows it live).
    pub fn surface_mesh(&self) -> &werks_mesh::raw::RawMesh {
        &self.surface.mesh
    }

    /// The field's surface along a ray, if it meets it.
    pub fn ray_cast(&self, o: DVec3, d: DVec3) -> Option<DVec3> {
        self.grid.ray(o, d)
    }

    /// Starts a stroke of `kind` at `s`.
    #[allow(clippy::too_many_arguments)]
    pub fn begin(
        &mut self,
        view: &dyn View,
        kind: BrushKind,
        settings: &BrushSettings,
        invert: bool,
        setup: &StrokeSetup,
        s: Sample,
        pen: bool,
    ) {
        self.stroke = VolumeStroke::start(
            &mut self.grid,
            &mut self.surface,
            view,
            kind,
            settings,
            invert,
            setup,
            s,
        );
        self.pen_stroke = pen;
    }

    /// Takes sample `s` into the stroke.
    pub fn push(&mut self, view: &dyn View, s: Sample) {
        if let Some(stroke) = &mut self.stroke {
            stroke.push(&mut self.grid, &mut self.surface, view, s);
        }
    }

    /// Ends the stroke, carried into the scene; its undo step, if it
    /// changed anything.
    pub fn end(&mut self, scene: &mut Scene) -> Option<BrickEdit> {
        let stroke = self.stroke.take()?;
        let edit = stroke.finish(&self.grid);
        if edit.is_empty() {
            return None;
        }
        self.carry(scene);
        Some(edit)
    }

    /// Edits the grid with `edit` (a Construct tool, 0.0.18), the surface
    /// worked out again round the bricks it changed and carried into the
    /// scene. Returns the undo step.
    pub fn edit(
        &mut self,
        scene: &mut Scene,
        edit: impl FnOnce(&mut Grid) -> BrickEdit,
    ) -> BrickEdit {
        let e = edit(&mut self.grid);
        if !e.is_empty() {
            self.surface.update(&self.grid, &e.keys());
            self.carry(scene);
        }
        e
    }

    /// Takes `edit` back (`undo`) or does it again, carried into the scene.
    pub fn step(&mut self, scene: &mut Scene, edit: &BrickEdit, undo: bool) {
        let keys = if undo {
            edit.undo(&mut self.grid)
        } else {
            edit.redo(&mut self.grid)
        };
        self.surface.update(&self.grid, &keys);
        self.carry(scene);
    }

    /// The surface and field into the scene's object; the surface
    /// compacted first when its dead parts outnumber the live.
    fn carry(&mut self, scene: &mut Scene) {
        let started = Instant::now();
        if self.surface.worth_compacting() {
            self.surface.compact();
            self.slots = None;
        }
        let o = &mut scene.objects[self.object];
        let name = std::mem::take(&mut o.mesh.name);
        o.mesh = self.surface.mesh.compacted();
        o.mesh.name = name;
        o.volume = Some(Box::new(self.grid.to_field()));
        self.counts = (o.mesh.vertex_count(), o.mesh.face_count());
        log::info!(
            "volume: stroke carried ({} faces, {} bricks) in {} ms",
            self.counts.1,
            self.grid.brick_count(),
            started.elapsed().as_millis()
        );
    }

    /// Marks the surface for a whole upload.
    pub fn reupload(&mut self) {
        self.slots = None;
    }

    /// Sends the surface to `renderer`: whole when it no longer fits its
    /// slots, else only the chunks touched and the points added.
    pub fn upload(
        &mut self,
        renderer: &mut CanvasRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        angle: f32,
    ) {
        let cos = smooth_cos(angle);
        let n = self.surface.mesh.vertex_count();
        let fits = self
            .slots
            .as_ref()
            .is_some_and(|s| s.angle == angle && n <= s.point_room);
        if fits && self.partial(renderer, queue, cos) {
            return;
        }
        self.whole(renderer, device, angle, cos);
    }

    /// The touched chunks and new points only; `false` if they no longer
    /// fit.
    fn partial(&mut self, renderer: &mut CanvasRenderer, queue: &wgpu::Queue, cos: f64) -> bool {
        let n = self.surface.mesh.vertex_count();
        let touched = self.surface.take_touched();
        if self.points_up < n {
            renderer.write_sculpt_points(
                queue,
                self.points_up,
                &self.surface.mesh.positions()[self.points_up..n],
            );
        }
        let Some(slots) = &mut self.slots else {
            return false;
        };
        let mut work: Vec<(usize, Vec<u32>)> = Vec::new();
        let mut emptied: Vec<(usize, usize)> = Vec::new();
        for c in touched {
            let faces = self.surface.chunk_faces(c);
            let i = match slots.index.get(&c) {
                Some(&i) => {
                    if faces.len() > slots.room[i] {
                        let old = (slots.base[i], slots.room[i]);
                        let room = (faces.len() * 3 / 2 + 50).next_multiple_of(EDGE_BITS_PER_WORD);
                        if slots.used + room > slots.total {
                            self.surface.take_touched();
                            return false;
                        }
                        slots.base[i] = slots.used;
                        slots.room[i] = room;
                        slots.used += room;
                        emptied.push(old);
                    }
                    i
                }
                None if faces.is_empty() => continue,
                None => match slots.take(c, ChunkSlots::room_for(faces.len())) {
                    Some(i) => i,
                    None => return false,
                },
            };
            work.push((i, faces));
        }
        for (base, room) in emptied {
            let zeros = vec![0u32; room * 3];
            let edges = vec![0u32; room / EDGE_BITS_PER_WORD];
            renderer.write_sculpt_triangles(queue, base, Some((&zeros, &edges)), &zeros);
        }
        let surface = &self.surface;
        let slots_ref = &*slots;
        let parts: Vec<(usize, Arrays)> = work
            .par_iter()
            .map(|(i, faces)| (*i, chunk_arrays(surface, faces, slots_ref.room[*i], cos)))
            .collect();
        for (i, (tris, normals, edges)) in &parts {
            renderer.write_sculpt_triangles(
                queue,
                slots_ref.base[*i],
                Some((tris.as_slice(), edges.as_slice())),
                normals,
            );
        }
        self.points_up = n;
        true
    }

    /// Lays the slots out again and sends everything.
    fn whole(
        &mut self,
        renderer: &mut CanvasRenderer,
        device: &wgpu::Device,
        angle: f32,
        cos: f64,
    ) {
        let started = Instant::now();
        self.surface.take_touched();
        let keys = self.surface.chunk_keys();
        let faces: Vec<Vec<u32>> = keys
            .par_iter()
            .map(|&c| self.surface.chunk_faces(c))
            .collect();
        let mut slots = ChunkSlots {
            index: HashMap::new(),
            base: Vec::new(),
            room: Vec::new(),
            used: 0,
            total: usize::MAX,
            point_room: 0,
            angle,
        };
        for (c, f) in keys.iter().zip(&faces) {
            slots.take(*c, ChunkSlots::room_for(f.len()));
        }
        slots.total = (slots.used + slots.used / 2 + 4096).next_multiple_of(EDGE_BITS_PER_WORD);
        let n = self.surface.mesh.vertex_count();
        slots.point_room = n * 3 / 2 + 65_536;
        let surface = &self.surface;
        let parts: Vec<_> = faces
            .par_iter()
            .zip(slots.room.par_iter())
            .map(|(f, &room)| chunk_arrays(surface, f, room, cos))
            .collect();
        let mut tris = Vec::with_capacity(slots.total * 3);
        let mut normals = Vec::with_capacity(slots.total * 3);
        let mut edges = Vec::with_capacity(slots.total / EDGE_BITS_PER_WORD);
        for (t, nm, e) in parts {
            tris.extend(t);
            normals.extend(nm);
            edges.extend(e);
        }
        tris.resize(slots.total * 3, 0);
        normals.resize(slots.total * 3, 0);
        edges.resize(slots.total / EDGE_BITS_PER_WORD, 0);
        let mask = vec![0.0f32; n];
        renderer.set_sculpt(
            device,
            &SculptArrays {
                points: surface.mesh.positions(),
                point_room: slots.point_room,
                triangles: &tris,
                normals: &normals,
                edges: &edges,
                mask: &mask,
            },
        );
        log::info!(
            "volume: uploaded {} chunks, {} points in {} ms",
            keys.len(),
            n,
            started.elapsed().as_millis()
        );
        self.points_up = n;
        self.slots = Some(slots);
    }
}

/// Takes `edit` back (`undo`) or does it again on the object at `place`
/// with no session: its field made a grid, edited, and its surface worked
/// out whole. Returns whether it could.
pub fn step_without_session(scene: &mut Scene, place: usize, edit: &BrickEdit, undo: bool) -> bool {
    let Some(o) = scene.objects.get_mut(place) else {
        return false;
    };
    let Some(field) = o.volume.as_ref() else {
        return false;
    };
    let mut grid = Grid::from_field(field);
    if undo {
        edit.undo(&mut grid);
    } else {
        edit.redo(&mut grid);
    }
    let name = std::mem::take(&mut o.mesh.name);
    o.mesh = Surface::of(&grid).mesh.compacted();
    o.mesh.name = name;
    o.volume = Some(Box::new(grid.to_field()));
    true
}

/// Edits the field of the object at `place` with `edit` with no session:
/// its field made a grid, edited, and its surface worked out whole. The
/// undo step; `None` with no volume object there.
pub fn edit_without_session(
    scene: &mut Scene,
    place: usize,
    edit: impl FnOnce(&mut Grid) -> BrickEdit,
) -> Option<BrickEdit> {
    let o = scene.objects.get_mut(place)?;
    let mut grid = Grid::from_field(o.volume.as_ref()?);
    let e = edit(&mut grid);
    if !e.is_empty() {
        let name = std::mem::take(&mut o.mesh.name);
        o.mesh = Surface::of(&grid).mesh.compacted();
        o.mesh.name = name;
        o.volume = Some(Box::new(grid.to_field()));
    }
    Some(e)
}

/// Makes a session's grid and surface from an object's field, on a worker.
pub fn prepare(field: werks_mesh::field::Field) -> (Grid, Surface) {
    let started = Instant::now();
    let grid = Grid::from_field(&field);
    let surface = Surface::of(&grid);
    log::info!(
        "volume: {} bricks, {} faces made ready in {} ms",
        grid.brick_count(),
        surface.mesh.face_count(),
        started.elapsed().as_millis()
    );
    (grid, surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_brush::settings::RadiusUnit;
    use werks_mesh::scene::SceneObject;

    /// Looking straight down, 0.1 mm a pixel, pixel (0, 0) over the origin.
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

    /// Whether two fields read alike at every sample (undo may leave the
    /// slots grown).
    fn same(
        a: &Option<Box<werks_mesh::field::Field>>,
        b: &Option<Box<werks_mesh::field::Field>>,
    ) -> bool {
        let (Some(a), Some(b)) = (a, b) else {
            return a.is_none() && b.is_none();
        };
        let (a, b) = (Grid::from_field(a), Grid::from_field(b));
        for z in -50..50 {
            for y in -50..50 {
                for x in -50..50 {
                    if a.value([x, y, z]) != b.value([x, y, z]) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// A scene of one volume ball of radius 8, active, and its session.
    fn ball() -> (Scene, VolumeSession) {
        let mut grid = Grid::new(0.4, DVec3::splat(-10.0), DVec3::splat(10.0));
        grid.apply(DVec3::splat(-10.0), DVec3::splat(10.0), |p, _| {
            (p.length() - 8.0) as f32
        });
        let surface = Surface::of(&grid);
        let mut mesh = surface.mesh.compacted();
        mesh.name = "Ball".into();
        let mut object = SceneObject::new(mesh);
        object.volume = Some(Box::new(grid.to_field()));
        let mut scene = Scene::default();
        scene.objects.push(object);
        scene.active = Some(0);
        let session = VolumeSession::new(0, grid, surface, &scene);
        (scene, session)
    }

    #[test]
    fn a_stroke_reaches_the_scene_and_undoes_with_or_without_a_session() {
        let (mut scene, mut v) = ball();
        let faces = scene.objects[0].mesh.face_count();
        let field = scene.objects[0].volume.clone();
        let settings = BrushSettings {
            unit: RadiusUnit::Scene,
            radius_mm: 3.0,
            strength: 1.0,
            ..BrushSettings::for_kind(BrushKind::Build)
        };
        let at = |x: f64| Sample::mouse(0, x, 0.0, true);
        v.begin(
            &Down,
            BrushKind::Build,
            &settings,
            false,
            &StrokeSetup::default(),
            at(-40.0),
            false,
        );
        for i in 1..=40 {
            v.push(&Down, at(-40.0 + f64::from(i) * 2.0));
        }
        let edit = v.end(&mut scene).expect("a step");
        assert!(v.matches(&scene));
        assert_eq!(scene.objects[0].mesh.name, "Ball");
        assert_ne!(scene.objects[0].mesh.face_count(), faces);
        assert!(!same(&scene.objects[0].volume, &field));
        // Every live face is in a chunk: the slots draw the whole surface.
        let in_chunks: usize = v
            .surface
            .chunk_keys()
            .iter()
            .map(|&c| v.surface.chunk_faces(c).len())
            .sum();
        assert_eq!(in_chunks, v.surface.mesh.live_face_count());
        // Undo in the session, then redo without one.
        v.step(&mut scene, &edit, true);
        assert!(same(&scene.objects[0].volume, &field));
        assert_eq!(scene.objects[0].mesh.face_count(), faces);
        assert!(step_without_session(&mut scene, 0, &edit, false));
        assert!(!same(&scene.objects[0].volume, &field));
        assert!(step_without_session(&mut scene, 0, &edit, true));
        assert!(same(&scene.objects[0].volume, &field));
        assert_eq!(scene.objects[0].mesh.name, "Ball");
    }
}
