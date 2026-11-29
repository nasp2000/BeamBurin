use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationType {
    Line,
    LineEngraving,
    Fill,
    FillWithOutline,
    FillWithOffset,
    OutlineCutting,
    ImageProcessing,
    Custom,
}

impl OperationType {
    pub fn label(self) -> &'static str {
        match self {
            OperationType::Line => "Line",
            OperationType::LineEngraving => "Line engraving",
            OperationType::Fill => "Fill",
            OperationType::FillWithOutline => "Fill with outline",
            OperationType::FillWithOffset => "Fill with offset",
            OperationType::OutlineCutting => "Outline cutting",
            OperationType::ImageProcessing => "Image processing",
            OperationType::Custom => "Custom",
        }
    }

    /// Compact label for the Cuts / Layers table.
    pub fn short_label(self) -> &'static str {
        match self {
            OperationType::Line => "Line",
            OperationType::LineEngraving => "Engrave",
            OperationType::Fill => "Fill",
            OperationType::FillWithOutline => "Fill+line",
            OperationType::FillWithOffset => "Fill+offset",
            OperationType::OutlineCutting => "Cut",
            OperationType::ImageProcessing => "Image",
            OperationType::Custom => "Custom",
        }
    }

    pub fn all() -> [OperationType; 8] {
        [
            OperationType::Line,
            OperationType::LineEngraving,
            OperationType::Fill,
            OperationType::FillWithOutline,
            OperationType::FillWithOffset,
            OperationType::OutlineCutting,
            OperationType::ImageProcessing,
            OperationType::Custom,
        ]
    }
}

/// How an operation's overcut distance is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OvercutUnit {
    /// Extra distance in millimetres.
    #[default]
    Millimetres,
    /// Percentage of the contour perimeter.
    Percent,
}

impl OvercutUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Millimetres => "mm",
            Self::Percent => "%",
        }
    }

    pub fn all() -> [Self; 2] {
        [Self::Millimetres, Self::Percent]
    }
}

