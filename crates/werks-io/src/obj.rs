//! SculptWerks — OBJ reading and writing | v0.0.4 | Friday 13 November 2026
//!
//! Wavefront OBJ text, Y up, in no named unit: the caller gives the
//! millimetres per file unit (Blender (m) is 1000, Print (mm) 1). Points
//! turn from Y up to Z up on reading, (x, y, z) → (x, −z, y), and back on
//! writing.
//!
//! Read: `v` positions (a fourth weight is ignored) and `f` faces of any
//! size, their corners shared as the file shares them, quads and n-gons
//! kept. Corners are `v`, `v/vt`, `v//vn` or `v/vt/vn`, counted from 1 or,
//! negative, back from the latest. Every object of the file goes into one
//! mesh named after the file. Texture coordinates, normals, materials,
//! lines and points are not kept; the first two and materials are reported
//! for the warning on opening.
//!
//! **Vertex groups** from OBJ's `g` lines, as Blender's and ZBrush's
//! exporters write them: the points of the faces after `g name` (the whole
//! rest of the line, so names may hold spaces) join vertex group `name` at
//! weight 1; `g` alone or `g default` ends the group. OBJ holds no
//! weights, so vertex groups are not written to it (GLB keeps them).
//!
//! A face naming a position the file does not have refuses the file, saying
//! where.

use std::fmt::Write as _;
use std::path::Path;

use werks_mesh::raw::RawMesh;

use crate::{FileError, Opened};

/// The 0-based index of OBJ index `token` among `count` items.
fn index(token: &str, count: usize, line: usize) -> Result<usize, FileError> {
    let bad = || FileError::Damaged(format!("line {line}: no position {token}"));
    let i: i64 = token.parse().map_err(|_| bad())?;
    let at = match i {
        0 => return Err(bad()),
        i if i > 0 => usize::try_from(i - 1).map_err(|_| bad())?,
        i => count
            .checked_sub(usize::try_from(-i).map_err(|_| bad())?)
            .ok_or_else(bad)?,
    };
    if at < count { Ok(at) } else { Err(bad()) }
}

/// The three numbers after a keyword.
fn numbers(rest: &str, line: usize) -> Result<[f64; 3], FileError> {
    let mut out = [0.0; 3];
    let mut it = rest.split_whitespace();
    for slot in &mut out {
        let t = it
            .next()
            .ok_or_else(|| FileError::Damaged(format!("line {line}: a number is missing")))?;
        *slot = t
            .parse()
            .map_err(|_| FileError::Damaged(format!("line {line}: {t} is not a number")))?;
    }
    Ok(out)
}

/// Reads the OBJ file `path`, scaled by `mm_per_unit`.
pub fn read_obj(path: &Path, mm_per_unit: f64) -> Result<Opened, FileError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Import".into());
    let (mesh, dropped) = parse_obj(&String::from_utf8_lossy(&bytes), name, mm_per_unit)?;
    Ok(Opened {
        mesh,
        dropped,
        blend: None,
        collapsed: 0,
    })
}

/// Reads OBJ `text` into a mesh called `name`; also what it held that is
/// not kept.
fn parse_obj(
    text: &str,
    name: String,
    mm_per_unit: f64,
) -> Result<(RawMesh, Vec<&'static str>), FileError> {
    let mut mesh = RawMesh::new(name);
    let (mut uvs, mut materials) = (false, false);
    let mut corners: Vec<u32> = Vec::new();
    // Each group's name and the faces under it.
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    let mut group: Option<usize> = None;
    for (n, raw) in text.lines().enumerate() {
        let line = n + 1;
        let content = raw.split('#').next().unwrap_or("").trim();
        let (key, rest) = content
            .split_once(char::is_whitespace)
            .map_or((content, ""), |(k, r)| (k, r.trim()));
        match key {
            "v" => {
                let [x, y, z] = numbers(rest, line)?;
                let k = mm_per_unit;
                mesh.add_vertex([(x * k) as f32, (-z * k) as f32, (y * k) as f32]);
            }
            "vt" => uvs = true,
            "g" => {
                group = if rest.is_empty() || rest == "default" {
                    None
                } else if let Some(i) = groups.iter().position(|(g, _)| g == rest) {
                    Some(i)
                } else {
                    groups.push((rest.to_owned(), Vec::new()));
                    Some(groups.len() - 1)
                };
            }
            "usemtl" | "mtllib" => materials = true,
            "f" => {
                corners.clear();
                for corner in rest.split_whitespace() {
                    let v = corner.split('/').next().unwrap_or("");
                    corners.push(index(v, mesh.vertex_count(), line)? as u32);
                }
                if !mesh.add_face(&corners) {
                    return Err(FileError::Damaged(format!(
                        "line {line}: a face needs three corners"
                    )));
                }
                if let Some(g) = group {
                    groups[g].1.push(mesh.face_count() - 1);
                }
            }
            _ => {}
        }
    }
    if mesh.face_count() == 0 {
        return Err(FileError::Damaged("no faces found".into()));
    }
    for (name, faces) in groups {
        let g = mesh.insert_vertex_group(usize::MAX, name);
        for f in faces {
            for c in mesh.face(f).to_vec() {
                mesh.set_weight(g, c as usize, Some(1.0));
            }
        }
    }
    let mut dropped = Vec::new();
    if uvs {
        dropped.push("UVs");
    }
    if materials {
        dropped.push("materials");
    }
    Ok((mesh, dropped))
}

