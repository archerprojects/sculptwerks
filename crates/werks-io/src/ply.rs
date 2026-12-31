//! SculptWerks — PLY reading and writing | v0.0.4 | Friday 13 November 2026
//!
//! The Stanford polygon file: a text header naming its elements and their
//! properties, then the data, as text or binary (little or big endian).
//! Z up, in no named unit: the caller gives the millimetres per file unit,
//! as for STL.
//!
//! Read: the `vertex` element's `x`, `y` and `z` (any number type) and the
//! `face` element's `vertex_indices` (or `vertex_index`) lists, faces of any
//! size kept. Every other element and property is read past and not kept;
//! colours and texture coordinates are reported for the warning on opening.
//! A file with points and no faces opens as points only. A face naming a
//! point the file does not have refuses the file, saying which face.
//!
//! Writing is binary little endian: `float` points and `int` index lists,
//! quads and n-gons kept.
//!
//! Known limit: the whole file is read into memory, as for STL.

use std::path::Path;

use werks_mesh::raw::RawMesh;

use crate::{FileError, Opened};

/// How the data after the header is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ascii,
    Little,
    Big,
}

/// A PLY number type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Kind {
    /// The type named `word` in a header, old and new spellings.
    fn of(word: &str) -> Option<Kind> {
        Some(match word {
            "char" | "int8" => Kind::I8,
            "uchar" | "uint8" => Kind::U8,
            "short" | "int16" => Kind::I16,
            "ushort" | "uint16" => Kind::U16,
            "int" | "int32" => Kind::I32,
            "uint" | "uint32" => Kind::U32,
            "float" | "float32" => Kind::F32,
            "double" | "float64" => Kind::F64,
            _ => return None,
        })
    }

    /// Bytes per value in a binary file.
    fn size(self) -> usize {
        match self {
            Kind::I8 | Kind::U8 => 1,
            Kind::I16 | Kind::U16 => 2,
            Kind::I32 | Kind::U32 | Kind::F32 => 4,
            Kind::F64 => 8,
        }
    }
}

/// One property of an element: a number, or a list with its count type.
#[derive(Debug, Clone)]
struct Property {
    name: String,
    /// The count's type, for a list.
    list: Option<Kind>,
    kind: Kind,
}

/// One element of the header, with its count and properties.
#[derive(Debug, Clone)]
struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

/// The parsed header and where the data starts.
struct Header {
    encoding: Encoding,
    elements: Vec<Element>,
    data: usize,
}

fn damaged(why: impl Into<String>) -> FileError {
    FileError::Damaged(why.into())
}

/// Reads the header at the start of `bytes`.
fn header(bytes: &[u8]) -> Result<Header, FileError> {
    let end = bytes
        .windows(10)
        .position(|w| w == b"end_header")
        .ok_or_else(|| damaged("no end_header"))?;
    // The data starts after the line ending that follows end_header.
    let mut data = end + 10;
    while data < bytes.len() && bytes[data] != b'\n' {
        data += 1;
    }
    data += 1;
    let text = String::from_utf8_lossy(&bytes[..end]);
    let mut lines = text.lines().map(str::trim);
    if lines.next() != Some("ply") {
        return Err(damaged("not a PLY file"));
    }
    let mut encoding = None;
    let mut elements: Vec<Element> = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["format", form, _] => {
                encoding = Some(match *form {
                    "ascii" => Encoding::Ascii,
                    "binary_little_endian" => Encoding::Little,
                    "binary_big_endian" => Encoding::Big,
                    other => return Err(damaged(format!("format {other} unknown"))),
                });
            }
            ["element", name, count] => elements.push(Element {
                name: (*name).to_owned(),
                count: count
                    .parse()
                    .map_err(|_| damaged(format!("element {name}: count {count}")))?,
                properties: Vec::new(),
            }),
            ["property", "list", count, kind, name] => {
                let bad = || damaged(format!("property {name}: type unknown"));
                let property = Property {
                    name: (*name).to_owned(),
                    list: Some(Kind::of(count).ok_or_else(bad)?),
                    kind: Kind::of(kind).ok_or_else(bad)?,
                };
                elements
                    .last_mut()
                    .ok_or_else(|| damaged("property before any element"))?
                    .properties
                    .push(property);
            }
            ["property", kind, name] => {
                let property = Property {
                    name: (*name).to_owned(),
                    list: None,
                    kind: Kind::of(kind)
                        .ok_or_else(|| damaged(format!("property {name}: type {kind}")))?,
                };
                elements
                    .last_mut()
                    .ok_or_else(|| damaged("property before any element"))?
                    .properties
                    .push(property);
            }
            _ => {} // comment, obj_info, blank
        }
    }
    Ok(Header {
        encoding: encoding.ok_or_else(|| damaged("no format line"))?,
        elements,
        data,
    })
}

/// Reads values one at a time from the data, text or binary.
enum Values<'a> {
    Ascii(std::str::SplitAsciiWhitespace<'a>),
    Binary {
        bytes: &'a [u8],
        at: usize,
        big: bool,
    },
}

