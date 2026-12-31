//! # werks-io
//!
//! SculptWerks — file input and output | v0.0.66 | Tuesday 22 December 2026
//!
//! Every file SculptWerks reads or writes (production notes §4.11).
//!
//! * [`native`] — the native `.glb`: the viewer layer and the
//!   `SCULPTWERKS_model` extension;
//! * [`owner`] — which suite application a `.glb` belongs to;
//! * [`suite`] — `SUITE_shared`, the suite's shared extension: material
//!   profiles, each part's profile and the vertex group locks (0.0.27);
//! * [`gltf`] — glTF (`.gltf` with its `.bin`) and GLB read and written as
//!   plain meshes, for importing another program's `.glb`;
//! * [`stl`] — STL, binary and text, read; binary written;
//! * [`obj`] — OBJ read and written, quads and n-gons kept;
//! * [`ply`] — PLY, text and binary, read; binary written; quads and n-gons
//!   kept;
//! * [`threemf`] — 3MF read and written, through a small zip reader and
//!   writer;
//! * [`blend`] — Blender's `.blend` (2.80 and later, uncompressed) read, one
//!   mesh object with its vertex groups; written on Blender's own template.
//!
//! [`open`] reads any of them as a mesh to import ([`Format`]), points at
//! one place joined. STL, OBJ,
//! PLY and `.blend` name no unit, so the caller passes millimetres per file
//! unit (the unit question); glTF is metres by its specification and 3MF
//! stores its unit, so both are read as they say. [`export`] writes any of
//! them (M01): STL, OBJ, PLY and `.blend` in the unit the caller passes,
//! glTF and GLB in metres, 3MF in millimetres.
//!
//! Every reader gives meshes in millimetres, Z up; every writer takes them.
//! Files are written whole to a temporary name beside the target, then
//! renamed over it ([`write_atomic`]), so a crash or a full disk never
//! leaves half a file.
//!
//! Dependency rule: never depends on `werks-render`.

pub mod blend;
pub mod gltf;
pub mod native;
pub mod obj;
pub mod owner;
pub mod ply;
pub mod stl;
pub mod suite;
pub mod threemf;
mod zip;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use werks_mesh::raw::RawMesh;

pub use gltf::MorphTarget;

/// Why a file could not be read or written.
#[derive(Debug)]
pub enum FileError {
    /// The file could not be read or written.
    Io(std::io::Error),
    /// The file was read but its content is broken or not supported.
    Damaged(String),
    /// Too large for the format: GLB stops at 4 GB.
    TooLarge,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Io(e) => write!(f, "{e}"),
            FileError::Damaged(why) => write!(f, "{why}"),
            FileError::TooLarge => write!(f, "too large for a GLB file (4 GB)"),
        }
    }
}

impl std::error::Error for FileError {}

impl From<std::io::Error> for FileError {
    fn from(e: std::io::Error) -> Self {
        FileError::Io(e)
    }
}

/// A mesh imported from a plain glTF or GLB, and what the file held that
/// SculptWerks does not keep (UVs, materials, colours, textures), for the
/// note on importing.
pub struct Opened {
    /// The mesh, in millimetres, Z up, named after the file.
    pub mesh: RawMesh,
    /// What was dropped, by name; empty if nothing.
    pub dropped: Vec<&'static str>,
    /// From a `.blend`: the object's name and transform.
    pub blend: Option<blend::BlendObject>,
    /// Faces dropped by [`open`]'s weld, their corners having met at one
    /// point; 0 from the readers themselves.
    pub collapsed: usize,
}

/// A mesh file format SculptWerks opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// STL, binary or text.
    Stl,
    /// Wavefront OBJ.
    Obj,
    /// Stanford PLY, binary or text.
    Ply,
    /// glTF: `.gltf` text with its buffers.
    Gltf,
    /// glTF binary, one `.glb` file: the native format, or another
    /// program's (`owner.rs` sorts them).
    Glb,
    /// 3MF.
    ThreeMf,
    /// Blender's `.blend`, 2.80 and later, uncompressed.
    Blend,
}

impl Format {
    /// Every format, in the order the Open dialog lists them.
    pub const ALL: [Format; 7] = [
        Format::Glb,
        Format::Stl,
        Format::Obj,
        Format::Ply,
        Format::ThreeMf,
        Format::Gltf,
        Format::Blend,
    ];