/// Fields that an expression may override.
pub const EXPRESSION_FIELDS: [&str; 10] = [
    "speed",
    "power",
    "passes",
    "line_interval_mm",
    "kerf_mm",
    "overscan_mm",
    "fill_margin_mm",
    "fill_offset_mm",
    "tabs",
    "tab_width_mm",
];

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationParams {
    pub speed: f64,
    pub power: f64,
    /// Lowest power used by a grayscale level, as a percentage.
    ///
    /// `None` keeps the historical range from zero, so an older project
    /// without the field cuts exactly as before.
    #[serde(default)]
    pub min_power: Option<f64>,
    pub passes: u32,
    pub line_interval_mm: f64,
    /// Rotation of a linear fill, in degrees.
    #[serde(default)]
    pub fill_angle_degrees: f64,
    /// Angle increment between fill passes, in degrees.
    #[serde(default)]
    pub fill_angle_increment_degrees: f64,
    /// Number of fill passes at incrementing angles.
    #[serde(default = "default_fill_pass_count")]
    pub fill_pass_count: u32,
    /// Reverse every other fill line.
    #[serde(default = "default_true")]
    pub fill_alternate: bool,
    /// Inset kept between the outline and the fill, in millimetres.
    #[serde(default)]
    pub fill_margin_mm: f64,
    /// Perpendicular shift of the fill pattern, in millimetres.
    #[serde(default)]
    pub fill_offset_mm: f64,
    /// Colour used for this cut in the table and the toolpath preview.
    #[serde(default = "default_cut_color")]
    pub color: String,
    /// Turn air assist on for this operation (M8/M9 in the job).
    #[serde(default)]
    pub air_assist: bool,
    /// Show this operation's toolpaths in the canvas preview.
    #[serde(default = "default_true")]
    pub show_in_preview: bool,
    /// Use M3 (constant power) instead of M4 for this operation.
    #[serde(default)]
    pub constant_power: bool,
    /// Add a second fill pass rotated by 90°.
    #[serde(default)]
    pub cross_hatch: bool,
    /// Extend every fill line by this distance at both ends.
    #[serde(default)]
    pub overscan_mm: f64,
    /// Ramp laser power up at the start and down at the end of each cut line.
    ///
    /// Zero disables the ramp. The distance is in millimetres.
    #[serde(default)]
    pub ramp_length_mm: f64,
    /// Half of this is removed from contour cuts to compensate the kerf.
    #[serde(default)]
    pub kerf_mm: f64,
    /// Number of holding tabs left uncut on contour cuts.
    #[serde(default)]
    pub tabs: u32,
    /// Width of each holding tab, in millimetres.
    #[serde(default = "default_tab_width")]
    pub tab_width_mm: f64,
    /// Distance between tabs, in millimetres.
    ///
    /// Zero uses the tab count; a positive value derives the count from the
    /// perimeter of each contour.
    #[serde(default)]
    pub tab_spacing_mm: f64,
    /// Extra cut distance before the contour, in millimetres.
    #[serde(default)]
    pub lead_in_mm: f64,
    /// Extra cut distance after the contour, in millimetres.
    #[serde(default)]
    pub lead_out_mm: f64,
    /// Enter and leave along a quarter-circle arc instead of a straight line.
    #[serde(default)]
    pub curved_leads: bool,
    /// Extra straight cut added at the contour start, in millimetres.
    ///
    /// Assumption (F3 pending): extends the cut at the start extremity along
    /// the incoming direction, independently of lead-in. Zero disables it.
    #[serde(default)]
    pub cut_through_start_mm: f64,
    /// Extra straight cut added at the contour end, in millimetres.
    ///
    /// Assumption (F3 pending): extends the cut at the end extremity along
    /// the outgoing direction, independently of lead-out. Zero disables it.
    #[serde(default)]
    pub cut_through_end_mm: f64,
    /// Extra distance cut past the closing point of a closed contour.
    #[serde(default)]
    pub overcut: f64,
    /// Whether `overcut` is millimetres or a percentage of the perimeter.
    #[serde(default)]
    pub overcut_unit: OvercutUnit,
    /// Break every cut into strokes separated by uncut gaps.
    #[serde(default)]
    pub perforation: bool,
    /// Length of each perforation stroke, in millimetres.
    #[serde(default = "default_one")]
    pub perforation_length_mm: f64,
    /// Uncut gap between perforation strokes, in millimetres.
    #[serde(default = "default_one")]
    pub perforation_gap_mm: f64,
    /// Fill the union of all closed contours in the operation as one region.
    ///
    /// When off, each object is filled independently (legacy behaviour).
    #[serde(default)]
    pub flood_fill: bool,
    /// Expressions that override numeric fields, keyed by field name.
    #[serde(default)]
    pub expressions: BTreeMap<String, String>,
}

fn default_tab_width() -> f64 {
    2.0
}

fn default_one() -> f64 {
    1.0
}

fn default_fill_pass_count() -> u32 {
    1
}

fn default_cut_color() -> String {
    "#000000".to_string()
}

fn default_true() -> bool {
    true
}

fn yes_no(value: bool) -> String {
    if value { "Yes" } else { "No" }.to_string()
}

