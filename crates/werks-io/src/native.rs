//! SculptWerks — native file format | v0.0.65 | Tuesday 22 December 2026
//!
//! The native file is a binary glTF 2.0 file (`.glb`) with two layers
//! (production notes §4.11):
//!
//! * **Viewer layer** — standard glTF that any viewer, Blender or browser
//!   shows: one node and one triangle mesh per shown object, under a single
//!   root node that scales by 0.001 and turns Z up into Y up, so other
//!   software receives metres and Y up. Each vertex group goes with its
//!   mesh as a `_` attribute of one weight per point, 0 for a point not in
//!   the group, the route Blender's glTF exporter and importer take for
//!   custom point values. Hidden objects are left out of this layer only.
//! * **Model layer** — the `SCULPTWERKS_model` extension on the file's
//!   root, listed in `extensionsUsed` only, so other software ignores it.
//!   It holds every object, shown or hidden, in millimetres, Z up: name,
//!   visibility, lock, the active object, and per object its points, its
//!   faces (triangles, quads and n-gons, as they are) and its vertex groups
//!   with their weights. Bulk data lives in bufferViews; the rest is JSON.
//!   This layer alone rebuilds the scene, exactly: positions are the `f32`
//!   values stored (production notes §2 item 8), written byte for byte.
//!
//! The viewer layer's positions are the model layer's bufferView, read
//! through an accessor, so they are stored once.
//!
//! **Schema.** `schema` starts at 1 and is raised as the format grows. A
//! file with a newer schema is read as far as it can be and flagged
//! ([`NativeOpened::newer`]), so the app warns before saving over it;
//! unknown fields are ignored.
//!
//! **Schema 1** (extension root):
//!
//! ```text
//! { "schema": 1, "generator": "SculptWerks 0.0.1", "active": 0 | null,
//!   "objects": [ { "name", "visible", "locked",
//!                  "positions": bufferView (f32 × 3 per point, mm, Z up),
//!                  "face_start": bufferView (u32, one more than faces),
//!                  "face_index": bufferView (u32 per corner),
//!                  "groups": [ { "name", "weights": bufferView
//!                                (f32 per point, -1 where not in) } ] } ] }
//! ```
//!
//! **Schema 2** (0.0.15) adds, to an object in the volume tier, its field
//! (production notes §4.11, volume bricks in buffers declared in the
//! extension; `werks_mesh::field`):
//!
//! ```text
//!   "volume": { "voxel": mm, "origin": [x, y, z], "base": [i, j, k],
//!               "dims": [nx, ny, nz],
//!               "slots": bufferView (u32 per slot: 0 outside, 1 inside,
//!                        2 + brick),
//!               "bricks": bufferView (f32 × 512 per brick, mm) }
//! ```
//!
//! A schema-1 file reads as before; a schema-1 build reading a schema-2
//! file opens its surfaces and flags it newer.
//!
//! **Schema 3** (0.0.17) adds, to each group, its padlock (Blender's
//! `lock_weight`; glTF's `_name` attributes carry none):
//!
//! ```text
//!                  "groups": [ { "name", "weights", "locked": bool } ]
//! ```
//!
//! A group in a schema-1 or schema-2 file reads unlocked.
//!
//! **Schema 4** (0.0.27) adds, to each object, its material profile by
//! index (`"profile": k | null`), so a hidden object keeps its own. The
//! profiles themselves, the default, each shown part's profile and the
//! locks go in the suite's `SUITE_shared` extension (`suite.rs`;
//! `SUITE_FORMAT.md` v1.0), read back from there. Older files open with no
//! profiles; a newer `SUITE_shared` flags the file newer.
//!
//! **Schema 5** (0.0.30) adds, to each object, its origin
//! (`"origin": [x, y, z]`, mm; SD-SW-010). Older files read with the
//! origin at (0, 0, 0).
//!
//! **Schema 6** (0.0.39, M10) adds, to each object, its modifier stack
//! (`werks_mesh::modifier`), first applied first, each modifier its name,
//! toggles, limit and values, its kind named in `"kind"`:
//!
//! ```text
//!   "modifiers": [ { "name", "canvas", "export", "cage",
//!                    "limit": { "by": "None" | "Group", "name" | "Mask" },
//!                    "invert",
//!                    "values": { "kind": "Mirror" | "Array" | …, … } } ]
//! ```
//!
//! A Corrective Smooth bound to a rest shape keeps its points in a
//! bufferView (`"values": { …, "bound_points": bufferView }`, f32 × 3 per
//! point, mm). A Surface Deform bound to its target (0.0.41) keeps its
//! binding the same way: `"binding": { "triangle": bufferView (u32 per
//! point), "shares": bufferView (f32 × 3), "offset": bufferView (f32 × 3,
//! mm), "target_points", "target_triangles" }`, still schema 6. A modifier whose kind this build does not know is left out
//! on open, the rest of the stack kept. Older files open with no stacks.
//! The viewer layer holds each object's own mesh, before its stack.
//!
//! **Schema 7** (0.0.43) adds, to an object with them, its sharp edges
//! (`"sharp": bufferView`, u32 × 2 per edge, its points) and its custom
//! normals (`"normals": bufferView`, f32 × 3 per face corner in the order
//! of `face_index`, NaN for a corner with none). Older files read with
//! neither.
//!
//! **Schema 8** (0.0.63) adds, to an object with them, its sculpt layers
//! (`"layers": { "active", "list": [{ "name", "strength", "muted",
//! "deltas": bufferView (f32 × 3 per point, object space, mm, in the written
//! point order) }] }`, M08 stage 3) and its subdivision detail (`"detail":
//! { "current", "cage_positions": bufferView (f32 × 3), "cage_face_start":
//! bufferView (u32), "cage_face_index": bufferView (u32), "levels":
//! [bufferView, …] }`, one `levels` entry per finer level, f64 × 3
//! tangent-space displacement per point; the loader re-subdivides the cage to
//! rebuild the level meshes — M08 stages 1–2). Older files read with neither.
//!
//! **Schema 9** (0.0.65, M08 detail-tier layers) adds `"level"` to each
//! sculpt layer: the detail level it is anchored to, its `deltas` in that
//! level's point count (which can differ from the written, shown mesh's).
//! A schema-8 layer has no `"level"` and reads as level 0 (surface tier),
//! its deltas unchanged.
//!
//! **Size.** GLB's length fields are 32-bit, so a file stops at 4 GB
//! ([`FileError::TooLarge`]); [`near_limit`] says when a written file is
//! within a tenth of it, for the warning.
//!
//! **Owner.** The `asset.generator` names SculptWerks, so a file is known
//! as SculptWerks' and not re-saved by accident elsewhere; the owner check
//! is `owner.rs`.

