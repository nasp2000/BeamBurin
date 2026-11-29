use std::path::{Path, PathBuf};

use crate::ui::icons::{self, Icon};

/// Largest size the file browser grows to, even on a very tall screen.
pub const MAX_DIALOG_SIZE: [f32; 2] = [820.0, 1000.0];

/// Smallest useful size; the dialog never shrinks below this.
pub const MIN_DIALOG_SIZE: [f32; 2] = [640.0, 620.0];

/// Height reserved above and below the dialog.
const DIALOG_MARGIN: f32 = 64.0;

/// Height of one folder row, used to explain the geometry in tests.
pub const LISTING_ROW_HEIGHT: f32 = 20.0;

/// Size of the file dialog for the room the app has.
///
/// The dialog is taller than it is wide and takes the window height it is
/// given, so the folder list shows as many entries as the screen allows
/// instead of stopping at a fixed cap.
pub fn dialog_size(content: egui::Vec2) -> egui::Vec2 {
    let width = (content.x * 0.6).clamp(MIN_DIALOG_SIZE[0], MAX_DIALOG_SIZE[0]);
    let height = (content.y - DIALOG_MARGIN).clamp(MIN_DIALOG_SIZE[1], MAX_DIALOG_SIZE[1]);
    egui::vec2(width, height)
}

/// Height of the folder listing for the space the dialog has left.
///
/// It only reserves room for the item count line, so the list keeps growing
/// with the dialog instead of being capped.
pub fn listing_height(available_height: f32) -> f32 {
    (available_height - 28.0).max(240.0)
}

