use serde::{Deserialize, Serialize};

/// How a raster image is converted to burn/no-burn dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ImageMode {
    /// Burn pixels darker than the threshold.
    #[default]
    Threshold,
    /// Floyd–Steinberg error diffusion.
    FloydSteinberg,
    /// Ordered dithering with an 8×8 matrix.
    OrderedDither,
    /// Atkinson error diffusion, a lighter dither that keeps highlights clean.
    Atkinson,
    /// Stucki error diffusion, a finer dither than Floyd–Steinberg.
    Stucki,
    /// Jarvis–Judice–Ninke error diffusion with a wide kernel.
    Jarvis,
    /// Sierra three-row error diffusion.
    Sierra,
    /// Burkes error diffusion.
    Burkes,
    /// Clustered-dot halftone with a 4×4 screen.
    Halftone,
    /// Clustered-dot halftone rotated 45°, for a newsprint look.
    Newsprint,
    /// Edge detection: burns the outlines of the image.
    Sketch,
    /// Grayscale engraving: every pixel carries its own power.
    ///
    /// The prepared luminance becomes the laser power, quantised to 16 levels so
    /// neighbouring pixels with the same tone merge into one move. This is the
    /// only mode that writes a variable `S` along the raster.
    Grayscale,
}

impl ImageMode {
    pub fn label(self) -> &'static str {
        match self {
            ImageMode::Threshold => "Threshold",
            ImageMode::FloydSteinberg => "Floyd–Steinberg",
            ImageMode::OrderedDither => "Ordered dither",
            ImageMode::Atkinson => "Atkinson",
            ImageMode::Stucki => "Stucki",
            ImageMode::Jarvis => "Jarvis–Judice–Ninke",
            ImageMode::Sierra => "Sierra",
            ImageMode::Burkes => "Burkes",
            ImageMode::Halftone => "Halftone dots",
            ImageMode::Newsprint => "Newsprint",
            ImageMode::Sketch => "Sketch (edges)",
            ImageMode::Grayscale => "Grayscale (variable power)",
        }
    }

    /// One line that helps choose this mode, shown in the picker.
    pub fn hint(self) -> &'static str {
        match self {
            ImageMode::Threshold => "Burns every pixel darker than the threshold; crisp line art.",
            ImageMode::FloydSteinberg => {
                "Classic error diffusion; fine detail with a visible grain."
            }
            ImageMode::OrderedDither => "Regular 8×8 pattern; stable on most materials.",
            ImageMode::Atkinson => "Lighter diffusion that keeps highlights clean.",
            ImageMode::Stucki => "Finer diffusion than Floyd–Steinberg; good for photos.",
            ImageMode::Jarvis => "Wide diffusion kernel; smooth gradients, more dots.",
            ImageMode::Sierra => "Three-row diffusion with a softer grain.",
            ImageMode::Burkes => "Short kernel; a compact grain.",
            ImageMode::Halftone => "Clustered dots on a 4×4 screen; newspaper look.",
            ImageMode::Newsprint => "Clustered dots rotated 45°; newsprint texture.",
            ImageMode::Sketch => "Burns the outlines only; pencil-like.",
            ImageMode::Grayscale => {
                "Variable power per pixel in 16 levels; the controller must accept S changes."
            }
        }
    }

    pub fn all() -> [ImageMode; 12] {
        [
            ImageMode::Threshold,
            ImageMode::FloydSteinberg,
            ImageMode::OrderedDither,
            ImageMode::Atkinson,
            ImageMode::Stucki,
            ImageMode::Jarvis,
            ImageMode::Sierra,
            ImageMode::Burkes,
            ImageMode::Halftone,
            ImageMode::Newsprint,
            ImageMode::Sketch,
            ImageMode::Grayscale,
        ]
    }
}