use serde_json::{Value, json};
use werks_mesh::detail::DetailStack;
use werks_mesh::layers::{LayerStack, SculptLayer};
use werks_mesh::raw::{NOT_IN, RawMesh};
use werks_mesh::scene::{Scene, SceneObject};

use crate::FileError;
use crate::gltf::{MAGIC, damaged, load_buffers, pack_glb, split_glb, u32_at};
use crate::suite;

/// The model layer's extension name.
pub const EXTENSION: &str = "SCULPTWERKS_model";
/// An object's origin as written (schema 5), else (0, 0, 0).
fn read_origin(v: &Value) -> [f64; 3] {
    let mut out = [0.0; 3];
    if let Some(a) = v.as_array().filter(|a| a.len() == 3) {
        for k in 0..3 {
            out[k] = a[k].as_f64().filter(|x| x.is_finite()).unwrap_or(0.0);
        }
    }
    out
}

/// The schema this build writes.
pub const SCHEMA: u64 = 9;
/// GLB's size limit: its length fields are 32-bit.
pub const LIMIT: u64 = u32::MAX as u64;

/// The generator written in `asset.generator` and the extension.
pub fn generator() -> String {
    format!("SculptWerks {}", env!("CARGO_PKG_VERSION"))
}

/// Whether a file of `bytes` is within a tenth of GLB's 4 GB limit.
pub fn near_limit(bytes: u64) -> bool {
    bytes >= LIMIT / 10 * 9
}

/// A native file read back.
#[derive(Debug)]
pub struct NativeOpened {
    /// The scene it holds.
    pub scene: Scene,
    /// The file's schema is newer than this build's: what was not known
    /// was skipped, and saving over it would lose it.
    pub newer: bool,
}

/// The binary chunk being built: bufferViews appended, each on a four-byte
/// boundary.
#[derive(Default)]
struct Bin {
    data: Vec<u8>,
    views: Vec<Value>,
}

