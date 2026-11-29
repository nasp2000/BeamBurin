use super::{
    AlignMode, BeamBurinApp, Command, DragState, FileMode, Icon, Key, Modifiers, PendingAction,
    Tool, Ui, boolean_icon, format_mm, icons, parse_chord, tool_help, tool_icon,
};

impl BeamBurinApp {
    pub(super) fn shortcuts(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        if ctx.text_edit_focused()
            || self.dialog.is_some()
            || self.confirm.is_some()
            || self.preferences_open
            || self.machine_wizard_open
            || self.machines_open
            || self.cuts_open
            || self.row_settings.is_some()
            || self.image_adjust.is_some()
            || self.trace_open
            || self.modal_open()
            || self.help_shortcuts_open
            || self.assistant_open
            || self.constraints_open
            || self.recipes_open
            || self.workspaces_open
            || self.interface_presets_open
            || self.external_gcode_open
            || self.doc_properties_open
            || self.regmarks_open
            || self.material_test_open
            || self.preset_import_open
            || self.text_editor_open
            || self.palette_open
            || self.export_presets_open
            || self.history_open
            || self.tour_open
            || self.licenses_open
        {
            return;
        }
        let keymap = self.preferences.shortcuts.clone();
        let mut pressed = std::collections::HashSet::new();
        ctx.input_mut(|input| {
            for command in Command::ALL {
                if let Ok((modifiers, key)) = parse_chord(keymap.chord(command)) {
                    if input.consume_key(modifiers, key) {
                        pressed.insert(command);
                    }
                }
            }
            // Fixed aliases that stay available whatever the binding is.
            if input.consume_key(Modifiers::NONE, Key::Backspace) {
                pressed.insert(Command::Delete);
            }
            if input.consume_key(Modifiers::NONE, Key::Equals) {
                pressed.insert(Command::ZoomIn);
            }
            if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Z) {
                pressed.insert(Command::Redo);
            }
        });
        if pressed.contains(&Command::CommandPalette) {
            self.palette_open = true;
            self.palette_focus = true;
            self.palette_query.clear();
        }
        if pressed.contains(&Command::New) {
            self.request(PendingAction::New);
        }
        if pressed.contains(&Command::Open) {
            self.request(PendingAction::Open);
        }
        if pressed.contains(&Command::SaveAs) {
            self.open_dialog(FileMode::SaveProject);
        } else if pressed.contains(&Command::Save) {
            self.save();
        }
        if pressed.contains(&Command::Undo) {
            self.undo();
        }
        if pressed.contains(&Command::Redo) {
            self.redo();
        }
        if pressed.contains(&Command::SelectAll) {
            self.editor.select_all();
        }
        if pressed.contains(&Command::Cut) {
            self.cut();
        }
        if pressed.contains(&Command::Copy) {
            self.copy();
        }
        if pressed.contains(&Command::Paste) {
            self.paste_from_clipboard();
        }
        if pressed.contains(&Command::Duplicate) {
            self.editor.duplicate_selection();
        }
        if pressed.contains(&Command::Delete) {
            if self.editor.is_editing_nodes() && !self.editor.node_selection.is_empty() {
                let removed = self.editor.delete_selected_nodes();
                self.status = format!("Deleted {removed} node(s)");
            } else {
                self.editor.delete_selection();
            }
        }
        if pressed.contains(&Command::Group) && self.editor.group_selection() {
            self.status = "Objects grouped".to_string();
        }
        if pressed.contains(&Command::Ungroup) && self.editor.ungroup_selection() {
            self.status = "Objects ungrouped".to_string();
        }
        if pressed.contains(&Command::Escape) {
            self.drag = None;
            if self.editor.tool == Tool::Bezier {
                self.pen_nodes.clear();
                self.pen_drag_start = None;
            }
            if self.editor.extend_path {
                self.editor.cancel_path_extension();
                self.status = "Path extension finished".to_string();
            } else if self.editor.array_edit.is_some() {
                self.editor.end_array_edit();
                self.status = "Left array editing".to_string();
            } else {
                if self.editor.is_editing_nodes() {
                    self.editor.end_node_edit();
                }
                self.editor.selection.clear();
            }
        }
        if pressed.contains(&Command::ToolSelect) {
            self.editor.tool = Tool::Select;
        }
        if pressed.contains(&Command::ToolLine) {
            self.editor.tool = Tool::Line;
        }
        if pressed.contains(&Command::ToolRectangle) {
            self.editor.tool = Tool::Rect;
        }
        if pressed.contains(&Command::ToolEllipse) {
            self.editor.tool = Tool::Ellipse;
        }
        if pressed.contains(&Command::ToolStar) {
            self.editor.tool = Tool::Star;
        }
        if pressed.contains(&Command::ToolText) {
            self.editor.tool = Tool::Text;
        }
        if pressed.contains(&Command::Preview) {
            self.open_preview();
        }
        if pressed.contains(&Command::ToggleLayers) {
            self.show_layers_panel = !self.show_layers_panel;
        }
        if pressed.contains(&Command::ToggleProperties) {
            self.show_properties_panel = !self.show_properties_panel;
        }
        if pressed.contains(&Command::Enter) && self.editor.tool == Tool::Bezier {
            self.finish_pen(false);
        }
        if pressed.contains(&Command::Fit) {
            self.needs_fit = true;
        }
        if pressed.contains(&Command::Grid) {
            self.editor.canvas.grid_visible = !self.editor.canvas.grid_visible;
        }
        if pressed.contains(&Command::PolygonTool) {
            self.editor.tool = Tool::Polygon;
        }
        if pressed.contains(&Command::PencilTool) {
            self.editor.tool = Tool::Pencil;
        }
        if pressed.contains(&Command::ZoomIn) {
            self.editor.zoom_in();
        }
        if pressed.contains(&Command::ZoomOut) {
            self.editor.zoom_out();
        }
        let step = if ctx.input(|input| input.modifiers.shift) {
            0.1
        } else {
            1.0
        };
        let editing_nodes =
            self.editor.is_editing_nodes() && !self.editor.node_selection.is_empty();
        if pressed.contains(&Command::NudgeLeft) {
            if editing_nodes {
                self.editor.nudge_selected_nodes(-step, 0.0);
            } else {
                self.editor.nudge_selection(-step, 0.0);
            }
        }
        if pressed.contains(&Command::NudgeRight) {
            if editing_nodes {
                self.editor.nudge_selected_nodes(step, 0.0);
            } else {
                self.editor.nudge_selection(step, 0.0);
            }
        }
        if pressed.contains(&Command::NudgeUp) {
            if editing_nodes {
                self.editor.nudge_selected_nodes(0.0, step);
            } else {
                self.editor.nudge_selection(0.0, step);
            }
        }
        if pressed.contains(&Command::NudgeDown) {
            if editing_nodes {
                self.editor.nudge_selected_nodes(0.0, -step);
            } else {
                self.editor.nudge_selection(0.0, -step);
            }
        }
    }

    pub(super) fn menu_bar(&mut self, ui: &mut Ui) {
        egui::Panel::top("menu_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.menu_button(icons::menu_label(ui, Icon::File, "File"), |ui| {
                if icons::button(ui, Icon::New, "New").clicked() {
                    self.request(PendingAction::New);
                    ui.close();
                }
                if icons::button(ui, Icon::Open, "Open...").clicked() {
                    self.request(PendingAction::Open);
                    ui.close();
                }
                let recent = self.preferences.general.recent_projects.clone();
                ui.add_enabled_ui(!recent.is_empty(), |ui| {
                    ui.menu_button(icons::menu_label(ui, Icon::Recover, "Recent projects"), |ui| {
                        for entry in &recent {
                            let path = std::path::PathBuf::from(entry);
                            let label = path
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or(entry);
                            if ui.button(label).on_hover_text(entry).clicked() {
                                self.recent_target = Some(path);
                                self.request(PendingAction::OpenRecent);
                                ui.close();
                            }
                        }
                    }).response.on_hover_text(crate::ui::icons::description("Recent projects"));
                });
                if icons::button(ui, Icon::Save, "Save").clicked() {
                    self.save();
                    ui.close();
                }
                if icons::button(ui, Icon::Save, "Save as...").clicked() {
                    self.open_dialog(FileMode::SaveProject);
                    ui.close();
                }
                if icons::button(ui, Icon::Save, "Save project with images...").clicked() {
                    self.open_dialog(FileMode::SaveArchive);
                    ui.close();
                }
                ui.separator();
                if icons::button(ui, Icon::Import, "Import SVG or DXF...").clicked() {
                    self.open_dialog(FileMode::ImportFile);
                    ui.close();
                }
                if icons::button(ui, Icon::Toolpaths, "Preview external G-code...").clicked()
                {
                    self.open_dialog(FileMode::PreviewGcode);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export SVG...").clicked() {
                    self.open_export_svg(false);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export DXF...").clicked() {
                    self.open_export_dxf(false);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export HPGL...").clicked() {
                    self.open_export_vector(FileMode::ExportHpgl, false);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export EPS...").clicked() {
                    self.open_export_vector(FileMode::ExportEps, false);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export PDF...").clicked() {
                    self.open_export_vector(FileMode::ExportPdf, false);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export image...").clicked() {
                    self.open_export_image(false);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export G-code...").clicked() {
                    self.open_dialog(FileMode::ExportGcode);
                    ui.close();
                }
                ui.menu_button(icons::menu_label(ui, Icon::Export, "Export selection"), |ui| {
                    let enabled = !self.editor.selection.is_empty();
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Export, "As SVG..."))
                        .clicked()
                    {
                        self.open_export_svg(true);
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Export, "As DXF..."))
                        .clicked()
                    {
                        self.open_export_dxf(true);
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Export, "As image..."))
                        .clicked()
                    {
                        self.open_export_image(true);
                        ui.close();
                    }
                    for (label, mode) in [
                        ("As PDF...", FileMode::ExportPdf),
                        ("As EPS...", FileMode::ExportEps),
                        ("As HPGL...", FileMode::ExportHpgl),
                    ] {
                        if ui
                            .add_enabled(enabled, icons::widget(ui, Icon::Export, label))
                            .clicked()
                        {
                            self.open_export_vector(mode, true);
                            ui.close();
                        }
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Export, "As G-code..."))
                        .clicked()
                    {
                        self.export_subset = true;
                        self.open_dialog(FileMode::ExportGcode);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            enabled,
                            icons::widget(
                                ui,
                                Icon::Export,
                                "As G-code at origin...",
                            ),
                        )
                        .clicked()
                    {
                        self.export_subset = true;
                        self.export_offset_origin = true;
                        self.open_dialog(FileMode::ExportGcode);
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Export selection"));
                ui.separator();
                if icons::button(ui, Icon::Page, "Document properties...").clicked() {
                    self.open_document_properties();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.current_path.is_some()
                            && self.editor.document.objects.iter().any(|object| {
                                matches!(object.shape, crate::document::Shape::Image(_))
                            }),
                        icons::widget(ui, Icon::Image, "Collect images..."),
                    )
                    .clicked()
                {
                    self.collect_images();
                    ui.close();
                }
                if icons::button(ui, Icon::Recover, "Recover project...").clicked() {
                    self.recover_next = true;
                    self.open_dialog(FileMode::OpenProject);
                    ui.close();
                }
                ui.separator();
                if icons::button(ui, Icon::Gear, "Machine profiles...").clicked() {
                    self.machines_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Exit, "Exit").clicked() {
                    self.request(PendingAction::Quit);
                    ui.close();
                }
            }).response.on_hover_text(crate::ui::icons::description("File"));
            ui.menu_button(icons::menu_label(ui, Icon::Edit, "Edit"), |ui| {
                if ui
                    .add_enabled(
                        self.editor.history.can_undo(),
                        icons::widget(ui, Icon::Undo, self.undo_label()),
                    )
                    .clicked()
                {
                    self.undo();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.editor.history.can_redo(),
                        icons::widget(ui, Icon::Redo, self.redo_label()),
                    )
                    .clicked()
                {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                let array_id = self.editor.selected_array_id();
                let editing = self.editor.array_edit.clone();
                ui.menu_button("Array", |ui| {
                    if ui
                        .add_enabled(
                            array_id.is_some() && editing.is_none(),
                            egui::Button::new("Edit Array"),
                        )
                        .clicked()
                    {
                        if let Some(id) = &array_id {
                            match self.editor.begin_array_edit(id) {
                                Ok(()) => self.status = "Editing array".to_string(),
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    let can_add = array_id.as_ref().is_some_and(|id| {
                        self.editor.document.array(id).is_some_and(|array| {
                            self.editor
                                .selection
                                .ids()
                                .iter()
                                .any(|selected| !array.source_ids.contains(selected))
                        })
                    });
                    if ui
                        .add_enabled(can_add, egui::Button::new("Add to Array"))
                        .clicked()
                    {
                        if let Some(id) = &array_id {
                            let ids = self.editor.selection.ids().to_vec();
                            match self.editor.add_to_array(id, &ids) {
                                Ok(count) => {
                                    self.status = format!("Added {count} shape(s) to the array");
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            editing.is_some() && !self.editor.selection.is_empty(),
                            egui::Button::new("Remove from Array"),
                        )
                        .clicked()
                    {
                        if let Some(id) = &editing {
                            let ids = self.editor.selection.ids().to_vec();
                            match self.editor.remove_from_array(id, &ids) {
                                Ok(count) => {
                                    self.status = format!("Removed {count} shape(s) from the array");
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(array_id.is_some(), egui::Button::new("Duplicate Array"))
                        .clicked()
                    {
                        if let Some(id) = &array_id {
                            match self.editor.duplicate_array(id, 10.0, 0.0) {
                                Ok(_) => self.status = "Array duplicated".to_string(),
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(array_id.is_some(), egui::Button::new("Flatten Array"))
                        .clicked()
                    {
                        if let Some(id) = &array_id {
                            match self.editor.flatten_array(id) {
                                Ok(count) => {
                                    self.status = format!(
                                        "Array flattened: {count} objects are now independent"
                                    );
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(editing.is_some(), egui::Button::new("Exit Array"))
                        .clicked()
                    {
                        self.editor.end_array_edit();
                        self.status = "Left array editing".to_string();
                        ui.close();
                    }
                });
                ui.separator();
                if icons::button(ui, Icon::SelectAll, "Select all").clicked() {
                    self.editor.select_all();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::SelectAll, "Select none"),
                    )
                    .clicked()
                {
                    self.editor.selection.clear();
                    ui.close();
                }
                if icons::button(ui, Icon::SelectAll, "Select open shapes").clicked() {
                    self.editor.select_open_shapes();
                    ui.close();
                }
                if icons::button(ui, Icon::SelectAll, "Select all on layer").clicked() {
                    let layer = self.editor.active_layer_id.clone();
                    let count = self.editor.select_layer_objects(&layer);
                    self.status = format!("Selected {count} object(s) on the active layer");
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.editor.selection.len() == 1,
                        icons::widget(ui, Icon::SelectAll, "Select contained shapes"),
                    )
                    .clicked()
                {
                    let count = self.editor.select_contained_shapes();
                    self.status = format!("Selected {count} contained object(s)");
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Cut, "Cut"),
                    )
                    .clicked()
                {
                    self.cut();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Copy, "Copy"),
                    )
                    .clicked()
                {
                    self.copy();
                    ui.close();
                }
                if ui
                    .add_enabled(!self.clipboard.is_empty(), icons::widget(ui, Icon::Paste, "Paste"))
                    .clicked()
                {
                    self.paste();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Duplicate, "Duplicate"),
                    )
                    .clicked()
                {
                    self.editor.duplicate_selection();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Delete, "Delete"),
                    )
                    .clicked()
                {
                    self.editor.delete_selection();
                    ui.close();
                }
                if icons::button(ui, Icon::Invert, "Invert selection").clicked() {
                    let count = self.editor.invert_selection();
                    self.status = format!("Selected {count} object(s)");
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Lock, "Lock"),
                    )
                    .clicked()
                {
                    let count = self.editor.lock_selection();
                    self.status = format!("Locked {count} object(s)");
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Unlock, "Unlock"),
                    )
                    .clicked()
                {
                    let count = self.editor.unlock_selection();
                    self.status = format!("Unlocked {count} object(s)");
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(self.editor.selection.len() >= 2, icons::widget(ui, Icon::Group, "Group"))
                    .clicked()
                {
                    self.editor.group_selection();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !self.editor.selection.is_empty(),
                        icons::widget(ui, Icon::Ungroup, "Ungroup"),
                    )
                    .clicked()
                {
                    self.editor.ungroup_selection();
                    ui.close();
                }
                ui.separator();
                ui.menu_button("Image", |ui| {
                    let image_id = self.editor.selection.ids().iter().find_map(|id| {
                        self.editor
                            .document
                            .object(id)
                            .filter(|object| {
                                matches!(object.shape, crate::document::Shape::Image(_))
                            })
                            .map(|_| id.clone())
                    });
                    let shapes = self.editor.selection.ids().to_vec();
                    if ui
                        .add_enabled(
                            image_id.is_some() && shapes.len() >= 2,
                            egui::Button::new("Apply Mask to Image"),
                        )
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.apply_image_mask(id, &shapes, true, false) {
                                Ok(report) => {
                                    self.status = format!(
                                        "Applied the mask to the image from {} shape(s)",
                                        report.paths
                                    );
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(image_id.is_some(), egui::Button::new("Remove Mask from Image"))
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.remove_image_mask(id) {
                                Ok(_) => self.status = "Removed the image mask".to_string(),
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            image_id.is_some() && shapes.len() >= 2,
                            egui::Button::new("Crop Image"),
                        )
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.crop_image_to_shapes(id, &shapes) {
                                Ok(report) => {
                                    self.status = format!(
                                        "Cropped to {:.1} x {:.1} mm",
                                        report.width_mm, report.height_mm
                                    );
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            image_id.is_some() && shapes.len() >= 2,
                            egui::Button::new("Apply Crop Path to Image"),
                        )
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.apply_image_crop_path(id, &shapes) {
                                Ok(report) => {
                                    self.status = format!(
                                        "Applied crop path from {} shape(s)",
                                        report.paths
                                    );
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(image_id.is_some(), egui::Button::new("Remove Crop Path from Image"))
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.remove_image_crop_path(id) {
                                Ok(_) => self.status = "Removed the crop path".to_string(),
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(image_id.is_some(), egui::Button::new("Flatten Image Crop"))
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.flatten_image_crop(id) {
                                Ok(path) => {
                                    self.status = format!("Flattened crop to {path}");
                                }
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(image_id.is_some(), egui::Button::new("Trace image..."))
                        .on_hover_text(
                            "Convert the image into outlines or centreline paths with options",
                        )
                        .clicked()
                    {
                        self.open_trace_image(image_id.clone());
                        ui.close();
                    }
                    if ui
                        .button("Trace images...")
                        .on_hover_text("Trace several image files with the same settings")
                        .clicked()
                    {
                        self.open_trace_batch();
                        ui.close();
                    }
                    if ui
                        .add_enabled(image_id.is_some(), egui::Button::new("Remove Crop from Image"))
                        .clicked()
                    {
                        if let Some(id) = &image_id {
                            match self.editor.remove_image_crop(id) {
                                Ok(_) => self.status = "Removed the crop".to_string(),
                                Err(error) => self.status = error,
                            }
                        }
                        ui.close();
                    }
                });
            }).response.on_hover_text(crate::ui::icons::description("Edit"));
            ui.menu_button(icons::menu_label(ui, Icon::Draw, "Draw"), |ui| {
                for (tool, icon, label) in [
                    (Tool::Select, Icon::Select, "Selection"),
                    (Tool::Line, Icon::Line, "Line"),
                    (Tool::Rect, Icon::Rectangle, "Rectangle"),
                    (Tool::Ellipse, Icon::Ellipse, "Ellipse"),
                    (Tool::Polygon, Icon::Polygon, "Polygon"),
                    (Tool::Star, Icon::Star, "Star"),
                    (Tool::Text, Icon::Text, "Text"),
                    (Tool::Measure, Icon::Measure, "Measure"),
                    (Tool::Bezier, Icon::Bezier, "Bézier"),
                    (Tool::Pencil, Icon::Freehand, "Freehand"),
                ] {
                    if icons::selectable(ui, self.editor.tool == tool, icon, label).clicked() {
                        self.editor.tool = tool;
                        ui.close();
                    }
                }
                ui.separator();
                if icons::button(ui, Icon::Text, "Barcode...").clicked() {
                    self.barcode_open = true;
                    ui.close();
                }
            }).response.on_hover_text(crate::ui::icons::description("Draw"));
            ui.menu_button(icons::menu_label(ui, Icon::Operations, "Operations"), |ui| {
                if icons::button(ui, Icon::Intersections, "Registration marks...").clicked() {
                    self.regmarks_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Image, "Art library...").clicked() {
                    self.art_library_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::GridArray, "Material test...").clicked() {
                    self.material_test_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Layers, "Cuts / Layers...").clicked() {
                    self.open_cuts();
                    ui.close();
                }
                if icons::button(ui, Icon::Gear, "Parameters...").clicked() {
                    self.open_parameters();
                    ui.close();
                }
                if icons::button(ui, Icon::Join, "Constraints...").clicked() {
                    self.open_constraints();
                    ui.close();
                }
                if icons::button(ui, Icon::Plus, "New operation").clicked() {
                    let id = self.editor.add_operation(
                        format!(
                            "Operation {}",
                            self.editor.document.operations.len() + 1
                        ),
                        crate::operations::OperationType::OutlineCutting,
                    );
                    self.active_operation = Some(id);
                    ui.close();
                }
                if icons::button(ui, Icon::Compare, "Compare operations...").clicked() {
                    self.operations_compare_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Play, "Preview and G-code...").clicked() {
                    self.open_preview();
                    ui.close();
                }
                if icons::button(ui, Icon::Clock, "Estimate duration").clicked() {
                    match crate::gcode::render_report(
                        &self.editor.document,
                        &crate::gcode::JobOptions::default(),
                    ) {
                        Ok(report) => {
                            self.status = format!(
                                "Paths: {} - {:.1} s estimated",
                                report.paths, report.seconds
                            );
                        }
                        Err(error) => self.status = format!("Estimate failed: {error}"),
                    }
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.active_operation.is_some(),
                        icons::widget(ui, Icon::Duplicate, "Duplicate operation"),
                    )
                    .clicked()
                {
                    if let Some(operation) = self.active_operation.clone() {
                        if let Some(copy) = self.editor.duplicate_operation(&operation) {
                            self.active_operation = Some(copy);
                            self.status = "Operation duplicated".to_string();
                        }
                    }
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.active_operation.is_some(),
                        icons::widget(ui, Icon::Layers, "Assign operation to layer"),
                    )
                    .clicked()
                {
                    if let Some(operation) = self.active_operation.clone() {
                        let layer = self.editor.active_layer_id.clone();
                        let changed = self
                            .editor
                            .assign_operation_to_layer(&layer, Some(&operation));
                        self.status =
                            format!("Assigned operation to {changed} layer object(s)");
                    }
                    ui.close();
                }
            }).response.on_hover_text(crate::ui::icons::description("Operations"));
            ui.menu_button(icons::menu_label(ui, Icon::Materials, "Materials and profiles"), |ui| {
                if icons::button(ui, Icon::Materials, "Materials and operations...").clicked() {
                    self.profiles_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Materials, "Recipes...").clicked() {
                    self.recipes_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Import, "Import profiles...").clicked() {
                    self.open_dialog(FileMode::ImportProfiles);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export profiles...").clicked() {
                    self.open_dialog(FileMode::ExportProfiles);
                    ui.close();
                }
                ui.separator();
                if icons::button(ui, Icon::Import, "Import configuration bundle...").clicked() {
                    self.open_dialog(FileMode::ImportConfigBundle);
                    ui.close();
                }
                if icons::button(ui, Icon::Export, "Export configuration bundle...").clicked() {
                    self.open_dialog(FileMode::ExportConfigBundle);
                    ui.close();
                }
            }).response.on_hover_text(crate::ui::icons::description("Materials and profiles"));
            ui.menu_button(icons::menu_label(ui, Icon::Arrange, "Arrange"), |ui| {
                let enabled = !self.editor.selection.is_empty();
                if ui
                    .add_enabled(enabled, icons::widget(ui, Icon::ToFront, "Bring to front"))
                    .clicked()
                {
                    let count = self.editor.bring_selection_to_front();
                    self.status = format!("Brought {count} object(s) to the front");
                    ui.close();
                }
                if ui
                    .add_enabled(enabled, icons::widget(ui, Icon::ToBack, "Send to back"))
                    .clicked()
                {
                    let count = self.editor.send_selection_to_back();
                    self.status = format!("Sent {count} object(s) to the back");
                    ui.close();
                }
                if ui
                    .add_enabled(enabled, icons::widget(ui, Icon::ToFront, "Bring forward"))
                    .clicked()
                {
                    let count = self.editor.raise_selection();
                    self.status = format!("Brought {count} object(s) forward");
                    ui.close();
                }
                if ui
                    .add_enabled(enabled, icons::widget(ui, Icon::ToBack, "Send backward"))
                    .clicked()
                {
                    let count = self.editor.lower_selection();
                    self.status = format!("Sent {count} object(s) backward");
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(enabled, icons::widget(ui, Icon::Center, "Centre on page"))
                    .clicked()
                {
                    self.editor.center_selection_on_page();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        enabled,
                        icons::widget(ui, Icon::TransformCenter, "Move to position..."),
                    )
                    .clicked()
                {
                    self.open_position();
                    ui.close();
                }
                ui.menu_button(icons::menu_label(ui, Icon::DistributeH, "Distribute"), |ui| {
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::DistributeH, "Horizontally"),
                        )
                        .clicked()
                    {
                        self.editor.distribute_selection_on_page(true);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::DistributeV, "Vertically"),
                        )
                        .clicked()
                    {
                        self.editor.distribute_selection_on_page(false);
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Distribute"));
                ui.separator();
                ui.menu_button(icons::menu_label(ui, Icon::TransformCenter, "Transform"), |ui| {
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::RotateLeft, "Rotate 90° left"))
                        .clicked()
                    {
                        self.editor.rotate_selection(std::f64::consts::FRAC_PI_2);
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::RotateRight, "Rotate 90° right"))
                        .clicked()
                    {
                        self.editor.rotate_selection(-std::f64::consts::FRAC_PI_2);
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::FlipH, "Flip horizontal"))
                        .clicked()
                    {
                        self.editor.flip_selection(true);
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::FlipV, "Flip vertical"))
                        .clicked()
                    {
                        self.editor.flip_selection(false);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::FlipH, "Mirror Across Line"),
                        )
                        .clicked()
                    {
                        match self.editor.mirror_across_line() {
                            Ok(report) => {
                                self.status = format!(
                                    "Mirrored {} shape(s) across the line",
                                    report.mirrored
                                );
                            }
                            Err(error) => self.status = error,
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::ScaleUp, "Scale up 10 %"))
                        .clicked()
                    {
                        self.editor.scale_selection(1.1, 1.1);
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::ScaleDown, "Scale down 10 %"))
                        .clicked()
                    {
                        self.editor.scale_selection(1.0 / 1.1, 1.0 / 1.1);
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            egui::Button::new("Match width"),
                        )
                        .on_hover_text(
                            "Scale the other selected objects to the width of the first one",
                        )
                        .clicked()
                    {
                        if self.editor.match_selection_size(true) {
                            self.status =
                                "Matched the width of the first selected object".to_string();
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            egui::Button::new("Match height"),
                        )
                        .on_hover_text(
                            "Scale the other selected objects to the height of the first one",
                        )
                        .clicked()
                    {
                        if self.editor.match_selection_size(false) {
                            self.status =
                                "Matched the height of the first selected object".to_string();
                        }
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button(
                        icons::menu_label(ui, Icon::TransformCenter, "Transform around"),
                        |ui| {
                            use crate::editor::state::TransformCenter;
                            for (mode, label) in [
                                (TransformCenter::Selection, "Selection centre"),
                                (TransformCenter::Page, "Page centre"),
                                (TransformCenter::Object, "Each object's centre"),
                            ] {
                                icons::selectable_value(
                                    ui,
                                    &mut self.editor.transform_center,
                                    mode,
                                    Icon::TransformCenter,
                                    label,
                                );
                            }
                        },
                    ).response.on_hover_text(crate::ui::icons::description("Transform around"));
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Recover, "Reset transforms"))
                        .clicked()
                    {
                        let count = self.editor.reset_transforms();
                        self.status = format!("Reset {count} object(s)");
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Skew, "Skew..."))
                        .clicked()
                    {
                        self.skew_open = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::GridArray, "Grid array..."))
                        .clicked()
                    {
                        self.grid_array_open = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Repeat, "Circular array..."))
                        .clicked()
                    {
                        self.circular_array_open = true;
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Transform"));
                ui.menu_button(icons::menu_label(ui, Icon::TextOutline, "Convert"), |ui| {
                    if ui
                        .add_enabled(
                            self.editor.selection.len() == 1,
                            icons::widget(ui, Icon::TextOutline, "Text to outlines"),
                        )
                        .clicked()
                    {
                        self.apply_text_outlines();
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Nodes, "Convert to path"))
                        .clicked()
                    {
                        let count = self.editor.convert_selection_to_paths();
                        self.status = format!("Converted {count} shape(s) to paths");
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Image, "Convert to bitmap"))
                        .clicked()
                    {
                        match self.editor.convert_selection_to_bitmap(300.0) {
                            Ok(id) => self.status = format!("Converted selection to bitmap ({id})"),
                            Err(err) => self.status = err.to_string(),
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Operations, "Convert to cut"))
                        .clicked()
                    {
                        let changed = self.editor.convert_selection_to_cut();
                        self.status = format!("Converted {changed} operation(s) to cut");
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Rectangle, "Corner radius..."))
                        .clicked()
                    {
                        self.open_corner_radius();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            enabled,
                            icons::widget(ui, Icon::Rectangle, "Clear corner radius"),
                        )
                        .clicked()
                    {
                        let count = self.editor.set_corner_radius(0.0);
                        self.status = format!("Squared the corners of {count} rectangle(s)");
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection.len() == 2,
                            icons::widget(ui, Icon::TextOnPath, "Fit text to path"),
                        )
                        .clicked()
                    {
                        self.apply_text_on_path();
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Convert"));
                ui.menu_button(icons::menu_label(ui, Icon::Nodes, "Paths"), |ui| {
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::Join, "Join paths"),
                        )
                        .clicked()
                    {
                        self.apply_join_paths();
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::ClosePath, "Close paths"))
                        .clicked()
                    {
                        self.apply_close_paths();
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Repeat, "Reverse path"))
                        .clicked()
                    {
                        match self.editor.reverse_paths() {
                            Ok(count) => self.status = format!("Reversed {count} path(s)"),
                            Err(error) => self.status = error,
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            enabled,
                            icons::widget(ui, Icon::Recover, "Reset start point"),
                        )
                        .clicked()
                    {
                        match self.editor.reset_start_points() {
                            Ok(count) => {
                                self.status = format!("Reset {count} start point(s)");
                            }
                            Err(error) => self.status = error,
                        }
                        ui.close();
                    }
                    ui.separator();
                    if self.editor.is_editing_nodes() {
                        if icons::button(ui, Icon::Nodes, "Exit node editing").clicked() {
                            self.editor.end_node_edit();
                            ui.close();
                        }
                        if icons::button(ui, Icon::Simplify, "Simplify path...").clicked() {
                            self.simplify_open = true;
                            ui.close();
                        }
                    } else if ui
                        .add_enabled(
                            self.editor.selection.len() == 1,
                            icons::widget(ui, Icon::Nodes, "Edit nodes"),
                        )
                        .clicked()
                    {
                        if let Some(id) = self.editor.selection.ids().first().cloned() {
                            match self.editor.begin_node_edit(&id) {
                                Ok(()) => {
                                    self.status = "Editing nodes: drag to move, double-click a segment to insert"
                                        .to_string();
                                }
                                Err(error) => {
                                    self.status = format!("Cannot edit nodes: {error}");
                                }
                            }
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.editor.selection.is_empty(),
                            icons::widget(ui, Icon::Repeat, "Repeat..."),
                        )
                        .clicked()
                    {
                        self.repeat_open = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.editor.selection.is_empty(),
                            icons::widget(ui, Icon::Nest, "Nest selection..."),
                        )
                        .clicked()
                    {
                        self.open_nest();
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Paths"));
                ui.menu_button(icons::menu_label(ui, Icon::FindDuplicates, "Find"), |ui| {
                    if icons::button(ui, Icon::FindDuplicates, "Find duplicates...").clicked() {
                        self.report_duplicates();
                        ui.close();
                    }
                    if icons::button(ui, Icon::Intersections, "Find intersections...").clicked() {
                        self.report_intersections();
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Find"));
                ui.separator();
                let can_combine = self.editor.selection.len() == 2;
                ui.menu_button(icons::menu_label(ui, Icon::Boolean, "Boolean"), |ui| {
                    use crate::geometry::BooleanOp;
                    for op in BooleanOp::all() {
                        if ui
                            .add_enabled(can_combine, icons::widget(ui, boolean_icon(op), op.label()))
                            .clicked()
                        {
                            self.apply_boolean(op);
                            ui.close();
                        }
                    }
                }).response.on_hover_text(crate::ui::icons::description("Boolean"));
                ui.menu_button(icons::menu_label(ui, Icon::BooleanUnion, "Combine"), |ui| {
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::BooleanUnion, "Weld shapes"),
                        )
                        .clicked()
                    {
                        match self.editor.weld_selection() {
                            Ok(count) => self.status = format!("Welded into {count} contour(s)"),
                            Err(error) => self.status = format!("Weld failed: {error}"),
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            enabled,
                            icons::widget(ui, Icon::OutlineStroke, "Outline stroke"),
                        )
                        .clicked()
                    {
                        self.apply_outline_stroke();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::Trim, "Trim segments"),
                        )
                        .clicked()
                    {
                        self.apply_trim();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection.len() >= 2,
                            icons::widget(ui, Icon::Trim, "Delete overlapping segments"),
                        )
                        .clicked()
                    {
                        self.apply_delete_overlaps();
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, icons::widget(ui, Icon::Offset, "Offset..."))
                        .clicked()
                    {
                        self.offset_open = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(enabled, egui::Button::new("Wobble..."))
                        .on_hover_text("Apply a deterministic hand-drawn wobble")
                        .clicked()
                    {
                        self.wobble_open = true;
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Combine"));
            }).response.on_hover_text(crate::ui::icons::description("Arrange"));
            ui.menu_button(icons::menu_label(ui, Icon::View, "View"), |ui| {
                ui.menu_button(icons::menu_label(ui, Icon::ZoomIn, "Zoom"), |ui| {
                    if icons::button(ui, Icon::ZoomIn, "Zoom in").clicked() {
                        self.editor.zoom_in();
                        ui.close();
                    }
                    if icons::button(ui, Icon::ZoomOut, "Zoom out").clicked() {
                        self.editor.zoom_out();
                        ui.close();
                    }
                    if icons::button(ui, Icon::ZoomFit, "Fit page").clicked() {
                        self.needs_fit = true;
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.editor.selection.is_empty(),
                            icons::widget(ui, Icon::ZoomSelection, "Zoom to selection"),
                        )
                        .clicked()
                    {
                        self.zoom_to_selection_request = true;
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Zoom"));
                ui.menu_button(icons::menu_label(ui, Icon::Eye, "Display"), |ui| {
                    icons::checkbox(ui, &mut self.editor.canvas.grid_visible, Icon::Grid, "Show grid");
                    if icons::checkbox(
                        ui,
                        &mut self.editor.show_selection,
                        Icon::Eye,
                        "Show selection",
                    )
                    .changed()
                    {
                        self.preferences.drawing.show_selection = self.editor.show_selection;
                    }
                    icons::checkbox(ui, &mut self.editor.show_rulers, Icon::Rulers, "Show rulers");
                    icons::checkbox(ui, &mut self.editor.guides_visible, Icon::Guides, "Show guides");
                    icons::checkbox(ui, &mut self.editor.snap_guides, Icon::Snap, "Snap to guides");
                    if icons::button(ui, Icon::Guides, "Guides...").clicked() {
                        self.guides_open = true;
                        ui.close();
                    }
                    icons::checkbox(ui, &mut self.preview_toolpaths, Icon::Toolpaths, "Show toolpaths");
                    ui.menu_button(icons::menu_label(ui, Icon::Snap, "Snapping"), |ui| {
                        icons::checkbox(ui, &mut self.editor.snap_enabled, Icon::Grid, "Grid");
                        icons::checkbox(ui, &mut self.editor.snap_nodes, Icon::Nodes, "Nodes");
                        icons::checkbox(ui, &mut self.editor.snap_endpoints, Icon::Nodes, "Endpoints");
                        icons::checkbox(ui, &mut self.editor.snap_centers, Icon::SnapCenter, "Centres");
                        icons::checkbox(ui, &mut self.editor.snap_midpoints, Icon::SnapMidpoint, "Midpoints");
                        icons::checkbox(ui, &mut self.editor.snap_intersections, Icon::Intersections, "Intersections");
                        icons::checkbox(ui, &mut self.editor.snap_limits, Icon::SnapLimits, "Object limits");
                        ui.add(
                            egui::DragValue::new(&mut self.editor.snap_step_mm)
                                .speed(0.1)
                                .range(0.1..=100.0)
                                .suffix(" mm grid"),
                        )
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::DragValue,
                                true,
                                "Grid step",
                            )
                        });
                    }).response.on_hover_text(crate::ui::icons::description("Snapping"));
                }).response.on_hover_text(crate::ui::icons::description("Display"));
                ui.menu_button(icons::menu_label(ui, Icon::Panels, "Panels"), |ui| {
                    icons::checkbox(ui, &mut self.show_layers_panel, Icon::Panels, "Layers panel (F9)");
                    icons::checkbox(ui, &mut self.show_properties_panel, Icon::Panels, "Properties panel (F10)");
                    if icons::button(ui, Icon::Panels, "Workspaces...").clicked() {
                        self.workspaces_open = true;
                        ui.close();
                    }
                    if icons::button(ui, Icon::Clock, "History...").clicked() {
                        self.history_open = true;
                        ui.close();
                    }
                }).response.on_hover_text(crate::ui::icons::description("Panels"));
                ui.separator();
                if icons::button(ui, Icon::Search, "Command palette...").clicked() {
                    self.palette_open = true;
                    self.palette_focus = true;
                    self.palette_query.clear();
                    ui.close();
                }
                if icons::button(ui, Icon::Palette, "Interface presets...").clicked() {
                    self.interface_presets_open = true;
                    ui.close();
                }
                icons::checkbox(ui, &mut self.dark_mode, Icon::DarkMode, "Dark mode");
                ui.separator();
                if icons::button(ui, Icon::Preferences, "Preferences...").clicked() {
                    self.preferences_open = true;
                    ui.close();
                }
            }).response.on_hover_text(crate::ui::icons::description("View"));
            ui.menu_button(icons::menu_label(ui, Icon::Help, "Help"), |ui| {
                if icons::button(ui, Icon::Text, "Keyboard shortcuts").clicked() {
                    self.help_shortcuts_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Info, "Show the tour").clicked() {
                    self.tour_open = true;
                    self.tour_step = 0;
                    ui.close();
                }
                if icons::button(ui, Icon::Info, "Assistant for agents...").clicked() {
                    self.assistant_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Info, "Licenses...").clicked() {
                    self.licenses_open = true;
                    ui.close();
                }
                if icons::button(ui, Icon::Info, "About BeamBurin").clicked() {
                    self.about_open = true;
                    ui.close();
                }
            }).response.on_hover_text(crate::ui::icons::description("Help"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(self.title());
            });
        });
    });
    }

    pub(super) fn tool_strip(&mut self, ui: &mut Ui) {
        egui::Panel::left("tool_strip")
        .resizable(false)
        .exact_size(56.0)
        .show(ui, |ui| {
            // A tighter vertical rhythm keeps every tool, boolean and mode
            // visible at 1280x800 without a scrollbar.
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    for tool in [
                        Tool::Select,
                        Tool::Pencil,
                        Tool::Rect,
                        Tool::Ellipse,
                        Tool::Polygon,
                        Tool::Star,
                        Tool::Line,
                        Tool::Bezier,
                        Tool::Text,
                        Tool::Measure,
                        Tool::Pan,
                    ] {
                        if icons::icon_button(
                            ui,
                            self.editor.tool == tool,
                            tool_icon(tool),
                            22.0,
                            tool.label(),
                            tool_help(tool),
                        )
                        .clicked()
                        {
                            self.editor.tool = tool;
                        }
                    }
                    ui.separator();
                    let has_selection = !self.editor.selection.is_empty();
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::Duplicate,
                        18.0,
                        "Duplicate",
                        "Duplicate the selection",
                    )
                    .clicked()
                    {
                        self.editor.duplicate_selection();
                    }
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::Delete,
                        18.0,
                        "Delete",
                        "Delete the selection",
                    )
                    .clicked()
                    {
                        self.editor.delete_selection();
                    }
                    ui.separator();
                    let two_selected = self.editor.selection.len() == 2;
                    for op in crate::geometry::BooleanOp::all() {
                        if icons::icon_button_enabled(
                            ui,
                            two_selected,
                            boolean_icon(op),
                            18.0,
                            op.label(),
                            format!("{} the two selected objects", op.label()),
                        )
                        .clicked()
                        {
                            self.apply_boolean(op);
                        }
                    }
                    ui.separator();
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::Nodes,
                        18.0,
                        "Edit nodes",
                        "Edit the nodes of one path",
                    )
                    .clicked()
                    {
                        if let Some(id) = self.editor.selection.ids().first().cloned() {
                            match self.editor.begin_node_edit(&id) {
                                Ok(()) => {
                                    self.status =
                                        "Editing nodes: drag to move, double-click a segment to insert"
                                            .to_string();
                                }
                                Err(error) => {
                                    self.status = format!("Cannot edit nodes: {error}");
                                }
                            }
                        }
                    }
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::GridArray,
                        18.0,
                        "Grid array",
                        "Copy the selection in a grid",
                    )
                    .clicked()
                    {
                        self.grid_array_open = true;
                    }
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::Repeat,
                        18.0,
                        "Circular array",
                        "Copy the selection around a circle",
                    )
                    .clicked()
                    {
                        self.circular_array_open = true;
                    }
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::TextOnPath,
                        18.0,
                        "Copy along path",
                        "Copy the selection along a path",
                    )
                    .clicked()
                    {
                        self.copy_along_path_open = true;
                    }
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::Offset,
                        18.0,
                        "Offset",
                        "Offset the selection by the radius",
                    )
                    .clicked()
                    {
                        self.offset_open = true;
                    }
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        Icon::OutlineStroke,
                        18.0,
                        "Outline stroke",
                        "Convert the stroke into an outline",
                    )
                    .clicked()
                    {
                        self.apply_outline_stroke();
                    }
                    ui.separator();
                    let radius_button = icons::icon_button(
                        ui,
                        self.pending_corner_radius.is_some(),
                        Icon::RadiusCorner,
                        18.0,
                        "Radius",
                        "Arm the radius below; the next click rounds a corner or point",
                    );
                    if radius_button.clicked() {
                        self.pending_corner_radius = Some(self.offset_distance);
                        self.status = format!(
                            "Click a corner or point to round it with a {:.1} mm radius",
                            self.offset_distance
                        );
                    }
                    ui.add(
                        egui::DragValue::new(&mut self.offset_distance)
                            .speed(0.1)
                            .range(0.1..=50.0)
                            .suffix(" mm"),
                    )
                    .labelled_by(radius_button.id)
                    .on_hover_text("Radius in millimetres");
                });
            });
        });
    }

    pub(super) fn tool_options(&mut self, ui: &mut Ui) {
        if self.editor.tool == Tool::Polygon {
            ui.add(
                egui::DragValue::new(&mut self.polygon_sides)
                    .speed(1.0)
                    .range(3..=64),
            )
            .on_hover_text("Number of sides in the new polygon");
            ui.label("sides");
        }
        if matches!(self.editor.tool, Tool::Rect | Tool::Ellipse) {
            icons::checkbox_at(ui, &mut self.exact_size, Icon::Measure, "Exact size", 18.0);
            if self.exact_size {
                ui.add(
                    egui::DragValue::new(&mut self.exact_width)
                        .speed(0.5)
                        .range(0.01..=10000.0)
                        .suffix(" mm W"),
                )
                .on_hover_text("Width of the new shape in millimetres");
                ui.add(
                    egui::DragValue::new(&mut self.exact_height)
                        .speed(0.5)
                        .range(0.01..=10000.0)
                        .suffix(" mm H"),
                )
                .on_hover_text("Height of the new shape in millimetres");
            }
        }
        if matches!(self.editor.tool, Tool::Rect | Tool::Ellipse | Tool::Line) {
            ui.weak("Shift: square/circle or 45° steps");
        }
        if self.editor.tool == Tool::Line {
            ui.checkbox(&mut self.line_angle_snap, "Snap 45°")
                .on_hover_text("Constrain every line to 45° steps without holding Shift");
        }
        if self.editor.tool == Tool::Text {
            ui.add(
                egui::DragValue::new(&mut self.text_size_mm)
                    .speed(0.5)
                    .range(1.0..=500.0)
                    .suffix(" mm"),
            )
            .on_hover_text("Font size of new text objects");
            ui.label("text size");
        }
        match self.editor.tool {
            Tool::Bezier => {
                ui.weak("Click to add nodes; Enter finishes; Escape cancels");
            }
            Tool::Measure => {
                ui.weak("Drag to measure; Shift constrains the angle");
            }
            Tool::Pencil => {
                ui.weak("Drag to draw; Arrange → Simplify path smooths it");
            }
            _ => {}
        }
        if self.editor.tool == Tool::Star {
            ui.add(
                egui::DragValue::new(&mut self.star_points)
                    .speed(1.0)
                    .range(3..=64),
            )
            .on_hover_text("Number of tips in the new star");
            ui.label("tips");
            ui.add(
                egui::Slider::new(&mut self.star_inner, 0.05..=1.0)
                    .text("inner")
                    .fixed_decimals(2),
            )
            .on_hover_text("Inner radius as a fraction of the outer radius");
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        let bar = egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.editor.history.can_undo(),
                        icons::widget_at(ui, Icon::Undo, self.undo_label(), 20.0),
                    )
                    .clicked()
                {
                    self.undo();
                }
                if ui
                    .add_enabled(
                        self.editor.history.can_redo(),
                        icons::widget_at(ui, Icon::Redo, self.redo_label(), 20.0),
                    )
                    .clicked()
                {
                    self.redo();
                }

                self.tool_options(ui);
                ui.separator();
                if icons::compact_button(ui, "-")
                    .on_hover_text("Zoom out")
                    .clicked()
                {
                    self.editor.zoom_out();
                }
                self.zoom_control(ui);
                if icons::compact_button(ui, "+")
                    .on_hover_text("Zoom in")
                    .clicked()
                {
                    self.editor.zoom_in();
                }
                if ui
                    .button("Fit")
                    .on_hover_text(crate::ui::icons::description("Fit"))
                    .clicked()
                {
                    self.needs_fit = true;
                }
                ui.separator();
                ui.checkbox(&mut self.editor.canvas.grid_visible, "Grid")
                    .on_hover_text(crate::ui::icons::description("Grid"));
                ui.checkbox(&mut self.editor.snap_enabled, "Snap")
                    .on_hover_text(crate::ui::icons::description("Snap"));
                ui.checkbox(&mut self.preview_toolpaths, "Toolpaths")
                    .on_hover_text(crate::ui::icons::description("Toolpaths"));
                ui.separator();
                if icons::button(ui, Icon::Open, "Open").clicked() {
                    self.request(PendingAction::Open);
                }
                if icons::button(ui, Icon::Save, "Save").clicked() {
                    self.save();
                }
                if icons::button(ui, Icon::Image, "Import image...").clicked() {
                    self.open_dialog(FileMode::ImportImage);
                }
                ui.separator();
                let has_selection = !self.editor.selection.is_empty();
                for (mode, icon, label) in [
                    (AlignMode::Left, Icon::AlignLeft, "Align left"),
                    (
                        AlignMode::CenterH,
                        Icon::AlignCenterH,
                        "Align centre horizontally",
                    ),
                    (AlignMode::Right, Icon::AlignRight, "Align right"),
                    (AlignMode::Top, Icon::AlignTop, "Align top"),
                    (
                        AlignMode::CenterV,
                        Icon::AlignCenterV,
                        "Align centre vertically",
                    ),
                    (AlignMode::Bottom, Icon::AlignBottom, "Align bottom"),
                ] {
                    if icons::icon_button_enabled(
                        ui,
                        has_selection,
                        icon,
                        16.0,
                        label,
                        icons::description(label),
                    )
                    .clicked()
                    {
                        self.editor.align_selection(mode);
                    }
                }
                ui.separator();
                let can_distribute = self.editor.selection.len() >= 3;
                if icons::icon_button_enabled(
                    ui,
                    can_distribute,
                    Icon::DistributeH,
                    16.0,
                    "Distribute horizontally",
                    "Space the objects evenly across",
                )
                .clicked()
                {
                    self.editor.distribute_selection(true);
                }
                if icons::icon_button_enabled(
                    ui,
                    can_distribute,
                    Icon::DistributeV,
                    16.0,
                    "Distribute vertically",
                    "Space the objects evenly down",
                )
                .clicked()
                {
                    self.editor.distribute_selection(false);
                }
            });
        });
        // Floating notices start below the menu bar and toolbar.
        self.top_chrome_bottom = bar.response.rect.bottom();
    }

    /// The fixed tool panel: options, live readout and the pending path.
    /// The fixed tool panel: options, live readout and the pending path.
    pub(super) fn tool_contents(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
        ui.label(tool_help(self.editor.tool));
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("tool_contents_scroll")
            .show(ui, |ui| {
                self.tool_options(ui);
                ui.separator();
                ui.strong("In progress");
                let drag = self.drag.clone();
                match drag {
                    Some(DragState::Draw {
                        tool, start, end, ..
                    }) => {
                        ui.monospace(tool.label());
                        ui.monospace(format!("from {:.2}, {:.2}", start.x, start.y));
                        ui.monospace(format!("to   {:.2}, {:.2}", end.x, end.y));
                        ui.weak(format!(
                            "{:.2} x {:.2} mm",
                            (end.x - start.x).abs(),
                            (end.y - start.y).abs()
                        ));
                        if ui
                            .button("Cancel drawing")
                            .on_hover_text("Discard the shape being dragged")
                            .clicked()
                        {
                            self.drag = None;
                            self.status = "Drawing cancelled".to_string();
                        }
                    }
                    Some(DragState::Marquee { start, end, .. }) => {
                        ui.monospace(format!(
                            "Marquee {:.2} x {:.2} mm",
                            (end.x - start.x).abs(),
                            (end.y - start.y).abs()
                        ));
                    }
                    Some(DragState::Sketch { points }) => {
                        ui.monospace(format!("{} freehand point(s)", points.len()));
                    }
                    Some(DragState::Move { .. } | DragState::NodeMove { .. }) => {
                        ui.weak("Dragging; release to apply.");
                    }
                    Some(_) => {
                        ui.weak("Transforming; release to apply.");
                    }
                    None => {
                        ui.weak("Nothing in progress.");
                    }
                }
                if self.editor.tool == Tool::Bezier {
                    ui.add_space(4.0);
                    ui.monospace(format!("Bézier node(s): {}", self.pen_nodes.len()));
                    ui.horizontal(|ui| {
                        let can_apply = self.pen_nodes.len() >= 2;
                        if ui
                            .add_enabled(can_apply, egui::Button::new("Apply path"))
                            .on_hover_text("Finish the path with the nodes placed so far")
                            .clicked()
                        {
                            self.finish_pen(false);
                        }
                        if ui
                            .add_enabled(
                                !self.pen_nodes.is_empty(),
                                egui::Button::new("Cancel path"),
                            )
                            .on_hover_text("Discard the nodes without creating an object")
                            .clicked()
                        {
                            self.pen_nodes.clear();
                            self.status = "Bézier path cancelled".to_string();
                        }
                    });
                }
                ui.separator();
                ui.strong("Selection");
                if let Some((min, max)) = self.editor.selected_bounds() {
                    ui.monospace(format!("{} object(s)", self.editor.selection.len()));
                    ui.weak(format!("from {:.2}, {:.2}", min.x, min.y));
                    ui.weak(format!("{:.2} x {:.2} mm", max.x - min.x, max.y - min.y));
                } else {
                    ui.weak("No selection.");
                }
            });
    }

    /// Zoom slider and percentage readout for the toolbar.
    ///
    /// The readout sits in a fixed slot so the controls after it never shift
    /// when the percentage gains or loses a digit, and changing the slider
    /// keeps the point under the canvas centre in place.
    fn zoom_control(&mut self, ui: &mut Ui) {
        use crate::editor::canvas::{MAX_ZOOM, MIN_ZOOM};
        /// Width reserved for the zoom percentage, wide enough for "6400%".
        const ZOOM_READOUT_WIDTH: f32 = 58.0;
        let min_percent = MIN_ZOOM * 100.0;
        let max_percent = MAX_ZOOM * 100.0;
        let mut percent = (self.editor.canvas.zoom * 100.0).clamp(min_percent, max_percent);
        let before = percent;
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = 64.0;
            ui.add(
                egui::Slider::new(&mut percent, min_percent..=max_percent)
                    .logarithmic(true)
                    .show_value(false)
                    .text("Zoom"),
            )
            .on_hover_text("Zoom: drag the handle");
        });
        // The readout reserves a fixed width: a plain label would make the
        // toolbar shift by a digit every time the percentage changes width.
        let readout = ui
            .label(format!("{percent:.0}%"))
            .on_hover_text("Current zoom percentage");
        let pad = (ZOOM_READOUT_WIDTH - readout.rect.width()).max(0.0);
        if pad > 0.0 {
            ui.add_space(pad);
        }
        if (percent - before).abs() > f64::EPSILON {
            let rect = self.canvas_rect;
            let anchor_x = f64::from(rect.center().x - rect.min.x);
            let anchor_y = f64::from(rect.center().y - rect.min.y);
            self.editor
                .canvas
                .set_zoom_percent_at(percent, anchor_x, anchor_y);
        }
    }

    /// Floating toolbar shown next to the selection while editing path nodes.
    ///
    /// It exposes the existing node operations in a contextual place, without
    /// changing their semantics; the same actions remain available in menus and
    /// the properties panel.
    pub(super) fn node_edit_toolbar(&mut self, ctx: &egui::Context, modal: bool) {
        if modal || !self.editor.is_editing_nodes() {
            return;
        }
        let canvas = self.canvas_rect;
        if !canvas.is_positive() {
            return;
        }
        let selected: Vec<usize> = self.editor.node_selection.clone();
        let points = self.editor.node_points();
        let mut pos = if !selected.is_empty() {
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut any = false;
            for index in &selected {
                if let Some(point) = points.get(*index) {
                    let (sx, sy) = self.editor.canvas.doc_to_screen(point.x, point.y);
                    min_x = min_x.min(canvas.min.x + sx as f32);
                    min_y = min_y.min(canvas.min.y + sy as f32);
                    any = true;
                }
            }
            if any {
                egui::pos2(min_x, min_y - 44.0)
            } else {
                egui::pos2(canvas.min.x + 12.0, canvas.min.y + 12.0)
            }
        } else if let Some((min, max)) = self.editor.selected_bounds() {
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            for (x, y) in [
                (min.x, min.y),
                (min.x, max.y),
                (max.x, min.y),
                (max.x, max.y),
            ] {
                let (sx, sy) = self.editor.canvas.doc_to_screen(x, y);
                min_x = min_x.min(canvas.min.x + sx as f32);
                min_y = min_y.min(canvas.min.y + sy as f32);
            }
            egui::pos2(min_x, min_y - 44.0)
        } else {
            egui::pos2(canvas.min.x + 12.0, canvas.min.y + 12.0)
        };
        pos.x = pos.x.clamp(canvas.min.x + 4.0, canvas.max.x - 260.0);
        pos.y = pos.y.clamp(canvas.min.y + 4.0, canvas.max.y - 40.0);

        let has_nodes = !selected.is_empty();
        let one_node = selected.len() == 1;
        let endpoint_selected = one_node
            && self.editor.node_path().is_some_and(|path| {
                !path.closed && (selected[0] == 0 || selected[0] == path.segments.len())
            });
        let can_open = one_node
            && self
                .editor
                .node_path()
                .is_some_and(|path| path.closed && path.segments.len() >= 2);
        let can_split = one_node
            && self
                .editor
                .node_path()
                .is_some_and(|path| !path.closed && path.segments.len() >= 2);

        egui::Area::new(egui::Id::new("node_edit_toolbar"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .interactable(!modal)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Nodes").strong());
                            ui.separator();
                            if ui
                                .add_enabled(has_nodes, egui::Button::new("Corner"))
                                .on_hover_text("Convert selected nodes to corner points")
                                .clicked()
                            {
                                self.editor.convert_selected_nodes(false);
                            }
                            if ui
                                .add_enabled(has_nodes, egui::Button::new("Smooth"))
                                .on_hover_text("Convert selected nodes to smooth curves")
                                .clicked()
                            {
                                self.editor.convert_selected_nodes(true);
                            }
                            if ui
                                .add_enabled(has_nodes, egui::Button::new("Delete node"))
                                .on_hover_text("Delete selected nodes")
                                .clicked()
                            {
                                let removed = self.editor.delete_selected_nodes();
                                self.status = format!("Deleted {removed} node(s)");
                            }
                            if ui
                                .add_enabled(has_nodes, egui::Button::new("Align handles"))
                                .on_hover_text("Align handles of selected nodes into one line")
                                .clicked()
                            {
                                let aligned = self.editor.align_selected_node_handles();
                                self.status = format!("Aligned {aligned} node handle(s)");
                            }
                            if ui
                                .add_enabled(can_open, egui::Button::new("Open path"))
                                .on_hover_text("Open the closed path at the selected node")
                                .clicked()
                            {
                                self.editor.open_path_at_selected_node();
                            }
                            if ui
                                .add_enabled(can_split, egui::Button::new("Split node"))
                                .on_hover_text("Split the open path at the selected node")
                                .clicked()
                                && self.editor.split_path_at_selected_node().is_some()
                            {
                                self.status = "Path split".to_string();
                            }
                            if ui
                                .add_enabled(endpoint_selected, egui::Button::new("Extend path"))
                                .on_hover_text("Add segments from the selected endpoint")
                                .clicked()
                            {
                                match self.editor.start_path_extension() {
                                    Ok(()) => {
                                        self.status =
                                            "Extend path: click to add segments, Esc to finish"
                                                .to_string();
                                    }
                                    Err(error) => self.status = error,
                                }
                            }
                            if ui
                                .add(egui::Button::new("Simplify..."))
                                .on_hover_text("Remove nodes within a tolerance")
                                .clicked()
                            {
                                self.simplify_open = true;
                            }
                            if ui
                                .add(egui::Button::new("Exit nodes"))
                                .on_hover_text("Leave node editing")
                                .clicked()
                            {
                                self.editor.end_node_edit();
                            }
                        });
                    });
            });
    }

    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Tool: {}", self.editor.tool.label()));
                ui.separator();
                if let Some(point) = self.cursor_doc {
                    ui.label(format!(
                        "X {}  Y {} mm",
                        format_mm(point.x),
                        format_mm(point.y)
                    ));
                } else {
                    ui.label("X --  Y -- mm");
                }
                ui.separator();
                ui.label(format!("Zoom {:.0}%", self.editor.canvas.zoom * 100.0));
                ui.separator();
                ui.label(format!(
                    "{} x {} mm",
                    format_mm(self.editor.document.width_mm),
                    format_mm(self.editor.document.height_mm)
                ));
                ui.separator();
                ui.label(format!(
                    "{} selected / {} objects",
                    self.editor.selection.len(),
                    self.editor.document.objects.len()
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.status.is_empty() {
                        let response = ui.label(&self.status);
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_live(egui::accesskit::Live::Polite);
                            node.set_label(format!("Status: {}", self.status));
                        });
                    }
                });
            });
        });
    }
}
