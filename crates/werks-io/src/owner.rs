//! SculptWerks — the owner check | v0.0.64 | Tuesday 22 December 2026
//!
//! Which application a `.glb` belongs to (production notes §4.11): the
//! suite's applications each keep their model in an extension of their
//! own, listed in `extensionsUsed`. Opening a file holding another suite
//! application's extension asks whether to open it there or import it
//! here as meshes; a `.glb` with none is another program's.
//!
//! Only the file's 12-byte header and its JSON chunk are read, so the
//! check costs nothing on a large file.

use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::FileError;
use crate::gltf::{CHUNK_JSON, MAGIC, damaged, u32_at};
use crate::native::EXTENSION;

/// SketchSmith's model extension.
pub const SKETCHSMITH: &str = "SKETCHSMITH_model";

/// Whose a `.glb` file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// Ours: open it.
    SculptWerks,
    /// SketchSmith's: open it there, or import it here as meshes.
    SketchSmith,
    /// Another program's: import it as meshes.
    Other,
}

impl Owner {
    /// The application's name, for the question; `None` for [`Owner::Other`].
    pub fn app_name(self) -> Option<&'static str> {
        match self {
            Owner::SculptWerks => Some("SculptWerks"),
            Owner::SketchSmith => Some("SketchSmith"),
            Owner::Other => None,
        }
    }
}

/// Whose the `.glb` file at `path` is.
pub fn owner(path: &Path) -> Result<Owner, FileError> {
    let mut file = std::fs::File::open(path)?;
    let mut head = [0u8; 20];
    file.read_exact(&mut head)
        .map_err(|_| damaged("too short for a GLB file"))?;
    if u32_at(&head, 0) != MAGIC || u32_at(&head, 16) != CHUNK_JSON {
        return Err(damaged("not a GLB file"));
    }
    let len = u32_at(&head, 12) as u64;
    let mut json = Vec::new();
    file.take(len).read_to_end(&mut json)?;
    if json.len() as u64 != len {
        return Err(damaged("the JSON chunk runs past the end of the file"));
    }
    owner_of_json(&json)
}

/// Whose a `.glb` file is, from its JSON chunk.
pub fn owner_of_json(json: &[u8]) -> Result<Owner, FileError> {
    let doc: Value =
        serde_json::from_slice(json).map_err(|e| damaged(format!("unreadable JSON ({e})")))?;
    let used: Vec<&str> = doc["extensionsUsed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    Ok(if used.contains(&EXTENSION) {
        Owner::SculptWerks
    } else if used.contains(&SKETCHSMITH) {
        Owner::SketchSmith
    } else {
        Owner::Other
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::scene::Scene;

    #[test]
    fn files_are_sorted_by_their_extension() {
        let d = std::env::temp_dir().join(format!("sculptwerks-owner-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ours = d.join("ours.glb");
        std::fs::write(
            &ours,
            crate::native::write_native(&Scene::default()).unwrap(),
        )
        .unwrap();
        let plain = d.join("plain.glb");
        let box_ = werks_mesh::test_meshes::quad_box(1.0);
        std::fs::write(&plain, crate::gltf::write_glb(&box_, &[]).unwrap()).unwrap();
        let junk = d.join("junk.glb");
        std::fs::write(&junk, b"not a glb at all, not at all").unwrap();
        assert_eq!(owner(&ours).unwrap(), Owner::SculptWerks);
        assert_eq!(owner(&plain).unwrap(), Owner::Other);
        assert!(owner(&junk).is_err());
        std::fs::remove_dir_all(&d).unwrap();
        let sketch = br#"{"asset":{"version":"2.0"},"extensionsUsed":["SKETCHSMITH_model"]}"#;
        assert_eq!(owner_of_json(sketch).unwrap(), Owner::SketchSmith);
        assert_eq!(Owner::SketchSmith.app_name(), Some("SketchSmith"));
    }
}