impl Bin {
    /// Appends `bytes` as a new bufferView; returns its index.
    fn view(&mut self, bytes: &[u8], target: Option<u64>) -> usize {
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let mut v =
            json!({ "buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len() });
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        self.data.extend_from_slice(bytes);
        self.views.push(v);
        self.views.len() - 1
    }
}

fn f32s(values: impl Iterator<Item = f32>) -> Vec<u8> {
    values.flat_map(f32::to_le_bytes).collect()
}

fn u32s(values: impl Iterator<Item = u32>) -> Vec<u8> {
    values.flat_map(u32::to_le_bytes).collect()
}

fn f64s(values: impl Iterator<Item = f64>) -> Vec<u8> {
    values.flat_map(f64::to_le_bytes).collect()
}

/// `scene` as a native `.glb` file.
pub fn write_native(scene: &Scene) -> Result<Vec<u8>, FileError> {
    let mut bin = Bin::default();
    let mut accessors: Vec<Value> = Vec::new();
    let mut meshes: Vec<Value> = Vec::new();
    let mut nodes: Vec<Value> = vec![json!({
        "name": "SculptWerks",
        // Z up in millimetres → Y up in metres: −90° about X, then 0.001.
        "rotation": [-std::f64::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2],
        "scale": [0.001, 0.001, 0.001],
    })];
    let mut children = Vec::new();
    let mut objects = Vec::new();
    for object in &scene.objects {
        // Schema 8: an object carrying sculpt layers or detail keeps its exact
        // point order (no compaction), so its per-point layer deltas and its
        // detail stack stay aligned with the stored positions on reload.
        let keep_order = object.layers.is_some() || object.detail.is_some();
        let mesh = if keep_order {
            object.mesh.clone()
        } else {
            object.mesh.compacted()
        };
        let n = mesh.vertex_count();
        let positions = bin.view(
            &f32s(mesh.positions().iter().flatten().copied()),
            Some(34962),
        );
        let starts = u32s((0..=mesh.face_count()).map(|f| {
            if f == mesh.face_count() {
                mesh.corner_count() as u32
            } else {
                mesh.face_offset(f) as u32
            }
        }));
        let face_start = bin.view(&starts, None);
        let corners = (0..mesh.face_count()).flat_map(|f| mesh.face(f).iter().copied());
        let face_index = bin.view(&u32s(corners), None);
        let mut groups = Vec::new();
        for g in mesh.vertex_groups() {
            let weights = bin.view(&f32s(g.weights.iter().copied()), None);
            groups.push(json!({ "name": g.name, "weights": weights, "locked": g.locked }));
        }
        let mut entry = json!({
            "name": mesh.name,
            "visible": object.visible,
            "locked": object.locked,
            "profile": object.profile,
            "origin": object.origin,
            "positions": positions,
            "face_start": face_start,
            "face_index": face_index,
            "groups": groups,
        });
        // Schema 7: sharp edges and custom normals (0.0.43).
        if !mesh.sharp_edges().is_empty() {
            let mut edges: Vec<[u32; 2]> = mesh.sharp_edges().iter().copied().collect();
            edges.sort_unstable();
            entry["sharp"] = json!(bin.view(&u32s(edges.into_iter().flatten()), None));
        }
        if mesh.has_custom_normals() {
            let mut normals = Vec::with_capacity(mesh.corner_count());
            for f in 0..mesh.face_count() {
                for k in 0..mesh.face(f).len() {
                    normals.push(mesh.custom_normal(f, k).unwrap_or([f32::NAN; 3]));
                }
            }
            entry["normals"] = json!(bin.view(&f32s(normals.into_iter().flatten()), None));
        }
        if !object.modifiers.is_empty() {
            let mut stack = Vec::new();
            for m in &object.modifiers {
                let mut v = serde_json::to_value(m).map_err(|e| damaged(e.to_string()))?;
                if let werks_mesh::modifier::Values::CorrectiveSmooth(c) = &m.values
                    && !c.bound.is_empty()
                {
                    let points = bin.view(&f32s(c.bound.iter().flatten().copied()), None);
                    v["values"]["bound_points"] = json!(points);
                }
                if let werks_mesh::modifier::Values::SurfaceDeform(d) = &m.values
                    && !d.binding.is_empty()
                {
                    let b = &d.binding;
                    let triangle = bin.view(&u32s(b.triangle.iter().copied()), None);
                    let shares = bin.view(&f32s(b.shares.iter().flatten().copied()), None);
                    let offset = bin.view(&f32s(b.offset.iter().flatten().copied()), None);
                    v["values"]["binding"] = json!({
                        "triangle": triangle,
                        "shares": shares,
                        "offset": offset,
                        "target_points": b.target_points,
                        "target_triangles": b.target_triangles,
                    });
                }
                stack.push(v);
            }
            entry["modifiers"] = json!(stack);
        }
        if let Some(f) = &object.volume {
            let slots = bin.view(&u32s(f.slots.iter().copied()), None);
            let bricks = bin.view(&f32s(f.bricks.iter().flatten().copied()), None);
            entry["volume"] = json!({
                "voxel": f.voxel,
                "origin": f.origin,
                "base": f.base,
                "dims": f.dims,
                "slots": slots,
                "bricks": bricks,
            });
        }
        // Schema 9: sculpt layers (M08 stage 3, detail-tier from 0.0.65). An
        // object with layers is not compacted (above), so deltas go in raw
        // point order to match. A layer's deltas are in its anchor `level`'s
        // point count, which can differ from the written (shown) mesh's.
        if let Some(stack) = &object.layers
            && !stack.is_empty()
        {
            let mut list = Vec::new();
            for layer in stack.layers() {
                let count = layer.points();
                let deltas = bin.view(&f32s((0..count).flat_map(|v| layer.delta(v))), None);
                list.push(json!({
                    "name": layer.name,
                    "strength": layer.strength,
                    "muted": layer.muted,
                    "level": layer.level(),
                    "deltas": deltas,
                }));
            }
            entry["layers"] = json!({ "active": stack.active(), "list": list });
        }
        // Schema 8: subdivision detail (M08 stages 1–2). The cage and each
        // finer level's displacement go in raw order; the loader re-subdivides
        // the cage to rebuild the level meshes.
        if let Some(detail) = &object.detail
            && detail.top() > 0
        {
            let cage = detail.cage();
            let cage_positions = bin.view(&f32s(cage.positions().iter().flatten().copied()), None);
            let cage_starts = u32s((0..=cage.face_count()).map(|f| {
                if f == cage.face_count() {
                    cage.corner_count() as u32
                } else {
                    cage.face_offset(f) as u32
                }
            }));
            let cage_face_start = bin.view(&cage_starts, None);
            let cage_corners = (0..cage.face_count()).flat_map(|f| cage.face(f).iter().copied());
            let cage_face_index = bin.view(&u32s(cage_corners), None);
            let levels: Vec<usize> = detail
                .displacements()
                .iter()
                .skip(1)
                .map(|d| bin.view(&f64s(d.iter().flatten().copied()), None))
                .collect();
            entry["detail"] = json!({
                "current": detail.current(),
                "cage_positions": cage_positions,
                "cage_face_start": cage_face_start,
                "cage_face_index": cage_face_index,
                "levels": levels,
            });
        }
        objects.push(entry);
        if !object.visible || mesh.face_count() == 0 {
            continue;
        }
        let (lo, hi) = mesh.bounds().unwrap_or(([0.0; 3], [0.0; 3]));
        let tris = mesh.triangles();
        let indices = bin.view(&u32s(tris.iter().copied()), Some(34963));
        accessors.push(json!({ "bufferView": positions, "componentType": 5126, "count": n, "type": "VEC3", "min": lo, "max": hi }));
        let mut attributes = json!({ "POSITION": accessors.len() - 1 });
        accessors.push(json!({ "bufferView": indices, "componentType": 5125, "count": tris.len(), "type": "SCALAR" }));
        let index_accessor = accessors.len() - 1;
        for g in mesh.vertex_groups() {
            let shown = f32s((0..n).map(|p| g.weight(p).unwrap_or(0.0)));
            let view = bin.view(&shown, Some(34962));
            accessors.push(
                json!({ "bufferView": view, "componentType": 5126, "count": n, "type": "SCALAR" }),
            );
            attributes[format!("_{}", g.name)] = json!(accessors.len() - 1);
        }
        let mut m = json!({
            "name": mesh.name,
            "primitives": [{ "attributes": attributes, "indices": index_accessor, "mode": 4 }],
        });
        if let Some(locks) = suite::mesh(&mesh) {
            m["extensions"] = json!({ suite::SUITE: locks });
        }
        meshes.push(m);
        let mut node = json!({ "name": mesh.name, "mesh": meshes.len() - 1 });
        if let Some(own) = suite::node(object.profile) {
            node["extensions"] = json!({ suite::SUITE: own });
        }
        nodes.push(node);
        children.push(nodes.len() - 1);
    }
    if !children.is_empty() {
        nodes[0]["children"] = json!(children);
    }
    let mut doc = json!({
        "asset": { "version": "2.0", "generator": generator() },
        "extensionsUsed": [EXTENSION],
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": nodes,
        "extensions": { EXTENSION: {
            "schema": SCHEMA,
            "generator": generator(),
            "active": scene.active,
            "objects": objects,
        } },
    });
    if suite::needed(scene) {
        doc["extensions"][suite::SUITE] = suite::root(scene);
        doc["extensionsUsed"] = json!([EXTENSION, suite::SUITE]);
    }
    if !meshes.is_empty() {
        doc["meshes"] = json!(meshes);
        doc["accessors"] = json!(accessors);
    }
    if !bin.data.is_empty() {
        doc["bufferViews"] = json!(bin.views);
        doc["buffers"] = json!([{ "byteLength": bin.data.len() }]);
    }
    let text = serde_json::to_string(&doc).map_err(|e| damaged(e.to_string()))?;
    pack_glb(text, bin.data)
}

/// Reads a native `.glb` file's `bytes`. Fails if it has no
/// `SCULPTWERKS_model` extension (`owner.rs` sorts files first).
pub fn read_native(bytes: &[u8]) -> Result<NativeOpened, FileError> {
    if bytes.len() < 12 || u32_at(bytes, 0) != MAGIC {
        return Err(damaged("not a GLB file"));
    }
    let (json_bytes, glb_bin) = split_glb(bytes)?;
    let doc: Value = serde_json::from_slice(json_bytes)
        .map_err(|e| damaged(format!("unreadable JSON ({e})")))?;
    let model = &doc["extensions"][EXTENSION];
    if !model.is_object() {
        return Err(damaged("not a SculptWerks file"));
    }
    let buffers = load_buffers(&doc, std::path::Path::new("."), glb_bin)?;
    let schema = model["schema"].as_u64().unwrap_or(1);
    let shared = suite::read(&doc);
    let mut scene = Scene {
        profiles: shared.profiles.clone(),
        default_profile: shared.default_profile,
        ..Scene::default()
    };
    for (i, o) in model["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let name = o["name"].as_str().unwrap_or("Object");
        let mut mesh = RawMesh::new(name);
        let positions = view(&doc, &buffers, &o["positions"])?;
        for p in positions.as_chunks::<12>().0 {
            let c = |k: usize| f32::from_le_bytes([p[k], p[k + 1], p[k + 2], p[k + 3]]);
            mesh.add_vertex([c(0), c(4), c(8)]);
        }
        let starts = read_u32s(view(&doc, &buffers, &o["face_start"])?);
        let corners = read_u32s(view(&doc, &buffers, &o["face_index"])?);
        for w in starts.windows(2) {
            let face = corners
                .get(w[0] as usize..w[1] as usize)
                .ok_or_else(|| damaged(format!("object {i}'s faces run past their corners")))?;
            if !mesh.add_face(face) {
                return Err(damaged(format!("object {i} has a face it cannot hold")));
            }
        }
        let points = mesh.vertex_count();
        // Schema 7: sharp edges and custom normals.
        if let Some(v) = o.get("sharp")
            && let Ok(bytes) = view(&doc, &buffers, v)
        {
            for e in read_u32s(bytes).as_chunks::<2>().0 {
                if (e[0] as usize) < points && (e[1] as usize) < points {
                    mesh.set_sharp(e[0], e[1], true);
                }
            }
        }
        if let Some(v) = o.get("normals")
            && let Ok(bytes) = view(&doc, &buffers, v)
        {
            let all: Vec<[f32; 3]> = bytes
                .as_chunks::<12>()
                .0
                .iter()
                .map(|p| {
                    let f = |k: usize| f32::from_le_bytes([p[k], p[k + 1], p[k + 2], p[k + 3]]);
                    [f(0), f(4), f(8)]
                })
                .collect();
            if all.len() == mesh.corner_count() {
                let mut c = 0;
                for f in 0..mesh.face_count() {
                    for k in 0..mesh.face(f).len() {
                        let n = all[c];
                        c += 1;
                        if !n[0].is_nan() {
                            mesh.set_custom_normal(f, k, Some(n));
                        }
                    }
                }
            }
        }
        for g in o["groups"].as_array().into_iter().flatten() {
            let weights = view(&doc, &buffers, &g["weights"])?;
            let name = g["name"].as_str().unwrap_or("Group").to_owned();
            let at = mesh.insert_vertex_group(usize::MAX, name);
            // Schema 3: the padlock; older files read unlocked.
            mesh.set_vertex_group_locked(at, g["locked"].as_bool().unwrap_or(false));
            for (p, w) in weights.as_chunks::<4>().0.iter().take(points).enumerate() {
                let w = f32::from_le_bytes(*w);
                mesh.set_weight(at, p, (w != NOT_IN && w >= 0.0).then_some(w));
            }
        }
        let volume = match o.get("volume") {
            Some(v) if v.is_object() => Some(Box::new(read_field(&doc, &buffers, v, i)?)),
            _ => None,
        };
        scene.objects.push(SceneObject {
            mesh,
            visible: o["visible"].as_bool().unwrap_or(true),
            locked: o["locked"].as_bool().unwrap_or(false),
            volume,
            // Schema 4: its own profile; older files have none.
            profile: o["profile"]
                .as_u64()
                .map(|k| k as usize)
                .filter(|&k| k < shared.profiles.len()),
            // Schema 5: its origin; older files at the world origin.
            origin: read_origin(&o["origin"]),
            // Schema 6: its modifier stack; older files have none.
            modifiers: read_modifiers(&doc, &buffers, &o["modifiers"]),
            // Schema 8: subdivision detail (dormant — the shell re-subdivides
            // to rebuild the level meshes) and sculpt layers (M08 stage 4).
            detail: read_detail(&doc, &buffers, &o["detail"]),
            layers: read_layers(&doc, &buffers, &o["layers"]),
        });
    }
    scene.active = model["active"]
        .as_u64()
        .map(|a| a as usize)
        .filter(|&a| a < scene.objects.len());
    scene.settle_active();
    Ok(NativeOpened {
        scene,
        newer: schema > SCHEMA || shared.newer,
    })
}

/// Object `i`'s field from its `volume` entry `v`.
/// An object's modifier stack as written (schema 6): each modifier this
/// build knows, in order; the rest left out.
fn read_modifiers(
    doc: &Value,
    buffers: &[Vec<u8>],
    stack: &Value,
) -> Vec<werks_mesh::modifier::Modifier> {
    let mut out = Vec::new();
    for v in stack.as_array().into_iter().flatten() {
        let Ok(mut m) = serde_json::from_value::<werks_mesh::modifier::Modifier>(v.clone()) else {
            continue;
        };
        if let werks_mesh::modifier::Values::CorrectiveSmooth(c) = &mut m.values
            && let Some(points) = v["values"].get("bound_points")
            && let Ok(bytes) = view(doc, buffers, points)
        {
            c.bound = bytes
                .as_chunks::<12>()
                .0
                .iter()
                .map(|p| {
                    let f = |k: usize| f32::from_le_bytes([p[k], p[k + 1], p[k + 2], p[k + 3]]);
                    [f(0), f(4), f(8)]
                })
                .collect();
        }
        if let werks_mesh::modifier::Values::SurfaceDeform(d) = &mut m.values
            && let Some(b) = v["values"].get("binding")
        {
            let threes = |key: &str| -> Vec<[f32; 3]> {
                view(doc, buffers, &b[key]).map_or_else(
                    |_| Vec::new(),
                    |bytes| {
                        bytes
                            .as_chunks::<12>()
                            .0
                            .iter()
                            .map(|p| {
                                let f = |k: usize| {
                                    f32::from_le_bytes([p[k], p[k + 1], p[k + 2], p[k + 3]])
                                };
                                [f(0), f(4), f(8)]
                            })
                            .collect()
                    },
                )
            };
            let triangle =
                view(doc, buffers, &b["triangle"]).map_or_else(|_| Vec::new(), read_u32s);
            let shares = threes("shares");
            let offset = threes("offset");
            if triangle.len() == shares.len() && shares.len() == offset.len() {
                d.binding = werks_mesh::modifier::Binding {
                    triangle,
                    shares,
                    offset,
                    target_points: b["target_points"].as_u64().unwrap_or(0) as u32,
                    target_triangles: b["target_triangles"].as_u64().unwrap_or(0) as u32,
                };
            }
        }
        out.push(m);
    }
    out
}

fn read_field(
    doc: &Value,
    buffers: &[Vec<u8>],
    v: &Value,
    i: usize,
) -> Result<werks_mesh::field::Field, FileError> {
    use werks_mesh::field::{BRICK_SAMPLES, FIRST_BRICK, Field};
    let bad = |what: &str| damaged(format!("object {i}'s volume has {what}"));
    let three_f = |key: &str| -> Result<[f64; 3], FileError> {
        let a = v[key].as_array().ok_or_else(|| bad(&format!("no {key}")))?;
        let x = |k: usize| a.get(k).and_then(Value::as_f64).ok_or_else(|| bad(key));
        Ok([x(0)?, x(1)?, x(2)?])
    };
    let origin = three_f("origin")?;
    let base = three_f("base")?.map(|x| x as i64);
    let dims = three_f("dims")?.map(|x| x as usize);
    let voxel = v["voxel"]
        .as_f64()
        .filter(|&x| x > 0.0)
        .ok_or_else(|| bad("no voxel size"))?;
    let slots = read_u32s(view(doc, buffers, &v["slots"])?);
    let values = view(doc, buffers, &v["bricks"])?;
    let bricks: Vec<[f32; BRICK_SAMPLES]> = values
        .as_chunks::<{ BRICK_SAMPLES * 4 }>()
        .0
        .iter()
        .map(|b| {
            let mut out = [0.0f32; BRICK_SAMPLES];
            for (k, c) in b.as_chunks::<4>().0.iter().enumerate() {
                out[k] = f32::from_le_bytes(*c);
            }
            out
        })
        .collect();
    if slots.len() != dims[0] * dims[1] * dims[2]
        || slots
            .iter()
            .any(|&c| c >= FIRST_BRICK && (c - FIRST_BRICK) as usize >= bricks.len())
    {
        return Err(bad("slots that do not fit"));
    }
    Ok(Field {
        voxel,
        origin,
        base,
        dims,
        slots,
        bricks,
    })
}

/// The bytes of the bufferView whose index is `index`.
fn view<'a>(doc: &Value, buffers: &'a [Vec<u8>], index: &Value) -> Result<&'a [u8], FileError> {
    let i = index
        .as_u64()
        .ok_or_else(|| damaged("the model names no buffer view"))?;
    let v = &doc["bufferViews"][i as usize];
    let buffer = buffers
        .get(v["buffer"].as_u64().unwrap_or(0) as usize)
        .ok_or_else(|| damaged("a buffer view names no buffer"))?;
    let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = v["byteLength"]
        .as_u64()
        .ok_or_else(|| damaged("a buffer view has no length"))? as usize;
    buffer
        .get(start..start + len)
        .ok_or_else(|| damaged("a buffer view runs past its buffer"))
}

