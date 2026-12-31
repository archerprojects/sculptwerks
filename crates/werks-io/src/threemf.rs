//! SculptWerks — 3MF reading and writing | v0.0.4 | Friday 13 November 2026
//!
//! A 3MF package: a zip ([`crate::zip`])
//! holding the content types, the relationship to the model, and the model
//! itself, Z up, the faces as triangles.
//!
//! **Writing:** one object in millimetres, named after the mesh.
//!
//! **Reading:** the model the package's relationships point to (else
//! `3D/3dmodel.model`), in the unit it stores (millimetres when it names
//! none). Every build item is placed by its transform, through any
//! components; with no build items, every mesh object is taken as it is.
//! All of them go into one mesh named after the file, each triangle on the
//! points its object shares. Materials, colours and textures are reported
//! for the note on importing. A triangle naming a point its object does
//! not have refuses the file.

use std::fmt::Write as _;
use std::path::Path;

use werks_mesh::raw::RawMesh;

use crate::zip::{ZipWriter, read_zip};
use crate::{FileError, Opened};

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

/// `text` with the five XML specials escaped.
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The model part: `mesh` in millimetres.
fn model_xml(mesh: &RawMesh) -> String {
    let tris = mesh.triangles();
    let mut s = String::with_capacity(mesh.vertex_count() * 48 + tris.len() * 16 + 512);
    s.push_str(concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        "\n",
        r#"<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">"#,
        "\n<resources>\n"
    ));
    let _ = writeln!(
        s,
        r#"<object id="1" type="model" name="{}"><mesh><vertices>"#,
        xml_escape(&mesh.name)
    );
    for p in mesh.positions() {
        let _ = writeln!(s, r#"<vertex x="{}" y="{}" z="{}"/>"#, p[0], p[1], p[2]);
    }
    s.push_str("</vertices><triangles>\n");
    for t in tris.as_chunks::<3>().0 {
        let _ = writeln!(
            s,
            r#"<triangle v1="{}" v2="{}" v3="{}"/>"#,
            t[0], t[1], t[2]
        );
    }
    s.push_str("</triangles></mesh></object>\n</resources>\n<build><item objectid=\"1\"/></build>\n</model>\n");
    s
}

/// `mesh` as a 3MF package.
pub fn write_3mf(mesh: &RawMesh) -> Result<Vec<u8>, FileError> {
    let mut zip = ZipWriter::default();
    zip.add("[Content_Types].xml", CONTENT_TYPES.as_bytes())?;
    zip.add("_rels/.rels", RELS.as_bytes())?;
    zip.add("3D/3dmodel.model", model_xml(mesh).as_bytes())?;
    zip.finish()
}

/// Components nested deeper than this are refused, so a loop of
/// components cannot run forever.
const MAX_DEPTH: usize = 32;

/// A 3MF transform: the twelve numbers `m00 m01 m02 m10 … m32`, applied to
/// a row vector, `p' = [x y z 1] · M`.
type Transform = [f64; 12];

/// The transform that leaves points where they are.
const IDENTITY: Transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// `p` moved by `m`.
fn apply(m: &Transform, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|c| p[0] * m[c] + p[1] * m[3 + c] + p[2] * m[6 + c] + m[9 + c])
}

/// `a` then `b`.
fn then(a: &Transform, b: &Transform) -> Transform {
    let mut out = [0.0; 12];
    for row in 0..4 {
        for c in 0..3 {
            let lead = (0..3).map(|k| a[row * 3 + k] * b[k * 3 + c]).sum::<f64>();
            out[row * 3 + c] = lead + if row == 3 { b[9 + c] } else { 0.0 };
        }
    }
    out
}

/// A transform attribute, or [`IDENTITY`] without one.
fn transform(value: Option<&str>) -> Result<Transform, FileError> {
    let Some(value) = value else {
        return Ok(IDENTITY);
    };
    let numbers: Vec<f64> = value
        .split_ascii_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| FileError::Damaged(format!("transform {value}")))?;
    numbers
        .try_into()
        .map_err(|_| FileError::Damaged(format!("transform {value}")))
}

/// One object of the model: its own mesh and its components.
#[derive(Default)]
struct Object {
    id: u32,
    points: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    components: Vec<(u32, Transform)>,
}

/// One XML tag: its local name (without a namespace prefix), the text of
/// its attributes, and whether it closes an element.
struct Tag<'a> {
    name: &'a str,
    attrs: &'a str,
    closing: bool,
}

