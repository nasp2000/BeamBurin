use super::DrawingPrefs;
use serde::{Deserialize, Serialize};

/// One category of the preferences window.
///
/// Every setting is shown exactly once, in the category it belongs to, so the
/// window never becomes a flat list of unrelated controls. The categories and
/// their keywords are also the search index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Interface,
    Drawing,
    Images,
    Files,
    Machines,
    Shortcuts,
    Advanced,
}

impl Section {
    /// Every category, in the order shown in the window.
    pub const ALL: [Section; 8] = [
        Section::General,
        Section::Interface,
        Section::Drawing,
        Section::Images,
        Section::Files,
        Section::Machines,
        Section::Shortcuts,
        Section::Advanced,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Interface => "Interface",
            Section::Drawing => "Drawing and snapping",
            Section::Images => "Images",
            Section::Files => "Files and backup",
            Section::Machines => "Machines and profiles",
            Section::Shortcuts => "Shortcuts",
            Section::Advanced => "Advanced",
        }
    }

    /// A one-line description shown above the category's controls.
    pub fn hint(self) -> &'static str {
        match self {
            Section::General => "Units, text and confirmations.",
            Section::Interface => "Theme, canvas overlays and navigation.",
            Section::Drawing => "Grid spacing and every snapping target.",
            Section::Images => "Limits applied when a raster image is imported.",
            Section::Files => "Default folder, backups and recent projects.",
            Section::Machines => "Work areas and material libraries.",
            Section::Shortcuts => "Keyboard bindings for the main commands.",
            Section::Advanced => "Where the preferences are stored.",
        }
    }

    /// Extra words that find this category in the search box.
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Section::General => &["unit", "font", "text", "confirm", "discard", "language"],
            Section::Interface => &[
                "theme",
                "dark",
                "light",
                "rulers",
                "selection",
                "handles",
                "colour",
                "zoom",
                "guides",
                "group",
            ],
            Section::Drawing => &[
                "grid",
                "snap",
                "nodes",
                "endpoints",
                "centres",
                "midpoints",
                "intersections",
                "bounds",
                "tolerance",
            ],
            Section::Images => &["raster", "pixel", "resolution", "import", "bitmap", "photo"],
            Section::Files => &[
                "directory",
                "folder",
                "backup",
                "recent",
                "autosave",
                "project",
            ],
            Section::Machines => &[
                "machine",
                "profile",
                "material",
                "work area",
                "firmware",
                "preset",
            ],
            Section::Shortcuts => &["keyboard", "keys", "binding", "hotkey", "shortcut"],
            Section::Advanced => &["data", "path", "reset", "defaults", "storage"],
        }
    }

    /// True when the category label or one of its keywords contains `query`.
    ///
    /// The comparison ignores case and surrounding whitespace; an empty query
    /// matches every category.
    pub fn matches(self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        self.label().to_lowercase().contains(&query)
            || self
                .keywords()
                .iter()
                .any(|keyword| keyword.contains(&query))
    }

    /// The first category matching `query`, or `None` when nothing matches.
    pub fn first_match(query: &str) -> Option<Section> {
        Self::ALL.into_iter().find(|section| section.matches(query))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneralPrefs {
    pub default_unit: String,
    pub theme: String,
    pub confirm_destructive: bool,
    pub backup_enabled: bool,
    pub default_directory: String,
    /// Font used for new text objects; existing text keeps its own font.
    #[serde(default = "default_text_font")]
    pub text_font: String,
    /// Recently opened or saved project files, newest first.
    #[serde(default)]
    pub recent_projects: Vec<String>,
    /// The first-run tour has been finished or skipped.
    #[serde(default)]
    pub tour_seen: bool,
}

impl Default for GeneralPrefs {
    fn default() -> Self {
        Self {
            default_unit: "mm".to_string(),
            theme: "dark".to_string(),
            confirm_destructive: true,
            backup_enabled: true,
            default_directory: String::new(),
            text_font: default_text_font(),
            recent_projects: Vec::new(),
            tour_seen: false,
        }
    }
}

impl GeneralPrefs {
    pub fn validate(&self) -> Result<(), String> {
        if self.default_unit.is_empty() {
            return Err("default unit must not be empty".to_string());
        }
        if self.theme.is_empty() {
            return Err("theme must not be empty".to_string());
        }
        if self.text_font.trim().is_empty() {
            return Err("text font must not be empty".to_string());
        }
        Ok(())
    }
}

fn default_text_font() -> String {
    crate::textfont::BUNDLED_NAME.to_string()
}

/// A saved combination of panel visibility and canvas overlays.
///
/// The booleans are independent toggles, not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub layers_panel: bool,
    pub properties_panel: bool,
    pub rulers: bool,
    pub grid: bool,
    pub guides: bool,
    pub toolpaths: bool,
    /// The fixed tool panel; older preference files default to visible.
    #[serde(default = "default_tool_panel")]
    pub tool_panel: bool,
}

fn default_tool_panel() -> bool {
    true
}

impl Workspace {
    /// The layout a new installation starts with.
    pub fn initial() -> Self {
        Self {
            name: "Initial layout".to_string(),
            layers_panel: true,
            properties_panel: true,
            rulers: true,
            grid: true,
            guides: true,
            toolpaths: false,
            tool_panel: true,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("a workspace needs a name".to_string());
        }
        if self.name.chars().count() > 60 {
            return Err("a workspace name is limited to 60 characters".to_string());
        }
        Ok(())
    }
}

/// Saved workspaces, in the order they were created.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WorkspacePrefs {
    #[serde(default)]
    pub saved: Vec<Workspace>,
}

/// Largest number of saved workspaces.
pub const MAX_WORKSPACES: usize = 20;

impl WorkspacePrefs {
    /// Save a workspace, replacing the one with the same name.
    pub fn upsert(&mut self, workspace: Workspace) -> Result<(), String> {
        workspace.validate()?;
        let name = workspace.name.trim().to_string();
        if let Some(existing) = self
            .saved
            .iter_mut()
            .find(|candidate| candidate.name == name)
        {
            *existing = workspace;
            return Ok(());
        }
        if self.saved.len() >= MAX_WORKSPACES {
            return Err(format!(
                "at most {MAX_WORKSPACES} workspaces can be saved; delete one first"
            ));
        }
        let mut workspace = workspace;
        workspace.name = name;
        self.saved.push(workspace);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.saved.len();
        self.saved.retain(|workspace| workspace.name != name);
        self.saved.len() != before
    }

    pub fn find(&self, name: &str) -> Option<&Workspace> {
        self.saved.iter().find(|workspace| workspace.name == name)
    }