fn read_u32s(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect()
}

/// f32 × 3 points from a bufferView's bytes.
fn read_vec3_f32(bytes: &[u8]) -> Vec<[f32; 3]> {
    bytes
        .as_chunks::<12>()
        .0
        .iter()
        .map(|p| {
            let f = |k: usize| f32::from_le_bytes([p[k], p[k + 1], p[k + 2], p[k + 3]]);
            [f(0), f(4), f(8)]
        })
        .collect()
}

/// An object's sculpt layers as written; `None` when absent. Each layer's
/// `deltas` are in its anchor `level`'s point count (schema 8 wrote no level
/// and only surface-tier layers, which read as level 0). Nothing is left
/// recording (M08 stage 4).
fn read_layers(doc: &Value, buffers: &[Vec<u8>], v: &Value) -> Option<LayerStack> {
    let list = v.get("list")?.as_array()?;
    if list.is_empty() {
        return None;
    }
    let mut layers = Vec::new();
    for l in list {
        let deltas = read_vec3_f32(view(doc, buffers, &l["deltas"]).ok()?);
        let name = l["name"].as_str().unwrap_or("Layer").to_owned();
        let strength = l["strength"].as_f64().unwrap_or(1.0) as f32;
        let muted = l["muted"].as_bool().unwrap_or(false);
        let level = l["level"].as_u64().unwrap_or(0) as usize;
        layers.push(SculptLayer::from_parts(
            name, deltas, strength, muted, level,
        ));
    }
    let active = v["active"].as_u64().unwrap_or(0) as usize;
    Some(LayerStack::from_parts(layers, active))
}