    /// The format of `path`, by its extension.
    pub fn of(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Format::ALL.into_iter().find(|f| f.extension() == ext)
    }

    /// The extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Stl => "stl",
            Format::Obj => "obj",
            Format::Ply => "ply",
            Format::Gltf => "gltf",
            Format::Glb => "glb",
            Format::ThreeMf => "3mf",
            Format::Blend => "blend",
        }
    }

    /// The name shown in the export list.
    pub fn name(self) -> &'static str {
        match self {
            Format::Stl => "STL",
            Format::Obj => "OBJ",
            Format::Ply => "PLY",
            Format::Gltf => "glTF",
            Format::Glb => "GLB",
            Format::ThreeMf => "3MF",
            Format::Blend => "Blender",
        }
    }

    /// Whether the format holds vertex groups: GLB and glTF as `_name`
    /// attributes, `.blend` as Blender's own.
    pub fn keeps_groups(self) -> bool {
        matches!(self, Format::Glb | Format::Gltf | Format::Blend)
    }

    /// Whether the file says its own unit, so none is asked for.
    pub fn has_unit(self) -> bool {
        matches!(self, Format::Gltf | Format::Glb | Format::ThreeMf)
    }
}

/// Reads mesh file `path` to import. `mm_per_unit` scales formats with no
/// unit of their own (STL, OBJ, PLY, `.blend`); `object` picks a `.blend`'s
/// mesh object by name, the first with `None`.
///
/// Points at exactly the same place are joined ([`RawMesh::welded`]), so a
/// file whose faces keep their own points (STL; glTF split at its normals)
/// comes in as one connected surface to sculpt. A `.blend` comes in as
/// Blender connected it.
pub fn open(path: &Path, mm_per_unit: f64, object: Option<&str>) -> Result<Opened, FileError> {
    let format = Format::of(path)
        .ok_or_else(|| FileError::Damaged("not a format SculptWerks opens".into()))?;
    let mut opened = match format {
        Format::Stl => stl::read_stl(path, mm_per_unit),
        Format::Obj => obj::read_obj(path, mm_per_unit),
        Format::Ply => ply::read_ply(path, mm_per_unit),
        Format::Gltf | Format::Glb => gltf::read_gltf(path),
        Format::ThreeMf => threemf::read_3mf(path),
        Format::Blend => return blend::read_blend(path, mm_per_unit, object),
    }?;
    let (mesh, collapsed) = opened.mesh.welded();
    opened.mesh = mesh;
    opened.collapsed = collapsed;
    Ok(opened)
}

/// Exports `mesh` (packed: no removed faces) to `path` as `format`; STL,
/// OBJ, PLY and `.blend` divide its millimetres by `mm_per_unit`, glTF and
/// GLB are written in metres and 3MF in millimetres, as they say. glTF
/// uses a fresh sibling `.bin` (numbered on collision). Returns the bytes written.
/// `origin` (mm) is the object's origin: a `.blend` measures its points
/// from it and places the object there, so the part stays where it was
/// (0.0.30, SD-SW-010); the other formats measure from the world origin.
pub fn export(
    mesh: &RawMesh,
    format: Format,
    mm_per_unit: f64,
    origin: [f64; 3],
    path: &Path,
    targets: &[MorphTarget],
) -> Result<u64, FileError> {
    if format == Format::Blend && origin != [0.0; 3] {
        let mut shifted = mesh.clone();
        for v in 0..shifted.vertex_count() {
            let p = shifted.positions()[v];
            shifted.set_position(v, [0, 1, 2].map(|k| (f64::from(p[k]) - origin[k]) as f32));
        }
        let object = blend::BlendObject {
            name: mesh.name.clone(),
            ..Default::default()
        }
        .with_origin(origin.map(|o| o / mm_per_unit));
        let bytes = blend::write_blend(&shifted, mm_per_unit, Some(&object))?;
        write_atomic(path, &bytes)?;
        return Ok(bytes.len() as u64);
    }
    let bytes = match format {
        Format::Stl => stl::write_stl(mesh, mm_per_unit),
        Format::Obj => obj::write_obj(mesh, mm_per_unit).into_bytes(),
        Format::Ply => ply::write_ply(mesh, mm_per_unit),
        Format::Glb => gltf::write_glb(mesh, targets)?,
        Format::ThreeMf => threemf::write_3mf(mesh)?,
        Format::Blend => blend::write_blend(mesh, mm_per_unit, None)?,
        Format::Gltf => return export_gltf(mesh, path, targets),
    };
    write_atomic(path, &bytes)?;
    Ok(bytes.len() as u64)
}