impl OperationParams {
    /// Parameters that differ from `target`, ready to show before applying.
    ///
    /// Floating-point fields are compared with a small tolerance so a value that
    /// is unchanged does not appear in the list.
    #[allow(clippy::too_many_lines)]
    pub fn changes_to(&self, target: &Self) -> Vec<ParamChange> {
        fn changed(current: &str, next: &str) -> bool {
            current != next
        }
        let mut changes = Vec::new();
        let mut push = |label: &'static str, from: String, to: String| {
            if changed(&from, &to) {
                changes.push(ParamChange { label, from, to });
            }
        };
        push(
            "Speed",
            format!("{:.0} mm/min", self.speed),
            format!("{:.0} mm/min", target.speed),
        );
        push(
            "Power",
            format!("{:.0} %", self.power),
            format!("{:.0} %", target.power),
        );
        let min_power = |value: Option<f64>| {
            value.map_or_else(|| "off".to_string(), |power| format!("{power:.0} %"))
        };
        push(
            "Min power",
            min_power(self.min_power),
            min_power(target.min_power),
        );
        push("Passes", self.passes.to_string(), target.passes.to_string());
        push(
            "Line interval",
            format!("{:.2} mm", self.line_interval_mm),
            format!("{:.2} mm", target.line_interval_mm),
        );
        push(
            "Fill angle",
            format!("{:.0}°", self.fill_angle_degrees),
            format!("{:.0}°", target.fill_angle_degrees),
        );
        push(
            "Fill angle increment",
            format!("{:.0}°", self.fill_angle_increment_degrees),
            format!("{:.0}°", target.fill_angle_increment_degrees),
        );
        push(
            "Fill passes",
            self.fill_pass_count.to_string(),
            target.fill_pass_count.to_string(),
        );
        push(
            "Alternating fill",
            self.fill_alternate.to_string(),
            target.fill_alternate.to_string(),
        );
        push(
            "Fill margin",
            format!("{:.2} mm", self.fill_margin_mm),
            format!("{:.2} mm", target.fill_margin_mm),
        );
        push(
            "Fill offset",
            format!("{:.2} mm", self.fill_offset_mm),
            format!("{:.2} mm", target.fill_offset_mm),
        );
        push(
            "Overscan",
            format!("{:.2} mm", self.overscan_mm),
            format!("{:.2} mm", target.overscan_mm),
        );
        push(
            "Ramp length",
            format!("{:.2} mm", self.ramp_length_mm),
            format!("{:.2} mm", target.ramp_length_mm),
        );
        push(
            "Cross-hatch",
            yes_no(self.cross_hatch),
            yes_no(target.cross_hatch),
        );
        push(
            "Air assist",
            yes_no(self.air_assist),
            yes_no(target.air_assist),
        );
        push(
            "Constant power",
            yes_no(self.constant_power),
            yes_no(target.constant_power),
        );
        push(
            "Show in preview",
            yes_no(self.show_in_preview),
            yes_no(target.show_in_preview),
        );
        push("Colour", self.color.clone(), target.color.clone());
        push("Tabs", self.tabs.to_string(), target.tabs.to_string());
        push(
            "Lead-in",
            format!("{:.2} mm", self.lead_in_mm),
            format!("{:.2} mm", target.lead_in_mm),
        );
        push(
            "Lead-out",
            format!("{:.2} mm", self.lead_out_mm),
            format!("{:.2} mm", target.lead_out_mm),
        );
        if self.expressions != target.expressions {
            let keys = |map: &BTreeMap<String, String>| {
                let mut names: Vec<&str> = map.keys().map(String::as_str).collect();
                names.sort_unstable();
                names.join(", ")
            };
            push(
                "Expressions",
                keys(&self.expressions),
                keys(&target.expressions),
            );
        }
        push(
            "Curved leads",
            if self.curved_leads { "yes" } else { "no" }.to_string(),
            if target.curved_leads { "yes" } else { "no" }.to_string(),
        );
        push(
            "Cut through start",
            format!("{:.2} mm", self.cut_through_start_mm),
            format!("{:.2} mm", target.cut_through_start_mm),
        );
        push(
            "Cut through end",
            format!("{:.2} mm", self.cut_through_end_mm),
            format!("{:.2} mm", target.cut_through_end_mm),
        );
        push(
            "Tab width",
            format!("{:.2} mm", self.tab_width_mm),
            format!("{:.2} mm", target.tab_width_mm),
        );
        push(
            "Tab spacing",
            format!("{:.2} mm", self.tab_spacing_mm),
            format!("{:.2} mm", target.tab_spacing_mm),
        );
        push(
            "Kerf",
            format!("{:.2} mm", self.kerf_mm),
            format!("{:.2} mm", target.kerf_mm),
        );
        push(
            "Overcut",
            format!("{:.2} {}", self.overcut, self.overcut_unit.label()),
            format!("{:.2} {}", target.overcut, target.overcut_unit.label()),
        );
        push(
            "Perforation",
            yes_no(self.perforation),
            yes_no(target.perforation),
        );
        push(
            "Perforation length",
            format!("{:.2} mm", self.perforation_length_mm),
            format!("{:.2} mm", target.perforation_length_mm),
        );
        push(
            "Perforation gap",
            format!("{:.2} mm", self.perforation_gap_mm),
            format!("{:.2} mm", target.perforation_gap_mm),
        );
        push(
            "Flood fill",
            yes_no(self.flood_fill),
            yes_no(target.flood_fill),
        );
        changes
    }
}