/// An object's subdivision detail as written (schema 8); `None` when absent or
/// unreadable. The stack comes back dormant — its finer level meshes are
/// placeholders until the loader re-subdivides the cage (`DetailStack::hydrate`).
fn read_detail(doc: &Value, buffers: &[Vec<u8>], v: &Value) -> Option<DetailStack> {
    if !v.is_object() {
        return None;
    }
    let mut cage = RawMesh::new("Cage");
    for p in read_vec3_f32(view(doc, buffers, v.get("cage_positions")?).ok()?) {
        cage.add_vertex(p);
    }
    let points = cage.vertex_count();
    let starts = read_u32s(view(doc, buffers, v.get("cage_face_start")?).ok()?);
    let corners = read_u32s(view(doc, buffers, v.get("cage_face_index")?).ok()?);
    for w in starts.windows(2) {
        let face = corners.get(w[0] as usize..w[1] as usize)?;
        if face.iter().any(|&c| c as usize >= points) || !cage.add_face(face) {
            return None;
        }
    }
    // `disp[0]` is the cage's, unused; each stored level follows it.
    let mut disp: Vec<Vec<[f64; 3]>> = vec![Vec::new()];
    for lv in v.get("levels")?.as_array()? {
        let bytes = view(doc, buffers, lv).ok()?;
        disp.push(
            bytes
                .as_chunks::<24>()
                .0
                .iter()
                .map(|p| {
                    let f = |k: usize| {
                        f64::from_le_bytes([
                            p[k],
                            p[k + 1],
                            p[k + 2],
                            p[k + 3],
                            p[k + 4],
                            p[k + 5],
                            p[k + 6],
                            p[k + 7],
                        ])
                    };
                    [f(0), f(8), f(16)]
                })
                .collect(),
        );
    }
    let current = v["current"].as_u64().unwrap_or(0) as usize;
    Some(DetailStack::from_parts(cage, disp, current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::test_meshes::{quad_box, wavy_surface};

    fn sample() -> Scene {
        let mut s = Scene::default();
        let mut a = quad_box(20.0);
        a.name = "Base".into();
        let g = a.insert_vertex_group(0, "rim".into());
        a.set_weight(g, 2, Some(0.0));
        a.set_weight(g, 5, Some(0.75));
        s.add(a);
        let mut b = wavy_surface(200);
        b.name = "Sheet".into();
        s.add(b);
        let mut c = quad_box(3.0);
        c.name = "Hidden".into();
        s.add(c);
        s.set_visible(2, false);
        s.set_locked(1, true);
        s.activate(0);
        s
    }

    #[test]
    fn profiles_and_locks_reopen_and_are_shared() {
        let mut s = sample();
        let k = s.add_profile("Zirconia");
        s.profiles[k].max_wall_mm = Some(4.0);
        s.profiles[k].min_wall_mm = Some(0.8);
        s.add_profile("Unused");
        s.objects[0].profile = Some(k);
        s.default_profile = Some(1);
        let g = s.objects[0]
            .mesh
            .insert_vertex_group(usize::MAX, "Rim".into());
        s.objects[0].mesh.set_vertex_group_locked(g, true);
        let bytes = write_native(&s).unwrap();
        let back = read_native(&bytes).unwrap();
        assert!(!back.newer);
        assert_eq!(back.scene.profiles, s.profiles);
        assert_eq!(back.scene.default_profile, Some(1));
        assert_eq!(back.scene.objects[0].profile, Some(k));
        // The shared extension, as SUITE_FORMAT.md v1.0 sets it out.
        let (json, _) = split_glb(&bytes).unwrap();
        let doc: Value = serde_json::from_slice(json).unwrap();
        assert_eq!(doc["extensionsUsed"], json!([EXTENSION, "SUITE_shared"]));
        assert!(doc.get("extensionsRequired").is_none());
        assert_eq!(doc["extensions"]["SUITE_shared"]["version"], 1);
        assert_eq!(
            doc["extensions"]["SUITE_shared"]["profiles"][1]["name"],
            "Unused"
        );
        assert!(doc["extensions"]["SUITE_shared"]["profiles"][1]["max_wall_mm"].is_null());
        assert_eq!(doc["nodes"][1]["extensions"]["SUITE_shared"]["profile"], k);
        assert_eq!(
            doc["meshes"][0]["extensions"]["SUITE_shared"]["locked_groups"],
            json!(["Rim"])
        );
        // A file with no profiles and no locks carries no shared extension.
        let plain = write_native(&sample()).unwrap();
        let (json, _) = split_glb(&plain).unwrap();
        let doc: Value = serde_json::from_slice(json).unwrap();
        assert!(doc["extensions"].get("SUITE_shared").is_none());
    }

    #[test]
    fn sculpt_layers_reopen_and_still_remove_exactly() {
        // Schema 8 (M08 stage 4). Build a layer from a stroke, half strength.
        let base = quad_box(20.0);
        let mut mesh = base.clone();
        let mut stack = LayerStack::new();
        stack.add_layer("bump", &mesh, 0);
        mesh.set_position(0, [1.0, 2.0, 3.0]); // a stroke
        stack.set_recording(None, &mesh); // freeze the delta
        stack.set_strength(0, 0.5, &mut mesh);
        let mut s = Scene::default();
        s.add(base.clone());
        s.objects[0].layers = Some(stack);
        s.objects[0].mesh = mesh.clone(); // the object shows the composed mesh

        let back = read_native(&write_native(&s).unwrap()).unwrap();
        assert!(!back.newer);
        let reloaded = back.scene.objects[0].layers.as_ref().expect("layers kept");
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded.active(), 0);
        let layer = &reloaded.layers()[0];
        assert_eq!(layer.name, "bump");
        assert!((layer.strength - 0.5).abs() < 1e-6 && !layer.muted);
        // The reloaded mesh is the composed (half-strength) mesh: point 0 sits
        // halfway between the base and the stroke ([1, 2, 3]).
        let mut shown = back.scene.objects[0].mesh.clone();
        let stroke = [1.0_f32, 2.0, 3.0];
        let got0 = shown.positions()[0];
        for ((&got, &b), &st) in got0.iter().zip(&base.positions()[0]).zip(&stroke) {
            assert!((got - 0.5 * (b + st)).abs() < 1e-4);
        }
        // Strength 0 after reload takes it back to the base.
        let mut reloaded = reloaded.clone();
        reloaded.set_strength(0, 0.0, &mut shown);
        for (p, &b) in base.positions().iter().enumerate() {
            for (&got, &bk) in shown.positions()[p].iter().zip(&b) {
                assert!((got - bk).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn sculpt_layer_level_survives_a_reopen() {
        // Schema 9 (M08 detail-tier). A layer's anchor level round-trips; a
        // schema-8 file (no level) would read as level 0 (surface tier).
        let base = quad_box(20.0);
        let mut mesh = base.clone();
        let mut stack = LayerStack::new();
        stack.add_layer("deep", &mesh, 2); // anchored at detail level 2
        let p0 = base.positions()[0];
        mesh.set_position(0, [p0[0] + 2.0, p0[1], p0[2]]); // a +2 stroke on x
        stack.set_recording(None, &mesh); // freeze the delta
        let mut s = Scene::default();
        s.add(base.clone());
        s.objects[0].layers = Some(stack);
        s.objects[0].mesh = mesh;

        let back = read_native(&write_native(&s).unwrap()).unwrap();
        assert!(!back.newer);
        let reloaded = back.scene.objects[0].layers.as_ref().expect("layers kept");
        assert_eq!(reloaded.layers()[0].level(), 2);
        assert_eq!(reloaded.layers()[0].delta(0), [2.0, 0.0, 0.0]);
    }

    #[test]
    fn subdivision_detail_reopens_dormant() {
        // Schema 8 (M08 stage 4). A level stack with a captured edit survives;
        // it comes back dormant (the shell hydrates it), so we check its parts.
        let cage = quad_box(20.0);
        let mut detail = DetailStack::new(cage.clone());
        detail.push(cage.clone()); // level 1 (identity stand-in for subdivision)
        let mut edited = cage.clone();
        edited.set_position(0, [4.0, 5.0, 6.0]);
        detail.capture_shown(&edited, |m| m.clone());
        let mut s = Scene::default();
        s.add(edited.clone());
        s.objects[0].detail = Some(detail.clone());

        let back = read_native(&write_native(&s).unwrap()).unwrap();
        let reloaded = back.scene.objects[0].detail.as_ref().expect("detail kept");
        assert_eq!((reloaded.current(), reloaded.top()), (1, 1));
        assert_eq!(reloaded.cage().positions(), cage.positions());
        assert_eq!(reloaded.displacements(), detail.displacements());
    }

    #[test]
    fn an_object_without_layers_or_detail_reads_none() {
        let back = read_native(&write_native(&sample()).unwrap()).unwrap();
        for o in &back.scene.objects {
            assert!(o.layers.is_none() && o.detail.is_none());
        }
    }

    #[test]
    fn an_empty_scene_saves_and_reopens() {
        let bytes = write_native(&Scene::default()).unwrap();
        let back = read_native(&bytes).unwrap();
        assert_eq!(back.scene, Scene::default());
        assert!(!back.newer);
    }

    #[test]
    fn a_scene_reopens_exactly() {
        let s = sample();
        let back = read_native(&write_native(&s).unwrap()).unwrap();
        assert_eq!(back.scene.objects.len(), 3);
        for (a, b) in s.objects.iter().zip(&back.scene.objects) {
            assert_eq!((a.visible, a.locked), (b.visible, b.locked));
            let (a, b) = (a.mesh.compacted(), &b.mesh);
            assert_eq!(a.name, b.name);
            assert_eq!(a.positions(), b.positions(), "bit for bit");
            assert_eq!(a.face_count(), b.face_count());
            for f in 0..a.face_count() {
                assert_eq!(a.face(f), b.face(f));
            }
            assert_eq!(a.vertex_groups(), b.vertex_groups());
        }
        assert_eq!(back.scene.active, Some(0));
        // A weight of 0 stays in the group; a point not in it stays out.
        let rim = &back.scene.objects[0].mesh.vertex_groups()[0];
        assert_eq!(rim.weight(2), Some(0.0));
        assert_eq!(rim.weight(3), None);
    }

    #[test]
    fn the_viewer_layer_opens_in_metres_without_hidden_objects() {
        let s = sample();
        let bytes = write_native(&s).unwrap();
        let (json, bin) = split_glb(&bytes).unwrap();
        let doc: Value = serde_json::from_slice(json).unwrap();
        assert_eq!(doc["extensionsUsed"], json!([EXTENSION]));
        assert!(doc["extensionsRequired"].is_null());
        assert_eq!(doc["meshes"].as_array().unwrap().len(), 2);
        let buffers = load_buffers(&doc, std::path::Path::new("."), bin).unwrap();
        // A plain glTF reader, node transforms and all, gets millimetres
        // back: the 20 mm box and the 200 mm sheet, not the hidden box.
        let seen = crate::gltf::build(&doc, &buffers, "v".into()).unwrap().mesh;
        let (lo, hi) = seen.bounds().unwrap();
        assert!((hi[0] - lo[0] - 200.0).abs() < 1e-3, "{lo:?} {hi:?}");
        assert!((hi[2] - 20.0).abs() < 1e-3, "{hi:?}");
        assert_eq!(
            seen.vertex_count(),
            s.objects[0].mesh.vertex_count() + s.objects[1].mesh.vertex_count()
        );
        assert_eq!(seen.vertex_groups()[0].name, "rim");
    }

    #[test]
    fn a_volume_object_reopens_with_its_field() {
        use werks_mesh::field::{FIRST_BRICK, Field, INSIDE};
        let mut scene = sample();
        let mut brick = [0.0f32; 512];
        for (k, v) in brick.iter_mut().enumerate() {
            *v = k as f32 * 0.01 - 2.0;
        }
        scene.objects[0].volume = Some(Box::new(Field {
            voxel: 0.25,
            origin: [-1.0, 2.0, 3.5],
            base: [-1, 0, 2],
            dims: [2, 1, 1],
            slots: vec![FIRST_BRICK, INSIDE],
            bricks: vec![brick],
        }));
        let back = read_native(&write_native(&scene).unwrap()).unwrap();
        assert!(!back.newer);
        assert_eq!(back.scene.objects[0].volume, scene.objects[0].volume);
        assert_eq!(back.scene.objects[1].volume, None);
    }

    #[test]
    fn a_newer_schema_is_flagged() {
        let bytes = write_native(&sample()).unwrap();
        let (json, bin) = split_glb(&bytes).unwrap();
        let mut doc: Value = serde_json::from_slice(json).unwrap();
        doc["extensions"][EXTENSION]["schema"] = json!(SCHEMA + 1);
        doc["extensions"][EXTENSION]["unknown"] = json!("kept out");
        let again = pack_glb(doc.to_string(), bin.unwrap().to_vec()).unwrap();
        let back = read_native(&again).unwrap();
        assert!(back.newer);
        assert_eq!(back.scene.objects.len(), 3);
    }

    #[test]
    fn an_origin_reopens_and_older_files_read_it_at_zero() {
        let mut s = sample();
        s.objects[0].origin = [1.5, -2.0, 30.25];
        let bytes = write_native(&s).unwrap();
        let back = read_native(&bytes).unwrap();
        assert_eq!(back.scene.objects[0].origin, [1.5, -2.0, 30.25]);
        // The same file as schema 4 wrote it: no "origin".
        let (json, bin) = split_glb(&bytes).unwrap();
        let mut doc: Value = serde_json::from_slice(json).unwrap();
        doc["extensions"][EXTENSION]["schema"] = json!(4);
        for o in doc["extensions"][EXTENSION]["objects"]
            .as_array_mut()
            .unwrap()
        {
            o.as_object_mut().unwrap().remove("origin");
        }
        let old = pack_glb(doc.to_string(), bin.unwrap().to_vec()).unwrap();
        let back = read_native(&old).unwrap();
        assert!(!back.newer);
        assert_eq!(back.scene.objects[0].origin, [0.0; 3]);
    }

    #[test]
    fn a_group_keeps_its_lock_and_older_files_read_unlocked() {
        let mut s = sample();
        s.objects[0].mesh.set_vertex_group_locked(0, true);
        let bytes = write_native(&s).unwrap();
        let back = read_native(&bytes).unwrap();
        assert!(back.scene.objects[0].mesh.vertex_groups()[0].locked);
        // The same file as schema 2 wrote it: no "locked" on any group.
        let (json, bin) = split_glb(&bytes).unwrap();
        let mut doc: Value = serde_json::from_slice(json).unwrap();
        doc["extensions"][EXTENSION]["schema"] = json!(2);
        for o in doc["extensions"][EXTENSION]["objects"]
            .as_array_mut()
            .unwrap()
        {
            for g in o["groups"].as_array_mut().unwrap() {
                g.as_object_mut().unwrap().remove("locked");
            }
        }
        let old = pack_glb(doc.to_string(), bin.unwrap().to_vec()).unwrap();
        let back = read_native(&old).unwrap();
        assert!(!back.newer);
        let g = &back.scene.objects[0].mesh.vertex_groups()[0];
        assert!(!g.locked);
        assert_eq!(
            g.weights,
            s.objects[0].mesh.compacted().vertex_groups()[0].weights
        );
    }

    #[test]
    fn plain_glb_is_not_native() {
        let plain = crate::gltf::write_glb(&quad_box(1.0), &[]).unwrap();
        assert!(read_native(&plain).is_err());
        assert!(near_limit(LIMIT - 1));
        assert!(!near_limit(1 << 30));
    }

    #[test]
    fn a_stack_reopens_and_older_files_and_unknown_kinds_read_without() {
        use werks_mesh::modifier::{CorrectiveSmoothValues, Kind, Modifier, Rest, Values};
        let mut s = sample();
        let mut cs = Modifier::new(Kind::CorrectiveSmooth);
        cs.values = Values::CorrectiveSmooth(CorrectiveSmoothValues {
            rest: Rest::Bound,
            bound: vec![[1.0, 2.0, 3.0], [4.5, 5.5, 6.5]],
            ..CorrectiveSmoothValues::default()
        });
        s.objects[0].modifiers = vec![
            Modifier::new(Kind::Array),
            cs,
            Modifier::new(Kind::Displace),
        ];
        let bytes = write_native(&s).unwrap();
        let back = read_native(&bytes).unwrap();
        assert_eq!(back.scene.objects[0].modifiers, s.objects[0].modifiers);
        // A kind this build does not know is left out; the rest stay.
        let (json, bin) = split_glb(&bytes).unwrap();
        let mut doc: Value = serde_json::from_slice(json).unwrap();
        doc["extensions"][EXTENSION]["objects"][0]["modifiers"][0]["values"]["kind"] =
            json!("Ocean");
        let odd = pack_glb(doc.to_string(), bin.unwrap().to_vec()).unwrap();
        let back = read_native(&odd).unwrap();
        assert_eq!(back.scene.objects[0].modifiers.len(), 2);
        // Schema 5: no stacks.
        doc["extensions"][EXTENSION]["schema"] = json!(5);
        doc["extensions"][EXTENSION]["objects"][0]
            .as_object_mut()
            .unwrap()
            .remove("modifiers");
        let old = pack_glb(doc.to_string(), bin.unwrap().to_vec()).unwrap();
        let back = read_native(&old).unwrap();
        assert!(back.scene.objects[0].modifiers.is_empty());
        assert!(!back.newer);
    }

    #[test]
    fn a_surface_deform_keeps_its_binding() {
        use werks_mesh::modifier::{Binding, Kind, Modifier, SurfaceDeformValues, Values};
        let mut s = sample();
        let mut m = Modifier::new(Kind::SurfaceDeform);
        m.values = Values::SurfaceDeform(SurfaceDeformValues {
            target: "Other".into(),
            strength: 0.75,
            binding: Binding {
                triangle: vec![3, 7],
                shares: vec![[0.2, 0.3, 0.5], [1.0, 0.0, 0.0]],
                offset: vec![[0.0, 0.1, -0.25], [1.5, 0.0, 2.0]],
                target_points: 8,
                target_triangles: 12,
            },
        });
        s.objects[0].modifiers = vec![m];
        let back = read_native(&write_native(&s).unwrap()).unwrap();
        assert_eq!(back.scene.objects[0].modifiers, s.objects[0].modifiers);
    }

    #[test]
    fn sharp_edges_and_custom_normals_reopen_and_schema_6_reads_without() {
        let mut s = sample();
        s.objects[0].mesh.set_sharp(0, 1, true);
        s.objects[0]
            .mesh
            .set_custom_normal(0, 1, Some([0.0, 0.0, 1.0]));
        let bytes = write_native(&s).unwrap();
        let back = read_native(&bytes).unwrap();
        let m = &back.scene.objects[0].mesh;
        // Packed on writing, so the points may be numbered anew: the edge
        // is found by where its ends are.
        let was = &s.objects[0].mesh;
        let ends = |m: &werks_mesh::raw::RawMesh, e: [u32; 2]| {
            let mut v = [m.positions()[e[0] as usize], m.positions()[e[1] as usize]];
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v
        };
        assert_eq!(m.sharp_edges().len(), 1);
        let e = *m.sharp_edges().iter().next().unwrap();
        assert_eq!(ends(m, e), ends(was, [0, 1]));
        assert_eq!(m.custom_normal(0, 1), Some([0.0, 0.0, 1.0]));
        assert_eq!(m.custom_normal(0, 0), None);
        // As schema 6 wrote it: neither.
        let (json, bin) = split_glb(&bytes).unwrap();
        let mut doc: Value = serde_json::from_slice(json).unwrap();
        doc["extensions"][EXTENSION]["schema"] = json!(6);
        let o = doc["extensions"][EXTENSION]["objects"][0]
            .as_object_mut()
            .unwrap();
        o.remove("sharp");
        o.remove("normals");
        let old = pack_glb(doc.to_string(), bin.unwrap().to_vec()).unwrap();
        let back = read_native(&old).unwrap();
        assert!(back.scene.objects[0].mesh.sharp_edges().is_empty());
        assert!(!back.scene.objects[0].mesh.has_custom_normals());
    }
}