/// The tags of `text` in order; comments, declarations and text between
/// tags are passed over.
fn tags(text: &str) -> impl Iterator<Item = Tag<'_>> {
    let b = text.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let open = at + text.get(at..)?.find('<')?;
            let rest = &text[open..];
            if rest.starts_with("<!--") {
                at = open + rest.find("-->")? + 3;
                continue;
            }
            if rest.starts_with("<?") || rest.starts_with("<!") {
                at = open + rest.find('>')? + 1;
                continue;
            }
            // The tag's end: the first '>' outside quotes.
            let mut i = open + 1;
            let mut quote = 0u8;
            while i < b.len() {
                match b[i] {
                    q @ (b'"' | b'\'') if quote == 0 => quote = q,
                    q if q == quote => quote = 0,
                    b'>' if quote == 0 => break,
                    _ => {}
                }
                i += 1;
            }
            at = i + 1;
            let inner = text.get(open + 1..i)?;
            let (closing, inner) = match inner.strip_prefix('/') {
                Some(rest) => (true, rest),
                None => (false, inner),
            };
            let split = inner
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(inner.len());
            let full = &inner[..split];
            let name = full.rsplit_once(':').map_or(full, |(_, local)| local);
            return Some(Tag {
                name,
                attrs: &inner[split..],
                closing,
            });
        }
    })
}

/// The attributes in `attrs`, as name and raw value.
fn attributes(attrs: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = attrs;
    std::iter::from_fn(move || {
        let eq = rest.find('=')?;
        let name = rest[..eq].trim_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        let after = rest[eq + 1..].trim_start();
        let quote = after.chars().next()?;
        let body = &after[1..];
        let end = body.find(quote)?;
        rest = &body[end + 1..];
        Some((name, &body[..end]))
    })
}

/// Attribute `key` of `attrs`.
fn attribute<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    attributes(attrs).find(|(n, _)| *n == key).map(|(_, v)| v)
}

/// Millimetres per unit of the model's `unit` attribute.
fn unit_mm(unit: &str) -> Result<f64, FileError> {
    Ok(match unit {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        other => return Err(FileError::Damaged(format!("unit {other} unknown"))),
    })
}

/// Reads the 3MF package `path` into one mesh named after the file.
pub fn read_3mf(path: &Path) -> Result<Opened, FileError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Import".into());
    parse_3mf(&bytes, name)
}

/// Reads 3MF package `bytes` into a mesh called `name`.
fn parse_3mf(bytes: &[u8], name: String) -> Result<Opened, FileError> {
    let parts = read_zip(bytes)?;
    let part = |wanted: &str| {
        parts
            .iter()
            .find(|(n, _)| n.trim_start_matches('/').eq_ignore_ascii_case(wanted))
            .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
    };
    let target = part("_rels/.rels")
        .and_then(|rels| {
            tags(&rels)
                .filter(|t| t.name == "Relationship")
                .find(|t| attribute(t.attrs, "Type").is_some_and(|ty| ty.ends_with("/3dmodel")))
                .and_then(|t| attribute(t.attrs, "Target").map(str::to_owned))
        })
        .unwrap_or_else(|| "3D/3dmodel.model".to_owned());
    let model = part(target.trim_start_matches('/'))
        .ok_or_else(|| FileError::Damaged("no 3D model in the package".into()))?;
    parse_model(&model, name)
}

/// Reads the model part's XML `text` into a mesh called `name`.
fn parse_model(text: &str, name: String) -> Result<Opened, FileError> {
    let mut mm = 1.0;
    let mut objects: Vec<Object> = Vec::new();
    let mut current: Option<Object> = None;
    let mut items: Vec<(u32, Transform)> = Vec::new();
    let mut dropped = Vec::new();
    let mut flag = |what: &'static str| {
        if !dropped.contains(&what) {
            dropped.push(what);
        }
    };
    let number = |attrs: &str, key: &str| -> Result<f64, FileError> {
        attribute(attrs, key)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| FileError::Damaged(format!("{key} missing or not a number")))
    };
    let id = |attrs: &str, key: &str| -> Result<u32, FileError> {
        attribute(attrs, key)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| FileError::Damaged(format!("{key} missing or not a number")))
    };
    for tag in tags(text) {
        match (tag.name, tag.closing) {
            ("model", false) => {
                if let Some(unit) = attribute(tag.attrs, "unit") {
                    mm = unit_mm(unit)?;
                }
            }
            ("object", false) => {
                current = Some(Object {
                    id: id(tag.attrs, "id")?,
                    ..Object::default()
                });
                if tag.attrs.trim_end().ends_with('/') {
                    objects.extend(current.take());
                }
            }
            ("object", true) => objects.extend(current.take()),
            ("vertex", false) => {
                if let Some(o) = current.as_mut() {
                    let a = tag.attrs;
                    o.points
                        .push([number(a, "x")?, number(a, "y")?, number(a, "z")?]);
                }
            }
            ("triangle", false) => {
                if let Some(o) = current.as_mut() {
                    let a = tag.attrs;
                    o.triangles.push([id(a, "v1")?, id(a, "v2")?, id(a, "v3")?]);
                }
            }
            ("component", false) => {
                if let Some(o) = current.as_mut() {
                    let at = transform(attribute(tag.attrs, "transform"))?;
                    o.components.push((id(tag.attrs, "objectid")?, at));
                }
            }
            ("item", false) => {
                let at = transform(attribute(tag.attrs, "transform"))?;
                items.push((id(tag.attrs, "objectid")?, at));
            }
            ("basematerials", false) => flag("materials"),
            ("colorgroup", false) => flag("colours"),
            ("texture2d", false) => flag("textures"),
            ("texture2dgroup", false) => flag("UVs"),
            _ => {}
        }
    }
    if items.is_empty() {
        items = objects
            .iter()
            .filter(|o| !o.triangles.is_empty())
            .map(|o| (o.id, IDENTITY))
            .collect();
    }
    let mut mesh = RawMesh::new(name);
    for (object, at) in &items {
        place(&objects, *object, at, mm, &mut mesh, 0)?;
    }
    if mesh.face_count() == 0 {
        return Err(FileError::Damaged("no triangles found".into()));
    }
    Ok(Opened {
        mesh,
        dropped,
        blend: None,
        collapsed: 0,
    })
}

