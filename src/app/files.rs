use std::fmt::Write as _;

use super::{
    BeamBurinApp, Document, FileDialog, FileMode, FileReport, Path, TaskResult, Unit, run_export,
    sanitize_name,
};

impl BeamBurinApp {
    pub(super) fn new_document(&mut self) {
        let mut document = Document::default();
        if let Some(unit) = Unit::from_label(self.preferences.general.default_unit.trim()) {
            document.unit = unit;
        }
        self.editor.set_document(document.clone());
        self.saved_snapshot = Some(document);
        self.current_path = None;
        self.needs_fit = true;
        self.drag = None;
        let _ = std::fs::remove_file(&self.recovery_path);
        self.status = "New document".to_string();
    }

    pub(super) fn open_dialog(&mut self, mode: FileMode) {
        let stem = sanitize_name(&self.editor.document.name);
        let suggested = match mode {
            FileMode::ImportFile => "drawing.svg".to_string(),
            FileMode::ImportImage | FileMode::RelinkImage => "image.png".to_string(),
            FileMode::ExportDxf => format!("{stem}.dxf"),
            FileMode::ExportHpgl => format!("{stem}.plt"),
            FileMode::ExportEps => format!("{stem}.eps"),
            FileMode::ExportPdf => format!("{stem}.pdf"),
            FileMode::ExportImage => format!("{stem}.png"),
            FileMode::ExportSvg => format!("{stem}.svg"),
            FileMode::ExportGcode => format!("{stem}.nc"),
            FileMode::PreviewGcode => "job.nc".to_string(),
            FileMode::ImportProfiles | FileMode::ExportProfiles => "profiles.json".to_string(),
            FileMode::ImportMaterialsCsv | FileMode::ExportMaterialsCsv => {
                "materials.csv".to_string()
            }
            FileMode::ImportPresets | FileMode::ExportPresets => {
                format!("{}-presets.bwp-presets", self.preset_file_kind.id())
            }
            FileMode::ImportMachines | FileMode::ExportMachines => "machines.json".to_string(),
            FileMode::ImportConfigBundle | FileMode::ExportConfigBundle => {
                "config.bwp-config".to_string()
            }
            FileMode::OpenProject | FileMode::SaveProject => format!("{stem}.bwp"),
            FileMode::SaveArchive => format!("{stem}.bwpz"),
        };
        let default_directory = self.preferences.general.default_directory.trim();
        let start = self.current_path.clone().or_else(|| {
            if default_directory.is_empty() {
                None
            } else {
                Some(std::path::PathBuf::from(default_directory))
            }
        });
        // The in-app browser is used everywhere: it needs no desktop portal,
        // works on the portable Windows build and cannot block the interface
        // waiting for a dialog no window manager shows.
        self.dialog = Some(FileDialog::new(mode, start.as_deref(), &suggested));
    }

    pub(super) fn handle_files(&mut self, mode: FileMode, paths: &[std::path::PathBuf]) {
        if matches!(mode, FileMode::ImportImage) && self.trace_batch_open {
            self.run_trace_batch(paths);
            return;
        }
        for path in paths {
            self.handle_file(mode, path);
        }
    }