/// Non-destructive preparation settings stored with the image object.
///
/// The switches are independent options of one preparation pipeline, so a
/// group of flags is the honest shape for them.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImageSettings {
    pub mode: ImageMode,
    /// Pixels whose adjusted value is below this are burned (or left unburned
    /// when `invert` is set).
    pub threshold: u8,
    /// Brightness offset, -100..=100.
    pub brightness: i16,
    /// Contrast multiplier around mid-grey, 0.25..=3.0.
    pub contrast: f32,
    /// Gamma exponent, 0.2..=3.0.
    pub gamma: f32,
    pub invert: bool,
    /// Distance between raster lines in the job, in millimetres.
    pub line_interval_mm: f64,
    /// Clockwise rotation applied to the processed image: 0, 90, 180 or 270.
    #[serde(default)]
    pub rotation_degrees: f64,
    /// Working width in pixels; 0 keeps the source resolution.
    #[serde(default)]
    pub target_width_px: u32,
    /// Working height in pixels; 0 keeps the source resolution.
    #[serde(default)]
    pub target_height_px: u32,
    /// Mirror the picture left to right before processing.
    #[serde(default)]
    pub flip_horizontal: bool,
    /// Mirror the picture top to bottom before processing.
    #[serde(default)]
    pub flip_vertical: bool,
    /// Rotation of the halftone screen, in degrees.
    #[serde(default = "default_halftone_angle")]
    pub halftone_angle_degrees: f64,
    /// Unsharp-mask radius in pixels; 0 disables enhancement.
    #[serde(default)]
    pub enhance_radius_px: u32,
    /// Unsharp-mask amount; 0 disables enhancement.
    #[serde(default)]
    pub enhance_amount: f32,
    /// How much low-contrast detail the enhancement leaves alone, 0.0..=10.0.
    ///
    /// Zero sharpens every detail; higher values keep noise in smooth areas
    /// from being amplified.
    #[serde(default)]
    pub enhance_denoise: f32,
    /// Input values at or below this are treated as black.
    #[serde(default)]
    pub black_clip: u8,
    /// Input values at or above this are treated as white.
    #[serde(default = "default_white_clip")]
    pub white_clip: u8,
    /// Weight of the red channel when the colour image becomes luminance.
    #[serde(default = "default_gray_red")]
    pub gray_red: f32,
    /// Weight of the green channel when the colour image becomes luminance.
    #[serde(default = "default_gray_green")]
    pub gray_green: f32,
    /// Weight of the blue channel when the colour image becomes luminance.
    #[serde(default = "default_gray_blue")]
    pub gray_blue: f32,
    /// Remove single-pixel noise with a 3×3 median before the tone pipeline.
    #[serde(default)]
    pub despeckle: bool,
    /// Tone-curve lift for dark values, -1.0..=1.0.
    #[serde(default)]
    pub shadow_lift: f32,
    /// Tone-curve shift for midtones, -1.0..=1.0.
    #[serde(default)]
    pub midtone_shift: f32,
    /// Tone-curve lift for bright values, -1.0..=1.0.
    #[serde(default)]
    pub highlight_lift: f32,
    /// Engrave as a dot grid instead of continuous raster lines.
    ///
    /// When off, raster output is unchanged. When on, dots are placed only
    /// where the prepared image burns; grayscale levels set dot power.
    #[serde(default)]
    pub dot_mode: bool,
    /// Spacing between dot centres, in millimetres.
    #[serde(default = "default_dot_spacing_mm")]
    pub dot_spacing_mm: f64,
    /// Length of each dot cut segment, in millimetres.
    #[serde(default = "default_dot_size_mm")]
    pub dot_size_mm: f64,
}

fn default_white_clip() -> u8 {
    255
}

fn default_halftone_angle() -> f64 {
    22.5
}

fn default_gray_red() -> f32 {
    0.299
}

fn default_gray_green() -> f32 {
    0.587
}

fn default_gray_blue() -> f32 {
    0.114
}

fn default_dot_spacing_mm() -> f64 {
    0.5
}

fn default_dot_size_mm() -> f64 {
    0.2
}