    fn validate(&self) -> Result<(), String> {
        if self.saved.len() > MAX_WORKSPACES {
            return Err(format!("at most {MAX_WORKSPACES} workspaces can be saved"));
        }
        let mut names = std::collections::HashSet::new();
        for workspace in &self.saved {
            workspace.validate()?;
            if !names.insert(workspace.name.trim()) {
                return Err(format!("duplicate workspace name: {}", workspace.name));
            }
        }
        Ok(())
    }
}

/// A named interface setup: theme, panel layout and keyboard bindings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InterfacePreset {
    pub name: String,
    pub theme: String,
    pub workspace: Workspace,
    pub shortcuts: super::shortcuts::Keymap,
}

/// Largest number of saved interface presets.
pub const MAX_INTERFACE_PRESETS: usize = 20;

impl InterfacePreset {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("an interface preset needs a name".to_string());
        }
        if self.name.chars().count() > 60 {
            return Err("an interface preset name is limited to 60 characters".to_string());
        }
        if self.theme != "dark" && self.theme != "light" {
            return Err("an interface preset theme must be dark or light".to_string());
        }
        self.workspace.validate()?;
        self.shortcuts.validate()?;
        Ok(())
    }
}

/// Saved interface presets, in the order they were created.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct InterfacePresetPrefs {
    #[serde(default)]
    pub saved: Vec<InterfacePreset>,
}

impl InterfacePresetPrefs {
    /// Save a preset, replacing the one with the same name.
    pub fn upsert(&mut self, preset: InterfacePreset) -> Result<(), String> {
        preset.validate()?;
        let name = preset.name.trim().to_string();
        let mut preset = preset;
        preset.name.clone_from(&name);
        if let Some(existing) = self.saved.iter_mut().find(|entry| entry.name == name) {
            *existing = preset;
            return Ok(());
        }
        if self.saved.len() >= MAX_INTERFACE_PRESETS {
            return Err(format!(
                "at most {MAX_INTERFACE_PRESETS} interface presets can be saved; delete one first"
            ));
        }
        self.saved.push(preset);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.saved.len();
        self.saved.retain(|preset| preset.name != name);
        self.saved.len() != before
    }

    pub fn find(&self, name: &str) -> Option<&InterfacePreset> {
        self.saved.iter().find(|preset| preset.name == name)
    }

    fn validate(&self) -> Result<(), String> {
        if self.saved.len() > MAX_INTERFACE_PRESETS {
            return Err(format!(
                "at most {MAX_INTERFACE_PRESETS} interface presets can be saved"
            ));
        }
        let mut names = std::collections::HashSet::new();
        for preset in &self.saved {
            preset.validate()?;
            if !names.insert(preset.name.trim()) {
                return Err(format!("duplicate interface preset name: {}", preset.name));
            }
        }
        Ok(())
    }
}

fn default_travel_speed_mm_min() -> f64 {
    3000.0
}

fn default_true() -> bool {
    true
}

/// A saved set of G-code output options.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct ExportPreset {
    pub name: String,
    /// Dialect id: `grbl`, `marlin`, `smoothie` or `linuxcnc`.
    pub dialect: String,
    pub decimals: u8,
    pub comments: bool,
    pub travel: bool,
    pub crlf: bool,
    pub smooth_mm: f64,
    /// Write circular runs as `G2`/`G3` arcs.
    #[serde(default)]
    pub arcs: bool,
    /// Work-area point that becomes the file origin.
    #[serde(default)]
    pub origin: crate::gcode::JobOrigin,
    /// Rapid positioning speed, in millimetres per minute.
    #[serde(default = "default_travel_speed_mm_min")]
    pub travel_speed_mm_min: f64,
    /// Reorder operations to shorten rapid moves between them.
    #[serde(default = "default_true")]
    pub assisted_ordering: bool,
    /// Shift the whole job so its lower-left corner is at (0, 0).
    #[serde(default)]
    pub offset_to_origin: bool,
    /// Remove collinear overlapping cut stretches in the same operation/power.
    #[serde(default)]
    pub remove_overlaps: bool,
    /// Run outline-cutting operations after engraving/fill operations.
    #[serde(default)]
    pub cuts_last: bool,
}

/// Largest number of saved export presets.
pub const MAX_EXPORT_PRESETS: usize = 20;

impl ExportPreset {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("an export preset needs a name".to_string());
        }
        if self.name.chars().count() > 60 {
            return Err("an export preset name is limited to 60 characters".to_string());
        }
        if crate::gcode::Dialect::from_id(&self.dialect).is_none() {
            return Err(format!("unknown G-code dialect: {}", self.dialect));
        }
        if self.decimals > 6 {
            return Err("coordinate decimals must be between 0 and 6".to_string());
        }
        if !self.smooth_mm.is_finite() || !(0.0..=5.0).contains(&self.smooth_mm) {
            return Err("smoothing must be between 0 and 5 mm".to_string());
        }
        if !self.travel_speed_mm_min.is_finite()
            || !(1.0..=1_000_000.0).contains(&self.travel_speed_mm_min)
        {
            return Err("travel speed must be between 1 and 1000000 mm/min".to_string());
        }
        Ok(())
    }
}

/// Saved export presets, in the order they were created.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ExportPresetPrefs {
    #[serde(default)]
    pub saved: Vec<ExportPreset>,
}

impl ExportPresetPrefs {
    /// Save a preset, replacing the one with the same name.
    pub fn upsert(&mut self, preset: ExportPreset) -> Result<(), String> {
        preset.validate()?;
        let name = preset.name.trim().to_string();
        let mut preset = preset;
        preset.name.clone_from(&name);
        if let Some(existing) = self.saved.iter_mut().find(|entry| entry.name == name) {
            *existing = preset;
            return Ok(());
        }
        if self.saved.len() >= MAX_EXPORT_PRESETS {
            return Err(format!(
                "at most {MAX_EXPORT_PRESETS} export presets can be saved; delete one first"
            ));
        }
        self.saved.push(preset);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.saved.len();
        self.saved.retain(|preset| preset.name != name);
        self.saved.len() != before
    }

    pub fn find(&self, name: &str) -> Option<&ExportPreset> {
        self.saved.iter().find(|preset| preset.name == name)
    }

    fn validate(&self) -> Result<(), String> {
        if self.saved.len() > MAX_EXPORT_PRESETS {
            return Err(format!(
                "at most {MAX_EXPORT_PRESETS} export presets can be saved"
            ));
        }
        let mut names = std::collections::HashSet::new();
        for preset in &self.saved {
            preset.validate()?;
            if !names.insert(preset.name.trim()) {
                return Err(format!("duplicate export preset name: {}", preset.name));
            }
        }
        Ok(())
    }
}

