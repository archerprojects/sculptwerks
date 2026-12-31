//! SculptWerks — the brush library | v0.0.53 | Sunday 20 December 2026
//!
//! Brushes kept as assets (production notes §4.2; Overwatch, Saturday 14
//! November 2026): a folder of presets, each a `.toml` file holding a name,
//! its brush and the brush's settings (tip, falloff and all), in the data
//! folder (`brushes/`); and its tips, PNG alphas and OpenEXR vector maps,
//! in `brushes/alphas/`, put there by the user.
//!
//! One preset per brush ships built in (each brush's own settings, not
//! files), and the alphas made in code (`alpha.rs`); nothing is copied from
//! another program (production notes §2 item 4).

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::alpha::{self, Tip};
use crate::settings::{BrushKind, BrushSettings};

/// A brush kept by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    /// Its name.
    pub name: String,
    /// The brush, by its name.
    pub brush: String,
    /// The brush's settings.
    pub settings: BrushSettings,
}

impl Preset {
    /// The brush it is for, if one of those built.
    pub fn kind(&self) -> Option<BrushKind> {
        BrushKind::of(&self.brush)
    }
}

/// The library folder.
#[derive(Debug, Clone)]
pub struct Library {
    dir: PathBuf,
}

/// A name made safe for a file name.
fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Library {
    /// The library in `dir` (made when first saved to).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The presets folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The alphas folder.
    pub fn alphas_dir(&self) -> PathBuf {
        self.dir.join("alphas")
    }

    /// One preset per brush, built in.
    pub fn built_in() -> Vec<Preset> {
        BrushKind::ALL
            .iter()
            .map(|&k| Preset {
                name: k.name().to_owned(),
                brush: k.name().to_owned(),
                settings: BrushSettings::for_kind(k),
            })
            .collect()
    }

    /// The presets saved, by name.
    pub fn saved(&self) -> Vec<Preset> {
        let mut out: Vec<Preset> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .filter_map(|t| toml::from_str::<Preset>(&t).ok())
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        let stem = file_name(name);
        if stem.is_empty() {
            return Err("No Name".into());
        }
        Ok(self.dir.join(format!("{stem}.toml")))
    }

    // Serialize the name check and publication across running instances.
    fn lock(&self) -> Result<File, String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let dir = File::open(&self.dir).map_err(|e| e.to_string())?;
        dir.try_lock().map_err(|e| e.to_string())?;
        Ok(dir)
    }

    fn existing(path: &Path, name: &str) -> Result<Option<Preset>, String> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
            Ok(m) if !m.is_file() => return Err("Not A Preset File".into()),
            Ok(_) => {}
        }
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let preset: Preset = toml::from_str(&text).map_err(|e| e.to_string())?;
        if preset.name != name {
            return Err(format!("File Name Already Used By {}", preset.name));
        }
        Ok(Some(preset))
    }

    /// Only publish a complete preset. The staging name is outside saved().
    fn publish(path: &Path, preset: &Preset) -> Result<(), String> {
        let text = toml::to_string(preset).map_err(|e| e.to_string())?;
        let temp = path.with_file_name(format!(".preset-{}.part", std::process::id()));
        let mut file = File::create_new(&temp).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&temp, path))
            .inspect_err(|_| {
                let _ = fs::remove_file(&temp);
            })
            .map_err(|e| e.to_string())
    }

    /// Only the same display name may replace a saved preset.
    pub fn save(&self, preset: &Preset) -> Result<(), String> {
        let path = self.path(&preset.name)?;
        let _lock = self.lock()?;
        Self::existing(&path, &preset.name)?;
        Self::publish(&path, preset)
    }

    /// Publish the renamed preset before removing the original.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        let source = self.path(from)?;
        let dest = self.path(to)?;
        let _lock = self.lock()?;
        let mut preset = Self::existing(&source, from)?.ok_or("No Such Preset")?;
        if from == to {
            return Ok(());
        }
        if source != dest && Self::existing(&dest, to)?.is_some() {
            return Err("A Preset Of That Name Exists".into());
        }
        preset.name = to.to_owned();
        Self::publish(&dest, &preset)?;
        if source != dest
            && let Err(e) = fs::remove_file(&source)
        {
            // The original is still present. Roll back only our new file.
            let _ = fs::remove_file(&dest);
            return Err(e.to_string());
        }
        Ok(())
    }

    /// Delete only a preset whose stored name matches the requested name.
    pub fn delete(&self, name: &str) -> Result<(), String> {
        let path = self.path(name)?;
        let _lock = self.lock()?;
        Self::existing(&path, name)?.ok_or("No Such Preset")?;
        fs::remove_file(path).map_err(|e| e.to_string())
    }

    /// Every tip by name: the alphas made in code, the vector maps made in
    /// code, then the files in the alphas folder.
    pub fn tips(&self) -> Vec<String> {
        let mut files: Vec<String> = std::fs::read_dir(self.alphas_dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "exr"))
            })
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        files.sort();
        alpha::MADE
            .iter()
            .chain(alpha::MADE_VECTOR.iter())
            .map(|s| (*s).to_owned())
            .chain(files)
            .collect()
    }

    /// Tip `name`: made in code, or read from the alphas folder.
    pub fn tip(&self, name: &str) -> Result<Tip, String> {
        if let Some(t) = alpha::made(name) {
            return Ok(t);
        }
        alpha::read(&self.alphas_dir().join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_save_rename_and_delete() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-library-{}", std::process::id()));
        let lib = Library::new(dir.clone());
        assert_eq!(Library::built_in().len(), BrushKind::ALL.len());
        assert!(lib.saved().is_empty());
        let mut s = BrushSettings::for_kind(BrushKind::ClayStrips);
        s.radius_px = 77.0;
        s.alpha = "Rings".into();
        let p = Preset {
            name: "My Strips".into(),
            brush: "Clay Strips".into(),
            settings: s,
        };
        lib.save(&p).unwrap();
        assert_eq!(lib.saved(), vec![p.clone()]);
        assert_eq!(lib.saved()[0].kind(), Some(BrushKind::ClayStrips));
        lib.rename("My Strips", "Wide/Strips").unwrap();
        let back = lib.saved();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, "Wide/Strips");
        lib.delete("Wide/Strips").unwrap();
        assert!(lib.saved().is_empty());
        assert!(
            lib.save(&Preset {
                name: " ".into(),
                ..p
            })
            .is_err()
        );
        // Tips: the made alphas and vector maps, then files in the folder.
        let made: Vec<&str> = alpha::MADE
            .iter()
            .chain(&alpha::MADE_VECTOR)
            .copied()
            .collect();
        assert_eq!(lib.tips(), made);
        assert!(lib.tip("Noise").is_ok());
        assert!(lib.tip("Horn").is_ok_and(|t| t.is_vector()));
        assert!(lib.tip("missing.png").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_renames_and_normalized_collisions_preserve_both_presets() {
        let dir =
            std::env::temp_dir().join(format!("sculptwerks-collisions-{}", std::process::id()));
        let lib = Library::new(dir.clone());
        let mut p = Library::built_in().remove(0);
        p.name = "Original".into();
        lib.save(&p).unwrap();
        p.name = "Wide/Strips".into();
        lib.save(&p).unwrap();
        let before = lib.saved();
        lib.rename("Original", "Original").unwrap();
        assert_eq!(lib.saved(), before);
        for name in ["Wide/Strips", "Wide_Strips", " ", &"x".repeat(300)] {
            assert!(lib.rename("Original", name).is_err());
            assert_eq!(lib.saved(), before);
        }
        p.name = "Wide_Strips".into();
        assert!(lib.save(&p).is_err());
        assert!(lib.delete(&p.name).is_err());
        assert_eq!(lib.saved(), before);
        lib.rename("Wide/Strips", "Wide_Strips").unwrap();
        assert_eq!(lib.saved()[1], p);
        p.settings.radius_px = 123.0;
        lib.save(&p).unwrap();
        assert_eq!(lib.saved()[1], p);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn blocked_staging_preserves_existing_settings_and_source() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-staging-{}", std::process::id()));
        let lib = Library::new(dir.clone());
        let mut p = Library::built_in().remove(0);
        lib.save(&p).unwrap();
        let before = lib.saved();
        let block = dir.join(format!(".preset-{}.part", std::process::id()));
        fs::create_dir(&block).unwrap();
        p.settings.radius_px += 1.0;
        assert!(lib.save(&p).is_err());
        assert!(lib.rename(&p.name, "New").is_err());
        assert_eq!(lib.saved(), before);
        assert!(block.is_dir());
        fs::remove_dir_all(dir).unwrap();
    }
}