    pub(super) fn handle_file(&mut self, mode: FileMode, path: &Path) {
        if self.recover_next && matches!(mode, FileMode::OpenProject) {
            self.recover_next = false;
            self.recover_project(path);
            return;
        }
        if matches!(mode, FileMode::ImportPresets | FileMode::ExportPresets) {
            if mode == FileMode::ImportPresets {
                self.import_presets_file(path);
            } else {
                self.export_presets_file(path);
            }
            return;
        }
        let selection_only = self.export_subset && !self.editor.selection.is_empty();
        let selection_area = self
            .editor
            .selected_bounds()
            .map(|(min, max)| crate::export::Area {
                x: min.x,
                y: min.y,
                width: (max.x - min.x).max(0.01),
                height: (max.y - min.y).max(0.01),
            });
        let vector_mode = matches!(
            mode,
            FileMode::ExportSvg
                | FileMode::ExportDxf
                | FileMode::ExportPdf
                | FileMode::ExportEps
                | FileMode::ExportHpgl
        );
        let allow_outside = if vector_mode {
            self.export_vector_allow_outside_page
        } else {
            self.export_image_allow_outside_page
        };
        let drawing_area = self.editor.visible_bounds().and_then(|(min, max)| {
            let x = if allow_outside { min.x } else { min.x.max(0.0) };
            let y = if allow_outside { min.y } else { min.y.max(0.0) };
            let max_x = if allow_outside {
                max.x
            } else {
                max.x.min(self.editor.document.width_mm)
            };
            let max_y = if allow_outside {
                max.y
            } else {
                max.y.min(self.editor.document.height_mm)
            };
            (max_x > x && max_y > y).then_some(crate::export::Area {
                x,
                y,
                width: max_x - x,
                height: max_y - y,
            })
        });
        let export_area = if selection_only {
            selection_area
        } else if mode == FileMode::ExportImage && self.export_image_drawing {
            drawing_area
        } else {
            None
        };
        let vector_area = if vector_mode && (selection_only || self.export_vector_drawing) {
            let area = if selection_only {
                selection_area
            } else {
                drawing_area
            };
            area.map(|area| {
                crate::export::expand_area_with(
                    area,
                    self.export_vector_margin_mm,
                    self.editor.document.width_mm,
                    self.editor.document.height_mm,
                    self.export_vector_allow_outside_page,
                )
            })
        } else {
            None
        };
        let png_options = crate::export::PngOptions {
            allow_outside_page: self.export_image_allow_outside_page,
            monochrome: false,
            dpi: self.export_image_dpi,
            transparent: self.export_image_transparent,
            area: export_area,
            width_px: self
                .export_image_custom_size
                .then_some(self.export_image_width_px),
            height_px: self
                .export_image_custom_size
                .then_some(self.export_image_height_px),
            margin_mm: self.export_image_margin_mm,
            offset_x_mm: self.export_image_offset_x_mm,
            offset_y_mm: self.export_image_offset_y_mm,
        };
        let svg_options = crate::export::SvgOptions {
            allow_outside_page: self.export_vector_allow_outside_page,
            area: vector_area,
            text_as_paths: self.export_svg_text_paths,
            embed_images: self.export_svg_embed_images,
            layer_ids: if self.export_svg_layer_ids.is_empty() {
                None
            } else {
                Some(self.export_svg_layer_ids.clone())
            },
        };
        let export_layer_ids = match mode {
            FileMode::ExportSvg => self.export_svg_layer_ids.clone(),
            FileMode::ExportDxf => self.export_dxf_layer_ids.clone(),
            FileMode::ExportPdf | FileMode::ExportEps | FileMode::ExportHpgl => {
                self.export_vector_layer_ids.clone()
            }
            _ => Vec::new(),
        };
        let offset_origin = self.gcode_offset_to_origin || self.export_offset_origin;
        self.export_subset = false;
        self.export_offset_origin = false;
        self.export_vector_drawing = false;
        let document = if selection_only {
            self.editor.document.subset(self.editor.selection.ids())
        } else {
            self.editor.document.clone()
        };
        match mode {
            FileMode::OpenProject | FileMode::ImportFile | FileMode::ImportImage => {
                self.start_import(path);
            }
            FileMode::PreviewGcode => self.preview_external_gcode(path),
            FileMode::ImportMaterialsCsv => self.import_materials_csv(path),
            FileMode::ExportMaterialsCsv => self.export_materials_csv(path),
            FileMode::ImportPresets | FileMode::ExportPresets => {}
            FileMode::ImportProfiles => {
                match crate::profiles::library::import_into(&mut self.profiles, path) {
                    Ok(count) => {
                        match crate::profiles::library::save(&self.profiles, &self.profiles_path) {
                            Ok(()) => {
                                self.status = format!("Imported {count} profile(s)");
                            }
                            Err(error) => {
                                self.status = format!("Cannot save the profile library: {error}");
                            }
                        }
                    }
                    Err(error) => self.status = format!("Profile import failed: {error}"),
                }
            }
            FileMode::ExportProfiles => {
                match crate::profiles::library::export(&self.profiles, path) {
                    Ok(()) => self.status = format!("Exported profiles to {}", path.display()),
                    Err(error) => self.status = format!("Profile export failed: {error}"),
                }
            }
            FileMode::ImportMachines => match self.machines.import_into(path) {
                Ok(count) => match self.machines.save(&self.machines_path) {
                    Ok(()) => {
                        self.status = format!("Imported {count} machine profile(s)");
                    }
                    Err(error) => {
                        self.status = format!("Cannot save the machine library: {error}");
                    }
                },
                Err(error) => self.status = format!("Machine import failed: {error}"),
            },
            FileMode::ExportMachines => match self.machines.export_to(path) {
                Ok(()) => {
                    self.status = format!("Exported machine profiles to {}", path.display());
                }
                Err(error) => self.status = format!("Machine export failed: {error}"),
            },
            FileMode::ImportConfigBundle => match self.import_config_bundle(path) {
                Ok(()) => {
                    self.status = format!("Imported configuration bundle from {}", path.display());
                }
                Err(error) => self.status = format!("Config bundle import failed: {error}"),
            },
            FileMode::ExportConfigBundle => match self.export_config_bundle(path) {
                Ok(()) => {
                    self.status = format!("Exported configuration bundle to {}", path.display());
                }
                Err(error) => self.status = format!("Config bundle export failed: {error}"),
            },
            FileMode::SaveProject => {
                self.save_to(path);
            }
            FileMode::SaveArchive => self.save_archive(path),
            FileMode::ExportImage
            | FileMode::ExportDxf
            | FileMode::ExportHpgl
            | FileMode::ExportEps
            | FileMode::ExportPdf
            | FileMode::ExportGcode
            | FileMode::ExportSvg => {
                self.start_export(
                    mode,
                    path,
                    document,
                    offset_origin,
                    png_options,
                    svg_options,
                    vector_area,
                    self.export_dxf_text_paths,
                    self.export_dxf_arcs,
                    self.export_dxf_unit,
                    self.export_vector_text_paths,
                    export_layer_ids,
                );
            }
            FileMode::RelinkImage => self.relink_image(path),
        }
    }