impl Default for OperationParams {
    fn default() -> Self {
        Self {
            speed: 1000.0,
            power: 20.0,
            min_power: None,
            passes: 1,
            line_interval_mm: 0.1,
            fill_angle_degrees: 0.0,
            fill_angle_increment_degrees: 0.0,
            fill_pass_count: 1,
            fill_alternate: true,
            fill_margin_mm: 0.0,
            fill_offset_mm: 0.0,
            color: default_cut_color(),
            air_assist: false,
            show_in_preview: true,
            constant_power: false,
            cross_hatch: false,
            overscan_mm: 0.0,
            ramp_length_mm: 0.0,
            kerf_mm: 0.0,
            tabs: 0,
            tab_width_mm: default_tab_width(),
            tab_spacing_mm: 0.0,
            lead_in_mm: 0.0,
            lead_out_mm: 0.0,
            curved_leads: false,
            cut_through_start_mm: 0.0,
            cut_through_end_mm: 0.0,
            overcut: 0.0,
            overcut_unit: OvercutUnit::Millimetres,
            perforation: false,
            perforation_length_mm: 1.0,
            perforation_gap_mm: 1.0,
            flood_fill: false,
            expressions: BTreeMap::new(),
        }
    }
}

/// One parameter that a profile would change, with both formatted values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamChange {
    pub label: &'static str,
    pub from: String,
    pub to: String,
}

/// An extra pass over the same geometry, with its own independent parameters.
///
/// Sub-layers are emitted after the parent operation, in order, before the next
/// operation. They are copies, not live links to the parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubLayer {
    pub id: String,
    pub name: String,
    pub params: OperationParams,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl SubLayer {
    pub fn new(name: impl Into<String>, params: OperationParams) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            params,
            enabled: true,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("sub-layer name must not be empty".to_string());
        }
        if self.id.trim().is_empty() {
            return Err("sub-layer id must not be empty".to_string());
        }
        validate_params(&self.params)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Operation {
    pub id: String,
    pub name: String,
    pub op_type: OperationType,
    pub params: OperationParams,
    pub enabled: bool,
    /// Operations that must run before this one.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Extra passes emitted after the parent, in order.
    #[serde(default)]
    pub sub_layers: Vec<SubLayer>,
}