/// Reserve a fresh sibling without following links or replacing another
/// export. A file left by an interrupted writer is skipped on the next try.
fn reserve(path: &Path, extension: &str) -> std::io::Result<(PathBuf, File)> {
    let mut candidate = path.with_extension(extension);
    for n in 1_u64.. {
        match File::create_new(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&candidate)?.is_file() =>
            {
                candidate = path.with_extension(format!("{n}.{extension}"));
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// SketchSmith c4f1690 stages companions before publishing the main file.
/// With one buffer we can leave the old pair readable throughout: the JSON
/// rename is the only switch, and no old buffer (possibly shared) is removed.
fn export_gltf(mesh: &RawMesh, path: &Path, targets: &[MorphTarget]) -> Result<u64, FileError> {
    use std::fmt::Write as _;
    let (bin, mut buffer) = reserve(path, "bin")?;
    let mut publish = || -> Result<u64, FileError> {
        let mut uri = String::new();
        for &byte in bin.file_name().unwrap().as_encoded_bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                uri.push(char::from(byte));
            } else {
                write!(uri, "%{byte:02X}").unwrap();
            }
        }
        let (json, data) = gltf::write_gltf(mesh, &uri, targets)?;
        buffer.write_all(&data)?;
        buffer.sync_all()?;
        let (stage, mut file) = reserve(path, "gltf.part")?;
        file.write_all(json.as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&stage, path))
            .inspect_err(|_| {
                let _ = fs::remove_file(&stage);
            })?;
        Ok((json.len() + data.len()) as u64)
    };
    publish().inspect_err(|_| {
        let _ = fs::remove_file(&bin);
    })
}