/// Adds object `id` to `mesh`, moved by `at` and scaled to millimetres by
/// `mm`, with its components below it.
fn place(
    objects: &[Object],
    id: u32,
    at: &Transform,
    mm: f64,
    mesh: &mut RawMesh,
    depth: usize,
) -> Result<(), FileError> {
    if depth > MAX_DEPTH {
        return Err(FileError::Damaged("components nested too deep".into()));
    }
    let o = objects
        .iter()
        .find(|o| o.id == id)
        .ok_or_else(|| FileError::Damaged(format!("no object {id}")))?;
    let first = mesh.vertex_count() as u32;
    for p in &o.points {
        mesh.add_vertex(apply(at, *p).map(|v| (v * mm) as f32));
    }
    let count = o.points.len() as u32;
    for t in &o.triangles {
        if t.iter().any(|&v| v >= count) {
            return Err(FileError::Damaged(format!(
                "object {id}: a triangle names no such point"
            )));
        }
        mesh.add_face(&t.map(|v| first + v));
    }
    for (child, local) in &o.components {
        place(objects, *child, &then(local, at), mm, mesh, depth + 1)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_holds_the_model_in_millimetres() {
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let parts = read_zip(&write_3mf(&m).unwrap()).unwrap();
        let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"]
        );
        let model = String::from_utf8(parts[2].1.clone()).unwrap();
        assert!(model.contains(r#"unit="millimeter""#));
        assert_eq!(model.matches("<vertex ").count(), 8);
        assert_eq!(model.matches("<triangle ").count(), 12);
        assert!(model.contains(r#"name="Quad Box""#));
        assert_eq!(xml_escape("a<&>\""), "a&lt;&amp;&gt;&quot;");
    }

    #[test]
    fn written_packages_read_back() {
        let m = werks_mesh::test_meshes::quad_box(20.0);
        let back = parse_3mf(&write_3mf(&m).unwrap(), "b".into()).unwrap();
        assert_eq!(back.mesh.face_count(), 12);
        assert_eq!(back.mesh.bounds(), m.bounds());
        assert!(back.dropped.is_empty());
    }

    #[test]
    fn units_items_and_components_place_the_parts() {
        let model = r##"<?xml version="1.0"?>
<!-- a comment with <tags> -->
<model unit="centimeter" xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02">
<resources>
<m:colorgroup id="9"><m:color color="#FF0000"/></m:colorgroup>
<object id="1" type="model"><mesh><vertices>
<vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x='0' y='1' z='0'/>
</vertices><triangles><triangle v1="0" v2="1" v3="2" pid="9" p1="0"/></triangles></mesh></object>
<object id="2" type="model"><components>
<component objectid="1" transform="1 0 0 0 1 0 0 0 1 0 0 5"/>
</components></object>
</resources>
<build><item objectid="2" transform="2 0 0 0 2 0 0 0 2 1 0 0"/></build>
</model>"##;
        let o = parse_model(model, "t".into()).unwrap();
        // (x, y, z) + (0, 0, 5), then doubled and moved 1 along x; in cm.
        assert_eq!(o.mesh.positions()[1], [30.0, 0.0, 100.0]);
        assert_eq!(o.mesh.face_count(), 1);
        assert_eq!(o.dropped, ["colours"]);
        let bad = r#"<model><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/></vertices>
<triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources></model>"#;
        assert!(parse_model(bad, "b".into()).is_err());
    }
}
