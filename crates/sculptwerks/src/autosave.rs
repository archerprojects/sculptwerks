//! SculptWerks — autosave and crash recovery | v0.0.51 | Sunday 20 December 2026
//!
//! Unsaved work is copied to the XDG state folder at a set interval, so a
//! crash loses at most that interval's work (SD-SW-006). The copy is **the
//! whole scene as the native `.glb`** (`werks_io::native`): every object,
//! its vertex groups and locks, volume fields, origins and the material
//! profiles, written on a worker thread.
//!
//! * Each running SculptWerks is a **session** with its own id. Its copy is
//!   one of two GLB slots. The TOML manifest selects the committed slot.
//!   Adapted from MeshForge 490c337 and SketchSmith c4f1690 (adoption).
//! * The session holds an exclusive lock on `autosave/<id>.lock` while it
//!   runs. The operating system releases the lock when the process ends,
//!   however it ends, so a copy whose lock can be taken belongs to a session
//!   that crashed or was killed; a copy whose lock is held belongs to another
//!   SculptWerks that is still open, and is left alone. This works across
//!   Flatpak sandboxes, which share the state folder but not process ids.
//! * The copy is removed when the work is saved, discarded or replaced, or
//!   returns to its saved state, and on a normal quit, so only a crash
//!   leaves one behind.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use werks_mesh::scene::Scene;

/// Folder inside the state folder.
const DIR: &str = "autosave";

/// What a copy belongs to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    /// The `.glb` the work belongs to; `None` for a scene never saved.
    #[serde(default)]
    pub source: Option<PathBuf>,
    /// That file was written by a newer SculptWerks: saving over it asks.
    #[serde(default)]
    pub newer: bool,
    /// The SculptWerks version that wrote the copy.
    #[serde(default)]
    pub version: String,
}

/// A copy left behind by a session that ended without saving.
#[derive(Debug, Clone)]
pub struct Recovery {
    /// Session id.
    id: String,
    /// The copied scene.
    pub model: PathBuf,
    /// What it belongs to.
    pub meta: Meta,
    /// When the copy was written.
    pub when: SystemTime,
}

impl Recovery {
    /// The name to show: the file name it belongs to, or "Untitled".
    pub fn display_name(&self) -> String {
        self.meta
            .source
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(|| "Untitled".into(), |n| n.to_string_lossy().into_owned())
    }

    /// How long ago the copy was written, in words.
    pub fn age(&self) -> String {
        let secs = SystemTime::now()
            .duration_since(self.when)
            .unwrap_or_default()
            .as_secs();
        let (n, unit) = match secs {
            0..60 => return "Less Than A Minute Ago".into(),
            60..3600 => (secs / 60, "Minute"),
            3600..86_400 => (secs / 3600, "Hour"),
            _ => (secs / 86_400, "Day"),
        };
        format!("{n} {unit}{} Ago", if n == 1 { "" } else { "s" })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Snapshot {
    #[serde(flatten)]
    meta: Meta,
    // Pre-0.0.51 manifests always referred to the plain GLB.
    #[serde(default)]
    alternate: bool,
}

impl Snapshot {
    fn suffix(&self) -> &'static str {
        if self.alternate { "next.glb" } else { "glb" }
    }
}

/// This session's autosave state.
pub struct Autosave {
    dir: PathBuf,
    id: String,
    /// Held for the life of the session (see the module notes).
    lock: Option<File>,
    /// Whether this session's copy exists on disk, or is being written.
    written: bool,
    /// The copy being written, so a removal waits for it.
    writing: Option<JoinHandle<Result<u64, String>>>,
    adopted: Option<Recovery>,
}

impl Autosave {
    /// Starts the session: creates the folder and takes the session lock.
    /// If unavailable, the next write retries the lock.
    pub fn start(state_dir: &Path) -> Self {
        let dir = state_dir.join(DIR);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        // A count as well, so two sessions started in one millisecond by
        // one process (the tests) never share an id.
        static STARTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = format!("{stamp}-{}-{n}", std::process::id());
        let lock = fs::create_dir_all(&dir)
            .and_then(|()| File::create(dir.join(format!("{id}.lock"))))
            .and_then(|f| f.try_lock().map(|()| f).map_err(std::io::Error::other));
        let lock = match lock {
            Ok(f) => Some(f),
            Err(e) => {
                log::warn!("autosave unavailable: {e}");
                None
            }
        };
        Self {
            dir,
            id,
            lock,
            written: false,
            writing: None,
            adopted: None,
        }
    }

    fn file(&self, id: &str, ext: &str) -> PathBuf {
        self.dir.join(format!("{id}.{ext}"))
    }

    pub fn adopt(&mut self, original: Recovery) {
        self.adopted = Some(original);
    }

    pub fn is_idle(&mut self) -> bool {
        if self.pending() {
            let _ = self.wait();
        }
        !self.written && self.adopted.is_none()
    }

    pub fn pending(&self) -> bool {
        self.writing.is_some()
    }

