//! Reusable art shapes stored in a dedicated library file.
//!
//! The library is independent from the project: items are copied into the
//! document when placed, never linked. The file format is versioned and
//! validated; an invalid file is rejected before it can replace an in-memory
//! library.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::document::Object;
use crate::errors::{BeamError, Result};

/// Format version of the art library file.
pub const ART_LIBRARY_FORMAT_VERSION: u32 = 1;

/// File name inside the application data directory.
pub const LIBRARY_FILE: &str = "art_library.json";

/// One reusable shape or group of shapes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtItem {
    pub id: String,
    pub name: String,
    /// Objects stored in item-local coordinates. Document references such as
    /// layer, operation, group and hole links are cleared when the item is
    /// created and when it is placed.
    #[serde(default)]
    pub objects: Vec<Object>,
}

impl ArtItem {
    pub fn new(name: impl Into<String>, objects: Vec<Object>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            objects,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(BeamError::InvalidInput(
                "art item id must not be empty".to_string(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(BeamError::InvalidInput(
                "art item name must not be empty".to_string(),
            ));
        }
        if self.objects.is_empty() {
            return Err(BeamError::InvalidInput(
                "art item must contain at least one object".to_string(),
            ));
        }
        let mut ids = std::collections::HashSet::new();
        for object in &self.objects {
            validate_art_object(object).map_err(|error| {
                BeamError::InvalidInput(format!("art item '{}': {error}", self.name))
            })?;
            if !ids.insert(object.id.as_str()) {
                return Err(BeamError::InvalidInput(format!(
                    "art item '{}' has duplicate object id {}",
                    self.name, object.id
                )));
            }
        }
        Ok(())
    }

    /// Make a fresh copy of the item's objects, ready to insert into a document.
    ///
    /// Document-specific references are cleared. `layer_id` is set by the caller.
    pub fn instantiate(&self, layer_id: &str, offset: (f64, f64)) -> Vec<Object> {
        let mut copies = Vec::with_capacity(self.objects.len());
        let mut ids = std::collections::HashMap::with_capacity(self.objects.len());
        for source in &self.objects {
            let mut object = source.clone();
            let new_id = Uuid::new_v4().to_string();
            ids.insert(source.id.clone(), new_id.clone());
            object.id = new_id;
            object.layer_id = layer_id.to_string();
            object.operation_id = None;
            object.group_id = None;
            object.array_id = None;
            object.array_cell = None;
            object.hole_of = None;
            object.translate(offset.0, offset.1);
            copies.push(object);
        }
        for copy in &mut copies {
            let Some(parent) = copy.hole_of.clone() else {
                continue;
            };
            if let Some(new_parent) = ids.get(&parent) {
                copy.hole_of = Some(new_parent.clone());
            } else {
                copy.hole_of = None;
            }
        }
        // Rebuild hole links from original item using the id map.
        for (source, copy) in self.objects.iter().zip(copies.iter_mut()) {
            if let Some(parent) = &source.hole_of {
                copy.hole_of = ids.get(parent).cloned();
            }
        }
        copies
    }
}

/// A library of reusable art items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtLibrary {
    pub format_version: u32,
    #[serde(default)]
    pub items: Vec<ArtItem>,
}

impl Default for ArtLibrary {
    fn default() -> Self {
        Self::empty()
    }
}

impl ArtLibrary {
    pub fn empty() -> Self {
        Self {
            format_version: ART_LIBRARY_FORMAT_VERSION,
            items: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.format_version != ART_LIBRARY_FORMAT_VERSION {
            return Err(BeamError::InvalidInput(format!(
                "unsupported art library format version {} (expected {})",
                self.format_version, ART_LIBRARY_FORMAT_VERSION
            )));
        }
        let mut ids = std::collections::HashSet::new();
        for item in &self.items {
            item.validate()?;
            if !ids.insert(item.id.as_str()) {
                return Err(BeamError::InvalidInput(format!(
                    "duplicate art item id: {}",
                    item.id
                )));
            }
        }
        Ok(())
    }

    pub fn item(&self, id: &str) -> Option<&ArtItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut ArtItem> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    pub fn add_item(&mut self, item: ArtItem) -> Result<&ArtItem> {
        item.validate()?;
        if self.items.iter().any(|existing| existing.id == item.id) {
            return Err(BeamError::InvalidInput(format!(
                "duplicate art item id: {}",
                item.id
            )));
        }
        self.items.push(item);
        Ok(self.items.last().expect("item was just pushed"))
    }

    pub fn remove_item(&mut self, id: &str) -> Result<()> {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        if self.items.len() == before {
            return Err(BeamError::InvalidInput(format!("unknown art item: {id}")));
        }
        Ok(())
    }

    pub fn rename_item(&mut self, id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(BeamError::InvalidInput(
                "art item name must not be empty".to_string(),
            ));
        }
        let item = self
            .item_mut(id)
            .ok_or_else(|| BeamError::InvalidInput(format!("unknown art item: {id}")))?;
        item.name = name.to_string();
        Ok(())
    }
}

fn validate_art_object(object: &Object) -> std::result::Result<(), String> {
    if object.id.trim().is_empty() {
        return Err("object id must not be empty".to_string());
    }
    if !object.transform.is_finite() {
        return Err(format!("object {} has a non-finite transform", object.id));
    }
    object
        .shape
        .validate()
        .map_err(|e| format!("object {}: {e}", object.id))?;
    object
        .style
        .validate()
        .map_err(|e| format!("object {}: {e}", object.id))?;
    if let Some(color) = &object.color {
        if crate::color::normalize_hex_color(color).is_none() {
            return Err(format!(
                "object {} has an invalid colour: {color}",
                object.id
            ));
        }
    }
    if let Some(operation_id) = &object.operation_id {
        if operation_id.trim().is_empty() {
            return Err(format!("object {} has an empty operation id", object.id));
        }
    }
    if let Some(hole_of) = &object.hole_of {
        if hole_of.trim().is_empty() {
            return Err(format!("object {} has an empty hole reference", object.id));
        }
        if *hole_of == object.id {
            return Err(format!("object {} cannot be a hole of itself", object.id));
        }
    }
    Ok(())
}

/// Default location of the art library.
pub fn default_path() -> PathBuf {
    crate::config::paths::data_dir().join(LIBRARY_FILE)
}

/// Load the library from `path`, or an empty library when the file does not exist.
pub fn load_or_default(path: &Path) -> Result<ArtLibrary> {
    if !path.exists() {
        return Ok(ArtLibrary::empty());
    }
    let text = std::fs::read_to_string(path)?;
    let library: ArtLibrary = serde_json::from_str(&text)
        .map_err(|error| BeamError::InvalidInput(format!("invalid art library: {error}")))?;
    library.validate()?;
    Ok(library)
}

/// Save the library atomically.
pub fn save(library: &ArtLibrary, path: &Path) -> Result<()> {
    library.validate()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(library)?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)?;
    Ok(())
}