/// A saved set of image (PNG) export options.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageExportPreset {
    pub name: String,
    pub dpi: f64,
    /// The resolution was entered as a custom value instead of a preset.
    #[serde(default)]
    pub dpi_custom: bool,
    pub transparent: bool,
    pub margin_mm: f64,
    pub offset_x_mm: f64,
    pub offset_y_mm: f64,
    pub custom_size: bool,
    pub width_px: u32,
    pub height_px: u32,
    /// Keep the aspect ratio when a custom pixel size is used.
    #[serde(default = "default_true")]
    pub keep_aspect: bool,
    /// Frame the drawing bounds instead of the whole page.
    #[serde(default)]
    pub drawing: bool,
    /// Frame the current selection instead of the page or drawing.
    #[serde(default)]
    pub selection: bool,
    /// Let the margin extend past the page edge.
    #[serde(default)]
    pub allow_outside_page: bool,
}

impl ImageExportPreset {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("an image preset needs a name".to_string());
        }
        if self.name.chars().count() > 60 {
            return Err("an image preset name is limited to 60 characters".to_string());
        }
        if !self.dpi.is_finite() || !(10.0..=2400.0).contains(&self.dpi) {
            return Err("image resolution must be between 10 and 2400 dpi".to_string());
        }
        if !self.margin_mm.is_finite() || !(0.0..=100.0).contains(&self.margin_mm) {
            return Err("image margin must be between 0 and 100 mm".to_string());
        }
        for (axis, value) in [("X", self.offset_x_mm), ("Y", self.offset_y_mm)] {
            if !value.is_finite() || !(-1000.0..=1000.0).contains(&value) {
                return Err(format!(
                    "image {axis} offset must be between -1000 and 1000 mm"
                ));
            }
        }
        if !(1..=100_000).contains(&self.width_px) || !(1..=100_000).contains(&self.height_px) {
            return Err("image size must be between 1 and 100000 pixels".to_string());
        }
        if self.drawing && self.selection {
            return Err("image framing must be page, drawing or selection".to_string());
        }
        Ok(())
    }
}

/// A saved set of vector export options.
///
/// The format selects which dialog receives the preset; the layer selection and
/// the area stay with the document, because they change per export.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VectorExportPreset {
    pub name: String,
    /// `svg`, `dxf`, `pdf`, `eps` or `hpgl`.
    pub format: String,
    pub text_as_paths: bool,
    /// Only used by DXF.
    pub arcs: bool,
    /// Blank space kept around the exported region, in millimetres.
    #[serde(default)]
    pub margin_mm: f64,
    /// DXF drawing unit; `mm` or `in`.
    #[serde(default = "default_dxf_unit")]
    pub dxf_unit: String,
    /// Embed raster images as data URIs (SVG only).
    #[serde(default)]
    pub embed_images: bool,
    /// Frame the drawing bounds (`drawing`) or the whole page (`page`).
    #[serde(default = "default_vector_area")]
    pub area: String,
    /// Layer ids written by this preset; empty keeps every layer.
    #[serde(default)]
    pub layers: Vec<String>,
    /// Let the margin extend past the page edge.
    #[serde(default)]
    pub allow_outside_page: bool,
}

fn default_vector_area() -> String {
    "page".to_string()
}

fn default_dxf_unit() -> String {
    "mm".to_string()
}

impl VectorExportPreset {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("a vector preset needs a name".to_string());
        }
        if self.name.chars().count() > 60 {
            return Err("a vector preset name is limited to 60 characters".to_string());
        }
        if !matches!(self.format.as_str(), "svg" | "dxf" | "pdf" | "eps" | "hpgl") {
            return Err(format!("unknown vector format: {}", self.format));
        }
        if !self.margin_mm.is_finite() || !(0.0..=100.0).contains(&self.margin_mm) {
            return Err("vector export margin must be between 0 and 100 mm".to_string());
        }
        if !matches!(self.dxf_unit.as_str(), "mm" | "in") {
            return Err(format!("unknown DXF unit: {}", self.dxf_unit));
        }
        if !matches!(self.area.as_str(), "page" | "drawing" | "selection") {
            return Err(format!("unknown vector area: {}", self.area));
        }
        if self.layers.len() > 10_000 {
            return Err("a vector preset can list at most 10000 layers".to_string());
        }
        let mut seen = std::collections::HashSet::new();
        for id in &self.layers {
            if id.trim().is_empty() {
                return Err("a vector preset layer id cannot be empty".to_string());
            }
            if !seen.insert(id) {
                return Err(format!("duplicate vector preset layer id: {id}"));
            }
        }
        Ok(())
    }
}

/// Saved image export presets, in the order they were created.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ImageExportPresetPrefs {
    #[serde(default)]
    pub saved: Vec<ImageExportPreset>,
}

impl ImageExportPresetPrefs {
    pub fn upsert(&mut self, preset: ImageExportPreset) -> Result<(), String> {
        preset.validate()?;
        let name = preset.name.trim().to_string();
        let mut preset = preset;
        preset.name.clone_from(&name);
        if let Some(existing) = self.saved.iter_mut().find(|entry| entry.name == name) {
            *existing = preset;
            return Ok(());
        }
        if self.saved.len() >= MAX_EXPORT_PRESETS {
            return Err(format!(
                "at most {MAX_EXPORT_PRESETS} image presets can be saved; delete one first"
            ));
        }
        self.saved.push(preset);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.saved.len();
        self.saved.retain(|preset| preset.name != name);
        self.saved.len() != before
    }

    pub fn find(&self, name: &str) -> Option<&ImageExportPreset> {
        self.saved.iter().find(|preset| preset.name == name)
    }

    fn validate(&self) -> Result<(), String> {
        if self.saved.len() > MAX_EXPORT_PRESETS {
            return Err(format!(
                "at most {MAX_EXPORT_PRESETS} image presets can be saved"
            ));
        }
        let mut names = std::collections::HashSet::new();
        for preset in &self.saved {
            preset.validate()?;
            if !names.insert(preset.name.trim()) {
                return Err(format!("duplicate image preset name: {}", preset.name));
            }
        }
        Ok(())
    }
}

/// Saved vector export presets, in the order they were created.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct VectorExportPresetPrefs {
    #[serde(default)]
    pub saved: Vec<VectorExportPreset>,
}

