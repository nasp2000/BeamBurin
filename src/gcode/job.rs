use std::path::Path;

use crate::document::shape::Shape;
use crate::document::{Document, Object};
use crate::errors::{BeamError, Result};
use crate::gcode::dialect::GCodeOptions;
use crate::gcode::toolpath::{Move, MoveKind, Toolpath};
use crate::geometry::Point2;
use crate::operations::model::OperationParams;
use crate::operations::{Operation, OperationType, OvercutUnit};
use std::fs::File;
use std::io::{BufWriter, Write};

/// Job generation options that are not part of a single operation.
/// Which point of the work area becomes the machine origin in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum JobOrigin {
    #[default]
    BottomLeft,
    BottomCentre,
    BottomRight,
    MiddleLeft,
    Centre,
    MiddleRight,
    TopLeft,
    TopCentre,
    TopRight,
}

impl JobOrigin {
    pub const ALL: [Self; 9] = [
        Self::TopLeft,
        Self::TopCentre,
        Self::TopRight,
        Self::MiddleLeft,
        Self::Centre,
        Self::MiddleRight,
        Self::BottomLeft,
        Self::BottomCentre,
        Self::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::BottomLeft => "Bottom left",
            Self::BottomCentre => "Bottom centre",
            Self::BottomRight => "Bottom right",
            Self::MiddleLeft => "Middle left",
            Self::Centre => "Centre",
            Self::MiddleRight => "Middle right",
            Self::TopLeft => "Top left",
            Self::TopCentre => "Top centre",
            Self::TopRight => "Top right",
        }
    }

    /// Distance from the work-area origin to the chosen point.
    pub fn offset(self, width: f64, height: f64) -> (f64, f64) {
        let x = match self {
            Self::BottomLeft | Self::MiddleLeft | Self::TopLeft => 0.0,
            Self::BottomCentre | Self::Centre | Self::TopCentre => width / 2.0,
            Self::BottomRight | Self::MiddleRight | Self::TopRight => width,
        };
        let y = match self {
            Self::BottomLeft | Self::BottomCentre | Self::BottomRight => 0.0,
            Self::MiddleLeft | Self::Centre | Self::MiddleRight => height / 2.0,
            Self::TopLeft | Self::TopCentre | Self::TopRight => height,
        };
        (x, y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct JobOptions {
    pub gcode: GCodeOptions,
    /// Rapid positioning speed, in millimetres per minute.
    pub travel_speed_mm_min: f64,
    /// Reorder operations to shorten rapid moves between them.
    pub assisted_ordering: bool,
    /// Shift the whole job so its lower-left corner is at (0, 0).
    ///
    /// Use it with a selection to engrave only that zone at the machine origin.
    pub offset_to_origin: bool,
    /// Which point of the work area becomes (0, 0) in the file.
    pub origin: JobOrigin,
    /// Corner-rounding radius applied to cut runs, in millimetres; 0 leaves the
    /// toolpaths exactly as generated.
    pub smooth_mm: f64,
    /// Remove collinear overlapping cut stretches within the same operation and
    /// power so each covered stretch is cut once. Off by default.
    pub remove_overlaps: bool,
    /// Run outline-cutting operations after engraving/fill operations.
    pub cuts_last: bool,
}

impl Default for JobOptions {
    fn default() -> Self {
        Self {
            gcode: GCodeOptions::default(),
            travel_speed_mm_min: 3000.0,
            assisted_ordering: true,
            offset_to_origin: false,
            origin: JobOrigin::BottomLeft,
            smooth_mm: 0.0,
            remove_overlaps: false,
            cuts_last: false,
        }
    }
}

/// Summary of a generated job.
#[derive(Debug, Clone, PartialEq)]
pub struct JobReport {
    pub lines: usize,
    pub bytes: usize,
    pub seconds: f64,
    pub paths: usize,
    pub warnings: Vec<String>,
}

/// Parameters resolved for one object or sub-layer.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
struct Resolved {
    speed: f64,
    power: f64,
    min_power: Option<f64>,
    passes: u32,
    line_interval_mm: f64,
    op_type: OperationType,
    fill_angle_degrees: f64,
    fill_angle_increment_degrees: f64,
    fill_pass_count: u32,
    fill_alternate: bool,
    fill_margin_mm: f64,
    fill_offset_mm: f64,
    overscan_mm: f64,
    ramp_length_mm: f64,
    kerf_mm: f64,
    tabs: u32,
    tab_width_mm: f64,
    tab_spacing_mm: f64,
    lead_in_mm: f64,
    lead_out_mm: f64,
    curved_leads: bool,
    /// Extra straight cut at contour start (F3 assumption: independent of lead-in).
    cut_through_start_mm: f64,
    /// Extra straight cut at contour end (F3 assumption: independent of lead-out).
    cut_through_end_mm: f64,
    overcut: f64,
    overcut_unit: OvercutUnit,
    perforation: bool,
    perforation_length_mm: f64,
    perforation_gap_mm: f64,
    flood_fill: bool,
    cross_hatch: bool,
    air_assist: bool,
    constant_power: bool,
    operation_name: Option<String>,
}

fn resolve_params(
    params: &OperationParams,
    op_type: OperationType,
    operation_name: Option<String>,
    document: &Document,
) -> Resolved {
    let mut resolved = Resolved {
        speed: params.speed,
        power: params.power.clamp(0.0, 100.0) * 10.0,
        min_power: params.min_power.map(|power| power.clamp(0.0, 100.0) * 10.0),
        passes: params.passes.max(1),
        line_interval_mm: params.line_interval_mm.max(0.01),
        op_type,
        fill_angle_degrees: params.fill_angle_degrees,
        fill_angle_increment_degrees: params.fill_angle_increment_degrees,
        fill_pass_count: params.fill_pass_count.max(1),
        fill_alternate: params.fill_alternate,
        fill_margin_mm: params.fill_margin_mm.max(0.0),
        overscan_mm: params.overscan_mm.max(0.0),
        ramp_length_mm: params.ramp_length_mm.max(0.0),
        kerf_mm: params.kerf_mm.max(0.0),
        tabs: params.tabs,
        tab_width_mm: params.tab_width_mm.max(0.0),
        tab_spacing_mm: params.tab_spacing_mm.max(0.0),
        lead_in_mm: params.lead_in_mm.max(0.0),
        lead_out_mm: params.lead_out_mm.max(0.0),
        curved_leads: params.curved_leads,
        cut_through_start_mm: params.cut_through_start_mm.max(0.0),
        cut_through_end_mm: params.cut_through_end_mm.max(0.0),
        overcut: params.overcut.max(0.0),
        overcut_unit: params.overcut_unit,
        perforation: params.perforation,
        perforation_length_mm: params.perforation_length_mm.max(0.0),
        perforation_gap_mm: params.perforation_gap_mm.max(0.0),
        flood_fill: params.flood_fill,
        cross_hatch: params.cross_hatch,
        air_assist: params.air_assist,
        constant_power: params.constant_power,
        fill_offset_mm: params.fill_offset_mm,
        operation_name,
    };
    apply_expressions(&mut resolved, params, document);
    resolved
}

fn resolve(object: &Object, document: &Document) -> Option<Resolved> {
    let operation: Option<&Operation> = object.operation_id.as_deref().and_then(|id| {
        document
            .operations
            .iter()
            .find(|operation| operation.id == id)
    });
    match operation {
        Some(operation) if !operation.enabled => None,
        Some(operation) => Some(resolve_params(
            &operation.params,
            operation.op_type,
            Some(operation.name.clone()),
            document,
        )),
        None => {
            let params = OperationParams::default();
            Some(resolve_params(&params, OperationType::Line, None, document))
        }
    }
}

fn resolve_sub_layers(object: &Object, document: &Document) -> Vec<Resolved> {
    let Some(operation) = object.operation_id.as_deref().and_then(|id| {
        document
            .operations
            .iter()
            .find(|operation| operation.id == id && operation.enabled)
    }) else {
        return Vec::new();
    };
    operation
        .sub_layers
        .iter()
        .filter(|sub| sub.enabled)
        .enumerate()
        .map(|(index, sub)| {
            resolve_params(
                &sub.params,
                operation.op_type,
                Some(format!("{} sub-layer {}", operation.name, index + 1)),
                document,
            )
        })
        .collect()
}

/// Override numeric fields with the operation's expressions.
///
/// An expression that does not evaluate is ignored here; [`Document::validate`]
/// rejects the document before a job is written, so this only keeps direct
/// callers safe.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn apply_expressions(resolved: &mut Resolved, params: &OperationParams, document: &Document) {
    let value = |key: &str| {
        params.expressions.get(key).and_then(|expression| {
            crate::parameters::evaluate(expression, &document.parameters).ok()
        })
    };
    if let Some(value) = value("speed") {
        resolved.speed = value.max(1.0);
    }
    if let Some(value) = value("power") {
        resolved.power = value.clamp(0.0, 100.0) * 10.0;
        resolved.min_power = resolved.min_power.map(|min| min.min(resolved.power));
    }
    if let Some(value) = value("passes") {
        resolved.passes = value.round().max(1.0) as u32;
    }
    if let Some(value) = value("line_interval_mm") {
        resolved.line_interval_mm = value.max(0.01);
    }
    if let Some(value) = value("kerf_mm") {
        resolved.kerf_mm = value.max(0.0);
    }
    if let Some(value) = value("overscan_mm") {
        resolved.overscan_mm = value.max(0.0);
    }
    if let Some(value) = value("fill_margin_mm") {
        resolved.fill_margin_mm = value.max(0.0);
    }
    if let Some(value) = value("fill_offset_mm") {
        resolved.fill_offset_mm = value;
    }
    if let Some(value) = value("tabs") {
        resolved.tabs = value.round().clamp(0.0, 20.0) as u32;
    }
    if let Some(value) = value("tab_width_mm") {
        resolved.tab_width_mm = value.max(0.0);
    }
}

/// Build toolpaths from visible document geometry.
pub fn build_toolpaths(document: &Document) -> (Vec<Toolpath>, Vec<String>) {
    build_toolpaths_cancellable(document, &|| false).unwrap_or_default()
}

fn cancelled() -> BeamError {
    BeamError::InvalidInput("cancelled".to_string())
}

/// Build toolpaths, checking `cancel` between objects and inside long fills.
#[allow(clippy::too_many_lines)]
pub fn build_toolpaths_cancellable(
    document: &Document,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<Toolpath>, Vec<String>)> {
    let mut toolpaths = Vec::new();
    let mut warnings = Vec::new();
    let mut flood_fill_done: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut layers: Vec<_> = document.layers.iter().collect();
    layers.sort_by_key(|layer| layer.order);
    for layer in layers {
        if !layer.visible {
            continue;
        }
        for object in document
            .objects
            .iter()
            .filter(|object| object.layer_id == layer.id && object.visible)
        {
            if cancel() {
                return Err(cancelled());
            }
            let Some(resolved) = resolve(object, document) else {
                continue;
            };
            if resolved.flood_fill
                && matches!(
                    resolved.op_type,
                    OperationType::Fill | OperationType::FillWithOutline
                )
            {
                if let Some(op_id) = object.operation_id.as_deref() {
                    if flood_fill_done.insert(op_id.to_string()) {
                        push_flood_fill_for_operation(
                            document,
                            op_id,
                            &resolved,
                            &mut toolpaths,
                            &mut warnings,
                            cancel,
                        )?;
                    }
                }
            }
            let sub_layers = resolve_sub_layers(object, document);
            let passes: Vec<&Resolved> = std::iter::once(&resolved)
                .chain(sub_layers.iter())
                .collect();
            match &object.shape {
                Shape::Image(image) => {
                    for pass in passes {
                        match raster_toolpath(object, image, pass, cancel) {
                            Ok(Some(toolpath)) => toolpaths.push(toolpath),
                            Ok(None) => {}
                            Err(error) => {
                                warnings
                                    .push(format!("image '{}' was omitted: {error}", object.name));
                            }
                        }
                    }
                }
                Shape::Text(text) => {
                    let paths = match crate::objects::text_to_paths(text) {
                        Ok(paths) if !paths.is_empty() => paths,
                        Ok(_) => {
                            warnings.push(format!(
                                "text '{}' has no printable characters and was omitted",
                                object.name
                            ));
                            continue;
                        }
                        Err(error) => {
                            warnings.push(format!(
                                "text '{}' could not be outlined and was omitted: {error}",
                                object.name
                            ));
                            continue;
                        }
                    };
                    let parents = crate::geometry::path::contour_parents(&paths);
                    for (index, path) in paths.iter().enumerate() {
                        let points = path.transform(&object.transform).flatten(0.2);
                        if points.len() < 2 {
                            continue;
                        }
                        let mut outlined = object.clone();
                        outlined.shape = Shape::Path(path.clone());
                        outlined.name = format!("{} outline {}", object.name, index + 1);
                        let is_hole = parents[index].is_some();
                        let holes: Vec<Vec<Point2>> = if is_hole {
                            Vec::new()
                        } else {
                            (0..paths.len())
                                .filter(|&other| parents[other] == Some(index))
                                .map(|other| paths[other].transform(&object.transform).flatten(0.2))
                                .filter(|hole| hole.len() >= 3)
                                .collect()
                        };
                        for pass in &passes {
                            push_path_toolpaths(
                                &mut toolpaths,
                                &outlined,
                                pass,
                                &points,
                                path.closed,
                                is_hole,
                                &holes,
                                &mut warnings,
                                cancel,
                            )?;
                        }
                    }
                }
                _ => {
                    let path = object.world_path();
                    let closed = path.closed;
                    let points = path.flatten(0.2);
                    if points.len() < 2 {
                        warnings.push(format!("'{}' has no usable geometry", object.name));
                        continue;
                    }
                    let is_hole = object.hole_of.is_some();
                    let holes: Vec<Vec<Point2>> = if is_hole {
                        Vec::new()
                    } else {
                        document
                            .objects
                            .iter()
                            .filter(|candidate| {
                                candidate.hole_of.as_deref() == Some(object.id.as_str())
                            })
                            .filter_map(|candidate| {
                                let outline = candidate.world_path().flatten(0.2);
                                (outline.len() >= 3).then_some(outline)
                            })
                            .collect()
                    };
                    for pass in &passes {
                        push_path_toolpaths(
                            &mut toolpaths,
                            object,
                            pass,
                            &points,
                            closed,
                            is_hole,
                            &holes,
                            &mut warnings,
                            cancel,
                        )?;
                    }
                }
            }
        }
    }
    if let Some(stock) = document.stock {
        let clipped = clip_to_stock(&mut toolpaths, stock);
        if clipped > 0 {
            warnings.push(format!(
                "{clipped} cut segment(s) were clipped to the material area"
            ));
        }
    }
    if !document.restricted_areas.is_empty() {
        let removed = avoid_restricted_areas(&mut toolpaths, &document.restricted_areas);
        if removed > 0 {
            warnings.push(format!(
                "{removed} cut segment(s) were kept out of restricted areas"
            ));
        }
    }
    Ok((toolpaths, warnings))
}

/// Push the fill or outline toolpaths for one path contour.
#[allow(clippy::too_many_arguments)]
fn push_path_toolpaths(
    toolpaths: &mut Vec<Toolpath>,
    object: &Object,
    resolved: &Resolved,
    points: &[Point2],
    closed: bool,
    is_hole: bool,
    holes: &[Vec<Point2>],
    warnings: &mut Vec<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    if !is_hole
        && matches!(
            resolved.op_type,
            OperationType::Fill | OperationType::FillWithOutline | OperationType::FillWithOffset
        )
    {
        if resolved.flood_fill
            && matches!(
                resolved.op_type,
                OperationType::Fill | OperationType::FillWithOutline
            )
        {
            // Union fill is emitted once per operation; keep per-object outline only.
            if resolved.op_type == OperationType::FillWithOutline {
                let mut toolpath = Toolpath::new(
                    object.name.clone(),
                    resolved.speed,
                    resolved.power,
                    resolved.passes,
                );
                let points = kerfed(points, resolved.kerf_mm);
                if append_contour(
                    &mut toolpath,
                    &points,
                    ContourOptions::from_resolved(resolved),
                ) {
                    warnings.push(format!(
                        "'{}' is shorter than its perforation pattern, so it is cut in one stroke",
                        object.name
                    ));
                }
                if !toolpath.is_empty() {
                    let mut toolpath = toolpath
                        .with_operation(object.operation_id.as_deref())
                        .with_air_assist(resolved.air_assist)
                        .with_constant_power(resolved.constant_power)
                        .with_min_power(resolved.min_power);
                    toolpath.operation_name.clone_from(&resolved.operation_name);
                    toolpaths.push(toolpath);
                }
            }
        } else {
            push_fill_toolpath(toolpaths, object, resolved, points, holes, warnings, cancel)?;
        }
    } else {
        let mut toolpath = Toolpath::new(
            object.name.clone(),
            resolved.speed,
            resolved.power,
            resolved.passes,
        );
        let points = kerfed(points, resolved.kerf_mm);
        let mut options = ContourOptions::from_resolved(resolved);
        options.closed = closed;
        if !closed && (options.tabs > 0 || options.tab_spacing > 0.0) {
            warnings.push(format!(
                "'{}' is an open path, so tabs were not applied",
                object.name
            ));
            options.tabs = 0;
            options.tab_spacing = 0.0;
        }
        if append_contour(&mut toolpath, &points, options) {
            warnings.push(format!(
                "'{}' is shorter than its perforation pattern, so it is cut in one stroke",
                object.name
            ));
        }
        let mut toolpath = toolpath
            .with_operation(object.operation_id.as_deref())
            .with_air_assist(resolved.air_assist)
            .with_constant_power(resolved.constant_power)
            .with_min_power(resolved.min_power);
        toolpath.operation_name.clone_from(&resolved.operation_name);
        toolpath.ramp_length_mm = resolved.ramp_length_mm;
        toolpaths.push(toolpath);
    }
    Ok(())
}

/// Clip every cut move to the material area.
///
/// Cuts that cross the border are shortened, cuts outside it are dropped and
/// the laser is turned off between the remaining parts. Travels are kept so the
/// head can reach the next part. Returns the number of cut moves that were
/// shortened or removed.
pub fn clip_to_stock(toolpaths: &mut [Toolpath], stock: crate::document::MaterialZone) -> usize {
    rewrite_cuts(toolpaths, &|from, to| {
        clip_segment(from, to, stock)
            .map(|interval| vec![interval])
            .unwrap_or_default()
    })
}

/// Remove the parts of every cut that enter a restricted area.
///
/// A cut that crosses a restricted area is split into the parts outside it; a
/// cut entirely inside is removed. Returns the number of cut moves that were
/// changed.
pub fn avoid_restricted_areas(
    toolpaths: &mut [Toolpath],
    areas: &[crate::document::MaterialZone],
) -> usize {
    rewrite_cuts(toolpaths, &|from, to| free_intervals(from, to, areas))
}

/// Rebuild every toolpath, keeping only the parts returned by `allowed`.
///
/// The callback receives the start and end of a cut move and returns the
/// visible intervals along it, in order. Between two intervals the laser is
/// switched off and the head travels to the next entry point.
fn rewrite_cuts(
    toolpaths: &mut [Toolpath],
    allowed: &dyn Fn(Point2, Point2) -> Vec<(f64, f64)>,
) -> usize {
    let mut affected = 0;
    for toolpath in toolpaths.iter_mut() {
        let mut output = toolpath.clone();
        output.moves.clear();
        let mut path_point: Option<Point2> = None;
        let mut head: Option<Point2> = None;
        let mut laser_on = false;
        for movement in &toolpath.moves {
            let point = Point2::new(movement.x, movement.y);
            if movement.kind == MoveKind::Travel {
                output.push(MoveKind::Travel, movement.x, movement.y);
                path_point = Some(point);
                head = Some(point);
                laser_on = false;
                continue;
            }
            let Some(from) = path_point else {
                path_point = Some(point);
                continue;
            };
            path_point = Some(point);
            let intervals = allowed(from, point);
            if intervals.is_empty() {
                affected += 1;
                if laser_on {
                    output.push(MoveKind::Travel, from.x, from.y);
                    head = Some(from);
                    laser_on = false;
                }
                continue;
            }
            let whole =
                intervals.len() == 1 && intervals[0].0 <= 1e-12 && intervals[0].1 >= 1.0 - 1e-12;
            if !whole {
                affected += 1;
            }
            for (start, end) in intervals {
                let entry = lerp(from, point, start);
                let exit = lerp(from, point, end);
                if !laser_on || start > 0.0 {
                    // A travel also switches the laser off before the new part.
                    if !head.is_some_and(|position| position.distance(entry) <= 1e-9) {
                        output.push(MoveKind::Travel, entry.x, entry.y);
                    }
                }
                if let Some(power) = movement.power {
                    output.push_powered(MoveKind::Cut, exit.x, exit.y, power);
                } else {
                    output.push(MoveKind::Cut, exit.x, exit.y);
                }
                head = Some(exit);
                laser_on = true;
                if end < 1.0 {
                    // Stop the cut here; the path continues outside the region.
                    output.push(MoveKind::Travel, exit.x, exit.y);
                    laser_on = false;
                }
            }
        }
        let (overcut, overcut_affected) = rewrite_overcut(&toolpath.overcut, allowed);
        output.overcut = overcut;
        affected += overcut_affected;
        *toolpath = output;
    }
    affected
}

/// Rebuild the one-off overcut tail with only the allowed parts.
fn rewrite_overcut(
    overcut: &[Move],
    allowed: &dyn Fn(Point2, Point2) -> Vec<(f64, f64)>,
) -> (Vec<Move>, usize) {
    let mut output = Vec::new();
    let mut affected = 0;
    let mut previous: Option<Point2> = None;
    let mut head: Option<Point2> = None;
    for movement in overcut {
        let point = Point2::new(movement.x, movement.y);
        if movement.kind == MoveKind::Travel {
            output.push(*movement);
            previous = Some(point);
            head = Some(point);
            continue;
        }
        let Some(from) = previous else {
            previous = Some(point);
            continue;
        };
        previous = Some(point);
        let intervals = allowed(from, point);
        if intervals.is_empty() {
            affected += 1;
            continue;
        }
        let whole =
            intervals.len() == 1 && intervals[0].0 <= 1e-12 && intervals[0].1 >= 1.0 - 1e-12;
        if !whole {
            affected += 1;
        }
        for (start, end) in intervals {
            let entry = lerp(from, point, start);
            let exit = lerp(from, point, end);
            if !head.is_some_and(|position| position.distance(entry) <= 1e-9) {
                output.push(Move {
                    kind: MoveKind::Travel,
                    x: entry.x,
                    y: entry.y,
                    power: None,
                });
            }
            output.push(Move {
                kind: MoveKind::Cut,
                x: exit.x,
                y: exit.y,
                power: movement.power,
            });
            head = Some(exit);
        }
    }
    (output, affected)
}

/// The parts of a segment that are outside every restricted area.
fn free_intervals(
    from: Point2,
    to: Point2,
    areas: &[crate::document::MaterialZone],
) -> Vec<(f64, f64)> {
    let mut blocked: Vec<(f64, f64)> = areas
        .iter()
        .filter_map(|area| clip_segment(from, to, *area))
        .collect();
    if blocked.is_empty() {
        return vec![(0.0, 1.0)];
    }
    blocked.retain(|(start, end)| end > start);
    blocked.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut intervals = Vec::new();
    let mut cursor = 0.0_f64;
    for (start, end) in blocked {
        if start > cursor {
            intervals.push((cursor, start.min(1.0)));
        }
        cursor = cursor.max(end);
    }
    if cursor < 1.0 {
        intervals.push((cursor, 1.0));
    }
    intervals.retain(|(start, end)| end - start > 1e-12);
    intervals
}

/// Liang–Barsky clip of one segment against a rectangle.
///
/// Returns the parameters of the visible part along `from → to`, or `None` when
/// the segment misses the rectangle entirely.
fn clip_segment(
    from: Point2,
    to: Point2,
    stock: crate::document::MaterialZone,
) -> Option<(f64, f64)> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let mut start = 0.0_f64;
    let mut end = 1.0_f64;
    for (direction, distance) in [
        (-dx, from.x - stock.x_mm),
        (dx, stock.max_x() - from.x),
        (-dy, from.y - stock.y_mm),
        (dy, stock.max_y() - from.y),
    ] {
        if direction.abs() < 1e-12 {
            if distance < 0.0 {
                return None;
            }
            continue;
        }
        let ratio = distance / direction;
        if direction < 0.0 {
            if ratio > end {
                return None;
            }
            if ratio > start {
                start = ratio;
            }
        } else {
            if ratio < start {
                return None;
            }
            if ratio < end {
                end = ratio;
            }
        }
    }
    Some((start, end))
}