/// `mesh` as OBJ text, Y up, in file units of `mm_per_unit` millimetres;
/// faces keep their corners, quads and n-gons as they are.
pub fn write_obj(mesh: &RawMesh, mm_per_unit: f64) -> String {
    let k = 1.0 / mm_per_unit;
    let mut out = String::with_capacity(mesh.vertex_count() * 32 + mesh.face_count() * 24);
    let _ = writeln!(out, "# Written by SculptWerks\no {}", mesh.name);
    for p in mesh.positions() {
        let [x, y, z] = p.map(|c| f64::from(c) * k);
        let _ = writeln!(out, "v {} {} {}", x as f32, z as f32, -y as f32);
    }
    for f in 0..mesh.face_count() {
        out.push('f');
        for &c in mesh.face(f) {
            let _ = write!(out, " {}", c + 1);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quads_corners_and_axes_are_kept() {
        let text = "\
mtllib box.mtl
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
vt 0 0
usemtl Oak
f 1/1 2/1 3/1 4/1
f -4//1 -3//1 -1//1
";
        let (m, dropped) = parse_obj(text, "t".into(), 1000.0).unwrap();
        assert_eq!(m.face_count(), 2);
        assert_eq!(m.face(0), [0, 1, 2, 3]);
        assert_eq!(m.face(1), [0, 1, 3]);
        // Y up in the file, Z up here; metres to millimetres.
        assert_eq!(m.positions()[3], [0.0, 0.0, 1000.0]);
        assert_eq!(dropped, ["UVs", "materials"]);
    }

    #[test]
    fn writing_and_reading_back_keeps_everything() {
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let (back, dropped) = parse_obj(&write_obj(&m, 1.0), "box".into(), 1.0).unwrap();
        assert!(dropped.is_empty());
        assert_eq!(back.face_count(), 6);
        for f in 0..6 {
            assert_eq!(back.face(f), m.face(f));
        }
        for (a, b) in back.positions().iter().zip(m.positions()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn bad_faces_are_refused() {
        assert!(parse_obj("v 0 0 0\nf 1 2 3\n", "x".into(), 1.0).is_err());
        assert!(parse_obj("v 0 0 0\n", "x".into(), 1.0).is_err());
    }

    #[test]
    fn g_lines_read_as_vertex_groups_at_weight_one() {
        // Blender's export_vertex_groups output: a name per face's group.
        let text = "\
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
v 2 0 0
g default
f 1 2 3
g valve seat
f 1 3 4
g base
f 2 5 3
";
        let (m, _) = parse_obj(text, "t".into(), 1.0).unwrap();
        let names: Vec<&str> = m.vertex_groups().iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["valve seat", "base"]);
        let seat: Vec<Option<f32>> = (0..5).map(|p| m.vertex_groups()[0].weight(p)).collect();
        assert_eq!(seat, [Some(1.0), None, Some(1.0), Some(1.0), None]);
        // Point 2 is in both groups.
        assert_eq!(m.vertex_groups()[1].weight(2), Some(1.0));
        assert!(!write_obj(&m, 1.0).contains("\ng "), "not written");
    }
}
