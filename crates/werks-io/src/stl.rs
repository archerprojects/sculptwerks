//! SculptWerks — STL reading and writing | v0.0.4 | Friday 13 November 2026
//!
//! STL holds triangles only, Z up, in no named unit: the caller gives the
//! millimetres per file unit (Print (mm) is 1, Blender (m) 1000). Binary and text files are told apart by size, not by the word
//! `solid` (many binary files begin with it too): a binary file is exactly
//! 84 bytes plus 50 per triangle. Per-triangle colour bytes and stored
//! normals are ignored: each triangle's winding is its front.
//!
//! Every solid of the file goes into one raw-layer mesh named after the
//! file. Each triangle keeps its own three points, unwelded, as the file
//! stores them.
//!
//! Writing is binary STL, the faces as triangles (a face of more corners is
//! split into a fan), each with its normal.
//!
//! Known limit: the whole file is read into memory.

use std::path::Path;

use werks_mesh::raw::RawMesh;

use crate::{FileError, Opened};

/// Reads the STL file `path` into one mesh named after the file, scaled by
/// `mm_per_unit`.
pub fn read_stl(path: &Path, mm_per_unit: f64) -> Result<Opened, FileError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Import".into());
    let binary = is_binary(&bytes);
    // Colour bytes set on any triangle: a coloured STL.
    let coloured = binary
        && (0..(bytes.len() - 84) / 50)
            .any(|t| bytes[84 + t * 50 + 48..84 + t * 50 + 50] != [0, 0]);
    let triangles = if binary {
        binary_triangles(&bytes)
    } else {
        text_solids(&String::from_utf8_lossy(&bytes))?
            .into_iter()
            .flat_map(|(_, tris)| tris)
            .collect()
    };
    if triangles.is_empty() {
        return Err(FileError::Damaged("no triangles found".into()));
    }
    let mut mesh = RawMesh::with_capacity(name, triangles.len() * 3, triangles.len(), 3);
    let k = mm_per_unit as f32;
    for t in triangles {
        let s = |p: [f32; 3]| [p[0] * k, p[1] * k, p[2] * k];
        let a = mesh.add_vertex(s(t[0]));
        let b = mesh.add_vertex(s(t[1]));
        let c = mesh.add_vertex(s(t[2]));
        mesh.add_face(&[a, b, c]);
    }
    let dropped = if coloured {
        vec!["colours"]
    } else {
        Vec::new()
    };
    Ok(Opened {
        mesh,
        dropped,
        blend: None,
        collapsed: 0,
    })
}