impl Default for ImageSettings {
    fn default() -> Self {
        Self {
            mode: ImageMode::Threshold,
            threshold: 128,
            brightness: 0,
            contrast: 1.0,
            gamma: 1.0,
            invert: false,
            line_interval_mm: 0.1,
            rotation_degrees: 0.0,
            target_width_px: 0,
            target_height_px: 0,
            flip_horizontal: false,
            flip_vertical: false,
            halftone_angle_degrees: default_halftone_angle(),
            enhance_radius_px: 0,
            enhance_amount: 0.0,
            enhance_denoise: 0.0,
            black_clip: 0,
            white_clip: 255,
            gray_red: default_gray_red(),
            gray_green: default_gray_green(),
            gray_blue: default_gray_blue(),
            despeckle: false,
            shadow_lift: 0.0,
            midtone_shift: 0.0,
            highlight_lift: 0.0,
            dot_mode: false,
            dot_spacing_mm: default_dot_spacing_mm(),
            dot_size_mm: default_dot_size_mm(),
        }
    }
}

impl ImageSettings {
    /// Halftone resolution implied by the line interval.
    pub fn cells_per_inch(&self) -> f64 {
        25.4 / self.line_interval_mm.max(0.001)
    }

    /// Set the line interval from a halftone resolution in cells per inch.
    ///
    /// Values that are not finite or not positive leave the interval alone; the
    /// result is clamped to the interval limits the validator accepts.
    pub fn set_cells_per_inch(&mut self, cells: f64) {
        if cells.is_finite() && cells > 0.0 {
            self.line_interval_mm = (25.4 / cells).clamp(0.01, 2.0);
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(-100..=100).contains(&self.brightness) {
            return Err("brightness must be between -100 and 100".to_string());
        }
        if !self.contrast.is_finite() || !(0.25..=3.0).contains(&self.contrast) {
            return Err("contrast must be between 0.25 and 3.0".to_string());
        }
        if !self.gamma.is_finite() || !(0.2..=3.0).contains(&self.gamma) {
            return Err("gamma must be between 0.2 and 3.0".to_string());
        }
        if !self.line_interval_mm.is_finite() || !(0.01..=2.0).contains(&self.line_interval_mm) {
            return Err("line interval must be between 0.01 and 2 mm".to_string());
        }
        if ![0.0, 90.0, 180.0, 270.0].contains(&self.rotation_degrees) {
            return Err("image rotation must be 0, 90, 180 or 270 degrees".to_string());
        }
        if !self.halftone_angle_degrees.is_finite()
            || !(-360.0..=360.0).contains(&self.halftone_angle_degrees)
        {
            return Err("halftone angle must be between -360 and 360 degrees".to_string());
        }
        if self.black_clip >= self.white_clip {
            return Err("black clipping must be below white clipping".to_string());
        }
        for (value, name) in [
            (self.gray_red, "red weight"),
            (self.gray_green, "green weight"),
            (self.gray_blue, "blue weight"),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!("{name} must be between 0 and 1"));
            }
        }
        if self.gray_red + self.gray_green + self.gray_blue <= 0.0 {
            return Err("at least one grey weight must be above zero".to_string());
        }
        if self.enhance_radius_px > 32 {
            return Err("enhancement radius must be at most 32 pixels".to_string());
        }
        if !self.enhance_amount.is_finite() || !(0.0..=5.0).contains(&self.enhance_amount) {
            return Err("enhancement amount must be between 0 and 5".to_string());
        }
        if !self.enhance_denoise.is_finite() || !(0.0..=10.0).contains(&self.enhance_denoise) {
            return Err("enhancement denoise must be between 0 and 10".to_string());
        }
        let has_width = self.target_width_px > 0;
        let has_height = self.target_height_px > 0;
        if has_width != has_height {
            return Err("working size needs both width and height".to_string());
        }
        validate_tone_control(self.shadow_lift, "shadow lift")?;
        validate_tone_control(self.midtone_shift, "midtone shift")?;
        validate_tone_control(self.highlight_lift, "highlight lift")?;
        if !self.dot_spacing_mm.is_finite()
            || self.dot_spacing_mm <= 0.0
            || self.dot_spacing_mm > 100.0
        {
            return Err("dot spacing must be greater than 0 and at most 100 mm".to_string());
        }
        if !self.dot_size_mm.is_finite() || self.dot_size_mm <= 0.0 || self.dot_size_mm > 100.0 {
            return Err("dot size must be greater than 0 and at most 100 mm".to_string());
        }
        Ok(())
    }
}