/// How many folder rows fit in a listing of this height.
pub fn visible_rows(listing_height: f32) -> f32 {
    (listing_height / LISTING_ROW_HEIGHT).floor().max(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMode {
    OpenProject,
    SaveProject,
    SaveArchive,
    ImportFile,
    ImportImage,
    ExportSvg,
    ExportDxf,
    ExportHpgl,
    ExportEps,
    ExportPdf,
    ExportImage,
    ExportGcode,
    RelinkImage,
    ImportProfiles,
    ExportProfiles,
    ImportMachines,
    ExportMachines,
    ImportMaterialsCsv,
    ExportMaterialsCsv,
    ImportPresets,
    ExportPresets,
    ImportConfigBundle,
    ExportConfigBundle,
    PreviewGcode,
}

impl FileMode {
    fn title(self) -> &'static str {
        match self {
            FileMode::OpenProject => "Open project or SVG",
            FileMode::SaveProject => "Save project",
            FileMode::SaveArchive => "Save project with images",
            FileMode::ImportFile => "Import SVG, DXF or image",
            FileMode::ImportImage => "Import image",
            FileMode::ExportSvg => "Export SVG",
            FileMode::ExportDxf => "Export DXF",
            FileMode::ExportHpgl => "Export HPGL",
            FileMode::ExportEps => "Export EPS",
            FileMode::ExportPdf => "Export PDF",
            FileMode::ExportImage => "Export image",
            FileMode::ExportGcode => "Export G-code",
            FileMode::RelinkImage => "Relink image",
            FileMode::ImportProfiles => "Import profiles",
            FileMode::ExportProfiles => "Export profiles",
            FileMode::ImportMachines => "Import machine profiles",
            FileMode::ExportMachines => "Export machine profiles",
            FileMode::ImportMaterialsCsv => "Import materials CSV",
            FileMode::ExportMaterialsCsv => "Export materials CSV",
            FileMode::ImportPresets => "Import presets",
            FileMode::ExportPresets => "Export presets",
            FileMode::ImportConfigBundle => "Import configuration bundle",
            FileMode::ExportConfigBundle => "Export configuration bundle",
            FileMode::PreviewGcode => "Preview external G-code",
        }
    }

    fn action_label(self) -> &'static str {
        match self {
            FileMode::OpenProject
            | FileMode::ImportFile
            | FileMode::ImportImage
            | FileMode::PreviewGcode => "Open",
            FileMode::SaveProject | FileMode::SaveArchive => "Save",
            FileMode::ExportSvg
            | FileMode::ExportDxf
            | FileMode::ExportHpgl
            | FileMode::ExportEps
            | FileMode::ExportPdf
            | FileMode::ExportImage
            | FileMode::ExportGcode
            | FileMode::ExportProfiles
            | FileMode::ExportMachines
            | FileMode::ExportMaterialsCsv
            | FileMode::ExportPresets
            | FileMode::ExportConfigBundle => "Export",
            FileMode::RelinkImage => "Relink",
            FileMode::ImportProfiles
            | FileMode::ImportMachines
            | FileMode::ImportMaterialsCsv
            | FileMode::ImportPresets
            | FileMode::ImportConfigBundle => "Import",
        }
    }

    fn default_extension(self) -> &'static str {
        match self {
            FileMode::SaveProject => "bwp",
            FileMode::SaveArchive => "bwpz",
            FileMode::ExportGcode | FileMode::PreviewGcode => "nc",
            FileMode::ExportDxf => "dxf",
            FileMode::ExportHpgl => "plt",
            FileMode::ExportEps => "eps",
            FileMode::ExportPdf => "pdf",
            FileMode::ExportImage | FileMode::RelinkImage | FileMode::ImportImage => "png",
            FileMode::OpenProject | FileMode::ImportFile | FileMode::ExportSvg => "svg",
            FileMode::ImportProfiles
            | FileMode::ExportProfiles
            | FileMode::ImportMachines
            | FileMode::ExportMachines => "json",
            FileMode::ImportMaterialsCsv | FileMode::ExportMaterialsCsv => "csv",
            FileMode::ImportPresets | FileMode::ExportPresets => "bwp-presets",
            FileMode::ImportConfigBundle | FileMode::ExportConfigBundle => "bwp-config",
        }
    }

    /// Human-readable list of what the browser shows for this mode.
    fn filter_hint(self) -> &'static str {
        match self {
            FileMode::OpenProject => "Shows .bwp and .svg files",
            FileMode::ImportProfiles | FileMode::ExportProfiles => "Shows .json profile libraries",
            FileMode::ImportMachines | FileMode::ExportMachines => "Shows .json machine libraries",
            FileMode::ImportMaterialsCsv | FileMode::ExportMaterialsCsv => {
                "Shows .csv material lists"
            }
            FileMode::ImportPresets => "Shows .bwp-presets and .json preset files",
            FileMode::ExportPresets => "Saves .bwp-presets files",
            FileMode::ImportConfigBundle | FileMode::ExportConfigBundle => {
                "Shows .bwp-config and .json configuration bundles"
            }
            FileMode::SaveProject => "Saves .bwp files",
            FileMode::SaveArchive => "Saves .bwpz files with the images inside",
            FileMode::ImportFile => {
                "Shows .svg, .dxf, .plt, .hpgl, .pdf, .png, .jpg, .jpeg, .bmp, .tif, .tiff, .webp and .gif files"
            }
            FileMode::ImportImage => "Shows PNG, JPEG, BMP, TIFF, WebP and GIF images",
            FileMode::ExportSvg => "Saves .svg files",
            FileMode::ExportDxf => "Saves .dxf files",
            FileMode::ExportHpgl => "Saves .plt and .hpgl files",
            FileMode::ExportEps => "Saves .eps files",
            FileMode::ExportPdf => "Saves .pdf files",
            FileMode::ExportImage => "Saves .png, .bmp, .tif, .tiff and .webp files",
            FileMode::ExportGcode => {
                "Saves .nc, .gcode, .gco, .gc, .ngc, .tap, .cnc, .mpf and .txt files"
            }
            FileMode::RelinkImage => {
                "Shows .png, .jpg, .jpeg, .bmp, .tif, .tiff, .webp and .gif files"
            }
            FileMode::PreviewGcode => {
                "Shows .nc, .gcode, .gco, .gc, .ngc, .tap, .cnc, .mpf and .txt files"
            }
        }
    }

    fn accepts(self, path: &Path) -> bool {
        let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
            return false;
        };
        let extension = extension.to_ascii_lowercase();
        match self {
            FileMode::OpenProject => {
                extension == "bwp" || extension == "bwpz" || extension == "svg"
            }
            FileMode::SaveProject => extension == "bwp",
            FileMode::SaveArchive => extension == "bwpz",
            FileMode::ImportFile => {
                matches!(
                    extension.as_str(),
                    "svg"
                        | "dxf"
                        | "plt"
                        | "hpgl"
                        | "pdf"
                        | "png"
                        | "jpg"
                        | "jpeg"
                        | "bmp"
                        | "tif"
                        | "tiff"
                        | "webp"
                        | "gif"
                )
            }
            FileMode::ImportImage => {
                matches!(
                    extension.as_str(),
                    "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" | "webp" | "gif"
                )
            }
            FileMode::ExportSvg => extension == "svg",
            FileMode::ExportDxf => extension == "dxf",
            FileMode::ExportHpgl => extension == "plt" || extension == "hpgl",
            FileMode::ExportEps => extension == "eps",
            FileMode::ExportPdf => extension == "pdf",
            FileMode::ExportImage => {
                matches!(extension.as_str(), "png" | "bmp" | "tif" | "tiff" | "webp")
            }
            FileMode::ExportGcode => matches!(
                extension.as_str(),
                "nc" | "gcode" | "gco" | "gc" | "ngc" | "tap" | "cnc" | "mpf" | "txt"
            ),
            FileMode::RelinkImage => {
                matches!(
                    extension.as_str(),
                    "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" | "webp" | "gif"
                )
            }
            FileMode::PreviewGcode => matches!(
                extension.as_str(),
                "nc" | "gcode" | "gco" | "gc" | "ngc" | "tap" | "cnc" | "mpf" | "txt"
            ),
            FileMode::ImportProfiles
            | FileMode::ExportProfiles
            | FileMode::ImportMachines
            | FileMode::ExportMachines => extension == "json",
            FileMode::ImportMaterialsCsv | FileMode::ExportMaterialsCsv => extension == "csv",
            FileMode::ImportPresets => extension == "bwp-presets" || extension == "json",
            FileMode::ExportPresets => extension == "bwp-presets",
            FileMode::ImportConfigBundle | FileMode::ExportConfigBundle => {
                extension == "bwp-config" || extension == "json"
            }
        }
    }
}

