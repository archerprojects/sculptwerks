//! SculptWerks — Blender .blend reading and writing | v0.0.30 | Tuesday 24 November 2026
//!
//! Blender's own file (production notes §5 item 15), so a part and its
//! vertex groups go to and from Blender in one step. A `.blend` is a list of
//! blocks, each a run of Blender's C structs, and a catalogue (DNA1) giving
//! every struct's fields; this file reads the catalogue, so field positions
//! come from the file itself. Tested against Blender 4.0.2 and a file saved
//! by Blender 2.90.
//!
//! * **Read:** an uncompressed `.blend` written by Blender 2.80 or later, with
//!   8-byte pointers, little-endian. One mesh object is read
//!   ([`mesh_objects`] lists them; SculptWerks asks which when there are
//!   several): its base mesh, before modifiers (what is applied
//!   is part of it), from the `position` point layer, `poly_offset_indices`
//!   and the `.corner_vert` corner layer, or, in a file holding the older
//!   layout (before Blender 3.5 and 3.6), the `MVert`, `MPoly` and `MLoop`
//!   arrays; the file's own data decides which, not its version number.
//!   Quads and n-gons are kept. Its vertex groups with their weights (one
//!   `MDeformVert` per point, and the names on the mesh or, in older files,
//!   on the object); its name and transform, carried so
//!   Save writes them back ([`BlendObject`]). Points are in the file's units
//!   (the unit question decides, as for OBJ); Blender is Z up, as SculptWerks.
//!   Refused, saying how: a compressed file (zstd; no decoder is carried:
//!   save again without Compress), a file from before Blender 2.80, or a
//!   header of another kind.
//! * **Written:** a whole Blender 4.0 file opening on its own scene, so
//!   File → Open in Blender shows the part, and Append takes it. SculptWerks
//!   carries a template written by Blender 4.0.2 (`assets/template.blend`:
//!   an empty start, one scene, one collection, one mesh object) and swaps
//!   the mesh in it: points, edges (worked out here), faces, corners and
//!   vertex groups, the Mesh block keeping its place so every pointer to it
//!   holds; the object takes the mesh's name and, when the mesh came from a
//!   `.blend`, its transform. Never compressed.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use werks_mesh::raw::RawMesh;

use crate::{FileError, Opened};

/// The template: a whole scene with one mesh object, written by Blender
/// 4.0.2 from its empty start (data Blender wrote; GPL, as SculptWerks).
const TEMPLATE: &[u8] = include_bytes!("../assets/template.blend");
/// Blender's `bDeformGroup.flag` bit for a group's weights locked
/// (`DNA_object_types.h`, v4.0.2: `DG_LOCK_WEIGHT = 1`).
const DG_LOCK_WEIGHT: u8 = 1;
/// zstd's magic: Blender's compressed files start with it.
const ZSTD: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
/// The first Blender whose files this file reads.
const FIRST_VERSION: u32 = 280;
/// Custom-data layer types (Blender's `eCustomDataType`).
const CD_MDEFORMVERT: i32 = 2;
const CD_PROP_INT32: i32 = 11;
const CD_PROP_INT32_2D: i32 = 46;
const CD_PROP_FLOAT3: i32 = 48;
const CD_PROP_FLOAT2: i32 = 49;
/// Blender's object type for a mesh.
const OB_MESH: i16 = 1;
/// The Object fields carried as its transform.
const TRANSFORM: &[&str] = &[
    "loc",
    "dloc",
    "size",
    "dscale",
    "rot",
    "drot",
    "quat",
    "dquat",
    "rotAxis",
    "drotAxis",
    "rotAngle",
    "drotAngle",
    "rotmode",
];

/// A Blender object's name and transform, kept from the `.blend` a mesh came
/// from so Save writes them back: each transform field's bytes, by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlendObject {
    /// The object's name.
    pub name: String,
    /// Transform fields as stored (`loc`, `rot`, `size`, …), by name.
    pub transform: Vec<(String, Vec<u8>)>,
}

impl BlendObject {
    /// This object with its origin moved by `offset` (file units, in the
    /// mesh's own space): the points are to be shifted by −`offset`, and
    /// the location gains `offset` turned through the object's rotation and
    /// scale, so the part stays where it was in Blender (SD-SW-010). Blender's object matrix (`BKE_object_to_mat4`): location
    /// `loc + dloc`; rotation the delta's times the own (`drot`, `dquat` or
    /// the delta axis-angle, as `rotmode` says: 0 quaternion, −1 axis-angle,
    /// 1–6 Euler XYZ, XZY, YXZ, YZX, ZXY, ZYX); scale `size × dscale`.
    /// Missing fields take Blender's defaults. A parent is not carried.
    pub fn with_origin(&self, offset: [f64; 3]) -> BlendObject {
        let floats = |name: &str, default: &[f64]| -> Vec<f64> {
            self.transform
                .iter()
                .find(|(n, b)| n == name && b.len() == default.len() * 4)
                .map_or_else(
                    || default.to_vec(),
                    |(_, b)| {
                        (0..default.len())
                            .map(|i| f64::from(f32_at(b, i * 4)))
                            .collect()
                    },
                )
        };
        let mode = self
            .transform
            .iter()
            .find(|(n, b)| n == "rotmode" && b.len() == 2)
            .map_or(1, |(_, b)| i16_at(b, 0));
        let turn = |rot: &str, quat: &str, axis: &str, angle: &str| match mode {
            0 => quat_matrix(&floats(quat, &[1.0, 0.0, 0.0, 0.0])),
            -1 => axis_angle_matrix(&floats(axis, &[0.0, 1.0, 0.0]), floats(angle, &[0.0])[0]),
            m => euler_matrix(&floats(rot, &[0.0; 3]), m),
        };
        let own = turn("rot", "quat", "rotAxis", "rotAngle");
        let delta = turn("drot", "dquat", "drotAxis", "drotAngle");
        let rotation = mat_mul(&delta, &own);
        let (size, dscale) = (floats("size", &[1.0; 3]), floats("dscale", &[1.0; 3]));
        let scaled = [0, 1, 2].map(|k| offset[k] * size[k] * dscale[k]);
        let moved = [0, 1, 2].map(|r| (0..3).map(|c| rotation[r][c] * scaled[c]).sum::<f64>());
        let loc = floats("loc", &[0.0; 3]);
        let bytes: Vec<u8> = (0..3)
            .flat_map(|k| ((loc[k] + moved[k]) as f32).to_le_bytes())
            .collect();
        let mut out = self.clone();
        match out.transform.iter_mut().find(|(n, _)| n == "loc") {
            Some((_, b)) => *b = bytes,
            None => out.transform.push(("loc".into(), bytes)),
        }
        out
    }
}

