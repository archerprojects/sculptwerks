//! SculptWerks — the suite's shared extension | v0.0.27 | Tuesday 24 November 2026
//!
//! `SUITE_shared`, what the graphics suite's `.glb` files share, as the
//! suite's `SUITE_FORMAT.md` v1.0 sets it out (SD-SW-017; production notes
//! §4.7): listed in `extensionsUsed`, never in `extensionsRequired`, in three
//! places:
//!
//! * **the root:** `version` (1), the material `profiles` (every number in
//!   the format's units, `null` when blank) and `default_profile`;
//! * **each node** (one part): its `profile`, when it has its own;
//! * **each mesh:** its `locked_groups`, by name, written only when one is
//!   locked.
//!
//! A newer `version` is read as far as it is known and flagged, so the app
//! warns before saving over it. Unknown fields are ignored. Profiles are
//! carried through whether or not a part uses them (format §4).
//!
//! [`root`], [`node`] and [`mesh`] give the JSON to write; [`read`] reads a
//! document's; [`read_file`] reads a glTF or GLB file's for importing.

use serde_json::{Value, json};
use std::path::Path;
use werks_mesh::profile::{FIELDS, Profile};
use werks_mesh::raw::RawMesh;
use werks_mesh::scene::Scene;

use crate::FileError;
use crate::gltf::{MAGIC, damaged, split_glb, u32_at};

/// The extension's name.
pub const SUITE: &str = "SUITE_shared";
/// The version this build writes.
pub const VERSION: u64 = 1;

/// A document's `SUITE_shared`, read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shared {
    /// The material profiles.
    pub profiles: Vec<Profile>,
    /// The default profile, by index.
    pub default_profile: Option<usize>,
    /// Each node's own profile, by node index.
    pub node_profiles: Vec<Option<usize>>,
    /// Each mesh's locked groups' names, by mesh index.
    pub locked: Vec<Vec<String>>,
    /// The file's version is newer than this build's.
    pub newer: bool,
    /// Whether the file carried the extension at all.
    pub present: bool,
}

impl Shared {
    /// The profile the file's parts share, as one merged part takes it
    /// (format §2, "One part from many"): each mesh-bearing node's own
    /// profile, else the default; `None` if they differ or none is set.
    pub fn merged_profile(&self, doc: &Value) -> Option<usize> {
        let mut used = doc["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(_, n)| n.get("mesh").is_some())
            .map(|(i, _)| {
                self.node_profiles
                    .get(i)
                    .copied()
                    .flatten()
                    .or(self.default_profile)
            });
        let first = used.next()?;
        used.all(|p| p == first).then_some(first).flatten()
    }

    /// Every locked group's name, across the meshes.
    pub fn all_locked(&self) -> impl Iterator<Item = &str> {
        self.locked.iter().flatten().map(String::as_str)
    }
}

/// A profile as JSON: every field, blanks as `null`.
fn profile_json(p: &Profile) -> Value {
    let mut v = json!({ "name": p.name });
    for f in &FIELDS {
        v[f.key] = (f.get)(p).map_or(Value::Null, |x| json!(x));
    }
    v
}

/// A profile from JSON; a missing or non-number field is blank.
fn profile_from(v: &Value) -> Profile {
    let mut p = Profile::blank(v["name"].as_str().unwrap_or("Profile"));
    for f in &FIELDS {
        (f.set)(&mut p, v[f.key].as_f64().filter(|x| x.is_finite()));
    }
    p
}

/// Whether `scene` needs the extension: it has profiles or a locked group.
pub fn needed(scene: &Scene) -> bool {
    !scene.profiles.is_empty()
        || scene
            .objects
            .iter()
            .any(|o| o.mesh.vertex_groups().iter().any(|g| g.locked))
}

/// The root's `SUITE_shared`.
pub fn root(scene: &Scene) -> Value {
    json!({
        "version": VERSION,
        "profiles": scene.profiles.iter().map(profile_json).collect::<Vec<_>>(),
        "default_profile": scene.default_profile,
    })
}

/// A node's `SUITE_shared`, if its part has its own profile.
pub fn node(profile: Option<usize>) -> Option<Value> {
    profile.map(|k| json!({ "profile": k }))
}

/// A mesh's `SUITE_shared`, if a group of it is locked.
pub fn mesh(m: &RawMesh) -> Option<Value> {
    let locked: Vec<&str> = m
        .vertex_groups()
        .iter()
        .filter(|g| g.locked)
        .map(|g| g.name.as_str())
        .collect();
    (!locked.is_empty()).then(|| json!({ "locked_groups": locked }))
}

/// A document's `SUITE_shared`; indices out of range are dropped.
pub fn read(doc: &Value) -> Shared {
    let r = &doc["extensions"][SUITE];
    let present = r.is_object();
    let profiles: Vec<Profile> = r["profiles"]
        .as_array()
        .into_iter()
        .flatten()
        .map(profile_from)
        .collect();
    let index = |v: &Value| {
        v.as_u64()
            .map(|k| k as usize)
            .filter(|&k| k < profiles.len())
    };
    let default_profile = index(&r["default_profile"]);
    let node_profiles = doc["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| index(&n["extensions"][SUITE]["profile"]))
        .collect();
    let locked = doc["meshes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            m["extensions"][SUITE]["locked_groups"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str().map(str::to_owned))
                .collect()
        })
        .collect();
    Shared {
        newer: r["version"].as_u64().unwrap_or(1) > VERSION,
        present,
        profiles,
        default_profile,
        node_profiles,
        locked,
    }
}

/// A glTF or GLB file's JSON, for importing.
pub fn read_json(path: &Path) -> Result<Value, FileError> {
    let bytes = std::fs::read(path)?;
    let json = if bytes.len() >= 12 && u32_at(&bytes, 0) == MAGIC {
        split_glb(&bytes)?.0.to_vec()
    } else {
        bytes
    };
    serde_json::from_slice(&json).map_err(|e| damaged(format!("unreadable JSON ({e})")))
}

/// A glTF or GLB file's `SUITE_shared`, with the profile its parts share
/// when they are imported as one mesh.
pub fn read_file(path: &Path) -> Result<(Shared, Option<usize>), FileError> {
    let doc = read_json(path)?;
    let shared = read(&doc);
    let merged = shared.merged_profile(&doc);
    Ok((shared, merged))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        let mut s = Scene::default();
        let mut m = RawMesh::new("Part");
        m.add_vertex([0.0; 3]);
        let g = m.insert_vertex_group(0, "Rim".into());
        m.set_vertex_group_locked(g, true);
        m.insert_vertex_group(1, "Base".into());
        s.add(m);
        let k = s.add_profile("Zirconia");
        s.profiles[k].max_wall_mm = Some(4.0);
        s.profiles[k].shrinkage_z_pct = Some(23.5);
        s.add_profile("Blank");
        s.objects[0].profile = Some(k);
        s.default_profile = Some(1);
        s
    }