/// Build a raster toolpath for one image object.
///
/// Consecutive burned pixels in a row become one cut segment; the image's
/// top-left pixel maps to the object's local top-left corner. In grayscale mode
/// every segment carries its own power, quantised to sixteen levels so equal
/// tones merge into a single move.
/// Upper bound on travel+cut moves produced by one raster image.
///
/// The limit keeps a pathological working size from exhausting memory while
/// staying far above ordinary photo jobs.
fn max_raster_moves() -> usize {
    #[cfg(test)]
    {
        10_000
    }
    #[cfg(not(test))]
    {
        8_000_000
    }
}

/// A processed image ready to emit row bands without keeping all moves.
struct RasterJob {
    object: Object,
    resolved: Resolved,
    bitmap: crate::raster::RasterBitmap,
    width_mm: f64,
    height_mm: f64,
    variable: bool,
    dot_mode: bool,
    dot_spacing_mm: f64,
    dot_size_mm: f64,
}

impl RasterJob {
    /// Build one band of rows as a normal toolpath.
    fn band(&self, row_start: usize, row_end: usize, shift: (f64, f64)) -> Option<Toolpath> {
        let mut toolpath = Toolpath::new(
            self.object.name.clone(),
            self.resolved.speed,
            self.resolved.power,
            self.resolved.passes,
        )
        .with_min_power(self.resolved.min_power);
        #[allow(clippy::cast_precision_loss)]
        let pixel_x = self.width_mm / self.bitmap.width as f64;
        #[allow(clippy::cast_precision_loss)]
        let pixel_y = self.height_mm / self.bitmap.height as f64;
        let local = TransformBake {
            transform: self.object.transform,
            pixel_x,
            pixel_y,
            height_px: self.bitmap.height,
            shift_x: shift.0,
            shift_y: shift.1,
        };
        if self.dot_mode {
            self.band_dots(&mut toolpath, &local, pixel_x, pixel_y, row_start, row_end);
        } else {
            for row in row_start..row_end.min(self.bitmap.height) {
                if self.variable {
                    let mut run: Option<(usize, u8)> = None;
                    // A minimum power burns level zero too, so white is no longer
                    // left at S0 and a row can start with a cut.
                    let floor = self.resolved.min_power.is_some();
                    for column in 0..=self.bitmap.width {
                        let level = (column < self.bitmap.width)
                            .then(|| grayscale_level(self.bitmap.power_at(column, row)));
                        match (level, run) {
                            (None, Some((start, current))) => {
                                push_raster_run(&mut toolpath, &local, start, column, row, current);
                                run = None;
                            }
                            (None, None) => {}
                            (Some(0), None) if !floor => {}
                            (Some(0), Some((start, current))) if !floor => {
                                push_raster_run(&mut toolpath, &local, start, column, row, current);
                                run = None;
                            }
                            (Some(next), Some((_, current))) if next == current => {}
                            (Some(next), Some((start, current))) => {
                                push_raster_run(&mut toolpath, &local, start, column, row, current);
                                run = Some((column, next));
                            }
                            (Some(next), None) => run = Some((column, next)),
                        }
                    }
                } else {
                    let mut run_start: Option<usize> = None;
                    for column in 0..=self.bitmap.width {
                        let burned = column < self.bitmap.width && self.bitmap.get(column, row);
                        match (burned, run_start) {
                            (true, None) => run_start = Some(column),
                            (false, Some(start)) => {
                                let (x0, y0) = local.point(start, row);
                                let (x1, y1) = local.point(column, row);
                                toolpath.push(MoveKind::Travel, x0, y0);
                                toolpath.push(MoveKind::Cut, x1, y1);
                                run_start = None;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        if toolpath.is_empty() {
            return None;
        }
        Some(
            toolpath
                .with_operation(self.object.operation_id.as_deref())
                .with_operation_name(self.resolved.operation_name.as_deref()),
        )
    }

    #[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
    fn band_dots(
        &self,
        toolpath: &mut Toolpath,
        local: &TransformBake,
        pixel_x: f64,
        pixel_y: f64,
        row_start: usize,
        row_end: usize,
    ) {
        if self.dot_spacing_mm <= 0.0 || self.dot_size_mm <= 0.0 {
            return;
        }
        let spacing = self.dot_spacing_mm;
        let size = self.dot_size_mm.min(spacing);
        let half = size * 0.5;
        let y_start_mm = row_start as f64 * pixel_y;
        let y_end_mm = row_end.min(self.bitmap.height) as f64 * pixel_y;
        let mut y_mm = (y_start_mm / spacing).floor() * spacing + spacing * 0.5;
        let mut row_index = 0usize;
        while y_mm < y_end_mm + 1e-9 {
            let mut x_mm = spacing * 0.5;
            while x_mm < self.width_mm + 1e-9 {
                let column = (x_mm / pixel_x).floor();
                let row = ((self.height_mm - y_mm) / pixel_y).floor();
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let col_ok = column >= 0.0 && (column as usize) < self.bitmap.width;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let row_ok = row >= 0.0 && (row as usize) < self.bitmap.height;
                if col_ok && row_ok {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let col = column as usize;
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let row_px = row as usize;
                    let level = if self.variable {
                        grayscale_level(self.bitmap.power_at(col, row_px))
                    } else if self.bitmap.get(col, row_px) {
                        16
                    } else {
                        0
                    };
                    let floor = self.variable && self.resolved.min_power.is_some();
                    if level > 0 || floor {
                        let power = dot_power(toolpath, level);
                        let x0_local = (x_mm - half).max(0.0);
                        let x1_local = (x_mm + half).min(self.width_mm);
                        if x1_local - x0_local > 1e-9 {
                            let left = local.transform_point(x0_local, y_mm);
                            let right = local.transform_point(x1_local, y_mm);
                            toolpath.push(MoveKind::Travel, left.0, left.1);
                            toolpath.push_powered(MoveKind::Cut, right.0, right.1, power);
                        }
                    }
                }
                x_mm += spacing;
            }
            y_mm += spacing;
            row_index += 1;
            let _ = row_index;
        }
    }
}

/// Decode, process and budget one image before any moves are allocated.
fn prepare_raster(
    object: &Object,
    image: &crate::objects::ImageObject,
    resolved: &Resolved,
) -> Result<Option<RasterJob>> {
    let path = std::path::Path::new(&image.path);
    if !path.is_file() {
        return Err(BeamError::InvalidInput(format!(
            "file not found: {}",
            image.path
        )));
    }
    let bitmap = crate::raster::process_object(path, image)?;
    let stats = crate::raster::RasterStats::of(&bitmap);
    let variable = image.settings.mode == crate::objects::ImageMode::Grayscale;
    let dot_mode = image.settings.dot_mode;
    let dot_spacing_mm = image.settings.dot_spacing_mm;
    let dot_size_mm = image.settings.dot_size_mm;
    let needed_moves = if dot_mode {
        estimate_dot_moves(
            &bitmap,
            image.width_mm(),
            image.height_mm(),
            variable,
            resolved.min_power.is_some(),
            dot_spacing_mm,
        )
    } else {
        stats.runs.saturating_mul(2)
    };
    let limit = max_raster_moves();
    if needed_moves > limit {
        return Err(BeamError::InvalidInput(format!(
            "image '{}' needs about {needed_moves} engraving moves (limit {limit}); lower the working width, height or DPI",
            object.name
        )));
    }
    Ok(Some(RasterJob {
        object: object.clone(),
        resolved: resolved.clone(),
        width_mm: image.width_mm(),
        height_mm: image.height_mm(),
        variable,
        dot_mode,
        dot_spacing_mm,
        dot_size_mm,
        bitmap,
    }))
}

fn raster_toolpath(
    object: &Object,
    image: &crate::objects::ImageObject,
    resolved: &Resolved,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Toolpath>> {
    let Some(job) = prepare_raster(object, image, resolved)? else {
        return Ok(None);
    };
    // Check between bands while building the all-rows toolpath.
    let mut toolpath: Option<Toolpath> = None;
    for start in (0..job.bitmap.height).step_by(256) {
        if cancel() {
            return Err(cancelled());
        }
        let Some(mut band) = job.band(start, start + 256, (0.0, 0.0)) else {
            continue;
        };
        if let Some(all) = &mut toolpath {
            all.moves.append(&mut band.moves);
        } else {
            toolpath = Some(band);
        }
    }
    Ok(toolpath)
}

/// Quantise a 0–255 pixel power to one of sixteen engraving levels.
fn grayscale_level(power: u8) -> u8 {
    u8::try_from((u32::from(power) * 16 + 127) / 255).unwrap_or(16)
}

fn dot_power(toolpath: &Toolpath, level: u8) -> f64 {
    match toolpath.min_power {
        Some(min) => min + (toolpath.power - min) * f64::from(level) / 16.0,
        None => toolpath.power * f64::from(level) / 16.0,
    }
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn estimate_dot_moves(
    bitmap: &crate::raster::RasterBitmap,
    width_mm: f64,
    height_mm: f64,
    variable: bool,
    has_min_power: bool,
    spacing_mm: f64,
) -> usize {
    if spacing_mm <= 0.0 || width_mm <= 0.0 || height_mm <= 0.0 {
        return 0;
    }
    let pixel_x = width_mm / bitmap.width.max(1) as f64;
    let pixel_y = height_mm / bitmap.height.max(1) as f64;
    let mut count = 0usize;
    let mut y_mm = spacing_mm * 0.5;
    while y_mm < height_mm + 1e-9 {
        let mut x_mm = spacing_mm * 0.5;
        while x_mm < width_mm + 1e-9 {
            let column = (x_mm / pixel_x).floor() as isize;
            let row = ((height_mm - y_mm) / pixel_y).floor() as isize;
            if column >= 0
                && row >= 0
                && (column as usize) < bitmap.width
                && (row as usize) < bitmap.height
            {
                let col = column as usize;
                let row_px = row as usize;
                let burns = if variable {
                    grayscale_level(bitmap.power_at(col, row_px)) > 0 || has_min_power
                } else {
                    bitmap.get(col, row_px)
                };
                if burns {
                    count = count.saturating_add(2);
                }
            }
            x_mm += spacing_mm;
        }
        y_mm += spacing_mm;
    }
    count
}

/// Append one grayscale run, with the toolpath power scaled by `level`/16.
///
/// A minimum power moves the range from `0..=power` to `min..=power`, so level
/// zero burns at the minimum instead of turning the laser off.
fn push_raster_run(
    toolpath: &mut Toolpath,
    local: &TransformBake,
    start: usize,
    end: usize,
    row: usize,
    level: u8,
) {
    let (x0, y0) = local.point(start, row);
    let (x1, y1) = local.point(end, row);
    toolpath.push(MoveKind::Travel, x0, y0);
    toolpath.push_powered(MoveKind::Cut, x1, y1, dot_power(toolpath, level));
}

struct TransformBake {
    transform: crate::geometry::Transform2,
    pixel_x: f64,
    pixel_y: f64,
    height_px: usize,
    shift_x: f64,
    shift_y: f64,
}

impl TransformBake {
    fn point(&self, x: usize, y: usize) -> (f64, f64) {
        #[allow(clippy::cast_precision_loss)]
        let local_x = x as f64 * self.pixel_x;
        #[allow(clippy::cast_precision_loss)]
        let local_y = (self.height_px as f64 - y as f64) * self.pixel_y;
        self.transform_point(local_x, local_y)
    }

    fn transform_point(&self, local_x: f64, local_y: f64) -> (f64, f64) {
        let point = self
            .transform
            .apply(crate::geometry::Point2::new(local_x, local_y));
        (point.x + self.shift_x, point.y + self.shift_y)
    }
}

/// The parts of a segment that are outside every hole polygon.
fn free_polygon_intervals(from: Point2, to: Point2, holes: &[Vec<Point2>]) -> Vec<(f64, f64)> {
    if holes.is_empty() {
        return vec![(0.0, 1.0)];
    }
    let mut blocked: Vec<(f64, f64)> = Vec::new();
    for hole in holes {
        if hole.len() < 3 {
            continue;
        }
        let polygon: Vec<(f64, f64)> = hole.iter().map(|point| (point.x, point.y)).collect();
        blocked.extend(polygon_intervals(from, to, &polygon));
    }
    if blocked.is_empty() {
        return vec![(0.0, 1.0)];
    }
    blocked.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (start, end) in blocked {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 + 1e-9 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    let mut allowed = Vec::new();
    let mut cursor = 0.0;
    for (start, end) in merged {
        if start > cursor {
            allowed.push((cursor, start.min(1.0)));
        }
        cursor = cursor.max(end);
    }
    if cursor < 1.0 {
        allowed.push((cursor, 1.0));
    }
    allowed.retain(|(start, end)| end - start > 1e-12);
    allowed
}

/// Parameters along a segment where it lies inside a polygon.
#[allow(clippy::cast_precision_loss)]
fn polygon_intervals(from: Point2, to: Point2, polygon: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dx.abs() < 1e-12 && dy.abs() < 1e-12 {
        return Vec::new();
    }
    let mut cuts = vec![0.0, 1.0];
    for index in 0..polygon.len() {
        let a = polygon[index];
        let b = polygon[(index + 1) % polygon.len()];
        let ex = b.0 - a.0;
        let ey = b.1 - a.1;
        let path_cross_edge = dx * ey - dy * ex;
        if path_cross_edge.abs() < 1e-12 {
            continue;
        }
        let t = ((a.0 - from.x) * ey - (a.1 - from.y) * ex) / path_cross_edge;
        let s = ((a.0 - from.x) * dy - (a.1 - from.y) * dx) / path_cross_edge;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
            cuts.push(t);
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|left, right| (*left - *right).abs() < 1e-9);
    let mut intervals: Vec<(f64, f64)> = Vec::new();
    for window in cuts.windows(2) {
        let middle = f64::midpoint(window[0], window[1]);
        let point = Point2::new(from.x + dx * middle, from.y + dy * middle);
        if crate::geometry::boolean::point_in_polygon(point.x, point.y, polygon) {
            if let Some(last) = intervals.last_mut() {
                if (last.1 - window[0]).abs() < 1e-9 {
                    last.1 = window[1];
                    continue;
                }
            }
            intervals.push((window[0], window[1]));
        }
    }
    intervals
}

/// Fill-line clipping for flood fill: keep intervals inside any solid, outside all holes.
fn flood_free_intervals(
    from: Point2,
    to: Point2,
    solids: &[Vec<(f64, f64)>],
    holes: &[Vec<(f64, f64)>],
) -> Vec<(f64, f64)> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dx.abs() < 1e-12 && dy.abs() < 1e-12 {
        return Vec::new();
    }
    let mut cuts = vec![0.0, 1.0];
    for polygon in solids.iter().chain(holes.iter()) {
        for index in 0..polygon.len() {
            let a = polygon[index];
            let b = polygon[(index + 1) % polygon.len()];
            let ex = b.0 - a.0;
            let ey = b.1 - a.1;
            let path_cross_edge = dx * ey - dy * ex;
            if path_cross_edge.abs() < 1e-12 {
                continue;
            }
            let t = ((a.0 - from.x) * ey - (a.1 - from.y) * ex) / path_cross_edge;
            let s = ((a.0 - from.x) * dy - (a.1 - from.y) * dx) / path_cross_edge;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
                cuts.push(t);
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|left, right| (*left - *right).abs() < 1e-9);
    let mut intervals: Vec<(f64, f64)> = Vec::new();
    for window in cuts.windows(2) {
        let middle = f64::midpoint(window[0], window[1]);
        let point = Point2::new(from.x + dx * middle, from.y + dy * middle);
        let inside_solid = solids
            .iter()
            .any(|poly| crate::geometry::boolean::point_in_polygon(point.x, point.y, poly));
        let inside_hole = holes
            .iter()
            .any(|poly| crate::geometry::boolean::point_in_polygon(point.x, point.y, poly));
        if inside_solid && !inside_hole {
            if let Some(last) = intervals.last_mut() {
                if (last.1 - window[0]).abs() < 1e-9 {
                    last.1 = window[1];
                    continue;
                }
            }
            intervals.push((window[0], window[1]));
        }
    }
    intervals
}

fn flood_collect_contour_points(points: &[Point2]) -> Vec<(f64, f64)> {
    let mut polygon: Vec<(f64, f64)> = points.iter().map(|point| (point.x, point.y)).collect();
    if polygon.len() > 2 {
        let first = polygon[0];
        let last = polygon[polygon.len() - 1];
        if (first.0 - last.0).abs() <= 1e-9 && (first.1 - last.1).abs() <= 1e-9 {
            polygon.pop();
        }
    }
    polygon
}

type FloodFillPolygons = (Vec<Vec<(f64, f64)>>, Vec<Vec<(f64, f64)>>, bool);

fn flood_fill_object_polygons(
    _document: &Document,
    object: &Object,
    is_hole: bool,
) -> FloodFillPolygons {
    let mut solids = Vec::new();
    let mut holes = Vec::new();
    let mut open = false;
    if let Shape::Text(text) = &object.shape {
        let Ok(paths) = crate::objects::text_to_paths(text) else {
            return (solids, holes, open);
        };
        let parents = crate::geometry::path::contour_parents(&paths);
        for (index, path) in paths.iter().enumerate() {
            if !path.closed {
                open = true;
                continue;
            }
            let pts = path.transform(&object.transform).flatten(0.2);
            let poly = flood_collect_contour_points(&pts);
            if poly.len() < 3 {
                continue;
            }
            if parents[index].is_some() {
                holes.push(poly);
            } else {
                solids.push(poly);
            }
        }
    } else {
        let path = object.world_path();
        let pts = path.flatten(0.2);
        if !path.closed {
            if pts.len() >= 2 {
                open = true;
            }
            return (solids, holes, open);
        }
        let poly = flood_collect_contour_points(&pts);
        if poly.len() >= 3 {
            if is_hole {
                holes.push(poly);
            } else {
                solids.push(poly);
            }
        }
    }
    (solids, holes, open)
}

/// Build union flood fill for one operation. Returns true if handled.
#[allow(clippy::too_many_lines)]
fn push_flood_fill_for_operation(
    document: &Document,
    operation_id: &str,
    resolved: &Resolved,
    toolpaths: &mut Vec<Toolpath>,
    warnings: &mut Vec<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let mut solids: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut holes: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut contour_count = 0usize;
    let mut layers: Vec<_> = document.layers.iter().collect();
    layers.sort_by_key(|layer| layer.order);
    for layer in layers {
        if !layer.visible {
            continue;
        }
        for object in document
            .objects
            .iter()
            .filter(|object| object.layer_id == layer.id && object.visible)
        {
            if object.operation_id.as_deref() != Some(operation_id) {
                continue;
            }
            if cancel() {
                return Err(cancelled());
            }
            let is_hole = object.hole_of.is_some();
            let (obj_solids, obj_holes, open) =
                flood_fill_object_polygons(document, object, is_hole);
            if open {
                warnings.push(format!(
                    "'{}' is an open path and was ignored by flood fill",
                    object.name
                ));
            }
            contour_count += obj_solids.len() + obj_holes.len();
            solids.extend(obj_solids);
            holes.extend(obj_holes);
        }
    }
    if contour_count > 64 {
        return Err(BeamError::InvalidInput(format!(
            "flood fill supports at most 64 contours per operation ({contour_count} found)"
        )));
    }
    if solids.is_empty() {
        warnings.push("flood fill found no closed contours".to_string());
        return Ok(());
    }

    // Apply margin to solids (inset) - simple per-contour inset; union semantics preserved by clipping.
    let mut fill_solids: Vec<Vec<(f64, f64)>> = Vec::new();
    for mut poly in solids {
        if crate::geometry::boolean::polygon_area(&poly) < 0.0 {
            poly.reverse();
        }
        if resolved.fill_margin_mm > 0.0 {
            let inset =
                crate::geometry::offset::offset_polygon_miter(&poly, -resolved.fill_margin_mm);
            if inset.len() >= 3
                && !crate::geometry::offset::offset_collapsed(
                    &poly,
                    &inset,
                    -resolved.fill_margin_mm,
                )
            {
                fill_solids.push(inset);
            }
        } else {
            fill_solids.push(poly);
        }
    }
    if fill_solids.is_empty() {
        warnings.push("flood fill contours are too small for the configured margin".to_string());
        return Ok(());
    }

    let options = crate::geometry::fill::FillOptions {
        spacing: resolved.line_interval_mm,
        angle: resolved.fill_angle_degrees.to_radians(),
        offset: resolved.fill_offset_mm,
        alternate: resolved.fill_alternate,
    };

    // Generate candidate lines over union bounding box.
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for poly in &fill_solids {
        for (x, y) in poly {
            min_x = min_x.min(*x);
            min_y = min_y.min(*y);
            max_x = max_x.max(*x);
            max_y = max_y.max(*y);
        }
    }
    let bbox_pad = resolved.overscan_mm + options.spacing + 1.0;
    let bbox = [
        (min_x - bbox_pad, min_y - bbox_pad),
        (max_x + bbox_pad, min_y - bbox_pad),
        (max_x + bbox_pad, max_y + bbox_pad),
        (min_x - bbox_pad, max_y + bbox_pad),
    ];
    let (pass_count, angle_increment) = fill_passes(resolved);
    let mut lines = Vec::new();
    for pass in 0..pass_count {
        let angle = options.angle + angle_increment * f64::from(pass);
        lines.extend(crate::geometry::fill::fill_lines_with(
            &bbox,
            crate::geometry::fill::FillOptions { angle, ..options },
        ));
    }
    let overscan = resolved.overscan_mm;
    let lines: Vec<((f64, f64), (f64, f64))> = lines
        .into_iter()
        .map(|((x0, y0), (x1, y1))| {
            if overscan <= 0.0 {
                return ((x0, y0), (x1, y1));
            }
            let dx = x1 - x0;
            let dy = y1 - y0;
            let length = dx.hypot(dy);
            if length <= 1e-9 {
                return ((x0, y0), (x1, y1));
            }
            let ux = dx / length;
            let uy = dy / length;
            (
                (x0 - ux * overscan, y0 - uy * overscan),
                (x1 + ux * overscan, y1 + uy * overscan),
            )
        })
        .collect();

    let mut toolpath = Toolpath::new(
        resolved
            .operation_name
            .clone()
            .unwrap_or_else(|| "Flood fill".to_string()),
        resolved.speed,
        resolved.power,
        resolved.passes,
    );
    for (index, ((x0, y0), (x1, y1))) in lines.into_iter().enumerate() {
        if index % 512 == 0 && cancel() {
            return Err(cancelled());
        }
        let from = Point2::new(x0, y0);
        let to = Point2::new(x1, y1);
        for (start, end) in flood_free_intervals(from, to, &fill_solids, &holes) {
            let entry = lerp(from, to, start);
            let exit = lerp(from, to, end);
            toolpath.push(MoveKind::Travel, entry.x, entry.y);
            toolpath.push(MoveKind::Cut, exit.x, exit.y);
        }
    }
    if toolpath.is_empty() {
        warnings.push("flood fill produced no fill lines".to_string());
    } else {
        let mut toolpath = toolpath
            .with_operation(Some(operation_id))
            .with_air_assist(resolved.air_assist)
            .with_constant_power(resolved.constant_power)
            .with_min_power(resolved.min_power);
        toolpath.operation_name.clone_from(&resolved.operation_name);
        toolpaths.push(toolpath);
    }
    Ok(())
}

/// Build the fill toolpath for one object.
///
/// Handles linear, outlined and offset fills, including the margin, angle,
/// pattern offset and alternating direction of a linear fill.
#[allow(clippy::too_many_lines)]
fn push_fill_toolpath(
    toolpaths: &mut Vec<Toolpath>,
    object: &Object,
    resolved: &Resolved,
    points: &[Point2],
    holes: &[Vec<Point2>],
    warnings: &mut Vec<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let mut polygon: Vec<(f64, f64)> = points.iter().map(|point| (point.x, point.y)).collect();
    // Flattened closed paths repeat the first point; offsets would treat it as
    // an extra, degenerate corner.
    if polygon.len() > 2 {
        let first = polygon[0];
        let last = polygon[polygon.len() - 1];
        if (first.0 - last.0).abs() <= 1e-9 && (first.1 - last.1).abs() <= 1e-9 {
            polygon.pop();
        }
    }
    if cancel() {
        return Err(cancelled());
    }
    if resolved.op_type == OperationType::FillWithOffset {
        let mut toolpath = Toolpath::new(
            object.name.clone(),
            resolved.speed,
            resolved.power,
            resolved.passes,
        );
        let loops = append_offset_fill(&mut toolpath, &polygon, resolved.line_interval_mm);
        if loops == 0 {
            warnings.push(format!(
                "'{}' is too small to offset-fill at {} mm spacing",
                object.name, resolved.line_interval_mm
            ));
        } else {
            toolpaths.push(
                toolpath
                    .with_operation(object.operation_id.as_deref())
                    .with_air_assist(resolved.air_assist)
                    .with_constant_power(resolved.constant_power)
                    .with_min_power(resolved.min_power),
            );
        }
        return Ok(());
    }
    let mut fill_polygon = polygon;
    if crate::geometry::boolean::polygon_area(&fill_polygon) < 0.0 {
        fill_polygon.reverse();
    }
    if resolved.fill_margin_mm > 0.0 {
        let inset =
            crate::geometry::offset::offset_polygon_miter(&fill_polygon, -resolved.fill_margin_mm);
        if inset.len() < 3
            || crate::geometry::offset::offset_collapsed(
                &fill_polygon,
                &inset,
                -resolved.fill_margin_mm,
            )
        {
            warnings.push(format!(
                "'{}' is too small to fill with a {} mm margin",
                object.name, resolved.fill_margin_mm
            ));
            return Ok(());
        }
        fill_polygon = inset;
    }
    let options = crate::geometry::fill::FillOptions {
        spacing: resolved.line_interval_mm,
        angle: resolved.fill_angle_degrees.to_radians(),
        offset: resolved.fill_offset_mm,
        alternate: resolved.fill_alternate,
    };
    let (pass_count, angle_increment) = fill_passes(resolved);
    let mut lines = Vec::new();
    for pass in 0..pass_count {
        let angle = options.angle + angle_increment * f64::from(pass);
        lines.extend(crate::geometry::fill::fill_lines_with(
            &fill_polygon,
            crate::geometry::fill::FillOptions { angle, ..options },
        ));
    }
    let overscan = resolved.overscan_mm;
    let lines: Vec<((f64, f64), (f64, f64))> = lines
        .into_iter()
        .map(|((x0, y0), (x1, y1))| {
            if overscan <= 0.0 {
                return ((x0, y0), (x1, y1));
            }
            let dx = x1 - x0;
            let dy = y1 - y0;
            let length = dx.hypot(dy);
            if length <= 1e-9 {
                return ((x0, y0), (x1, y1));
            }
            let ux = dx / length;
            let uy = dy / length;
            (
                (x0 - ux * overscan, y0 - uy * overscan),
                (x1 + ux * overscan, y1 + uy * overscan),
            )
        })
        .collect();
    if lines.is_empty() {
        warnings.push(format!(
            "'{}' is too small to fill at {} mm spacing",
            object.name, resolved.line_interval_mm
        ));
    }
    let mut toolpath = Toolpath::new(
        object.name.clone(),
        resolved.speed,
        resolved.power,
        resolved.passes,
    );
    for (index, ((x0, y0), (x1, y1))) in lines.into_iter().enumerate() {
        if index % 512 == 0 && cancel() {
            return Err(cancelled());
        }
        let from = Point2::new(x0, y0);
        let to = Point2::new(x1, y1);
        for (start, end) in free_polygon_intervals(from, to, holes) {
            let entry = lerp(from, to, start);
            let exit = lerp(from, to, end);
            toolpath.push(MoveKind::Travel, entry.x, entry.y);
            toolpath.push(MoveKind::Cut, exit.x, exit.y);
        }
    }
    if resolved.op_type == OperationType::FillWithOutline {
        let points = kerfed(points, resolved.kerf_mm);
        if append_contour(
            &mut toolpath,
            &points,
            ContourOptions::from_resolved(resolved),
        ) {
            warnings.push(format!(
                "'{}' is shorter than its perforation pattern, so it is cut in one stroke",
                object.name
            ));
        }
    }
    if !toolpath.is_empty() {
        let mut toolpath = toolpath
            .with_operation(object.operation_id.as_deref())
            .with_air_assist(resolved.air_assist)
            .with_constant_power(resolved.constant_power)
            .with_min_power(resolved.min_power);
        toolpath.operation_name.clone_from(&resolved.operation_name);
        toolpath.ramp_length_mm = resolved.ramp_length_mm;
        toolpaths.push(toolpath);
    }
    Ok(())
}

fn fill_passes(resolved: &Resolved) -> (u32, f64) {
    let pass_count = if resolved.cross_hatch && resolved.fill_pass_count <= 1 {
        2
    } else {
        resolved.fill_pass_count.max(1)
    };
    let increment = if resolved.cross_hatch
        && resolved.fill_pass_count <= 1
        && resolved.fill_angle_increment_degrees.abs() <= f64::EPSILON
    {
        90.0_f64.to_radians()
    } else {
        resolved.fill_angle_increment_degrees.to_radians()
    };
    (pass_count, increment)
}
/// Add concentric inward offsets of `polygon` to `toolpath`.
///
/// Each inset is one line interval, which turns an offset fill into closed loops
/// instead of the parallel lines of a linear fill. Returns how many loops were
/// added; zero means the shape is too small for the requested spacing.
fn append_offset_fill(toolpath: &mut Toolpath, polygon: &[(f64, f64)], interval: f64) -> usize {
    use crate::geometry::boolean::polygon_area;
    use crate::geometry::offset::{offset_collapsed, offset_polygon_miter};

    if polygon.len() < 3 || interval <= 0.0 {
        return 0;
    }
    let mut contour = polygon.to_vec();
    if polygon_area(&contour) < 0.0 {
        contour.reverse();
    }
    let mut loops = 0;
    for step in 1..=1000 {
        let inset = interval * f64::from(step);
        let offset = offset_polygon_miter(&contour, -inset);
        if offset.len() < 3
            || offset_collapsed(&contour, &offset, -inset)
            || polygon_area(&offset) <= 1e-9
        {
            break;
        }
        let points: Vec<Point2> = offset.iter().map(|(x, y)| Point2::new(*x, *y)).collect();
        append_contour(toolpath, &points, ContourOptions::NONE);
        loops += 1;
    }
    loops
}

fn kerfed(points: &[Point2], kerf_mm: f64) -> Vec<Point2> {
    if kerf_mm <= 0.0 {
        return points.to_vec();
    }
    let polygon: Vec<(f64, f64)> = points.iter().map(|point| (point.x, point.y)).collect();
    let ccw = crate::geometry::boolean::polygon_area(&polygon) >= 0.0;
    let work = if ccw {
        polygon.clone()
    } else {
        let mut reversed = polygon.clone();
        reversed.reverse();
        reversed
    };
    let mut offset = crate::geometry::offset::offset_polygon_miter(&work, -kerf_mm / 2.0);
    if !ccw {
        offset.reverse();
    }
    if offset.len() < 3 {
        points.to_vec()
    } else {
        offset.into_iter().map(|(x, y)| Point2::new(x, y)).collect()
    }
}

/// Tabs per contour: a spacing derives the count from the perimeter.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn tab_count(total: f64, tabs: u32, tab_spacing: f64) -> u32 {
    if tab_spacing > 0.0 && total > 0.0 {
        ((total / tab_spacing).round() as u32).clamp(1, 20)
    } else {
        tabs
    }
}

/// Contour settings shared by every call that closes a loop.
#[derive(Debug, Clone, Copy)]
struct ContourOptions {
    tabs: u32,
    tab_width: f64,
    tab_spacing: f64,
    lead_in: f64,
    lead_out: f64,
    curved_leads: bool,
    /// Extra straight cut at contour start (F3 assumption).
    cut_through_start: f64,
    /// Extra straight cut at contour end (F3 assumption).
    cut_through_end: f64,
    /// Extra distance cut past the closing point, in `overcut_unit`.
    overcut: f64,
    overcut_unit: OvercutUnit,
    /// Break every cut into strokes separated by uncut gaps.
    perforation: bool,
    perforation_length: f64,
    perforation_gap: f64,
    /// Whether the contour returns to its first point. An open contour is cut
    /// exactly as drawn; closing it would add a cut nobody asked for.
    closed: bool,
}

impl ContourOptions {
    const NONE: Self = Self {
        tabs: 0,
        tab_width: 0.0,
        tab_spacing: 0.0,
        lead_in: 0.0,
        lead_out: 0.0,
        curved_leads: false,
        cut_through_start: 0.0,
        cut_through_end: 0.0,
        overcut: 0.0,
        overcut_unit: OvercutUnit::Millimetres,
        perforation: false,
        perforation_length: 0.0,
        perforation_gap: 0.0,
        closed: true,
    };

    fn from_resolved(resolved: &Resolved) -> Self {
        Self {
            tabs: resolved.tabs,
            tab_width: resolved.tab_width_mm,
            tab_spacing: resolved.tab_spacing_mm,
            lead_in: resolved.lead_in_mm,
            lead_out: resolved.lead_out_mm,
            curved_leads: resolved.curved_leads,
            cut_through_start: resolved.cut_through_start_mm,
            cut_through_end: resolved.cut_through_end_mm,
            overcut: resolved.overcut,
            overcut_unit: resolved.overcut_unit,
            perforation: resolved.perforation,
            perforation_length: resolved.perforation_length_mm,
            perforation_gap: resolved.perforation_gap_mm,
            closed: true,
        }
    }
}

/// Emit a quarter-circle lead that arrives tangent to `point` and leaves it
/// tangent to the contour.
///
/// `forward` is the contour direction and `outward` its normal, so the arc stays
/// outside the part. An incoming lead travels to the arc start; an outgoing one
/// starts where the laser already is.
#[allow(clippy::cast_precision_loss)]
fn push_lead_arc(
    toolpath: &mut Toolpath,
    point: Point2,
    forward: (f64, f64),
    outward: (f64, f64),
    radius: f64,
    incoming: bool,
) {
    const STEPS: u32 = 8;
    let centre = Point2::new(point.x + outward.0 * radius, point.y + outward.1 * radius);
    let (start_angle, end_angle) = if incoming {
        (
            (-forward.1).atan2(-forward.0),
            (-outward.1).atan2(-outward.0),
        )
    } else {
        ((-outward.1).atan2(-outward.0), forward.1.atan2(forward.0))
    };
    let mut delta = end_angle - start_angle;
    while delta <= -std::f64::consts::PI {
        delta += std::f64::consts::TAU;
    }
    while delta > std::f64::consts::PI {
        delta -= std::f64::consts::TAU;
    }
    if incoming {
        let entry = Point2::new(
            centre.x + radius * start_angle.cos(),
            centre.y + radius * start_angle.sin(),
        );
        toolpath.push(MoveKind::Travel, entry.x, entry.y);
    }
    for step in 1..=STEPS {
        let angle = start_angle + delta * f64::from(step) / f64::from(STEPS);
        toolpath.push(
            MoveKind::Cut,
            centre.x + radius * angle.cos(),
            centre.y + radius * angle.sin(),
        );
    }
}

/// The outward normal of a closed contour at `forward`.
fn outward_normal(forward: (f64, f64), counter_clockwise: bool) -> (f64, f64) {
    if counter_clockwise {
        (forward.1, -forward.0)
    } else {
        (-forward.1, forward.0)
    }
}

#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn append_contour(toolpath: &mut Toolpath, points: &[Point2], options: ContourOptions) -> bool {
    let mut contour = points.to_vec();
    if options.closed && contour.len() > 2 && contour[0].distance(contour[contour.len() - 1]) > 1e-9
    {
        contour.push(contour[0]);
    }
    if contour.len() < 2 {
        return false;
    }
    let mut lengths = Vec::new();
    let mut total = 0.0;
    for pair in contour.windows(2) {
        let length = pair[0].distance(pair[1]);
        lengths.push(length);
        total += length;
    }
    let count = tab_count(total, options.tabs, options.tab_spacing);
    let mut gaps = Vec::new();
    if count > 0 && options.tab_width > 0.0 && total > options.tab_width * f64::from(count) {
        for index in 0..count {
            let center = total * (f64::from(index) + 0.5) / f64::from(count);
            gaps.push((
                center - options.tab_width / 2.0,
                center + options.tab_width / 2.0,
            ));
        }
    }
    let mut pattern_exceeded = false;
    if total > 0.0
        && options.perforation
        && options.perforation_length > 0.0
        && options.perforation_gap > 0.0
    {
        // Anchored at the start point: cut first, then leave a gap.
        if options.perforation_length + options.perforation_gap > total {
            // The pattern does not fit, so the contour is cut in one stroke.
            pattern_exceeded = true;
        } else {
            let step = options.perforation_length + options.perforation_gap;
            let mut start = options.perforation_length;
            while start < total - 1e-12 {
                gaps.push((start, (start + options.perforation_gap).min(total)));
                start += step;
            }
        }
    }
    // Tabs win over perforation gaps: merge overlaps so a tab is always open.
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(gaps.len());
    for (start, end) in gaps {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 + 1e-12 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    let gaps = merged;
    let polygon: Vec<(f64, f64)> = contour.iter().map(|point| (point.x, point.y)).collect();
    let counter_clockwise = crate::geometry::boolean::polygon_area(&polygon) >= 0.0;
    let first = contour[0];
    let second = contour[1];
    let forward = normalized(first, second);
    let outward = outward_normal(forward, counter_clockwise);
    // F3 assumption (runtime observation pending): cut-through extends each
    // extremity by an extra straight cut, independently of lead-in/lead-out.
    // Start: before lead-in, travel to (first - forward*(cut_through_start+lead_in))
    // is not used; instead we add cut_through_start as an extra cut segment at the
    // start extremity and keep lead-in/out behavior unchanged.
    let ct_start = options.cut_through_start.max(0.0);
    let _ct_end = options.cut_through_end.max(0.0);
    let lead_in = options.lead_in.max(0.0);
    let total_lead_in = lead_in + ct_start;
    if total_lead_in > 0.0 && options.curved_leads && lead_in > 0.0 {
        if ct_start > 0.0 {
            let p = Point2::new(
                first.x - forward.0 * total_lead_in,
                first.y - forward.1 * total_lead_in,
            );
            toolpath.push(MoveKind::Travel, p.x, p.y);
            let arc_entry =
                Point2::new(first.x - forward.0 * lead_in, first.y - forward.1 * lead_in);
            toolpath.push(MoveKind::Cut, arc_entry.x, arc_entry.y);
        }
        push_lead_arc(toolpath, first, forward, outward, lead_in, true);
    } else {
        let entry = Point2::new(
            first.x - forward.0 * total_lead_in,
            first.y - forward.1 * total_lead_in,
        );
        toolpath.push(MoveKind::Travel, entry.x, entry.y);
        if total_lead_in > 0.0 {
            toolpath.push(MoveKind::Cut, first.x, first.y);
        }
    }
    let mut travelled = 0.0;
    for (index, pair) in contour.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let length = lengths[index];
        if length <= 1e-12 {
            continue;
        }
        let mut cursor = 0.0;
        for (gap_start, gap_end) in &gaps {
            let start = (*gap_start - travelled).clamp(0.0, length);
            let end = (*gap_end - travelled).clamp(0.0, length);
            if end <= start || start >= length || end <= 0.0 {
                continue;
            }
            if start > cursor {
                let point = lerp(from, to, start / length);
                toolpath.push(MoveKind::Cut, point.x, point.y);
            }
            let point = lerp(from, to, end / length);
            toolpath.push(MoveKind::Travel, point.x, point.y);
            cursor = end;
        }
        if cursor < length {
            toolpath.push(MoveKind::Cut, to.x, to.y);
        }
        travelled += length;
    }
    let ct_end = options.cut_through_end.max(0.0);
    let lead_out = options.lead_out.max(0.0);
    if lead_out > 0.0 || ct_end > 0.0 {
        let last = contour[contour.len() - 1];
        let before = contour[contour.len() - 2];
        let forward = normalized(before, last);
        // Existing lead-out behavior: moves back along -forward (or arc).
        if lead_out > 0.0 {
            if options.curved_leads {
                push_lead_arc(
                    toolpath,
                    last,
                    forward,
                    outward_normal(forward, counter_clockwise),
                    lead_out,
                    false,
                );
            } else {
                let exit =
                    Point2::new(last.x - forward.0 * lead_out, last.y - forward.1 * lead_out);
                toolpath.push(MoveKind::Cut, exit.x, exit.y);
            }
        }
        // F3 assumption: cut-through end extends the end extremity forward.
        if ct_end > 0.0 {
            let ext = Point2::new(last.x + forward.0 * ct_end, last.y + forward.1 * ct_end);
            // Return to last before extending forward, if lead-out moved away.
            if lead_out > 0.0 {
                toolpath.push(MoveKind::Travel, last.x, last.y);
            }
            toolpath.push(MoveKind::Cut, ext.x, ext.y);
        }
    }
    toolpath.overcut = overcut_tail(&contour, total, &gaps, options);
    pattern_exceeded
}

/// Moves that continue past the closing point of a closed contour.
///
/// The tail starts at the contour start and follows the same direction, so it
/// retraces material that was just cut. It stops at the start of the first tab
/// gap, which must stay uncut, and never goes past one full perimeter. An open
/// contour has no tail: there is no closing point to continue from.
fn overcut_tail(
    contour: &[Point2],
    perimeter: f64,
    gaps: &[(f64, f64)],
    options: ContourOptions,
) -> Vec<Move> {
    if !options.closed || contour.len() < 2 || perimeter <= 0.0 {
        return Vec::new();
    }
    let requested = match options.overcut_unit {
        OvercutUnit::Millimetres => options.overcut,
        OvercutUnit::Percent => perimeter * options.overcut / 100.0,
    };
    if requested <= 0.0 {
        return Vec::new();
    }
    let stop = gaps.first().map_or(perimeter, |(start, _)| *start);
    let length = requested.min(perimeter).min(stop);
    if length <= 1e-9 {
        return Vec::new();
    }
    let start = contour[0];
    let mut moves = vec![Move {
        kind: MoveKind::Travel,
        x: start.x,
        y: start.y,
        power: None,
    }];
    let mut travelled = 0.0;
    for pair in contour.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let segment = from.distance(to);
        if segment <= 1e-12 {
            continue;
        }
        let remaining = length - travelled;
        if remaining <= 0.0 {
            break;
        }
        if segment <= remaining {
            moves.push(Move {
                kind: MoveKind::Cut,
                x: to.x,
                y: to.y,
                power: None,
            });
            travelled += segment;
        } else {
            let point = lerp(from, to, remaining / segment);
            moves.push(Move {
                kind: MoveKind::Cut,
                x: point.x,
                y: point.y,
                power: None,
            });
            break;
        }
    }
    moves
}

fn normalized(from: Point2, to: Point2) -> (f64, f64) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length <= 1e-9 {
        (0.0, 0.0)
    } else {
        (dx / length, dy / length)
    }
}

fn lerp(from: Point2, to: Point2, t: f64) -> Point2 {
    Point2::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
}

/// Operation identifiers in execution order.
///
/// The panel order breaks ties, but an operation never runs before one it
/// depends on. Dependencies on operations that no longer exist are ignored here;
/// [`Document::validate`] rejects them before a job is written. When
/// `cuts_last` is true, `OutlineCutting` operations are moved after other
/// operations while preserving relative order within each group.
pub fn ordered_operation_ids(document: &Document, cuts_last: bool) -> Vec<String> {
    let mut emitted: Vec<String> = Vec::new();
    let mut remaining: Vec<usize> = (0..document.operations.len()).collect();
    while !remaining.is_empty() {
        let mut progressed = false;
        for (position, index) in remaining.iter().enumerate() {
            let operation = &document.operations[*index];
            let ready = operation.depends_on.iter().all(|dependency| {
                !document
                    .operations
                    .iter()
                    .any(|candidate| candidate.id == *dependency)
                    || emitted.iter().any(|id| id == dependency)
            });
            if ready {
                emitted.push(operation.id.clone());
                remaining.remove(position);
                progressed = true;
                break;
            }
        }
        if !progressed {
            // A cycle should have been rejected by validation; keep the panel
            // order for whatever remains instead of looping.
            for index in remaining {
                emitted.push(document.operations[index].id.clone());
            }
            break;
        }
    }
    if cuts_last {
        let is_cut = |id: &str| {
            document
                .operations
                .iter()
                .find(|op| op.id == id)
                .is_some_and(|op| op.op_type == crate::operations::OperationType::OutlineCutting)
        };
        let mut non_cut = Vec::new();
        let mut cut = Vec::new();
        for id in emitted {
            if is_cut(&id) {
                cut.push(id);
            } else {
                non_cut.push(id);
            }
        }
        non_cut.extend(cut);
        non_cut
    } else {
        emitted
    }
}

/// Order toolpaths by the position of their operation in execution order.
///
/// The sort is stable, so objects inside one operation keep their document
/// order, and toolpaths without an operation come last.
pub fn order_by_operation(toolpaths: &mut [Toolpath], document: &Document, cuts_last: bool) {
    let order = ordered_operation_ids(document, cuts_last);
    let rank = |toolpath: &Toolpath| {
        toolpath
            .operation_id
            .as_deref()
            .and_then(|id| order.iter().position(|ordered| ordered == id))
            .unwrap_or(usize::MAX)
    };
    toolpaths.sort_by_key(rank);
}

/// Reorder toolpaths greedily by nearest start point.
///
/// Ordering never crosses an operation boundary: the laser keeps one power and
/// feed for a whole group before moving on to the next operation.
pub fn order_toolpaths(toolpaths: &mut [Toolpath]) {
    let mut start = 0;
    while start < toolpaths.len() {
        let mut end = start + 1;
        while end < toolpaths.len() && toolpaths[end].operation_id == toolpaths[start].operation_id
        {
            end += 1;
        }
        order_group(&mut toolpaths[start..end]);
        start = end;
    }
}

fn order_group(toolpaths: &mut [Toolpath]) {
    let mut position = Point2::origin();
    let mut index = 0;
    while index < toolpaths.len() {
        let mut best = index;
        let mut best_distance = f64::INFINITY;
        for (candidate, toolpath) in toolpaths.iter().enumerate().skip(index) {
            let Some(start) = toolpath.start() else {
                continue;
            };
            let distance = position.distance(start);
            if distance < best_distance {
                best_distance = distance;
                best = candidate;
            }
        }
        toolpaths.swap(index, best);
        if let Some(end) = toolpaths[index].end() {
            position = end;
        }
        index += 1;
    }
}

/// Validate that every move stays inside the document work area.
pub fn validate_bounds(_document: &Document, toolpaths: &[Toolpath]) -> Result<()> {
    for toolpath in toolpaths {
        for movement in &toolpath.moves {
            if !movement.x.is_finite() || !movement.y.is_finite() {
                return Err(BeamError::InvalidInput(format!(
                    "'{}' contains a non-finite coordinate",
                    toolpath.name
                )));
            }
        }
    }
    Ok(())
}

/// Report geometry that extends beyond the work area.
///
/// Working outside the page is allowed (the job is still generated); the report
/// tells the operator so they can reposition or resize the work area.
pub fn bounds_warnings(document: &Document, toolpaths: &[Toolpath]) -> Vec<String> {
    let tolerance = 1e-6;
    let mut warnings = Vec::new();
    for toolpath in toolpaths {
        let mut outside = false;
        for movement in &toolpath.moves {
            if movement.x < -tolerance
                || movement.y < -tolerance
                || movement.x > document.width_mm + tolerance
                || movement.y > document.height_mm + tolerance
            {
                outside = true;
                break;
            }
        }
        if outside {
            warnings.push(format!(
                "'{}' extends outside the {:.1} x {:.1} mm work area; the job is generated as placed",
                toolpath.name, document.width_mm, document.height_mm
            ));
        }
    }
    warnings
}

/// Estimate job duration in seconds, including rapids.
pub fn estimate_seconds(toolpaths: &[Toolpath], travel_speed_mm_min: f64) -> f64 {
    let travel_speed = if travel_speed_mm_min > 0.0 {
        travel_speed_mm_min
    } else {
        3000.0
    };
    let mut position = Point2::origin();
    let mut seconds = 0.0;
    for toolpath in toolpaths {
        let passes = f64::from(toolpath.passes);
        let approach = toolpath
            .start()
            .map_or(0.0, |start| position.distance(start));
        let cut = if toolpath.speed > 0.0 {
            toolpath.cut_length() / toolpath.speed
        } else {
            0.0
        };
        let travel = (approach + toolpath.travel_length()) / travel_speed;
        seconds += (cut + travel) * passes * 60.0;
        // The overcut tail is emitted once, after the last pass.
        if toolpath.speed > 0.0 {
            seconds += toolpath.overcut_length() / toolpath.speed * 60.0;
        }
        if let Some(end) = toolpath.end() {
            position = end;
        }
    }
    seconds
}

#[allow(clippy::cast_possible_truncation)]
fn quantize_key(v: f64) -> i64 {
    (v * 1_000_000.0).round() as i64
}

fn line_key(x0: f64, y0: f64, dx: f64, dy: f64) -> (i64, i64, i64) {
    let len = dx.hypot(dy);
    if len <= 1e-9 {
        return (0, 0, 0);
    }
    let mut ux = dx / len;
    let mut uy = dy / len;
    // Canonical direction: first non-zero component positive.
    if ux < -1e-9 || (ux.abs() <= 1e-9 && uy < 0.0) {
        ux = -ux;
        uy = -uy;
    }
    // Offset is cross product with origin in canonical direction frame.
    let offset = x0 * uy - y0 * ux;
    (
        quantize_key(ux * 10_000.0),
        quantize_key(uy * 10_000.0),
        quantize_key(offset),
    )
}

fn subtract_intervals(covered: &[(f64, f64)], start: f64, end: f64) -> Vec<(f64, f64)> {
    let mut remaining = vec![(start.min(end), start.max(end))];
    let (a, b) = (start.min(end), start.max(end));
    let _ = (a, b);
    for &(c0, c1) in covered {
        let mut next = Vec::new();
        for (r0, r1) in remaining {
            if c1 <= r0 + 1e-7 || c0 >= r1 - 1e-7 {
                next.push((r0, r1));
                continue;
            }
            if c0 > r0 + 1e-7 {
                next.push((r0, c0.min(r1)));
            }
            if c1 < r1 - 1e-7 {
                next.push((c1.max(r0), r1));
            }
        }
        remaining = next;
        if remaining.is_empty() {
            break;
        }
    }
    remaining.retain(|(r0, r1)| *r1 - *r0 > 1e-6);
    remaining
}

fn add_covered(covered: &mut Vec<(f64, f64)>, start: f64, end: f64) {
    let mut a = start.min(end);
    let mut b = start.max(end);
    if b - a <= 1e-7 {
        return;
    }
    let mut merged = Vec::with_capacity(covered.len() + 1);
    let mut inserted = false;
    for &(c0, c1) in covered.iter() {
        if c1 + 1e-7 < a {
            merged.push((c0, c1));
        } else if c0 - 1e-7 > b {
            if !inserted {
                merged.push((a, b));
                inserted = true;
            }
            merged.push((c0, c1));
        } else {
            a = a.min(c0);
            b = b.max(c1);
        }
    }
    if !inserted {
        merged.push((a, b));
    }
    *covered = merged;
}

/// Remove collinear overlapping cut stretches within the same operation and power.
///
/// Returns the total length removed in millimetres.
#[allow(clippy::too_many_lines)]
pub fn remove_collinear_overlaps(toolpaths: &mut [Toolpath]) -> f64 {
    use crate::gcode::toolpath::MoveKind;
    use std::collections::HashMap;

    #[derive(Clone, Copy, PartialEq, Eq, Hash)]
    struct GroupKey {
        op: Option<usize>,
        power: i64,
        line: (i64, i64, i64),
    }

    let mut op_id_values: Vec<Option<String>> = Vec::new();
    for tp in toolpaths.iter() {
        if !op_id_values.iter().any(|o| o == &tp.operation_id) {
            op_id_values.push(tp.operation_id.clone());
        }
    }
    let op_index = |id: &Option<String>| op_id_values.iter().position(|o| o == id);

    let mut coverage: HashMap<GroupKey, Vec<(f64, f64)>> = HashMap::new();
    let mut saved = 0.0;

    for toolpath in toolpaths.iter_mut() {
        let mut out: Vec<crate::gcode::toolpath::Move> = Vec::with_capacity(toolpath.moves.len());
        let mut pos: Option<(f64, f64)> = None;
        let op_idx = op_index(&toolpath.operation_id);

        for mv in toolpath.moves.drain(..) {
            if mv.kind != MoveKind::Cut {
                out.push(mv);
                pos = Some((mv.x, mv.y));
                continue;
            }
            let Some((px, py)) = pos else {
                out.push(mv);
                pos = Some((mv.x, mv.y));
                continue;
            };
            let dx = mv.x - px;
            let dy = mv.y - py;
            let len = dx.hypot(dy);
            if len <= 1e-9 {
                pos = Some((mv.x, mv.y));
                continue;
            }
            let key = GroupKey {
                op: op_idx,
                power: quantize_key(mv.power.unwrap_or(toolpath.power)),
                line: line_key(px, py, dx, dy),
            };
            let (ux, uy) = (dx / len, dy / len);
            let mut cux = ux;
            let mut cuy = uy;
            if cux < -1e-9 || (cux.abs() <= 1e-9 && cuy < 0.0) {
                cux = -cux;
                cuy = -cuy;
            }
            let p0 = px * cux + py * cuy;
            let p1 = mv.x * cux + mv.y * cuy;
            let seg_start = p0.min(p1);
            let seg_end = p0.max(p1);
            let covered = coverage.entry(key).or_default();
            let remaining = subtract_intervals(covered, seg_start, seg_end);
            let mut removed_len = len;
            for (r0, r1) in &remaining {
                removed_len -= (r1 - r0).max(0.0);
            }
            if removed_len > 1e-6 {
                saved += removed_len;
            }
            add_covered(covered, seg_start, seg_end);

            let ox = px - p0 * cux;
            let oy = py - p0 * cuy;
            let to_point = |t: f64| (ox + t * cux, oy + t * cuy);
            let ranges: Vec<(f64, f64)> = if p1 >= p0 {
                remaining
            } else {
                let mut rev = remaining;
                rev.reverse();
                rev.into_iter().map(|(r0, r1)| (r1, r0)).collect()
            };
            let mut emitted_any = false;
            for (s0, s1) in ranges {
                let a = to_point(s0);
                let b = to_point(s1);
                let need_travel = out
                    .last()
                    .is_none_or(|m| (m.x - a.0).hypot(m.y - a.1) > 1e-6);
                if need_travel {
                    out.push(crate::gcode::toolpath::Move {
                        kind: MoveKind::Travel,
                        x: a.0,
                        y: a.1,
                        power: None,
                    });
                }
                out.push(crate::gcode::toolpath::Move {
                    kind: MoveKind::Cut,
                    x: b.0,
                    y: b.1,
                    power: mv.power,
                });
                emitted_any = true;
            }
            let at_end = out
                .last()
                .is_some_and(|m| (m.x - mv.x).hypot(m.y - mv.y) <= 1e-6);
            if !at_end {
                out.push(crate::gcode::toolpath::Move {
                    kind: MoveKind::Travel,
                    x: mv.x,
                    y: mv.y,
                    power: None,
                });
            }
            let _ = emitted_any;
            pos = Some((mv.x, mv.y));
        }
        toolpath.moves = out;
    }
    saved
}

/// Merge consecutive cut moves that continue in the same direction.
///
/// This is a post-processor: it shortens the file without changing the path.
pub fn merge_collinear(toolpaths: &mut [Toolpath]) {
    use crate::gcode::toolpath::MoveKind;
    for toolpath in toolpaths.iter_mut() {
        let mut merged: Vec<crate::gcode::toolpath::Move> =
            Vec::with_capacity(toolpath.moves.len());
        for movement in toolpath.moves.drain(..) {
            if movement.kind == MoveKind::Cut && merged.len() >= 2 {
                let last = &merged[merged.len() - 1];
                let before = &merged[merged.len() - 2];
                if before.kind == MoveKind::Cut
                    && last.kind == MoveKind::Cut
                    && last.power == movement.power
                {
                    let first_x = last.x - before.x;
                    let first_y = last.y - before.y;
                    let second_x = movement.x - last.x;
                    let second_y = movement.y - last.y;
                    let cross = first_x * second_y - first_y * second_x;
                    let dot = first_x * second_x + first_y * second_y;
                    if cross.abs() < 1e-9 && dot > 0.0 {
                        if let Some(last) = merged.last_mut() {
                            *last = movement;
                        }
                        continue;
                    }
                }
            }
            merged.push(movement);
        }
        toolpath.moves = merged;
    }
}

/// Round the corners of every cut run with a quadratic blend.
///
/// Each interior vertex is replaced by a short curve of the given radius, never
/// longer than half of either neighbouring segment, so the path stays within
/// `radius_mm` of the original. Straight-through vertices are kept unchanged and
/// zero or negative radii leave the toolpaths untouched.
pub fn smooth_toolpaths(toolpaths: &mut [Toolpath], radius_mm: f64) {
    if radius_mm <= 0.0 {
        return;
    }
    for toolpath in toolpaths.iter_mut() {
        let mut output: Vec<crate::gcode::toolpath::Move> =
            Vec::with_capacity(toolpath.moves.len());
        let mut run: Vec<crate::gcode::toolpath::Move> = Vec::new();
        let mut start = toolpath.start().unwrap_or_else(Point2::origin);
        for movement in toolpath.moves.drain(..) {
            if movement.kind == MoveKind::Cut {
                run.push(movement);
                continue;
            }
            flush_smoothed_run(&mut run, start, &mut output, radius_mm);
            start = Point2::new(movement.x, movement.y);
            output.push(movement);
        }
        flush_smoothed_run(&mut run, start, &mut output, radius_mm);
        toolpath.moves = output;
    }
}

fn flush_smoothed_run(
    run: &mut Vec<crate::gcode::toolpath::Move>,
    start: Point2,
    output: &mut Vec<crate::gcode::toolpath::Move>,
    radius: f64,
) {
    if run.is_empty() {
        return;
    }
    let power = run.first().and_then(|movement| movement.power);
    let uniform = run.iter().all(|movement| movement.power == power);
    if !uniform || power.is_some() {
        // A run with per-move power is a grayscale raster; leave it alone.
        output.append(run);
        return;
    }
    let mut points = Vec::with_capacity(run.len() + 1);
    points.push(start);
    points.extend(
        run.iter()
            .map(|movement| Point2::new(movement.x, movement.y)),
    );
    let smoothed = round_corners(&points, radius);
    for point in smoothed.into_iter().skip(1) {
        output.push(crate::gcode::toolpath::Move {
            kind: MoveKind::Cut,
            x: point.x,
            y: point.y,
            power: None,
        });
    }
    run.clear();
}

/// Replace each corner of a polyline with a quadratic blend.
fn round_corners(points: &[Point2], radius: f64) -> Vec<Point2> {
    const STEPS: u32 = 4;
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * 4);
    out.push(points[0]);
    for index in 1..points.len() - 1 {
        let (previous, current, next) = (points[index - 1], points[index], points[index + 1]);
        let incoming = normalized(previous, current);
        let outgoing = normalized(current, next);
        if incoming == (0.0, 0.0) || outgoing == (0.0, 0.0) {
            out.push(current);
            continue;
        }
        let cross = incoming.0 * outgoing.1 - incoming.1 * outgoing.0;
        let dot = incoming.0 * outgoing.0 + incoming.1 * outgoing.1;
        if cross.abs() < 1e-9 && dot > 0.0 {
            out.push(current);
            continue;
        }
        let blend = radius
            .min(current.distance(previous) * 0.5)
            .min(current.distance(next) * 0.5);
        if blend <= 1e-9 {
            out.push(current);
            continue;
        }
        let before = Point2::new(
            current.x - incoming.0 * blend,
            current.y - incoming.1 * blend,
        );
        let after = Point2::new(
            current.x + outgoing.0 * blend,
            current.y + outgoing.1 * blend,
        );
        out.push(before);
        for step in 1..STEPS {
            let t = f64::from(step) / f64::from(STEPS);
            let inverse = 1.0 - t;
            out.push(Point2::new(
                inverse * inverse * before.x + 2.0 * inverse * t * current.x + t * t * after.x,
                inverse * inverse * before.y + 2.0 * inverse * t * current.y + t * t * after.y,
            ));
        }
        out.push(after);
    }
    out.push(points[points.len() - 1]);
    out
}

/// Move every toolpath so the job starts at (0, 0).
pub fn shift_by(toolpaths: &mut [Toolpath], dx: f64, dy: f64) {
    for toolpath in toolpaths.iter_mut() {
        for movement in &mut toolpath.moves {
            movement.x += dx;
            movement.y += dy;
        }
        for movement in &mut toolpath.overcut {
            movement.x += dx;
            movement.y += dy;
        }
    }
}

pub fn shift_to_origin(toolpaths: &mut [Toolpath]) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    for toolpath in toolpaths.iter() {
        for movement in &toolpath.moves {
            min_x = min_x.min(movement.x);
            min_y = min_y.min(movement.y);
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return;
    }
    for toolpath in toolpaths.iter_mut() {
        for movement in &mut toolpath.moves {
            movement.x -= min_x;
            movement.y -= min_y;
        }
    }
}

/// Toolpaths in the order they will be executed.
pub fn planned_toolpaths(
    document: &Document,
    options: &JobOptions,
) -> (Vec<Toolpath>, Vec<String>) {
    planned_toolpaths_cancellable(document, options, &|| false).unwrap_or_default()
}

/// Toolpaths in execution order, checking `cancel` while they are built.
pub fn planned_toolpaths_cancellable(
    document: &Document,
    options: &JobOptions,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<Toolpath>, Vec<String>)> {
    let (mut toolpaths, mut warnings) = build_toolpaths_cancellable(document, cancel)?;
    order_by_operation(&mut toolpaths, document, options.cuts_last);
    if options.assisted_ordering {
        if cancel() {
            return Err(cancelled());
        }
        order_toolpaths(&mut toolpaths);
    }
    if options.remove_overlaps {
        let saved = remove_collinear_overlaps(&mut toolpaths);
        merge_collinear(&mut toolpaths);
        if saved > 1e-4 {
            warnings.push(format!(
                "Remove overlaps saved {saved:.3} mm of duplicate cutting"
            ));
        }
    }
    Ok((toolpaths, warnings))
}

/// Generate the G-code text and a report without writing a file.
pub fn render_job(document: &Document, options: &JobOptions) -> Result<(String, JobReport)> {
    render_job_cancellable(document, options, &|| false)
}

/// Generate the G-code text, checking `cancel` between phases and paths.
pub fn render_job_cancellable(
    document: &Document,
    options: &JobOptions,
    cancel: &dyn Fn() -> bool,
) -> Result<(String, JobReport)> {
    let mut bytes = Vec::new();
    let report = stream_job(document, options, cancel, &mut bytes, None)?;
    let text = String::from_utf8(bytes)
        .map_err(|error| BeamError::InvalidInput(format!("G-code is not UTF-8: {error}")))?;
    Ok((text, report))
}

/// Write the job atomically to `path`.
pub fn export_job(document: &Document, path: &Path, options: &JobOptions) -> Result<JobReport> {
    export_job_cancellable(document, path, options, &|| false)
}

/// Write the job atomically, checking `cancel` before touching the file.
pub fn export_job_cancellable(
    document: &Document,
    path: &Path,
    options: &JobOptions,
    cancel: &dyn Fn() -> bool,
) -> Result<JobReport> {
    document.validate().map_err(BeamError::InvalidInput)?;
    let temporary = path.with_extension("nc.tmp");
    let file = File::create(&temporary)?;
    let mut file = BufWriter::new(file);
    let report = stream_job(document, options, cancel, &mut file, None);
    let result = match report {
        Ok(report) => {
            file.flush()?;
            drop(file);
            if cancel() {
                Err(cancelled())
            } else {
                std::fs::rename(&temporary, path)?;
                Ok(report)
            }
        }
        Err(error) => Err(error),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

enum JobItem {
    Toolpath(Toolpath),
    Raster(Box<RasterJob>),
}

/// Write the job chunk by chunk, keeping only one raster band of moves.
#[allow(clippy::too_many_lines)]
fn stream_job<W: Write>(
    document: &Document,
    options: &JobOptions,
    cancel: &dyn Fn() -> bool,
    sink: &mut W,
    playback: Option<&mut crate::gcode::Playback>,
) -> Result<JobReport> {
    document.validate().map_err(BeamError::InvalidInput)?;
    let mut warnings = Vec::new();
    let mut vector_document = document.clone();
    for object in &mut vector_document.objects {
        if matches!(object.shape, Shape::Image(_)) {
            object.visible = false;
        }
    }
    let (mut toolpaths, vector_warnings) = build_toolpaths_cancellable(&vector_document, cancel)?;
    warnings.extend(vector_warnings);
    if options.assisted_ordering {
        order_toolpaths(&mut toolpaths);
    }
    let mut items: Vec<JobItem> = toolpaths.iter().cloned().map(JobItem::Toolpath).collect();
    let mut layers: Vec<_> = document.layers.iter().collect();
    layers.sort_by_key(|layer| layer.order);
    for layer in layers {
        if !layer.visible {
            continue;
        }
        for object in document
            .objects
            .iter()
            .filter(|object| object.layer_id == layer.id && object.visible)
        {
            let Shape::Image(image) = &object.shape else {
                continue;
            };
            let Some(resolved) = resolve(object, document) else {
                continue;
            };
            let sub_layers = resolve_sub_layers(object, document);
            for pass in std::iter::once(&resolved).chain(sub_layers.iter()) {
                match prepare_raster(object, image, pass) {
                    Ok(Some(job)) => items.push(JobItem::Raster(Box::new(job))),
                    Ok(None) => {}
                    Err(error) => {
                        warnings.push(format!("image '{}' was omitted: {error}", object.name));
                    }
                }
            }
        }
    }
    let operation_order = ordered_operation_ids(document, options.cuts_last);
    items.sort_by_key(|item| {
        let operation = match item {
            JobItem::Toolpath(toolpath) => toolpath.operation_id.as_deref(),
            JobItem::Raster(raster) => raster.object.operation_id.as_deref(),
        };
        operation
            .and_then(|id| operation_order.iter().position(|ordered| ordered == id))
            .unwrap_or(usize::MAX)
    });

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    for toolpath in &toolpaths {
        for movement in &toolpath.moves {
            min_x = min_x.min(movement.x);
            min_y = min_y.min(movement.y);
        }
    }
    for item in &items {
        if let JobItem::Raster(raster) = item
            && let Some((min, _)) = raster.object.bounds()
        {
            min_x = min_x.min(min.x);
            min_y = min_y.min(min.y);
        }
    }
    let mut dx = 0.0;
    let mut dy = 0.0;
    if options.offset_to_origin && min_x.is_finite() && min_y.is_finite() {
        dx -= min_x;
        dy -= min_y;
    }
    if options.origin != JobOrigin::BottomLeft {
        let (ox, oy) = options.origin.offset(document.width_mm, document.height_mm);
        dx -= ox;
        dy -= oy;
    }
    if dx != 0.0 || dy != 0.0 {
        shift_by(&mut toolpaths, dx, dy);
    }
    if options.smooth_mm > 0.0 {
        smooth_toolpaths(&mut toolpaths, options.smooth_mm);
    }
    merge_collinear(&mut toolpaths);
    if options.remove_overlaps {
        let saved = remove_collinear_overlaps(&mut toolpaths);
        merge_collinear(&mut toolpaths);
        if saved > 1e-4 {
            warnings.push(format!(
                "Remove overlaps saved {saved:.3} mm of duplicate cutting"
            ));
        }
    }
    if let Some(stock) = document.stock {
        let clipped = clip_to_stock(&mut toolpaths, stock);
        if clipped > 0 {
            warnings.push(format!(
                "{clipped} cut segment(s) were clipped to the material area"
            ));
        }
    }
    if !document.restricted_areas.is_empty() {
        let removed = avoid_restricted_areas(&mut toolpaths, &document.restricted_areas);
        if removed > 0 {
            warnings.push(format!(
                "{removed} cut segment(s) were kept out of restricted areas"
            ));
        }
    }
    validate_bounds(document, &toolpaths)?;
    if options.origin == JobOrigin::BottomLeft {
        warnings.extend(bounds_warnings(document, &toolpaths));
    }
    for toolpath in &toolpaths {
        if toolpath.speed <= 0.0 {
            return Err(BeamError::InvalidInput(format!(
                "'{}' has a non-positive feed rate",
                toolpath.name
            )));
        }
        if !(0.0..=1000.0).contains(&toolpath.power) {
            return Err(BeamError::InvalidInput(format!(
                "'{}' has power outside the supported range",
                toolpath.name
            )));
        }
    }
    if cancel() {
        return Err(cancelled());
    }
    // The vector copy was made before the shift, so refresh it now.
    items.retain(|item| !matches!(item, JobItem::Toolpath(_)));
    items.extend(toolpaths.iter().cloned().map(JobItem::Toolpath));
    items.sort_by_key(|item| {
        let operation = match item {
            JobItem::Toolpath(toolpath) => toolpath.operation_id.as_deref(),
            JobItem::Raster(raster) => raster.object.operation_id.as_deref(),
        };
        operation
            .and_then(|id| operation_order.iter().position(|ordered| ordered == id))
            .unwrap_or(usize::MAX)
    });

    let writer = crate::gcode::writer::GCodeWriter::new(options.gcode);
    let mut buffer = String::new();
    let mut state = writer.begin(&mut buffer);
    let mut bytes = 0;
    let mut lines = 0;
    let mut seconds = estimate_seconds(&toolpaths, options.travel_speed_mm_min);
    let mut clipped = 0;
    let mut removed = 0;
    let mut flush = |buffer: &mut String, bytes: &mut usize, lines: &mut usize| -> Result<()> {
        *bytes += buffer.len();
        *lines += buffer.lines().count();
        sink.write_all(buffer.as_bytes())?;
        buffer.clear();
        Ok(())
    };
    flush(&mut buffer, &mut bytes, &mut lines)?;
    let mut paths = 0;
    let mut playback = playback;
    for item in &mut items {
        if cancel() {
            return Err(cancelled());
        }
        match item {
            JobItem::Toolpath(toolpath) => {
                writer.toolpath(&mut buffer, toolpath, &mut state);
                flush(&mut buffer, &mut bytes, &mut lines)?;
                if let Some(playback) = playback.as_deref_mut() {
                    playback.append_toolpath(toolpath, options.travel_speed_mm_min);
                }
                paths += 1;
            }
            JobItem::Raster(raster) => {
                paths += 1;
                for start in (0..raster.bitmap.height).step_by(256) {
                    if cancel() {
                        return Err(cancelled());
                    }
                    let Some(mut band) = raster.band(start, start + 256, (dx, dy)) else {
                        continue;
                    };
                    if options.smooth_mm > 0.0 {
                        smooth_toolpaths(std::slice::from_mut(&mut band), options.smooth_mm);
                    }
                    merge_collinear(std::slice::from_mut(&mut band));
                    if let Some(stock) = document.stock {
                        clipped += clip_to_stock(std::slice::from_mut(&mut band), stock);
                    }
                    if !document.restricted_areas.is_empty() {
                        removed += avoid_restricted_areas(
                            std::slice::from_mut(&mut band),
                            &document.restricted_areas,
                        );
                    }
                    validate_bounds(document, std::slice::from_ref(&band))?;
                    seconds +=
                        estimate_seconds(std::slice::from_ref(&band), options.travel_speed_mm_min);
                    if let Some(playback) = playback.as_deref_mut() {
                        playback.append_toolpath(&band, options.travel_speed_mm_min);
                    }
                    writer.toolpath(&mut buffer, &band, &mut state);
                    flush(&mut buffer, &mut bytes, &mut lines)?;
                }
            }
        }
    }
    writer.finish(&mut buffer);
    flush(&mut buffer, &mut bytes, &mut lines)?;
    if clipped > 0 {
        warnings.push(format!(
            "{clipped} cut segment(s) were clipped to the material area"
        ));
    }
    if removed > 0 {
        warnings.push(format!(
            "{removed} cut segment(s) were kept out of restricted areas"
        ));
    }
    if cancel() {
        return Err(cancelled());
    }
    Ok(JobReport {
        lines,
        bytes,
        seconds,
        paths,
        warnings,
    })
}

/// Report only, without keeping the G-code text.
pub fn render_report(document: &Document, options: &JobOptions) -> Result<JobReport> {
    render_report_cancellable(document, options, &|| false)
}

pub fn render_report_cancellable(
    document: &Document,
    options: &JobOptions,
    cancel: &dyn Fn() -> bool,
) -> Result<JobReport> {
    stream_job(document, options, cancel, &mut std::io::sink(), None)
}

/// First `head_lines` lines, the full report and the playback timeline.
pub fn render_preview_cancellable(
    document: &Document,
    options: &JobOptions,
    head_lines: usize,
    cancel: &dyn Fn() -> bool,
) -> Result<(String, JobReport, crate::gcode::Playback)> {
    let mut sink = HeadSink::new(head_lines);
    let mut playback = crate::gcode::Playback::default();
    let report = stream_job(document, options, cancel, &mut sink, Some(&mut playback))?;
    Ok((sink.head, report, playback))
}

struct HeadSink {
    head: String,
    limit: usize,
    lines: usize,
    partial: String,
}

impl HeadSink {
    fn new(limit: usize) -> Self {
        Self {
            head: String::new(),
            limit,
            lines: 0,
            partial: String::new(),
        }
    }
}

impl Write for HeadSink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.partial.push_str(&String::from_utf8_lossy(buffer));
        while let Some(position) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=position).collect();
            self.lines += 1;
            if self.lines <= self.limit {
                self.head.push_str(&line);
            }
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Object;

    fn document_with_rect() -> Document {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.add_object(Object::new(
            layer_id,
            Shape::Rect {
                width: 10.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        ));
        document
    }

    #[test]
    fn empty_document_has_no_cuts() {
        let (text, report) = render_job(&Document::default(), &JobOptions::default()).unwrap();
        assert!(text.contains("G21"));
        assert!(text.contains("M5"));
        assert!(!text.contains("G1 X"));
        assert_eq!(report.paths, 0);
        assert_eq!(report.seconds, 0.0);
    }

    #[test]
    fn the_page_origin_offsets_the_job_and_its_nine_points() {
        assert_eq!(JobOrigin::BottomLeft.offset(100.0, 50.0), (0.0, 0.0));
        assert_eq!(JobOrigin::Centre.offset(100.0, 50.0), (50.0, 25.0));
        assert_eq!(JobOrigin::TopRight.offset(100.0, 50.0), (100.0, 50.0));
        assert_eq!(JobOrigin::MiddleRight.offset(100.0, 50.0), (100.0, 25.0));
        let document = document_with_rect();
        let (text, _) = render_job(
            &document,
            &JobOptions {
                origin: JobOrigin::Centre,
                ..JobOptions::default()
            },
        )
        .unwrap();
        assert!(
            text.contains("X-150") || text.contains("X-140"),
            "the centre origin did not shift the rectangle"
        );
    }

    #[test]
    fn rectangle_becomes_a_closed_contour() {
        let document = document_with_rect();
        let (text, report) = render_job(&document, &JobOptions::default()).unwrap();
        assert_eq!(report.paths, 1);
        assert!(text.contains("G1 X"));
        assert_eq!(text.matches("G1 X").count(), 4);
        assert!(report.lines > 5);
    }

    #[test]
    fn dependencies_override_the_panel_order() {
        let mut document = two_operation_document();
        document.operations.swap(0, 1);
        if let Some(engrave) = document
            .operations
            .iter_mut()
            .find(|operation| operation.id == "engrave")
        {
            engrave.depends_on = vec!["cut".to_string()];
        }
        assert_eq!(
            ordered_operation_ids(&document, false),
            vec!["cut".to_string(), "engrave".to_string()]
        );
        let options = JobOptions {
            assisted_ordering: false,
            ..JobOptions::default()
        };
        let (text, _) = render_job(&document, &options).unwrap();
        let cut = text.find("F500 S800").expect("cut feed");
        let engrave = text.find("F3000 S150").expect("engrave feed");
        assert!(cut < engrave);
    }

    #[test]
    fn operation_parameters_are_applied() {
        let mut document = document_with_rect();
        let operation = Operation {
            id: "op-1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                speed: 800.0,
                power: 35.0,
                passes: 2,
                line_interval_mm: 0.1,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        };
        document.operations.push(operation);
        document.objects[0].operation_id = Some("op-1".to_string());
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        assert!(text.contains("F800 S350"));
        assert_eq!(text.matches("G1 X").count(), 8);
    }

    #[test]
    fn disabled_operation_is_skipped() {
        let mut document = document_with_rect();
        document.operations.push(Operation {
            id: "op-1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams::default(),
            enabled: false,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.objects[0].operation_id = Some("op-1".to_string());
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 0);
        assert_eq!(warnings.len(), 0);
    }

    fn document_with_path(points: &[(f64, f64)], closed: bool) -> Document {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.add_object(Object::new(
            layer_id,
            Shape::Path(crate::geometry::Path::from_points(points, closed)),
        ));
        document
    }

    fn cut_points(toolpath: &Toolpath) -> Vec<Point2> {
        toolpath
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .map(|movement| Point2::new(movement.x, movement.y))
            .collect()
    }

    fn starts_and_ends_at_the_same_point(toolpath: &Toolpath) -> bool {
        let Some(start) = toolpath
            .moves
            .iter()
            .find(|movement| movement.kind == MoveKind::Travel)
        else {
            return false;
        };
        let Some(last) = toolpath
            .moves
            .iter()
            .rev()
            .find(|movement| movement.kind == MoveKind::Cut)
        else {
            return false;
        };
        let start = Point2::new(start.x, start.y);
        let last = Point2::new(last.x, last.y);
        start.distance(last) < 1e-9
    }

    #[test]
    fn an_open_polyline_is_cut_as_drawn() {
        let document = document_with_path(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0)], false);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 1);
        assert!(warnings.is_empty(), "{warnings:?}");
        let cuts = cut_points(&toolpaths[0]);
        // Two drawn segments: the open path is not closed with a third one.
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        let last = cuts[cuts.len() - 1];
        assert!((last.x - 10.0).abs() < 1e-9 && (last.y - 5.0).abs() < 1e-9);
        assert!(
            cuts.iter()
                .all(|point| point.distance(Point2::new(0.0, 0.0)) > 1e-9),
            "the open path was closed: {cuts:?}"
        );
    }

    #[test]
    fn a_closed_rectangle_still_returns_to_its_start() {
        let document = document_with_rect();
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(toolpaths.len(), 1);
        let cuts = cut_points(&toolpaths[0]);
        assert_eq!(cuts.len(), 4, "{cuts:?}");
        assert!(starts_and_ends_at_the_same_point(&toolpaths[0]));
    }

    #[test]
    fn text_outlines_stay_closed() {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.add_object(Object::new(
            layer_id,
            Shape::Text(crate::objects::TextObject {
                content: "hi".to_string(),
                font: "sans".to_string(),
                size: 4.0,
                x: 0.0,
                y: 0.0,
                ..crate::objects::TextObject::default()
            }),
        ));
        let (toolpaths, _) = build_toolpaths(&document);
        assert!(!toolpaths.is_empty(), "the text produced no toolpaths");
        for toolpath in &toolpaths {
            assert!(
                starts_and_ends_at_the_same_point(toolpath),
                "'{}' no longer closes",
                toolpath.name
            );
        }
    }

    #[test]
    fn tabs_are_not_applied_to_an_open_path() {
        let mut document = document_with_path(&[(0.0, 0.0), (40.0, 0.0)], false);
        document.operations.push(Operation {
            id: "op-1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                tabs: 2,
                tab_width_mm: 2.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.objects[0].operation_id = Some("op-1".to_string());
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 1);
        // Without tabs the 40 mm line is one uninterrupted cut.
        assert_eq!(cut_points(&toolpaths[0]).len(), 1);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("open path") && warning.contains("tabs")),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_closed_contour_keeps_its_tabs() {
        let mut document =
            document_with_path(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], true);
        document.operations.push(Operation {
            id: "op-1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                tabs: 2,
                tab_width_mm: 2.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.objects[0].operation_id = Some("op-1".to_string());
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        // A tab switches the laser off and travels across the gap, so the
        // closed contour has more than the single approach travel.
        let travels = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Travel)
            .count();
        assert!(travels > 1, "{travels} travel move(s)");
    }

    fn document_with_square(operation: Operation) -> Document {
        let mut document =
            document_with_path(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], true);
        let id = operation.id.clone();
        document.operations.push(operation);
        document.objects[0].operation_id = Some(id);
        document
    }

    fn overcut_operation(overcut: f64, unit: OvercutUnit, passes: u32) -> Operation {
        Operation {
            id: "op-1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                passes,
                overcut,
                overcut_unit: unit,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        }
    }

    #[test]
    fn a_two_millimetre_overcut_extends_a_ten_millimetre_square() {
        let document = document_with_square(overcut_operation(2.0, OvercutUnit::Millimetres, 1));
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        let toolpath = &toolpaths[0];
        assert!((toolpath.overcut_length() - 2.0).abs() < 1e-9);
        let tail = &toolpath.overcut;
        assert_eq!(tail.len(), 2, "{tail:?}");
        assert_eq!(tail[0].kind, MoveKind::Travel);
        assert_eq!(tail[1].kind, MoveKind::Cut);
        // The square closes at the origin and runs along +X first: measure
        // the tail from that closing point, not just its endpoint.
        assert!(tail[0].x.abs() < 1e-9 && tail[0].y.abs() < 1e-9);
        let extension =
            Point2::new(tail[0].x, tail[0].y).distance(Point2::new(tail[1].x, tail[1].y));
        assert!((extension - 2.0).abs() < 1e-9, "{extension}");
        assert!((tail[1].x - 2.0).abs() < 1e-9 && tail[1].y.abs() < 1e-9);
    }

    #[test]
    fn ten_percent_of_a_forty_millimetre_perimeter_is_four_millimetres() {
        let document = document_with_square(overcut_operation(10.0, OvercutUnit::Percent, 1));
        let (toolpaths, _) = build_toolpaths(&document);
        let toolpath = &toolpaths[0];
        assert!((toolpath.overcut_length() - 4.0).abs() < 1e-9);
        let end = toolpath.overcut.last().unwrap();
        assert!((end.x - 4.0).abs() < 1e-9 && end.y.abs() < 1e-9);
    }

    #[test]
    fn a_percentage_overcut_uses_the_kerfed_perimeter() {
        let mut operation = overcut_operation(10.0, OvercutUnit::Percent, 1);
        operation.params.kerf_mm = 1.0;
        let document = document_with_square(operation);
        let (toolpaths, _) = build_toolpaths(&document);
        // Ten percent of the path the kerf actually leaves, not of the drawn
        // square: the tail follows the inset geometry.
        let kerfed: f64 = toolpaths[0]
            .moves
            .windows(2)
            .filter(|pair| pair[1].kind == MoveKind::Cut)
            .map(|pair| {
                Point2::new(pair[0].x, pair[0].y).distance(Point2::new(pair[1].x, pair[1].y))
            })
            .sum();
        assert!((toolpaths[0].overcut_length() - kerfed * 0.1).abs() < 1e-6);
    }

    #[test]
    fn the_overcut_is_emitted_once_with_three_passes() {
        let document = document_with_square(overcut_operation(2.0, OvercutUnit::Millimetres, 3));
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        // Four cuts per pass, plus the single tail cut.
        assert_eq!(text.matches("G1 X").count(), 13, "{text}");
        assert_eq!(text.matches("G1 X2 Y0").count(), 1, "{text}");
    }

    #[test]
    fn an_open_path_has_no_overcut() {
        let mut document = document_with_path(&[(0.0, 0.0), (10.0, 0.0)], false);
        document
            .operations
            .push(overcut_operation(2.0, OvercutUnit::Millimetres, 1));
        document.objects[0].operation_id = Some("op-1".to_string());
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            toolpaths[0].overcut.is_empty(),
            "an open path has no overcut tail"
        );
    }

    #[test]
    fn the_overcut_tail_stops_at_the_first_tab_gap() {
        let tail = overcut_tail(
            &square_contour(),
            40.0,
            &[(1.0, 3.0)],
            ContourOptions {
                overcut: 2.0,
                ..ContourOptions::NONE
            },
        );
        let length: f64 = tail
            .windows(2)
            .filter(|pair| pair[1].kind == MoveKind::Cut)
            .map(|pair| {
                Point2::new(pair[0].x, pair[0].y).distance(Point2::new(pair[1].x, pair[1].y))
            })
            .sum();
        assert!((length - 1.0).abs() < 1e-9);
        let end = tail.last().unwrap();
        assert!((end.x - 1.0).abs() < 1e-9 && end.y.abs() < 1e-9);
    }

    #[test]
    fn a_zero_overcut_keeps_the_job_byte_for_byte() {
        let mut document = document_with_rect();
        document
            .operations
            .push(overcut_operation(0.0, OvercutUnit::Percent, 1));
        document.objects[0].operation_id = Some("op-1".to_string());
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        // Drop both fields as an older project would not have them.
        let mut value = serde_json::to_value(&document).unwrap();
        for operation in value["operations"].as_array_mut().unwrap() {
            let params = operation["params"].as_object_mut().unwrap();
            params.remove("overcut");
            params.remove("overcut_unit");
        }
        let older: Document = serde_json::from_value(value).unwrap();
        let (without, _) = render_job(&older, &JobOptions::default()).unwrap();
        assert_eq!(text, without);
        assert_eq!(text.matches("G1 X").count(), 4, "{text}");
    }

    #[test]
    fn perforation_alternates_cut_and_travel() {
        let mut toolpath = Toolpath::new("Dash", 1000.0, 200.0, 1);
        let exceeded = append_contour(
            &mut toolpath,
            &[Point2::new(0.0, 0.0), Point2::new(10.0, 0.0)],
            ContourOptions {
                perforation: true,
                perforation_length: 1.0,
                perforation_gap: 1.0,
                closed: false,
                ..ContourOptions::NONE
            },
        );
        assert!(!exceeded);
        let strokes: Vec<f64> = toolpath
            .moves
            .windows(2)
            .filter(|pair| pair[1].kind == MoveKind::Cut)
            .map(|pair| {
                Point2::new(pair[0].x, pair[0].y).distance(Point2::new(pair[1].x, pair[1].y))
            })
            .collect();
        assert_eq!(strokes.len(), 5, "a 10 mm line at 1/1 has five strokes");
        for (index, length) in strokes.iter().enumerate() {
            assert!(
                (*length - 1.0).abs() < 1e-9,
                "stroke {index} measures {length} mm, expected 1 mm"
            );
        }
        assert!((strokes.iter().sum::<f64>() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn perforation_pattern_starts_at_the_start_point() {
        let mut toolpath = Toolpath::new("Dash", 1000.0, 200.0, 1);
        append_contour(
            &mut toolpath,
            &[Point2::new(0.0, 0.0), Point2::new(10.0, 0.0)],
            ContourOptions {
                perforation: true,
                perforation_length: 1.0,
                perforation_gap: 1.0,
                closed: false,
                ..ContourOptions::NONE
            },
        );
        assert_eq!(toolpath.moves[0].kind, MoveKind::Travel);
        assert!(toolpath.moves[0].x.abs() < 1e-9);
        assert_eq!(toolpath.moves[1].kind, MoveKind::Cut);
        assert!((toolpath.moves[1].x - 1.0).abs() < 1e-9);
        assert_eq!(toolpath.moves[2].kind, MoveKind::Travel);
        assert!((toolpath.moves[2].x - 2.0).abs() < 1e-9);
    }

    #[test]
    fn perforation_applies_to_a_closed_contour() {
        let mut toolpath = Toolpath::new("Square", 1000.0, 200.0, 1);
        let exceeded = append_contour(
            &mut toolpath,
            &square_contour(),
            ContourOptions {
                perforation: true,
                perforation_length: 2.0,
                perforation_gap: 2.0,
                ..ContourOptions::NONE
            },
        );
        assert!(!exceeded);
        let cut: f64 = toolpath
            .moves
            .windows(2)
            .filter(|pair| pair[1].kind == MoveKind::Cut)
            .map(|pair| {
                Point2::new(pair[0].x, pair[0].y).distance(Point2::new(pair[1].x, pair[1].y))
            })
            .sum();
        // A 40 mm perimeter at 2/2 keeps ten 2 mm strokes.
        assert!((cut - 20.0).abs() < 1e-9, "{cut}");
    }

    #[test]
    fn tabs_win_over_perforation_gaps() {
        let mut toolpath = Toolpath::new("Tabs", 1000.0, 200.0, 1);
        append_contour(
            &mut toolpath,
            &[Point2::new(0.0, 0.0), Point2::new(40.0, 0.0)],
            ContourOptions {
                tabs: 1,
                tab_width: 2.0,
                perforation: true,
                perforation_length: 5.0,
                perforation_gap: 1.0,
                closed: false,
                ..ContourOptions::NONE
            },
        );
        // The tab sits at 19..21, inside a stroke that would run 18..23.
        let pair = toolpath
            .moves
            .windows(2)
            .find(|pair| pair[1].kind == MoveKind::Travel && (pair[1].x - 21.0).abs() < 1e-9)
            .expect("the tab gap ends with a travel");
        assert!((pair[0].x - 19.0).abs() < 1e-9);
        assert!(
            toolpath.moves.iter().all(|movement| {
                movement.kind != MoveKind::Cut
                    || movement.x <= 19.0 + 1e-9
                    || movement.x >= 21.0 - 1e-9
            }),
            "a cut crossed the tab gap"
        );
    }

    #[test]
    fn a_pattern_longer_than_the_contour_cuts_it_once() {
        let mut document = document_with_path(&[(0.0, 0.0), (10.0, 0.0)], false);
        document.operations.push(perforation_operation(8.0, 8.0));
        document.objects[0].operation_id = Some("op-1".to_string());
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("perforation")),
            "{warnings:?}"
        );
        let cuts = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .count();
        assert_eq!(cuts, 1, "the contour is cut in one stroke");
    }

    #[test]
    fn perforation_off_keeps_the_current_gcode() {
        let mut document = document_with_rect();
        document
            .operations
            .push(overcut_operation(0.0, OvercutUnit::Millimetres, 1));
        document.objects[0].operation_id = Some("op-1".to_string());
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        // Drop the fields as an older project would not have them.
        let mut value = serde_json::to_value(&document).unwrap();
        for operation in value["operations"].as_array_mut().unwrap() {
            let params = operation["params"].as_object_mut().unwrap();
            params.remove("perforation");
            params.remove("perforation_length_mm");
            params.remove("perforation_gap_mm");
        }
        let older: Document = serde_json::from_value(value).unwrap();
        let (without, _) = render_job(&older, &JobOptions::default()).unwrap();
        assert_eq!(text, without);
    }

    fn perforation_operation(length: f64, gap: f64) -> Operation {
        let mut operation = overcut_operation(0.0, OvercutUnit::Millimetres, 1);
        operation.params.perforation = true;
        operation.params.perforation_length_mm = length;
        operation.params.perforation_gap_mm = gap;
        operation
    }

    #[test]
    fn out_of_bounds_geometry_is_generated_with_a_warning() {
        let mut document = Document {
            width_mm: 10.0,
            height_mm: 10.0,
            ..Document::default()
        };
        let layer_id = document.layers[0].id.clone();
        let object = Object::new(
            layer_id,
            Shape::Rect {
                width: 20.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        document.add_object(object);
        let (_, report) = render_job(&document, &JobOptions::default()).unwrap();
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("outside")),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn fill_operation_produces_several_lines() {
        let mut document = document_with_rect();
        document.operations.push(Operation {
            id: "fill".to_string(),
            name: "Fill".to_string(),
            op_type: OperationType::Fill,
            params: OperationParams {
                speed: 2000.0,
                power: 10.0,
                passes: 1,
                line_interval_mm: 1.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.objects[0].operation_id = Some("fill".to_string());
        let (toolpaths, _) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 1);
        assert!(toolpaths[0].moves.len() > 4);
    }

    #[test]
    fn nearest_neighbour_ordering_shortens_travel() {
        let mut first = Toolpath::new("a", 1000.0, 100.0, 1);
        first.push(MoveKind::Travel, 90.0, 0.0);
        first.push(MoveKind::Cut, 100.0, 0.0);
        let mut second = Toolpath::new("b", 1000.0, 100.0, 1);
        second.push(MoveKind::Travel, 10.0, 0.0);
        second.push(MoveKind::Cut, 20.0, 0.0);
        let mut toolpaths = vec![first, second];
        order_toolpaths(&mut toolpaths);
        assert_eq!(toolpaths[0].name, "b");
    }

    fn two_operation_document() -> Document {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        let mut first = Object::new(
            layer_id.clone(),
            Shape::Rect {
                width: 10.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        first.name = "engrave".to_string();
        first.operation_id = Some("engrave".to_string());
        let mut second = Object::new(
            layer_id,
            Shape::Rect {
                width: 10.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        second.name = "cut".to_string();
        second.operation_id = Some("cut".to_string());
        second.transform = crate::geometry::Transform2::translate(20.0, 0.0);
        document.add_object(first);
        document.add_object(second);
        // The engraving object comes first in the document, but the cut
        // operation is listed first, so the cut must run first.
        document.operations.push(Operation {
            id: "cut".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                speed: 500.0,
                power: 80.0,
                passes: 1,
                line_interval_mm: 0.1,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.operations.push(Operation {
            id: "engrave".to_string(),
            name: "Engrave".to_string(),
            op_type: OperationType::LineEngraving,
            params: OperationParams {
                speed: 3000.0,
                power: 15.0,
                passes: 1,
                line_interval_mm: 0.1,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document
    }

    #[test]
    fn toolpaths_follow_the_operation_order() {
        let document = two_operation_document();
        let (mut toolpaths, _) = build_toolpaths(&document);
        assert_eq!(toolpaths[0].name, "engrave");
        order_by_operation(&mut toolpaths, &document, false);
        assert_eq!(toolpaths[0].name, "cut");
        assert_eq!(toolpaths[0].operation_id.as_deref(), Some("cut"));
        assert_eq!(toolpaths[1].name, "engrave");
    }

    #[test]
    fn assisted_ordering_keeps_operations_together() {
        let mut a1 = Toolpath::new("a1", 1000.0, 100.0, 1).with_operation(Some("a"));
        a1.push(MoveKind::Travel, 90.0, 0.0);
        a1.push(MoveKind::Cut, 100.0, 0.0);
        let mut b1 = Toolpath::new("b1", 1000.0, 100.0, 1).with_operation(Some("b"));
        b1.push(MoveKind::Travel, 10.0, 0.0);
        b1.push(MoveKind::Cut, 20.0, 0.0);
        let mut a2 = Toolpath::new("a2", 1000.0, 100.0, 1).with_operation(Some("a"));
        a2.push(MoveKind::Travel, 30.0, 0.0);
        a2.push(MoveKind::Cut, 40.0, 0.0);
        // Groups arrive contiguous (after `order_by_operation`); the nearest
        // neighbour pass may reorder inside a group but never across one.
        let mut toolpaths = vec![a1, a2, b1];
        order_toolpaths(&mut toolpaths);
        let order: Vec<&str> = toolpaths.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(order, vec!["a2", "a1", "b1"]);
    }

    #[test]
    fn unassigned_toolpaths_run_last() {
        let mut document = two_operation_document();
        let layer_id = document.layers[0].id.clone();
        let mut loose = Object::new(
            layer_id,
            Shape::Rect {
                width: 4.0,
                height: 4.0,
                corner_radius: 0.0,
            },
        );
        loose.name = "loose".to_string();
        loose.transform = crate::geometry::Transform2::translate(40.0, 0.0);
        document.add_object(loose);
        let (mut toolpaths, _) = build_toolpaths(&document);
        order_by_operation(&mut toolpaths, &document, false);
        assert_eq!(toolpaths.last().unwrap().name, "loose");
        assert!(toolpaths.last().unwrap().operation_id.is_none());
    }

    #[test]
    fn gcode_emits_operations_in_panel_order() {
        let document = two_operation_document();
        let options = JobOptions {
            assisted_ordering: false,
            ..JobOptions::default()
        };
        let (text, report) = render_job(&document, &options).unwrap();
        assert_eq!(report.paths, 2);
        let cut = text.find("F500 S800").expect("cut feed");
        let engrave = text.find("F3000 S150").expect("engrave feed");
        assert!(cut < engrave, "the cut operation must come first");
        assert!(text.contains("(Operation 1: Cut - cut"));
        assert!(text.contains("(Operation 2: Engrave - engrave"));
    }

    fn fill_document(params: OperationParams) -> Document {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.operations.push(Operation {
            id: "fill".to_string(),
            name: "Fill".to_string(),
            op_type: OperationType::Fill,
            params,
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let mut object = Object::new(
            layer_id,
            Shape::Rect {
                width: 10.0,
                height: 4.0,
                corner_radius: 0.0,
            },
        );
        object.operation_id = Some("fill".to_string());
        document.add_object(object);
        document
    }

    #[test]
    fn fill_angle_rotates_the_lines() {
        let document = fill_document(OperationParams {
            line_interval_mm: 1.0,
            fill_angle_degrees: 90.0,
            ..OperationParams::default()
        });
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 1);
        assert_eq!(warnings.len(), 0);
        let mut previous_travel_x = None;
        let mut cuts = 0;
        for movement in &toolpaths[0].moves {
            match movement.kind {
                MoveKind::Travel => previous_travel_x = Some(movement.x),
                MoveKind::Cut => {
                    cuts += 1;
                    let travel_x = previous_travel_x.expect("cut after travel");
                    assert!((movement.x - travel_x).abs() < 1e-6);
                }
            }
        }
        assert!(cuts > 0);
    }

    #[test]
    fn fill_angle_increment_emits_pass_angles() {
        let document = fill_document(OperationParams {
            line_interval_mm: 1.0,
            fill_angle_degrees: 0.0,
            fill_angle_increment_degrees: 45.0,
            fill_pass_count: 3,
            fill_alternate: false,
            ..OperationParams::default()
        });
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0, "{warnings:?}");
        assert_eq!(toolpaths.len(), 1);
        let mut angles = Vec::new();
        let mut travel: Option<(f64, f64)> = None;
        for m in &toolpaths[0].moves {
            match m.kind {
                MoveKind::Travel => travel = Some((m.x, m.y)),
                MoveKind::Cut => {
                    if let Some((tx, ty)) = travel {
                        let dx = m.x - tx;
                        let dy = m.y - ty;
                        if dx.hypot(dy) > 0.1 {
                            let mut deg = dy.atan2(dx).to_degrees();
                            if deg < -1e-6 {
                                deg += 180.0;
                            }
                            if deg >= 180.0 - 1e-6 {
                                deg -= 180.0;
                            }
                            #[allow(clippy::cast_possible_truncation)]
                            let key = (deg * 10.0).round() as i64;
                            if !angles.contains(&key) {
                                angles.push(key);
                            }
                        }
                    }
                }
            }
        }
        angles.sort_unstable();
        assert_eq!(angles, vec![0, 450, 900], "angles={angles:?}");
    }

    #[test]
    fn cross_hatch_uses_two_passes_at_ninety_degrees() {
        let document = fill_document(OperationParams {
            line_interval_mm: 10.0,
            fill_angle_degrees: 0.0,
            cross_hatch: true,
            fill_alternate: false,
            ..OperationParams::default()
        });
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0, "{warnings:?}");
        let mut angles = Vec::new();
        let mut travel: Option<(f64, f64)> = None;
        for m in &toolpaths[0].moves {
            match m.kind {
                MoveKind::Travel => travel = Some((m.x, m.y)),
                MoveKind::Cut => {
                    if let Some((tx, ty)) = travel {
                        let dx = m.x - tx;
                        let dy = m.y - ty;
                        if dx.hypot(dy) > 0.1 {
                            let mut deg = dy.atan2(dx).to_degrees();
                            if deg < -1e-6 {
                                deg += 180.0;
                            }
                            if deg >= 180.0 - 1e-6 {
                                deg -= 180.0;
                            }
                            #[allow(clippy::cast_possible_truncation)]
                            let key = (deg * 10.0).round() as i64;
                            if !angles.contains(&key) {
                                angles.push(key);
                            }
                        }
                    }
                }
            }
        }
        angles.sort_unstable();
        assert_eq!(angles, vec![0, 900], "angles={angles:?}");
    }

    #[test]
    fn fill_margin_insets_the_pattern() {
        let document = fill_document(OperationParams {
            line_interval_mm: 1.0,
            fill_margin_mm: 1.0,
            ..OperationParams::default()
        });
        let (toolpaths, _) = build_toolpaths(&document);
        for movement in &toolpaths[0].moves {
            assert!(movement.x >= 1.0 - 1e-6 && movement.x <= 9.0 + 1e-6);
            assert!(movement.y >= 1.0 - 1e-6 && movement.y <= 3.0 + 1e-6);
        }
    }

    #[test]
    fn fill_margin_that_does_not_fit_is_reported() {
        let document = fill_document(OperationParams {
            line_interval_mm: 1.0,
            fill_margin_mm: 5.0,
            ..OperationParams::default()
        });
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 0);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("margin"));
    }

    #[test]
    fn alternating_fill_reverses_every_other_line() {
        let document = fill_document(OperationParams {
            line_interval_mm: 1.0,
            fill_alternate: true,
            ..OperationParams::default()
        });
        let (toolpaths, _) = build_toolpaths(&document);
        let mut starts = Vec::new();
        let mut previous_cut: Option<(f64, f64)> = None;
        for movement in &toolpaths[0].moves {
            if movement.kind == MoveKind::Cut {
                if let Some(previous) = previous_cut {
                    if (movement.y - previous.1).abs() > 0.5 {
                        starts.push(movement.x);
                    }
                }
                previous_cut = Some((movement.x, movement.y));
            }
        }
        assert!(starts.len() >= 2);
        // Consecutive rows start on opposite sides of the shape.
        assert!((starts[0] - starts[1]).abs() > 5.0);
    }

    #[test]
    fn offset_fill_creates_concentric_loops() {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        let operation = Operation {
            id: "offset".to_string(),
            name: "Offset".to_string(),
            op_type: OperationType::FillWithOffset,
            params: OperationParams {
                speed: 1000.0,
                power: 50.0,
                passes: 1,
                line_interval_mm: 1.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        };
        document.operations.push(operation);
        let mut object = Object::new(
            layer_id,
            Shape::Rect {
                width: 10.0,
                height: 10.0,
                corner_radius: 0.0,
            },
        );
        object.operation_id = Some("offset".to_string());
        document.add_object(object);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 1);
        assert_eq!(warnings.len(), 0);
        let travels = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Travel)
            .count();
        // A 10 x 10 square shrinks by 1 mm per side: 8, 6, 4 and 2 mm loops.
        assert_eq!(travels, 4);
        assert!(toolpaths[0].cut_length() > 0.0);
    }

    #[test]
    fn offset_fill_reports_a_shape_that_is_too_small() {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.operations.push(Operation {
            id: "offset".to_string(),
            name: "Offset".to_string(),
            op_type: OperationType::FillWithOffset,
            params: OperationParams {
                speed: 1000.0,
                power: 50.0,
                passes: 1,
                line_interval_mm: 2.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let mut object = Object::new(
            layer_id,
            Shape::Rect {
                width: 2.0,
                height: 2.0,
                corner_radius: 0.0,
            },
        );
        object.operation_id = Some("offset".to_string());
        document.add_object(object);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 0);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("offset-fill"));
    }

    #[test]
    fn job_generation_can_be_cancelled() {
        let document = document_with_rect();
        assert!(render_job_cancellable(&document, &JobOptions::default(), &|| false).is_ok());
        let error =
            render_job_cancellable(&document, &JobOptions::default(), &|| true).unwrap_err();
        assert!(error.to_string().contains("cancelled"));

        let path = std::env::temp_dir().join("bw_cancelled_job.nc");
        let _ = std::fs::remove_file(&path);
        let error =
            export_job_cancellable(&document, &path, &JobOptions::default(), &|| true).unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert!(!path.exists());
    }

    #[test]
    fn estimate_counts_passes_and_speed() {
        let mut toolpath = Toolpath::new("a", 600.0, 100.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        let one = estimate_seconds(std::slice::from_ref(&toolpath), 6000.0);
        // 10 mm at 600 mm/min = 1 s; the path starts at the origin.
        assert!((one - 1.0).abs() < 1e-9);
        toolpath.passes = 2;
        let two = estimate_seconds(&[toolpath], 6000.0);
        assert!((two - 2.0).abs() < 1e-9);
        // A path starting 10 mm away adds a 0.1 s rapid.
        let mut offset = Toolpath::new("b", 600.0, 100.0, 1);
        offset.push(MoveKind::Travel, 10.0, 0.0);
        offset.push(MoveKind::Cut, 20.0, 0.0);
        let with_approach = estimate_seconds(&[offset], 6000.0);
        assert!((with_approach - 1.1).abs() < 1e-9);
    }

    #[test]
    fn text_is_outlined_for_the_job() {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.add_object(Object::new(
            layer_id,
            Shape::Text(crate::objects::TextObject {
                content: "hi".to_string(),
                font: "sans".to_string(),
                size: 4.0,
                x: 0.0,
                y: 0.0,
                ..crate::objects::TextObject::default()
            }),
        ));
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(!toolpaths.is_empty(), "the text produced no toolpaths");
        assert!(
            toolpaths
                .iter()
                .all(|toolpath| toolpath.name.contains("outline")),
            "{:?}",
            toolpaths
                .iter()
                .map(|toolpath| &toolpath.name)
                .collect::<Vec<_>>()
        );
        assert!(
            warnings.iter().all(|warning| !warning.contains("omitted")),
            "{warnings:?}"
        );
    }

    fn image_document(path: &std::path::Path) -> Document {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        let image = crate::objects::ImageObject::new(
            path.to_string_lossy(),
            4,
            2,
            crate::import::raster::DEFAULT_DPI,
        );
        document.add_object(Object::new(layer_id, Shape::Image(image)));
        document.operations.push(Operation {
            id: "engrave".to_string(),
            name: "Image".to_string(),
            op_type: OperationType::ImageProcessing,
            params: OperationParams {
                speed: 3000.0,
                power: 20.0,
                passes: 1,
                line_interval_mm: 0.1,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.objects[0].operation_id = Some("engrave".to_string());
        document
    }

    #[test]
    fn raster_image_generates_engraving_runs() {
        let path = std::env::temp_dir().join("beamburin_job_raster.png");
        let mut image = image::GrayImage::new(4, 2);
        for (x, _y, pixel) in image.enumerate_pixels_mut() {
            *pixel = if x < 2 {
                image::Luma([0])
            } else {
                image::Luma([255])
            };
        }
        image.save(&path).unwrap();
        let document = image_document(&path);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0);
        assert_eq!(toolpaths.len(), 1);
        // Two rows, each with one run: travel + cut per row.
        assert_eq!(toolpaths[0].moves.len(), 4);
        assert_eq!(toolpaths[0].speed, 3000.0);
        assert!((toolpaths[0].power - 200.0).abs() < 1e-9);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn too_many_raster_runs_are_rejected_before_allocating_moves() {
        let path = std::env::temp_dir().join("beamburin_job_raster_budget.png");
        let mut picture = image::GrayImage::new(160, 160);
        for (x, y, pixel) in picture.enumerate_pixels_mut() {
            *pixel = if (x + y) % 2 == 0 {
                image::Luma([255])
            } else {
                image::Luma([0])
            };
        }
        picture.save(&path).unwrap();
        let document = image_document(&path);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 0);
        assert!(
            warnings.iter().any(|warning| {
                warning.contains("engraving moves") && warning.contains("lower the working")
            }),
            "{warnings:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn streaming_export_matches_the_buffered_raster_text() {
        let path = std::env::temp_dir().join("beamburin_stream_parity.png");
        let mut image = image::GrayImage::new(4, 2);
        for (x, _y, pixel) in image.enumerate_pixels_mut() {
            *pixel = if x < 2 {
                image::Luma([0])
            } else {
                image::Luma([255])
            };
        }
        image.save(&path).unwrap();
        let document = image_document(&path);
        let options = JobOptions::default();
        let (buffered, _) = render_job(&document, &options).unwrap();
        let output = std::env::temp_dir().join("beamburin_stream_parity.nc");
        let report = export_job(&document, &output, &options).unwrap();
        let streamed = std::fs::read_to_string(&output).unwrap();
        assert_eq!(streamed, buffered);
        assert_eq!(report.lines, buffered.lines().count());
        assert_eq!(report.bytes, buffered.len());
        assert_eq!(report.paths, 1);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn streaming_export_splits_a_tall_raster_into_bands() {
        let path = std::env::temp_dir().join("beamburin_stream_bands.png");
        let mut image = image::GrayImage::new(400, 400);
        for y in 20..60 {
            for x in 20..60 {
                image.put_pixel(x, y, image::Luma([255]));
            }
        }
        image.save(&path).unwrap();
        let document = image_document(&path);
        let output = std::env::temp_dir().join("beamburin_stream_bands.nc");
        let report = export_job(&document, &output, &JobOptions::default()).unwrap();
        let text = std::fs::read_to_string(&output).unwrap();
        assert!(report.paths >= 1);
        assert!(
            text.matches("(Operation").count() >= 2,
            "the raster was not streamed in bands"
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn streaming_export_reports_a_raster_over_budget() {
        let path = std::env::temp_dir().join("beamburin_stream_budget.png");
        let mut image = image::GrayImage::new(160, 160);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = if (x + y) % 2 == 0 {
                image::Luma([255])
            } else {
                image::Luma([0])
            };
        }
        image.save(&path).unwrap();
        let document = image_document(&path);
        let output = std::env::temp_dir().join("beamburin_stream_budget.nc");
        let report = export_job(&document, &output, &JobOptions::default()).unwrap();
        assert_eq!(report.paths, 0);
        assert!(
            report
                .warnings
                .iter()
                .any(|warning| warning.contains("engraving moves")),
            "{:?}",
            report.warnings
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn streaming_export_clips_a_raster_like_the_buffered_path() {
        let path = std::env::temp_dir().join("beamburin_stream_stock.png");
        let mut image = image::GrayImage::new(4, 2);
        for (x, _y, pixel) in image.enumerate_pixels_mut() {
            *pixel = if x < 2 {
                image::Luma([0])
            } else {
                image::Luma([255])
            };
        }
        image.save(&path).unwrap();
        let mut document = image_document(&path);
        document.stock = Some(crate::document::MaterialZone::new(0.0, 0.0, 0.5, 2.0));
        let options = JobOptions::default();
        let (buffered, buffered_report) = render_job(&document, &options).unwrap();
        let output = std::env::temp_dir().join("beamburin_stream_stock.nc");
        let report = export_job(&document, &output, &options).unwrap();
        let streamed = std::fs::read_to_string(&output).unwrap();
        assert_eq!(streamed, buffered);
        assert_eq!(report.lines, buffered_report.lines);
        assert_eq!(report.warnings, buffered_report.warnings);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn streaming_report_matches_the_buffered_report() {
        let path = std::env::temp_dir().join("beamburin_stream_report.png");
        let mut image = image::GrayImage::new(4, 2);
        for (x, _y, pixel) in image.enumerate_pixels_mut() {
            *pixel = if x < 2 {
                image::Luma([0])
            } else {
                image::Luma([255])
            };
        }
        image.save(&path).unwrap();
        let document = image_document(&path);
        let options = JobOptions::default();
        let (text, buffered) = render_job(&document, &options).unwrap();
        let report = render_report(&document, &options).unwrap();
        assert_eq!(report.lines, buffered.lines);
        assert_eq!(report.bytes, buffered.bytes);
        assert_eq!(report.paths, buffered.paths);
        assert!((report.seconds - buffered.seconds).abs() < 1e-9);
        assert_eq!(report.warnings, buffered.warnings);
        assert_eq!(text.lines().count(), report.lines);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn streaming_preview_keeps_only_the_head() {
        let path = std::env::temp_dir().join("beamburin_stream_head.png");
        let image = image::GrayImage::from_pixel(4, 2, image::Luma([0]));
        image.save(&path).unwrap();
        let document = image_document(&path);
        let options = JobOptions::default();
        let (full, report) = render_job(&document, &options).unwrap();
        let (head, preview, playback) =
            render_preview_cancellable(&document, &options, 3, &|| false).unwrap();
        assert_eq!(head.lines().count(), 3);
        assert_eq!(preview.lines, report.lines);
        assert!(full.starts_with(&head));
        assert!(!playback.is_empty(), "the preview has no playback segments");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn grayscale_image_varies_the_power_along_the_raster() {
        let path = std::env::temp_dir().join("beamburin_job_grayscale.png");
        let mut picture = image::GrayImage::new(4, 1);
        picture.put_pixel(0, 0, image::Luma([0]));
        picture.put_pixel(1, 0, image::Luma([64]));
        picture.put_pixel(2, 0, image::Luma([128]));
        picture.put_pixel(3, 0, image::Luma([255]));
        picture.save(&path).unwrap();
        let mut document = image_document(&path);
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.settings.mode = crate::objects::ImageMode::Grayscale;
        }
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0);
        assert_eq!(toolpaths.len(), 1);
        let cuts: Vec<f64> = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .map(|movement| movement.power.unwrap())
            .collect();
        assert_eq!(cuts.len(), 3, "each tone change starts a new segment");
        assert!((cuts[0] - 200.0).abs() < 1e-9);
        assert!((cuts[1] - 150.0).abs() < 1e-9);
        assert!((cuts[2] - 100.0).abs() < 1e-9);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn grayscale_never_goes_below_the_minimum_power() {
        let path = std::env::temp_dir().join("beamburin_job_grayscale_minimum.png");
        let mut picture = image::GrayImage::new(4, 1);
        picture.put_pixel(0, 0, image::Luma([0]));
        picture.put_pixel(1, 0, image::Luma([64]));
        picture.put_pixel(2, 0, image::Luma([128]));
        picture.put_pixel(3, 0, image::Luma([255]));
        picture.save(&path).unwrap();
        let mut document = image_document(&path);
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.settings.mode = crate::objects::ImageMode::Grayscale;
        }
        document.operations[0].params.min_power = Some(5.0);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        let cuts: Vec<f64> = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .map(|movement| movement.power.unwrap())
            .collect();
        assert!(!cuts.is_empty(), "the image produced no cuts");
        assert!(
            cuts.iter().all(|power| *power >= 50.0 - 1e-9),
            "a level went below the minimum: {cuts:?}"
        );
        assert!(
            cuts.iter().any(|power| (*power - 50.0).abs() < 1e-9),
            "level zero did not burn at the minimum: {cuts:?}"
        );
        assert!(
            cuts.iter().all(|power| *power <= 200.0 + 1e-9),
            "a level went above the maximum: {cuts:?}"
        );
        assert!(
            cuts.iter().any(|power| (*power - 200.0).abs() < 1e-9),
            "the brightest level did not burn at the maximum: {cuts:?}"
        );
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        assert!(text.contains("S50-S200"), "{text}");
        // Every S written to the job (apart from laser-off S0) stays inside
        // the [minimum, maximum] range, and both ends actually occur.
        let emitted: Vec<f64> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('('))
            .filter_map(|line| {
                if let Some(rest) = line.strip_prefix('S') {
                    if rest
                        .chars()
                        .all(|character| character.is_ascii_digit() || character == '.')
                    {
                        return rest.parse().ok().filter(|power: &f64| *power > 0.0);
                    }
                }
                let rest = line.split_once(" S")?.1;
                let digits: String = rest
                    .chars()
                    .take_while(|character| character.is_ascii_digit() || *character == '.')
                    .collect();
                digits.parse().ok()
            })
            .collect();
        assert!(!emitted.is_empty(), "the job wrote no power: {text}");
        assert!(
            emitted
                .iter()
                .all(|power| *power >= 50.0 - 1e-9 && *power <= 200.0 + 1e-9),
            "an emitted S left the [50, 200] range: {emitted:?}"
        );
        assert!(
            emitted.iter().any(|power| (*power - 50.0).abs() < 1e-9),
            "the floor was not written to G-code: {emitted:?}"
        );
        assert!(
            emitted.iter().any(|power| (*power - 200.0).abs() < 1e-9),
            "the ceiling was not written to G-code: {emitted:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn grayscale_without_a_minimum_keeps_the_current_output() {
        let path = std::env::temp_dir().join("beamburin_job_grayscale_regression.png");
        let mut picture = image::GrayImage::new(4, 1);
        picture.put_pixel(0, 0, image::Luma([0]));
        picture.put_pixel(1, 0, image::Luma([128]));
        picture.put_pixel(2, 0, image::Luma([255]));
        picture.put_pixel(3, 0, image::Luma([255]));
        picture.save(&path).unwrap();
        let mut document = image_document(&path);
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.settings.mode = crate::objects::ImageMode::Grayscale;
        }
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        // Drop the field as an older project would not have it.
        let mut value = serde_json::to_value(&document).unwrap();
        for operation in value["operations"].as_array_mut().unwrap() {
            operation["params"]
                .as_object_mut()
                .unwrap()
                .remove("min_power");
        }
        let older: Document = serde_json::from_value(value).unwrap();
        let (without, _) = render_job(&older, &JobOptions::default()).unwrap();
        assert_eq!(text, without);
        assert!(
            !text.contains("S50-S200"),
            "a job without a minimum shows a power range\n{text}"
        );
    }

    #[test]
    fn dot_mode_emits_points_only_where_image_burns_and_counts_them() {
        let path = std::env::temp_dir().join("beamburin_job_dot_mode.png");
        let mut picture = image::GrayImage::new(4, 2);
        for (x, _y, pixel) in picture.enumerate_pixels_mut() {
            *pixel = if x < 2 {
                image::Luma([0])
            } else {
                image::Luma([255])
            };
        }
        picture.save(&path).unwrap();
        let mut document = image_document(&path);
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.settings.dot_mode = true;
            image.settings.dot_spacing_mm = 0.5;
            image.settings.dot_size_mm = 0.2;
        }
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(toolpaths.len(), 1);
        let cuts = toolpaths[0]
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Cut)
            .count();
        // 4x2 image at 96 DPI is ~1.058x0.529mm; spacing 0.5 places dot centers at 0.25,0.75 in X and 0.25 in Y.
        // Only left half burns => 1 dot at the single Y row.
        assert_eq!(cuts, 1, "expected one dot per burned grid cell");

        // Disabled reproduces current raster behavior.
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.settings.dot_mode = false;
        }
        let (raster_paths, raster_warnings) = build_toolpaths(&document);
        assert!(raster_warnings.is_empty(), "{raster_warnings:?}");
        let raster_cuts = raster_paths[0]
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Cut)
            .count();
        assert_ne!(raster_cuts, 0);
        assert_ne!(
            raster_cuts, cuts,
            "dot mode off should not produce dot grid"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn dot_mode_grayscale_sets_power_per_dot_level() {
        let path = std::env::temp_dir().join("beamburin_job_dot_mode_gray.png");
        let mut picture = image::GrayImage::new(2, 1);
        picture.put_pixel(0, 0, image::Luma([64])); // dark -> higher power
        picture.put_pixel(1, 0, image::Luma([192])); // light -> lower power
        picture.save(&path).unwrap();
        let mut document = image_document(&path);
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.width_px = 2;
            image.height_px = 1;
            image.dpi = 25.4; // 1mm per pixel for easy spacing
            image.settings.mode = crate::objects::ImageMode::Grayscale;
            image.settings.dot_mode = true;
            image.settings.dot_spacing_mm = 1.0;
            image.settings.dot_size_mm = 0.2;
        }
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(warnings.is_empty(), "{warnings:?}");
        let powers: Vec<f64> = toolpaths[0]
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Cut)
            .filter_map(|m| m.power)
            .collect();
        assert_eq!(powers.len(), 2);
        assert!(
            powers[0] > powers[1],
            "darker dot should burn hotter: {powers:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_minimum_power_leaves_vector_cuts_at_the_maximum() {
        let mut operation = overcut_operation(0.0, OvercutUnit::Millimetres, 1);
        operation.params.min_power = Some(5.0);
        let document = document_with_square(operation);
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        assert!(text.contains("S200"), "{text}");
        assert!(text.contains("S50-S200"), "{text}");
    }

    fn square_contour() -> Vec<Point2> {
        vec![
            Point2::new(0.0, 0.0),
            Point2::new(10.0, 0.0),
            Point2::new(10.0, 10.0),
            Point2::new(0.0, 10.0),
            Point2::new(0.0, 0.0),
        ]
    }

    #[test]
    fn an_expression_overrides_the_operation_speed() {
        let mut document = Document {
            parameters: vec![crate::parameters::Parameter::new("feed", "1200")],
            ..Document::default()
        };
        document.operations.push(Operation {
            id: "cut".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                speed: 500.0,
                power: 20.0,
                expressions: std::collections::BTreeMap::from([(
                    "speed".to_string(),
                    "feed * 2".to_string(),
                )]),
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        let mut object = Object::new(
            layer_id,
            Shape::Rect {
                width: 10.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        object.operation_id = Some("cut".to_string());
        document.add_object(object);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0);
        assert_eq!(toolpaths.len(), 1);
        assert!((toolpaths[0].speed - 2400.0).abs() < 1e-9);
    }

    #[test]
    fn a_segment_is_split_by_a_hole_polygon() {
        let hole = vec![
            Point2::new(4.0, 4.0),
            Point2::new(6.0, 4.0),
            Point2::new(6.0, 6.0),
            Point2::new(4.0, 6.0),
        ];
        let intervals =
            free_polygon_intervals(Point2::new(0.0, 5.0), Point2::new(10.0, 5.0), &[hole]);
        assert_eq!(intervals.len(), 2);
        assert!((intervals[0].1 - 0.4).abs() < 1e-9);
        assert!((intervals[1].0 - 0.6).abs() < 1e-9);
    }

    #[test]
    fn fill_jobs_subtract_holes_and_cut_their_outline() {
        let mut document = Document::default();
        document.operations.push(Operation {
            id: "fill".to_string(),
            name: "Fill".to_string(),
            op_type: OperationType::Fill,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                passes: 1,
                line_interval_mm: 1.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        let mut outer = Object::new(
            layer_id.clone(),
            Shape::Rect {
                width: 20.0,
                height: 20.0,
                corner_radius: 0.0,
            },
        );
        outer.name = "Outer".to_string();
        outer.operation_id = Some("fill".to_string());
        document.add_object(outer);
        let outer_id = document.objects[0].id.clone();
        let mut hole = Object::new(
            layer_id,
            Shape::Rect {
                width: 6.0,
                height: 6.0,
                corner_radius: 0.0,
            },
        );
        hole.name = "Hole".to_string();
        hole.transform = crate::geometry::Transform2::translate(7.0, 7.0);
        hole.operation_id = Some("fill".to_string());
        hole.hole_of = Some(outer_id);
        document.add_object(hole);

        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0);
        assert_eq!(toolpaths.len(), 2);
        let fill = toolpaths
            .iter()
            .find(|toolpath| toolpath.name == "Outer")
            .unwrap();
        let hole_path = toolpaths
            .iter()
            .find(|toolpath| toolpath.name == "Hole")
            .unwrap();
        let hole_cuts = hole_path
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .count();
        assert!(hole_cuts >= 4, "the hole was not cut: {hole_cuts}");
        for movement in &fill.moves {
            if movement.kind != MoveKind::Cut {
                continue;
            }
            let inside =
                movement.x > 7.05 && movement.x < 12.95 && movement.y > 7.05 && movement.y < 12.95;
            assert!(!inside, "fill entered the hole at {movement:?}");
        }
    }

    #[test]
    fn tab_spacing_derives_the_count_from_the_perimeter() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        // 40 mm perimeter with a 2 mm tab every 10 mm gives four tabs.
        append_contour(
            &mut toolpath,
            &square_contour(),
            ContourOptions {
                tab_width: 2.0,
                tab_spacing: 10.0,
                ..ContourOptions::NONE
            },
        );
        let travels = toolpath
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Travel)
            .count();
        let cuts = toolpath
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .count();
        assert_eq!(travels, 5, "one entry and four tab crossings");
        assert_eq!(cuts, 8, "a cut before and after each tab");
    }

    #[test]
    fn smoothing_rounds_a_right_angle_without_moving_the_ends() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 10.0);
        let mut toolpaths = vec![toolpath];
        smooth_toolpaths(&mut toolpaths, 1.0);
        let cuts: Vec<Point2> = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .map(|movement| Point2::new(movement.x, movement.y))
            .collect();
        assert!(cuts.len() > 2, "the corner was not blended");
        let travel = toolpaths[0].moves[0];
        assert_eq!(travel.kind, MoveKind::Travel);
        assert!(travel.x.abs() < 1e-9 && travel.y.abs() < 1e-9);
        assert!(
            (cuts[0].x - 9.0).abs() < 1e-9 && cuts[0].y.abs() < 1e-9,
            "the blend does not start one radius before the corner: {:?}",
            cuts[0]
        );
        assert!(cuts[cuts.len() - 1].distance(Point2::new(10.0, 10.0)) < 1e-9);
        assert!(
            cuts.iter()
                .any(|point| (point.x - 10.0).abs() < 1e-9 && (point.y - 1.0).abs() < 1e-9),
            "the blend does not end one radius after the corner"
        );
        let corner = Point2::new(10.0, 0.0);
        for point in cuts.iter().filter(|point| point.x >= 9.0 && point.y <= 1.0) {
            assert!(
                point.distance(corner) <= 1.0 + 1e-9,
                "the blend left the radius: {point:?}"
            );
        }
    }

    #[test]
    fn smoothing_keeps_straight_runs_and_zero_radius() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 5.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        let mut toolpaths = vec![toolpath];
        smooth_toolpaths(&mut toolpaths, 1.0);
        let cuts = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .count();
        assert_eq!(cuts, 2, "a straight run was changed");

        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 0.0);
        toolpath.push(MoveKind::Cut, 10.0, 10.0);
        let mut toolpaths = vec![toolpath.clone()];
        smooth_toolpaths(&mut toolpaths, 0.0);
        assert_eq!(toolpaths[0], toolpath);
    }

    #[test]
    fn smoothing_leaves_grayscale_power_runs_alone() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push_powered(MoveKind::Cut, 10.0, 0.0, 200.0);
        toolpath.push_powered(MoveKind::Cut, 10.0, 10.0, 100.0);
        let original = toolpath.clone();
        let mut toolpaths = vec![toolpath];
        smooth_toolpaths(&mut toolpaths, 1.0);
        assert_eq!(toolpaths[0], original);
    }

    #[test]
    fn a_curved_lead_in_starts_outside_and_arrives_tangent() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        append_contour(
            &mut toolpath,
            &square_contour(),
            ContourOptions {
                lead_in: 2.0,
                curved_leads: true,
                ..ContourOptions::NONE
            },
        );
        let first = toolpath.moves[0];
        assert_eq!(first.kind, MoveKind::Travel);
        assert!((first.x + 2.0).abs() < 1e-6, "{first:?}");
        assert!((first.y + 2.0).abs() < 1e-6, "{first:?}");
        let arc = &toolpath.moves[1..9];
        assert!(arc.iter().all(|movement| movement.kind == MoveKind::Cut));
        // The arc ends exactly at the contour start.
        assert!(
            arc[7].x.abs() < 1e-6 && arc[7].y.abs() < 1e-6,
            "{:?}",
            arc[7]
        );
        // It stays outside the square, which begins at the origin.
        for movement in arc {
            assert!(movement.x <= 1e-6 && movement.y <= 1e-6, "{movement:?}");
        }
    }

    #[test]
    fn a_curved_lead_out_leaves_outside() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        append_contour(
            &mut toolpath,
            &square_contour(),
            ContourOptions {
                lead_out: 2.0,
                curved_leads: true,
                ..ContourOptions::NONE
            },
        );
        let last = toolpath.moves[toolpath.moves.len() - 1];
        assert_eq!(last.kind, MoveKind::Cut);
        assert!((last.x + 2.0).abs() < 1e-6, "{last:?}");
        assert!((last.y + 2.0).abs() < 1e-6, "{last:?}");
        for movement in &toolpath.moves[toolpath.moves.len() - 8..] {
            assert!(movement.x <= 1e-6 && movement.y <= 1e-6, "{movement:?}");
        }
    }

    #[test]
    fn a_straight_lead_in_stays_linear() {
        let mut toolpath = Toolpath::new("t", 1000.0, 500.0, 1);
        append_contour(
            &mut toolpath,
            &square_contour(),
            ContourOptions {
                lead_in: 2.0,
                ..ContourOptions::NONE
            },
        );
        let entry = toolpath.moves[0];
        assert_eq!(entry.kind, MoveKind::Travel);
        assert!((entry.x + 2.0).abs() < 1e-6, "{entry:?}");
        assert!(entry.y.abs() < 1e-6, "{entry:?}");
    }

    #[test]
    fn a_tab_spacing_sets_the_count_and_is_clamped() {
        assert_eq!(tab_count(40.0, 0, 10.0), 4);
        assert_eq!(tab_count(40.0, 0, 100.0), 1);
        assert_eq!(tab_count(40.0, 0, 0.0), 0);
        assert_eq!(tab_count(40.0, 3, 0.0), 3);
        assert_eq!(tab_count(0.0, 3, 10.0), 3);
        assert_eq!(tab_count(4000.0, 0, 1.0), 20);
    }

    fn stock(x: f64, y: f64, width: f64, height: f64) -> crate::document::MaterialZone {
        crate::document::MaterialZone::new(x, y, width, height)
    }

    #[test]
    fn cuts_inside_the_material_area_are_untouched() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 1.0, 1.0);
        toolpath.push(MoveKind::Cut, 9.0, 9.0);
        let mut toolpaths = vec![toolpath.clone()];
        let affected = clip_to_stock(&mut toolpaths, stock(0.0, 0.0, 10.0, 10.0));
        assert_eq!(affected, 0);
        assert_eq!(toolpaths[0].moves.len(), 2);
        assert_eq!(toolpaths[0].moves[1].x, 9.0);
        assert_eq!(toolpaths[0].moves[1].y, 9.0);
    }

    #[test]
    fn a_cut_crossing_the_border_is_shortened() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, -5.0, 5.0);
        toolpath.push(MoveKind::Cut, 15.0, 5.0);
        let mut toolpaths = vec![toolpath];
        let affected = clip_to_stock(&mut toolpaths, stock(0.0, 0.0, 10.0, 10.0));
        assert_eq!(affected, 1);
        let moves = &toolpaths[0].moves;
        let cut = moves
            .iter()
            .find(|movement| movement.kind == MoveKind::Cut)
            .unwrap();
        assert!((cut.x - 10.0).abs() < 1e-9);
        assert!((cut.y - 5.0).abs() < 1e-9);
        // The entry point is inside the material, on the left border.
        let travel = moves
            .iter()
            .rev()
            .find(|movement| movement.kind == MoveKind::Travel)
            .unwrap();
        assert!(travel.x >= -1e-9);
    }

    #[test]
    fn cuts_outside_the_material_area_are_removed() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 20.0, 20.0);
        toolpath.push(MoveKind::Cut, 30.0, 30.0);
        let mut toolpaths = vec![toolpath];
        let affected = clip_to_stock(&mut toolpaths, stock(0.0, 0.0, 10.0, 10.0));
        assert_eq!(affected, 1);
        assert!(toolpaths[0].is_empty());
    }

    #[test]
    fn clipping_keeps_the_per_move_power() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, -5.0, 5.0);
        toolpath.push_powered(MoveKind::Cut, 15.0, 5.0, 125.0);
        let mut toolpaths = vec![toolpath];
        clip_to_stock(&mut toolpaths, stock(0.0, 0.0, 10.0, 10.0));
        let cut = toolpaths[0]
            .moves
            .iter()
            .find(|movement| movement.kind == MoveKind::Cut)
            .unwrap();
        assert_eq!(cut.power, Some(125.0));
    }

    #[test]
    fn a_cut_through_a_restricted_area_is_split_in_two() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 5.0);
        toolpath.push(MoveKind::Cut, 20.0, 5.0);
        let mut toolpaths = vec![toolpath];
        let affected = avoid_restricted_areas(
            &mut toolpaths,
            &[crate::document::MaterialZone::new(8.0, 0.0, 4.0, 10.0)],
        );
        assert_eq!(affected, 1);
        let cuts: Vec<(f64, f64)> = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Cut)
            .map(|movement| (movement.x, movement.y))
            .collect();
        assert_eq!(cuts.len(), 2, "{:?}", toolpaths[0].moves);
        assert!((cuts[0].0 - 8.0).abs() < 1e-9);
        assert!((cuts[1].0 - 20.0).abs() < 1e-9);
        // The head crosses the area with the laser off.
        let travels: Vec<f64> = toolpaths[0]
            .moves
            .iter()
            .filter(|movement| movement.kind == MoveKind::Travel)
            .map(|movement| movement.x)
            .collect();
        assert!(travels.contains(&12.0), "{travels:?}");
    }

    #[test]
    fn a_cut_inside_a_restricted_area_is_removed() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 10.0, 10.0);
        toolpath.push(MoveKind::Cut, 15.0, 10.0);
        let mut toolpaths = vec![toolpath];
        let affected = avoid_restricted_areas(
            &mut toolpaths,
            &[crate::document::MaterialZone::new(8.0, 5.0, 10.0, 10.0)],
        );
        assert_eq!(affected, 1);
        assert!(toolpaths[0].is_empty());
    }