/// A 3 × 3 rotation, rows.
type Mat3 = [[f64; 3]; 3];

fn mat_mul(a: &Mat3, b: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

/// The turn about axis `axis` (0 X, 1 Y, 2 Z) by `angle` radians.
fn axis_turn(axis: usize, angle: f64) -> Mat3 {
    let (s, c) = angle.sin_cos();
    let mut m = [[0.0; 3]; 3];
    m[axis][axis] = 1.0;
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    m[i][i] = c;
    m[i][j] = -s;
    m[j][i] = s;
    m[j][j] = c;
    m
}

/// Blender's Euler turn (`eulO_to_mat3`): the order's first axis applied
/// first, so XYZ is Rz·Ry·Rx.
fn euler_matrix(e: &[f64], mode: i16) -> Mat3 {
    let order: [usize; 3] = match mode {
        2 => [0, 2, 1],
        3 => [1, 0, 2],
        4 => [1, 2, 0],
        5 => [2, 0, 1],
        6 => [2, 1, 0],
        _ => [0, 1, 2],
    };
    order
        .iter()
        .fold(axis_turn(0, 0.0), |m, &a| mat_mul(&axis_turn(a, e[a]), &m))
}

/// A quaternion (w, x, y, z), normalised as Blender does; none is no turn.
fn quat_matrix(q: &[f64]) -> Mat3 {
    let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if n < 1e-12 {
        return axis_turn(0, 0.0);
    }
    let [w, x, y, z] = [q[0] / n, q[1] / n, q[2] / n, q[3] / n];
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// A turn of `angle` radians about `axis` (normalised); none is no turn.
fn axis_angle_matrix(axis: &[f64], angle: f64) -> Mat3 {
    let n = axis.iter().map(|v| v * v).sum::<f64>().sqrt();
    if n < 1e-12 {
        return axis_turn(0, 0.0);
    }
    let (s, c) = (angle / 2.0).sin_cos();
    quat_matrix(&[c, s * axis[0] / n, s * axis[1] / n, s * axis[2] / n])
}

fn damaged(why: impl Into<String>) -> FileError {
    FileError::Damaged(why.into())
}

/// One field of a struct: where it sits and how long it is.
#[derive(Debug, Clone)]
struct Field {
    offset: usize,
    size: usize,
}

/// A struct of the catalogue: its size and fields by bare name (no `*` or
/// array brackets).
#[derive(Debug, Clone)]
struct Struct {
    size: usize,
    fields: HashMap<String, Field>,
}

/// A file's catalogue: each struct by name, and its index.
struct Sdna {
    structs: Vec<(String, Struct)>,
    index: HashMap<String, usize>,
}

impl Sdna {
    fn get(&self, name: &str) -> Result<&Struct, FileError> {
        self.index
            .get(name)
            .map(|&i| &self.structs[i].1)
            .ok_or_else(|| damaged(format!("no {name} in the file's catalogue")))
    }

    fn sdna(&self, name: &str) -> Result<u32, FileError> {
        self.index
            .get(name)
            .map(|&i| i as u32)
            .ok_or_else(|| damaged(format!("no {name} in the file's catalogue")))
    }
}

impl Struct {
    /// The first of `names` the struct has (fields Blender renamed keep
    /// their old names in files, but both are tried).
    fn field(&self, names: &[&str]) -> Result<&Field, FileError> {
        names
            .iter()
            .find_map(|n| self.fields.get(*n))
            .ok_or_else(|| damaged(format!("no field {}", names[0])))
    }
}

/// One block: its code, address when written, struct, count and data.
#[derive(Debug, Clone)]
struct Block {
    code: [u8; 4],
    old: u64,
    sdna: u32,
    count: u32,
    data: Vec<u8>,
}

impl Block {
    fn is(&self, code: &[u8]) -> bool {
        self.code[..code.len()] == *code && self.code[code.len()..].iter().all(|&c| c == 0)
    }
}

/// A parsed file: its version, blocks and catalogue.
struct File {
    version: [u8; 3],
    blocks: Vec<Block>,
    sdna: Sdna,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn i32_at(b: &[u8], at: usize) -> i32 {
    u32_at(b, at) as i32
}
fn i16_at(b: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([b[at], b[at + 1]])
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(std::array::from_fn(|i| b[at + i]))
}
fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

/// Parses `bytes`, refusing what this file does not read, saying why.
fn parse(bytes: &[u8]) -> Result<File, FileError> {
    if bytes.starts_with(&ZSTD) {
        return Err(damaged(
            "saved compressed: save it again in Blender without Compress",
        ));
    }
    if bytes.len() < 12 || &bytes[..7] != b"BLENDER" {
        return Err(damaged("not a Blender file"));
    }
    if bytes[7] != b'-' || bytes[8] != b'v' {
        return Err(damaged(
            "a Blender file of a kind SculptWerks does not read (32-bit, big-endian or a newer header)",
        ));
    }
    let version = [bytes[9], bytes[10], bytes[11]];
    let number: u32 = std::str::from_utf8(&version)
        .ok()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| damaged("unreadable version"))?;
    if number < FIRST_VERSION {
        return Err(damaged(
            "saved before Blender 2.80: save it again in Blender 2.80 or later",
        ));
    }
    let mut blocks = Vec::new();
    let mut at = 12;
    while at + 24 <= bytes.len() {
        let code = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        let len = i32_at(bytes, at + 4);
        let len = usize::try_from(len).map_err(|_| damaged("a block of negative length"))?;
        let start = at + 24;
        let data = bytes
            .get(start..start + len)
            .ok_or_else(|| damaged("a block runs past the end"))?;
        let block = Block {
            code,
            old: u64_at(bytes, at + 8),
            sdna: u32_at(bytes, at + 16),
            count: u32_at(bytes, at + 20),
            data: data.to_vec(),
        };
        at = start + len;
        let end = block.is(b"ENDB");
        blocks.push(block);
        if end {
            break;
        }
    }
    let dna = blocks
        .iter()
        .find(|b| b.is(b"DNA1"))
        .ok_or_else(|| damaged("no catalogue (DNA1)"))?;
    let sdna = catalogue(&dna.data)?;
    Ok(File {
        version,
        blocks,
        sdna,
    })
}

/// Reads the catalogue: names, types and their lengths, structs.
fn catalogue(d: &[u8]) -> Result<Sdna, FileError> {
    let bad = || damaged("an unreadable catalogue");
    let mut at = 0;
    let word = |w: &[u8], at: &mut usize| -> Result<(), FileError> {
        if d.get(*at..*at + 4) != Some(w) {
            return Err(bad());
        }
        *at += 4;
        Ok(())
    };
    let strings = |n: usize, at: &mut usize| -> Result<Vec<String>, FileError> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let end = d[*at..].iter().position(|&c| c == 0).ok_or_else(bad)? + *at;
            out.push(String::from_utf8_lossy(&d[*at..end]).into_owned());
            *at = end + 1;
        }
        Ok(out)
    };
    let align = |at: &mut usize| *at = (*at + 3) & !3;
    word(b"SDNA", &mut at)?;
    word(b"NAME", &mut at)?;
    let n = u32_at(d, at) as usize;
    at += 4;
    let names = strings(n, &mut at)?;
    align(&mut at);
    word(b"TYPE", &mut at)?;
    let n = u32_at(d, at) as usize;
    at += 4;
    let types = strings(n, &mut at)?;
    align(&mut at);
    word(b"TLEN", &mut at)?;
    let lens: Vec<usize> = (0..types.len())
        .map(|i| i16_at(d, at + 2 * i) as u16 as usize)
        .collect();
    at += 2 * types.len();
    align(&mut at);
    word(b"STRC", &mut at)?;
    let n = u32_at(d, at) as usize;
    at += 4;
    let mut structs = Vec::with_capacity(n);
    for _ in 0..n {
        let t = i16_at(d, at) as u16 as usize;
        let count = i16_at(d, at + 2) as u16 as usize;
        at += 4;
        let mut fields = HashMap::new();
        let mut offset = 0;
        for _ in 0..count {
            let ft = i16_at(d, at) as u16 as usize;
            let fname = &names[i16_at(d, at + 2) as u16 as usize];
            at += 4;
            let pointer = fname.starts_with('*') || fname.starts_with("(*");
            let mut items = 1;
            let mut bare = fname.as_str();
            if let Some(i) = bare.find('[') {
                for dim in bare[i..].split('[').skip(1) {
                    items *= dim.trim_end_matches(']').parse::<usize>().unwrap_or(1);
                }
                bare = &bare[..i];
            }
            let size = items * if pointer { 8 } else { lens[ft] };
            let bare = bare.trim_start_matches("(*").trim_start_matches('*');
            let bare = bare.trim_end_matches(")()").to_owned();
            fields.insert(bare, Field { offset, size });
            offset += size;
        }
        structs.push((
            types[t].clone(),
            Struct {
                size: lens[t],
                fields,
            },
        ));
    }
    let index = structs
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.clone(), i))
        .collect();
    Ok(Sdna { structs, index })
}