/// Build an art item from selected objects, normalizing coordinates so the
/// item's bounding box min corner is at origin.
pub fn item_from_selection(name: impl Into<String>, objects: &[Object]) -> Result<ArtItem> {
    if objects.is_empty() {
        return Err(BeamError::InvalidInput(
            "select at least one object to add to the art library".to_string(),
        ));
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    for object in objects {
        let Some((min, _)) = object.bounds() else {
            continue;
        };
        min_x = min_x.min(min.x);
        min_y = min_y.min(min.y);
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
    }
    let mut normalized = Vec::with_capacity(objects.len());
    let mut ids = std::collections::HashMap::with_capacity(objects.len());
    for source in objects {
        let mut object = source.clone();
        let new_id = Uuid::new_v4().to_string();
        ids.insert(source.id.clone(), new_id.clone());
        object.id = new_id;
        object.layer_id = String::new();
        object.operation_id = None;
        object.group_id = None;
        object.array_id = None;
        object.array_cell = None;
        object.translate(-min_x, -min_y);
        normalized.push(object);
    }
    for (source, copy) in objects.iter().zip(normalized.iter_mut()) {
        copy.hole_of = source
            .hole_of
            .as_ref()
            .and_then(|parent| ids.get(parent).cloned());
    }
    {
        let item = ArtItem::new(name, normalized);
        item.validate()?;
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Object, Shape};
    use crate::geometry::Transform2;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("beamburin-art-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join(LIBRARY_FILE)
    }

    fn sample_object() -> Object {
        let mut obj = Object::new(
            "layer",
            Shape::Rect {
                width: 10.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        obj.transform = Transform2::translate(20.0, 30.0);
        obj.operation_id = Some("op".to_string());
        obj.group_id = Some("grp".to_string());
        obj
    }

    #[test]
    fn invalid_file_does_not_corrupt_default() {
        let path = temp_path("invalid");
        std::fs::write(&path, "{not json").unwrap();
        let err = load_or_default(&path).unwrap_err();
        assert!(err.to_string().contains("invalid art library"));
        // Default remains usable and independent.
        let lib = ArtLibrary::empty();
        assert!(lib.validate().is_ok());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = temp_path("roundtrip");
        let _ = std::fs::remove_file(&path);
        let mut lib = ArtLibrary::empty();
        let item = ArtItem::new("Box", vec![sample_object()]);
        lib.add_item(item.clone()).unwrap();
        save(&lib, &path).unwrap();
        let loaded = load_or_default(&path).unwrap();
        assert_eq!(loaded, lib);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn item_from_selection_normalizes_and_clears_refs() {
        let mut a = sample_object();
        a.transform = Transform2::translate(10.0, 20.0);
        let mut b = sample_object();
        b.transform = Transform2::translate(30.0, 20.0);
        let item = item_from_selection("Two", &[a, b]).unwrap();
        assert_eq!(item.objects.len(), 2);
        for obj in &item.objects {
            assert!(obj.layer_id.is_empty());
            assert!(obj.operation_id.is_none());
            assert!(obj.group_id.is_none());
        }
        let min_x = item
            .objects
            .iter()
            .filter_map(|o| o.bounds().map(|(min, _)| min.x))
            .fold(f64::INFINITY, f64::min);
        assert!(min_x.abs() < 1e-9, "min_x={min_x}");
    }

    #[test]
    fn instantiate_assigns_layer_and_fresh_ids() {
        let item = ArtItem::new("Box", vec![sample_object()]);
        let a = item.instantiate("L1", (5.0, 7.0));
        let b = item.instantiate("L1", (5.0, 7.0));
        assert_eq!(a.len(), 1);
        assert_ne!(a[0].id, b[0].id);
        assert_eq!(a[0].layer_id, "L1");
        assert!(a[0].operation_id.is_none());
        assert!(a[0].group_id.is_none());
    }

    #[test]
    fn rename_and_delete() {
        let mut lib = ArtLibrary::empty();
        let item = ArtItem::new("Old", vec![sample_object()]);
        let id = item.id.clone();
        lib.add_item(item).unwrap();
        lib.rename_item(&id, "New").unwrap();
        assert_eq!(lib.item(&id).unwrap().name, "New");
        assert!(lib.rename_item(&id, " ").is_err());
        lib.remove_item(&id).unwrap();
        assert!(lib.item(&id).is_none());
    }
}