/// Writes `bytes` to a temporary file beside `path`, then renames it over.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".part");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_by_extension() {
        assert_eq!(Format::of(Path::new("a/b.STL")), Some(Format::Stl));
        assert_eq!(Format::of(Path::new("b.glb")), Some(Format::Glb));
        assert_eq!(Format::of(Path::new("b.3mf")), Some(Format::ThreeMf));
        assert_eq!(Format::of(Path::new("b.blend")), Some(Format::Blend));
        assert_eq!(Format::of(Path::new("b.fbx")), None);
    }

    #[test]
    fn a_box_opens_at_true_size_in_every_format() {
        let d = std::env::temp_dir().join(format!("sculptwerks-open-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let files: [(&str, Vec<u8>); 6] = [
            ("box.stl", stl::write_stl(&m, 1.0)),
            ("box.obj", obj::write_obj(&m, 1.0).into_bytes()),
            ("box.ply", ply::write_ply(&m, 1.0)),
            ("box.glb", gltf::write_glb(&m, &[]).unwrap()),
            ("box.3mf", threemf::write_3mf(&m).unwrap()),
            ("box.blend", blend::write_blend(&m, 1.0, None).unwrap()),
        ];
        for (name, bytes) in files {
            let path = d.join(name);
            write_atomic(&path, &bytes).unwrap();
            let opened = open(&path, 1.0, None).unwrap();
            let back = opened.mesh;
            let (lo, hi) = back.bounds().unwrap();
            for k in 0..3 {
                assert!((hi[k] - lo[k] - 20.0).abs() < 1e-3, "{name}: {lo:?} {hi:?}");
            }
            // Joined: the STL's own points per triangle meet in 8.
            assert_eq!(back.vertex_count(), 8, "{name}");
            assert_eq!(opened.collapsed, 0, "{name}");
        }
        // A file in metres, opened with the Blender preset, arrives in mm.
        let metres = d.join("small.obj");
        write_atomic(&metres, obj::write_obj(&m, 1000.0).as_bytes()).unwrap();
        let back = open(&metres, 1000.0, None).unwrap().mesh;
        let (lo, hi) = back.bounds().unwrap();
        assert!((hi[0] - lo[0] - 20.0).abs() < 1e-3);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_blend_export_measures_from_the_origin_and_places_the_object_there() {
        let d = std::env::temp_dir().join(format!("sculptwerks-origin-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let path = d.join("box.blend");
        export(&m, Format::Blend, 1000.0, [10.0, 0.0, -20.0], &path, &[]).unwrap();
        let opened = open(&path, 1000.0, None).unwrap();
        let (lo, _) = opened.mesh.bounds().unwrap();
        let (lo0, _) = m.bounds().unwrap();
        assert!((lo[0] - (lo0[0] - 10.0)).abs() < 1e-3, "{lo:?}");
        assert!((lo[2] - (lo0[2] + 20.0)).abs() < 1e-3, "{lo:?}");
        let object = opened.blend.unwrap();
        let loc = &object.transform.iter().find(|(n, _)| n == "loc").unwrap().1;
        let at = |i: usize| f32::from_le_bytes(loc[i * 4..i * 4 + 4].try_into().unwrap());
        assert!((at(0) - 0.01).abs() < 1e-6 && at(1).abs() < 1e-6 && (at(2) + 0.02).abs() < 1e-6);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_50_mm_box_exports_and_reopens_at_50_mm_in_every_format() {
        let d = std::env::temp_dir().join(format!("sculptwerks-export-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut m = werks_mesh::test_meshes::quad_box(50.0);
        let g = m.insert_vertex_group(0, "lid".into());
        m.set_weight(g, 4, Some(0.75));
        for format in Format::ALL {
            // Blender's preset for the formats naming no unit.
            let mm = if format.has_unit() { 1.0 } else { 1000.0 };
            let path = d.join(format!("box.{}", format.extension()));
            assert!(export(&m, format, mm, [0.0; 3], &path, &[]).unwrap() > 0);
            let back = open(&path, mm, None).unwrap().mesh;
            let (lo, hi) = back.bounds().unwrap();
            for k in 0..3 {
                assert!(
                    (hi[k] - lo[k] - 50.0).abs() < 1e-3,
                    "{format:?}: {lo:?} {hi:?}"
                );
            }
            assert_eq!(back.triangle_count(), 12, "{format:?}");
            assert_eq!(
                back.vertex_groups().len(),
                usize::from(format.keeps_groups()),
                "{format:?}"
            );
        }
        assert!(d.join("box.bin").exists(), "glTF's buffer beside it");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn gltf_failed_publication_and_interrupted_retry_keep_old_pair_readable() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-pair-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("part #10%20.gltf");
        let save = |size| {
            export(
                &werks_mesh::test_meshes::quad_box(size),
                Format::Gltf,
                1.0,
                [0.0; 3],
                &path,
                &[],
            )
        };
        let width = || {
            let (lo, hi) = open(&path, 1.0, None).unwrap().mesh.bounds().unwrap();
            hi[0] - lo[0]
        };
        save(20.0).unwrap();
        let original = fs::read(&path).unwrap();
        let bin = path.with_extension("bin");
        let bytes = fs::read(&bin).unwrap();
        let stage = path.with_extension("gltf.part");
        fs::create_dir(&stage).unwrap();
        assert!(save(40.0).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(&bin).unwrap(), bytes);
        assert!(!path.with_extension("1.bin").exists());
        assert!((width() - 20.0).abs() < 0.001);
        fs::remove_dir(&stage).unwrap();
        // A process stopped after creating the next buffer and JSON stage.
        let orphan = path.with_extension("1.bin");
        fs::write(&orphan, b"unfinished").unwrap();
        fs::write(&stage, b"partial").unwrap();
        assert!((width() - 20.0).abs() < 0.001);
        save(40.0).unwrap();
        assert!((width() - 40.0).abs() < 0.001);
        assert_eq!(fs::read(&bin).unwrap(), bytes);
        assert_eq!(fs::read(&orphan).unwrap(), b"unfinished");
        assert_eq!(fs::read(&stage).unwrap(), b"partial");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn gltf_blocked_buffer_or_final_rename_leaves_no_new_files() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-block-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("box.gltf");
        let bin = path.with_extension("bin");
        let mesh = werks_mesh::test_meshes::quad_box(10.0);
        fs::create_dir(&bin).unwrap();
        assert!(export_gltf(&mesh, &path, &[]).is_err());
        assert!(!path.exists());
        fs::remove_dir(&bin).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(export_gltf(&mesh, &path, &[]).is_err());
        assert!(path.is_dir());
        assert!(!bin.exists());
        assert!(!path.with_extension("gltf.part").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn writing_leaves_no_part_file() {
        let d = std::env::temp_dir().join(format!("sculptwerks-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.glb");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert!(!d.join("a.glb.part").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