fn validate_params(params: &OperationParams) -> Result<(), String> {
    if params.speed <= 0.0 {
        return Err("speed must be positive".to_string());
    }
    if params.power < 0.0 {
        return Err("power must be non-negative".to_string());
    }
    if let Some(min_power) = params.min_power {
        if !min_power.is_finite() || min_power <= 0.0 {
            return Err(
                "minimum power must be positive; leave it unset for no minimum".to_string(),
            );
        }
        if min_power > params.power {
            return Err("minimum power must not exceed maximum power".to_string());
        }
    }
    if params.passes == 0 {
        return Err("passes must be >= 1".to_string());
    }
    if params.line_interval_mm <= 0.0 {
        return Err("line interval must be positive".to_string());
    }
    if !params.fill_angle_degrees.is_finite() {
        return Err("fill angle must be finite".to_string());
    }
    if !params.fill_angle_increment_degrees.is_finite() {
        return Err("fill angle increment must be finite".to_string());
    }
    if params.fill_pass_count == 0 || params.fill_pass_count > 100 {
        return Err("fill pass count must be between 1 and 100".to_string());
    }
    if !params.fill_margin_mm.is_finite() || params.fill_margin_mm < 0.0 {
        return Err("fill margin must be zero or positive".to_string());
    }
    if !params.fill_offset_mm.is_finite() {
        return Err("fill offset must be finite".to_string());
    }
    if crate::color::normalize_hex_color(&params.color).is_none() {
        return Err(format!("invalid cut colour: {}", params.color));
    }
    if !params.overscan_mm.is_finite() || !(0.0..=50.0).contains(&params.overscan_mm) {
        return Err("overscan must be between 0 and 50 mm".to_string());
    }
    if !params.ramp_length_mm.is_finite() || params.ramp_length_mm < 0.0 {
        return Err("ramp length must be zero or positive".to_string());
    }
    if !params.overcut.is_finite() || params.overcut < 0.0 {
        return Err("overcut must be zero or positive".to_string());
    }
    let overcut_limit = match params.overcut_unit {
        OvercutUnit::Millimetres => 50.0,
        OvercutUnit::Percent => 100.0,
    };
    if params.overcut > overcut_limit {
        return Err(format!(
            "overcut must be at most {overcut_limit:.0} {}",
            params.overcut_unit.label()
        ));
    }
    if !(0.0..=50.0).contains(&params.cut_through_start_mm) {
        return Err("cut through start must be between 0 and 50 mm".to_string());
    }
    if !(0.0..=50.0).contains(&params.cut_through_end_mm) {
        return Err("cut through end must be between 0 and 50 mm".to_string());
    }
    if params.perforation {
        if !(params.perforation_length_mm > 0.0 && params.perforation_length_mm <= 100.0) {
            return Err("perforation length must be between 0 and 100 mm".to_string());
        }
        if !(params.perforation_gap_mm > 0.0 && params.perforation_gap_mm <= 100.0) {
            return Err("perforation gap must be between 0 and 100 mm".to_string());
        }
    }
    for (field, expression) in &params.expressions {
        if !EXPRESSION_FIELDS.contains(&field.as_str()) {
            return Err(format!("unknown expression field: {field}"));
        }
        if expression.trim().is_empty() {
            return Err(format!("the expression for '{field}' is empty"));
        }
    }
    Ok(())
}