pub struct FileDialog {
    pub mode: FileMode,
    pub directory: PathBuf,
    pub file_name: String,
    pub error: Option<String>,
    /// List every file, not only the formats the mode accepts.
    pub show_all_files: bool,
    /// Editable copy of the current folder, so a path can be typed.
    path_text: String,
    /// Folder history for the Back/Forward buttons.
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    /// Row highlighted in the listing, so a second click opens it.
    selected: Option<PathBuf>,
    /// Selected files for multi-file modes.
    selected_many: Vec<PathBuf>,
    multi_select: bool,
}

pub enum DialogResult {
    Pending,
    Cancelled,
    Accepted(PathBuf),
    AcceptedMany(Vec<PathBuf>),
}

impl FileDialog {
    pub fn with_multi_select(mut self, multi_select: bool) -> Self {
        self.multi_select = multi_select;
        self
    }

    pub fn new(mode: FileMode, start: Option<&Path>, suggested_name: &str) -> Self {
        let (directory, file_name) = match start {
            Some(path) if path.is_dir() => (path.to_path_buf(), suggested_name.to_string()),
            Some(path) => (
                path.parent()
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(suggested_name)
                    .to_string(),
            ),
            None => (
                home_directory()
                    .or_else(|| std::env::current_dir().ok())
                    .unwrap_or_else(|| PathBuf::from(".")),
                suggested_name.to_string(),
            ),
        };
        let path_text = directory.display().to_string();
        Self {
            mode,
            directory,
            file_name,
            error: None,
            show_all_files: false,
            path_text,
            back: Vec::new(),
            forward: Vec::new(),
            selected: None,
            selected_many: Vec::new(),
            multi_select: false,
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn show(&mut self, ctx: &egui::Context) -> DialogResult {
        let mut result = DialogResult::Pending;
        let mut open = true;
        let size = dialog_size(ctx.content_rect().size());
        egui::Window::new(self.mode.title())
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .collapsible(false)
            .resizable(true)
            .default_size(size)
            .min_width(MIN_DIALOG_SIZE[0])
            .min_height(MIN_DIALOG_SIZE[1])
            .max_width(MAX_DIALOG_SIZE[0])
            .max_height(MAX_DIALOG_SIZE[1])
            .open(&mut open)
            .show(ctx, |ui| {
                let mut accept = false;
                let mut cancel = false;
                // Explorer-style address bar with history.
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!self.back.is_empty(), egui::Button::new("Back"))
                        .on_hover_text("Previous folder")
                        .clicked()
                    {
                        self.go_back();
                    }
                    if ui
                        .add_enabled(!self.forward.is_empty(), egui::Button::new("Forward"))
                        .on_hover_text("Next folder")
                        .clicked()
                    {
                        self.go_forward();
                    }
                    if ui.button("Up").on_hover_text("Parent folder").clicked() {
                        if let Some(parent) = self.directory.parent() {
                            self.navigate(parent.to_path_buf());
                        }
                    }
                    if ui.button("Home").on_hover_text("Home folder").clicked() {
                        if let Some(home) = home_directory() {
                            self.navigate(home);
                        }
                    }
                    let width = (ui.available_width() - 210.0).max(120.0);
                    let path_label = ui.label("Path");
                    let response = ui
                        .add(egui::TextEdit::singleline(&mut self.path_text).desired_width(width))
                        .labelled_by(path_label.id);
                    let go = ui
                        .button("Go")
                        .on_hover_text(crate::ui::icons::description("Go"))
                        .clicked()
                        || (response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                    if go {
                        self.navigate(PathBuf::from(self.path_text.trim()));
                    }
                    if ui
                        .button("New folder")
                        .on_hover_text("Create a folder in this location")
                        .clicked()
                    {
                        self.create_folder();
                    }
                });
                ui.horizontal(|ui| {
                    let name_label = ui.label("File name:");
                    let response = ui
                        .add(egui::TextEdit::singleline(&mut self.file_name).desired_width(520.0))
                        .labelled_by(name_label.id)
                        .on_hover_text(crate::ui::icons::field("File name:"));
                    if response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        accept = true;
                    }
                });
                ui.separator();
                let mut target: Option<PathBuf> = None;
                ui.horizontal(|ui| {
                    let places_height = (ui.available_height() - 8.0).max(200.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(170.0, places_height),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("dialog_places")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new("Quick access").strong());
                                    for (label, path) in places() {
                                        ui.horizontal(|ui| {
                                            ui.add(icons::image_at(ui.ctx(), Icon::Folder, 15.0));
                                            if ui
                                                .selectable_label(self.directory == path, label)
                                                .on_hover_text(path.display().to_string())
                                                .clicked()
                                            {
                                                target = Some(path);
                                            }
                                        });
                                    }
                                });
                        },
                    );
                    ui.separator();
                    ui.vertical(|ui| {
                        let list_height = listing_height(ui.available_height());
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("dialog_files")
                                .max_height(list_height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| match self.listing(ui) {
                                    ListingAction::None => {}
                                    ListingAction::Navigate(path) => target = Some(path),
                                    ListingAction::Accept(path) => {
                                        if let Some(name) =
                                            path.file_name().and_then(|name| name.to_str())
                                        {
                                            self.file_name = name.to_string();
                                        }
                                        accept = true;
                                    }
                                });
                        });
                        ui.add_space(4.0);
                        ui.weak(format!("{} item(s)", self.item_count()));
                    });
                });
                if let Some(path) = target {
                    self.navigate(path);
                }
                if let Some(error) = &self.error {
                    ui.colored_label(egui::Color32::from_rgb(200, 60, 60), error);
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.show_all_files, "Show all files")
                        .on_hover_text(crate::ui::icons::description("Show all files"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(self.mode.action_label())
                            .on_hover_text("Confirm this file action")
                            .clicked()
                        {
                            accept = true;
                        }
                        if ui
                            .button("Cancel")
                            .on_hover_text(crate::ui::icons::description("Cancel"))
                            .clicked()
                        {
                            cancel = true;
                        }
                        ui.label(self.mode.filter_hint());
                    });
                    crate::ui::help::button(ui, "file_dialog");
                });
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                if accept {
                    if self.multi_select {
                        match self.resolve_many() {
                            Ok(paths) => result = DialogResult::AcceptedMany(paths),
                            Err(error) => self.error = Some(error),
                        }
                    } else {
                        match self.resolve() {
                            Ok(path) => result = DialogResult::Accepted(path),
                            Err(error) => self.error = Some(error),
                        }
                    }
                }
                if cancel {
                    result = DialogResult::Cancelled;
                }
            });
        if !open && matches!(result, DialogResult::Pending) {
            result = DialogResult::Cancelled;
        }
        result
    }

    fn navigate(&mut self, target: PathBuf) {
        if !target.is_dir() {
            self.error = Some(format!("Folder not found: {}", target.display()));
            return;
        }
        if self.directory != target {
            self.back.push(self.directory.clone());
            self.forward.clear();
            self.directory = target;
        }
        self.path_text = self.directory.display().to_string();
        self.selected = None;
        self.error = None;
    }

    fn go_back(&mut self) {
        if let Some(previous) = self.back.pop() {
            let current = std::mem::replace(&mut self.directory, previous);
            self.forward.push(current);
            self.path_text = self.directory.display().to_string();
            self.selected = None;
            self.error = None;
        }
    }

    fn go_forward(&mut self) {
        if let Some(next) = self.forward.pop() {
            let current = std::mem::replace(&mut self.directory, next);
            self.back.push(current);
            self.path_text = self.directory.display().to_string();
            self.selected = None;
            self.error = None;
        }
    }

    fn create_folder(&mut self) {
        let mut candidate = self.directory.join("New folder");
        let mut index = 2;
        while candidate.exists() {
            candidate = self.directory.join(format!("New folder {index}"));
            index += 1;
        }
        match std::fs::create_dir(&candidate) {
            Ok(()) => {
                self.selected = Some(candidate);
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Cannot create folder: {error}"));
            }
        }
    }

    fn item_count(&self) -> usize {
        let Ok(entries) = std::fs::read_dir(&self.directory) else {
            return 0;
        };
        entries
            .flatten()
            .filter(|entry| {
                let path = entry.path();
                path.is_dir() || self.show_all_files || self.mode.accepts(&path)
            })
            .count()
    }

    #[allow(clippy::too_many_lines)]
    fn listing(&mut self, ui: &mut egui::Ui) -> ListingAction {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) => {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 60, 60),
                    format!("Cannot read directory: {error}"),
                );
                return ListingAction::None;
            }
        };
        let mut directories = Vec::new();
        let mut files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                directories.push(path);
            } else if self.show_all_files || self.mode.accepts(&path) {
                files.push(path);
            }
        }
        directories.sort();
        files.sort();
        if directories.is_empty() && files.is_empty() {
            ui.weak("This folder is empty or has no supported files.");
            return ListingAction::None;
        }
        let ordered: Vec<(PathBuf, bool)> = directories
            .iter()
            .cloned()
            .map(|path| (path, true))
            .chain(files.iter().cloned().map(|path| (path, false)))
            .collect();
        let list_id = ui.make_persistent_id("dialog_file_list");
        let mut action = ListingAction::None;
        let mut row_rects: Vec<egui::Rect> = Vec::with_capacity(ordered.len());
        let grid = egui::Grid::new("dialog_listing")
            .num_columns(3)
            .striped(true)
            .spacing([8.0, 1.0])
            .show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Type");
                ui.strong("Size");
                ui.end_row();
                for directory in directories {
                    let name = directory
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or("(unnamed)")
                        .to_string();
                    ui.horizontal(|ui| {
                        ui.add(icons::image_at(ui.ctx(), Icon::Folder, 14.0));
                        let selected = self.selected.as_deref() == Some(directory.as_path());
                        let response = ui
                            .add(
                                egui::Button::new(name.as_str())
                                    .frame(false)
                                    .selected(selected)
                                    .sense(egui::Sense::CLICK),
                            )
                            .on_hover_text("Double-click to open this folder");
                        row_rects.push(response.rect);
                        if response.clicked() {
                            self.selected = Some(directory.clone());
                            ui.memory_mut(|memory| memory.request_focus(list_id));
                        }
                        if response.double_clicked() {
                            self.selected = Some(directory.clone());
                            action = ListingAction::Navigate(directory.clone());
                        }
                    });
                    ui.label("Folder");
                    ui.weak("—");
                    ui.end_row();
                }
                for file in files {
                    let name = file
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or("(unnamed)");
                    ui.horizontal(|ui| {
                        ui.add(icons::image_at(ui.ctx(), file_icon(&file), 14.0));
                        let selected = if self.multi_select {
                            self.selected_many.iter().any(|p| p == &file)
                        } else {
                            self.selected.as_deref() == Some(file.as_path())
                        };
                        let response = ui
                            .add(
                                egui::Button::new(name)
                                    .frame(false)
                                    .selected(selected)
                                    .sense(egui::Sense::CLICK),
                            )
                            .on_hover_text(if self.multi_select {
                                "Click to select, double-click to choose"
                            } else {
                                "Double-click to choose this file"
                            });
                        row_rects.push(response.rect);
                        if response.clicked() {
                            self.selected = Some(file.clone());
                            if self.multi_select {
                                if let Some(pos) =
                                    self.selected_many.iter().position(|p| p == &file)
                                {
                                    self.selected_many.remove(pos);
                                } else {
                                    self.selected_many.push(file.clone());
                                }
                            }
                            self.file_name = name.to_string();
                            self.error = None;
                            ui.memory_mut(|memory| memory.request_focus(list_id));
                        }
                        if response.double_clicked() {
                            self.selected = Some(file.clone());
                            self.file_name = name.to_string();
                            self.error = None;
                            if self.multi_select {
                                if !self.selected_many.iter().any(|p| p == &file) {
                                    self.selected_many.push(file.clone());
                                }
                                action = ListingAction::Accept(file.clone());
                            } else {
                                action = ListingAction::Accept(file.clone());
                            }
                        }
                    });
                    let kind = file
                        .extension()
                        .and_then(|value| value.to_str())
                        .map_or_else(|| "File".to_string(), str::to_ascii_uppercase);
                    ui.label(kind);
                    let size = std::fs::metadata(&file)
                        .map_or_else(|_| "—".to_string(), |metadata| format_size(metadata.len()));
                    ui.weak(size);
                    ui.end_row();
                }
            });
        let list_had_focus = ui.memory(|memory| memory.focused() == Some(list_id));
        let list_response = ui.interact(
            grid.response.rect,
            list_id,
            egui::Sense::focusable_noninteractive(),
        );
        list_response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Files"));
        ui.ctx().accesskit_node_builder(list_response.id, |node| {
            node.set_role(egui::accesskit::Role::List);
            node.set_description("Use the arrow keys to choose an item and Enter to open it");
        });
        let mut keyboard_moved = false;
        if list_had_focus || list_response.has_focus() {
            let current = self
                .selected
                .as_ref()
                .and_then(|selected| ordered.iter().position(|(path, _)| path == selected));
            let target = if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) {
                Some(current.map_or(0, |index| (index + 1).min(ordered.len() - 1)))
            } else if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) {
                Some(current.map_or(ordered.len() - 1, |index| index.saturating_sub(1)))
            } else if ui.input(|input| input.key_pressed(egui::Key::Home)) {
                Some(0)
            } else if ui.input(|input| input.key_pressed(egui::Key::End)) {
                Some(ordered.len() - 1)
            } else {
                None
            };
            if let Some(index) = target {
                let (path, is_directory) = &ordered[index];
                self.selected = Some(path.clone());
                if !is_directory && let Some(name) = path.file_name().and_then(|name| name.to_str())
                {
                    self.file_name = name.to_string();
                    self.error = None;
                }
                keyboard_moved = true;
            }
            if ui.input(|input| input.key_pressed(egui::Key::Enter))
                && let Some(path) = self.selected.clone()
            {
                action = if path.is_dir() {
                    ListingAction::Navigate(path)
                } else {
                    ListingAction::Accept(path)
                };
            }
        }
        if keyboard_moved
            && let Some(index) = self
                .selected
                .as_ref()
                .and_then(|selected| ordered.iter().position(|(path, _)| path == selected))
            && let Some(rect) = row_rects.get(index)
        {
            ui.scroll_to_rect(*rect, Some(egui::Align::Center));
        }
        action
    }

    fn resolve(&self) -> Result<PathBuf, String> {
        let name = self.file_name.trim();
        if name.is_empty() {
            return Err("Enter a file name".to_string());
        }
        let mut path = self.directory.join(name);
        if path.extension().is_none() {
            path.set_extension(self.mode.default_extension());
        }
        if !self.mode.accepts(&path) {
            if matches!(
                self.mode,
                FileMode::SaveProject
                    | FileMode::ExportSvg
                    | FileMode::ExportDxf
                    | FileMode::ExportImage
                    | FileMode::ExportGcode
                    | FileMode::ExportProfiles
                    | FileMode::ExportMachines
                    | FileMode::ExportMaterialsCsv
                    | FileMode::ExportPresets
                    | FileMode::ExportConfigBundle
            ) {
                path.set_extension(self.mode.default_extension());
            } else {
                return Err(format!("Use a .{} file", self.mode.default_extension()));
            }
        }
        match self.mode {
            FileMode::OpenProject
            | FileMode::ImportFile
            | FileMode::ImportImage
            | FileMode::RelinkImage
            | FileMode::ImportProfiles
            | FileMode::ImportMachines
            | FileMode::ImportMaterialsCsv
            | FileMode::ImportPresets
            | FileMode::ImportConfigBundle
            | FileMode::PreviewGcode => {
                if !path.is_file() {
                    return Err(format!("File not found: {}", path.display()));
                }
            }
            FileMode::SaveProject
            | FileMode::SaveArchive
            | FileMode::ExportSvg
            | FileMode::ExportDxf
            | FileMode::ExportHpgl
            | FileMode::ExportEps
            | FileMode::ExportPdf
            | FileMode::ExportImage
            | FileMode::ExportGcode
            | FileMode::ExportProfiles
            | FileMode::ExportMachines
            | FileMode::ExportMaterialsCsv
            | FileMode::ExportPresets
            | FileMode::ExportConfigBundle => {
                if let Some(parent) = path.parent() {
                    if !parent.is_dir() {
                        return Err(format!("Directory not found: {}", parent.display()));
                    }
                }
            }
        }
        Ok(path)
    }

    fn resolve_many(&self) -> Result<Vec<PathBuf>, String> {
        let mut paths = self.selected_many.clone();
        if paths.is_empty() {
            let name = self.file_name.trim();
            if !name.is_empty() {
                let path = self.directory.join(name);
                if path.is_file() && self.mode.accepts(&path) {
                    paths.push(path);
                }
            }
        }
        if paths.is_empty() {
            return Err("Select at least one file".to_string());
        }
        for path in &paths {
            if !path.is_file() {
                return Err(format!("File not found: {}", path.display()));
            }
            if !self.mode.accepts(path) {
                return Err(format!("Unsupported file: {}", path.display()));
            }
        }
        Ok(paths)
    }
}