impl VectorExportPresetPrefs {
    pub fn upsert(&mut self, preset: VectorExportPreset) -> Result<(), String> {
        preset.validate()?;
        let name = preset.name.trim().to_string();
        let mut preset = preset;
        preset.name.clone_from(&name);
        if let Some(existing) = self.saved.iter_mut().find(|entry| entry.name == name) {
            *existing = preset;
            return Ok(());
        }
        if self.saved.len() >= MAX_EXPORT_PRESETS {
            return Err(format!(
                "at most {MAX_EXPORT_PRESETS} vector presets can be saved; delete one first"
            ));
        }
        self.saved.push(preset);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.saved.len();
        self.saved.retain(|preset| preset.name != name);
        self.saved.len() != before
    }

    pub fn find(&self, name: &str) -> Option<&VectorExportPreset> {
        self.saved.iter().find(|preset| preset.name == name)
    }

    fn validate(&self) -> Result<(), String> {
        if self.saved.len() > MAX_EXPORT_PRESETS {
            return Err(format!(
                "at most {MAX_EXPORT_PRESETS} vector presets can be saved"
            ));
        }
        let mut names = std::collections::HashSet::new();
        for preset in &self.saved {
            preset.validate()?;
            if !names.insert(preset.name.trim()) {
                return Err(format!("duplicate vector preset name: {}", preset.name));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppPreferences {
    pub general: GeneralPrefs,
    pub drawing: DrawingPrefs,
    #[serde(default)]
    pub workspaces: WorkspacePrefs,
    #[serde(default)]
    pub shortcuts: super::shortcuts::Keymap,
    #[serde(default)]
    pub interface_presets: InterfacePresetPrefs,
    #[serde(default)]
    pub export_presets: ExportPresetPrefs,
    #[serde(default)]
    pub image_export_presets: ImageExportPresetPrefs,
    #[serde(default)]
    pub vector_export_presets: VectorExportPresetPrefs,
}

fn default_snap_step() -> f64 {
    1.0
}

/// File used inside the application data directory.
pub const PREFERENCES_FILE: &str = "preferences.json";

pub fn default_path() -> std::path::PathBuf {
    crate::config::paths::data_dir().join(PREFERENCES_FILE)
}

impl AppPreferences {
    /// Load preferences, or defaults when the file does not exist.
    pub fn load_or_default(path: &std::path::Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        let preferences: Self =
            serde_json::from_str(&text).map_err(|error| format!("invalid preferences: {error}"))?;
        preferences.validate()?;
        Ok(preferences)
    }

    /// Save preferences atomically.
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, text).map_err(|error| error.to_string())?;
        std::fs::rename(&temporary, path).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        self.general.validate()?;
        self.drawing.validate()?;
        self.workspaces.validate()?;
        self.shortcuts.validate()?;
        self.interface_presets.validate()?;
        self.export_presets.validate()?;
        self.image_export_presets.validate()?;
        self.vector_export_presets.validate()?;
        Ok(())
    }

    /// Restore the defaults of one category, leaving every other category alone.
    ///
    /// The recent-project list is history rather than a setting, so even a full
    /// reset keeps it.
    pub fn reset_section(&mut self, section: Section) {
        let defaults = Self::default();
        match section {
            Section::General => {
                self.general
                    .default_unit
                    .clone_from(&defaults.general.default_unit);
                self.general
                    .text_font
                    .clone_from(&defaults.general.text_font);
                self.general.confirm_destructive = defaults.general.confirm_destructive;
            }
            Section::Interface => {
                self.general.theme.clone_from(&defaults.general.theme);
                self.drawing.show_rulers = defaults.drawing.show_rulers;
                self.drawing.show_selection = defaults.drawing.show_selection;
                self.drawing
                    .selection_color
                    .clone_from(&defaults.drawing.selection_color);
                self.drawing
                    .handle_style
                    .clone_from(&defaults.drawing.handle_style);
                self.drawing.zoom_step = defaults.drawing.zoom_step;
                self.drawing.scroll_zoom_step = defaults.drawing.scroll_zoom_step;
                self.drawing.select_whole_group = defaults.drawing.select_whole_group;
                self.drawing.guides_visible = defaults.drawing.guides_visible;
            }
            Section::Drawing => {
                self.drawing.grid_spacing_mm = defaults.drawing.grid_spacing_mm;
                self.drawing.snap_tolerance_px = defaults.drawing.snap_tolerance_px;
                self.drawing.snap_step_mm = defaults.drawing.snap_step_mm;
                self.drawing.snap_enabled = defaults.drawing.snap_enabled;
                self.drawing.snap_nodes = defaults.drawing.snap_nodes;
                self.drawing.snap_endpoints = defaults.drawing.snap_endpoints;
                self.drawing.snap_centers = defaults.drawing.snap_centers;
                self.drawing.snap_midpoints = defaults.drawing.snap_midpoints;
                self.drawing.snap_intersections = defaults.drawing.snap_intersections;
                self.drawing.snap_limits = defaults.drawing.snap_limits;
                self.drawing.snap_guides = defaults.drawing.snap_guides;
            }
            Section::Images => {
                self.drawing.max_image_pixels = defaults.drawing.max_image_pixels;
            }
            Section::Files => {
                self.general
                    .default_directory
                    .clone_from(&defaults.general.default_directory);
                self.general.backup_enabled = defaults.general.backup_enabled;
            }
            Section::Machines => {}
            Section::Shortcuts => {
                self.shortcuts.reset_all();
            }
            Section::Advanced => {
                let recent = std::mem::take(&mut self.general.recent_projects);
                *self = defaults;
                self.general.recent_projects = recent;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_valid() {
        assert!(AppPreferences::default().validate().is_ok());
    }

    #[test]
    fn reject_empty_unit() {
        let mut p = AppPreferences::default();
        p.general.default_unit = String::new();
        assert!(p.validate().is_err());
    }

    #[test]
    fn reject_bad_drawing() {
        let mut p = AppPreferences::default();
        p.drawing.grid_spacing_mm = 0.0;
        assert!(p.validate().is_err());
    }

    #[test]
    fn the_first_run_is_dark_and_shows_the_tour() {
        let preferences = AppPreferences::default();
        assert_eq!(preferences.general.theme, "dark");
        assert!(!preferences.general.tour_seen);
        assert!(preferences.validate().is_ok());
    }

    #[test]
    fn old_preferences_receive_the_bundled_text_font() {
        let json = r#"{"default_unit":"mm","theme":"light","confirm_destructive":true,"backup_enabled":true,"default_directory":""}"#;
        let general: GeneralPrefs = serde_json::from_str(json).unwrap();
        assert_eq!(general.text_font, crate::textfont::BUNDLED_NAME);
        assert!(general.validate().is_ok());
    }

    #[test]
    fn an_empty_text_font_is_rejected() {
        let mut preferences = AppPreferences::default();
        preferences.general.text_font = "   ".to_string();
        assert!(preferences.validate().is_err());
    }

    #[test]
    fn missing_file_loads_defaults() {
        let path = std::env::temp_dir().join("bw_prefs_missing.json");
        let _ = std::fs::remove_file(&path);
        let preferences = AppPreferences::load_or_default(&path).unwrap();
        assert_eq!(preferences.general.theme, "dark");
        assert_eq!(preferences.drawing.grid_spacing_mm, 10.0);
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = std::env::temp_dir().join("bw_prefs_roundtrip.json");
        let _ = std::fs::remove_file(&path);
        let mut preferences = AppPreferences::default();
        preferences.drawing.grid_spacing_mm = 5.0;
        preferences.drawing.snap_enabled = true;
        preferences.drawing.snap_nodes = true;
        preferences.drawing.snap_centers = true;
        preferences.drawing.snap_intersections = true;
        preferences.drawing.snap_guides = true;
        preferences.drawing.guides_visible = false;
        preferences.drawing.selection_color = "#FF0000".to_string();
        preferences.drawing.handle_style = "circle".to_string();
        preferences.drawing.zoom_step = 1.5;
        preferences.drawing.select_whole_group = false;
        preferences.drawing.scroll_zoom_step = 1.2;
        preferences.drawing.max_image_pixels = 20_000_000;
        preferences.drawing.show_selection = false;
        preferences.general.theme = "dark".to_string();
        preferences.save(&path).unwrap();
        let loaded = AppPreferences::load_or_default(&path).unwrap();
        assert_eq!(loaded.drawing.grid_spacing_mm, 5.0);
        assert!(loaded.drawing.snap_enabled);
        assert!(loaded.drawing.snap_nodes);
        assert!(!loaded.drawing.snap_endpoints);
        assert!(loaded.drawing.snap_centers);
        assert!(loaded.drawing.snap_intersections);
        assert!(loaded.drawing.snap_guides);
        assert!(!loaded.drawing.guides_visible);
        assert_eq!(loaded.drawing.selection_color, "#FF0000");
        assert_eq!(loaded.drawing.handle_style, "circle");
        assert!((loaded.drawing.zoom_step - 1.5).abs() < 1e-9);
        assert!(!loaded.drawing.select_whole_group);
        assert!((loaded.drawing.scroll_zoom_step - 1.2).abs() < 1e-9);
        assert_eq!(loaded.drawing.max_image_pixels, 20_000_000);
        assert!(!loaded.drawing.show_selection);
        assert!(!loaded.drawing.snap_midpoints);
        assert_eq!(loaded.general.theme, "dark");
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn invalid_drawing_appearance_is_rejected() {
        let mut preferences = AppPreferences::default();
        preferences.drawing.selection_color = "red".to_string();
        assert!(preferences.validate().is_err());
        preferences.drawing.selection_color = "#000000".to_string();
        preferences.drawing.handle_style = "triangle".to_string();
        assert!(preferences.validate().is_err());
        preferences.drawing.handle_style = "square".to_string();
        preferences.drawing.zoom_step = 1.0;
        assert!(preferences.validate().is_err());
        preferences.drawing.zoom_step = 1.25;
        preferences.drawing.scroll_zoom_step = 5.0;
        assert!(preferences.validate().is_err());
        preferences.drawing.scroll_zoom_step = 1.15;
        preferences.drawing.max_image_pixels = 10;
        assert!(preferences.validate().is_err());
    }

    #[test]
    fn invalid_preferences_file_is_rejected() {
        let path = std::env::temp_dir().join("bw_prefs_invalid.json");
        std::fs::write(&path, "{not json").unwrap();
        assert!(AppPreferences::load_or_default(&path).is_err());
        let _ = std::fs::remove_file(&path);
        let mut preferences = AppPreferences::default();
        preferences.drawing.snap_step_mm = 0.0;
        assert!(preferences.save(&path).is_err());
    }

    #[test]
    fn round_trip_serde() {
        let p = AppPreferences::default();
        let s = serde_json::to_string(&p).unwrap();
        let q: AppPreferences = serde_json::from_str(&s).unwrap();
        assert_eq!(q.general.theme, p.general.theme);
    }

    fn sample_preset(name: &str) -> InterfacePreset {
        InterfacePreset {
            name: name.to_string(),
            theme: "dark".to_string(),
            workspace: Workspace::initial(),
            shortcuts: super::super::shortcuts::Keymap::default(),
        }
    }

    #[test]
    fn interface_presets_are_saved_replaced_and_removed() {
        let mut presets = InterfacePresetPrefs::default();
        presets.upsert(sample_preset("Workshop")).unwrap();
        presets.upsert(sample_preset("Presentation")).unwrap();
        assert_eq!(presets.saved.len(), 2);
        let mut changed = sample_preset("Workshop");
        changed.theme = "light".to_string();
        presets.upsert(changed).unwrap();
        assert_eq!(presets.saved.len(), 2);
        assert_eq!(presets.find("Workshop").unwrap().theme, "light");
        assert!(presets.remove("Workshop"));
        assert!(!presets.remove("Workshop"));
        assert_eq!(presets.saved.len(), 1);
    }

    #[test]
    fn interface_presets_are_validated() {
        let mut presets = InterfacePresetPrefs::default();
        let mut blank = sample_preset("  ");
        assert!(presets.upsert(blank.clone()).is_err());
        blank.name = "Bad theme".to_string();
        blank.theme = "blue".to_string();
        assert!(presets.upsert(blank.clone()).is_err());
        blank.theme = "dark".to_string();
        blank
            .shortcuts
            .assign_text(super::super::shortcuts::Command::New, "Ctrl+S")
            .ok();
        // A direct duplicate is rejected by the keymap validation.
        blank
            .shortcuts
            .assign_text(super::super::shortcuts::Command::New, "Ctrl+N")
            .ok();
        assert!(presets.upsert(blank).is_ok());

        let mut duplicate = InterfacePresetPrefs {
            saved: vec![sample_preset("Same"), sample_preset("Same")],
        };
        assert!(duplicate.validate().is_err());
        duplicate.saved.pop();
        assert!(duplicate.validate().is_ok());

        presets.saved.clear();
        for index in 0..MAX_INTERFACE_PRESETS {
            presets
                .upsert(sample_preset(&format!("Preset {index}")))
                .unwrap();
        }
        assert!(presets.upsert(sample_preset("One too many")).is_err());
    }

    fn sample_export(name: &str) -> ExportPreset {
        ExportPreset {
            name: name.to_string(),
            dialect: "grbl".to_string(),
            decimals: 3,
            comments: true,
            travel: true,
            crlf: false,
            smooth_mm: 0.5,
            arcs: true,
            origin: crate::gcode::JobOrigin::default(),
            travel_speed_mm_min: 3000.0,
            assisted_ordering: true,
            offset_to_origin: false,
            remove_overlaps: false,
            cuts_last: false,
        }
    }

    #[test]
    fn an_export_preset_without_arcs_still_loads() {
        let json = r#"{"name":"Old","dialect":"grbl","decimals":3,"comments":true,"travel":true,"crlf":false,"smooth_mm":0.0}"#;
        let preset: ExportPreset = serde_json::from_str(json).unwrap();
        assert!(!preset.arcs, "older presets keep arcs off");
        assert!(preset.validate().is_ok());
    }

    #[test]
    fn export_presets_are_saved_replaced_and_removed() {
        let mut presets = ExportPresetPrefs::default();
        presets.upsert(sample_export("Fast")).unwrap();
        presets.upsert(sample_export("Fine")).unwrap();
        assert_eq!(presets.saved.len(), 2);
        let mut replaced = sample_export("Fast");
        replaced.dialect = "linuxcnc".to_string();
        presets.upsert(replaced).unwrap();
        assert_eq!(presets.saved.len(), 2);
        assert_eq!(presets.find("Fast").unwrap().dialect, "linuxcnc");
        assert!(presets.remove("Fast"));
        assert!(!presets.remove("Fast"));
        assert_eq!(presets.saved.len(), 1);
    }

    #[test]
    fn export_presets_are_validated() {
        let mut presets = ExportPresetPrefs::default();
        let mut blank = sample_export("  ");
        assert!(presets.upsert(blank.clone()).is_err());
        blank.name = "Bad".to_string();
        blank.dialect = "unknown".to_string();
        assert!(presets.upsert(blank.clone()).is_err());
        blank.dialect = "grbl".to_string();
        blank.decimals = 7;
        assert!(presets.upsert(blank.clone()).is_err());
        blank.decimals = 3;
        blank.smooth_mm = 6.0;
        assert!(presets.upsert(blank.clone()).is_err());
        blank.smooth_mm = 1.0;
        assert!(presets.upsert(blank).is_ok());

        let mut duplicate = ExportPresetPrefs {
            saved: vec![sample_export("Same"), sample_export("Same")],
        };
        assert!(duplicate.validate().is_err());
        duplicate.saved.pop();
        assert!(duplicate.validate().is_ok());

        presets.saved.clear();
        for index in 0..MAX_EXPORT_PRESETS {
            presets
                .upsert(sample_export(&format!("Preset {index}")))
                .unwrap();
        }
        assert!(presets.upsert(sample_export("One too many")).is_err());
    }

    fn sample_image(name: &str) -> ImageExportPreset {
        ImageExportPreset {
            name: name.to_string(),
            dpi: 300.0,
            dpi_custom: false,
            transparent: false,
            margin_mm: 5.0,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            custom_size: true,
            width_px: 2480,
            height_px: 3508,
            keep_aspect: true,
            drawing: false,
            selection: false,
            allow_outside_page: false,
        }
    }

    #[test]
    fn the_outside_page_flag_is_optional_and_round_trips() {
        let mut image = sample_image("Outside");
        image.allow_outside_page = true;
        image.dpi_custom = true;
        let json = serde_json::to_string(&image).unwrap();
        let loaded: ImageExportPreset = serde_json::from_str(&json).unwrap();
        assert!(loaded.allow_outside_page);
        assert!(loaded.dpi_custom);

        let mut vector = sample_vector("Outside vector");
        vector.allow_outside_page = true;
        let json = serde_json::to_string(&vector).unwrap();
        let loaded: VectorExportPreset = serde_json::from_str(&json).unwrap();
        assert!(loaded.allow_outside_page);

        let legacy = r#"{"name":"Old","dpi":300,"transparent":false,"margin_mm":0,"offset_x_mm":0,"offset_y_mm":0,"custom_size":true,"width_px":100,"height_px":100}"#;
        let loaded: ImageExportPreset = serde_json::from_str(legacy).unwrap();
        assert!(!loaded.allow_outside_page);
        let legacy = r#"{"name":"Old","format":"svg","text_as_paths":false,"arcs":false}"#;
        let loaded: VectorExportPreset = serde_json::from_str(legacy).unwrap();
        assert!(!loaded.allow_outside_page);
    }

    #[test]
    fn an_image_preset_without_the_aspect_link_still_loads() {
        let json = r#"{"name":"Old","dpi":300,"transparent":false,"margin_mm":0,"offset_x_mm":0,"offset_y_mm":0,"custom_size":true,"width_px":100,"height_px":100}"#;
        let preset: ImageExportPreset = serde_json::from_str(json).unwrap();
        assert!(preset.keep_aspect);
        assert!(!preset.drawing);
        assert!(!preset.selection);
    }

    #[test]
    fn preset_framing_survives_a_json_round_trip() {
        let mut image = sample_image("Selected image");
        image.selection = true;
        let json = serde_json::to_string(&image).unwrap();
        let image: ImageExportPreset = serde_json::from_str(&json).unwrap();
        assert!(image.selection);
        assert!(!image.drawing);

        let mut vector = sample_vector("Selected vector");
        vector.area = "selection".to_string();
        vector.layers = vec!["layer-a".to_string(), "layer-b".to_string()];
        let json = serde_json::to_string(&vector).unwrap();
        let vector: VectorExportPreset = serde_json::from_str(&json).unwrap();
        assert_eq!(vector.area, "selection");
        assert_eq!(vector.layers, vec!["layer-a", "layer-b"]);
    }

    #[test]
    fn image_presets_are_saved_replaced_and_removed() {
        let mut presets = ImageExportPresetPrefs::default();
        presets.upsert(sample_image("Photo")).unwrap();
        presets.upsert(sample_image("Draft")).unwrap();
        assert_eq!(presets.saved.len(), 2);
        let mut replaced = sample_image("Photo");
        replaced.dpi = 600.0;
        presets.upsert(replaced).unwrap();
        assert_eq!(presets.saved.len(), 2);
        assert!((presets.find("Photo").unwrap().dpi - 600.0).abs() < f64::EPSILON);
        assert!(presets.remove("Photo"));
        assert!(!presets.remove("Photo"));
        assert_eq!(presets.saved.len(), 1);
    }

    #[test]
    fn image_presets_are_validated() {
        let mut presets = ImageExportPresetPrefs::default();
        let mut bad = sample_image("  ");
        assert!(presets.upsert(bad.clone()).is_err());
        bad.name = "Bad".to_string();
        bad.dpi = 5.0;
        assert!(presets.upsert(bad.clone()).is_err());
        bad.dpi = 300.0;
        bad.margin_mm = -1.0;
        assert!(presets.upsert(bad.clone()).is_err());
        bad.margin_mm = 0.0;
        bad.offset_x_mm = f64::NAN;
        assert!(presets.upsert(bad.clone()).is_err());
        bad.offset_x_mm = 0.0;
        bad.width_px = 0;
        assert!(presets.upsert(bad.clone()).is_err());
        bad.width_px = 2480;
        bad.drawing = true;
        bad.selection = true;
        assert!(presets.upsert(bad.clone()).is_err());
        bad.selection = false;
        assert!(presets.upsert(bad).is_ok());

        let mut duplicate = ImageExportPresetPrefs {
            saved: vec![sample_image("Same"), sample_image("Same")],
        };
        assert!(duplicate.validate().is_err());
        duplicate.saved.pop();
        assert!(duplicate.validate().is_ok());
    }

    fn sample_vector(name: &str) -> VectorExportPreset {
        VectorExportPreset {
            name: name.to_string(),
            format: "dxf".to_string(),
            text_as_paths: true,
            arcs: true,
            margin_mm: 0.0,
            dxf_unit: "mm".to_string(),
            embed_images: false,
            area: "page".to_string(),
            layers: Vec::new(),
            allow_outside_page: false,
        }
    }

    #[test]
    fn vector_presets_are_saved_replaced_and_removed() {
        let mut presets = VectorExportPresetPrefs::default();
        presets.upsert(sample_vector("Cut")).unwrap();
        presets.upsert(sample_vector("Engrave")).unwrap();
        assert_eq!(presets.saved.len(), 2);
        let mut replaced = sample_vector("Cut");
        replaced.format = "svg".to_string();
        presets.upsert(replaced).unwrap();
        assert_eq!(presets.find("Cut").unwrap().format, "svg");
        assert!(presets.remove("Cut"));
        assert!(!presets.remove("Cut"));
        assert_eq!(presets.saved.len(), 1);
    }

    #[test]
    fn vector_presets_are_validated() {
        let mut presets = VectorExportPresetPrefs::default();
        let mut bad = sample_vector("  ");
        assert!(presets.upsert(bad.clone()).is_err());
        bad.name = "Bad".to_string();
        bad.format = "dwf".to_string();
        assert!(presets.upsert(bad.clone()).is_err());
        bad.format = "hpgl".to_string();
        bad.margin_mm = -1.0;
        assert!(presets.upsert(bad.clone()).is_err());
        bad.margin_mm = 5.0;
        bad.dxf_unit = "furlong".to_string();
        assert!(presets.upsert(bad.clone()).is_err());
        bad.dxf_unit = "in".to_string();
        bad.area = "selection".to_string();
        assert!(presets.upsert(bad.clone()).is_ok());
        bad.area = "other".to_string();
        assert!(presets.upsert(bad.clone()).is_err());
        bad.area = "page".to_string();
        bad.layers = vec![String::new()];
        assert!(presets.upsert(bad.clone()).is_err());
        bad.layers = vec!["layer-1".to_string(), "layer-1".to_string()];
        assert!(presets.upsert(bad.clone()).is_err());
        bad.layers = vec!["layer-1".to_string()];
        assert!(presets.upsert(bad).is_ok());

        let mut duplicate = VectorExportPresetPrefs {
            saved: vec![sample_vector("Same"), sample_vector("Same")],
        };
        assert!(duplicate.validate().is_err());
        duplicate.saved.pop();
        assert!(duplicate.validate().is_ok());
    }

    #[test]
    fn a_vector_preset_without_a_margin_still_loads() {
        let json = r#"{"name":"Old","format":"svg","text_as_paths":false,"arcs":false}"#;
        let preset: VectorExportPreset = serde_json::from_str(json).unwrap();
        assert!(preset.margin_mm.abs() < f64::EPSILON);
        assert_eq!(preset.area, "page");
        assert_eq!(preset.layers, Vec::<String>::new());
    }

    #[test]
    fn a_preferences_file_without_the_new_preset_groups_still_loads() {
        let mut value = serde_json::to_value(AppPreferences::default()).unwrap();
        let object = value.as_object_mut().unwrap();
        object.remove("image_export_presets");
        object.remove("vector_export_presets");
        let preferences: AppPreferences = serde_json::from_value(value).unwrap();
        assert_eq!(preferences.image_export_presets.saved.len(), 0);
        assert_eq!(preferences.vector_export_presets.saved.len(), 0);
    }

    #[test]
    fn an_old_workspace_without_the_tool_panel_still_loads() {
        let json = r#"{"name":"Old","layers_panel":true,"properties_panel":false,"rulers":true,"grid":true,"guides":false,"toolpaths":true}"#;
        let workspace: Workspace = serde_json::from_str(json).unwrap();
        assert!(workspace.tool_panel, "older files show the tool panel");
        let json = serde_json::to_string(&workspace).unwrap();
        let loaded: Workspace = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, workspace);
    }

    #[test]
    fn workspaces_are_saved_replaced_and_removed() {
        let mut prefs = WorkspacePrefs::default();
        assert_eq!(prefs.saved.len(), 0);
        prefs
            .upsert(Workspace {
                name: "Drawing".to_string(),
                grid: false,
                ..Workspace::initial()
            })
            .unwrap();
        prefs.upsert(Workspace::initial()).unwrap();
        assert_eq!(prefs.saved.len(), 2);
        // Saving the same name replaces it instead of adding a duplicate.
        prefs
            .upsert(Workspace {
                name: "Drawing".to_string(),
                toolpaths: true,
                ..Workspace::initial()
            })
            .unwrap();
        assert_eq!(prefs.saved.len(), 2);
        assert!(prefs.find("Drawing").unwrap().toolpaths);
        assert!(prefs.remove("Drawing"));
        assert!(!prefs.remove("Drawing"));
        assert_eq!(prefs.saved.len(), 1);
    }

    #[test]
    fn workspace_names_and_counts_are_validated() {
        let mut prefs = WorkspacePrefs::default();
        assert!(
            prefs
                .upsert(Workspace {
                    name: "   ".to_string(),
                    ..Workspace::initial()
                })
                .is_err()
        );
        for index in 0..MAX_WORKSPACES {
            prefs
                .upsert(Workspace {
                    name: format!("Workspace {index}"),
                    ..Workspace::initial()
                })
                .unwrap();
        }
        assert!(
            prefs
                .upsert(Workspace {
                    name: "One too many".to_string(),
                    ..Workspace::initial()
                })
                .is_err()
        );
        let mut duplicate = WorkspacePrefs {
            saved: vec![Workspace::initial(), Workspace::initial()],
        };
        assert!(duplicate.validate().is_err());
        duplicate.saved.pop();
        assert!(duplicate.validate().is_ok());
        duplicate.saved[0].name = "x".repeat(61);
        assert!(duplicate.validate().is_err());
    }

    #[test]
    fn the_initial_layout_is_the_documented_one() {
        let layout = Workspace::initial();
        assert!(layout.layers_panel);
        assert!(layout.properties_panel);
        assert!(layout.rulers);
        assert!(layout.grid);
        assert!(layout.guides);
        assert!(!layout.toolpaths);
        assert!(layout.validate().is_ok());
    }

    #[test]
    fn old_preferences_load_without_workspaces() {
        let json = r#"{"general":{"default_unit":"mm","theme":"dark","confirm_destructive":true,
            "backup_enabled":true,"default_directory":""},
            "drawing":{"grid_spacing_mm":10.0,"snap_tolerance_px":8.0,"show_rulers":true}}"#;
        let preferences: AppPreferences = serde_json::from_str(json).unwrap();
        assert_eq!(preferences.workspaces.saved.len(), 0);
        assert!(preferences.validate().is_ok());
    }

    #[test]
    fn every_section_has_a_unique_label_hint_and_keywords() {
        let mut labels = Vec::new();
        for section in Section::ALL {
            assert_ne!(section.label().trim(), "");
            assert_ne!(section.hint().trim(), "");
            assert!(matches!(section.keywords(), [_, ..]));
            assert!(
                !labels.contains(&section.label()),
                "duplicate label {}",
                section.label()
            );
            labels.push(section.label());
            for keyword in section.keywords() {
                assert_ne!(keyword.trim(), "");
                assert_eq!(*keyword, keyword.to_lowercase());
            }
        }
        assert_eq!(labels.len(), Section::ALL.len());
    }

    #[test]
    fn search_matches_labels_keywords_and_ignores_case() {
        for section in Section::ALL {
            assert!(section.matches(""));
            assert!(section.matches("   "));
            assert!(section.matches(&section.label().to_lowercase()));
            assert!(section.matches(&section.label().to_uppercase()));
            let keyword = section.keywords()[0];
            assert!(section.matches(keyword));
            assert!(section.matches(&keyword.to_uppercase()));
        }
        assert!(Section::Drawing.matches("snap"));
        assert!(Section::Drawing.matches("  SNAP  "));
        assert!(Section::Images.matches("pixel"));
        assert!(!Section::General.matches("snap"));
        assert!(!Section::General.matches("nothing-matches-this"));
    }

    #[test]
    fn first_match_finds_a_category_or_nothing() {
        assert_eq!(Section::first_match(""), Some(Section::General));
        assert_eq!(Section::first_match("pixel"), Some(Section::Images));
        assert_eq!(Section::first_match("backup"), Some(Section::Files));
        assert_eq!(Section::first_match("nothing-matches-this"), None);
    }

    #[test]
    fn reset_section_only_touches_its_own_category() {
        let mut preferences = AppPreferences::default();
        preferences.general.default_unit = "in".to_string();
        preferences.general.theme = "light".to_string();
        preferences.general.backup_enabled = false;
        preferences.drawing.grid_spacing_mm = 2.5;
        preferences.drawing.snap_enabled = true;
        preferences.drawing.max_image_pixels = 2_000_000;
        preferences.drawing.zoom_step = 1.5;

        preferences.reset_section(Section::Drawing);
        let defaults = AppPreferences::default();
        assert!(
            (preferences.drawing.grid_spacing_mm - defaults.drawing.grid_spacing_mm).abs() < 1e-9
        );
        assert_eq!(
            preferences.drawing.snap_enabled,
            defaults.drawing.snap_enabled
        );
        // Other categories are untouched.
        assert_eq!(preferences.general.default_unit, "in");
        assert_eq!(preferences.general.theme, "light");
        assert!(!preferences.general.backup_enabled);
        assert_eq!(preferences.drawing.max_image_pixels, 2_000_000);
        assert!((preferences.drawing.zoom_step - 1.5).abs() < 1e-9);
        assert!(preferences.validate().is_ok());
    }

    #[test]
    fn every_category_resets_to_a_valid_state() {
        for section in Section::ALL {
            let mut preferences = AppPreferences::default();
            preferences.general.default_unit = "in".to_string();
            preferences.general.theme = "light".to_string();
            preferences.drawing.grid_spacing_mm = 3.0;
            preferences.drawing.snap_enabled = true;
            preferences.drawing.max_image_pixels = 2_000_000;
            preferences.general.backup_enabled = false;
            preferences.reset_section(section);
            assert!(
                preferences.validate().is_ok(),
                "{} left an invalid state",
                section.label()
            );
        }
    }

    #[test]
    fn reset_all_keeps_the_recent_projects() {
        let mut preferences = AppPreferences::default();
        preferences.general.recent_projects = vec!["/tmp/a.bwp".to_string()];
        preferences.general.default_unit = "in".to_string();
        preferences.drawing.grid_spacing_mm = 4.0;
        preferences.drawing.snap_nodes = true;
        preferences.drawing.max_image_pixels = 3_000_000;
        preferences.reset_section(Section::Advanced);
        let defaults = AppPreferences::default();
        assert_eq!(preferences.general.recent_projects.len(), 1);
        assert_eq!(preferences.general.recent_projects[0], "/tmp/a.bwp");
        assert_eq!(
            preferences.general.default_unit,
            defaults.general.default_unit
        );
        assert!(
            (preferences.drawing.grid_spacing_mm - defaults.drawing.grid_spacing_mm).abs() < 1e-9
        );
        assert_eq!(preferences.drawing.snap_nodes, defaults.drawing.snap_nodes);
        assert_eq!(
            preferences.drawing.max_image_pixels,
            defaults.drawing.max_image_pixels
        );
    }
}
