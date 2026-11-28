#![allow(clippy::wildcard_imports)]

use super::*;

impl BeamBurinApp {
    pub(super) fn art_library_window(&mut self, ctx: &egui::Context) {
        let mut open = self.art_library_open;
        let mut changed = false;
        egui::Window::new("Art library")
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .default_size([520.0, 420.0])
            .max_height(560.0)
            .show(ctx, |ui| {
                ui.label("Reusable shapes stored in a separate file. Placing copies them into the project.");
                ui.horizontal(|ui| {
                    if ui.button("Add selection").clicked() {
                        self.art_library_add_selection();
                        changed = true;
                    }
                    if ui.button("Place in project").clicked() {
                        self.art_library_place_selected();
                    }
                });
                ui.separator();
                let mut remove_id: Option<String> = None;
                let mut select_id: Option<String> = None;
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for item in &self.art_library.items {
                        let selected = self.art_library_selected.as_deref() == Some(item.id.as_str());
                        let label = format!("{} ({} object(s))", item.name, item.objects.len());
                        let item_id = item.id.clone();
                        let resp = ui.dnd_drag_source(egui::Id::new(("art-lib", &item_id)), item_id.clone(), |ui| {
                            ui.selectable_label(selected, label)
                        }).inner;
                        if resp.clicked() {
                            select_id = Some(item_id.clone());
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Place").clicked() {
                                select_id = Some(item_id.clone());
                                ui.close();
                            }
                        });
                    }
                });
                if let Some(id) = select_id {
                    self.art_library_selected = Some(id.clone());
                    if let Some(item) = self.art_library.item(&id) {
                        self.art_library_name.clone_from(&item.name);
                    }
                }
                ui.separator();
                if let Some(id) = self.art_library_selected.clone() {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut self.art_library_name);
                        if ui.button("Rename").clicked() {
                            match self.art_library.rename_item(&id, &self.art_library_name) {
                                Ok(()) => {
                                    self.art_library_message = "Art item renamed".to_string();
                                    changed = true;
                                }
                                Err(error) => self.art_library_message = error.to_string(),
                            }
                        }
                        if ui.button("Delete").clicked() {
                            remove_id = Some(id.clone());
                        }
                    });
                } else {
                    ui.weak("Select an item to rename, delete or place it.");
                }
                if let Some(id) = remove_id {
                    match self.art_library.remove_item(&id) {
                        Ok(()) => {
                            if self.art_library_selected.as_deref() == Some(id.as_str()) {
                                self.art_library_selected = None;
                                self.art_library_name.clear();
                            }
                            self.art_library_message = "Art item deleted".to_string();
                            changed = true;
                        }
                        Err(error) => self.art_library_message = error.to_string(),
                    }
                }
                if !self.art_library_message.is_empty() {
                    ui.weak(&self.art_library_message);
                }
            });
        self.art_library_open = open;
        if changed {
            self.save_art_library();
        }
    }

    fn art_library_add_selection(&mut self) {
        let objects = self.editor.copy_selection();
        let name = if self.art_library_name.trim().is_empty() {
            format!("Art {}", self.art_library.items.len() + 1)
        } else {
            self.art_library_name.trim().to_string()
        };
        match crate::art_library::item_from_selection(name, &objects) {
            Ok(item) => {
                let id = item.id.clone();
                let item_name = item.name.clone();
                match self.art_library.add_item(item) {
                    Ok(_) => {
                        self.art_library_selected = Some(id);
                        self.art_library_name = item_name;
                        self.art_library_message = "Selection added to art library".to_string();
                    }
                    Err(error) => self.art_library_message = error.to_string(),
                }
            }
            Err(error) => self.art_library_message = error.to_string(),
        }
    }

    fn art_library_place_selected(&mut self) {
        let Some(id) = self.art_library_selected.clone() else {
            self.art_library_message = "Select an art item to place".to_string();
            return;
        };
        let point = self.cursor_doc.unwrap_or(Point2::new(20.0, 20.0));
        self.art_library_place_id_at(&id, point);
    }

    pub(super) fn art_library_place_id_at(&mut self, id: &str, point: Point2) {
        let Some(item) = self.art_library.item(id).cloned() else {
            self.art_library_message = "Selected art item no longer exists".to_string();
            return;
        };
        let layer_id = if self.editor.active_layer_id.is_empty() {
            self.editor
                .document
                .layers
                .first()
                .map(|layer| layer.id.clone())
        } else {
            Some(self.editor.active_layer_id.clone())
        };
        let Some(layer_id) = layer_id else {
            self.art_library_message = "No layer available for art placement".to_string();
            return;
        };
        let copies = item.instantiate(&layer_id, (point.x, point.y));
        self.editor.record_action("Place art");
        self.editor.selection.clear();
        for object in copies {
            let id = object.id.clone();
            self.editor.document.add_object(object);
            self.editor.selection.add(id);
        }
        self.art_library_message = format!("Placed '{}' in project", item.name);
        self.status = self.art_library_message.clone();
    }

    fn save_art_library(&mut self) {
        if let Err(error) = crate::art_library::save(&self.art_library, &self.art_library_path) {
            self.art_library_message = format!("Cannot save art library: {error}");
        }
    }
}