impl Values<'_> {
    /// The next value, of type `kind`.
    fn next(&mut self, kind: Kind) -> Result<f64, FileError> {
        let short = || damaged("the file ends early");
        match self {
            Values::Ascii(words) => {
                let word = words.next().ok_or_else(short)?;
                word.parse::<f64>()
                    .map_err(|_| damaged(format!("{word} is not a number")))
            }
            Values::Binary { bytes, at, big } => {
                let n = kind.size();
                let raw = bytes.get(*at..*at + n).ok_or_else(short)?;
                *at += n;
                let mut b = [0u8; 8];
                b[..n].copy_from_slice(raw);
                if *big {
                    b[..n].reverse();
                }
                Ok(match kind {
                    Kind::I8 => f64::from(b[0] as i8),
                    Kind::U8 => f64::from(b[0]),
                    Kind::I16 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                    Kind::U16 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                    Kind::I32 => f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Kind::U32 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Kind::F32 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Kind::F64 => f64::from_le_bytes(b),
                })
            }
        }
    }
}

/// Reads the PLY file `path` into one mesh named after the file, scaled by
/// `mm_per_unit`.
pub fn read_ply(path: &Path, mm_per_unit: f64) -> Result<Opened, FileError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Import".into());
    parse_ply(&bytes, name, mm_per_unit)
}

/// Reads PLY `bytes` into a mesh called `name`.
fn parse_ply(bytes: &[u8], name: String, mm_per_unit: f64) -> Result<Opened, FileError> {
    let h = header(bytes)?;
    let body = &bytes[h.data.min(bytes.len())..];
    let mut values = match h.encoding {
        Encoding::Ascii => Values::Ascii(
            std::str::from_utf8(body)
                .map_err(|_| damaged("text data is not text"))?
                .split_ascii_whitespace(),
        ),
        Encoding::Little | Encoding::Big => Values::Binary {
            bytes: body,
            at: 0,
            big: h.encoding == Encoding::Big,
        },
    };
    let points = h
        .elements
        .iter()
        .find(|e| e.name == "vertex")
        .map_or(0, |e| e.count);
    let faces = h
        .elements
        .iter()
        .find(|e| e.name == "face")
        .map_or(0, |e| e.count);
    let mut mesh = RawMesh::with_capacity(name, points, faces, 3);
    let mut dropped = Vec::new();
    let mut corners = Vec::new();
    let k = mm_per_unit;
    for element in &h.elements {
        let props = &element.properties;
        let find = |n: &str| props.iter().position(|p| p.name == n);
        match element.name.as_str() {
            "vertex" => {
                let (Some(x), Some(y), Some(z)) = (find("x"), find("y"), find("z")) else {
                    return Err(damaged("points without x, y and z"));
                };
                let has = |names: &[&str]| props.iter().any(|p| names.contains(&p.name.as_str()));
                if has(&["red", "green", "blue", "r", "g", "b"]) {
                    dropped.push("colours");
                }
                if has(&["s", "t", "u", "v", "texture_u", "texture_v"]) {
                    dropped.push("UVs");
                }
                let mut p = [0.0f64; 3];
                for _ in 0..element.count {
                    for (i, prop) in props.iter().enumerate() {
                        let value = read_property(&mut values, prop)?;
                        let axis = [x, y, z].iter().position(|&a| a == i);
                        if let Some(axis) = axis {
                            p[axis] = value;
                        }
                    }
                    mesh.add_vertex(p.map(|v| (v * k) as f32));
                }
            }
            "face" => {
                let list = find("vertex_indices").or_else(|| find("vertex_index"));
                if props.iter().any(|p| p.name == "texcoord") {
                    dropped.push("UVs");
                }
                for f in 0..element.count {
                    for (i, prop) in props.iter().enumerate() {
                        if Some(i) == list {
                            let Some(count_kind) = prop.list else {
                                return Err(damaged("face corners are not a list"));
                            };
                            let n = values.next(count_kind)? as usize;
                            corners.clear();
                            for _ in 0..n {
                                corners.push(values.next(prop.kind)?);
                            }
                            let count = mesh.vertex_count() as f64;
                            if corners.iter().any(|&c| c < 0.0 || c >= count) {
                                return Err(damaged(format!("face {f}: no such point")));
                            }
                            let index: Vec<u32> = corners.iter().map(|&c| c as u32).collect();
                            // Faces of fewer than three corners are left out.
                            mesh.add_face(&index);
                        } else {
                            read_property(&mut values, prop)?;
                        }
                    }
                }
            }
            _ => {
                for _ in 0..element.count {
                    for prop in props {
                        read_property(&mut values, prop)?;
                    }
                }
            }
        }
    }
    if mesh.vertex_count() == 0 {
        return Err(damaged("no points found"));
    }
    let mut once = Vec::new();
    for d in dropped {
        if !once.contains(&d) {
            once.push(d);
        }
    }
    Ok(Opened {
        mesh,
        dropped: once,
        blend: None,
        collapsed: 0,
    })
}

