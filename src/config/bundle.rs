//! Versioned bundle of preferences and user libraries.
//!
//! A bundle carries [`AppPreferences`], [`ProfileLibrary`], [`ArtLibrary`] and
//! [`MachineLibrary`] as one file. It is validated completely before it is
//! applied, written atomically, and rejected with a readable error when the
//! file is corrupt or incompatible.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::art_library::ArtLibrary;
use crate::config::preferences::AppPreferences;
use crate::machines::MachineLibrary;
use crate::profiles::ProfileLibrary;

pub const SCHEMA: &str = "beamburin-config-bundle";
pub const VERSION: u32 = 1;
pub const MAX_BUNDLE_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigBundle {
    pub schema: String,
    pub version: u32,
    pub preferences: AppPreferences,
    pub profiles: ProfileLibrary,
    pub art_library: ArtLibrary,
    pub machines: MachineLibrary,
}

impl ConfigBundle {
    pub fn new(
        preferences: AppPreferences,
        profiles: ProfileLibrary,
        art_library: ArtLibrary,
        machines: MachineLibrary,
    ) -> Self {
        Self {
            schema: SCHEMA.to_string(),
            version: VERSION,
            preferences,
            profiles,
            art_library,
            machines,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!(
                "unsupported config bundle schema '{}' (expected '{SCHEMA}')",
                self.schema
            ));
        }
        if self.version != VERSION {
            return Err(format!(
                "unsupported config bundle version {} (expected {VERSION})",
                self.version
            ));
        }
        self.preferences.validate()?;
        self.profiles
            .validate()
            .map_err(|error| format!("invalid profiles in config bundle: {error}"))?;
        self.art_library
            .validate()
            .map_err(|error| format!("invalid art library in config bundle: {error}"))?;
        self.machines
            .validate()
            .map_err(|error| format!("invalid machines in config bundle: {error}"))?;
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, text).map_err(|error| error.to_string())?;
        std::fs::rename(&temporary, path).map_err(|error| error.to_string())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
        if metadata.len() > MAX_BUNDLE_BYTES {
            return Err(format!(
                "The config bundle is too large ({} bytes, limit {MAX_BUNDLE_BYTES}).",
                metadata.len()
            ));
        }
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        let bundle: Self = serde_json::from_str(&text)
            .map_err(|error| format!("invalid config bundle: {error}"))?;
        bundle.validate()?;
        Ok(bundle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art_library::{ArtItem, ArtLibrary};
    use crate::config::preferences::AppPreferences;
    use crate::machines::{MachineLibrary, MachineProfile};
    use crate::profiles::ProfileLibrary;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("beamburin-bundle-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("bundle.json")
    }

    fn sample_bundle() -> ConfigBundle {
        use crate::document::{Object, Shape};

        let mut preferences = AppPreferences::default();
        preferences.general.theme = "light".to_string();
        preferences.drawing.grid_spacing_mm = 12.5;

        let mut profiles = ProfileLibrary::with_builtins();
        profiles.materials[0].name = "Bundle material".to_string();

        let mut art_library = ArtLibrary::empty();
        let obj = Object::new(
            "layer",
            Shape::Rect {
                width: 10.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        art_library
            .add_item(ArtItem::new("Box", vec![obj]))
            .unwrap();

        let mut machines = MachineLibrary::default();
        machines
            .add(MachineProfile::new("Bundle laser", 400.0, 300.0))
            .unwrap();

        ConfigBundle::new(preferences, profiles, art_library, machines)
    }

    #[test]
    fn config_bundle_round_trips() {
        let path = temp_path("roundtrip");
        let bundle = sample_bundle();
        bundle.save(&path).unwrap();
        let loaded = ConfigBundle::load(&path).unwrap();
        assert_eq!(loaded, bundle);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn corrupted_config_bundle_is_rejected_with_readable_error() {
        let path = temp_path("corrupt");
        std::fs::write(&path, "{not json").unwrap();
        let error = ConfigBundle::load(&path).unwrap_err();
        assert!(
            error.to_ascii_lowercase().contains("invalid config bundle"),
            "{error}"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn incompatible_config_bundle_is_rejected() {
        let path = temp_path("version");
        let mut bundle = sample_bundle();
        bundle.version = 999;
        bundle.save(&path).unwrap_err();
        // Write an incompatible-but-parseable payload directly.
        let text = serde_json::to_string_pretty(&serde_json::json!({
            "schema": SCHEMA,
            "version": 999,
            "preferences": AppPreferences::default(),
            "profiles": ProfileLibrary::with_builtins(),
            "art_library": ArtLibrary::empty(),
            "machines": MachineLibrary::default(),
        }))
        .unwrap();
        std::fs::write(&path, text).unwrap();
        let error = ConfigBundle::load(&path).unwrap_err();
        assert!(error.contains("version"), "{error}");
        let _ = std::fs::remove_file(path);
    }
}