fn validate_tone_control(value: f32, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(-1.0..=1.0).contains(&value) {
        return Err(format!("{name} must be between -1.0 and 1.0"));
    }
    Ok(())
}

/// A rectangular region of the source image, in source pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageObject {
    pub path: String,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: f64,
    #[serde(default)]
    pub settings: ImageSettings,
    /// Optional crop of the source image, applied before rotation.
    #[serde(default)]
    pub crop: Option<ImageCrop>,
    /// Closed vector paths in image-local millimetres used as a non-rectangular crop.
    /// Pixels outside these paths are excluded, like a path crop.
    #[serde(default)]
    pub crop_paths: Vec<crate::geometry::Path>,
    /// Palette colours treated as background, in `#rrggbb` form.
    #[serde(default)]
    pub mask_colours: Vec<String>,
    /// Per-channel tolerance of the colour mask, 0..=255.
    #[serde(default = "default_mask_tolerance")]
    pub mask_tolerance: u8,
    /// Closed vector paths in image-local millimetres used as a mask.
    #[serde(default)]
    pub mask_paths: Vec<crate::geometry::Path>,
    /// Keep the pixels outside the vector mask instead of inside.
    #[serde(default)]
    pub mask_invert: bool,
    /// Treat pixels below the alpha threshold as background.
    #[serde(default)]
    pub mask_alpha: bool,
    /// Alpha values below this are masked, 0..=255.
    #[serde(default = "default_alpha_threshold")]
    pub mask_alpha_threshold: u8,
}

fn default_alpha_threshold() -> u8 {
    128
}

fn default_mask_tolerance() -> u8 {
    24
}

/// Parse a `#rrggbb` colour used by the image colour mask.
pub fn parse_mask_colour(value: &str) -> Option<[u8; 3]> {
    let digits = value.strip_prefix('#')?.as_bytes();
    if digits.len() != 6 {
        return None;
    }
    let channel = |start: usize| -> Option<u8> {
        let pair = std::str::from_utf8(&digits[start..start + 2]).ok()?;
        u8::from_str_radix(pair, 16).ok()
    };
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Resolution below which the interface warns that detail may be lost.
pub const LOW_DPI_THRESHOLD: f64 = 100.0;

/// Result of the target-resolution calculator in the image dialog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetResolution {
    /// Source pixels needed to reach the target DPI at the target width.
    pub required_width_px: u64,
    /// Resolution reached by the current pixel width at the target width.
    pub effective_dpi: f64,
    /// `true` when the target or the effective resolution is below
    /// [`LOW_DPI_THRESHOLD`].
    pub low_resolution: bool,
}

/// Target pixels and effective resolution for a physical width and DPI.
///
/// The DPI is a working reference, not a guarantee about the result: it only
/// describes how many source pixels fit into a millimetre at the requested
/// size. Returns `None` for a non-finite or non-positive width or DPI.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn target_resolution(
    target_width_mm: f64,
    target_dpi: f64,
    current_width_px: u32,
) -> Option<TargetResolution> {
    if !target_width_mm.is_finite() || target_width_mm <= 0.0 {
        return None;
    }
    if !target_dpi.is_finite() || target_dpi <= 0.0 {
        return None;
    }
    // The small tolerance keeps exact whole-pixel targets (for example 254 dpi
    // over 25.4 mm) from rounding up by one pixel.
    let required = (target_width_mm / 25.4 * target_dpi - 1e-9).ceil();
    let required_width_px = required.max(0.0) as u64;
    let effective_dpi = f64::from(current_width_px) * 25.4 / target_width_mm;
    Some(TargetResolution {
        required_width_px,
        effective_dpi,
        low_resolution: effective_dpi < LOW_DPI_THRESHOLD || target_dpi < LOW_DPI_THRESHOLD,
    })
}

