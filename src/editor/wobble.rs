//! Deterministic hand-drawn wobble applied to selected paths.

use crate::document::Shape;
use crate::geometry::wobble::{WobbleOptions, wobble_path};
use crate::geometry::{Path, Point2, Transform2};

use super::state::EditorState;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WobbleReport {
    pub objects: usize,
    pub segments: usize,
    pub bounds: Option<(Point2, Point2)>,
    pub converted_text: usize,
}

impl EditorState {
    pub fn wobble_selection(&mut self, options: WobbleOptions) -> Result<WobbleReport, String> {
        options.validate()?;
        let ids = self.selection.ids().to_vec();
        if ids.is_empty() {
            return Err("Select at least one shape to wobble".to_string());
        }
        if options.amplitude_mm == 0.0 {
            return Err("Nothing changed".to_string());
        }

        // Reuse warp target resolution: include holes, convert text to outlines.
        let (targets, texts) = self.warp_targets_for_wobble(&ids)?;
        let converted = !texts.is_empty();
        self.record_action("Wobble");
        let outlines = self.convert_wobble_texts(texts);
        let mut targets = targets;
        targets.retain(|id| !outlines.contains(id));
        targets.extend(outlines.iter().cloned());

        let mut segments = 0;
        let mut min = Point2::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut objects = 0;
        for id in &targets {
            let Some(object) = self.document.object(id) else {
                continue;
            };
            let world = object.world_path();
            let wobbled = wobble_path(&world, options)?;
            if wobbled.segments.len() > crate::geometry::warp::MAX_WARP_SEGMENTS {
                return Err(format!(
                    "The wobble exceeds the {} segment limit; simplify the selection first",
                    crate::geometry::warp::MAX_WARP_SEGMENTS
                ));
            }
            segments += wobbled.segments.len();
            for point in wobbled.flatten(0.1) {
                min.x = min.x.min(point.x);
                min.y = min.y.min(point.y);
                max.x = max.x.max(point.x);
                max.y = max.y.max(point.y);
            }
            if let Some(object) = self.document.object_mut(id) {
                object.shape = Shape::Path(wobbled);
                object.transform = Transform2::identity();
                objects += 1;
            }
        }
        if objects == 0 {
            return Err("Nothing changed".to_string());
        }
        self.selection.clear();
        for id in &targets {
            self.selection.add(id.clone());
        }
        Ok(WobbleReport {
            objects,
            segments,
            bounds: min.x.is_finite().then_some((min, max)),
            converted_text: if converted { targets.len() } else { 0 },
        })
    }

    #[allow(clippy::type_complexity)]
    fn warp_targets_for_wobble(
        &self,
        ids: &[String],
    ) -> Result<(Vec<String>, Vec<(String, Vec<Path>)>), String> {
        let mut targets = ids.to_vec();
        loop {
            let mut changed = false;
            for id in targets.clone() {
                if let Some(parent) = self
                    .document
                    .object(&id)
                    .and_then(|object| object.hole_of.clone())
                    && !targets.contains(&parent)
                {
                    targets.push(parent);
                    changed = true;
                }
                for child in &self.document.objects {
                    if child.hole_of.as_deref() == Some(id.as_str()) && !targets.contains(&child.id)
                    {
                        targets.push(child.id.clone());
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let mut paths = Vec::new();
        let mut texts = Vec::new();
        for id in &targets {
            let index = self
                .document
                .objects
                .iter()
                .position(|object| &object.id == id)
                .ok_or_else(|| format!("unknown object: {id}"))?;
            self.ensure_editable(index)?;
            let object = &self.document.objects[index];
            let world = object.world_path();
            if !world.is_empty() {
                paths.push(id.clone());
            } else if let Shape::Text(text) = &object.shape {
                texts.push((id.clone(), crate::objects::text_to_paths(text)?));
            } else {
                return Err(format!("'{}' has no outline to wobble", object.name));
            }
        }
        if paths.is_empty() && texts.is_empty() {
            return Err("Select at least one shape to wobble".to_string());
        }
        Ok((paths, texts))
    }

    fn convert_wobble_texts(&mut self, texts: Vec<(String, Vec<Path>)>) -> Vec<String> {
        let mut outlines = Vec::new();
        for (id, paths) in texts {
            let Some(object) = self.document.object(&id).cloned() else {
                continue;
            };
            self.document.remove_object(&id);
            for (index, path) in paths.into_iter().enumerate() {
                let path = path.transform(&object.transform);
                let mut outline = object.clone();
                outline.id = uuid::Uuid::new_v4().to_string();
                outline.name = format!("{} outline {}", object.name, index + 1);
                outline.shape = Shape::Path(path);
                outline.transform = Transform2::identity();
                outline.hole_of = None;
                outlines.push(outline.id.clone());
                self.document.add_object(outline);
            }
        }
        outlines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::geometry::Point2;

    fn editor_with_rect() -> (EditorState, String) {
        let mut editor = EditorState::new(Document::new("Wobble", 300.0, 200.0));
        let id = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(50.0, 40.0))
            .unwrap();
        (editor, id)
    }

    #[test]
    fn wobble_is_deterministic_and_changes_geometry() {
        let (mut a, id_a) = editor_with_rect();
        let (mut b, id_b) = editor_with_rect();
        let options = WobbleOptions {
            amplitude_mm: 0.6,
            wavelength_mm: 5.0,
            seed: 7,
        };
        let ra = a.wobble_selection(options).unwrap();
        let rb = b.wobble_selection(options).unwrap();
        assert_eq!(ra.objects, 1);
        assert_eq!(ra.bounds, rb.bounds);
        let pa = a.document.object(&id_a).unwrap().world_path().to_points();
        let pb = b.document.object(&id_b).unwrap().world_path().to_points();
        assert_eq!(pa, pb);
        let original = Path::from_points(
            &[(10.0, 10.0), (50.0, 10.0), (50.0, 40.0), (10.0, 40.0)],
            true,
        )
        .to_points();
        assert_ne!(pa, original);
    }
}