/// The bytes of field `names` of struct `s` within `data`.
fn field<'a>(data: &'a [u8], s: &Struct, names: &[&str]) -> Result<&'a [u8], FileError> {
    let f = s.field(names)?;
    data.get(f.offset..f.offset + f.size)
        .ok_or_else(|| damaged("a struct shorter than its catalogue says"))
}

/// An ID's name without its two-letter code.
fn id_name(sdna: &Sdna, data: &[u8]) -> Result<String, FileError> {
    let id = sdna.get("ID")?;
    let raw = field(data, id, &["name"])?;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    Ok(String::from_utf8_lossy(&raw[2.min(end)..end]).into_owned())
}

/// The mesh objects of `file`: each Object block and its Mesh block.
fn objects(file: &File) -> Result<Vec<(usize, usize)>, FileError> {
    let ob = file.sdna.get("Object")?;
    let by_old: HashMap<u64, usize> = file
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.old, i))
        .collect();
    let mut out = Vec::new();
    for (i, b) in file.blocks.iter().enumerate().filter(|(_, b)| b.is(b"OB")) {
        if i16_at(field(&b.data, ob, &["type"])?, 0) != OB_MESH {
            continue;
        }
        let data = u64_at(field(&b.data, ob, &["data"])?, 0);
        if let Some(&m) = by_old.get(&data).filter(|&&m| file.blocks[m].is(b"ME")) {
            out.push((i, m));
        }
    }
    Ok(out)
}

/// The names of the mesh objects in the `.blend` at `path`, in file order.
pub fn mesh_objects(path: &Path) -> Result<Vec<String>, FileError> {
    let file = parse(&std::fs::read(path)?)?;
    objects(&file)?
        .into_iter()
        .map(|(o, _)| id_name(&file.sdna, &file.blocks[o].data))
        .collect()
}

/// Reads mesh object `object` (the first with `None`) of the `.blend` at
/// `path`, scaled by `mm_per_unit`.
pub fn read_blend(
    path: &Path,
    mm_per_unit: f64,
    object: Option<&str>,
) -> Result<Opened, FileError> {
    read_bytes(&std::fs::read(path)?, mm_per_unit, object)
}