impl Operation {
    pub fn new(name: impl Into<String>, op_type: OperationType) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            op_type,
            params: OperationParams::default(),
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("operation name must not be empty".to_string());
        }
        if self.id.is_empty() {
            return Err("operation id must not be empty".to_string());
        }
        validate_params(&self.params)?;
        let mut sub_layer_ids = std::collections::HashSet::new();
        for sub_layer in &self.sub_layers {
            sub_layer.validate()?;
            if !sub_layer_ids.insert(sub_layer.id.as_str()) {
                return Err(format!("duplicate sub-layer id: {}", sub_layer.id));
            }
        }
        for (index, dependency) in self.depends_on.iter().enumerate() {
            if dependency.trim().is_empty() {
                return Err("operation dependencies must not be empty".to_string());
            }
            if dependency == &self.id {
                return Err("an operation cannot depend on itself".to_string());
            }
            if self.depends_on[..index].contains(dependency) {
                return Err(format!("duplicate operation dependency: {dependency}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Operation {
        Operation {
            id: "op-1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams::default(),
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        }
    }

    #[test]
    fn operation_type_labels_are_unique() {
        let labels: Vec<&str> = OperationType::all().iter().map(|t| t.label()).collect();
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len());
        assert_eq!(OperationType::Fill.label(), "Fill");
    }

    #[test]
    fn new_operation_is_valid_and_unique() {
        let first = Operation::new("Cut", OperationType::OutlineCutting);
        let second = Operation::new("Cut", OperationType::OutlineCutting);
        assert!(first.validate().is_ok());
        assert_ne!(first.id, second.id);
        assert!(first.enabled);
    }

    #[test]
    fn new_operation_uses_default_params() {
        let operation = Operation::new("Engrave", OperationType::LineEngraving);
        assert_eq!(operation.params, OperationParams::default());
    }

    #[test]
    fn valid() {
        assert!(sample().validate().is_ok());
    }

    #[test]
    fn reject_empty_name() {
        let mut o = sample();
        o.name = String::new();
        assert!(o.validate().is_err());
    }

    #[test]
    fn reject_bad_speed() {
        let mut o = sample();
        o.params.speed = 0.0;
        assert!(o.validate().is_err());
        o.params.speed = -1.0;
        assert!(o.validate().is_err());
    }

    #[test]
    fn reject_bad_power() {
        let mut o = sample();
        o.params.power = -1.0;
        assert!(o.validate().is_err());
    }

    #[test]
    fn minimum_above_maximum_is_rejected() {
        let mut operation = sample();
        operation.params.min_power = Some(10.0);
        assert!(operation.validate().is_ok());
        operation.params.min_power = Some(20.0);
        assert!(operation.validate().is_ok());
        operation.params.min_power = Some(20.1);
        assert!(operation.validate().is_err());
        operation.params.min_power = Some(0.0);
        assert!(operation.validate().is_err());
        operation.params.min_power = Some(-5.0);
        assert!(operation.validate().is_err());
    }

    #[test]
    fn a_project_without_the_field_opens_and_cuts_as_before() {
        let params: OperationParams = serde_json::from_value(serde_json::json!({
            "speed": 1000.0,
            "power": 20.0,
            "passes": 1,
            "line_interval_mm": 0.1
        }))
        .unwrap();
        assert_eq!(params.min_power, None);
        assert_eq!(params, OperationParams::default());
    }

    #[test]
    fn perforation_requires_positive_length_and_gap() {
        let mut operation = sample();
        operation.params.perforation = true;
        operation.params.perforation_length_mm = 0.0;
        assert!(operation.validate().is_err());
        operation.params.perforation_length_mm = 101.0;
        assert!(operation.validate().is_err());
        operation.params.perforation_length_mm = 1.0;
        operation.params.perforation_gap_mm = 0.0;
        assert!(operation.validate().is_err());
        operation.params.perforation_gap_mm = 100.1;
        assert!(operation.validate().is_err());
        operation.params.perforation_gap_mm = 1.0;
        assert!(operation.validate().is_ok());
        // Off ignores the values, so an older project still validates.
        operation.params.perforation = false;
        operation.params.perforation_length_mm = 0.0;
        operation.params.perforation_gap_mm = 0.0;
        assert!(operation.validate().is_ok());
    }

    #[test]
    fn overcut_accepts_both_units_within_their_range() {
        let mut operation = sample();
        operation.params.overcut = 50.0;
        assert!(operation.validate().is_ok());
        operation.params.overcut = 50.1;
        assert!(operation.validate().is_err());
        operation.params.overcut_unit = OvercutUnit::Percent;
        operation.params.overcut = 100.0;
        assert!(operation.validate().is_ok());
        operation.params.overcut = 100.1;
        assert!(operation.validate().is_err());
        operation.params.overcut = -1.0;
        assert!(operation.validate().is_err());
    }

    #[test]
    fn an_operation_without_overcut_fields_defaults_to_no_overcut() {
        let params: OperationParams = serde_json::from_value(serde_json::json!({
            "speed": 1000.0,
            "power": 20.0,
            "passes": 1,
            "line_interval_mm": 0.1
        }))
        .unwrap();
        assert!(params.overcut.abs() < f64::EPSILON);
        assert_eq!(params.overcut_unit, OvercutUnit::Millimetres);
        assert_eq!(params, OperationParams::default());
    }

    #[test]
    fn parameter_changes_are_listed() {
        let current = OperationParams::default();
        let target = OperationParams {
            speed: 800.0,
            power: 55.0,
            passes: 3,
            line_interval_mm: 0.05,
            fill_angle_degrees: 45.0,
            fill_alternate: false,
            fill_margin_mm: 0.5,
            fill_offset_mm: 0.2,
            ..OperationParams::default()
        };
        let changes = current.changes_to(&target);
        let labels: Vec<&str> = changes.iter().map(|change| change.label).collect();
        assert!(labels.contains(&"Speed"));
        assert!(labels.contains(&"Power"));
        assert!(labels.contains(&"Passes"));
        assert!(labels.contains(&"Fill angle"));
        assert_eq!(changes.len(), 8);
        assert_eq!(changes[0].from, "1000 mm/min");
        assert_eq!(changes[0].to, "800 mm/min");
        assert_eq!(current.changes_to(&current).len(), 0);
    }

    #[test]
    fn reject_zero_passes() {
        let mut o = sample();
        o.params.passes = 0;
        assert!(o.validate().is_err());
    }

    #[test]
    fn reject_bad_interval() {
        let mut o = sample();
        o.params.line_interval_mm = 0.0;
        assert!(o.validate().is_err());
    }

    #[test]
    fn sub_layers_round_trip_through_json() {
        let mut op = sample();
        let mut sub = SubLayer::new("Second pass", op.params.clone());
        sub.params.speed = 500.0;
        sub.params.power = 80.0;
        op.sub_layers.push(sub);
        let json = serde_json::to_value(&op).unwrap();
        let loaded: Operation = serde_json::from_value(json).unwrap();
        assert_eq!(loaded.sub_layers.len(), 1);
        assert_eq!(loaded.sub_layers[0].name, "Second pass");
        assert!((loaded.sub_layers[0].params.speed - 500.0).abs() < 1e-9);
        assert!(loaded.sub_layers[0].enabled);
    }

    #[test]
    fn an_operation_without_sub_layers_defaults_to_empty() {
        let op: Operation = serde_json::from_value(serde_json::json!({
            "id": "op-1",
            "name": "Cut",
            "op_type": "OutlineCutting",
            "params": {"speed": 1000.0, "power": 20.0, "passes": 1, "line_interval_mm": 0.1},
            "enabled": true
        }))
        .unwrap();
        assert_eq!(op.sub_layers.len(), 0);
        assert!(op.validate().is_ok());
    }

    #[test]
    fn sub_layer_validation_rejects_bad_params_and_duplicate_ids() {
        let mut op = sample();
        let mut bad = SubLayer::new("Bad", op.params.clone());
        bad.params.speed = 0.0;
        op.sub_layers.push(bad);
        assert!(op.validate().is_err());

        let mut op = sample();
        let a = SubLayer::new("A", op.params.clone());
        let mut b = SubLayer::new("B", op.params.clone());
        b.id = a.id.clone();
        op.sub_layers.push(a);
        op.sub_layers.push(b);
        let err = op.validate().unwrap_err();
        assert!(err.contains("duplicate sub-layer id"));
    }

    #[test]
    fn cut_through_defaults_and_validates() {
        let op: Operation = serde_json::from_value(serde_json::json!({
            "id": "op-1",
            "name": "Cut",
            "op_type": "OutlineCutting",
            "params": {"speed": 1000.0, "power": 20.0, "passes": 1, "line_interval_mm": 0.1},
            "enabled": true
        }))
        .unwrap();
        assert_eq!(op.params.cut_through_start_mm, 0.0);
        assert_eq!(op.params.cut_through_end_mm, 0.0);
        assert!(op.validate().is_ok());

        let mut op = sample();
        op.params.cut_through_start_mm = 2.0;
        op.params.cut_through_end_mm = 3.0;
        let json = serde_json::to_value(&op).unwrap();
        let loaded: Operation = serde_json::from_value(json).unwrap();
        assert!((loaded.params.cut_through_start_mm - 2.0).abs() < 1e-9);
        assert!((loaded.params.cut_through_end_mm - 3.0).abs() < 1e-9);

        let mut bad = sample();
        bad.params.cut_through_start_mm = -1.0;
        assert!(bad.validate().is_err());
        let mut bad = sample();
        bad.params.cut_through_end_mm = 51.0;
        assert!(bad.validate().is_err());
    }
}