/// `mesh` as a binary STL, in file units of `mm_per_unit` millimetres.
pub fn write_stl(mesh: &RawMesh, mm_per_unit: f64) -> Vec<u8> {
    let tris = mesh.triangles();
    let p = mesh.positions();
    let k = (1.0 / mm_per_unit) as f32;
    let mut out = Vec::with_capacity(84 + tris.len() / 3 * 50);
    let mut header = format!("Binary STL written by SculptWerks: {}", mesh.name).into_bytes();
    header.resize(80, b' ');
    out.extend_from_slice(&header);
    out.extend_from_slice(&((tris.len() / 3) as u32).to_le_bytes());
    for t in tris.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| p[i as usize]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2])
            .sqrt()
            .max(f32::MIN_POSITIVE);
        for x in n {
            out.extend_from_slice(&(x / len).to_le_bytes());
        }
        for q in [a, b, c] {
            for x in q {
                out.extend_from_slice(&(x * k).to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

/// One triangle's corners, in millimetres.
type Triangle = [[f32; 3]; 3];

/// Whether `bytes` is a binary STL: its triangle count matches its size.
fn is_binary(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as u64;
    84 + 50 * n == bytes.len() as u64
}

/// The triangles of a binary STL.
fn binary_triangles(bytes: &[u8]) -> Vec<Triangle> {
    let f = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let p = |i: usize| [f(i), f(i + 4), f(i + 8)];
    let n = (bytes.len() - 84) / 50;
    (0..n)
        .map(|t| {
            let at = 84 + t * 50 + 12;
            [p(at), p(at + 12), p(at + 24)]
        })
        .collect()
}

/// A text STL's solid: its name and triangles.
type Solid = (String, Vec<Triangle>);

/// The solids of a text STL.
fn text_solids(text: &str) -> Result<Vec<Solid>, FileError> {
    let mut out: Vec<Solid> = Vec::new();
    let mut corners: Vec<[f32; 3]> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let (key, rest) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, r)| (k, r.trim()));
        match key {
            "solid" => out.push((rest.to_owned(), Vec::new())),
            "vertex" => {
                let bad =
                    || FileError::Damaged(format!("line {}: a vertex is not three numbers", n + 1));
                let v: Vec<f32> = rest
                    .split_whitespace()
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| bad())?;
                let [x, y, z] = v[..] else {
                    return Err(bad());
                };
                corners.push([x, y, z]);
            }
            "endloop" => {
                if let [a, b, c] = corners[..] {
                    if out.is_empty() {
                        out.push((String::new(), Vec::new()));
                    }
                    if let Some((_, tris)) = out.last_mut() {
                        tris.push([a, b, c]);
                    }
                }
                corners.clear();
            }
            _ => {}
        }
    }
    if out.iter().all(|(_, t)| t.is_empty()) {
        return Err(FileError::Damaged("no triangles found".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 12 triangles of a 10 mm box.
    fn box_triangles() -> Vec<Triangle> {
        let p = |x: f32, y: f32, z: f32| [x * 10.0, y * 10.0, z * 10.0];
        let c = [
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
        ];
        let t = |v: [f32; 3]| [v[0], v[1], v[2] + 10.0];
        let mut quads = vec![
            [c[3], c[2], c[1], c[0]],
            [t(c[0]), t(c[1]), t(c[2]), t(c[3])],
        ];
        for i in 0..4 {
            let (a, b) = (c[i], c[(i + 1) % 4]);
            quads.push([a, b, t(b), t(a)]);
        }
        quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect()
    }

    fn binary(tris: &[Triangle]) -> Vec<u8> {
        // A header that begins "solid", as many binary files do.
        let mut out = b"solid but binary".to_vec();
        out.resize(80, b' ');
        out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
        for t in tris {
            out.extend_from_slice(&[0; 12]);
            for p in t {
                for c in p {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
            out.extend_from_slice(&[0; 2]);
        }
        out
    }

    fn text(tris: &[Triangle], name: &str) -> String {
        let mut s = format!("solid {name}\n");
        for t in tris {
            s.push_str("  facet normal 0 0 0\n    outer loop\n");
            for p in t {
                s.push_str(&format!("      vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            s.push_str("    endloop\n  endfacet\n");
        }
        s.push_str(&format!("endsolid {name}\n"));
        s
    }

    fn read(name: &str, bytes: &[u8]) -> Result<RawMesh, FileError> {
        let d = std::env::temp_dir().join(format!("werks-io-stl-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join(format!("{name}.stl"));
        std::fs::write(&path, bytes).unwrap();
        let out = read_stl(&path, 1.0).map(|o| o.mesh);
        std::fs::remove_dir_all(&d).unwrap();
        out
    }

    #[test]
    fn binary_and_text_boxes_come_back_whole() {
        for (name, bytes) in [
            ("bin", binary(&box_triangles())),
            ("txt", text(&box_triangles(), "Box").into_bytes()),
        ] {
            let m = read(name, &bytes).unwrap();
            assert_eq!(m.name, name);
            assert_eq!(m.face_count(), 12, "{name}");
            assert_eq!(m.vertex_count(), 36, "unwelded");
            assert_eq!(m.bounds(), Some(([0.0; 3], [10.0; 3])));
        }
    }

    #[test]
    fn two_solids_go_into_one_mesh() {
        let tris = box_triangles();
        let mut s = text(&tris[..6], "A");
        s.push_str(&text(&tris[6..], "B"));
        assert_eq!(read("two", s.as_bytes()).unwrap().face_count(), 12);
    }

    #[test]
    fn written_stl_reads_back_in_its_unit() {
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let bytes = write_stl(&m, 1000.0);
        assert!(is_binary(&bytes));
        assert_eq!(binary_triangles(&bytes).len(), 12);
        let back = read("metres", &bytes).unwrap();
        // Written in metres, read as millimetres: 1000 times smaller.
        let (_, hi) = back.bounds().unwrap();
        assert!((hi[2] - 0.02).abs() < 1e-6);
    }

    #[test]
    fn damaged_files_are_refused() {
        assert!(text_solids("solid x\nendsolid x\n").is_err());
        assert!(text_solids("solid x\nvertex 1 2\n").is_err());
        assert!(read("empty", b"").is_err());
    }
}