    pub(super) fn relink_image(&mut self, path: &Path) {
        let Some(object_id) = self.relink_target.take() else {
            self.status = "No image selected for relinking".to_string();
            return;
        };
        match crate::raster::image_dimensions(path) {
            Ok((width, height)) => {
                match self.editor.relink_image(&object_id, path, width, height) {
                    Ok(()) => {
                        self.status = format!("Relinked image to {}", path.display());
                    }
                    Err(error) => self.status = format!("Relink failed: {error}"),
                }
            }
            Err(error) => self.status = format!("Relink failed: {error}"),
        }
    }

    pub(super) fn collect_images(&mut self) {
        let Some(project) = self.current_path.clone() else {
            self.status = "Save the project before collecting its images".to_string();
            return;
        };
        let stem = project
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("project");
        let directory = project
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("{stem}_assets"));
        let has_images = self
            .editor
            .document
            .objects
            .iter()
            .any(|object| matches!(object.shape, crate::document::Shape::Image(_)));
        if !has_images {
            self.status = "The project has no images".to_string();
            return;
        }
        let before = self.editor.document.clone();
        match self.editor.document.collect_images(&directory) {
            Ok(report) => {
                if !report.collected.is_empty() {
                    self.editor.history.record(&before, "Collect images");
                }
                let mut file_report =
                    FileReport::new("Collect images", directory.display().to_string())
                        .with_summary("Copied", report.collected.len().to_string())
                        .with_warnings(report.missing.clone());
                if report.missing.is_empty() {
                    file_report.summary.push((
                        "Next".to_string(),
                        "save the project to keep the new paths".to_string(),
                    ));
                }
                self.status = file_report.headline();
                self.show_report(file_report);
            }
            Err(error) => {
                self.status = format!("Collect failed: {error}");
            }
        }
    }

    pub(super) fn recover_project(&mut self, path: &Path) {
        let backup = crate::document::serialization::backup_path(path);
        match crate::document::serialization::load_from_file(&backup) {
            Ok(document) => {
                self.editor.set_document(document);
                self.current_path = Some(path.to_path_buf());
                self.saved_snapshot = None;
                self.needs_fit = true;
                let report = FileReport::new("Recover project", path.display().to_string())
                    .with_summary("Backup", backup.display().to_string())
                    .with_summary("Objects", self.editor.document.objects.len().to_string())
                    .with_warnings(vec![
                        "Recovered the previous version; the current project file was not read."
                            .to_string(),
                    ]);
                self.status = format!("Recovered {}", backup.display());
                self.show_report(report);
            }
            Err(error) => {
                self.status = format!("Recovery failed: {error}");
            }
        }
    }

    pub(super) fn open_path(&mut self, path: &Path) {
        match crate::import::format::import_with_report_limited(
            path,
            self.preferences.drawing.max_image_pixels,
        ) {
            Ok(outcome) => self.apply_import(path, outcome),
            Err(error) => self.status = format!("Open failed: {error}"),
        }
    }

    pub(super) fn start_import(&mut self, path: &Path) {
        if self.task.is_some() {
            self.status = "Another import is still running".to_string();
            return;
        }
        let path = path.to_path_buf();
        let limit = self.preferences.drawing.max_image_pixels;
        let label = format!("Importing {}", path.display());
        let worker_path = path.clone();
        self.task = Some(crate::task::BackgroundTask::spawn(label, move |cancel| {
            let cancelled = || cancel.load(std::sync::atomic::Ordering::Relaxed);
            let outcome = crate::import::format::import_with_report_cancellable(
                &worker_path,
                limit,
                &cancelled,
            )
            .map_err(|error| error.to_string());
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            Some(TaskResult::Import {
                path: worker_path,
                outcome,
            })
        }));
        self.status = "Importing...".to_string();
    }

    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    pub(super) fn start_export(
        &mut self,
        mode: FileMode,
        path: &Path,
        document: crate::document::Document,
        offset_origin: bool,
        png_options: crate::export::PngOptions,
        svg_options: crate::export::SvgOptions,
        vector_area: Option<crate::export::Area>,
        dxf_text_as_paths: bool,
        dxf_arcs: bool,
        dxf_unit: crate::export::DxfUnit,
        vector_text_as_paths: bool,
        layer_ids: Vec<String>,
    ) {
        if self.task.is_some() {
            self.status = "Another operation is still running".to_string();
            return;
        }
        let path = path.to_path_buf();
        let gcode = crate::gcode::GCodeOptions {
            dialect: self.gcode_dialect,
            decimals: self.gcode_decimals,
            include_comments: self.gcode_comments,
            include_travel: self.gcode_travel,
            line_ending_crlf: self.gcode_crlf,
            arcs: self.gcode_arcs,
            ..crate::gcode::GCodeOptions::default()
        };
        let origin = self.gcode_origin;
        let smooth_mm = self.gcode_smooth_mm;
        let travel_speed_mm_min = self.gcode_travel_speed_mm_min;
        let assisted_ordering = self.gcode_assisted_ordering;
        let remove_overlaps = self.gcode_remove_overlaps;
        let cuts_last = self.gcode_cuts_last;
        let allow_outside_page = if matches!(
            mode,
            FileMode::ExportSvg
                | FileMode::ExportDxf
                | FileMode::ExportPdf
                | FileMode::ExportEps
                | FileMode::ExportHpgl
        ) {
            self.export_vector_allow_outside_page
        } else {
            self.export_image_allow_outside_page
        };
        let label = format!("Exporting {}", path.display());
        let worker_path = path.clone();
        self.task = Some(crate::task::BackgroundTask::spawn(label, move |cancel| {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            Some(TaskResult::Export(run_export(
                mode,
                &worker_path,
                &document,
                cancel,
                offset_origin,
                origin,
                png_options,
                &svg_options,
                vector_area,
                dxf_text_as_paths,
                dxf_arcs,
                dxf_unit,
                vector_text_as_paths,
                layer_ids,
                allow_outside_page,
                gcode,
                smooth_mm,
                travel_speed_mm_min,
                assisted_ordering,
                remove_overlaps,
                cuts_last,
            )))
        }));
        self.status = "Exporting...".to_string();
    }

    /// Read a `.bwp-presets` file and open its preview.
    pub(super) fn import_presets_file(&mut self, path: &Path) {
        match crate::config::presets_file::read_file(path, self.preset_file_kind) {
            Ok(file) => {
                self.preset_import_label = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().to_string(),
                );
                self.pending_preset_import = Some(file);
                self.preset_import_error = None;
                self.preset_conflict = crate::config::presets_file::ConflictPolicy::Skip;
                self.preset_import_open = true;
            }
            Err(error) => self.status = error,
        }
    }

    /// Write the chosen family to a `.bwp-presets` file.
    pub(super) fn export_presets_file(&mut self, path: &Path) {
        use crate::config::presets_file::{PresetKind, export_gcode, export_image, export_vector};
        let outcome = match self.preset_file_kind {
            PresetKind::Gcode => export_gcode(&self.preferences.export_presets, path),
            PresetKind::Image => export_image(&self.preferences.image_export_presets, path),
            PresetKind::Vector => export_vector(&self.preferences.vector_export_presets, path),
        };
        match outcome {
            Ok(outcome) => {
                let mut message = format!(
                    "Exported {} {} preset(s) to {}",
                    outcome.count,
                    self.preset_file_kind.label(),
                    path.display()
                );
                if !outcome.warnings.is_empty() {
                    message.push_str(" · ");
                    message.push_str(&outcome.warnings.join(" · "));
                }
                self.status = message;
            }
            Err(error) => self.status = error,
        }
    }

    /// Merge the pending file into a copy of the preferences and save it.
    pub(super) fn apply_preset_import(&mut self) {
        use crate::config::presets_file::{
            ImportOutcome, PresetKind, merge_gcode, merge_image, merge_vector,
        };
        let Some(file) = self.pending_preset_import.clone() else {
            return;
        };
        let policy = self.preset_conflict;
        let mut preferences = self.preferences.clone();
        let result: std::result::Result<ImportOutcome, String> = match file.kind {
            PresetKind::Gcode => {
                merge_gcode(&preferences.export_presets, &file, policy).map(|(merged, outcome)| {
                    preferences.export_presets = merged;
                    outcome
                })
            }
            PresetKind::Image => merge_image(&preferences.image_export_presets, &file, policy).map(
                |(merged, outcome)| {
                    preferences.image_export_presets = merged;
                    outcome
                },
            ),
            PresetKind::Vector => merge_vector(&preferences.vector_export_presets, &file, policy)
                .map(|(merged, outcome)| {
                    preferences.vector_export_presets = merged;
                    outcome
                }),
        };
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                self.preset_import_error = Some(error.clone());
                self.status = error;
                return;
            }
        };
        match preferences.save(&self.preferences_path) {
            Ok(()) => {
                self.preferences = preferences;
                let mut message = format!("Imported {} preset(s)", outcome.applied());
                if outcome.replaced > 0 {
                    let _ = write!(message, " · replaced {}", outcome.replaced);
                }
                if outcome.skipped > 0 {
                    let _ = write!(message, " · skipped {}", outcome.skipped);
                }
                if !outcome.renamed.is_empty() {
                    let _ = write!(message, " · renamed {}", outcome.renamed.len());
                }
                if !outcome.warnings.is_empty() {
                    message.push_str(" · ");
                    message.push_str(&outcome.warnings.join(" · "));
                }
                self.status = message;
                self.pending_preset_import = None;
                self.preset_import_open = false;
                self.preset_import_error = None;
            }
            Err(error) => {
                let message = format!("Cannot save preferences: {error}");
                self.preset_import_error = Some(message.clone());
                self.status = message;
            }
        }
    }

    pub(super) fn apply_import(
        &mut self,
        path: &Path,
        outcome: crate::import::format::ImportOutcome,
    ) {
        let mut document = outcome.document;
        let object_count = document.objects.len();
        let layer_count = document.layers.len();
        let is_project = path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| {
                value.eq_ignore_ascii_case("bwp") || value.eq_ignore_ascii_case("bwpz")
            });
        if !is_project {
            if let Some(stem) = path.file_stem().and_then(|value| value.to_str()) {
                document.name = stem.to_string();
            }
        }
        let mut repair_warnings = Vec::new();
        if is_project {
            let repaired = document.repair_image_paths(path);
            if repaired > 0 {
                repair_warnings.push(format!(
                    "Relinked {repaired} image(s) relative to the project"
                ));
            }
        }
        self.editor.set_document(document.clone());
        self.current_path = if is_project {
            Some(path.to_path_buf())
        } else {
            None
        };
        self.saved_snapshot = if is_project { Some(document) } else { None };
        self.needs_fit = true;
        self.drag = None;
        let _ = std::fs::remove_file(&self.recovery_path);
        let report = FileReport::new(
            if is_project { "Open project" } else { "Import" },
            path.display().to_string(),
        )
        .with_summary(
            "Format",
            crate::import::format::detect_format(path).to_uppercase(),
        )
        .with_summary("Objects", object_count.to_string())
        .with_summary("Layers", layer_count.to_string())
        .with_warnings(
            outcome
                .warnings
                .into_iter()
                .chain(repair_warnings)
                .collect(),
        );
        self.status = report.headline();
        self.show_report(report);
    }

    pub(super) fn save(&mut self) -> bool {
        if let Some(path) = self.current_path.clone() {
            self.save_to(&path)
        } else {
            self.open_dialog(FileMode::SaveProject);
            false
        }
    }

    pub(super) fn save_to(&mut self, path: &Path) -> bool {
        if self.editor.document.name.trim().is_empty()
            || self.editor.document.name.eq_ignore_ascii_case("untitled")
        {
            if let Some(stem) = path.file_stem().and_then(|value| value.to_str()) {
                self.editor.document.name = stem.to_string();
            }
        }
        match self
            .editor
            .save_with_backup(path, self.preferences.general.backup_enabled)
        {
            Ok(()) => {
                self.current_path = Some(path.to_path_buf());
                self.saved_snapshot = Some(self.editor.document.clone());
                self.remember_recent(path);
                let _ = std::fs::remove_file(&self.recovery_path);
                self.last_autosave = std::time::Instant::now();
                self.status = format!("Saved {}", path.display());
                self.toast(self.status.clone());
                if let Some(action) = self.after_save.take() {
                    self.perform(action);
                }
                true
            }
            Err(error) => {
                self.status = format!("Save failed: {error}");
                false
            }
        }
    }

    pub(super) fn save_archive(&mut self, path: &Path) {
        match crate::project_archive::write_archive(&self.editor.document, path) {
            Ok(report) => {
                self.status = format!(
                    "Saved archive {} with {} image(s)",
                    path.display(),
                    report.images
                );
                self.toast(self.status.clone());
                if !report.missing.is_empty() {
                    let message = format!(
                        "{} image(s) could not be embedded: {}",
                        report.missing.len(),
                        report.missing.join(", ")
                    );
                    self.status = format!("{}; {message}", self.status);
                    self.toast_error(message);
                }
            }
            Err(error) => {
                self.status = format!("Archive failed: {error}");
                self.toast_error(self.status.clone());
            }
        }
    }
    pub(super) fn remember_recent(&mut self, path: &Path) {
        let entry = path.display().to_string();
        let mut recent = std::mem::take(&mut self.preferences.general.recent_projects);
        recent.retain(|existing| existing != &entry);
        recent.insert(0, entry);
        recent.truncate(10);
        self.preferences.general.recent_projects = recent;
        let _ = self.preferences.save(&self.preferences_path);
    }

    pub(super) fn export_config_bundle(&self, path: &Path) -> Result<(), String> {
        let bundle = crate::config::bundle::ConfigBundle::new(
            self.preferences.clone(),
            self.profiles.clone(),
            self.art_library.clone(),
            self.machines.clone(),
        );
        bundle.save(path)
    }

    pub(super) fn import_config_bundle(&mut self, path: &Path) -> Result<(), String> {
        let bundle = crate::config::bundle::ConfigBundle::load(path)?;
        bundle.preferences.save(&self.preferences_path)?;
        crate::profiles::save(&bundle.profiles, &self.profiles_path).map_err(|e| e.to_string())?;
        crate::art_library::save(&bundle.art_library, &self.art_library_path)
            .map_err(|e| e.to_string())?;
        bundle.machines.save(&self.machines_path)?;

        self.preferences = bundle.preferences;
        self.profiles = bundle.profiles;
        self.art_library = bundle.art_library;
        self.machines = bundle.machines;
        self.apply_preferences();
        Ok(())
    }
}