fn read_bytes(bytes: &[u8], mm_per_unit: f64, object: Option<&str>) -> Result<Opened, FileError> {
    let file = parse(bytes)?;
    let sdna = &file.sdna;
    let found = objects(&file)?;
    let (o, m) = match object {
        None => found.first().copied(),
        Some(want) => found
            .iter()
            .copied()
            .find(|&(o, _)| id_name(sdna, &file.blocks[o].data).is_ok_and(|n| n == want)),
    }
    .ok_or_else(|| damaged("no mesh object found"))?;
    let by_old: HashMap<u64, &Block> = file.blocks.iter().map(|b| (b.old, b)).collect();
    let block_at = |p: u64| by_old.get(&p).copied();
    let (ob_data, me_data) = (&file.blocks[o].data, &file.blocks[m].data);
    let me = sdna.get("Mesh")?;
    let cd = sdna.get("CustomData")?;
    let layer = sdna.get("CustomDataLayer")?;
    let int = |names: &[&str]| field(me_data, me, names).map(|b| i32_at(b, 0));
    let verts = int(&["totvert", "verts_num"])?.max(0) as usize;
    let polys = int(&["totpoly", "faces_num"])?.max(0) as usize;
    // A CustomData's layers: (type, name, data address).
    let layers = |which: &[&str]| -> Result<Vec<(i32, String, u64)>, FileError> {
        let data = field(me_data, me, which)?;
        let first = u64_at(field(data, cd, &["layers"])?, 0);
        let total = i32_at(field(data, cd, &["totlayer"])?, 0).max(0) as usize;
        let Some(b) = block_at(first) else {
            return Ok(Vec::new());
        };
        (0..total)
            .map(|k| {
                let rec = b
                    .data
                    .get(k * layer.size..(k + 1) * layer.size)
                    .ok_or_else(|| damaged("a short layer list"))?;
                let name = field(rec, layer, &["name"])?;
                let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                Ok((
                    i32_at(field(rec, layer, &["type"])?, 0),
                    String::from_utf8_lossy(&name[..end]).into_owned(),
                    u64_at(field(rec, layer, &["data"])?, 0),
                ))
            })
            .collect()
    };
    let vdata = layers(&["vdata", "vert_data"])?;
    let ldata = layers(&["ldata", "corner_data"])?;
    let find = |list: &[(i32, String, u64)], t: i32, name: &str| {
        list.iter()
            .find(|l| l.0 == t && (name.is_empty() || l.1 == name))
            .and_then(|l| block_at(l.2))
    };
    let ob = sdna.get("Object")?;
    let short = || damaged("mesh arrays shorter than their counts");
    // The array a Mesh pointer field names (older layout), if it has one.
    let array = |names: &[&str]| {
        field(me_data, me, names)
            .ok()
            .and_then(|f| block_at(u64_at(f, 0)))
    };
    // Points: the `position` layer (Blender 3.5 on), or the older `MVert`
    // array, each point's `co`.
    let (positions, stride, co) = match find(&vdata, CD_PROP_FLOAT3, "position") {
        Some(b) => (b, 12, 0),
        None => {
            let mv = sdna.get("MVert")?;
            let b = array(&["mvert"]).ok_or_else(|| damaged("no point positions"))?;
            (b, mv.size, mv.field(&["co"])?.offset)
        }
    };
    if positions.data.len() < verts * stride {
        return Err(short());
    }
    // Faces, as runs of corners: the face offsets (Blender 3.6 on), or the
    // older `MPoly` array, each face's `loopstart` and `totloop`.
    let runs: Vec<(i32, i32)> = match array(&["poly_offset_indices", "face_offset_indices"]) {
        Some(offsets) => {
            if offsets.data.len() < (polys + 1) * 4 {
                return Err(short());
            }
            (0..polys)
                .map(|f| {
                    (
                        i32_at(&offsets.data, f * 4),
                        i32_at(&offsets.data, f * 4 + 4),
                    )
                })
                .collect()
        }
        None if polys == 0 => Vec::new(),
        None => {
            let mp = sdna.get("MPoly")?;
            let b = array(&["mpoly"]).ok_or_else(|| damaged("no face offsets"))?;
            if b.data.len() < polys * mp.size {
                return Err(short());
            }
            let start = mp.field(&["loopstart"])?.offset;
            let count = mp.field(&["totloop"])?.offset;
            (0..polys)
                .map(|f| {
                    let a = i32_at(&b.data, f * mp.size + start);
                    (a, a.saturating_add(i32_at(&b.data, f * mp.size + count)))
                })
                .collect()
        }
    };
    // Each corner's point: the `.corner_vert` layer (Blender 3.6 on), or the
    // older `MLoop` array, each corner's `v`.
    let corners: Vec<u32> = match find(&ldata, CD_PROP_INT32, ".corner_vert") {
        Some(b) => (0..b.data.len() / 4)
            .map(|c| u32_at(&b.data, c * 4))
            .collect(),
        None if polys == 0 => Vec::new(),
        None => {
            let ml = sdna.get("MLoop")?;
            let b = array(&["mloop"]).ok_or_else(|| damaged("no face corners"))?;
            let v = ml.field(&["v"])?.offset;
            (0..b.data.len() / ml.size.max(1))
                .map(|c| u32_at(&b.data, c * ml.size + v))
                .collect()
        }
    };
    let name = id_name(sdna, ob_data)?;
    let mut mesh = RawMesh::with_capacity(name.clone(), verts, polys, 4);
    for v in 0..verts {
        let p = [0, 1, 2].map(|k| {
            (f64::from(f32_at(&positions.data, v * stride + co + k * 4)) * mm_per_unit) as f32
        });
        mesh.add_vertex(p);
    }
    let mut face = Vec::new();
    for &(a, b) in &runs {
        if a < 0 || b < a || b as usize > corners.len() {
            return Err(damaged("a face's corners run past the corner list"));
        }
        face.clear();
        face.extend_from_slice(&corners[a as usize..b as usize]);
        if !mesh.add_face(&face) {
            return Err(damaged("a face names a point the mesh does not have"));
        }
    }
    // Vertex groups: the names on the mesh (Blender 3.0 on) or, in older
    // files, on the object; then each point's weights.
    let group = sdna.get("bDeformGroup")?;
    let mut names = Vec::new();
    let mut locks = Vec::new();
    let list = match field(me_data, me, &["vertex_group_names"]) {
        Ok(list) => list,
        Err(_) => field(ob_data, ob, &["defbase"])?,
    };
    let mut next = u64_at(list, 0);
    let mut seen = HashSet::new();
    while next != 0 && seen.insert(next) {
        let Some(b) = block_at(next) else { break };
        let raw = field(&b.data, group, &["name"])?;
        let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
        names.push(String::from_utf8_lossy(&raw[..end]).into_owned());
        // `flag` bit `DG_LOCK_WEIGHT` (1): the group's weights locked.
        locks.push(
            field(&b.data, group, &["flag"])
                .is_ok_and(|f| f.first().is_some_and(|&x| x & DG_LOCK_WEIGHT != 0)),
        );
        next = u64_at(field(&b.data, group, &["next"])?, 0);
    }
    for (n, &locked) in names.iter().zip(&locks) {
        let at = mesh.insert_vertex_group(usize::MAX, n.clone());
        mesh.set_vertex_group_locked(at, locked);
    }
    if let Some(dverts) = find(&vdata, CD_MDEFORMVERT, "").or_else(|| array(&["dvert"])) {
        let dv = sdna.get("MDeformVert")?;
        for v in 0..verts.min(dverts.data.len() / dv.size.max(1)) {
            let rec = &dverts.data[v * dv.size..(v + 1) * dv.size];
            let total = i32_at(field(rec, dv, &["totweight"])?, 0).max(0) as usize;
            let Some(ws) = block_at(u64_at(field(rec, dv, &["dw"])?, 0)) else {
                continue;
            };
            for k in 0..total.min(ws.data.len() / 8) {
                let g = i32_at(&ws.data, k * 8);
                let w = f32_at(&ws.data, k * 8 + 4);
                if g >= 0 && (g as usize) < names.len() {
                    mesh.set_weight(g as usize, v, Some(w));
                }
            }
        }
    }
    // The object's transform, carried.
    let transform = TRANSFORM
        .iter()
        .filter_map(|n| Some(((*n).to_owned(), field(ob_data, ob, &[n]).ok()?.to_vec())))
        .collect();
    let mut dropped = Vec::new();
    let old_uvs = field(me_data, me, &["mloopuv"]).is_ok_and(|b| u64_at(b, 0) != 0);
    if old_uvs || ldata.iter().any(|l| l.0 == CD_PROP_FLOAT2) {
        dropped.push("UVs");
    }
    if field(me_data, me, &["totcol"]).is_ok_and(|b| i16_at(b, 0) > 0) {
        dropped.push("materials");
    }
    let _ = file.version;
    Ok(Opened {
        mesh,
        dropped,
        blend: Some(BlendObject { name, transform }),
        collapsed: 0,
    })
}