/// Reads one property's value (a list's last value), so the data is read
/// past it.
fn read_property(values: &mut Values<'_>, prop: &Property) -> Result<f64, FileError> {
    match prop.list {
        None => values.next(prop.kind),
        Some(count) => {
            let n = values.next(count)? as usize;
            let mut last = 0.0;
            for _ in 0..n {
                last = values.next(prop.kind)?;
            }
            Ok(last)
        }
    }
}

/// `mesh` as a binary little-endian PLY, in file units of `mm_per_unit`
/// millimetres.
pub fn write_ply(mesh: &RawMesh, mm_per_unit: f64) -> Vec<u8> {
    let k = 1.0 / mm_per_unit;
    let faces = mesh.face_count();
    // A face past 255 corners needs a wider count than the usual uchar.
    let wide = (0..faces).any(|f| mesh.face(f).len() > 255);
    let header = format!(
        "ply\nformat binary_little_endian 1.0\ncomment Written by SculptWerks: {}\n\
         element vertex {}\nproperty float x\nproperty float y\nproperty float z\n\
         element face {faces}\nproperty list {} int vertex_indices\nend_header\n",
        mesh.name.replace('\n', " "),
        mesh.vertex_count(),
        if wide { "uint" } else { "uchar" },
    );
    let corners: usize = (0..faces).map(|f| mesh.face(f).len()).sum();
    let mut out = Vec::with_capacity(header.len() + mesh.vertex_count() * 12 + faces + corners * 4);
    out.extend_from_slice(header.as_bytes());
    for p in mesh.positions() {
        for v in p {
            out.extend_from_slice(&((f64::from(*v) * k) as f32).to_le_bytes());
        }
    }
    for f in 0..faces {
        let c = mesh.face(f);
        if wide {
            out.extend_from_slice(&(c.len() as u32).to_le_bytes());
        } else {
            out.push(c.len() as u8);
        }
        for i in c {
            out.extend_from_slice(&(*i as i32).to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files_keep_quads_and_skip_what_is_not_kept() {
        let text = "ply\r\nformat ascii 1.0\r\ncomment made by hand\r\n\
            element vertex 4\r\nproperty float x\r\nproperty float y\r\nproperty float z\r\n\
            property uchar red\r\nproperty uchar green\r\nproperty uchar blue\r\n\
            element face 1\r\nproperty list uchar int vertex_indices\r\n\
            element edge 1\r\nproperty int vertex1\r\nproperty int vertex2\r\n\
            end_header\r\n\
            0 0 0 255 0 0\n1 0 0 0 255 0\n1 1 0 0 0 255\n0 1 0.5 9 9 9\n\
            4 0 1 2 3\n0 1\n";
        let o = parse_ply(text.as_bytes(), "t".into(), 1000.0).unwrap();
        assert_eq!(o.mesh.vertex_count(), 4);
        assert_eq!(o.mesh.face(0), [0, 1, 2, 3]);
        assert_eq!(o.mesh.positions()[3], [0.0, 1000.0, 500.0]);
        assert_eq!(o.dropped, ["colours"]);
    }

    #[test]
    fn big_endian_doubles_and_short_counts_read() {
        let mut b = b"ply\nformat binary_big_endian 1.0\nelement vertex 3\n\
            property double x\nproperty double y\nproperty double z\n\
            element face 1\nproperty list ushort uint vertex_indices\nend_header\n"
            .to_vec();
        for v in [0.0f64, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.extend_from_slice(&3u16.to_be_bytes());
        for i in [0u32, 1, 2] {
            b.extend_from_slice(&i.to_be_bytes());
        }
        let o = parse_ply(&b, "t".into(), 1.0).unwrap();
        assert_eq!(o.mesh.positions()[2], [0.0, 3.0, 0.0]);
        assert_eq!(o.mesh.face(0), [0, 1, 2]);
        assert!(o.dropped.is_empty());
    }

    #[test]
    fn points_only_and_bad_faces() {
        let points = "ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\n\
            property float y\nproperty float z\nend_header\n1 2 3\n4 5 6\n";
        let o = parse_ply(points.as_bytes(), "p".into(), 1.0).unwrap();
        assert_eq!((o.mesh.vertex_count(), o.mesh.face_count()), (2, 0));
        let bad = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\n\
            property float y\nproperty float z\nelement face 1\n\
            property list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 7\n";
        assert!(parse_ply(bad.as_bytes(), "b".into(), 1.0).is_err());
        assert!(parse_ply(b"solid x", "s".into(), 1.0).is_err());
    }

    #[test]
    fn written_files_read_back() {
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let back = parse_ply(&write_ply(&m, 10.0), "b".into(), 10.0)
            .unwrap()
            .mesh;
        assert_eq!(back.face_count(), m.face_count());
        assert_eq!(back.face(0), m.face(0));
        for (a, b) in back.positions().iter().zip(m.positions()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4);
            }
        }
    }
}