/// What the listing asks the dialog to do after a click.
enum ListingAction {
    None,
    Navigate(PathBuf),
    Accept(PathBuf),
}

fn file_icon(path: &Path) -> Icon {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" | "webp" | "gif" => Icon::Image,
        "bwp" | "bwpz" | "svg" | "dxf" | "plt" | "hpgl" | "eps" | "pdf" | "nc" | "gcode"
        | "gco" | "gc" | "ngc" | "tap" | "cnc" | "mpf" | "json" | "csv" | "txt" => Icon::Page,
        _ => Icon::File,
    }
}

fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn places() -> Vec<(&'static str, PathBuf)> {
    let Some(home) = home_directory() else {
        return Vec::new();
    };
    let mut places = vec![("Home", home.clone())];
    for (label, name) in [
        ("Desktop", "Desktop"),
        ("Documents", "Documents"),
        ("Downloads", "Downloads"),
    ] {
        let path = home.join(name);
        if path.is_dir() {
            places.push((label, path));
        }
    }
    if cfg!(windows) {
        places.push(("This PC", PathBuf::from(r"C:\")));
    } else {
        places.push(("Root", PathBuf::from("/")));
    }
    places
}

#[allow(clippy::cast_precision_loss)]
fn format_size(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    if bytes >= MIB {
        format!("{:.1} MB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.0} KB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::{FileDialog, FileMode, file_icon, format_size};
    use crate::ui::icons::Icon;
    use std::path::Path;

    #[test]
    fn the_open_dialog_is_taller_than_wide_and_uses_the_window_height() {
        // A laptop window used to cap the dialog at 800 x 860 and the list at
        // 620 px, wasting the room below it.
        let laptop = super::dialog_size(egui::vec2(1280.0, 1080.0));
        assert!(
            laptop.y >= 960.0,
            "the dialog ignores the window height: {laptop:?}"
        );
        assert!(
            laptop.x / laptop.y <= 0.85,
            "the dialog is not squarer than it was: {laptop:?}"
        );
        assert!(
            laptop.y <= 1080.0 - 32.0 && laptop.x <= 1280.0 - 32.0,
            "the dialog does not fit the window: {laptop:?}"
        );
        // A short window still gets a usable dialog.
        let small = super::dialog_size(egui::vec2(900.0, 700.0));
        assert!(small.y >= super::MIN_DIALOG_SIZE[1]);
        assert!(small.x >= super::MIN_DIALOG_SIZE[0]);
        // A huge screen does not produce an unbounded dialog.
        let huge = super::dialog_size(egui::vec2(3840.0, 2160.0));
        assert!((huge.y - super::MAX_DIALOG_SIZE[1]).abs() < 0.5);
        assert!((huge.x - super::MAX_DIALOG_SIZE[0]).abs() < 0.5);
    }

    #[test]
    fn the_folder_list_is_no_longer_capped() {
        // The old geometry clamped the listing to 620 px, about 31 rows.
        let old_rows = super::visible_rows(620.0);
        let new_listing = super::listing_height(900.0);
        assert!(
            new_listing > 760.0,
            "the folder list is still capped at {new_listing} px"
        );
        let new_rows = super::visible_rows(new_listing);
        assert!(
            new_rows >= old_rows + 8.0,
            "only {new_rows} rows against the old {old_rows}"
        );
        // A tiny dialog keeps a usable list instead of collapsing.
        assert!(super::listing_height(120.0) >= 240.0);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "beamburin-dialog-{name}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("the scratch folder was not created");
        path
    }

    #[test]
    fn open_accepts_projects_and_svg() {
        assert!(FileMode::OpenProject.accepts(std::path::Path::new("a.bwp")));
        assert!(FileMode::OpenProject.accepts(std::path::Path::new("a.SVG")));
        assert!(!FileMode::OpenProject.accepts(std::path::Path::new("a.dxf")));
    }

    #[test]
    fn save_adds_default_extension() {
        let mut dialog = FileDialog::new(
            FileMode::SaveProject,
            Some(std::path::Path::new("/tmp/beamburin-dialog-test")),
            "untitled",
        );
        dialog.directory = std::env::temp_dir();
        dialog.file_name = "beamburin-dialog-test".to_string();
        let path = dialog.resolve().unwrap();
        assert_eq!(
            path.extension().and_then(|value| value.to_str()),
            Some("bwp")
        );
    }

    #[test]
    fn external_gcode_preview_accepts_the_common_extensions() {
        for name in [
            "job.nc",
            "job.gcode",
            "job.gco",
            "job.gc",
            "job.ngc",
            "job.tap",
            "job.cnc",
            "job.mpf",
            "job.txt",
        ] {
            let path = std::path::Path::new(name);
            assert!(FileMode::PreviewGcode.accepts(path), "{name} was rejected");
        }
        assert!(!FileMode::PreviewGcode.accepts(std::path::Path::new("job.bwp")));
        assert!(!FileMode::PreviewGcode.accepts(std::path::Path::new("job.svg")));
        assert_eq!(FileMode::PreviewGcode.action_label(), "Open");
    }

    #[test]
    fn gcode_export_uses_nc_extension() {
        let mut dialog = FileDialog::new(
            FileMode::ExportGcode,
            Some(std::path::Path::new("/tmp/beamburin-job")),
            "job",
        );
        dialog.directory = std::env::temp_dir();
        dialog.file_name = "beamburin-job".to_string();
        let path = dialog.resolve().unwrap();
        assert_eq!(
            path.extension().and_then(|value| value.to_str()),
            Some("nc")
        );
        assert!(FileMode::ExportGcode.accepts(std::path::Path::new("a.gcode")));
        assert!(!FileMode::ExportGcode.accepts(std::path::Path::new("a.svg")));
    }

    #[test]
    fn import_hint_lists_images_and_vectors() {
        let hint = FileMode::ImportFile.filter_hint();
        for extension in [
            ".svg", ".dxf", ".png", ".jpg", ".jpeg", ".bmp", ".tif", ".tiff",
        ] {
            assert!(hint.contains(extension), "{hint} misses {extension}");
        }
        assert!(FileMode::OpenProject.filter_hint().contains(".bwp"));
    }

    #[test]
    fn a_start_folder_keeps_the_suggested_name() {
        let folder = std::env::temp_dir();
        let dialog = FileDialog::new(FileMode::ExportGcode, Some(&folder), "job.nc");
        assert_eq!(dialog.directory, folder);
        assert_eq!(dialog.file_name, "job.nc");
    }

    #[test]
    fn a_new_dialog_starts_in_a_real_folder() {
        let dialog = FileDialog::new(FileMode::ImportFile, None, "drawing.svg");
        assert!(
            dialog.directory.is_dir(),
            "{} is not a folder",
            dialog.directory.display()
        );
    }

    #[test]
    fn material_csv_uses_the_csv_extension() {
        assert!(FileMode::ImportMaterialsCsv.accepts(std::path::Path::new("m.csv")));
        assert!(FileMode::ExportMaterialsCsv.accepts(std::path::Path::new("M.CSV")));
        assert!(!FileMode::ExportMaterialsCsv.accepts(std::path::Path::new("m.json")));
        let mut dialog = FileDialog::new(
            FileMode::ExportMaterialsCsv,
            Some(std::path::Path::new("/tmp/beamburin-csv")),
            "beamburin-csv",
        );
        dialog.directory = std::env::temp_dir();
        dialog.file_name = "beamburin-csv".to_string();
        let path = dialog.resolve().unwrap();
        assert_eq!(
            path.extension().and_then(|value| value.to_str()),
            Some("csv")
        );
    }

    #[test]
    fn profile_libraries_use_json() {
        let mut dialog = FileDialog::new(
            FileMode::ExportProfiles,
            Some(std::path::Path::new("/tmp/profiles")),
            "profiles",
        );
        dialog.directory = std::env::temp_dir();
        dialog.file_name = "beamburin-profiles".to_string();
        let path = dialog.resolve().unwrap();
        assert_eq!(
            path.extension().and_then(|value| value.to_str()),
            Some("json")
        );
        assert!(FileMode::ImportProfiles.accepts(std::path::Path::new("a.json")));
        assert!(FileMode::ExportProfiles.filter_hint().contains("json"));
    }

    #[test]
    fn the_listing_chooses_an_icon_per_file_type() {
        assert_eq!(file_icon(std::path::Path::new("photo.PNG")), Icon::Image);
        assert_eq!(file_icon(std::path::Path::new("drawing.svg")), Icon::Page);
        assert_eq!(file_icon(std::path::Path::new("job.gcode")), Icon::Page);
        assert_eq!(file_icon(std::path::Path::new("notes.xyz")), Icon::File);
    }

    #[test]
    fn sizes_read_like_a_file_manager() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2 KB");
        assert_eq!(format_size(3 * 1024 * 1024), "3.0 MB");
    }

    #[test]
    fn new_folders_get_a_free_name() {
        let root = scratch("folders");
        let mut dialog = FileDialog::new(FileMode::ExportSvg, Some(&root), "a.svg");
        dialog.create_folder();
        assert!(root.join("New folder").is_dir());
        dialog.create_folder();
        assert!(root.join("New folder 2").is_dir());
        assert_eq!(
            dialog.selected.as_deref(),
            Some(root.join("New folder 2").as_path())
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_dialog_shows_the_system_style_actions() {
        use egui_kittest::kittest::Queryable as _;

        let root = scratch("actions");
        let dialog = FileDialog::new(FileMode::ImportFile, Some(&root), "");
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, dialog: &mut FileDialog| {
                let _ = dialog.show(ui.ctx());
            },
            dialog,
        );
        harness.run();
        assert!(harness.query_by_label("Cancel").is_some());
        assert!(harness.query_by_label("Open").is_some());
        assert!(harness.query_by_label("New folder").is_some());
        assert!(harness.query_by_label("Quick access").is_some());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_image_import_mode_only_accepts_images() {
        let dialog = FileDialog::new(FileMode::ImportImage, None, "");
        assert!(dialog.mode.accepts(Path::new("photo.PNG")));
        assert!(dialog.mode.accepts(Path::new("scan.bmp")));
        assert!(dialog.mode.accepts(Path::new("scan.webp")));
        assert!(!dialog.mode.accepts(Path::new("drawing.svg")));
        assert_eq!(dialog.mode.default_extension(), "png");
        assert_eq!(dialog.mode.action_label(), "Open");
    }

    #[test]
    fn import_rejects_missing_file() {
        let mut dialog = FileDialog::new(
            FileMode::ImportFile,
            Some(std::path::Path::new("/tmp")),
            "missing.svg",
        );
        dialog.file_name = "definitely-not-here-12345.svg".to_string();
        assert!(dialog.resolve().is_err());
    }
}