/// Working pixel size and line interval for an engraving at a target width.
///
/// The aspect ratio is the one the prepared image already has, so crop and
/// rotation are respected. `None` means the request would leave the supported
/// range (1–20000 px, 0.01–2.0 mm).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn engraving_resolution(
    target_width_mm: f64,
    target_dpi: f64,
    aspect: f64,
) -> Option<(u32, u32, f64)> {
    if !target_width_mm.is_finite() || target_width_mm <= 0.0 {
        return None;
    }
    if !target_dpi.is_finite() || !(50.0..=1000.0).contains(&target_dpi) {
        return None;
    }
    if !aspect.is_finite() || aspect <= 0.0 {
        return None;
    }
    let width_px = target_width_mm / 25.4 * target_dpi;
    let height_px = width_px * aspect;
    if !(1.0..=20_000.0).contains(&width_px) || !(1.0..=20_000.0).contains(&height_px) {
        return None;
    }
    let interval = 25.4 / target_dpi;
    if !(0.01..=2.0).contains(&interval) {
        return None;
    }
    Some((width_px.round() as u32, height_px.round() as u32, interval))
}

impl ImageObject {
    pub fn new(path: impl Into<String>, width_px: u32, height_px: u32, dpi: f64) -> Self {
        Self {
            path: path.into(),
            width_px,
            height_px,
            dpi,
            settings: ImageSettings::default(),
            crop: None,
            crop_paths: Vec::new(),
            mask_colours: Vec::new(),
            mask_tolerance: default_mask_tolerance(),
            mask_paths: Vec::new(),
            mask_invert: false,
            mask_alpha: false,
            mask_alpha_threshold: default_alpha_threshold(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.path.is_empty() {
            return Err("image path must not be empty".to_string());
        }
        if self.width_px == 0 || self.height_px == 0 {
            return Err("image dimensions must be positive".to_string());
        }
        if !self.dpi.is_finite() || self.dpi <= 0.0 {
            return Err("dpi must be positive".to_string());
        }
        self.settings.validate()?;
        if let Some(crop) = self.crop {
            if crop.width == 0 || crop.height == 0 {
                return Err("image crop must have a positive size".to_string());
            }
            if crop.x >= self.width_px || crop.y >= self.height_px {
                return Err("image crop starts outside the source".to_string());
            }
            if crop.width > self.width_px - crop.x || crop.height > self.height_px - crop.y {
                return Err("image crop extends past the source".to_string());
            }
        }
        if self.mask_colours.len() > 20 {
            return Err("at most 20 image mask colours can be selected".to_string());
        }
        for colour in &self.mask_colours {
            if parse_mask_colour(colour).is_none() {
                return Err(format!("invalid image mask colour: {colour}"));
            }
        }
        for path in &self.mask_paths {
            if !path.is_closed() {
                return Err("image mask paths must be closed".to_string());
            }
        }
        for path in &self.crop_paths {
            if !path.is_closed() {
                return Err("image crop paths must be closed".to_string());
            }
        }
        Ok(())
    }

    /// Colours of the mask that parse, in RGB order.
    pub fn mask_rgb(&self) -> Vec<[u8; 3]> {
        self.mask_colours
            .iter()
            .filter_map(|colour| parse_mask_colour(colour))
            .collect()
    }

    /// Size in pixels after cropping.
    pub fn cropped_size_px(&self) -> (u32, u32) {
        match self.crop {
            Some(crop) => (crop.width, crop.height),
            None => (self.width_px, self.height_px),
        }
    }

    /// Size in pixels after cropping and rotation.
    pub fn rotated_size_px(&self) -> (u32, u32) {
        let (width, height) = self.cropped_size_px();
        let rotation = self.settings.rotation_degrees;
        let quarter_turn = (rotation - 90.0).abs() < 0.5 || (rotation - 270.0).abs() < 0.5;
        if quarter_turn {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// Working size in pixels, after crop, rotation and optional resampling.
    pub fn effective_size_px(&self) -> (u32, u32) {
        if self.settings.target_width_px > 0 {
            (
                self.settings.target_width_px,
                self.settings.target_height_px,
            )
        } else {
            self.rotated_size_px()
        }
    }

    /// Physical width after crop, rotation and resampling.
    pub fn width_mm(&self) -> f64 {
        f64::from(self.effective_size_px().0) * 25.4 / self.dpi
    }

    /// Physical height after crop, rotation and resampling.
    pub fn height_mm(&self) -> f64 {
        f64::from(self.effective_size_px().1) * 25.4 / self.dpi
    }

    /// Effective resolution of the working image, in dots per inch.
    pub fn effective_dpi(&self) -> f64 {
        self.dpi
    }

    pub fn bounds(&self) -> (crate::geometry::Point2, crate::geometry::Point2) {
        (
            crate::geometry::Point2::origin(),
            crate::geometry::Point2::new(self.width_mm(), self.height_mm()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_halftone_resolution_and_the_line_interval_agree() {
        let mut settings = ImageSettings::default();
        settings.set_cells_per_inch(100.0);
        assert!((settings.line_interval_mm - 0.254).abs() < 1e-9);
        assert!((settings.cells_per_inch() - 100.0).abs() < 1e-6);
        settings.set_cells_per_inch(20.0);
        assert!((settings.line_interval_mm - 1.27).abs() < 1e-9);
        // The interval limits the resolution instead of accepting nonsense.
        settings.set_cells_per_inch(1_000_000.0);
        assert!((settings.line_interval_mm - 0.01).abs() < 1e-12);
        settings.set_cells_per_inch(1.0);
        assert!((settings.line_interval_mm - 2.0).abs() < 1e-12);
        settings.set_cells_per_inch(0.0);
        assert!((settings.line_interval_mm - 2.0).abs() < 1e-12);
        settings.set_cells_per_inch(f64::NAN);
        assert!((settings.line_interval_mm - 2.0).abs() < 1e-12);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn the_engraving_resolution_follows_the_target_width_and_dpi() {
        let (width, height, interval) = engraving_resolution(100.0, 254.0, 0.5).unwrap();
        assert_eq!(width, 1000);
        assert_eq!(height, 500);
        assert!((interval - 0.1).abs() < 1e-6);
        // One inch at 300 dpi is 300 px and a 0.0847 mm interval.
        let (width, height, interval) = engraving_resolution(25.4, 300.0, 2.0).unwrap();
        assert_eq!(width, 300);
        assert_eq!(height, 600);
        assert!((interval - 25.4 / 300.0).abs() < 1e-6);
    }

    #[test]
    fn the_engraving_resolution_rejects_impossible_requests() {
        assert!(engraving_resolution(0.0, 254.0, 1.0).is_none());
        assert!(engraving_resolution(100.0, 0.0, 1.0).is_none());
        assert!(engraving_resolution(100.0, 2000.0, 1.0).is_none());
        assert!(engraving_resolution(100.0, 254.0, 0.0).is_none());
        // 10 m at 1000 dpi would need 393701 px, beyond the working limit.
        assert!(engraving_resolution(10_000.0, 1000.0, 1.0).is_none());
    }

    #[test]
    fn every_image_mode_explains_itself() {
        let mut hints = std::collections::HashSet::new();
        for mode in ImageMode::all() {
            let hint = mode.hint();
            assert!(!hint.is_empty(), "{mode:?} has no hint");
            assert!(hints.insert(hint), "{mode:?} repeats a hint");
        }
    }

    #[test]
    fn valid_image() {
        let image = ImageObject::new("img.png", 100, 50, 96.0);
        assert!(image.validate().is_ok());
        assert_eq!(image.settings, ImageSettings::default());
    }

    #[test]
    fn crop_rotation_and_working_size_change_the_physical_size() {
        let mut image = ImageObject::new("img.png", 400, 200, 100.0);
        assert!((image.width_mm() - 101.6).abs() < 1e-9);
        image.crop = Some(ImageCrop {
            x: 100,
            y: 50,
            width: 200,
            height: 100,
        });
        assert_eq!(image.cropped_size_px(), (200, 100));
        assert!((image.width_mm() - 50.8).abs() < 1e-9);
        image.settings.rotation_degrees = 90.0;
        assert_eq!(image.effective_size_px(), (100, 200));
        image.settings.target_width_px = 50;
        image.settings.target_height_px = 25;
        assert_eq!(image.effective_size_px(), (50, 25));
        assert!((image.width_mm() - 12.7).abs() < 1e-9);
        assert!(image.validate().is_ok());
    }

    #[test]
    fn crop_and_rotation_are_validated() {
        let mut image = ImageObject::new("img.png", 100, 50, 96.0);
        image.crop = Some(ImageCrop {
            x: 0,
            y: 0,
            width: 0,
            height: 10,
        });
        assert!(image.validate().is_err());
        image.crop = Some(ImageCrop {
            x: 90,
            y: 0,
            width: 20,
            height: 10,
        });
        assert!(image.validate().is_err());
        image.crop = Some(ImageCrop {
            x: 10,
            y: 10,
            width: 20,
            height: 20,
        });
        assert!(image.validate().is_ok());
        image.settings.rotation_degrees = 45.0;
        assert!(image.validate().is_err());
        image.settings.rotation_degrees = 180.0;
        image.settings.target_width_px = 10;
        image.settings.target_height_px = 0;
        assert!(image.validate().is_err());
    }

    #[test]
    fn old_images_without_crop_still_load() {
        let old = r#"{"path":"a.png","width_px":10,"height_px":5,"dpi":96.0}"#;
        let image: ImageObject = serde_json::from_str(old).unwrap();
        assert!(image.crop.is_none());
        assert_eq!(image.settings.rotation_degrees, 0.0);
        assert_eq!(image.settings.shadow_lift, 0.0);
        assert_eq!(image.settings.midtone_shift, 0.0);
        assert_eq!(image.settings.highlight_lift, 0.0);
        assert_eq!(image.settings.enhance_denoise, 0.0);
        assert_eq!(image.mask_colours.len(), 0);
        assert_eq!(image.mask_tolerance, 24);
        assert_eq!(image.effective_size_px(), (10, 5));
    }

    #[test]
    fn colour_mask_colours_and_tolerance_are_validated() {
        let mut image = ImageObject::new("img.png", 100, 50, 96.0);
        assert!(image.validate().is_ok());
        assert_eq!(parse_mask_colour("#1E88E5"), Some([30, 136, 229]));
        assert_eq!(parse_mask_colour("1e88e5"), None);
        assert_eq!(parse_mask_colour("#1e88e"), None);
        assert_eq!(parse_mask_colour("#1e88ez"), None);
        image.mask_colours = vec!["#000000".to_string(), "#ffffff".to_string()];
        assert!(image.validate().is_ok());
        assert_eq!(image.mask_rgb(), vec![[0, 0, 0], [255, 255, 255]]);
        image.mask_colours.push("red".to_string());
        assert!(image.validate().is_err());
        image.mask_colours = (0..21)
            .map(|index| format!("#{index:02x}{index:02x}{index:02x}"))
            .collect();
        assert!(image.validate().is_err());
    }

    #[test]
    fn enhance_denoise_is_bounded() {
        let mut settings = ImageSettings::default();
        assert!(settings.validate().is_ok());
        settings.enhance_denoise = 10.0;
        assert!(settings.validate().is_ok());
        settings.enhance_denoise = 10.5;
        assert!(settings.validate().is_err());
        settings.enhance_denoise = f32::NAN;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn tone_curve_controls_round_trip_and_validate() {
        let mut settings = ImageSettings {
            shadow_lift: -0.5,
            midtone_shift: 0.25,
            highlight_lift: 1.0,
            ..ImageSettings::default()
        };
        assert!(settings.validate().is_ok());
        let json = serde_json::to_string(&settings).unwrap();
        let loaded: ImageSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, settings);

        settings.shadow_lift = 1.5;
        assert!(settings.validate().is_err());
        settings.shadow_lift = 0.0;
        settings.midtone_shift = -1.5;
        assert!(settings.validate().is_err());
        settings.midtone_shift = 0.0;
        settings.highlight_lift = f32::NAN;
        assert!(settings.validate().is_err());
        settings.highlight_lift = f32::INFINITY;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn reject_empty_path() {
        let mut image = ImageObject::new("img.png", 100, 50, 96.0);
        image.path.clear();
        assert!(image.validate().is_err());
    }

    #[test]
    fn reject_zero_dimensions_and_dpi() {
        let mut image = ImageObject::new("img.png", 0, 50, 96.0);
        assert!(image.validate().is_err());
        image.width_px = 100;
        image.dpi = 0.0;
        assert!(image.validate().is_err());
    }

    #[test]
    fn settings_ranges_are_validated() {
        let mut settings = ImageSettings::default();
        assert!(settings.validate().is_ok());
        settings.brightness = 101;
        assert!(settings.validate().is_err());
        settings.brightness = 0;
        settings.contrast = 0.0;
        assert!(settings.validate().is_err());
        settings.contrast = 1.0;
        settings.gamma = 0.0;
        assert!(settings.validate().is_err());
        settings.gamma = 1.0;
        settings.line_interval_mm = 0.0;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn physical_size_uses_dpi() {
        let image = ImageObject::new("img.png", 96, 48, 96.0);
        assert!((image.width_mm() - 25.4).abs() < 1e-9);
        assert!((image.height_mm() - 12.7).abs() < 1e-9);
    }

    #[test]
    fn modes_have_unique_labels() {
        let labels: Vec<&str> = ImageMode::all().iter().map(|mode| mode.label()).collect();
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len());
    }

    #[test]
    fn target_resolution_rounds_the_required_pixels_up() {
        let exact = target_resolution(25.4, 254.0, 100).unwrap();
        assert_eq!(exact.required_width_px, 254);
        let rounded = target_resolution(10.0, 300.0, 100).unwrap();
        assert_eq!(rounded.required_width_px, 119);
        let tiny = target_resolution(1.0, 50.0, 100).unwrap();
        assert_eq!(tiny.required_width_px, 2);
    }

    #[test]
    fn target_resolution_reports_the_effective_dpi_and_warns_below_the_threshold() {
        let exact = target_resolution(25.4, 254.0, 100).unwrap();
        assert!((exact.effective_dpi - 100.0).abs() < 1e-9);
        assert!(!exact.low_resolution);

        let below = target_resolution(25.4, 254.0, 99).unwrap();
        assert!((below.effective_dpi - 99.0).abs() < 1e-9);
        assert!(below.low_resolution);

        let weak_target = target_resolution(25.4, 99.9, 300).unwrap();
        assert!(weak_target.low_resolution);

        let zero_pixels = target_resolution(50.0, 254.0, 0).unwrap();
        assert!(zero_pixels.effective_dpi.abs() < f64::EPSILON);
        assert!(zero_pixels.low_resolution);
    }

    #[test]
    fn target_resolution_rejects_invalid_sizes() {
        assert!(target_resolution(0.0, 254.0, 100).is_none());
        assert!(target_resolution(-10.0, 254.0, 100).is_none());
        assert!(target_resolution(f64::NAN, 254.0, 100).is_none());
        assert!(target_resolution(25.4, 0.0, 100).is_none());
        assert!(target_resolution(25.4, f64::INFINITY, 100).is_none());
    }
}