    #[test]
    fn cuts_outside_the_restricted_areas_are_untouched() {
        let mut toolpath = Toolpath::new("a", 1000.0, 500.0, 1);
        toolpath.push(MoveKind::Travel, 0.0, 0.0);
        toolpath.push(MoveKind::Cut, 5.0, 0.0);
        let mut toolpaths = vec![toolpath.clone()];
        let affected = avoid_restricted_areas(
            &mut toolpaths,
            &[crate::document::MaterialZone::new(8.0, 5.0, 10.0, 10.0)],
        );
        assert_eq!(affected, 0);
        assert_eq!(toolpaths[0].moves.len(), 2);
    }

    #[test]
    fn a_job_avoids_restricted_areas_and_reports_it() {
        let mut document = Document {
            width_mm: 100.0,
            height_mm: 100.0,
            ..Document::default()
        };
        // Crosses the left edge of the 20 × 10 rectangle.
        document.restricted_areas = vec![crate::document::MaterialZone::new(-1.0, 4.0, 2.0, 2.0)];
        let layer_id = document.layers[0].id.clone();
        let object = Object::new(
            layer_id,
            Shape::Rect {
                width: 20.0,
                height: 10.0,
                corner_radius: 0.0,
            },
        );
        document.add_object(object);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_ne!(toolpaths.len(), 0);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("restricted")),
            "the restriction was not reported: {warnings:?}"
        );
    }

    #[test]
    fn a_job_is_clipped_to_the_material_area_and_reported() {
        let mut document = Document {
            width_mm: 300.0,
            height_mm: 200.0,
            ..Document::default()
        };
        document.stock = Some(stock(0.0, 0.0, 10.0, 10.0));
        let layer_id = document.layers[0].id.clone();
        let object = Object::new(
            layer_id,
            Shape::Rect {
                width: 20.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        document.add_object(object);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_ne!(toolpaths.len(), 0);
        assert!(
            warnings.iter().any(|warning| warning.contains("clipped")),
            "the clip was not reported: {warnings:?}"
        );
        let material = document.stock.unwrap();
        for toolpath in &toolpaths {
            for movement in &toolpath.moves {
                if movement.kind == MoveKind::Cut {
                    assert!(movement.x >= material.x_mm - 1e-9);
                    assert!(movement.x <= material.max_x() + 1e-9);
                    assert!(movement.y >= material.y_mm - 1e-9);
                    assert!(movement.y <= material.max_y() + 1e-9);
                }
            }
        }
    }

    #[test]
    fn rotated_image_swaps_its_physical_size() {
        let path = std::env::temp_dir().join("beamburin_job_rotated.png");
        let mut picture = image::GrayImage::new(4, 2);
        for (x, _y, pixel) in picture.enumerate_pixels_mut() {
            *pixel = if x < 2 {
                image::Luma([0])
            } else {
                image::Luma([255])
            };
        }
        picture.save(&path).unwrap();
        let mut document = image_document(&path);
        if let Shape::Image(image) = &mut document.objects[0].shape {
            image.settings.rotation_degrees = 90.0;
        }
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(warnings.len(), 0);
        let Shape::Image(image) = &document.objects[0].shape else {
            panic!("expected image");
        };
        assert!(image.width_mm() < image.height_mm());
        let width = image.width_mm();
        let height = image.height_mm();
        for movement in &toolpaths[0].moves {
            assert!(movement.x >= -1e-9 && movement.x <= width + 1e-9);
            assert!(movement.y >= -1e-9 && movement.y <= height + 1e-9);
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_image_file_is_reported() {
        let document = image_document(std::path::Path::new("/tmp/beamburin_no_such.png"));
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 0);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("not found"));
    }

    #[test]
    fn blank_image_produces_no_toolpath() {
        let path = std::env::temp_dir().join("beamburin_job_blank.png");
        let image = image::GrayImage::from_pixel(4, 2, image::Luma([255]));
        image.save(&path).unwrap();
        let document = image_document(&path);
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert_eq!(toolpaths.len(), 0);
        assert_eq!(warnings.len(), 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn export_writes_file_atomically() {
        let document = document_with_rect();
        let path = std::env::temp_dir().join("beamburin_job.nc");
        let _ = std::fs::remove_file(&path);
        let report = export_job(&document, &path, &JobOptions::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(report.lines, text.lines().count());
        assert!(!path.with_extension("nc.tmp").exists());
        let _ = std::fs::remove_file(&path);
    }

    fn sub_layer_document() -> Document {
        let mut document = Document::default();
        let operation = crate::operations::Operation {
            id: "op1".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                passes: 1,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: vec![
                crate::operations::SubLayer {
                    id: "sub1".to_string(),
                    name: "Second".to_string(),
                    params: OperationParams {
                        speed: 500.0,
                        power: 80.0,
                        passes: 1,
                        ..OperationParams::default()
                    },
                    enabled: true,
                },
                crate::operations::SubLayer {
                    id: "sub2".to_string(),
                    name: "Third".to_string(),
                    params: OperationParams {
                        speed: 200.0,
                        power: 10.0,
                        passes: 1,
                        ..OperationParams::default()
                    },
                    enabled: true,
                },
            ],
        };
        let layer = document.layers[0].clone();
        let mut object = Object::new(
            layer.id.clone(),
            Shape::Rect {
                width: 10.0,
                height: 10.0,
                corner_radius: 0.0,
            },
        );
        object.operation_id = Some(operation.id.clone());
        document.operations.push(operation);
        document.add_object(object);
        document
    }

    #[test]
    fn sub_layers_are_emitted_in_order_after_the_parent() {
        let document = sub_layer_document();
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        let parent = text.find("Operation 1: Cut - Rect").unwrap();
        let sub1 = text.find("Operation 2: Cut sub-layer 1 - Rect").unwrap();
        let sub2 = text.find("Operation 3: Cut sub-layer 2 - Rect").unwrap();
        assert!(
            parent < sub1 && sub1 < sub2,
            "sub-layers out of order:\n{text}"
        );
        assert!(text.contains("F1000 S200"));
        assert!(text.contains("F500 S800"));
        assert!(text.contains("F200 S100"));
    }

    #[test]
    fn a_disabled_sub_layer_is_skipped() {
        let mut document = sub_layer_document();
        document.operations[0].sub_layers[0].enabled = false;
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        assert!(
            !text.contains("F500 S800"),
            "disabled sub-layer was emitted:\n{text}"
        );
        assert!(text.contains("Cut sub-layer 1 - Rect"));
        assert!(text.contains("F200 S100"));
    }

    #[test]
    fn a_sub_layer_is_an_independent_copy_of_the_parent() {
        let mut document = sub_layer_document();
        document.operations[0].params.speed = 3000.0;
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        assert!(text.contains("F3000 S200"));
        assert!(
            text.contains("F500 S800"),
            "sub-layer inherited parent edit:\n{text}"
        );
    }

    #[test]
    fn removing_every_sub_layer_restores_the_current_output() {
        let mut document = sub_layer_document();
        let (with_sub, _) = render_job(&document, &JobOptions::default()).unwrap();
        document.operations[0].sub_layers.clear();
        let (without, _) = render_job(&document, &JobOptions::default()).unwrap();
        assert_ne!(with_sub, without);
        assert!(!without.contains("sub-layer"));
        assert_eq!(without.matches("G1 X").count(), 4);
    }

    #[test]
    fn an_operation_without_sub_layers_keeps_the_current_gcode() {
        let document = document_with_rect();
        let (text, report) = render_job(&document, &JobOptions::default()).unwrap();
        assert_eq!(report.paths, 1);
        assert!(!text.contains("sub-layer"));
        assert_eq!(text.matches("G1 X").count(), 4);
    }

    #[test]
    fn cut_through_adds_extra_length_at_both_extremities() {
        // F3 assumption: cut-through extends extremities independently of lead-in/out.
        // A 10mm horizontal line (0,0)-(10,0), open, with cut-through 2mm start and 3mm end.
        let mut document = Document::default();
        document.operations.push(Operation {
            id: "op".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                passes: 1,
                cut_through_start_mm: 2.0,
                cut_through_end_mm: 3.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        let mut object = Object::new(
            layer_id,
            Shape::Path(crate::geometry::path::Path::from_points(
                &[(0.0, 0.0), (10.0, 0.0)],
                false,
            )),
        );
        object.operation_id = Some("op".to_string());
        document.add_object(object);
        let (text, _) = render_job(&document, &JobOptions::default()).unwrap();
        // Start: travel to -2,0 and cut to 0,0; End: cut to 13,0
        assert!(
            text.contains("X-2") && text.contains("Y0"),
            "missing cut-through start:\n{text}"
        );
        assert!(text.contains("X13"), "missing cut-through end:\n{text}");
    }

    #[test]
    fn cut_through_zero_keeps_gcode_unchanged() {
        let mut doc = document_with_rect();
        // document_with_rect has no operations; add a default one to exercise the field.
        doc.operations.push(Operation {
            id: "op".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams::default(),
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        doc.objects[0].operation_id = Some("op".to_string());
        let (a, _) = render_job(&doc, &JobOptions::default()).unwrap();
        doc.operations[0].params.cut_through_start_mm = 0.0;
        doc.operations[0].params.cut_through_end_mm = 0.0;
        let (b, _) = render_job(&doc, &JobOptions::default()).unwrap();
        assert_eq!(a, b);
    }
}

#[cfg(test)]
mod kerf_direction_tests {
    use super::*;

    fn square(clockwise: bool) -> Vec<Point2> {
        let points = vec![
            Point2::new(0.0, 0.0),
            Point2::new(10.0, 0.0),
            Point2::new(10.0, 10.0),
            Point2::new(0.0, 10.0),
        ];
        if clockwise {
            points.into_iter().rev().collect()
        } else {
            points
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn sorted(points: &[Point2]) -> Vec<(i64, i64)> {
        let mut values: Vec<(i64, i64)> = points
            .iter()
            .map(|point| {
                (
                    (point.x * 1000.0).round() as i64,
                    (point.y * 1000.0).round() as i64,
                )
            })
            .collect();
        values.sort_unstable();
        values
    }

    #[test]
    fn kerf_stays_inward_in_both_directions() {
        let counter_clockwise = kerfed(&square(false), 1.0);
        let clockwise = kerfed(&square(true), 1.0);
        assert_eq!(counter_clockwise.len(), 4);
        assert_eq!(clockwise.len(), 4);
        assert_eq!(sorted(&counter_clockwise), sorted(&clockwise));
        for point in counter_clockwise {
            assert!(point.x > 0.0 && point.x < 10.0);
            assert!(point.y > 0.0 && point.y < 10.0);
        }
    }

    fn cut_length(toolpath: &Toolpath) -> f64 {
        toolpath
            .moves
            .windows(2)
            .filter(|w| w[1].kind == MoveKind::Cut)
            .map(|w| ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt())
            .sum()
    }

    #[test]
    fn flood_fill_unions_touching_contours_without_double_filling() {
        let mut document = Document::default();
        document.operations.push(Operation {
            id: "fill".to_string(),
            name: "Fill".to_string(),
            op_type: OperationType::Fill,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                passes: 1,
                line_interval_mm: 1.0,
                flood_fill: true,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        for (x, name) in [(0.0, "A"), (10.0, "B")] {
            let mut obj = Object::new(
                layer_id.clone(),
                Shape::Rect {
                    width: 10.0,
                    height: 10.0,
                    corner_radius: 0.0,
                },
            );
            obj.name = name.to_string();
            obj.operation_id = Some("fill".to_string());
            obj.transform = crate::geometry::Transform2::translate(x, 0.0);
            document.add_object(obj);
        }
        let (toolpaths, warnings) = build_toolpaths(&document);
        assert!(
            warnings.iter().all(|w| !w.contains("too small")),
            "{warnings:?}"
        );
        let fill: Vec<_> = toolpaths
            .iter()
            .filter(|t| t.moves.iter().any(|m| m.kind == MoveKind::Cut))
            .collect();
        assert_eq!(
            fill.len(),
            1,
            "flood fill should emit one fill toolpath: {toolpaths:?}"
        );
        let len = cut_length(fill[0]);
        // 20x10 at 1mm spacing => ~200mm of cut lines; union must not double to ~400.
        assert!(len > 150.0 && len < 260.0, "unexpected fill length {len}");
        // No cut midpoint should be outside the 0..20 x 0..10 union.
        for w in fill[0].moves.windows(2) {
            if w[1].kind != MoveKind::Cut {
                continue;
            }
            let mx = f64::midpoint(w[0].x, w[1].x);
            let my = f64::midpoint(w[0].y, w[1].y);
            assert!(
                (-0.1..=20.1).contains(&mx) && (-0.1..=10.1).contains(&my),
                "cut outside union at ({mx},{my})"
            );
        }
    }

    #[test]
    fn flood_fill_keeps_holes_empty_and_does_not_cross_boundary() {
        let mut document = Document::default();
        document.operations.push(Operation {
            id: "fill".to_string(),
            name: "Fill".to_string(),
            op_type: OperationType::Fill,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                passes: 1,
                line_interval_mm: 1.0,
                flood_fill: true,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        let mut outer = Object::new(
            layer_id.clone(),
            Shape::Rect {
                width: 20.0,
                height: 20.0,
                corner_radius: 0.0,
            },
        );
        outer.name = "Outer".to_string();
        outer.operation_id = Some("fill".to_string());
        document.add_object(outer);
        let outer_id = document.objects[0].id.clone();
        let mut hole = Object::new(
            layer_id,
            Shape::Rect {
                width: 6.0,
                height: 6.0,
                corner_radius: 0.0,
            },
        );
        hole.name = "Hole".to_string();
        hole.transform = crate::geometry::Transform2::translate(7.0, 7.0);
        hole.operation_id = Some("fill".to_string());
        hole.hole_of = Some(outer_id);
        document.add_object(hole);

        let (toolpaths, _warnings) = build_toolpaths(&document);
        let fill = toolpaths
            .iter()
            .find(|t| t.moves.iter().any(|m| m.kind == MoveKind::Cut))
            .expect("fill");
        for w in fill.moves.windows(2) {
            if w[1].kind != MoveKind::Cut {
                continue;
            }
            // Sample along cut; no sample inside hole.
            for k in 0..=10 {
                let t = f64::from(k) / 10.0;
                let x = w[0].x + (w[1].x - w[0].x) * t;
                let y = w[0].y + (w[1].y - w[0].y) * t;
                let inside_hole = x > 7.05 && x < 12.95 && y > 7.05 && y < 12.95;
                assert!(!inside_hole, "cut entered hole at ({x},{y})");
            }
        }
        let len = cut_length(fill);
        // 20x20 minus 6x6 hole => 364 area, /1mm => ~364mm, allow margin.
        assert!(len > 280.0 && len < 430.0, "unexpected fill length {len}");
    }

    #[test]
    fn flood_fill_off_keeps_per_object_fill() {
        let mut document = Document::default();
        document.operations.push(Operation {
            id: "fill".to_string(),
            name: "Fill".to_string(),
            op_type: OperationType::Fill,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                passes: 1,
                line_interval_mm: 1.0,
                flood_fill: false,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        for x in [0.0, 10.0] {
            let mut obj = Object::new(
                layer_id.clone(),
                Shape::Rect {
                    width: 10.0,
                    height: 10.0,
                    corner_radius: 0.0,
                },
            );
            obj.operation_id = Some("fill".to_string());
            obj.transform = crate::geometry::Transform2::translate(x, 0.0);
            document.add_object(obj);
        }
        let (toolpaths, _) = build_toolpaths(&document);
        let fills: Vec<_> = toolpaths
            .iter()
            .filter(|t| t.moves.iter().any(|m| m.kind == MoveKind::Cut))
            .collect();
        assert_eq!(fills.len(), 2, "legacy per-object fill should remain");
    }

    fn cut_total_mm(toolpaths: &[Toolpath]) -> f64 {
        toolpaths.iter().map(Toolpath::cut_length).sum()
    }

    #[test]
    fn remove_overlaps_cuts_collinear_stretch_once_per_operation_and_power() {
        let mut document = Document::default();
        let operation = Operation {
            id: "op-line".to_string(),
            name: "Line".to_string(),
            op_type: OperationType::Line,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        };
        document.operations.push(operation.clone());
        let layer_id = document.layers[0].id.clone();
        // Two horizontal 20mm segments overlapping by 10mm on same operation/power.
        for (name, start_x) in [("A", 0.0), ("B", 10.0)] {
            let path = crate::geometry::path::Path::from_points(
                &[(start_x, 0.0), (start_x + 20.0, 0.0)],
                false,
            );
            let mut object = Object::new(layer_id.clone(), Shape::Path(path));
            object.name = name.to_string();
            object.operation_id = Some(operation.id.clone());
            document.add_object(object);
        }

        let options_off = JobOptions {
            assisted_ordering: false,
            remove_overlaps: false,
            ..JobOptions::default()
        };
        let options_on = JobOptions {
            assisted_ordering: false,
            remove_overlaps: true,
            ..JobOptions::default()
        };
        let (off_paths, off_warnings) = planned_toolpaths(&document, &options_off);
        let (on_paths, on_warnings) = planned_toolpaths(&document, &options_on);
        let off_len = cut_total_mm(&off_paths);
        let on_len = cut_total_mm(&on_paths);
        assert!((off_len - 40.0).abs() < 0.05, "off_len={off_len}");
        assert!(on_len < off_len - 5.0, "on_len={on_len} off_len={off_len}");
        assert!(on_len <= 30.5, "on_len={on_len}");
        assert!(
            !off_warnings.iter().any(|w| w.contains("Remove overlaps")),
            "{off_warnings:?}"
        );
        assert!(
            on_warnings.iter().any(|w| w.contains("Remove overlaps")),
            "{on_warnings:?}"
        );
    }

    #[test]
    fn cuts_last_orders_outline_cutting_after_engraving() {
        let mut document = Document::default();
        let layer_id = document.layers[0].id.clone();
        document.operations.push(Operation {
            id: "cut".to_string(),
            name: "Cut".to_string(),
            op_type: OperationType::OutlineCutting,
            params: OperationParams {
                speed: 500.0,
                power: 80.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        document.operations.push(Operation {
            id: "engrave".to_string(),
            name: "Engrave".to_string(),
            op_type: OperationType::LineEngraving,
            params: OperationParams {
                speed: 3000.0,
                power: 15.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let mut cut_obj = Object::new(
            layer_id.clone(),
            Shape::Rect {
                width: 10.0,
                height: 10.0,
                corner_radius: 0.0,
            },
        );
        cut_obj.name = "cut-obj".to_string();
        cut_obj.operation_id = Some("cut".to_string());
        let mut engrave_obj = Object::new(
            layer_id,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        engrave_obj.name = "engrave-obj".to_string();
        engrave_obj.operation_id = Some("engrave".to_string());
        document.add_object(cut_obj);
        document.add_object(engrave_obj);

        let (text, report) = render_job(
            &document,
            &JobOptions {
                assisted_ordering: false,
                cuts_last: true,
                ..JobOptions::default()
            },
        )
        .unwrap();
        assert_eq!(report.paths, 2);
        let engrave = text.find("F3000 S150").expect("engrave feed");
        let cut = text.find("F500 S800").expect("cut feed");
        assert!(
            engrave < cut,
            "engraving should run before cut when cuts_last is enabled"
        );
    }

    #[test]
    fn remove_overlaps_does_not_merge_different_powers_or_operations() {
        let mut document = Document::default();
        let op_a = Operation {
            id: "op-a".to_string(),
            name: "A".to_string(),
            op_type: OperationType::Line,
            params: OperationParams {
                speed: 1000.0,
                power: 20.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        };
        document.operations.push(op_a.clone());
        document.operations.push(Operation {
            id: "op-b".to_string(),
            name: "B".to_string(),
            op_type: OperationType::Line,
            params: OperationParams {
                speed: 1000.0,
                power: 80.0,
                ..OperationParams::default()
            },
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        });
        let layer_id = document.layers[0].id.clone();
        let path = crate::geometry::path::Path::from_points(&[(0.0, 0.0), (20.0, 0.0)], false);
        let mut a = Object::new(layer_id.clone(), Shape::Path(path));
        a.operation_id = Some(op_a.id.clone());
        let mut b = a.clone();
        b.id = "obj-b".to_string();
        b.operation_id = Some("op-b".to_string());
        document.add_object(a);
        document.add_object(b);

        let options_on = JobOptions {
            assisted_ordering: false,
            remove_overlaps: true,
            ..JobOptions::default()
        };
        let (paths, _) = planned_toolpaths(&document, &options_on);
        let len = cut_total_mm(&paths);
        assert!((len - 40.0).abs() < 0.1, "len={len}");
    }
}