    pub fn write(&mut self, scene: Scene, meta: Meta, revision: u64) -> Result<(), String> {
        if self.pending() {
            return Err("Autosave already running".into());
        }
        if self.lock.is_none() {
            fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
            let lock = File::create(self.file(&self.id, "lock")).map_err(|e| e.to_string())?;
            lock.try_lock().map_err(|e| e.to_string())?;
            self.lock = Some(lock);
        }
        let manifest = self.file(&self.id, "toml");
        let base = self.file(&self.id, "lock");
        self.writing = Some(
            std::thread::Builder::new()
                .spawn(move || {
                    let previous = match fs::read_to_string(&manifest) {
                        Ok(text) => {
                            Some(toml::from_str::<Snapshot>(&text).map_err(|e| e.to_string())?)
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                        Err(e) => return Err(e.to_string()),
                    };
                    let snapshot = Snapshot {
                        meta,
                        alternate: previous.as_ref().is_some_and(|old| !old.alternate),
                    };
                    let model = base.with_extension(snapshot.suffix());
                    let text = toml::to_string(&snapshot).map_err(|e| e.to_string())?;
                    let bytes =
                        werks_io::native::write_native(&scene).map_err(|e| e.to_string())?;
                    werks_io::write_atomic(&model, &bytes).map_err(|e| e.to_string())?;
                    werks_io::write_atomic(&manifest, text.as_bytes())
                        .map_err(|e| e.to_string())?;
                    if let Some(old) = previous {
                        let _ = fs::remove_file(base.with_extension(old.suffix()));
                    }
                    Ok(revision)
                })
                .map_err(|e| e.to_string())?,
        );
        self.written = true;
        Ok(())
    }

    pub fn poll(&mut self) -> Option<Result<u64, String>> {
        self.writing.as_ref()?.is_finished().then(|| self.wait())
    }

    fn wait(&mut self) -> Result<u64, String> {
        let worker = self.writing.take().expect("pending autosave");
        let result = worker
            .join()
            .unwrap_or_else(|_| Err("Autosave worker stopped".into()));
        if result.is_ok() {
            self.release_original();
        }
        result
    }

    fn release_original(&mut self) {
        if let Some(old) = self.adopted.take() {
            self.forget(&old);
        }
    }

    fn remove_files(&self, id: &str) {
        for ext in [
            "glb",
            "next.glb",
            "toml",
            "glb.part",
            "next.glb.part",
            "toml.part",
        ] {
            let _ = fs::remove_file(self.file(id, ext));
        }
    }

    /// Drain this document's worker before another scene can use its slots.
    pub fn clear(&mut self) {
        if self.pending() {
            let _ = self.wait();
        }
        self.release_original();
        if self.written {
            self.remove_files(&self.id);
            self.written = false;
        }
    }

    /// Copies left by sessions that ended without saving, newest first.
    /// Leftover locks with no copy are tidied away.
    pub fn crashed(&self) -> Vec<Recovery> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("lock") {
                continue;
            }
            let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            if id == self.id {
                continue;
            }
            // A lock we can take belongs to a session that is no longer
            // running.
            let free = File::open(&path).is_ok_and(|f| f.try_lock().is_ok());
            if !free {
                continue;
            }
            let snapshot = match fs::read_to_string(self.file(&id, "toml")) {
                Ok(text) => match toml::from_str::<Snapshot>(&text) {
                    Ok(snapshot) => snapshot,
                    Err(_) => continue,
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Snapshot::default(),
                Err(_) => continue,
            };
            let model = self.file(&id, snapshot.suffix());
            match fs::metadata(&model).and_then(|m| m.modified()) {
                Ok(when) => {
                    let meta = snapshot.meta;
                    found.push(Recovery {
                        id,
                        model,
                        meta,
                        when,
                    });
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::NotFound
                        && !self.file(&id, "toml").exists() =>
                {
                    let _ = fs::remove_file(&path);
                }
                Err(_) => continue,
            }
        }
        found.sort_by_key(|r| std::cmp::Reverse(r.when));
        found
    }

    /// Deletes a recovered or refused copy and its lock.
    pub fn forget(&self, r: &Recovery) {
        self.remove_files(&r.id);
        let _ = fs::remove_file(self.file(&r.id, "lock"));
    }

    /// Ends the session normally: removes this session's copy and lock.
    pub fn finish(&mut self) {
        self.clear();
        if self.lock.take().is_some() {
            let _ = fs::remove_file(self.file(&self.id, "lock"));
        }
    }
}

/// The autosave interval: `minutes` from the settings (0 = off). Debug
/// builds accept `SCULPTWERKS_AUTOSAVE_SECS` instead, for testing.
pub fn interval(minutes: u32) -> Option<Duration> {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("SCULPTWERKS_AUTOSAVE_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    {
        return (secs > 0).then(|| Duration::from_secs(secs));
    }
    (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::field::{FIRST_BRICK, Field, INSIDE};
    use werks_mesh::test_meshes::quad_box;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sculptwerks-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn scene() -> Scene {
        let mut s = Scene::default();
        let mut m = quad_box(20.0);
        m.name = "Part".into();
        let g = m.insert_vertex_group(0, "Rim".into());
        m.set_weight(g, 1, Some(0.5));
        s.add(m);
        s
    }

    #[test]
    fn a_live_session_is_left_alone_and_a_crashed_one_found() {
        let dir = temp("autosave");
        let mut a = Autosave::start(&dir);
        let meta = Meta {
            source: Some("/parts/part.glb".into()),
            newer: false,
            version: "test".into(),
        };
        a.write(scene(), meta.clone(), 1).unwrap();
        a.wait().unwrap();
        let b = Autosave::start(&dir);
        // A is still running: its lock is held, so B finds nothing.
        assert!(b.crashed().is_empty());
        // A ends without finishing (a crash): its lock goes with it.
        drop(a);
        let found = b.crashed();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].meta, meta);
        assert_eq!(found[0].display_name(), "part.glb");
        // The copy keeps the scene and its groups.
        let bytes = fs::read(&found[0].model).unwrap();
        let back = werks_io::native::read_native(&bytes).unwrap().scene;
        assert_eq!(back.objects.len(), 1);
        let groups = back.objects[0].mesh.vertex_groups();
        assert_eq!(groups[0].name, "Rim");
        assert_eq!(groups, scene().objects[0].mesh.compacted().vertex_groups());
        assert!(groups[0].weights.contains(&0.5));
        b.forget(&found[0]);
        assert!(b.crashed().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_copy_reopens_as_the_scene_with_its_field_and_profile() {
        let dir = temp("autosave-scene");
        let mut s = scene();
        let k = s.add_profile("Zirconia");
        s.profiles[k].max_wall_mm = Some(4.0);
        s.objects[0].profile = Some(k);
        s.objects[0].volume = Some(Box::new(Field {
            voxel: 0.25,
            origin: [-1.0, 2.0, 3.5],
            base: [-1, 0, 2],
            dims: [2, 1, 1],
            slots: vec![FIRST_BRICK, INSIDE],
            bricks: vec![[0.5f32; 512]],
        }));
        let mut a = Autosave::start(&dir);
        a.write(s.clone(), Meta::default(), 1).unwrap();
        a.wait().unwrap();
        let bytes = fs::read(a.file(&a.id, "glb")).unwrap();
        let back = werks_io::native::read_native(&bytes).unwrap().scene;
        assert_eq!(back.profiles, s.profiles);
        assert_eq!(back.objects[0].profile, Some(k));
        assert_eq!(back.objects[0].volume, s.objects[0].volume);
        a.finish();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_normal_finish_leaves_nothing() {
        let dir = temp("autosave-finish");
        let mut a = Autosave::start(&dir);
        a.write(scene(), Meta::default(), 1).unwrap();
        a.finish();
        let b = Autosave::start(&dir);
        assert!(b.crashed().is_empty());
        let left: Vec<_> = fs::read_dir(dir.join(DIR))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 1, "only B's own lock: {left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_or_discarding_removes_the_copy() {
        let dir = temp("autosave-clear");
        let mut a = Autosave::start(&dir);
        a.write(scene(), Meta::default(), 1).unwrap();
        a.clear();
        drop(a);
        let b = Autosave::start(&dir);
        assert!(b.crashed().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_handoff_keeps_legacy_copy_until_retry() {
        let dir = temp("handoff");
        let mut a = Autosave::start(&dir);
        let legacy = a.file("legacy", "glb");
        fs::write(&legacy, werks_io::native::write_native(&scene()).unwrap()).unwrap();
        fs::write(a.file("legacy", "lock"), "").unwrap();
        fs::write(a.file("legacy", "toml"), "newer = true").unwrap();
        let old = a.crashed().pop().unwrap();
        assert!(old.meta.newer);
        a.adopt(old);
        let block = a.file(&a.id, "glb.part");
        fs::create_dir(&block).unwrap();
        a.write(scene(), Meta::default(), 3).unwrap();
        assert!(a.wait().is_err());
        assert_eq!(a.crashed()[0].model, legacy);
        fs::remove_dir(block).unwrap();
        a.write(scene(), Meta::default(), 3).unwrap();
        assert_eq!(a.wait().unwrap(), 3);
        assert!(!legacy.exists());
        drop(a);
        assert_eq!(Autosave::start(&dir).crashed().len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_manifest_preserves_scene_and_source() {
        let dir = temp("manifest");
        let mut a = Autosave::start(&dir);
        let meta = Meta {
            newer: true,
            ..Default::default()
        };
        a.write(scene(), Meta::default(), 1).unwrap();
        a.wait().unwrap();
        a.write(scene(), meta.clone(), 2).unwrap();
        a.wait().unwrap();
        fs::create_dir(a.file(&a.id, "toml.part")).unwrap();
        let mut changed = scene();
        changed.add(quad_box(10.0));
        a.write(changed, Meta::default(), 3).unwrap();
        assert!(a.wait().is_err());
        drop(a);
        let b = Autosave::start(&dir);
        let r = b.crashed().pop().unwrap();
        assert_eq!(r.meta, meta);
        assert_eq!(
            werks_io::native::read_native(&fs::read(r.model).unwrap())
                .unwrap()
                .scene
                .objects
                .len(),
            1
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