/// `mesh` (packed: no removed faces) as a whole `.blend`, its points
/// divided by `mm_per_unit`; `object` gives the object's name and transform
/// when the mesh came from a `.blend`.
pub fn write_blend(
    mesh: &RawMesh,
    mm_per_unit: f64,
    object: Option<&BlendObject>,
) -> Result<Vec<u8>, FileError> {
    let file = parse(TEMPLATE)?;
    let sdna = &file.sdna;
    let found = objects(&file)?;
    let &(o_at, m_at) = found
        .first()
        .ok_or_else(|| damaged("the template has no mesh"))?;
    let (me, cd, layer) = (
        sdna.get("Mesh")?,
        sdna.get("CustomData")?,
        sdna.get("CustomDataLayer")?,
    );
    let (ob, id) = (sdna.get("Object")?, sdna.get("ID")?);

    // New addresses, none the template uses.
    let used: HashSet<u64> = file.blocks.iter().map(|b| b.old).collect();
    let mut next_old = 0x1000_0000_0000u64;
    let mut fresh = || loop {
        next_old += 0x100;
        if !used.contains(&next_old) {
            return next_old;
        }
    };
    let mut data_blocks: Vec<Block> = Vec::new();
    let mut add = |sdna_index: u32, count: usize, data: Vec<u8>, old: u64| {
        data_blocks.push(Block {
            code: *b"DATA",
            old,
            sdna: sdna_index,
            count: count as u32,
            data,
        });
        old
    };

    // Points, edges (each pair once), faces and corners.
    let k = 1.0 / mm_per_unit;
    let mut pos = Vec::with_capacity(mesh.vertex_count() * 12);
    for p in mesh.positions() {
        for c in p {
            pos.extend_from_slice(&((f64::from(*c) * k) as f32).to_le_bytes());
        }
    }
    let mut edges: Vec<[u32; 2]> = Vec::new();
    let mut edge_of: HashMap<(u32, u32), u32> = HashMap::new();
    let (mut corner_vert, mut corner_edge, mut offsets) = (Vec::new(), Vec::new(), vec![0i32]);
    let faces: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    for &f in &faces {
        let c = mesh.face(f);
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            let e = *edge_of.entry((a.min(b), a.max(b))).or_insert_with(|| {
                edges.push([a.min(b), a.max(b)]);
                (edges.len() - 1) as u32
            });
            corner_vert.extend_from_slice(&a.to_le_bytes());
            corner_edge.extend_from_slice(&e.to_le_bytes());
        }
        offsets.push(*offsets.last().unwrap_or(&0) + c.len() as i32);
    }
    let (verts, loops) = (mesh.vertex_count(), corner_vert.len() / 4);
    let ints = |v: &[i32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let pos_at = add(sdna.sdna("vec3f")?, verts, pos, fresh());
    let edge_bytes: Vec<u8> = edges
        .iter()
        .flatten()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    let edges_at = add(sdna.sdna("vec2i")?, edges.len(), edge_bytes, fresh());
    let int_prop = sdna.sdna("MIntProperty")?;
    let cv_at = add(int_prop, loops, corner_vert, fresh());
    let ce_at = add(int_prop, loops, corner_edge, fresh());
    // Raw arrays go as struct 0, one item of their whole length.
    let offsets_at = add(0, 1, ints(&offsets), fresh());

    // Vertex groups: the names as a linked list, then each point's weights.
    let groups = mesh.vertex_groups();
    let group = sdna.get("bDeformGroup")?;
    let group_olds: Vec<u64> = groups.iter().map(|_| fresh()).collect();
    for (i, g) in groups.iter().enumerate() {
        let mut rec = vec![0u8; group.size];
        let put = |rec: &mut Vec<u8>, name: &str, value: u64| -> Result<(), FileError> {
            let f = group.field(&[name])?;
            rec[f.offset..f.offset + 8].copy_from_slice(&value.to_le_bytes());
            Ok(())
        };
        put(
            &mut rec,
            "next",
            group_olds.get(i + 1).copied().unwrap_or(0),
        )?;
        put(&mut rec, "prev", if i > 0 { group_olds[i - 1] } else { 0 })?;
        let f = group.field(&["name"])?;
        let name = g.name.as_bytes();
        let n = name.len().min(f.size - 1);
        rec[f.offset..f.offset + n].copy_from_slice(&name[..n]);
        if g.locked {
            let f = group.field(&["flag"])?;
            rec[f.offset] |= DG_LOCK_WEIGHT;
        }
        add(sdna.sdna("bDeformGroup")?, 1, rec, group_olds[i]);
    }
    let mut dverts_at = 0;
    if !groups.is_empty() {
        let dv = sdna.get("MDeformVert")?;
        let weight_sdna = sdna.sdna("MDeformWeight")?;
        let mut dverts = vec![0u8; verts * dv.size];
        for v in 0..verts {
            let ws: Vec<u8> = groups
                .iter()
                .enumerate()
                .filter_map(|(g, group)| group.weight(v).map(|w| (g as i32, w)))
                .flat_map(|(g, w)| [g.to_le_bytes(), w.to_le_bytes()].concat())
                .collect();
            if ws.is_empty() {
                continue;
            }
            let count = ws.len() / 8;
            let at = add(weight_sdna, count, ws, fresh());
            let rec = &mut dverts[v * dv.size..(v + 1) * dv.size];
            let f = dv.field(&["dw"])?;
            rec[f.offset..f.offset + 8].copy_from_slice(&at.to_le_bytes());
            let f = dv.field(&["totweight"])?;
            rec[f.offset..f.offset + 4].copy_from_slice(&(count as i32).to_le_bytes());
        }
        dverts_at = add(sdna.sdna("MDeformVert")?, verts, dverts, fresh());
    }

    // The Mesh block, from the template's, its counts, layers and groups
    // swapped.
    let mut me_data = file.blocks[m_at].data.clone();
    let set =
        |data: &mut [u8], s: &Struct, names: &[&str], bytes: &[u8]| -> Result<(), FileError> {
            let f = s.field(names)?;
            data[f.offset..f.offset + bytes.len().min(f.size)]
                .copy_from_slice(&bytes[..bytes.len().min(f.size)]);
            Ok(())
        };
    let layer_sdna = sdna.sdna("CustomDataLayer")?;
    let mut custom = |which: &[&str],
                      list: &[(i32, &str, u64)],
                      me_data: &mut Vec<u8>|
     -> Result<(), FileError> {
        let mut recs = vec![0u8; list.len() * layer.size];
        for (k, (t, name, data)) in list.iter().enumerate() {
            let rec = &mut recs[k * layer.size..(k + 1) * layer.size];
            set(rec, layer, &["type"], &t.to_le_bytes())?;
            let f = layer.field(&["name"])?;
            rec[f.offset..f.offset + name.len()].copy_from_slice(name.as_bytes());
            set(rec, layer, &["data"], &data.to_le_bytes())?;
        }
        let at = if list.is_empty() {
            0
        } else {
            add(layer_sdna, list.len(), recs, fresh())
        };
        let mut c = vec![0u8; cd.size];
        set(&mut c, cd, &["layers"], &at.to_le_bytes())?;
        let typemap = cd.field(&["typemap"])?;
        for i in 0..typemap.size / 4 {
            let first = list
                .iter()
                .position(|l| l.0 == i as i32)
                .map_or(-1, |k| k as i32);
            c[typemap.offset + 4 * i..typemap.offset + 4 * i + 4]
                .copy_from_slice(&first.to_le_bytes());
        }
        set(
            &mut c,
            cd,
            &["totlayer"],
            &(list.len() as i32).to_le_bytes(),
        )?;
        set(
            &mut c,
            cd,
            &["maxlayer"],
            &(list.len() as i32).to_le_bytes(),
        )?;
        let f = me.field(which)?;
        me_data[f.offset..f.offset + f.size].copy_from_slice(&c[..f.size]);
        Ok(())
    };
    let mut vlayers = Vec::new();
    if dverts_at != 0 {
        vlayers.push((CD_MDEFORMVERT, "", dverts_at));
    }
    vlayers.push((CD_PROP_FLOAT3, "position", pos_at));
    custom(&["vdata", "vert_data"], &vlayers, &mut me_data)?;
    custom(
        &["edata", "edge_data"],
        &[(CD_PROP_INT32_2D, ".edge_verts", edges_at)],
        &mut me_data,
    )?;
    custom(
        &["ldata", "corner_data"],
        &[
            (CD_PROP_INT32, ".corner_vert", cv_at),
            (CD_PROP_INT32, ".corner_edge", ce_at),
        ],
        &mut me_data,
    )?;
    custom(&["pdata", "face_data"], &[], &mut me_data)?;
    for (names, n) in [
        (&["totvert", "verts_num"][..], verts),
        (&["totedge", "edges_num"][..], edges.len()),
        (&["totpoly", "faces_num"][..], faces.len()),
        (&["totloop", "corners_num"][..], loops),
    ] {
        set(&mut me_data, me, names, &(n as i32).to_le_bytes())?;
    }
    set(
        &mut me_data,
        me,
        &["poly_offset_indices", "face_offset_indices"],
        &offsets_at.to_le_bytes(),
    )?;
    let first = group_olds.first().copied().unwrap_or(0);
    let last = group_olds.last().copied().unwrap_or(0);
    set(
        &mut me_data,
        me,
        &["vertex_group_names"],
        &[first.to_le_bytes(), last.to_le_bytes()].concat(),
    )?;
    set(
        &mut me_data,
        me,
        &["vertex_group_active_index"],
        &i32::from(!groups.is_empty()).to_le_bytes(),
    )?;
    set(&mut me_data, me, &["dvert"], &0u64.to_le_bytes())?;
    let name = object.map_or(mesh.name.as_str(), |o| o.name.as_str());
    let name = if name.is_empty() { "Part" } else { name };
    let id_field = |data: &mut [u8], code: &str| -> Result<(), FileError> {
        let f = id.field(&["name"])?;
        let mut raw = vec![0u8; f.size];
        let full = format!("{code}{name}");
        let n = full.len().min(f.size - 1);
        raw[..n].copy_from_slice(&full.as_bytes()[..n]);
        data[f.offset..f.offset + f.size].copy_from_slice(&raw);
        Ok(())
    };
    id_field(&mut me_data, "ME")?;

    // The Object: its name, transform and active group.
    let mut ob_data = file.blocks[o_at].data.clone();
    id_field(&mut ob_data, "OB")?;
    if let Some(o) = object {
        for (n, bytes) in &o.transform {
            if let Ok(f) = ob.field(&[n.as_str()])
                && f.size == bytes.len()
            {
                ob_data[f.offset..f.offset + f.size].copy_from_slice(bytes);
            }
        }
    }
    set(
        &mut ob_data,
        ob,
        &["actdef"],
        &i16::from(!groups.is_empty()).to_le_bytes(),
    )?;

    // The file: the template's blocks, the Mesh's own data swapped for the
    // new, in its place.
    let mut after = m_at + 1;
    while after < file.blocks.len() && file.blocks[after].is(b"DATA") {
        after += 1;
    }
    let mut out = Vec::with_capacity(TEMPLATE.len() + mesh.corner_count() * 16);
    out.extend_from_slice(b"BLENDER-v");
    out.extend_from_slice(&file.version);
    let mut write = |b: &Block, data: &[u8]| {
        out.extend_from_slice(&b.code);
        out.extend_from_slice(&(data.len() as i32).to_le_bytes());
        out.extend_from_slice(&b.old.to_le_bytes());
        out.extend_from_slice(&b.sdna.to_le_bytes());
        out.extend_from_slice(&b.count.to_le_bytes());
        out.extend_from_slice(data);
    };
    for (i, b) in file.blocks.iter().enumerate() {
        if b.is(b"ENDB") {
            continue;
        }
        if i == o_at {
            write(b, &ob_data);
        } else if i == m_at {
            write(b, &me_data);
            for d in &data_blocks {
                write(d, &d.data);
            }
        } else if i > m_at && i < after {
            // The template mesh's own data: replaced above.
        } else {
            write(b, &b.data);
        }
    }
    let endb = Block {
        code: *b"ENDB",
        old: 0,
        sdna: 0,
        count: 0,
        data: Vec::new(),
    };
    write(&endb, &[]);
    i32::try_from(out.len()).map_err(|_| FileError::TooLarge)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    #[test]
    fn blenders_own_file_reads_with_its_groups_and_transform() {
        let path = fixture("two_objects.blend");
        assert_eq!(mesh_objects(&path).unwrap(), ["Base", "Lid"]);
        let base = read_blend(&path, 1000.0, None).unwrap();
        assert_eq!(base.mesh.name, "Base");
        assert_eq!((base.mesh.vertex_count(), base.mesh.face_count()), (4, 1));
        assert_eq!(base.mesh.face(0), [0, 1, 2, 3], "a quad kept");
        assert_eq!(
            base.mesh.positions()[2],
            [1000.0, 1000.0, 0.0],
            "metres to mm"
        );
        let rim = &base.mesh.vertex_groups()[0];
        assert_eq!(rim.name, "rim");
        assert_eq!(
            (rim.weight(0), rim.weight(1), rim.weight(2)),
            (Some(0.5), Some(1.0), None)
        );
        let lid = read_blend(&path, 1.0, Some("Lid")).unwrap();
        assert_eq!((lid.mesh.vertex_count(), lid.mesh.face_count()), (5, 4));
        assert_eq!(lid.mesh.vertex_groups()[0].weight(4), Some(0.75));
        let object = lid.blend.unwrap();
        let loc = &object.transform.iter().find(|(n, _)| n == "loc").unwrap().1;
        let loc: Vec<f32> = loc
            .chunks(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        assert_eq!(loc, [0.1, 0.2, 0.3]);
    }

    #[test]
    fn what_sculptwerks_writes_reads_back_the_same() {
        let mut m = RawMesh::new("Breathpipe");
        for p in [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
            [1.0, 1.0, 1.5],
        ] {
            m.add_vertex(p);
        }
        for f in [
            &[0, 3, 2, 1][..],
            &[0, 1, 4],
            &[1, 2, 4],
            &[2, 3, 4],
            &[3, 0, 4],
        ] {
            m.add_face(f);
        }
        let seat = m.insert_vertex_group(9, "valve seat".into());
        let tubes = m.insert_vertex_group(9, "inner tubes".into());
        m.set_weight(seat, 0, Some(0.25));
        m.set_weight(seat, 4, Some(1.0));
        m.set_weight(tubes, 4, Some(0.75));
        m.set_weight(tubes, 1, Some(0.0));
        m.set_vertex_group_locked(tubes, true);
        let object = BlendObject {
            name: "Breathpipe".into(),
            transform: vec![(
                "loc".into(),
                [1.0f32, 2.0, 3.0]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect(),
            )],
        };
        let bytes = write_blend(&m, 1.0, Some(&object)).unwrap();
        let back = read_bytes(&bytes, 1.0, None).unwrap();
        assert_eq!(back.mesh.name, "Breathpipe");
        assert_eq!(back.mesh.positions(), m.positions());
        for f in 0..5 {
            assert_eq!(back.mesh.face(f), m.face(f));
        }
        assert_eq!(
            back.mesh.vertex_groups(),
            m.vertex_groups(),
            "names, locks and every weight, 0 too"
        );
        let loc = &back
            .blend
            .unwrap()
            .transform
            .into_iter()
            .find(|(n, _)| n == "loc")
            .unwrap()
            .1;
        assert_eq!(loc, &object.transform[0].1);
        // A mesh with no groups writes none.
        let mut plain = m.clone();
        while plain.remove_vertex_group(0).is_some() {}
        let back = read_bytes(&write_blend(&plain, 1.0, None).unwrap(), 1.0, None).unwrap();
        assert!(back.mesh.vertex_groups().is_empty());
    }

    #[test]
    fn compressed_old_and_foreign_files_are_refused() {
        let why = |b: &[u8]| match read_bytes(b, 1.0, None) {
            Err(FileError::Damaged(w)) => w,
            _ => panic!("refused"),
        };
        assert!(why(&[0x28, 0xb5, 0x2f, 0xfd, 0, 0]).contains("without Compress"));
        let mut old = TEMPLATE.to_vec();
        old[9..12].copy_from_slice(b"279");
        assert!(why(&old).contains("before Blender 2.80"));
        assert!(why(b"not a blend file at all").contains("not a Blender file"));
    }
    #[test]
    fn a_blender_2_90_file_reads_its_older_layout() {
        // Saved by Blender 2.90 (MVert, MPoly, MLoop; group names on the
        // object). The counts and points are Blender 4.0.2's own reading.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/flat_beveled_edges_2_90.blend");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(&bytes[..12], b"BLENDER-v290");
        let opened = read_bytes(&bytes, 1.0, None).unwrap();
        let m = &opened.mesh;
        assert_eq!(m.name, "03 Yin Yang Flat Inset Heads 09-13 Resized");
        assert_eq!(m.positions().len(), 4141);
        assert_eq!(m.face_count(), 5597);
        let corners: usize = (0..m.face_count()).map(|f| m.face(f).len()).sum();
        assert_eq!(corners, 19472);
        let v0 = m.positions()[0];
        for (got, want) in v0.iter().zip([14.308693, 0.811093, -2.877638]) {
            assert!((f64::from(*got) - want).abs() < 1e-5, "{v0:?}");
        }
        assert_eq!(m.face(0), [0, 1, 2]);
        assert_eq!(m.face(5596), [1856, 4133, 2319]);
        // Weights left behind by deleted groups name none, so none come in.
        assert!(m.vertex_groups().is_empty());
        assert!(opened.dropped.is_empty());
    }

    #[test]
    fn a_moved_origin_turns_through_the_objects_rotation_and_scale() {
        let f = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let loc_of = |o: &BlendObject| {
            let b = &o.transform.iter().find(|(n, _)| n == "loc").unwrap().1;
            [0, 1, 2].map(|i| f32_at(b, i * 4))
        };
        let close = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        // Euler XYZ, 90° about Z, scale 2: local +X lands on world +Y × 2.
        let euler = BlendObject {
            name: "Part".into(),
            transform: vec![
                ("loc".into(), f(&[1.0, 2.0, 3.0])),
                ("rot".into(), f(&[0.0, 0.0, std::f32::consts::FRAC_PI_2])),
                ("size".into(), f(&[2.0, 2.0, 2.0])),
                ("rotmode".into(), 1i16.to_le_bytes().to_vec()),
            ],
        };
        assert!(close(
            loc_of(&euler.with_origin([1.0, 0.0, 0.0])),
            [1.0, 4.0, 3.0]
        ));
        // XYZ applies X first: 90° X then 90° Z takes +Y to +Z then stays.
        let xz = BlendObject {
            name: "Part".into(),
            transform: vec![(
                "rot".into(),
                f(&[
                    std::f32::consts::FRAC_PI_2,
                    0.0,
                    std::f32::consts::FRAC_PI_2,
                ]),
            )],
        };
        assert!(close(
            loc_of(&xz.with_origin([0.0, 1.0, 0.0])),
            [0.0, 0.0, 1.0]
        ));
        // A quaternion, 180° about X: +Y goes to −Y.
        let quat = BlendObject {
            name: "Part".into(),
            transform: vec![
                ("quat".into(), f(&[0.0, 1.0, 0.0, 0.0])),
                ("rotmode".into(), 0i16.to_le_bytes().to_vec()),
            ],
        };
        assert!(close(
            loc_of(&quat.with_origin([0.0, 1.0, 0.0])),
            [0.0, -1.0, 0.0]
        ));
        // Axis-angle, 90° about Y: +X goes to −Z.
        let aa = BlendObject {
            name: "Part".into(),
            transform: vec![
                ("rotAxis".into(), f(&[0.0, 3.0, 0.0])),
                ("rotAngle".into(), f(&[std::f32::consts::FRAC_PI_2])),
                ("rotmode".into(), (-1i16).to_le_bytes().to_vec()),
            ],
        };
        assert!(close(
            loc_of(&aa.with_origin([1.0, 0.0, 0.0])),
            [0.0, 0.0, -1.0]
        ));
        // No transform at all: the offset is the location.
        assert!(close(
            loc_of(&BlendObject::default().with_origin([0.5, 0.0, -2.0])),
            [0.5, 0.0, -2.0]
        ));
    }
}