    #[test]
    fn written_as_the_format_says() {
        let s = scene();
        let r = root(&s);
        assert_eq!(r["version"], 1);
        assert_eq!(r["default_profile"], 1);
        let z = &r["profiles"][0];
        assert_eq!(z["name"], "Zirconia");
        assert_eq!(z["max_wall_mm"], 4.0);
        assert_eq!(z["shrinkage_z_pct"], 23.5);
        // Blanks are null, never left out or made up.
        assert!(z["min_wall_mm"].is_null() && z.get("min_wall_mm").is_some());
        assert!(r["profiles"][1]["max_grading_rate_pct_per_mm"].is_null());
        assert_eq!(node(Some(0)).unwrap()["profile"], 0);
        assert!(node(None).is_none());
        assert_eq!(
            mesh(&s.objects[0].mesh).unwrap()["locked_groups"],
            json!(["Rim"])
        );
        assert!(mesh(&RawMesh::new("x")).is_none());
    }

    #[test]
    fn read_back_and_merged_as_the_format_says() {
        let s = scene();
        let doc = json!({
            "extensions": { SUITE: root(&s) },
            "nodes": [ { "name": "root" },
                       { "mesh": 0, "extensions": { SUITE: { "profile": 0 } } },
                       { "mesh": 1 } ],
            "meshes": [ { "extensions": { SUITE: mesh(&s.objects[0].mesh).unwrap() } }, {} ],
        });
        let r = read(&doc);
        assert!(r.present && !r.newer);
        assert_eq!(r.profiles, s.profiles);
        assert_eq!(r.default_profile, Some(1));
        assert_eq!(r.node_profiles, vec![None, Some(0), None]);
        assert_eq!(r.all_locked().collect::<Vec<_>>(), ["Rim"]);
        // Node 1 uses Zirconia, node 2 the default: they differ.
        assert_eq!(r.merged_profile(&doc), None);
        let mut one = doc.clone();
        one["nodes"][2]["extensions"] = json!({ SUITE: { "profile": 0 } });
        assert_eq!(read(&one).merged_profile(&one), Some(0));
        // A newer version is flagged; a bad index is dropped.
        let mut newer = doc.clone();
        newer["extensions"][SUITE]["version"] = json!(2);
        newer["extensions"][SUITE]["default_profile"] = json!(9);
        let n = read(&newer);
        assert!(n.newer);
        assert_eq!(n.default_profile, None);
        assert!(!read(&json!({})).present);
    }
}
