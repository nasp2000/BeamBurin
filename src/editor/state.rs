use crate::document::serialization;
use crate::document::shape::Shape;
use crate::document::{Document, Object};
use crate::errors::Result;
use crate::geometry::{Path, Point2, Transform2, path::Segment};
use crate::history::History;

use super::canvas::CanvasState;
use super::hit_test::distance_point_to_segment;
use super::selection::Selection;
use super::tools::Tool;

/// Grid duplicate settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridOptions {
    pub columns: usize,
    pub rows: usize,
    /// Spacing between columns and rows, in millimetres.
    pub dx: f64,
    pub dy: f64,
    /// Offset of the whole grid from the original, in millimetres.
    pub margin_x: f64,
    pub margin_y: f64,
    /// Fill column by column instead of row by row.
    pub column_major: bool,
    /// Create a virtual array instead of material copies.
    pub virtual_array: bool,
}

impl Default for GridOptions {
    fn default() -> Self {
        Self {
            columns: 2,
            rows: 2,
            dx: 10.0,
            dy: 10.0,
            margin_x: 0.0,
            margin_y: 0.0,
            column_major: false,
            virtual_array: true,
        }
    }
}

/// How node handles are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandleStyle {
    #[default]
    Square,
    Circle,
}

impl HandleStyle {
    pub fn label(self) -> &'static str {
        match self {
            HandleStyle::Square => "Square",
            HandleStyle::Circle => "Circle",
        }
    }

    pub fn from_label(label: &str) -> Self {
        match label {
            "circle" => HandleStyle::Circle,
            _ => HandleStyle::Square,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            HandleStyle::Square => "square",
            HandleStyle::Circle => "circle",
        }
    }
}

/// What transformations rotate and scale around.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformCenter {
    /// The centre of the selection's bounds.
    #[default]
    Selection,
    /// The centre of the work area.
    Page,
    /// Each object's own centre.
    Object,
}

/// Copy distribution modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Linear,
    Circular,
}

/// Parameters for [`EditorState::repeat_selection`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepeatOptions {
    pub mode: RepeatMode,
    /// Number of copies to create.
    pub copies: usize,
    /// Linear step per copy, in millimetres.
    pub dx: f64,
    pub dy: f64,
    /// Circular orbit radius, in millimetres.
    pub radius: f64,
    /// Rotate each linear copy by this angle, or circular copies along the orbit.
    pub rotation_degrees: f64,
    pub rotate_copies: bool,
}

impl Default for RepeatOptions {
    fn default() -> Self {
        Self {
            mode: RepeatMode::Linear,
            copies: 3,
            dx: 10.0,
            dy: 0.0,
            radius: 20.0,
            rotation_degrees: 0.0,
            rotate_copies: true,
        }
    }
}

/// One straight segment in world space.
type LineSegment = ((f64, f64), (f64, f64));

/// An object cut by the trimmer, ready to be replaced by its kept pieces.
struct Trimmed {
    index: usize,
    pieces: Vec<Vec<(f64, f64)>>,
    closed: bool,
}

/// One contour produced by an outline: points plus whether it is closed.
type OutlineContour = (Vec<(f64, f64)>, bool);

/// An object replaced by its stroke outline.
struct Outlined {
    index: usize,
    contours: Vec<OutlineContour>,
}

/// What a paste added, plus the hole links it had to clear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PasteReport {
    pub pasted: usize,
    pub cleared_holes: usize,
}

/// Direction used by the Dock action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
    Up,
    Down,
}

impl DockSide {
    pub fn label(self) -> &'static str {
        match self {
            DockSide::Left => "left",
            DockSide::Right => "right",
            DockSide::Up => "up",
            DockSide::Down => "down",
        }
    }

    fn action(self) -> &'static str {
        match self {
            DockSide::Left => "Dock left",
            DockSide::Right => "Dock right",
            DockSide::Up => "Dock up",
            DockSide::Down => "Dock down",
        }
    }

    fn vertical(self) -> bool {
        matches!(self, DockSide::Left | DockSide::Right)
    }
}

/// What a dock moved, with any notes for the status line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DockReport {
    pub moved: usize,
    pub warnings: Vec<String>,
}

struct DockUnit {
    indices: Vec<usize>,
    order: usize,
}

struct DockBox {
    unit: DockUnit,
    min: Point2,
    max: Point2,
}

/// One crossing between the outlines of two objects.
#[derive(Debug, Clone, PartialEq)]
pub struct PathIntersection {
    pub first: String,
    pub second: String,
    pub point: Point2,
}

/// Testable editor state: document, view and interaction state without egui.
// Snapping targets are independent toggles; one enum would not model a user
// enabling several of them at once.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct EditorState {
    pub document: Document,
    pub history: History,
    pub canvas: CanvasState,
    pub tool: Tool,
    pub selection: Selection,
    pub active_layer_id: String,
    pub snap_enabled: bool,
    pub snap_step_mm: f64,
    /// Snap drawing to path nodes (segment endpoints).
    pub snap_nodes: bool,
    /// Snap drawing to the ends of open paths.
    pub snap_endpoints: bool,
    /// Snap drawing to object bounding-box centres.
    pub snap_centers: bool,
    /// Snap drawing to the midpoint of every segment.
    pub snap_midpoints: bool,
    /// Snap drawing to crossings between other objects' outlines.
    pub snap_intersections: bool,
    /// Snap drawing to the corners and edge midpoints of object bounds.
    pub snap_limits: bool,
    /// Pull radius in screen pixels; converted to millimetres by the zoom.
    pub snap_tolerance_px: f64,
    /// Draw millimetre rulers along the top and left edges.
    pub show_rulers: bool,
    /// Draw selection outlines and handles around selected objects.
    pub show_selection: bool,
    /// Temporarily outline every visible shape on the active layer. View-only:
    /// never written to the document or to the history.
    pub layer_flash: bool,
    /// Colour used for selection outlines and handles.
    pub selection_color: String,
    /// Shape used for node handles.
    pub handle_style: HandleStyle,
    /// Zoom factor applied by the zoom commands.
    pub zoom_step: f64,
    /// Clicking one member of a group selects the whole group.
    pub select_whole_group: bool,
    /// Zoom factor applied by the mouse wheel.
    pub scroll_zoom_step: f64,
    /// Draw the document guides.
    pub guides_visible: bool,
    /// Snap drawing to visible guides.
    pub snap_guides: bool,
    /// Centre used by rotate, scale and flip.
    pub transform_center: TransformCenter,
    /// Path object whose nodes are being edited.
    pub node_object: Option<String>,
    /// Indices of the selected nodes in that path.
    pub node_selection: Vec<usize>,
    /// Wait for canvas clicks that add segments to the edited path.
    pub extend_path: bool,
    /// Append at the last endpoint instead of the first.
    pub extend_at_end: bool,
    /// Array whose base shapes are being edited, if any.
    pub array_edit: Option<String>,
    /// Incremented whenever the document may have changed.
    pub(super) geometry_revision: u64,
    /// Revision at which the derived copies were last regenerated.
    pub(super) array_synced_revision: u64,
}

impl EditorState {
    pub fn new(document: Document) -> Self {
        let active_layer_id = document
            .layers
            .iter()
            .max_by_key(|layer| layer.order)
            .map(|layer| layer.id.clone())
            .unwrap_or_default();
        Self {
            document,
            history: History::default(),
            canvas: CanvasState::default(),
            tool: Tool::default(),
            selection: Selection::default(),
            active_layer_id,
            snap_enabled: false,
            snap_step_mm: 1.0,
            snap_nodes: false,
            snap_endpoints: false,
            snap_centers: false,
            snap_midpoints: false,
            snap_intersections: false,
            snap_limits: false,
            snap_tolerance_px: 8.0,
            show_rulers: true,
            show_selection: true,
            layer_flash: false,
            selection_color: crate::theme::CANVAS_SELECTION.to_string(),
            handle_style: HandleStyle::Square,
            zoom_step: 1.25,
            select_whole_group: true,
            scroll_zoom_step: crate::editor::canvas::DEFAULT_SCROLL_ZOOM_STEP,
            guides_visible: true,
            snap_guides: true,
            transform_center: TransformCenter::Selection,
            node_object: None,
            node_selection: Vec::new(),
            extend_path: false,
            extend_at_end: false,
            array_edit: None,
            geometry_revision: 0,
            array_synced_revision: 0,
        }
    }

    pub fn record(&mut self) {
        self.record_action("Edit");
    }

    /// Record the state before a change together with a user-facing action
    /// name, so undo and redo can say what they will do.
    pub fn record_action(&mut self, action: &str) {
        self.history.record(&self.document, action);
        self.geometry_revision = self.geometry_revision.wrapping_add(1);
    }

    pub fn set_document(&mut self, document: Document) {
        self.document = document;
        self.selection.clear();
        self.history.clear();
        self.active_layer_id = self
            .document
            .layers
            .iter()
            .max_by_key(|layer| layer.order)
            .map(|layer| layer.id.clone())
            .unwrap_or_default();
    }

    /// Apply the enabled snapping modes to a drawing position.
    ///
    /// Object snapping (nodes, open-path ends, object centres) wins over the
    /// grid, because it is the more specific target. The pull radius is
    /// `snap_tolerance_px` screen pixels converted with the current zoom.
    pub fn snap(&self, point: Point2) -> Point2 {
        if let Some(candidate) = self.object_snap(point) {
            return candidate;
        }
        if !self.snap_enabled || self.snap_step_mm <= 0.0 {
            return point;
        }
        Point2::new(
            (point.x / self.snap_step_mm).round() * self.snap_step_mm,
            (point.y / self.snap_step_mm).round() * self.snap_step_mm,
        )
    }

    /// Nearest enabled snap target within the pull radius, if any.
    pub fn object_snap(&self, point: Point2) -> Option<Point2> {
        if !(self.snap_nodes
            || self.snap_endpoints
            || self.snap_centers
            || self.snap_midpoints
            || self.snap_intersections
            || self.snap_limits
            || self.snap_guides)
        {
            return None;
        }
        let zoom = if self.canvas.zoom > 0.0 {
            self.canvas.zoom
        } else {
            1.0
        };
        let tolerance = (self.snap_tolerance_px / zoom).max(0.001);
        let mut best: Option<(f64, Point2)> = None;
        let mut consider = |candidate: Point2| {
            let distance = point.distance(candidate);
            if distance <= tolerance && best.is_none_or(|(current, _)| distance < current) {
                best = Some((distance, candidate));
            }
        };
        for object in &self.document.objects {
            if !object.visible {
                continue;
            }
            for candidate in self.object_snap_candidates(object) {
                consider(candidate);
            }
        }
        if self.snap_guides && self.guides_visible {
            for guide in &self.document.guides {
                consider(if guide.horizontal {
                    Point2::new(point.x, guide.position)
                } else {
                    Point2::new(guide.position, point.y)
                });
            }
        }
        if self.snap_intersections {
            for candidate in self.intersections_near(point, tolerance) {
                consider(candidate);
            }
        }
        best.map(|(_, candidate)| candidate)
    }

    /// Nodes, endpoints, midpoints, centres and bounds that can be snapped to.
    fn object_snap_candidates(&self, object: &crate::document::Object) -> Vec<Point2> {
        let mut candidates = Vec::new();
        let path = object.world_path();
        if path.segments.is_empty() {
            return candidates;
        }
        if self.snap_nodes {
            for segment in &path.segments {
                match *segment {
                    Segment::Line { from, to } => {
                        candidates.push(from);
                        candidates.push(to);
                    }
                    Segment::Cubic(c) => {
                        candidates.push(c.p0);
                        candidates.push(c.p3);
                    }
                }
            }
        }
        if self.snap_endpoints && !path.closed {
            if let Some(start) = path.start_point() {
                candidates.push(start);
            }
            if let Some(end) = path.last_point() {
                candidates.push(end);
            }
        }
        if self.snap_midpoints {
            for segment in &path.segments {
                candidates.push(match *segment {
                    Segment::Line { from, to } => {
                        Point2::new(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y))
                    }
                    Segment::Cubic(cubic) => cubic.eval(0.5),
                });
            }
        }
        if (self.snap_centers || self.snap_limits) && object.bounds().is_some() {
            if let Some((min, max)) = object.bounds() {
                if self.snap_centers {
                    candidates.push(Point2::new(
                        f64::midpoint(min.x, max.x),
                        f64::midpoint(min.y, max.y),
                    ));
                }
                if self.snap_limits {
                    candidates.extend([
                        Point2::new(min.x, min.y),
                        Point2::new(max.x, min.y),
                        Point2::new(max.x, max.y),
                        Point2::new(min.x, max.y),
                        Point2::new(f64::midpoint(min.x, max.x), min.y),
                        Point2::new(max.x, f64::midpoint(min.y, max.y)),
                        Point2::new(f64::midpoint(min.x, max.x), max.y),
                        Point2::new(min.x, f64::midpoint(min.y, max.y)),
                    ]);
                }
            }
        }
        candidates
    }

    /// Crossings between different objects' segments near `point`.
    ///
    /// Only segments that pass close to the pointer can contain a crossing near
    /// it, so the search stays local instead of testing every pair.
    fn intersections_near(&self, point: Point2, tolerance: f64) -> Vec<Point2> {
        use crate::geometry::intersection::{Segment as Line, segment_crossing_point};

        let mut segments: Vec<Line> = Vec::new();
        let near = |line: &Line| {
            crate::geometry::intersection::point_segment_distance(
                point.x, point.y, line.x1, line.y1, line.x2, line.y2,
            ) <= tolerance * 4.0
        };
        for object in &self.document.objects {
            if !object.visible {
                continue;
            }
            for segment in object.world_path().segments {
                // Curves are approximated by their two halves, which is enough
                // to find a crossing near the pointer.
                let lines: Vec<Line> = match segment {
                    Segment::Line { from, to } => vec![Line {
                        x1: from.x,
                        y1: from.y,
                        x2: to.x,
                        y2: to.y,
                    }],
                    Segment::Cubic(cubic) => {
                        let middle = cubic.eval(0.5);
                        vec![
                            Line {
                                x1: cubic.p0.x,
                                y1: cubic.p0.y,
                                x2: middle.x,
                                y2: middle.y,
                            },
                            Line {
                                x1: middle.x,
                                y1: middle.y,
                                x2: cubic.p3.x,
                                y2: cubic.p3.y,
                            },
                        ]
                    }
                };
                segments.extend(lines.into_iter().filter(near));
            }
        }
        let mut points = Vec::new();
        for (index, first) in segments.iter().enumerate() {
            for second in segments.iter().skip(index + 1) {
                if let Some((x, y)) = segment_crossing_point(first, second) {
                    let candidate = Point2::new(x, y);
                    if candidate.distance(point) <= tolerance
                        && points
                            .iter()
                            .all(|existing: &Point2| existing.distance(candidate) > 1e-6)
                    {
                        points.push(candidate);
                    }
                }
            }
        }
        points
    }

    pub fn add_rectangle(&mut self, start: Point2, end: Point2) -> Option<String> {
        let start = self.snap(start);
        let end = self.snap(end);
        let min_x = start.x.min(end.x);
        let min_y = start.y.min(end.y);
        let width = (end.x - start.x).abs();
        let height = (end.y - start.y).abs();
        if width < 0.01 || height < 0.01 {
            return None;
        }
        let shape = Shape::Rect {
            width,
            height,
            corner_radius: 0.0,
        };
        self.add_shape(shape, Transform2::translate(min_x, min_y))
    }

    pub fn add_ellipse(&mut self, start: Point2, end: Point2) -> Option<String> {
        let start = self.snap(start);
        let end = self.snap(end);
        let rx = (end.x - start.x).abs() / 2.0;
        let ry = (end.y - start.y).abs() / 2.0;
        if rx < 0.005 || ry < 0.005 {
            return None;
        }
        let center = Point2::new(f64::midpoint(start.x, end.x), f64::midpoint(start.y, end.y));
        self.add_shape(
            Shape::Ellipse { rx, ry },
            Transform2::translate(center.x, center.y),
        )
    }

    /// Create an open path from a freehand stroke, dropping duplicate points.
    pub fn add_polyline(&mut self, points: &[Point2], closed: bool) -> Option<String> {
        let mut simplified: Vec<(f64, f64)> = Vec::new();
        for point in points {
            let duplicate = simplified
                .last()
                .is_some_and(|(x, y)| (x - point.x).hypot(y - point.y) < 0.05);
            if !duplicate {
                simplified.push((point.x, point.y));
            }
        }
        if simplified.len() < 2 {
            return None;
        }
        let path = Path::from_points(&simplified, closed);
        self.add_shape(Shape::Path(path), Transform2::identity())
    }

    /// Create a regular polygon centred on `center` with the first vertex at
    /// `edge`, closing the outline.
    pub fn add_polygon(&mut self, center: Point2, edge: Point2, sides: usize) -> Option<String> {
        if !(3..=128).contains(&sides) {
            return None;
        }
        let radius = center.distance(edge);
        if radius < 0.01 {
            return None;
        }
        let start_angle = (edge.y - center.y).atan2(edge.x - center.x);
        let points: Vec<(f64, f64)> = (0..sides)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let angle = start_angle + std::f64::consts::TAU * index as f64 / sides as f64;
                (
                    center.x + radius * angle.cos(),
                    center.y + radius * angle.sin(),
                )
            })
            .collect();
        let path = Path::from_points(&points, true);
        self.add_shape(Shape::Path(path), Transform2::identity())
    }

    /// Create a star centred on `center` with one point towards `edge`.
    ///
    /// `points` counts the outer tips (3..=64) and `inner_ratio` is the inner
    /// radius as a fraction of the outer radius (0.05..=1).
    pub fn add_star(
        &mut self,
        center: Point2,
        edge: Point2,
        points: usize,
        inner_ratio: f64,
    ) -> Option<String> {
        if !(3..=64).contains(&points) || !(0.05..=1.0).contains(&inner_ratio) {
            return None;
        }
        let radius = center.distance(edge);
        if radius < 0.01 {
            return None;
        }
        let inner = radius * inner_ratio;
        let start_angle = (edge.y - center.y).atan2(edge.x - center.x);
        #[allow(clippy::cast_precision_loss)]
        let steps = points * 2;
        let vertices: Vec<(f64, f64)> = (0..steps)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let angle = start_angle + std::f64::consts::TAU * index as f64 / steps as f64;
                let distance = if index % 2 == 0 { radius } else { inner };
                (
                    center.x + distance * angle.cos(),
                    center.y + distance * angle.sin(),
                )
            })
            .collect();
        self.add_shape(
            Shape::Path(Path::from_points(&vertices, true)),
            Transform2::identity(),
        )
    }

    /// Replace a text object with vector outlines produced by the bundled font.
    ///
    /// Each closed contour becomes its own path object (holes included) in the
    /// document, so the result no longer depends on any font being installed.
    /// Returns the new object identifiers. The conversion is undoable.
    pub fn convert_text_to_outlines(
        &mut self,
        object_id: &str,
    ) -> std::result::Result<Vec<String>, String> {
        self.convert_text_to_outlines_with_font(object_id, None)
    }

    /// Convert text to outlines with the font file chosen for the object.
    ///
    /// `None` uses the bundled font, which is also the fallback when the chosen
    /// font cannot be read.
    pub fn convert_text_to_outlines_with_font(
        &mut self,
        object_id: &str,
        font_data: Option<&[u8]>,
    ) -> std::result::Result<Vec<String>, String> {
        let index = self
            .document
            .objects
            .iter()
            .position(|object| object.id == object_id)
            .ok_or_else(|| format!("unknown object: {object_id}"))?;
        self.ensure_editable(index)?;
        let object = self.document.objects[index].clone();
        let Shape::Text(text) = &object.shape else {
            return Err(format!("'{}' is not text", object.name));
        };
        let paths = match font_data {
            Some(data) => crate::objects::text_to_paths_with_font(text, data)?,
            None => crate::objects::text_to_paths(text)?,
        };
        if paths.is_empty() {
            return Err("the text has no printable characters".to_string());
        }
        self.record_action("Text to outlines");
        let mut style = object.style.clone();
        if style.fill.is_none() && style.stroke.is_none() {
            style.fill = Some("#000000".to_string());
        }
        self.document.objects.remove(index);
        self.selection.clear();
        let mut ids = Vec::with_capacity(paths.len());
        for (position, path) in paths.into_iter().enumerate() {
            let path = path.transform(&object.transform);
            let mut outline =
                Object::new(object.layer_id.clone(), Shape::Path(path)).with_style(style.clone());
            outline.name = format!("{} outline {}", object.name, position + 1);
            outline.operation_id.clone_from(&object.operation_id);
            let id = outline.id.clone();
            ids.push(id.clone());
            self.selection.add(id);
            self.document.objects.insert(index + position, outline);
        }
        Ok(ids)
    }

    /// Lay a text's first line along another object's outline.
    ///
    /// The text object is replaced by its outline contours, which follow the
    /// path's arc length and rotate with its tangent. The path object is kept.
    /// Returns the new object identifiers.
    pub fn fit_text_to_path(
        &mut self,
        text_id: &str,
        path_id: &str,
    ) -> std::result::Result<Vec<String>, String> {
        self.fit_text_to_path_with_font(text_id, path_id, None)
    }

    /// Fit text to a path with the font file chosen for the object.
    pub fn fit_text_to_path_with_font(
        &mut self,
        text_id: &str,
        path_id: &str,
        font_data: Option<&[u8]>,
    ) -> std::result::Result<Vec<String>, String> {
        let text_index = self
            .document
            .objects
            .iter()
            .position(|object| object.id == text_id)
            .ok_or_else(|| format!("unknown object: {text_id}"))?;
        let path_index = self
            .document
            .objects
            .iter()
            .position(|object| object.id == path_id)
            .ok_or_else(|| format!("unknown object: {path_id}"))?;
        if text_index == path_index {
            return Err("the text and the path must be different objects".to_string());
        }
        self.ensure_editable(text_index)?;
        let text_object = self.document.objects[text_index].clone();
        let Shape::Text(text) = &text_object.shape else {
            return Err(format!("'{}' is not text", text_object.name));
        };
        let path = self.document.objects[path_index].world_path();
        if path.is_empty() {
            return Err("the target object has no path".to_string());
        }
        let paths = match font_data {
            Some(data) => crate::objects::text_along_path_with_font(text, &path, data)?,
            None => crate::objects::text_along_path(text, &path)?,
        };
        if paths.is_empty() {
            return Err("the text could not be placed on the path".to_string());
        }
        self.record_action("Fit text to path");
        let mut style = text_object.style.clone();
        if style.fill.is_none() && style.stroke.is_none() {
            style.fill = Some("#000000".to_string());
        }
        self.document.objects.remove(text_index);
        self.selection.clear();
        let mut ids = Vec::with_capacity(paths.len());
        for (position, outline_path) in paths.into_iter().enumerate() {
            let mut outline = Object::new(text_object.layer_id.clone(), Shape::Path(outline_path))
                .with_style(style.clone());
            outline.name = format!("{} path {}", text_object.name, position + 1);
            outline.operation_id.clone_from(&text_object.operation_id);
            let id = outline.id.clone();
            ids.push(id.clone());
            self.selection.add(id);
            self.document.objects.insert(text_index + position, outline);
        }
        Ok(ids)
    }

    /// Point an image object at another file.
    ///
    /// The new pixel size replaces the stored one; a crop that no longer fits is
    /// cleared instead of leaving an invalid object.
    pub fn relink_image(
        &mut self,
        object_id: &str,
        path: &std::path::Path,
        width_px: u32,
        height_px: u32,
    ) -> std::result::Result<(), String> {
        let index = self
            .document
            .objects
            .iter()
            .position(|object| object.id == object_id)
            .ok_or_else(|| format!("unknown object: {object_id}"))?;
        self.ensure_editable(index)?;
        let object = &self.document.objects[index];
        if !matches!(object.shape, Shape::Image(_)) {
            return Err(format!("'{}' is not an image", object.name));
        }
        if width_px == 0 || height_px == 0 {
            return Err("the image has no pixels".to_string());
        }
        self.record_action("Relink image");
        let object = &mut self.document.objects[index];
        let Shape::Image(image) = &mut object.shape else {
            return Ok(());
        };
        image.path = path.to_string_lossy().to_string();
        image.width_px = width_px;
        image.height_px = height_px;
        if let Some(crop) = image.crop {
            if crop.x >= width_px
                || crop.y >= height_px
                || crop.width > width_px - crop.x
                || crop.height > height_px - crop.y
            {
                image.crop = None;
            }
        }
        Ok(())
    }

    /// Create a path from editable nodes (the pen tool's output).
    pub fn add_bezier_nodes(
        &mut self,
        nodes: &[crate::geometry::path::Node],
        closed: bool,
    ) -> Option<String> {
        if nodes.len() < 2 {
            return None;
        }
        self.add_shape(
            Shape::Path(Path::from_nodes(nodes, closed)),
            Transform2::identity(),
        )
    }

    /// Duplicate a layer with all of its objects.
    ///
    /// The copy gets a new layer id, fresh object ids and the next layer order,
    /// so it stays independent from the original.
    pub fn duplicate_layer(&mut self, layer_id: &str) -> Option<String> {
        let layer = self.document.layer(layer_id)?.clone();
        let objects: Vec<Object> = self
            .document
            .objects
            .iter()
            .filter(|object| object.layer_id == layer_id)
            .cloned()
            .collect();
        self.record_action("Duplicate layer");
        let mut copy = layer;
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name = format!("{} copy", copy.name);
        copy.order = self
            .document
            .layers
            .iter()
            .map(|layer| layer.order)
            .max()
            .unwrap_or(0)
            + 1;
        let new_id = copy.id.clone();
        self.document.layers.push(copy);
        let id_map: std::collections::HashMap<String, String> = objects
            .iter()
            .map(|object| (object.id.clone(), uuid::Uuid::new_v4().to_string()))
            .collect();
        for mut object in objects {
            object.hole_of = object
                .hole_of
                .as_ref()
                .and_then(|parent| id_map.get(parent).cloned());
            object.id.clone_from(&id_map[&object.id]);
            object.layer_id.clone_from(&new_id);
            object.group_id = None;
            self.document.add_object(object);
        }
        Some(new_id)
    }

    /// Select every object of a layer.
    pub fn select_layer_objects(&mut self, layer_id: &str) -> usize {
        let ids: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| object.layer_id == layer_id)
            .map(|object| object.id.clone())
            .collect();
        self.selection.clear();
        for id in &ids {
            self.selection.add(id.clone());
        }
        ids.len()
    }

    /// Select every object whose stroke or fill is `color`.
    pub fn select_by_color(&mut self, color: &str) -> usize {
        let Some(normalized) = crate::color::normalize_hex_color(color) else {
            return 0;
        };
        let ids: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| {
                let drawing = object
                    .color
                    .as_deref()
                    .and_then(crate::color::normalize_hex_color);
                let layer = object.color.is_none().then(|| {
                    self.document
                        .layer(&object.layer_id)
                        .and_then(|layer| crate::color::normalize_hex_color(&layer.color))
                });
                drawing.as_deref() == Some(normalized.as_str())
                    || layer.flatten().as_deref() == Some(normalized.as_str())
                    || [&object.style.stroke, &object.style.fill]
                        .into_iter()
                        .flatten()
                        .filter_map(|value| crate::color::normalize_hex_color(value))
                        .any(|value| value == normalized)
            })
            .map(|object| object.id.clone())
            .collect();
        self.selection.clear();
        for id in &ids {
            self.selection.add(id.clone());
        }
        ids.len()
    }

    /// Group every object of a layer into one group.
    pub fn group_layer_objects(&mut self, layer_id: &str) -> usize {
        let count = self.select_layer_objects(layer_id);
        if count < 2 || !self.group_selection() {
            return 0;
        }
        count
    }

    /// Add a horizontal or vertical guide at a document position.
    pub fn add_guide(&mut self, horizontal: bool, position: f64) -> Option<String> {
        if !position.is_finite() {
            return None;
        }
        self.record_action("Add guide");
        Some(self.document.add_guide(horizontal, position).id.clone())
    }

    /// Remove a guide by id.
    pub fn remove_guide(&mut self, id: &str) -> bool {
        if self.document.guides.iter().all(|guide| guide.id != id) {
            return false;
        }
        self.record_action("Remove guide");
        self.document.remove_guide(id)
    }

    /// Insert a text object whose anchor is `at`, selected and ready to edit.
    pub fn add_text(&mut self, at: Point2) -> Option<String> {
        let text = crate::objects::TextObject {
            x: at.x,
            y: at.y,
            ..crate::objects::TextObject::default()
        };
        self.add_shape(Shape::Text(text), Transform2::identity())
    }

    pub fn add_line(&mut self, start: Point2, end: Point2) -> Option<String> {
        let start = self.snap(start);
        let end = self.snap(end);
        if start.distance(end) < 0.01 {
            return None;
        }
        let path = Path {
            segments: vec![Segment::Line {
                from: start,
                to: end,
            }],
            closed: false,
        };
        self.add_shape(Shape::Path(path), Transform2::identity())
    }

    fn add_shape(&mut self, shape: Shape, transform: Transform2) -> Option<String> {
        if self.active_layer_id.is_empty() {
            self.active_layer_id = self.document.layers.first()?.id.clone();
        }
        let active = self.active_layer_id.clone();
        let layer = self.document.layer(&active)?;
        if layer.locked || !layer.visible {
            return None;
        }
        let layer_color = layer.color.clone();
        let layer_operation = layer
            .operation_id
            .clone()
            .filter(|id| self.document.operations.iter().any(|entry| entry.id == *id));
        let matching_operation = self.operation_for_colour(&layer_color);
        self.record_action(&format!("Draw {}", shape.kind_name()));
        // Every object needs a cut entry: reuse the layer's, the colour's, or
        // create the entry for the colour and bind it to the layer.
        let operation = layer_operation
            .or(matching_operation)
            .unwrap_or_else(|| self.ensure_operation_for_colour(&layer_color));
        if let Some(layer) = self.document.layer_mut(&active) {
            layer.operation_id = Some(operation.clone());
        }
        let unbound: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| object.layer_id == active && object.operation_id.is_none())
            .map(|object| object.id.clone())
            .collect();
        for id in unbound {
            if let Some(object) = self.document.object_mut(&id) {
                object.operation_id = Some(operation.clone());
            }
        }
        let mut object = Object::new(active, shape).with_transform(transform);
        object.color = Some(layer_color);
        object.operation_id = Some(operation);
        let id = object.id.clone();
        self.document.add_object(object);
        self.selection.clear();
        self.selection.add(id.clone());
        Some(id)
    }

    /// World-space outline of a closed object, flattened to a polygon.
    fn closed_world_contour(object: &Object) -> Option<Vec<(f64, f64)>> {
        let path = object.world_path();
        if !path.is_closed() {
            return None;
        }
        let mut points: Vec<(f64, f64)> = path
            .flatten(0.2)
            .into_iter()
            .map(|point| (point.x, point.y))
            .collect();
        if points.len() > 1 {
            let first = points[0];
            let last = points[points.len() - 1];
            if (first.0 - last.0).abs() <= 1e-9 && (first.1 - last.1).abs() <= 1e-9 {
                points.pop();
            }
        }
        if points.len() < 3 { None } else { Some(points) }
    }

    /// Selected object indices, in document order.
    pub(crate) fn selected_indices(&self) -> Vec<usize> {
        self.document
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| self.selection.contains(&object.id))
            .map(|(index, _)| index)
            .collect()
    }

    pub(crate) fn ensure_editable(&self, index: usize) -> std::result::Result<(), String> {
        let object = &self.document.objects[index];
        if object.locked {
            return Err(format!("'{}' is locked", object.name));
        }
        if self.layer_locked(&object.layer_id) {
            return Err(format!("the layer of '{}' is locked", object.name));
        }
        Ok(())
    }

    /// Combine exactly two closed shapes with a boolean operation.
    ///
    /// The earlier object in document order is the subject, so `Difference`
    /// subtracts the later (upper) object from the earlier one. One path object
    /// is created per resulting contour, keeping the subject's style, layer and
    /// operation; the two originals are removed.
    pub fn boolean_selection(
        &mut self,
        op: crate::geometry::BooleanOp,
    ) -> std::result::Result<usize, String> {
        use crate::geometry::boolean::{boolean_contours, polygon_area};

        let selected = self.selected_indices();
        if selected.len() != 2 {
            return Err("Select exactly two closed shapes".to_string());
        }
        let (first_index, second_index) = (selected[0], selected[1]);
        self.ensure_editable(first_index)?;
        self.ensure_editable(second_index)?;
        let subject =
            Self::closed_world_contour(&self.document.objects[first_index]).ok_or_else(|| {
                format!(
                    "'{}' is not a closed shape",
                    self.document.objects[first_index].name
                )
            })?;
        let clip =
            Self::closed_world_contour(&self.document.objects[second_index]).ok_or_else(|| {
                format!(
                    "'{}' is not a closed shape",
                    self.document.objects[second_index].name
                )
            })?;
        let mut contours = boolean_contours(op, &subject, &clip);
        if contours.is_empty() {
            return Err(format!("{} leaves no area", op.label()));
        }
        for contour in &mut contours {
            if polygon_area(contour) < 0.0 {
                contour.reverse();
            }
        }
        contours.sort_by(|left, right| {
            polygon_area(right)
                .partial_cmp(&polygon_area(left))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        self.record_action("Boolean");
        let template = self.document.objects[first_index].clone();
        self.document.objects.remove(second_index);
        self.document.objects.remove(first_index);
        let insert_at = first_index.min(self.document.objects.len());
        self.selection.clear();
        let paths: Vec<Path> = contours
            .iter()
            .map(|contour| Path::from_points(contour, true))
            .collect();
        let parents = crate::geometry::path::contour_parents_with_rule(&paths, true);
        let mut pieces = Vec::with_capacity(contours.len());
        for (index, contour) in contours.iter().enumerate() {
            let name = if contours.len() == 1 {
                format!("{} {}", op.label(), template.name)
            } else {
                format!("{} {} {}", op.label(), template.name, index + 1)
            };
            let mut object = Object::new(
                template.layer_id.clone(),
                Shape::Path(Path::from_points(contour, true)),
            )
            .with_style(template.style.clone());
            object.name = name;
            object.operation_id.clone_from(&template.operation_id);
            pieces.push(object);
        }
        for (index, parent) in parents.iter().enumerate() {
            if let Some(parent) = parent {
                pieces[index].hole_of = Some(pieces[*parent].id.clone());
            }
        }
        for (index, object) in pieces.into_iter().enumerate() {
            self.selection.add(object.id.clone());
            self.document.objects.insert(insert_at + index, object);
        }
        Ok(contours.len())
    }

    /// Union every selected closed shape into one or more paths.
    ///
    /// Unlike the two-shape boolean this accepts any number of shapes and
    /// merges overlapping parts pairwise until no pair overlaps. One path object
    /// is created per resulting contour, keeping the first object's style, layer
    /// and operation. Returns the number of contours and records one undo step.
    pub fn weld_selection(&mut self) -> std::result::Result<usize, String> {
        use crate::geometry::boolean::{BooleanOp, boolean_contours, polygon_area};

        let selected = self.selected_indices();
        if selected.len() < 2 {
            return Err("Select at least two closed shapes".to_string());
        }
        for &index in &selected {
            self.ensure_editable(index)?;
        }
        let mut parts: Vec<Vec<(f64, f64)>> = Vec::new();
        for &index in &selected {
            let contour =
                Self::closed_world_contour(&self.document.objects[index]).ok_or_else(|| {
                    format!(
                        "'{}' is not a closed shape",
                        self.document.objects[index].name
                    )
                })?;
            parts.push(contour);
        }
        loop {
            let mut merged = false;
            'search: for first in 0..parts.len() {
                for second in (first + 1)..parts.len() {
                    let area_first = polygon_area(&parts[first]);
                    let area_second = polygon_area(&parts[second]);
                    let union = boolean_contours(BooleanOp::Union, &parts[first], &parts[second]);
                    if union.is_empty() {
                        // The pair only touches in a way the boolean cannot
                        // split; leave both parts alone instead of losing them.
                        continue;
                    }
                    let union_area: f64 = union.iter().map(|contour| polygon_area(contour)).sum();
                    if union_area < area_first + area_second - 1e-6 {
                        parts.splice(first..=second, union);
                        merged = true;
                        break 'search;
                    }
                }
            }
            if !merged {
                break;
            }
        }
        for contour in &mut parts {
            if polygon_area(contour) < 0.0 {
                contour.reverse();
            }
        }
        parts.sort_by(|left, right| {
            polygon_area(right)
                .partial_cmp(&polygon_area(left))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        self.record_action("Weld");
        let template = self.document.objects[selected[0]].clone();
        let insert_at = selected[0];
        for &index in selected.iter().rev() {
            self.document.objects.remove(index);
        }
        let insert_at = insert_at.min(self.document.objects.len());
        self.selection.clear();
        for (index, contour) in parts.iter().enumerate() {
            let name = if parts.len() == 1 {
                format!("Weld {}", template.name)
            } else {
                format!("Weld {} {}", template.name, index + 1)
            };
            let mut object = Object::new(
                template.layer_id.clone(),
                Shape::Path(Path::from_points(contour, true)),
            )
            .with_style(template.style.clone());
            object.name = name;
            object.operation_id.clone_from(&template.operation_id);
            self.selection.add(object.id.clone());
            self.document.objects.insert(insert_at + index, object);
        }
        Ok(parts.len())
    }

    /// Outline of an object flattened to straight segments, if it has geometry.
    fn outline_segments(object: &Object) -> Vec<crate::geometry::Segment> {
        let points = object.world_path().flatten(0.2);
        points
            .windows(2)
            .filter_map(|pair| {
                let (from, to) = (pair[0], pair[1]);
                if from.distance(to) <= 1e-9 {
                    None
                } else {
                    Some(crate::geometry::Segment {
                        x1: from.x,
                        y1: from.y,
                        x2: to.x,
                        y2: to.y,
                    })
                }
            })
            .collect()
    }

    /// Geometry signature used to find duplicates: closed flag plus every
    /// flattened point, in order.
    fn outline_signature(object: &Object) -> Option<(bool, Vec<(f64, f64)>)> {
        let path = object.world_path();
        let points: Vec<(f64, f64)> = path
            .flatten(0.1)
            .into_iter()
            .map(|point| (point.x, point.y))
            .collect();
        if points.len() < 2 {
            return None;
        }
        Some((path.closed, points))
    }

    fn same_signature(
        first: &(bool, Vec<(f64, f64)>),
        second: &(bool, Vec<(f64, f64)>),
        tolerance: f64,
    ) -> bool {
        first.0 == second.0
            && first.1.len() == second.1.len()
            && first
                .1
                .iter()
                .zip(&second.1)
                .all(|(a, b)| (a.0 - b.0).abs() <= tolerance && (a.1 - b.1).abs() <= tolerance)
    }

    /// Groups of objects whose outlines are identical.
    ///
    /// Outlines are compared by their flattened world points in order, so two
    /// copies of the same shape are detected while a shape drawn with a
    /// different start point or direction is not. Objects without vector
    /// geometry are ignored.
    pub fn duplicate_groups(&self) -> Vec<Vec<String>> {
        type Signature = (bool, Vec<(f64, f64)>);

        let signatures: Vec<Option<Signature>> = self
            .document
            .objects
            .iter()
            .map(Self::outline_signature)
            .collect();
        let mut assigned = vec![false; signatures.len()];
        let mut groups = Vec::new();
        for index in 0..signatures.len() {
            if assigned[index] {
                continue;
            }
            let Some(signature) = &signatures[index] else {
                continue;
            };
            let mut group = vec![self.document.objects[index].id.clone()];
            for (other, other_signature) in signatures.iter().enumerate().skip(index + 1) {
                if assigned[other] {
                    continue;
                }
                let Some(other_signature) = other_signature else {
                    continue;
                };
                if Self::same_signature(signature, other_signature, 1e-6) {
                    assigned[other] = true;
                    group.push(self.document.objects[other].id.clone());
                }
            }
            if group.len() > 1 {
                assigned[index] = true;
                groups.push(group);
            }
        }
        groups
    }

    /// Remove duplicate outlines, keeping the first object of each group.
    ///
    /// Locked objects are never removed. Returns how many objects were removed.
    pub fn remove_duplicates(&mut self) -> usize {
        let mut remove = Vec::new();
        for group in self.duplicate_groups() {
            let mut kept = false;
            for id in group {
                let Some(object) = self.document.object(&id) else {
                    continue;
                };
                if object.locked {
                    continue;
                }
                if kept {
                    remove.push(id);
                } else {
                    kept = true;
                }
            }
        }
        if remove.is_empty() {
            return 0;
        }
        self.record_action("Remove duplicates");
        let count = remove.len();
        self.selection.clear();
        for id in remove {
            self.selection.remove(&id);
            self.document.remove_object(&id);
        }
        count
    }

    /// Every intersection between the outlines of the relevant objects.
    ///
    /// The selected objects are examined when at least two are selected;
    /// otherwise the whole document is. Intersections closer than 0.001 mm
    /// between the same pair of objects are reported once.
    pub fn intersections(&self) -> Vec<PathIntersection> {
        use crate::geometry::intersection::segment_crossing_point;

        let indices = if self.selection.len() >= 2 {
            self.selected_indices()
        } else {
            (0..self.document.objects.len()).collect()
        };
        let segments: Vec<(usize, Vec<crate::geometry::Segment>)> = indices
            .iter()
            .map(|index| {
                (
                    *index,
                    Self::outline_segments(&self.document.objects[*index]),
                )
            })
            .filter(|(_, segments)| !segments.is_empty())
            .collect();
        let mut found = Vec::new();
        for (position, (first_index, first)) in segments.iter().enumerate() {
            for (second_index, second) in segments.iter().skip(position + 1) {
                let mut points: Vec<Point2> = Vec::new();
                for a in first {
                    for b in second {
                        let Some((x, y)) = segment_crossing_point(a, b) else {
                            continue;
                        };
                        let point = Point2::new(x, y);
                        if points
                            .iter()
                            .all(|existing| existing.distance(point) > 1e-3)
                        {
                            points.push(point);
                        }
                    }
                }
                for point in points {
                    found.push(PathIntersection {
                        first: self.document.objects[*first_index].id.clone(),
                        second: self.document.objects[*second_index].id.clone(),
                        point,
                    });
                }
            }
        }
        found
    }

    /// The contours that reproduce an object's stroke, or an error naming why
    /// it cannot be outlined.
    fn stroke_contours(object: &Object) -> std::result::Result<Vec<OutlineContour>, String> {
        use crate::geometry::boolean::polygon_area;
        use crate::geometry::offset::{offset_collapsed, offset_polygon_miter, offset_polyline};

        let width = object.style.stroke_width_mm;
        if !width.is_finite() || width <= 0.0 {
            return Err(format!("'{}' has no stroke width", object.name));
        }
        let path = object.world_path();
        if path.is_empty() {
            return Err(format!("'{}' has no vector outline", object.name));
        }
        let half = width / 2.0;
        let mut contours = Vec::new();
        if path.closed {
            let mut contour: Vec<(f64, f64)> = path
                .flatten(0.2)
                .into_iter()
                .map(|point| (point.x, point.y))
                .collect();
            if contour.len() > 1 {
                let first = contour[0];
                let last = contour[contour.len() - 1];
                if (first.0 - last.0).abs() <= 1e-9 && (first.1 - last.1).abs() <= 1e-9 {
                    contour.pop();
                }
            }
            if polygon_area(&contour) < 0.0 {
                contour.reverse();
            }
            let outer = offset_polygon_miter(&contour, half);
            if outer.len() >= 3 {
                contours.push((outer, true));
            }
            let inner = offset_polygon_miter(&contour, -half);
            if inner.len() >= 3
                && !offset_collapsed(&contour, &inner, -half)
                && polygon_area(&inner) > 1e-9
            {
                contours.push((inner, true));
            }
        } else {
            let points: Vec<(f64, f64)> = path
                .flatten(0.2)
                .into_iter()
                .map(|point| (point.x, point.y))
                .collect();
            if points.len() >= 2 {
                contours.push((offset_polyline(&points, half), false));
                contours.push((offset_polyline(&points, -half), false));
            }
        }
        if contours.is_empty() {
            return Err(format!("'{}' is too thin to outline", object.name));
        }
        Ok(contours)
    }

    /// Cut objects where they cross the last selected closed shape and drop the
    /// parts inside it.
    ///
    /// The last selected object is the trimmer and is left unchanged. Every other
    /// selected object is split at the crossings; kept pieces become separate
    /// paths, and an object that lies entirely inside is removed. Returns how
    /// many objects were changed.
    pub fn trim_selection(&mut self) -> std::result::Result<usize, String> {
        use crate::geometry::boolean::{point_in_polygon, split_polyline};

        let indices = self.selected_indices();
        if indices.len() < 2 {
            return Err("Select the shapes to trim and a closed trimmer".to_string());
        }
        let trimmer_id = self
            .selection
            .ids()
            .last()
            .cloned()
            .ok_or_else(|| "Select the shapes to trim and a closed trimmer".to_string())?;
        let trimmer_index = self
            .document
            .objects
            .iter()
            .position(|object| object.id == trimmer_id)
            .ok_or_else(|| format!("unknown trimmer: {trimmer_id}"))?;
        let targets: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|index| *index != trimmer_index)
            .collect();
        let trimmer = Self::closed_world_contour(&self.document.objects[trimmer_index])
            .ok_or_else(|| {
                format!(
                    "'{}' is not a closed trimmer",
                    self.document.objects[trimmer_index].name
                )
            })?;
        let mut plans: Vec<Trimmed> = Vec::new();
        let mut changed = 0;
        for index in targets {
            self.ensure_editable(index)?;
            let object = &self.document.objects[index];
            let path = object.world_path();
            if path.is_empty() {
                continue;
            }
            let points: Vec<(f64, f64)> = path
                .flatten(0.2)
                .into_iter()
                .map(|point| (point.x, point.y))
                .collect();
            let pieces = split_polyline(&points, path.closed, &trimmer);
            let uncut = pieces.len() == 1;
            let mut kept = Vec::new();
            let mut removed = false;
            for piece in pieces {
                if piece.len() < 2 {
                    continue;
                }
                let middle = (piece.len() - 1) / 2;
                let mid = (
                    f64::midpoint(piece[middle].0, piece[middle + 1].0),
                    f64::midpoint(piece[middle].1, piece[middle + 1].1),
                );
                if point_in_polygon(mid.0, mid.1, &trimmer) {
                    removed = true;
                } else {
                    kept.push(piece);
                }
            }
            if removed {
                changed += 1;
            }
            plans.push(Trimmed {
                index,
                pieces: kept,
                closed: path.closed && uncut,
            });
        }
        if changed == 0 {
            return Err("Nothing crosses the trimmer".to_string());
        }

        self.record_action("Trim");
        self.selection.clear();
        let mut objects = Vec::with_capacity(self.document.objects.len());
        let mut plan = plans.into_iter().peekable();
        for (index, object) in self.document.objects.iter().enumerate() {
            let Some(entry) = plan.next_if(|entry| entry.index == index) else {
                objects.push(object.clone());
                continue;
            };
            for (position, points) in entry.pieces.iter().enumerate() {
                let mut piece = object.clone();
                piece.id = uuid::Uuid::new_v4().to_string();
                piece.shape = Shape::Path(Path::from_points(points, entry.closed));
                piece.transform = Transform2::identity();
                piece.name = format!("{} part {}", object.name, position + 1);
                self.selection.add(piece.id.clone());
                objects.push(piece);
            }
        }
        self.document.objects = objects;
        Ok(changed)
    }

    /// Remove segments that two selected outlines share exactly.
    ///
    /// Only segments with the same two endpoints (in either direction) are
    /// compared; partially collinear overlaps are left alone and reported as
    /// unsupported. Remaining runs become open paths. Returns how many objects
    /// were changed.
    pub fn delete_overlapping_segments(&mut self) -> std::result::Result<usize, String> {
        fn same(a: (f64, f64), b: (f64, f64)) -> bool {
            (a.0 - b.0).abs() <= 1e-6 && (a.1 - b.1).abs() <= 1e-6
        }

        let indices = self.selected_indices();
        if indices.len() < 2 {
            return Err("Select at least two paths".to_string());
        }
        let mut segments: Vec<Vec<LineSegment>> = Vec::new();
        for index in &indices {
            self.ensure_editable(*index)?;
            let points: Vec<(f64, f64)> = self.document.objects[*index]
                .world_path()
                .flatten(0.2)
                .into_iter()
                .map(|point| (point.x, point.y))
                .collect();
            segments.push(points.windows(2).map(|pair| (pair[0], pair[1])).collect());
        }
        let mut remove: Vec<Vec<bool>> = segments
            .iter()
            .map(|list| vec![false; list.len()])
            .collect();
        let mut found = false;
        for first in 0..segments.len() {
            for second in first + 1..segments.len() {
                for (first_index, a) in segments[first].iter().enumerate() {
                    for (second_index, b) in segments[second].iter().enumerate() {
                        let equal = (same(a.0, b.0) && same(a.1, b.1))
                            || (same(a.0, b.1) && same(a.1, b.0));
                        if equal {
                            remove[first][first_index] = true;
                            remove[second][second_index] = true;
                            found = true;
                        }
                    }
                }
            }
        }
        if !found {
            return Err("No overlapping segments found".to_string());
        }

        self.record_action("Delete overlapping segments");
        self.selection.clear();
        let mut objects = Vec::with_capacity(self.document.objects.len());
        let mut changed = 0;
        for (index, object) in self.document.objects.iter().enumerate() {
            let Some(position) = indices.iter().position(|selected| *selected == index) else {
                objects.push(object.clone());
                continue;
            };
            let list = &segments[position];
            let flags = &remove[position];
            let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();
            let mut current: Vec<(f64, f64)> = Vec::new();
            for (segment, gone) in list.iter().zip(flags) {
                if *gone {
                    if current.len() >= 2 {
                        runs.push(std::mem::take(&mut current));
                    } else {
                        current.clear();
                    }
                } else {
                    if current.is_empty() {
                        current.push(segment.0);
                    }
                    current.push(segment.1);
                }
            }
            if current.len() >= 2 {
                runs.push(current);
            }
            changed += 1;
            for (run_index, run) in runs.iter().enumerate() {
                let mut piece = object.clone();
                piece.id = uuid::Uuid::new_v4().to_string();
                piece.shape = Shape::Path(Path::from_points(run, false));
                piece.transform = Transform2::identity();
                piece.name = format!("{} part {}", object.name, run_index + 1);
                self.selection.add(piece.id.clone());
                objects.push(piece);
            }
        }
        self.document.objects = objects;
        Ok(changed)
    }

    /// Replace each selected stroke by the outlines of its width.
    ///
    /// A closed shape becomes an outer and an inner contour, so cutting both
    /// reproduces the painted stroke; an open path becomes two offset polylines.
    /// The new paths keep the original style and remove the source object.
    /// Returns the number of contours created.
    pub fn outline_selection(&mut self) -> std::result::Result<usize, String> {
        let targets = self.selected_indices();
        if targets.is_empty() {
            return Err("Select at least one object".to_string());
        }
        let mut outlined: Vec<Outlined> = Vec::new();
        for index in targets {
            self.ensure_editable(index)?;
            let contours = Self::stroke_contours(&self.document.objects[index])?;
            outlined.push(Outlined { index, contours });
        }
        let created: usize = outlined.iter().map(|entry| entry.contours.len()).sum();
        self.record_action("Outline stroke");
        self.selection.clear();
        let mut templates: Vec<(usize, Object, Vec<OutlineContour>)> = outlined
            .into_iter()
            .map(|entry| {
                (
                    entry.index,
                    self.document.objects[entry.index].clone(),
                    entry.contours,
                )
            })
            .collect();
        let mut removed: Vec<usize> = templates.iter().map(|(index, _, _)| *index).collect();
        removed.sort_unstable();
        removed.reverse();
        for index in removed {
            self.document.objects.remove(index);
        }
        for (index, template, contours) in templates.drain(..) {
            let insert_at = index.min(self.document.objects.len());
            for (position, (points, closed)) in contours.into_iter().enumerate() {
                let mut object = Object::new(
                    template.layer_id.clone(),
                    Shape::Path(Path::from_points(&points, closed)),
                )
                .with_style(template.style.clone());
                object.name = format!("{} outline {}", template.name, position + 1);
                object.operation_id.clone_from(&template.operation_id);
                self.selection.add(object.id.clone());
                self.document.objects.insert(insert_at + position, object);
            }
        }
        Ok(created)
    }

    /// Join the selected open paths into one path, welding the nearest ends.
    ///
    /// Paths are appended in nearest-neighbour order and reversed when that
    /// makes the connection shorter. A straight segment closes the gap between
    /// two ends; the result keeps the first path's style, layer and operation.
    pub fn join_paths(&mut self) -> std::result::Result<String, String> {
        let indices = self.selected_indices();
        let mut paths: Vec<Path> = Vec::new();
        for index in &indices {
            self.ensure_editable(*index)?;
            let object = &self.document.objects[*index];
            match &object.shape {
                Shape::Path(path) if !path.closed => paths.push(object.world_path()),
                Shape::Path(_) => return Err(format!("'{}' is already closed", object.name)),
                _ => return Err(format!("'{}' is not a path", object.name)),
            }
        }
        if paths.len() < 2 {
            return Err("Select at least two open paths".to_string());
        }
        let first_index = indices[0];
        let mut joined = paths.remove(0);
        while !paths.is_empty() {
            let Some(end) = joined.last_point() else {
                break;
            };
            let mut best = 0;
            let mut best_reversed = false;
            let mut best_distance = f64::INFINITY;
            for (candidate, path) in paths.iter().enumerate() {
                if let Some(start) = path.start_point() {
                    let distance = end.distance(start);
                    if distance < best_distance {
                        best_distance = distance;
                        best = candidate;
                        best_reversed = false;
                    }
                }
                if let Some(finish) = path.last_point() {
                    let distance = end.distance(finish);
                    if distance < best_distance {
                        best_distance = distance;
                        best = candidate;
                        best_reversed = true;
                    }
                }
            }
            let mut path = paths.remove(best);
            if best_reversed {
                path.reverse();
            }
            if let Some(start) = path.start_point() {
                if end.distance(start) > 1e-9 {
                    joined.push(Segment::Line {
                        from: end,
                        to: start,
                    });
                }
            }
            joined.append(&path);
        }

        self.record_action("Join paths");
        let template = self.document.objects[first_index].clone();
        let mut insert_at = indices[0];
        for index in indices.iter().rev() {
            self.document.objects.remove(*index);
            insert_at = *index;
        }
        let mut object = Object::new(template.layer_id.clone(), Shape::Path(joined))
            .with_style(template.style.clone());
        object.name = "Joined Path".to_string();
        object.operation_id.clone_from(&template.operation_id);
        let id = object.id.clone();
        self.document.objects.insert(insert_at, object);
        self.selection.clear();
        self.selection.add(id.clone());
        Ok(id)
    }

    /// Mark every selected open path as closed.
    pub fn close_paths(&mut self) -> std::result::Result<usize, String> {
        let targets = self.selected_indices();
        if targets.is_empty() {
            return Err("Select at least one open path".to_string());
        }
        let mut closable = Vec::new();
        for index in targets {
            self.ensure_editable(index)?;
            if let Shape::Path(path) = &self.document.objects[index].shape {
                if !path.closed && path.segments.len() >= 2 {
                    closable.push(index);
                }
            }
        }
        if closable.is_empty() {
            return Err("No open paths selected".to_string());
        }
        self.record_action("Close paths");
        let count = closable.len();
        for index in closable {
            if let Shape::Path(path) = &mut self.document.objects[index].shape {
                path.close();
            }
        }
        Ok(count)
    }

    /// Offset every selected closed shape by `distance` millimetres.
    ///
    /// Positive values expand the outline and negative values contract it. A
    /// shape that collapses is removed. Returns the number of shapes that kept a
    /// valid outline; the document is left untouched when every shape would
    /// collapse.
    pub fn offset_selection(&mut self, distance: f64) -> std::result::Result<usize, String> {
        type OffsetUpdate = (usize, Vec<(f64, f64)>, bool);

        use crate::geometry::boolean::polygon_area;
        use crate::geometry::offset::{offset_collapsed, offset_polygon_miter};

        if !distance.is_finite() || distance == 0.0 {
            return Err("Offset distance must be a non-zero number".to_string());
        }
        let targets = self.selected_indices();
        if targets.is_empty() {
            return Err("Select at least one closed shape".to_string());
        }
        let mut updates: Vec<OffsetUpdate> = Vec::new();
        let mut valid = 0;
        for index in targets {
            self.ensure_editable(index)?;
            let mut contour = Self::closed_world_contour(&self.document.objects[index])
                .ok_or_else(|| {
                    format!(
                        "'{}' is not a closed shape",
                        self.document.objects[index].name
                    )
                })?;
            if polygon_area(&contour) < 0.0 {
                contour.reverse();
            }
            let result = offset_polygon_miter(&contour, distance);
            let collapsed = offset_collapsed(&contour, &result, distance);
            if !collapsed {
                valid += 1;
            }
            updates.push((index, result, collapsed));
        }
        if valid == 0 {
            return Err("The offset is too large; no shape would remain".to_string());
        }

        self.record_action("Offset");
        let mut removed = Vec::new();
        for (index, points, collapsed) in &updates {
            if *collapsed {
                removed.push(*index);
                continue;
            }
            let object = &mut self.document.objects[*index];
            object.shape = Shape::Path(Path::from_points(points, true));
            object.transform = Transform2::identity();
        }
        removed.sort_unstable_by(|left, right| right.cmp(left));
        for index in removed {
            let object = self.document.objects.remove(index);
            self.selection.remove(&object.id);
        }
        Ok(valid)
    }

    pub fn object_at(&self, point: Point2, tolerance_mm: f64) -> Option<String> {
        for object in self.document.objects.iter().rev() {
            if !object.visible || object.locked {
                continue;
            }
            if self
                .array_edit
                .as_deref()
                .is_some_and(|id| object.array_id.as_deref() == Some(id))
            {
                continue;
            }
            if let Some(layer) = self.document.layer(&object.layer_id) {
                if !layer.visible || layer.locked {
                    continue;
                }
            }
            if Self::object_hit(object, point, tolerance_mm) {
                return Some(object.id.clone());
            }
        }
        None
    }

    fn object_hit(object: &Object, point: Point2, tolerance_mm: f64) -> bool {
        let Some((min, max)) = object.bounds() else {
            return false;
        };
        if point.x < min.x - tolerance_mm
            || point.x > max.x + tolerance_mm
            || point.y < min.y - tolerance_mm
            || point.y > max.y + tolerance_mm
        {
            return false;
        }
        match &object.shape {
            Shape::Text(_) | Shape::Image(_) => true,
            _ => {
                let path = object.world_path();
                let points = path.flatten(0.25);
                if points.len() < 2 {
                    return false;
                }
                let mut closest = f64::INFINITY;
                for pair in points.windows(2) {
                    closest = closest.min(distance_point_to_segment(
                        point.x, point.y, pair[0].x, pair[0].y, pair[1].x, pair[1].y,
                    ));
                }
                if closest <= tolerance_mm {
                    return true;
                }
                // Filled shapes are selectable anywhere inside their outline.
                object.style.fill.is_some() && point_in_polygon(point, &points)
            }
        }
    }

    pub fn select_at(
        &mut self,
        point: Point2,
        additive: bool,
        tolerance_mm: f64,
    ) -> Option<String> {
        let hit = self.object_at(point, tolerance_mm);
        let members = |editor: &Self, id: &str| -> Vec<String> {
            if let Some(array_id) = editor.array_for_object(id) {
                return editor
                    .document
                    .array_members(&array_id)
                    .into_iter()
                    .map(|object| object.id.clone())
                    .collect();
            }
            if editor.select_whole_group {
                editor
                    .group_members(id)
                    .unwrap_or_else(|| vec![id.to_string()])
            } else {
                vec![id.to_string()]
            }
        };
        match hit.clone() {
            Some(id) if additive => {
                for member in members(self, &id) {
                    self.selection.toggle(member);
                }
                Some(id)
            }
            Some(id) => {
                self.selection.clear();
                for member in members(self, &id) {
                    self.selection.add(member);
                }
                Some(id)
            }
            None => {
                if !additive {
                    self.selection.clear();
                }
                None
            }
        }
    }

    /// All objects sharing the object's group, or `None` when it is not grouped.
    pub fn group_members(&self, object_id: &str) -> Option<Vec<String>> {
        let group = self.document.object(object_id)?.group_id.clone()?;
        let members: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| object.group_id.as_deref() == Some(group.as_str()))
            .map(|object| object.id.clone())
            .collect();
        (members.len() > 1).then_some(members)
    }

    /// Group the selection under a new identifier.
    pub fn group_selection(&mut self) -> bool {
        if self.selection.len() < 2 {
            return false;
        }
        self.record_action("Group");
        let group = uuid::Uuid::new_v4().to_string();
        let ids = self.selection.ids().to_vec();
        for id in ids {
            if let Some(object) = self.document.object_mut(&id) {
                object.group_id = Some(group.clone());
            }
        }
        true
    }

    /// Remove the group identifier from every selected object.
    pub fn ungroup_selection(&mut self) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        let grouped = self.selection.ids().iter().any(|id| {
            self.document
                .object(id)
                .is_some_and(|object| object.group_id.is_some())
        });
        if !grouped {
            return false;
        }
        self.record_action("Ungroup");
        let ids = self.selection.ids().to_vec();
        for id in ids {
            if let Some(object) = self.document.object_mut(&id) {
                object.group_id = None;
            }
        }
        true
    }

    pub fn select_all(&mut self) {
        self.selection.clear();
        for object in &self.document.objects {
            if object.visible
                && !object.locked
                && self
                    .document
                    .layer(&object.layer_id)
                    .is_none_or(|layer| layer.visible && !layer.locked)
            {
                self.selection.add(object.id.clone());
            }
        }
    }

    /// Add every visible, unlocked object whose outline lies inside the single
    /// selected closed shape.
    ///
    /// The container stays selected, so the result can be grouped, moved or cut
    /// as one. Returns how many objects were added.
    pub fn select_contained_shapes(&mut self) -> usize {
        use crate::geometry::boolean::point_in_polygon;

        let ids = self.selection.ids().to_vec();
        if ids.len() != 1 {
            return 0;
        }
        let container_id = ids[0].clone();
        let Some(outer_shape) = self.document.object(&container_id) else {
            return 0;
        };
        let Some(outline) = Self::closed_world_contour(outer_shape) else {
            return 0;
        };
        let inside_ids: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| object.id != container_id)
            .filter(|object| object.visible && !object.locked)
            .filter(|object| {
                self.document
                    .layer(&object.layer_id)
                    .is_none_or(|layer| layer.visible && !layer.locked)
            })
            .filter(|object| {
                let path = object.world_path();
                if path.is_empty() {
                    return false;
                }
                let points = path.flatten(0.2);
                !points.is_empty()
                    && points
                        .iter()
                        .all(|point| point_in_polygon(point.x, point.y, &outline))
            })
            .map(|object| object.id.clone())
            .collect();
        for id in &inside_ids {
            self.selection.add(id.clone());
        }
        inside_ids.len()
    }

    /// Select every visible, unlocked object whose outline is open.
    ///
    /// Rectangles and ellipses are closed by construction, and text and images
    /// have no outline yet, so only open paths match.
    pub fn select_open_shapes(&mut self) {
        self.selection.clear();
        for object in &self.document.objects {
            if !object.visible || object.locked {
                continue;
            }
            if self
                .document
                .layer(&object.layer_id)
                .is_some_and(|layer| !layer.visible || layer.locked)
            {
                continue;
            }
            let path = object.shape.to_path();
            if !path.is_empty() && !path.is_closed() {
                self.selection.add(object.id.clone());
            }
        }
    }

    /// Select every selectable object whose bounds intersect `rect`.
    pub fn select_in_rect(&mut self, rect: (Point2, Point2), additive: bool) {
        if !additive {
            self.selection.clear();
        }
        for object in &self.document.objects {
            if !object.visible || object.locked {
                continue;
            }
            if self
                .document
                .layer(&object.layer_id)
                .is_some_and(|layer| !layer.visible || layer.locked)
            {
                continue;
            }
            let Some((min, max)) = object.bounds() else {
                continue;
            };
            let intersects =
                min.x <= rect.1.x && max.x >= rect.0.x && min.y <= rect.1.y && max.y >= rect.0.y;
            if intersects {
                self.selection.add(object.id.clone());
            }
        }
    }

    pub fn move_selection(&mut self, dx: f64, dy: f64) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        for id in self.selection.ids().to_vec() {
            let Some(layer_id) = self
                .document
                .object(&id)
                .map(|object| object.layer_id.clone())
            else {
                continue;
            };
            let layer_locked = self
                .document
                .layer(&layer_id)
                .is_some_and(|layer| layer.locked);
            if layer_locked {
                continue;
            }
            if let Some(object) = self.document.object_mut(&id) {
                if object.locked || !object.visible {
                    continue;
                }
                object.translate(dx, dy);
            }
        }
    }

    /// Set the corner radius of every selected rectangle, in millimetres.
    ///
    /// The value is clamped to half the smaller side so the stored radius always
    /// matches what is drawn. Returns how many rectangles changed and records
    /// one undo step.
    pub fn set_corner_radius(&mut self, radius: f64) -> usize {
        let targets: Vec<usize> = self
            .selected_indices()
            .into_iter()
            .filter(|index| matches!(self.document.objects[*index].shape, Shape::Rect { .. }))
            .collect();
        if targets.is_empty() {
            return 0;
        }
        self.record_action("Corner radius");
        for index in &targets {
            if let Shape::Rect {
                width,
                height,
                corner_radius,
            } = &mut self.document.objects[*index].shape
            {
                *corner_radius = radius.max(0.0).min(width.min(*height) / 2.0);
            }
        }
        targets.len()
    }

    /// Round one corner of the selected rectangle or path.
    ///
    /// The clicked point is in world coordinates; the nearest corner within
    /// `tolerance` is rounded with a cubic arc and the shape becomes a path.
    pub fn round_corner_at(&mut self, point: Point2, tolerance: f64, radius: f64) -> bool {
        let ids = self.selection.ids().to_vec();
        self.round_corner_on(&ids, point, tolerance, radius)
    }

    /// Round the nearest corner or path point of any drawing at `point`.
    ///
    /// The selected objects are tried first, then every other object from the
    /// topmost down, so the Radius button works without a prior selection.
    pub fn round_corner_anywhere(&mut self, point: Point2, tolerance: f64, radius: f64) -> bool {
        let mut ids = self.selection.ids().to_vec();
        for object in self.document.objects.iter().rev() {
            if !ids.contains(&object.id) {
                ids.push(object.id.clone());
            }
        }
        self.round_corner_on(&ids, point, tolerance, radius)
    }

    fn round_corner_on(
        &mut self,
        ids: &[String],
        point: Point2,
        tolerance: f64,
        radius: f64,
    ) -> bool {
        if radius <= 1e-9 || !radius.is_finite() {
            return false;
        }
        for id in ids {
            let Some(object) = self.document.object(id) else {
                continue;
            };
            if object.locked {
                continue;
            }
            let Some(inverse) = object.transform.invert() else {
                continue;
            };
            let scale = f64::midpoint(
                object.transform.a.hypot(object.transform.b),
                object.transform.c.hypot(object.transform.d),
            )
            .max(1e-9);
            let local = inverse.apply(point);
            let local_tolerance = tolerance / scale;
            let rounded = match &object.shape {
                Shape::Rect { width, height, .. } => {
                    let points = [
                        Point2::origin(),
                        Point2::new(*width, 0.0),
                        Point2::new(*width, *height),
                        Point2::new(0.0, *height),
                    ];
                    nearest_corner(&points, local, local_tolerance)
                        .and_then(|index| rounded_polygon_corner(&points, true, index, radius))
                }
                Shape::Path(path) => {
                    let mut vertices: Vec<Point2> =
                        path.segments.iter().map(Segment::start).collect();
                    if !path.closed
                        && let Some(last) = path.segments.last()
                    {
                        vertices.push(last.end());
                    }
                    nearest_corner(&vertices, local, local_tolerance)
                        .and_then(|index| round_path_corner(path, index, radius))
                }
                _ => None,
            };
            let Some(rounded) = rounded else {
                continue;
            };
            self.record_action("Corner radius");
            if let Some(object) = self.document.object_mut(id) {
                object.shape = Shape::Path(rounded);
            }
            return true;
        }
        false
    }

    /// Fillet all corners of selected shapes with the given radius.
    ///
    /// Rectangles and closed/open polylines (line segments) are supported.
    /// Returns `Err` when radius is invalid or larger than a side at any corner.
    pub fn fillet_selection(&mut self, radius: f64) -> std::result::Result<usize, String> {
        if !radius.is_finite() || radius <= 1e-9 {
            return Err("fillet radius must be greater than zero".to_string());
        }
        let ids = self.selection.ids().to_vec();
        if ids.is_empty() {
            return Err("no selection".to_string());
        }
        // validate first
        for id in &ids {
            let Some(object) = self.document.object(id) else {
                continue;
            };
            if object.locked {
                continue;
            }
            match &object.shape {
                Shape::Rect { width, height, .. } => {
                    let max_r = width.min(*height) / 2.0;
                    if radius > max_r + 1e-9 {
                        return Err("fillet radius is larger than a side".to_string());
                    }
                }
                Shape::Path(path) => {
                    fillet_all_path_corners(path, radius)?;
                }
                _ => {}
            }
        }
        self.record_action("Fillet corners");
        let mut changed = 0usize;
        for id in ids {
            let Some(object) = self.document.object_mut(&id) else {
                continue;
            };
            if object.locked {
                continue;
            }
            let new_shape = match &object.shape {
                Shape::Rect { width, height, .. } => {
                    let mut rounded = Path::new();
                    rounded.closed = true;
                    let width_mm = *width;
                    let height_mm = *height;
                    let corner = radius.min(width_mm.min(height_mm) / 2.0);
                    let kappa = CORNER_K * corner;
                    let p0 = Point2::new(corner, 0.0);
                    let p1 = Point2::new(width_mm - corner, 0.0);
                    let p2 = Point2::new(width_mm, corner);
                    let p3 = Point2::new(width_mm, height_mm - corner);
                    let p4 = Point2::new(width_mm - corner, height_mm);
                    let p5 = Point2::new(corner, height_mm);
                    let p6 = Point2::new(0.0, height_mm - corner);
                    let p7 = Point2::new(0.0, corner);
                    rounded.push(Segment::Line { from: p0, to: p1 });
                    rounded.push(Segment::Cubic(crate::geometry::CubicBezier {
                        p0: p1,
                        p1: Point2::new(width_mm - corner + kappa, 0.0),
                        p2: Point2::new(width_mm, corner - kappa),
                        p3: p2,
                    }));
                    rounded.push(Segment::Line { from: p2, to: p3 });
                    rounded.push(Segment::Cubic(crate::geometry::CubicBezier {
                        p0: p3,
                        p1: Point2::new(width_mm, height_mm - corner + kappa),
                        p2: Point2::new(width_mm - corner + kappa, height_mm),
                        p3: p4,
                    }));
                    rounded.push(Segment::Line { from: p4, to: p5 });
                    rounded.push(Segment::Cubic(crate::geometry::CubicBezier {
                        p0: p5,
                        p1: Point2::new(corner - kappa, height_mm),
                        p2: Point2::new(0.0, height_mm - corner + kappa),
                        p3: p6,
                    }));
                    rounded.push(Segment::Line { from: p6, to: p7 });
                    rounded.push(Segment::Cubic(crate::geometry::CubicBezier {
                        p0: p7,
                        p1: Point2::new(0.0, corner - kappa),
                        p2: Point2::new(corner - kappa, 0.0),
                        p3: p0,
                    }));
                    Some(Shape::Path(rounded))
                }
                Shape::Path(path) => fillet_all_path_corners(path, radius).ok().map(Shape::Path),
                _ => None,
            };
            if let Some(shape) = new_shape {
                object.shape = shape;
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Replace rectangles and ellipses in the selection with their path form.
    ///
    /// The transform and style stay with the object, so the drawing does not
    /// move. Paths, text and images are left alone. Returns how many objects
    /// changed and records one undo step.
    pub fn convert_selection_to_paths(&mut self) -> usize {
        let convertible: Vec<usize> = self
            .selected_indices()
            .into_iter()
            .filter(|index| {
                matches!(
                    self.document.objects[*index].shape,
                    Shape::Rect { .. } | Shape::Ellipse { .. }
                )
            })
            .collect();
        if convertible.is_empty() {
            return 0;
        }
        self.record_action("Convert to path");
        for index in &convertible {
            let path = self.document.objects[*index].shape.to_path();
            self.document.objects[*index].shape = Shape::Path(path);
        }
        convertible.len()
    }

    /// Rasterize the selected objects into a bitmap image.
    ///
    /// The selection is rendered to a temporary PNG at the given DPI and replaced
    /// by one image object at the same bounds. Returns the new image object id.
    pub fn convert_selection_to_bitmap(&mut self, dpi: f64) -> Result<String> {
        if self.selection.is_empty() {
            return Err(crate::errors::BeamError::InvalidInput(
                "Select at least one object".to_string(),
            ));
        }
        if !dpi.is_finite() || !(10.0..=2400.0).contains(&dpi) {
            return Err(crate::errors::BeamError::InvalidInput(
                "DPI must be between 10 and 2400".to_string(),
            ));
        }
        let ids: Vec<String> = self.selection.ids().to_vec();
        let Some((min, max)) = self.selected_bounds() else {
            return Err(crate::errors::BeamError::InvalidInput(
                "The selection has no bounds".to_string(),
            ));
        };
        let width_mm = (max.x - min.x).max(1e-6);
        let height_mm = (max.y - min.y).max(1e-6);
        let mut temp_doc = self.document.clone();
        temp_doc
            .objects
            .retain(|o| ids.iter().any(|id| id == &o.id));
        // keep layers referenced
        let layer_ids: std::collections::HashSet<String> = temp_doc
            .objects
            .iter()
            .map(|o| o.layer_id.clone())
            .collect();
        temp_doc.layers.retain(|l| layer_ids.contains(&l.id));
        let options = crate::export::PngOptions {
            dpi,
            transparent: true,
            area: Some(crate::export::Area {
                x: min.x,
                y: min.y,
                width: width_mm,
                height: height_mm,
            }),
            allow_outside_page: true,
            ..crate::export::PngOptions::default()
        };
        let (pixels, width_px, height_px, _warnings) =
            crate::export::render_rgba(&temp_doc, &options)?;
        if width_px == 0 || height_px == 0 {
            return Err(crate::errors::BeamError::InvalidInput(
                "The rendered bitmap is empty".to_string(),
            ));
        }
        let dir = std::env::temp_dir();
        let name = format!("beamburin_bitmap_{}.png", uuid::Uuid::new_v4().simple());
        let out_path = dir.join(name);
        let img = image::RgbaImage::from_raw(width_px, height_px, pixels).ok_or_else(|| {
            crate::errors::BeamError::InvalidInput("Cannot create bitmap buffer".to_string())
        })?;
        img.save(&out_path).map_err(|e| {
            crate::errors::BeamError::InvalidInput(format!("Cannot write bitmap: {e}"))
        })?;
        let active_layer = self.active_layer_id.clone();
        let layer_id = self
            .document
            .objects
            .iter()
            .find(|o| ids.iter().any(|id| id == &o.id))
            .map_or(active_layer, |o| o.layer_id.clone());
        self.record_action("Convert to bitmap");
        // remove selected objects
        self.document
            .objects
            .retain(|o| !ids.iter().any(|id| id == &o.id));
        self.selection.clear();
        let img_obj = crate::objects::ImageObject::new(
            out_path.to_string_lossy().to_string(),
            width_px,
            height_px,
            dpi,
        );
        let mut object = Object::new(layer_id, Shape::Image(img_obj));
        object.name = "Bitmap".to_string();
        object.transform = Transform2::translate(min.x, min.y);
        let new_id = object.id.clone();
        self.document.add_object(object);
        self.selection.add(new_id.clone());
        Ok(new_id)
    }

    /// Change the selected objects/layer mode to `OutlineCutting` (cut).
    /// Returns number of operations changed.
    pub fn convert_selection_to_cut(&mut self) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        let ids: Vec<String> = self.selection.ids().to_vec();
        let mut layer_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        for obj in &self.document.objects {
            if ids.iter().any(|id| id == &obj.id) {
                layer_ids.insert(obj.layer_id.clone());
            }
        }
        if layer_ids.is_empty() {
            return 0;
        }
        self.record_action("Convert to cut");
        let mut changed = 0usize;
        for layer_id in layer_ids {
            let colour = self
                .document
                .layer(&layer_id)
                .map_or_else(|| "#000000".to_string(), |l| l.color.clone());
            let op_id = self.ensure_operation_for_colour(&colour);
            if let Some(op) = self.document.operations.iter_mut().find(|o| o.id == op_id) {
                if op.op_type != crate::operations::OperationType::OutlineCutting {
                    op.op_type = crate::operations::OperationType::OutlineCutting;
                    changed += 1;
                }
            }
            if let Some(layer) = self.document.layer_mut(&layer_id) {
                layer.operation_id = Some(op_id.clone());
            }
            for obj in &mut self.document.objects {
                if obj.layer_id == layer_id {
                    obj.operation_id = Some(op_id.clone());
                }
            }
        }
        changed
    }

    /// Re-read an image file after it changed on disk.
    ///
    /// The source dimensions follow the file; the preparation settings are
    /// kept, and a crop that no longer fits the new size is dropped. Records one
    /// undo step and returns the new pixel size.
    pub fn reload_image(&mut self, id: &str) -> std::result::Result<(u32, u32), String> {
        let path = {
            let object = self
                .document
                .object(id)
                .ok_or_else(|| "the image is missing".to_string())?;
            let Shape::Image(image) = &object.shape else {
                return Err("the object is not an image".to_string());
            };
            image.path.clone()
        };
        let (width, height) = crate::raster::image_dimensions(std::path::Path::new(&path))
            .map_err(|error| error.to_string())?;
        if width == 0 || height == 0 {
            return Err("the image has no pixels".to_string());
        }
        self.record_action("Reload image");
        if let Some(object) = self.document.object_mut(id) {
            if let Shape::Image(image) = &mut object.shape {
                image.width_px = width;
                image.height_px = height;
                if let Some(crop) = image.crop {
                    if crop.x >= width
                        || crop.y >= height
                        || crop.x + crop.width > width
                        || crop.y + crop.height > height
                    {
                        image.crop = None;
                    }
                }
            }
        }
        Ok((width, height))
    }

    /// Insert a Code 39 barcode as a group of bar rectangles.
    ///
    /// The bars use the active layer, colour and cut entry, are grouped so they
    /// move together, and the whole insertion is one undo step. Returns the
    /// number of bars.
    pub fn insert_barcode(
        &mut self,
        text: &str,
        module_mm: f64,
        height_mm: f64,
        label: bool,
    ) -> std::result::Result<usize, String> {
        let bars = crate::barcode::bars(text, module_mm, height_mm)?;
        let label_paths = if label {
            let width = crate::barcode::width_mm(text, module_mm)?;
            let size = (height_mm * 0.2).clamp(2.0, 12.0);
            let label_text = crate::objects::TextObject {
                content: text.trim().to_ascii_uppercase(),
                size,
                x: width / 2.0,
                y: -(size * 1.6),
                align: crate::objects::TextAlign::Center,
                ..crate::objects::TextObject::default()
            };
            crate::objects::text_to_paths(&label_text)
                .map_err(|error| format!("cannot outline the barcode text: {error}"))?
        } else {
            Vec::new()
        };
        if self.active_layer_id.is_empty() {
            self.active_layer_id = self
                .document
                .layers
                .first()
                .map(|layer| layer.id.clone())
                .ok_or_else(|| "the document has no layer".to_string())?;
        }
        let active = self.active_layer_id.clone();
        let layer = self
            .document
            .layer(&active)
            .ok_or_else(|| "the active layer is missing".to_string())?;
        if layer.locked || !layer.visible {
            return Err("the active layer is locked or hidden".to_string());
        }
        let colour = layer.color.clone();
        let layer_operation = layer
            .operation_id
            .clone()
            .filter(|id| self.document.operations.iter().any(|entry| entry.id == *id));
        let operation = layer_operation
            .or_else(|| self.operation_for_colour(&colour))
            .unwrap_or_else(|| self.ensure_operation_for_colour(&colour));
        if let Some(layer) = self.document.layer_mut(&active) {
            layer.operation_id = Some(operation.clone());
        }
        self.record_action("Insert barcode");
        let group = uuid::Uuid::new_v4().to_string();
        let mut ids = Vec::with_capacity(bars.len() + label_paths.len());
        for (x, width) in &bars {
            let mut object = Object::new(
                active.clone(),
                Shape::Rect {
                    width: *width,
                    height: height_mm,
                    corner_radius: 0.0,
                },
            )
            .with_transform(Transform2::translate(*x, 0.0));
            object.name = "Barcode bar".to_string();
            object.color = Some(colour.clone());
            object.operation_id = Some(operation.clone());
            object.group_id = Some(group.clone());
            ids.push(object.id.clone());
            self.document.add_object(object);
        }
        for path in label_paths {
            let mut object = Object::new(active.clone(), Shape::Path(path));
            object.name = "Barcode text".to_string();
            object.color = Some(colour.clone());
            object.operation_id = Some(operation.clone());
            object.group_id = Some(group.clone());
            ids.push(object.id.clone());
            self.document.add_object(object);
        }
        self.selection.clear();
        for id in &ids {
            self.selection.add(id.clone());
        }
        Ok(bars.len())
    }

    /// Move the selection so its bounding-box minimum corner is at (x, y).
    ///
    /// Records one undo step. Returns `false` when nothing is selected or the
    /// selection is already there.
    pub fn move_selection_to(&mut self, x: f64, y: f64) -> bool {
        let Some((min, _)) = self.selected_bounds() else {
            return false;
        };
        let dx = x - min.x;
        let dy = y - min.y;
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            return false;
        }
        self.record_action("Move to position");
        self.move_selection(dx, dy);
        true
    }

    /// Move the whole selection along one axis by `distance_mm`.
    ///
    /// Every movable selected object receives the same offset, so the relative
    /// distances inside the selection are unchanged. A negative distance moves
    /// towards the page origin. Records one undo step; returns `false` for an
    /// empty selection, a zero/non-finite distance or no movable objects.
    pub fn move_selection_together(
        &mut self,
        axis: super::alignment::MoveAxis,
        distance_mm: f64,
    ) -> bool {
        use super::alignment::MoveAxis;
        if !distance_mm.is_finite() || distance_mm.abs() < 1e-9 {
            return false;
        }
        let ids = self.selection.ids().to_vec();
        if ids.is_empty() {
            return false;
        }
        let movable: Vec<String> = ids
            .into_iter()
            .filter(|id| {
                self.document.object(id).is_some_and(|object| {
                    !object.locked
                        && object.visible
                        && !self
                            .document
                            .layer(&object.layer_id)
                            .is_some_and(|layer| layer.locked)
                })
            })
            .collect();
        if movable.is_empty() {
            return false;
        }
        let (dx, dy) = match axis {
            MoveAxis::Horizontal => (distance_mm, 0.0),
            MoveAxis::Vertical => (0.0, distance_mm),
        };
        self.record_action("Move selection together");
        for id in movable {
            if let Some(object) = self.document.object_mut(&id) {
                object.translate(dx, dy);
            }
        }
        true
    }

    /// Apply a transform around the selection centre.
    fn transform_selection(&mut self, transform: Transform2, action: &str) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        let Some((min, max)) = self.selected_bounds() else {
            return false;
        };
        let mode = self.transform_center;
        let page_center = Point2::new(self.document.width_mm / 2.0, self.document.height_mm / 2.0);
        let centre_for = move |min: Point2, max: Point2| match mode {
            TransformCenter::Page => page_center,
            TransformCenter::Selection | TransformCenter::Object => {
                Point2::new(f64::midpoint(min.x, max.x), f64::midpoint(min.y, max.y))
            }
        };
        let around = |center: Point2| {
            let moved = Transform2::translate(-center.x, -center.y);
            let back = Transform2::translate(center.x, center.y);
            back.compose(&transform.compose(&moved))
        };
        let combined = around(centre_for(min, max));
        self.record_action(action);
        let ids = self.selection.ids().to_vec();
        let mut changed = false;
        for id in ids {
            let layer_locked = self
                .document
                .object(&id)
                .and_then(|object| self.document.layer(&object.layer_id))
                .is_some_and(|layer| layer.locked);
            if layer_locked {
                continue;
            }
            let per_object = self
                .document
                .object(&id)
                .and_then(Object::bounds)
                .map(|(min, max)| around(centre_for(min, max)));
            if let Some(object) = self.document.object_mut(&id) {
                if object.locked {
                    continue;
                }
                let applied = match mode {
                    TransformCenter::Object => per_object.unwrap_or(combined),
                    _ => combined,
                };
                object.transform = applied.compose(&object.transform);
                changed = true;
            }
        }
        if changed {
            let arrays: Vec<String> = self
                .selection
                .ids()
                .iter()
                .filter_map(|id| self.array_for_object(id))
                .collect();
            for array_id in arrays {
                self.absorb_array_transform(&array_id, &combined);
            }
        }
        changed
    }

    /// Rotate the selection by `radians` around its centre.
    pub fn rotate_selection(&mut self, radians: f64) -> bool {
        self.transform_selection(Transform2::rotate(radians), "Rotate")
    }

    /// Scale the selection around its centre.
    pub fn scale_selection(&mut self, sx: f64, sy: f64) -> bool {
        if sx <= 0.0 || sy <= 0.0 {
            return false;
        }
        self.transform_selection(Transform2::scale(sx, sy), "Scale")
    }

    /// Mirror the selection around its centre.
    /// Scale the selection to an exact size around its centre.
    ///
    /// With `preserve_proportions` the smaller of the two factors is used on both
    /// axes, so the shape is not distorted.
    pub fn set_selection_size(
        &mut self,
        width: f64,
        height: f64,
        preserve_proportions: bool,
    ) -> bool {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return false;
        }
        let Some((min, max)) = self.selected_bounds() else {
            return false;
        };
        let current_width = max.x - min.x;
        let current_height = max.y - min.y;
        if current_width <= 1e-9 || current_height <= 1e-9 {
            return false;
        }
        let mut sx = width / current_width;
        let mut sy = height / current_height;
        if preserve_proportions {
            let factor = sx.min(sy);
            sx = factor;
            sy = factor;
        }
        self.transform_selection(Transform2::scale(sx, sy), "Resize")
    }

    /// Resize every other selected object to the width or height of the first.
    ///
    /// The first selected editable object is the reference. The others are
    /// scaled about their own centre on that axis, so their position and the
    /// other dimension stay put. Locked objects and objects on a locked layer
    /// are left alone. Returns `false` with fewer than two editable objects or
    /// when every object already matches.
    pub fn match_selection_size(&mut self, horizontal: bool) -> bool {
        let ids = self.selection.ids().to_vec();
        if ids.len() < 2 {
            return false;
        }
        let mut sizes: Vec<(String, Point2, f64)> = Vec::new();
        for id in &ids {
            let Some(object) = self.document.object(id) else {
                continue;
            };
            if object.locked {
                continue;
            }
            if self
                .document
                .layer(&object.layer_id)
                .is_some_and(|layer| layer.locked)
            {
                continue;
            }
            let Some((min, max)) = object.bounds() else {
                continue;
            };
            let size = if horizontal {
                max.x - min.x
            } else {
                max.y - min.y
            };
            sizes.push((
                id.clone(),
                Point2::new(f64::midpoint(min.x, max.x), f64::midpoint(min.y, max.y)),
                size,
            ));
        }
        if sizes.len() < 2 {
            return false;
        }
        let target = sizes[0].2;
        if target <= 1e-9 {
            return false;
        }
        let mut scales: Vec<(String, Point2, f64)> = Vec::new();
        for (id, centre, size) in &sizes[1..] {
            if *size <= 1e-9 {
                continue;
            }
            let factor = target / size;
            if !factor.is_finite() || (factor - 1.0).abs() < 1e-9 {
                continue;
            }
            scales.push((id.clone(), *centre, factor));
        }
        if scales.is_empty() {
            return false;
        }
        self.record_action(if horizontal {
            "Match width"
        } else {
            "Match height"
        });
        for (id, centre, factor) in scales {
            let scale = if horizontal {
                Transform2::scale_around(factor, 1.0, centre.x, centre.y)
            } else {
                Transform2::scale_around(1.0, factor, centre.x, centre.y)
            };
            if let Some(object) = self.document.object_mut(&id) {
                object.transform = scale.compose(&object.transform);
            }
        }
        true
    }

    /// Shear the selection around its centre, in degrees per axis.
    pub fn skew_selection(&mut self, x_degrees: f64, y_degrees: f64) -> bool {
        if !x_degrees.is_finite() || !y_degrees.is_finite() {
            return false;
        }
        if x_degrees == 0.0 && y_degrees == 0.0 {
            return false;
        }
        let shear_x = x_degrees.to_radians().tan();
        let shear_y = y_degrees.to_radians().tan();
        let skew = Transform2 {
            a: 1.0,
            b: shear_y,
            c: shear_x,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        };
        self.transform_selection(skew, "Skew")
    }

    /// Bake each selected object's transform into its geometry.
    ///
    /// Text and images keep their transform because their content is not vector
    /// geometry. Returns how many objects were reset.
    pub fn reset_transforms(&mut self) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        self.record_action("Reset transforms");
        let ids = self.selection.ids().to_vec();
        let mut reset = 0;
        for id in ids {
            let Some(object) = self.document.object_mut(&id) else {
                continue;
            };
            if object.locked || !object.visible {
                continue;
            }
            if matches!(object.shape, Shape::Text(_) | Shape::Image(_)) {
                continue;
            }
            let world = object.world_path();
            if world.is_empty() {
                continue;
            }
            object.shape = Shape::Path(world);
            object.transform = Transform2::identity();
            reset += 1;
        }
        reset
    }

    pub fn flip_selection(&mut self, horizontal: bool) -> bool {
        let transform = if horizontal {
            Transform2::scale(-1.0, 1.0)
        } else {
            Transform2::scale(1.0, -1.0)
        };
        self.transform_selection(
            transform,
            if horizontal {
                "Flip horizontally"
            } else {
                "Flip vertically"
            },
        )
    }

    /// Move the selection to a page anchor, keeping a margin from the page edge.
    ///
    /// The selection bounds are placed against the chosen anchor of the work area.
    /// Returns false when there is no movable selection or bounds.
    pub fn move_selection_to_page_anchor(
        &mut self,
        anchor: super::alignment::PageAnchor,
        margin_mm: f64,
    ) -> bool {
        use super::alignment::PageAnchor;
        let ids = self.selection.ids().to_vec();
        if ids.is_empty() {
            return false;
        }
        let Some((min, max)) = self.selected_bounds() else {
            return false;
        };
        let width = self.document.width_mm;
        let height = self.document.height_mm;
        let margin = if margin_mm.is_finite() {
            margin_mm.max(0.0)
        } else {
            0.0
        };
        let sel_w = max.x - min.x;
        let sel_h = max.y - min.y;
        let target_x = match anchor {
            PageAnchor::TopLeft | PageAnchor::MiddleLeft | PageAnchor::BottomLeft => margin,
            PageAnchor::TopCenter | PageAnchor::BottomCenter => (width - sel_w) / 2.0,
            PageAnchor::TopRight | PageAnchor::MiddleRight | PageAnchor::BottomRight => {
                width - margin - sel_w
            }
        };
        let target_y = match anchor {
            PageAnchor::BottomLeft | PageAnchor::BottomCenter | PageAnchor::BottomRight => margin,
            PageAnchor::MiddleLeft | PageAnchor::MiddleRight => (height - sel_h) / 2.0,
            PageAnchor::TopLeft | PageAnchor::TopCenter | PageAnchor::TopRight => {
                height - margin - sel_h
            }
        };
        let dx = target_x - min.x;
        let dy = target_y - min.y;
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            return false;
        }
        self.record_action("Move to page anchor");
        let mut moved = false;
        for id in ids {
            let Some(layer_id) = self.document.object(&id).map(|o| o.layer_id.clone()) else {
                continue;
            };
            if self.document.layer(&layer_id).is_some_and(|l| l.locked) {
                continue;
            }
            if let Some(object) = self.document.object_mut(&id) {
                if object.locked || !object.visible {
                    continue;
                }
                object.translate(dx, dy);
                moved = true;
            }
        }
        moved
    }

    /// Align the selection. A single object aligns to the work area; several
    /// objects align to the selection bounds.
    pub fn align_selection(&mut self, mode: super::alignment::AlignMode) -> bool {
        use super::alignment::AlignMode;
        let ids = self.selection.ids().to_vec();
        if ids.is_empty() {
            return false;
        }
        let bounds: Vec<(String, Point2, Point2)> = ids
            .iter()
            .filter_map(|id| {
                self.document
                    .object(id)
                    .and_then(|object| object.bounds().map(|(min, max)| (id.clone(), min, max)))
            })
            .collect();
        if bounds.is_empty() {
            return false;
        }
        let (target_min, target_max) = if bounds.len() == 1 {
            (
                Point2::origin(),
                Point2::new(self.document.width_mm, self.document.height_mm),
            )
        } else {
            self.selected_bounds()
                .unwrap_or((Point2::origin(), Point2::origin()))
        };
        let delta = |min: Point2, max: Point2| -> (f64, f64) {
            match mode {
                AlignMode::Left => (target_min.x - min.x, 0.0),
                AlignMode::Right => (target_max.x - max.x, 0.0),
                AlignMode::Top => (0.0, target_max.y - max.y),
                AlignMode::Bottom => (0.0, target_min.y - min.y),
                AlignMode::CenterH => (
                    f64::midpoint(target_min.x, target_max.x) - f64::midpoint(min.x, max.x),
                    0.0,
                ),
                AlignMode::CenterV => (
                    0.0,
                    f64::midpoint(target_min.y, target_max.y) - f64::midpoint(min.y, max.y),
                ),
            }
        };
        self.record_action("Align");
        for (id, min, max) in bounds {
            let (dx, dy) = delta(min, max);
            if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
                continue;
            }
            if let Some(object) = self.document.object_mut(&id) {
                object.translate(dx, dy);
            }
        }
        true
    }

    /// Distribute three or more objects evenly by centre.
    #[allow(clippy::cast_precision_loss)]
    pub fn distribute_selection(&mut self, horizontal: bool) -> bool {
        let ids = self.selection.ids().to_vec();
        if ids.len() < 3 {
            return false;
        }
        let mut items: Vec<(String, f64)> = ids
            .iter()
            .filter_map(|id| {
                self.document.object(id).and_then(|object| {
                    object.bounds().map(|(min, max)| {
                        let center = if horizontal {
                            f64::midpoint(min.x, max.x)
                        } else {
                            f64::midpoint(min.y, max.y)
                        };
                        (id.clone(), center)
                    })
                })
            })
            .collect();
        if items.len() < 3 {
            return false;
        }
        items.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let first = items[0].1;
        let last = items[items.len() - 1].1;
        let step = (last - first) / (items.len() - 1) as f64;
        self.record_action("Distribute");
        for (index, (id, center)) in items.iter().enumerate() {
            let target = first + step * index as f64;
            let delta = target - center;
            if delta.abs() < 1e-9 {
                continue;
            }
            if let Some(object) = self.document.object_mut(id) {
                if horizontal {
                    object.translate(delta, 0.0);
                } else {
                    object.translate(0.0, delta);
                }
            }
        }
        true
    }

    /// Pack the selected objects against one side of their combined box.
    ///
    /// Each object (or group, or array) keeps its size, rotation, style and
    /// layer; only translations are applied. One undo step covers the action.
    #[allow(clippy::too_many_lines)]
    pub fn dock_selection(
        &mut self,
        side: DockSide,
        spacing_mm: f64,
        preserve: bool,
    ) -> std::result::Result<DockReport, String> {
        if !spacing_mm.is_finite() || !(0.0..=1000.0).contains(&spacing_mm) {
            return Err("the dock spacing must be between 0 and 1000 mm".to_string());
        }
        let selected = self.selected_indices();
        if selected.is_empty() {
            return Err("Select at least two shapes to dock".to_string());
        }
        let mut units: Vec<DockUnit> = Vec::new();
        let mut used = vec![false; selected.len()];
        for (position, &index) in selected.iter().enumerate() {
            if used[position] {
                continue;
            }
            let object = &self.document.objects[index];
            let mut members = vec![index];
            if let Some(group_id) = object.group_id.clone() {
                let all: Vec<usize> = self
                    .document
                    .objects
                    .iter()
                    .enumerate()
                    .filter(|(_, candidate)| {
                        candidate.group_id.as_deref() == Some(group_id.as_str())
                    })
                    .map(|(candidate, _)| candidate)
                    .collect();
                if all.len() > 1 && all.iter().all(|member| selected.contains(member)) {
                    members = all;
                }
            } else if let Some(array_id) = object.array_id.clone() {
                members = selected
                    .iter()
                    .copied()
                    .filter(|&member| {
                        self.document.objects[member].array_id.as_deref() == Some(array_id.as_str())
                    })
                    .collect();
            }
            for member in &members {
                if let Some(slot) = selected.iter().position(|candidate| candidate == member) {
                    used[slot] = true;
                }
            }
            units.push(DockUnit {
                indices: members,
                order: position,
            });
        }

        let mut warnings = Vec::new();
        let mut skipped = 0;
        let mut editable: Vec<DockUnit> = Vec::new();
        for unit in units {
            let unlocked = unit.indices.iter().all(|&index| {
                let object = &self.document.objects[index];
                !object.locked && !self.layer_locked(&object.layer_id)
            });
            if unlocked {
                editable.push(unit);
            } else {
                skipped += unit.indices.len();
            }
        }
        if editable.is_empty() {
            return Err("All selected shapes are locked".to_string());
        }
        if skipped > 0 {
            warnings.push(format!("{skipped} locked shape(s) skipped"));
        }

        let mut boxes: Vec<DockBox> = Vec::new();
        let mut no_geometry = 0;
        for unit in editable {
            let mut min = Point2::new(f64::INFINITY, f64::INFINITY);
            let mut max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &index in &unit.indices {
                if let Some((low, high)) = self.document.objects[index].bounds() {
                    min.x = min.x.min(low.x);
                    min.y = min.y.min(low.y);
                    max.x = max.x.max(high.x);
                    max.y = max.y.max(high.y);
                }
            }
            if min.x.is_finite() && min.y.is_finite() {
                boxes.push(DockBox { unit, min, max });
            } else {
                no_geometry += unit.indices.len();
            }
        }
        if no_geometry > 0 {
            warnings.push(format!("{no_geometry} shape(s) with no geometry skipped"));
        }
        if boxes.len() < 2 {
            warnings.push("Nothing to dock".to_string());
            return Ok(DockReport { moved: 0, warnings });
        }

        let vertical = side.vertical();
        boxes.sort_by(|left, right| {
            let order = if vertical {
                right.max.y.total_cmp(&left.max.y)
            } else {
                left.min.x.total_cmp(&right.min.x)
            };
            order.then(left.unit.order.cmp(&right.unit.order))
        });
        let mut bounds_min = Point2::new(f64::INFINITY, f64::INFINITY);
        let mut bounds_max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for unit in &boxes {
            bounds_min.x = bounds_min.x.min(unit.min.x);
            bounds_min.y = bounds_min.y.min(unit.min.y);
            bounds_max.x = bounds_max.x.max(unit.max.x);
            bounds_max.y = bounds_max.y.max(unit.max.y);
        }
        let mut gaps = vec![0.0; boxes.len()];
        for index in 1..boxes.len() {
            gaps[index] = if vertical {
                boxes[index - 1].min.y - boxes[index].max.y
            } else {
                boxes[index].min.x - boxes[index - 1].max.x
            };
        }

        let mut shifts: Vec<(f64, f64)> = Vec::with_capacity(boxes.len());
        let mut cursor = if vertical { bounds_max.y } else { bounds_min.x };
        for (index, unit_box) in boxes.iter().enumerate() {
            let (dx, dy) = if vertical {
                let dx = match side {
                    DockSide::Left => bounds_min.x - unit_box.min.x,
                    DockSide::Right => bounds_max.x - unit_box.max.x,
                    DockSide::Up | DockSide::Down => 0.0,
                };
                (dx, cursor - unit_box.max.y)
            } else {
                let dy = match side {
                    DockSide::Up => bounds_max.y - unit_box.max.y,
                    DockSide::Down => bounds_min.y - unit_box.min.y,
                    DockSide::Left | DockSide::Right => 0.0,
                };
                (cursor - unit_box.min.x, dy)
            };
            shifts.push((dx, dy));
            cursor = if index + 1 < boxes.len() {
                if vertical {
                    unit_box.min.y + dy
                        - if preserve {
                            gaps[index + 1]
                        } else {
                            spacing_mm
                        }
                } else if preserve {
                    unit_box.max.x + dx + gaps[index + 1]
                } else {
                    unit_box.max.x + dx + spacing_mm
                }
            } else {
                cursor
            };
        }
        if shifts
            .iter()
            .all(|(dx, dy)| dx.abs() < 1e-9 && dy.abs() < 1e-9)
        {
            warnings.push("Nothing to dock".to_string());
            return Ok(DockReport { moved: 0, warnings });
        }

        self.record_action(side.action());
        let mut area_min = Point2::new(f64::INFINITY, f64::INFINITY);
        let mut area_max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (unit_box, (dx, dy)) in boxes.iter().zip(shifts) {
            if dx.abs() > 1e-9 || dy.abs() > 1e-9 {
                for &index in &unit_box.unit.indices {
                    self.document.objects[index].translate(dx, dy);
                }
            }
            area_min.x = area_min.x.min(unit_box.min.x + dx);
            area_min.y = area_min.y.min(unit_box.min.y + dy);
            area_max.x = area_max.x.max(unit_box.max.x + dx);
            area_max.y = area_max.y.max(unit_box.max.y + dy);
        }
        if area_min.x < -1e-6
            || area_min.y < -1e-6
            || area_max.x > self.document.width_mm + 1e-6
            || area_max.y > self.document.height_mm + 1e-6
        {
            warnings.push("The docked group extends outside the page".to_string());
        }
        Ok(DockReport {
            moved: boxes.len(),
            warnings,
        })
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let ids = self.selection.ids().to_vec();
        let mut arrays = Vec::new();
        for id in &ids {
            if let Some(array_id) = self.array_for_object(id)
                && !arrays.contains(&array_id)
            {
                arrays.push(array_id);
            }
        }
        if arrays.is_empty() {
            self.record_action("Delete");
        } else {
            self.record_action("Delete array");
            for array in &arrays {
                self.document.remove_array(array, false);
            }
        }
        for id in &ids {
            self.document.remove_object(id);
        }
        let removed: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        for object in &mut self.document.objects {
            if object
                .hole_of
                .as_deref()
                .is_some_and(|parent| removed.contains(parent))
            {
                object.hole_of = None;
            }
        }
        self.selection.clear();
    }

    pub fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.record_action("Duplicate");
        let ids = self.selection.ids().to_vec();
        let sources: Vec<Object> = ids
            .iter()
            .filter_map(|id| self.document.object(id).cloned())
            .collect();
        let mut id_map: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        let mut group_counts: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for source in &sources {
            if let Some(group) = &source.group_id {
                *group_counts.entry(group.clone()).or_default() += 1;
            }
        }
        let mut group_map: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for source in &sources {
            id_map.insert(source.id.clone(), uuid::Uuid::new_v4().to_string());
        }
        let mut new_ids = Vec::new();
        for source in &sources {
            let mut copy = source.clone();
            copy.id.clone_from(&id_map[&source.id]);
            copy.name = format!("{} copy", source.name);
            copy.translate(5.0, -5.0);
            copy.group_id = source.group_id.as_ref().and_then(|group| {
                (group_counts.get(group).copied().unwrap_or(0) > 1).then(|| {
                    group_map
                        .entry(group.clone())
                        .or_insert_with(|| uuid::Uuid::new_v4().to_string())
                        .clone()
                })
            });
            copy.hole_of = source
                .hole_of
                .as_ref()
                .and_then(|parent| id_map.get(parent).cloned());
            new_ids.push(copy.id.clone());
            self.document.add_object(copy);
        }
        self.selection.clear();
        for id in new_ids {
            self.selection.add(id);
        }
    }

    /// Clone the selected objects for an in-app clipboard.
    pub fn copy_selection(&self) -> Vec<Object> {
        self.selection
            .ids()
            .iter()
            .filter_map(|id| self.document.object(id).cloned())
            .collect()
    }

    /// Remove the selected objects and return them for an in-app clipboard.
    pub fn cut_selection(&mut self) -> Vec<Object> {
        let objects = self.copy_selection();
        if objects.is_empty() {
            return objects;
        }
        self.record_action("Cut");
        for object in &objects {
            self.document.remove_object(&object.id);
        }
        self.selection.clear();
        objects
    }

    /// Paste copied objects with fresh identifiers, offset slightly.
    ///
    /// The pasted objects become the selection. Groups are not recreated, so a
    /// pasted copy cannot silently link back to the original group.
    pub fn paste_objects(&mut self, objects: &[Object]) -> usize {
        self.paste_objects_with(objects, (5.0, -5.0), "Paste")
            .pasted
    }

    /// Paste copied objects at their stored coordinates with fresh identifiers.
    ///
    /// `hole_of` is remapped to the copied parent when that parent is in the
    /// same clipboard batch; a link whose parent is absent is cleared and
    /// counted in the report.
    pub fn paste_objects_in_place(&mut self, objects: &[Object]) -> PasteReport {
        self.paste_objects_with(objects, (0.0, 0.0), "Paste in place")
    }

    fn paste_objects_with(
        &mut self,
        objects: &[Object],
        offset: (f64, f64),
        action: &str,
    ) -> PasteReport {
        if objects.is_empty() {
            return PasteReport::default();
        }
        let fallback_layer = self.document.layers.first().map(|layer| layer.id.clone());
        let mut copies = Vec::with_capacity(objects.len());
        let mut ids = std::collections::HashMap::with_capacity(objects.len());
        for source in objects {
            let mut object = source.clone();
            object.id = uuid::Uuid::new_v4().to_string();
            object.group_id = None;
            object.name = format!("{} copy", source.name);
            if self.document.layer(&object.layer_id).is_none() {
                let Some(layer) = fallback_layer.clone() else {
                    continue;
                };
                object.layer_id = layer;
            }
            object.translate(offset.0, offset.1);
            ids.insert(source.id.clone(), object.id.clone());
            copies.push(object);
        }
        if copies.is_empty() {
            return PasteReport::default();
        }
        let mut cleared_holes = 0;
        for copy in &mut copies {
            let Some(parent) = copy.hole_of.clone() else {
                continue;
            };
            if let Some(new_parent) = ids.get(&parent) {
                copy.hole_of = Some(new_parent.clone());
            } else {
                copy.hole_of = None;
                cleared_holes += 1;
            }
        }
        self.record_action(action);
        self.selection.clear();
        let pasted = copies.len();
        for object in copies {
            self.selection.add(object.id.clone());
            self.document.add_object(object);
        }
        PasteReport {
            pasted,
            cleared_holes,
        }
    }

    /// Replace the selection with the visible shapes whose bounding-box area is
    /// strictly smaller than the single selected reference shape.
    pub fn select_smaller_than_selected(&mut self) -> std::result::Result<usize, String> {
        let ids = self.selection.ids().to_vec();
        if ids.len() != 1 {
            return Err("Select one reference shape".to_string());
        }
        let reference_id = ids[0].clone();
        let Some(reference) = self.document.object(&reference_id) else {
            return Err("Select one reference shape".to_string());
        };
        let Some((min, max)) = reference.bounds() else {
            return Err("The reference shape has no area".to_string());
        };
        let reference_area = (max.x - min.x) * (max.y - min.y);
        if !reference_area.is_finite() || reference_area <= 0.0 {
            return Err("The reference shape has no area".to_string());
        }
        let smaller: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| object.id != reference_id)
            .filter(|object| object.visible && !object.locked)
            .filter(|object| {
                self.document
                    .layer(&object.layer_id)
                    .is_none_or(|layer| layer.visible && !layer.locked)
            })
            .filter(|object| {
                object.bounds().is_some_and(|(low, high)| {
                    (high.x - low.x) * (high.y - low.y) < reference_area - 1e-9
                })
            })
            .map(|object| object.id.clone())
            .collect();
        self.selection.clear();
        for id in &smaller {
            self.selection.add(id.clone());
        }
        Ok(smaller.len())
    }

    /// Select visible, unlocked open paths that still have a fill set.
    pub fn select_open_shapes_with_fill(&mut self) -> usize {
        self.selection.clear();
        for object in &self.document.objects {
            if !object.visible || object.locked {
                continue;
            }
            if self
                .document
                .layer(&object.layer_id)
                .is_some_and(|layer| !layer.visible || layer.locked)
            {
                continue;
            }
            let Shape::Path(path) = &object.shape else {
                continue;
            };
            if !path.is_empty() && !path.is_closed() && object.style.fill.is_some() {
                self.selection.add(object.id.clone());
            }
        }
        self.selection.len()
    }

    /// Select every unselected visible, unlocked object.
    pub fn invert_selection(&mut self) -> usize {
        let candidates: Vec<String> = self
            .document
            .objects
            .iter()
            .filter(|object| {
                !self.selection.contains(&object.id)
                    && object.visible
                    && !object.locked
                    && self.layer_visible(&object.layer_id)
                    && !self.layer_locked(&object.layer_id)
            })
            .map(|object| object.id.clone())
            .collect();
        self.selection.clear();
        for id in &candidates {
            self.selection.add(id.clone());
        }
        candidates.len()
    }

    /// Lock the selected objects so they cannot be moved or picked.
    pub fn lock_selection(&mut self) -> usize {
        self.set_selection_locked(true)
    }

    /// Unlock the selected objects.
    pub fn unlock_selection(&mut self) -> usize {
        self.set_selection_locked(false)
    }

    fn set_selection_locked(&mut self, locked: bool) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        self.record_action(if locked { "Lock" } else { "Unlock" });
        let ids = self.selection.ids().to_vec();
        let mut changed = 0;
        for id in ids {
            if let Some(object) = self.document.object_mut(&id) {
                if object.locked != locked {
                    object.locked = locked;
                    changed += 1;
                }
            }
        }
        changed
    }

    /// Duplicate the selection along a line or around a circle.
    ///
    /// Linear copies step by `(dx, dy)` and may be rotated by a fixed angle each
    /// (repetition by distance is the same operation with a normalised step).
    /// Circular copies sit on a circle of `radius` around the selection centre,
    /// evenly spaced with the original as one position, and can follow the
    /// orbit with their own rotation. Copies never join the original's group.
    pub fn repeat_selection(
        &mut self,
        options: &RepeatOptions,
    ) -> std::result::Result<usize, String> {
        if self.selection.is_empty() {
            return Err("Select at least one object".to_string());
        }
        if !(1..=100).contains(&options.copies) {
            return Err("Copies must be between 1 and 100".to_string());
        }
        for value in [
            options.dx,
            options.dy,
            options.radius,
            options.rotation_degrees,
        ] {
            if !value.is_finite() {
                return Err("Repeat parameters must be finite".to_string());
            }
        }
        if options.mode == RepeatMode::Circular && options.radius < 0.0 {
            return Err("Radius must be zero or positive".to_string());
        }
        if self.selected_bounds().is_none() {
            return Err("The selection has no bounds".to_string());
        }
        let sources: Vec<crate::document::Object> = self
            .selection
            .ids()
            .iter()
            .filter_map(|id| self.document.object(id).cloned())
            .collect();
        if sources.is_empty() {
            return Err("The selection is empty".to_string());
        }
        self.record_action("Repeat");
        let mut created = Vec::new();
        for copy in 1..=options.copies {
            #[allow(clippy::cast_precision_loss)]
            let fraction = copy as f64;
            let (offset, angle) = match options.mode {
                RepeatMode::Linear => (
                    Point2::new(options.dx * fraction, options.dy * fraction),
                    options.rotation_degrees.to_radians() * fraction,
                ),
                RepeatMode::Circular => {
                    #[allow(clippy::cast_precision_loss)]
                    let step = std::f64::consts::TAU * fraction / (options.copies as f64 + 1.0);
                    (
                        Point2::new(options.radius * step.cos(), options.radius * step.sin()),
                        if options.rotate_copies { step } else { 0.0 },
                    )
                }
            };
            for source in &sources {
                let mut object = source.clone();
                object.id = uuid::Uuid::new_v4().to_string();
                object.group_id = None;
                object.name = if options.mode == RepeatMode::Linear {
                    format!("{} copy {}", source.name, copy)
                } else {
                    format!("{} around {}", source.name, copy)
                };
                object.translate(offset.x, offset.y);
                if angle != 0.0 {
                    let Some((copy_min, copy_max)) = object.bounds() else {
                        continue;
                    };
                    let copy_center = Point2::new(
                        f64::midpoint(copy_min.x, copy_max.x),
                        f64::midpoint(copy_min.y, copy_max.y),
                    );
                    let forward = Transform2::translate(-copy_center.x, -copy_center.y);
                    let back = Transform2::translate(copy_center.x, copy_center.y);
                    let rotation = back.compose(&Transform2::rotate(angle).compose(&forward));
                    object.transform = rotation.compose(&object.transform);
                }
                created.push(object.id.clone());
                self.document.add_object(object);
            }
        }
        self.selection.clear();
        for id in &created {
            self.selection.add(id.clone());
        }
        Ok(created.len())
    }

    /// Duplicate the selection in a rectangular grid.
    ///
    /// Returns the number of new objects. The original objects stay in place;
    /// the copies become the selection.
    pub fn duplicate_grid(&mut self, columns: usize, rows: usize, dx: f64, dy: f64) -> usize {
        self.duplicate_grid_with(&GridOptions {
            columns,
            rows,
            dx,
            dy,
            ..GridOptions::default()
        })
    }

    /// Duplicate the selection in a grid with margins and a fill order.
    ///
    /// The margins offset the whole grid from the original; the fill order only
    /// changes the order the copies are added, which is the order later
    /// operations see them in.
    pub fn duplicate_grid_with(&mut self, options: &GridOptions) -> usize {
        if self.selection.is_empty()
            || !(1..=100).contains(&options.columns)
            || !(1..=100).contains(&options.rows)
            || !options.dx.is_finite()
            || !options.dy.is_finite()
            || !options.margin_x.is_finite()
            || !options.margin_y.is_finite()
        {
            return 0;
        }
        self.record_action("Grid duplicate");
        let originals: Vec<Object> = self
            .selection
            .ids()
            .iter()
            .filter_map(|id| self.document.object(id).cloned())
            .collect();
        self.selection.clear();
        let mut cells: Vec<(usize, usize)> = Vec::new();
        if options.column_major {
            for column in 0..options.columns {
                for row in 0..options.rows {
                    cells.push((column, row));
                }
            }
        } else {
            for row in 0..options.rows {
                for column in 0..options.columns {
                    cells.push((column, row));
                }
            }
        }
        let mut created = 0;
        for (column, row) in cells {
            if row == 0 && column == 0 {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let offset = (
                options.margin_x + column as f64 * options.dx,
                options.margin_y + row as f64 * options.dy,
            );
            for original in &originals {
                let mut copy = original.clone();
                copy.id = uuid::Uuid::new_v4().to_string();
                copy.translate(offset.0, offset.1);
                self.selection.add(copy.id.clone());
                self.document.add_object(copy);
                created += 1;
            }
        }
        created
    }

    pub fn nudge_selection(&mut self, dx: f64, dy: f64) {
        if self.selection.is_empty() {
            return;
        }
        self.record_action("Nudge");
        self.move_selection(dx, dy);
    }

    /// Undo one step and return the action name that was reverted.
    pub fn undo(&mut self) -> Option<String> {
        let action = self.history.undo(&mut self.document)?;
        self.prune_selection();
        Some(action)
    }

    /// Redo one step and return the action name that was reapplied.
    pub fn redo(&mut self) -> Option<String> {
        let action = self.history.redo(&mut self.document)?;
        self.prune_selection();
        Some(action)
    }

    /// Keep at most `steps` undo snapshots from now on.
    pub fn set_history_limit(&mut self, steps: usize) {
        self.history.set_limit(steps);
    }

    /// Undo several steps at once and return the last reverted action.
    pub fn jump_history(&mut self, steps: usize) -> Option<String> {
        let action = self.history.jump_to(&mut self.document, steps)?;
        self.prune_selection();
        Some(action)
    }

    fn prune_selection(&mut self) {
        let ids = self.selection.ids().to_vec();
        for id in ids {
            if self.document.object(&id).is_none() {
                self.selection.remove(&id);
            }
        }
    }

    pub fn selected_bounds(&self) -> Option<(Point2, Point2)> {
        let mut bounds: Option<(Point2, Point2)> = None;
        for id in self.selection.ids() {
            let Some(object) = self.document.object(id) else {
                continue;
            };
            let Some((min, max)) = object.bounds() else {
                continue;
            };
            bounds = Some(match bounds {
                None => (min, max),
                Some((bmin, bmax)) => (
                    Point2::new(bmin.x.min(min.x), bmin.y.min(min.y)),
                    Point2::new(bmax.x.max(max.x), bmax.y.max(max.y)),
                ),
            });
        }
        bounds
    }

    /// Bounding box of every visible object on a visible layer.
    pub fn visible_bounds(&self) -> Option<(Point2, Point2)> {
        let mut bounds: Option<(Point2, Point2)> = None;
        for object in &self.document.objects {
            if !object.visible
                || !self
                    .document
                    .layers
                    .iter()
                    .any(|layer| layer.id == object.layer_id && layer.visible)
            {
                continue;
            }
            let Some((min, max)) = object.bounds() else {
                continue;
            };
            bounds = Some(match bounds {
                None => (min, max),
                Some((bmin, bmax)) => (
                    Point2::new(bmin.x.min(min.x), bmin.y.min(min.y)),
                    Point2::new(bmax.x.max(max.x), bmax.y.max(max.y)),
                ),
            });
        }
        bounds
    }

    /// Move the selected objects to the top of the drawing order.
    pub fn bring_selection_to_front(&mut self) -> usize {
        self.reorder_selection(true)
    }

    /// Move the selected objects to the bottom of the drawing order.
    pub fn send_selection_to_back(&mut self) -> usize {
        self.reorder_selection(false)
    }

    /// Move the selection one step up the drawing order.
    ///
    /// Selected neighbours keep their relative order, so raising several
    /// objects at once behaves like one block. Returns how many objects moved.
    pub fn raise_selection(&mut self) -> usize {
        let mut objects = std::mem::take(&mut self.document.objects);
        let mut moved = 0;
        for index in (0..objects.len().saturating_sub(1)).rev() {
            if self.selection.contains(&objects[index].id)
                && !self.selection.contains(&objects[index + 1].id)
            {
                objects.swap(index, index + 1);
                moved += 1;
            }
        }
        self.document.objects = objects;
        if moved > 0 {
            self.record_action("Bring forward");
        }
        moved
    }

    /// Move the selection one step down the drawing order.
    pub fn lower_selection(&mut self) -> usize {
        let mut objects = std::mem::take(&mut self.document.objects);
        let mut moved = 0;
        for index in 1..objects.len() {
            if self.selection.contains(&objects[index].id)
                && !self.selection.contains(&objects[index - 1].id)
            {
                objects.swap(index, index - 1);
                moved += 1;
            }
        }
        self.document.objects = objects;
        if moved > 0 {
            self.record_action("Send backward");
        }
        moved
    }

    fn reorder_selection(&mut self, to_front: bool) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        self.record_action(if to_front {
            "Bring to front"
        } else {
            "Send to back"
        });
        let (selected, others): (Vec<Object>, Vec<Object>) = self
            .document
            .objects
            .drain(..)
            .partition(|object| self.selection.contains(&object.id));
        self.document.objects = if to_front {
            others.into_iter().chain(selected.iter().cloned()).collect()
        } else {
            selected.iter().cloned().chain(others).collect()
        };
        selected.len()
    }

    /// Spread the selected objects evenly across the work area.
    ///
    /// Object centres are placed at equal fractions of the page (with equal
    /// margins at both ends), keeping their order along the chosen axis.
    pub fn distribute_selection_on_page(&mut self, horizontal: bool) -> bool {
        let mut items: Vec<(String, f64)> = self
            .document
            .objects
            .iter()
            .filter(|object| self.selection.contains(&object.id))
            .filter_map(|object| {
                object
                    .bounds()
                    .map(|(min, max)| (object.id.clone(), (min, max)))
            })
            .map(|(id, (min, max))| {
                let centre = if horizontal {
                    f64::midpoint(min.x, max.x)
                } else {
                    f64::midpoint(min.y, max.y)
                };
                (id, centre)
            })
            .collect();
        if items.len() < 2 {
            return false;
        }
        items.sort_by(|left, right| {
            left.1
                .partial_cmp(&right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let span = if horizontal {
            self.document.width_mm
        } else {
            self.document.height_mm
        };
        #[allow(clippy::cast_precision_loss)]
        let count = items.len() as f64;
        self.record_action("Distribute on page");
        for (position, (id, centre)) in items.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let target = span * (position as f64 + 1.0) / (count + 1.0);
            let delta = target - centre;
            if let Some(object) = self.document.object_mut(id) {
                if horizontal {
                    object.translate(delta, 0.0);
                } else {
                    object.translate(0.0, delta);
                }
            }
        }
        true
    }

    /// Centre the selection on the work area.
    pub fn center_selection_on_page(&mut self) -> bool {
        let Some((min, max)) = self.selected_bounds() else {
            return false;
        };
        let center = Point2::new(f64::midpoint(min.x, max.x), f64::midpoint(min.y, max.y));
        let page = Point2::new(self.document.width_mm / 2.0, self.document.height_mm / 2.0);
        if center.distance(page) <= 1e-9 {
            return true;
        }
        self.record_action("Centre on page");
        self.move_selection(page.x - center.x, page.y - center.y);
        true
    }

    /// Fit the selection into the viewport.
    /// Zoom in by the configured step.
    pub fn zoom_in(&mut self) {
        let step = if self.zoom_step > 1.0 {
            self.zoom_step
        } else {
            1.25
        };
        self.canvas.zoom = (self.canvas.zoom * step).min(crate::editor::canvas::MAX_ZOOM);
    }

    /// Zoom out by the configured step.
    pub fn zoom_out(&mut self) {
        let step = if self.zoom_step > 1.0 {
            self.zoom_step
        } else {
            1.25
        };
        self.canvas.zoom = (self.canvas.zoom / step).max(crate::editor::canvas::MIN_ZOOM);
    }

    pub fn zoom_to_selection(&mut self, viewport_width: f64, viewport_height: f64) -> bool {
        let Some((min, max)) = self.selected_bounds() else {
            return false;
        };
        self.canvas
            .fit_bounds(min, max, viewport_width, viewport_height, 32.0);
        true
    }

    pub fn fit_view(&mut self, viewport_width: f64, viewport_height: f64) {
        self.canvas.fit(
            self.document.width_mm,
            self.document.height_mm,
            viewport_width,
            viewport_height,
            24.0,
        );
    }

    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        serialization::save_to_file(&self.document, path)
    }

    /// Save the document, deciding whether to keep a `.bak` of the previous file.
    pub fn save_with_backup(&self, path: &std::path::Path, backup: bool) -> Result<()> {
        serialization::save_to_file_with_backup(&self.document, path, backup)
    }

    pub fn load(&mut self, path: &std::path::Path) -> Result<()> {
        let document = serialization::load_from_file(path)?;
        self.set_document(document);
        Ok(())
    }

    pub fn layer_visible(&self, layer_id: &str) -> bool {
        self.document
            .layer(layer_id)
            .is_some_and(|layer| layer.visible)
    }

    pub fn layer_locked(&self, layer_id: &str) -> bool {
        self.document
            .layer(layer_id)
            .is_some_and(|layer| layer.locked)
    }

    /// Switch the temporary layer highlight on or off. Returns the new state.
    /// No document change is recorded, so undo and redo are untouched.
    pub fn toggle_layer_flash(&mut self) -> bool {
        self.layer_flash = !self.layer_flash;
        self.layer_flash
    }

    /// Visible shapes highlighted right now: those on the active layer, and
    /// only while the flash is on. Hidden layers and hidden objects stay out.
    pub fn flashed_objects(&self) -> Vec<&Object> {
        if !self.layer_flash || !self.layer_visible(&self.active_layer_id) {
            return Vec::new();
        }
        self.document
            .objects_on_layer(&self.active_layer_id)
            .into_iter()
            .filter(|object| object.visible)
            .collect()
    }

    /// Operation whose cut colour matches `colour`, if any.
    pub fn operation_for_colour(&self, colour: &str) -> Option<String> {
        let wanted = crate::color::normalize_hex_color(colour)?;
        self.document
            .operations
            .iter()
            .find(|operation| {
                crate::color::normalize_hex_color(&operation.params.color).as_deref()
                    == Some(wanted.as_str())
            })
            .map(|operation| operation.id.clone())
    }

    /// Return the operation for `colour`, creating a cut entry when missing.
    ///
    /// The caller records undo once for the whole colour change; this helper
    /// only touches the document.
    pub fn ensure_operation_for_colour(&mut self, colour: &str) -> String {
        let colour =
            crate::color::normalize_hex_color(colour).unwrap_or_else(|| colour.trim().to_string());
        if let Some(id) = self.operation_for_colour(&colour) {
            return id;
        }
        let mut operation = crate::operations::Operation::new(
            format!("C{:02}", self.document.operations.len()),
            crate::operations::OperationType::OutlineCutting,
        );
        operation.params.color = colour;
        let id = operation.id.clone();
        self.document.operations.push(operation);
        id
    }

    /// Create an operation and return its id.
    pub fn add_operation(
        &mut self,
        name: impl Into<String>,
        op_type: crate::operations::OperationType,
    ) -> String {
        self.record_action("Add operation");
        let operation = crate::operations::Operation::new(name, op_type);
        let id = operation.id.clone();
        self.document.operations.push(operation);
        id
    }

    /// Declare that an operation must run after another one, or clear it.
    ///
    /// At most one dependency is stored by this command; the model holds a list
    /// so a project can declare more.
    pub fn set_operation_dependency(&mut self, id: &str, depends_on: Option<&str>) -> bool {
        if !self
            .document
            .operations
            .iter()
            .any(|operation| operation.id == id)
        {
            return false;
        }
        if let Some(dependency) = depends_on {
            if dependency == id
                || !self
                    .document
                    .operations
                    .iter()
                    .any(|operation| operation.id == dependency)
            {
                return false;
            }
        }
        let new_dependencies: Vec<String> = depends_on.map(str::to_string).into_iter().collect();
        let Some(operation) = self
            .document
            .operations
            .iter_mut()
            .find(|operation| operation.id == id)
        else {
            return false;
        };
        if operation.depends_on == new_dependencies {
            return true;
        }
        self.record_action("Set operation dependency");
        if let Some(operation) = self
            .document
            .operations
            .iter_mut()
            .find(|operation| operation.id == id)
        {
            operation.depends_on = new_dependencies;
        }
        true
    }

    /// Duplicate an operation, returning the new id.
    ///
    /// The copy keeps the type and parameters, gets a new identifier and a name
    /// ending in "copy", and is inserted just after the source so the job order
    /// stays predictable.
    pub fn duplicate_operation(&mut self, id: &str) -> Option<String> {
        let index = self
            .document
            .operations
            .iter()
            .position(|operation| operation.id == id)?;
        self.record_action("Duplicate operation");
        let mut copy = self.document.operations[index].clone();
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name = format!("{} copy", copy.name);
        let new_id = copy.id.clone();
        self.document.operations.insert(index + 1, copy);
        Some(new_id)
    }

    /// Remove an operation and clear every reference to it.
    pub fn remove_operation(&mut self, id: &str) -> bool {
        let Some(index) = self
            .document
            .operations
            .iter()
            .position(|operation| operation.id == id)
        else {
            return false;
        };
        self.record_action("Remove operation");
        self.document.operations.remove(index);
        for object in &mut self.document.objects {
            if object.operation_id.as_deref() == Some(id) {
                object.operation_id = None;
            }
        }
        for layer in &mut self.document.layers {
            if layer.operation_id.as_deref() == Some(id) {
                layer.operation_id = None;
            }
        }
        true
    }

    /// Move an operation earlier (`delta` -1) or later (`delta` +1) in the job
    /// order. Returns `false` at the ends of the list or for an unknown id.
    pub fn move_operation(&mut self, id: &str, delta: isize) -> bool {
        let Some(index) = self
            .document
            .operations
            .iter()
            .position(|operation| operation.id == id)
        else {
            return false;
        };
        let Some(target) = index.checked_add_signed(delta) else {
            return false;
        };
        if target >= self.document.operations.len() || target == index {
            return false;
        }
        self.record_action("Reorder operation");
        self.document.operations.swap(index, target);
        true
    }

    /// Move a layer earlier or later in the cut order.
    ///
    /// The vector order and each layer's stored `order` are kept in step, so
    /// the table, the toolpaths and the saved project agree.
    pub fn move_layer(&mut self, id: &str, delta: isize) -> bool {
        let Some(index) = self.document.layers.iter().position(|layer| layer.id == id) else {
            return false;
        };
        let Some(target) = index.checked_add_signed(delta) else {
            return false;
        };
        if target >= self.document.layers.len() || target == index {
            return false;
        }
        self.record_action("Reorder layer");
        self.document.layers.swap(index, target);
        self.renumber_layers();
        true
    }

    /// Rewrite `order` so it follows the current layer sequence.
    /// Drawing colour of an object, falling back to its layer colour.
    fn object_colour(&self, id: &str) -> Option<String> {
        let object = self.document.object(id)?;
        let layer = self.document.layer(&object.layer_id)?;
        object
            .color
            .clone()
            .or_else(|| crate::color::normalize_hex_color(&layer.color))
            .or_else(|| Some(layer.color.clone()))
    }

    fn renumber_layers(&mut self) {
        for (index, layer) in self.document.layers.iter_mut().enumerate() {
            layer.order = u32::try_from(index).unwrap_or(u32::MAX);
        }
    }

    /// Group the page objects by drawing colour.
    ///
    /// Each colour that has at least two visible objects becomes one group, so
    /// selecting any member moves the whole colour set. Returns
    /// `(groups, objects)`.
    pub fn group_by_colour(&mut self) -> (usize, usize) {
        let wanted: Vec<String> = self
            .selection
            .ids()
            .iter()
            .filter_map(|id| self.object_colour(id))
            .collect();
        let mut buckets: std::collections::BTreeMap<String, Vec<String>> =
            std::collections::BTreeMap::new();
        for object in &self.document.objects {
            if !object.visible {
                continue;
            }
            let Some(colour) = self.object_colour(&object.id) else {
                continue;
            };
            if !wanted.is_empty() && !wanted.contains(&colour) {
                continue;
            }
            buckets.entry(colour).or_default().push(object.id.clone());
        }
        let groups: Vec<Vec<String>> = buckets.into_values().filter(|ids| ids.len() >= 2).collect();
        if groups.is_empty() {
            return (0, 0);
        }
        self.record_action("Group by colour");
        let mut objects = 0;
        for ids in &groups {
            let group = uuid::Uuid::new_v4().to_string();
            for id in ids {
                if let Some(object) = self.document.object_mut(id) {
                    object.group_id = Some(group.clone());
                }
            }
            objects += ids.len();
        }
        (groups.len(), objects)
    }

    /// Assign an operation (or clear it) on every object of a layer.
    ///
    /// This is the layer-level form of the per-object association: the result is
    /// stored on each object, so it stays explicit and editable, and it can be
    /// undone as one step.
    pub fn assign_operation_to_layer(
        &mut self,
        layer_id: &str,
        operation_id: Option<&str>,
    ) -> usize {
        if self.document.layer(layer_id).is_none() {
            return 0;
        }
        if let Some(id) = operation_id {
            if !self
                .document
                .operations
                .iter()
                .any(|operation| operation.id == id)
            {
                return 0;
            }
        }
        let targets: Vec<usize> = self
            .document
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| {
                object.layer_id == layer_id && object.operation_id.as_deref() != operation_id
            })
            .map(|(index, _)| index)
            .collect();
        let stored = self
            .document
            .layer(layer_id)
            .and_then(|layer| layer.operation_id.clone());
        if targets.is_empty() && stored.as_deref() == operation_id {
            return 0;
        }
        self.record_action("Assign to layer");
        if let Some(layer) = self.document.layer_mut(layer_id) {
            layer.operation_id = operation_id.map(str::to_string);
        }
        for index in &targets {
            self.document.objects[*index].operation_id = operation_id.map(str::to_string);
        }
        targets.len()
    }

    /// Assign an operation (or clear the assignment) on the whole selection.
    pub fn assign_operation(&mut self, operation_id: Option<&str>) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        if let Some(id) = operation_id {
            if self
                .document
                .operations
                .iter()
                .all(|operation| operation.id != id)
            {
                return 0;
            }
        }
        self.record_action("Assign operation");
        let ids = self.selection.ids().to_vec();
        let mut changed = 0;
        for id in ids {
            if let Some(object) = self.document.object_mut(&id) {
                object.operation_id = operation_id.map(str::to_string);
                changed += 1;
            }
        }
        changed
    }

    /// Create an operation from a profile and assign it to the selection.
    /// Copy a profile's parameters into an existing operation.
    ///
    /// The operation type must match the profile; a mismatch is reported instead
    /// of silently changing the operation. Returns how many parameters changed.
    pub fn apply_profile_to_operation(
        &mut self,
        operation_id: &str,
        profile: &crate::profiles::OperationProfile,
    ) -> std::result::Result<usize, String> {
        let Some(operation) = self
            .document
            .operations
            .iter()
            .find(|operation| operation.id == operation_id)
        else {
            return Err(format!("unknown operation: {operation_id}"));
        };
        if operation.op_type != profile.op_type {
            return Err(format!(
                "profile '{}' is for {} operations, not {}",
                profile.name,
                profile.op_type.label(),
                operation.op_type.label()
            ));
        }
        let changes = operation.params.changes_to(&profile.params);
        if changes.is_empty() {
            return Ok(0);
        }
        let count = changes.len();
        self.record_action("Apply operation profile");
        if let Some(operation) = self
            .document
            .operations
            .iter_mut()
            .find(|operation| operation.id == operation_id)
        {
            operation.params = profile.params.clone();
        }
        Ok(count)
    }

    pub fn apply_operation_profile(
        &mut self,
        profile: &crate::profiles::OperationProfile,
    ) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        self.record_action("Apply operation profile");
        let operation = crate::operations::Operation {
            id: uuid::Uuid::new_v4().to_string(),
            name: profile.name.clone(),
            op_type: profile.op_type,
            params: profile.params.clone(),
            enabled: true,
            depends_on: Vec::new(),
            sub_layers: Vec::new(),
        };
        let id = operation.id.clone();
        self.document.operations.push(operation);
        self.assign_operation(Some(&id))
    }

    /// Apply image preparation settings to every selected image object.
    pub fn apply_image_profile(&mut self, profile: &crate::profiles::ImageProfile) -> usize {
        if self.selection.is_empty() || profile.settings.validate().is_err() {
            return 0;
        }
        self.record_action("Apply image profile");
        let ids = self.selection.ids().to_vec();
        let mut changed = 0;
        for id in ids {
            if let Some(object) = self.document.object_mut(&id) {
                if let Shape::Image(image) = &mut object.shape {
                    image.settings = profile.settings;
                    changed += 1;
                }
            }
        }
        changed
    }

    /// Apply project defaults: work area, grid spacing and snap step.
    pub fn apply_project_profile(&mut self, profile: &crate::profiles::ProjectProfile) -> bool {
        if profile.validate().is_err() {
            return false;
        }
        self.record_action("Apply project profile");
        self.document.width_mm = profile.width_mm;
        self.document.height_mm = profile.height_mm;
        self.canvas.grid_spacing_mm = profile.grid_spacing_mm;
        self.snap_step_mm = profile.snap_mm;
        true
    }

    /// The operation shared by the whole selection, when there is exactly one.
    pub fn selection_operation(&self) -> Option<&str> {
        let mut ids = self.selection.ids().iter().map(|id| {
            self.document
                .object(id)
                .and_then(|object| object.operation_id.as_deref())
        });
        let first = ids.next()??;
        if ids.all(|id| id == Some(first)) {
            self.document
                .operations
                .iter()
                .find(|operation| operation.id == first)
                .map(|operation| operation.id.as_str())
        } else {
            None
        }
    }
}

fn point_in_polygon(point: Point2, polygon: &[Point2]) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        let intersects = (current.y > point.y) != (previous.y > point.y)
            && point.x
                < (previous.x - current.x) * (point.y - current.y) / (previous.y - current.y)
                    + current.x;
        if intersects {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

/// Circle-to-cubic magic constant used for rounded corners.
const CORNER_K: f64 = 0.552_284_749_830_793_6;

/// Fillet all line-line corners of a closed/open polyline-like path.
/// Returns `Err` when any corner cannot fit the radius.
#[allow(clippy::too_many_lines)]
fn fillet_all_path_corners(path: &Path, radius: f64) -> std::result::Result<Path, String> {
    let count = path.segments.len();
    if count < 2 {
        return Err("path has no corners to fillet".to_string());
    }
    if radius <= 1e-9 || !radius.is_finite() {
        return Err("fillet radius must be greater than zero".to_string());
    }

    let is_filletable = |v: usize| -> bool {
        if path.closed {
            let incoming = (v + count - 1) % count;
            matches!(path.segments[incoming], Segment::Line { .. })
                && matches!(path.segments[v], Segment::Line { .. })
        } else {
            v > 0
                && v < count
                && matches!(path.segments[v - 1], Segment::Line { .. })
                && matches!(path.segments[v], Segment::Line { .. })
        }
    };

    let mut any = false;
    let vmax = if path.closed { count } else { count + 1 };
    for v in 0..vmax {
        if is_filletable(v) {
            any = true;
            let (prev, corner, next) = if path.closed {
                let incoming = (v + count - 1) % count;
                (
                    path.segments[incoming].start(),
                    path.segments[incoming].end(),
                    path.segments[v].end(),
                )
            } else {
                (
                    path.segments[v - 1].start(),
                    path.segments[v - 1].end(),
                    path.segments[v].end(),
                )
            };
            let max_r = corner.distance(prev).min(corner.distance(next)) / 2.0;
            if radius > max_r + 1e-9 {
                return Err("fillet radius is larger than a side".to_string());
            }
        }
    }
    if !any {
        return Err("no filletable corners found".to_string());
    }

    let mut out = Path::new();
    out.closed = path.closed;

    if !path.closed {
        let mut current = path.segments[0].start();
        for i in 0..count {
            let seg = path.segments[i];
            match seg {
                Segment::Line { to, .. } => {
                    let end_v = i + 1;
                    if end_v < count && is_filletable(end_v) {
                        let corner = to;
                        let next_to = path.segments[end_v].end();
                        let p0 = point_towards(corner, current, radius);
                        let p3 = point_towards(corner, next_to, radius);
                        let p1 = p0.add(corner.sub(p0).scale(CORNER_K));
                        let p2 = p3.add(corner.sub(p3).scale(CORNER_K));
                        if current.distance(p0) > 1e-9 {
                            out.push(Segment::Line {
                                from: current,
                                to: p0,
                            });
                        }
                        out.push(Segment::Cubic(crate::geometry::CubicBezier {
                            p0,
                            p1,
                            p2,
                            p3,
                        }));
                        current = p3;
                    } else {
                        if current.distance(to) > 1e-9 {
                            out.push(Segment::Line { from: current, to });
                        }
                        current = to;
                    }
                }
                other @ Segment::Cubic(_) => {
                    out.push(other);
                    current = other.end();
                }
            }
        }
        return Ok(out);
    }

    let n = count;
    let fillet_info = |v: usize| -> Option<(Point2, Point2, Point2)> {
        if !is_filletable(v) {
            return None;
        }
        let incoming = (v + n - 1) % n;
        Some((
            path.segments[incoming].start(),
            path.segments[incoming].end(),
            path.segments[v].end(),
        ))
    };
    let mut current = if let Some((prev, corner, _)) = fillet_info(0) {
        point_towards(corner, prev, radius)
    } else {
        path.segments[0].start()
    };
    let start = current;
    for (i, seg) in path.segments.iter().copied().enumerate().take(n) {
        let v_next = (i + 1) % n;
        match seg {
            Segment::Line { .. } => {
                if let Some((_prev, corner, next_to)) = fillet_info(v_next) {
                    let p0 = point_towards(corner, current, radius);
                    let p3 = point_towards(corner, next_to, radius);
                    let p1 = p0.add(corner.sub(p0).scale(CORNER_K));
                    let p2 = p3.add(corner.sub(p3).scale(CORNER_K));
                    if current.distance(p0) > 1e-9 {
                        out.push(Segment::Line {
                            from: current,
                            to: p0,
                        });
                    }
                    out.push(Segment::Cubic(crate::geometry::CubicBezier {
                        p0,
                        p1,
                        p2,
                        p3,
                    }));
                    current = p3;
                } else {
                    let to = if v_next == 0 { start } else { seg.end() };
                    if current.distance(to) > 1e-9 {
                        out.push(Segment::Line { from: current, to });
                    }
                    current = to;
                }
            }
            other @ Segment::Cubic(_) => {
                out.push(other);
                current = other.end();
            }
        }
    }
    if current.distance(start) > 1e-9 {
        if let Some(Segment::Line { to, .. }) = out.segments.last_mut() {
            *to = start;
        } else {
            out.push(Segment::Line {
                from: current,
                to: start,
            });
        }
    }
    Ok(out)
}

/// Index of the nearest point within the tolerance, if any.
fn nearest_corner(points: &[Point2], point: Point2, tolerance: f64) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .map(|(index, corner)| (index, corner.distance(point)))
        .filter(|(_, distance)| *distance <= tolerance)
        .min_by(|left, right| {
            left.1
                .partial_cmp(&right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
}

/// Round one line-line vertex of a path, keeping every other segment.
fn round_path_corner(path: &Path, vertex: usize, radius: f64) -> Option<Path> {
    let count = path.segments.len();
    if count < 2 {
        return None;
    }
    let (incoming, outgoing) = if path.closed {
        if vertex >= count {
            return None;
        }
        ((vertex + count - 1) % count, vertex)
    } else {
        if vertex == 0 || vertex >= count {
            return None;
        }
        (vertex - 1, vertex)
    };
    let Segment::Line {
        from: incoming_from,
        ..
    } = path.segments[incoming]
    else {
        return None;
    };
    let Segment::Line {
        to: outgoing_to, ..
    } = path.segments[outgoing]
    else {
        return None;
    };
    let previous = incoming_from;
    let corner = path.segments[incoming].end();
    let next = outgoing_to;
    let radius = radius
        .min(corner.distance(previous) / 2.0)
        .min(corner.distance(next) / 2.0);
    if radius <= 1e-9 {
        return None;
    }
    let p0 = point_towards(corner, previous, radius);
    let p3 = point_towards(corner, next, radius);
    let p1 = p0.add(corner.sub(p0).scale(CORNER_K));
    let p2 = p3.add(corner.sub(p3).scale(CORNER_K));
    let arc = Segment::Cubic(crate::geometry::CubicBezier { p0, p1, p2, p3 });
    let incoming_line = Segment::Line {
        from: incoming_from,
        to: p0,
    };
    let outgoing_line = Segment::Line {
        from: p3,
        to: outgoing_to,
    };
    let mut segments = Vec::with_capacity(count + 1);
    if path.closed {
        for step in 0..count {
            let index = (incoming + step) % count;
            if step == 0 {
                segments.push(incoming_line);
                segments.push(arc);
                segments.push(outgoing_line);
            } else if index != outgoing {
                segments.push(path.segments[index]);
            }
        }
    } else {
        segments.extend_from_slice(&path.segments[..incoming]);
        segments.push(incoming_line);
        segments.push(arc);
        segments.push(outgoing_line);
        segments.extend_from_slice(&path.segments[outgoing + 1..]);
    }
    let mut rounded = Path::new();
    rounded.closed = path.closed;
    rounded.segments = segments;
    Some(rounded)
}

/// Point at `distance` from `from`, moving towards `towards`.
fn point_towards(from: Point2, towards: Point2, distance: f64) -> Point2 {
    let delta = towards.sub(from);
    let length = delta.x.hypot(delta.y);
    if length <= 1e-12 {
        return from;
    }
    from.add(delta.scale(distance / length))
}

/// Build a path with one polygon corner replaced by a cubic arc.
fn rounded_polygon_corner(
    points: &[Point2],
    closed: bool,
    index: usize,
    radius: f64,
) -> Option<Path> {
    let count = points.len();
    if count < 3 || index >= count || (!closed && (index == 0 || index + 1 == count)) {
        return None;
    }
    let previous = if index == 0 {
        points[count - 1]
    } else {
        points[index - 1]
    };
    let vertex = points[index];
    let next = if index + 1 == count {
        points[0]
    } else {
        points[index + 1]
    };
    let radius = radius
        .min(vertex.distance(previous) / 2.0)
        .min(vertex.distance(next) / 2.0);
    if radius <= 1e-9 {
        return None;
    }
    let p0 = point_towards(vertex, previous, radius);
    let p3 = point_towards(vertex, next, radius);
    let p1 = p0.add(vertex.sub(p0).scale(CORNER_K));
    let p2 = p3.add(vertex.sub(p3).scale(CORNER_K));
    let mut path = Path::new();
    path.closed = closed;
    if closed && index == 0 {
        let mut current = p3;
        for point in points.iter().skip(1) {
            path.push(Segment::Line {
                from: current,
                to: *point,
            });
            current = *point;
        }
        path.push(Segment::Line {
            from: current,
            to: p0,
        });
        path.push(Segment::Cubic(crate::geometry::CubicBezier {
            p0,
            p1,
            p2,
            p3,
        }));
        return Some(path);
    }
    let mut current = points[0];
    for (position, point) in points.iter().enumerate().skip(1) {
        if position == index {
            path.push(Segment::Line {
                from: current,
                to: p0,
            });
            path.push(Segment::Cubic(crate::geometry::CubicBezier {
                p0,
                p1,
                p2,
                p3,
            }));
            current = p3;
        } else {
            path.push(Segment::Line {
                from: current,
                to: *point,
            });
            current = *point;
        }
    }
    if closed {
        path.push(Segment::Line {
            from: current,
            to: points[0],
        });
    }
    Some(path)
}

#[cfg(test)]
#[allow(clippy::assert_is_empty)]
mod tests {
    use super::*;
    use crate::document::Document;

    fn editor() -> EditorState {
        let mut document = Document::new("Test", 200.0, 100.0);
        document.layers[0].name = "Cut".to_string();
        EditorState::new(document)
    }

    #[test]
    fn draw_select_move_delete() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(40.0, 30.0))
            .unwrap();
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.selection.contains(&rect));

        editor.selection.clear();
        assert_eq!(
            editor.object_at(Point2::new(10.0, 20.0), 0.5),
            Some(rect.clone())
        );
        editor.select_at(Point2::new(10.0, 20.0), false, 0.5);
        assert!(editor.selection.contains(&rect));

        editor.move_selection(5.0, 3.0);
        let (min, _) = editor.document.object(&rect).unwrap().bounds().unwrap();
        assert!((min.x - 15.0).abs() < 1e-9);
        assert!((min.y - 13.0).abs() < 1e-9);

        editor.delete_selection();
        assert!(editor.document.objects.is_empty());
    }

    #[test]
    fn undo_redo_restores_drawing() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.undo().is_some());
        assert!(editor.document.objects.is_empty());
        assert!(editor.redo().is_some());
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn line_and_ellipse_have_geometry() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 5.0))
            .unwrap();
        let ellipse = editor
            .add_ellipse(Point2::new(20.0, 10.0), Point2::new(40.0, 30.0))
            .unwrap();
        assert!(
            editor
                .document
                .object(&line)
                .unwrap()
                .world_path()
                .segment_count()
                >= 1
        );
        assert_eq!(
            editor
                .document
                .object(&ellipse)
                .unwrap()
                .world_path()
                .segment_count(),
            4
        );
    }

    #[test]
    fn save_open_round_trip_keeps_geometry() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(1.0, 2.0), Point2::new(11.0, 7.0));
        editor.add_line(Point2::new(0.0, 0.0), Point2::new(5.0, 5.0));
        editor.add_ellipse(Point2::new(20.0, 20.0), Point2::new(30.0, 26.0));

        let path = std::env::temp_dir().join("beamburin_editor_roundtrip.bwp");
        editor.save(&path).unwrap();
        let mut reopened = EditorState::new(Document::default());
        reopened.load(&path).unwrap();
        assert_eq!(reopened.document.objects.len(), 3);
        assert_eq!(
            reopened.document.objects[0].shape,
            editor.document.objects[0].shape
        );
        assert_eq!(
            reopened.document.objects[2].transform,
            editor.document.objects[2].transform
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn locked_layer_cannot_be_selected() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let layer_id = editor.document.layers[0].id.clone();
        editor.document.layer_mut(&layer_id).unwrap().locked = true;
        assert_eq!(editor.object_at(Point2::new(5.0, 5.0), 0.5), None);
        assert_ne!(editor.object_at(Point2::new(0.0, 5.0), 0.5), Some(id));
    }

    #[test]
    fn fill_makes_interior_selectable() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        // Stroke-only rectangle: the middle is not a hit.
        assert_eq!(editor.object_at(Point2::new(5.0, 5.0), 0.5), None);
        editor.document.object_mut(&id).unwrap().style.fill = Some("#ff0000".to_string());
        assert_eq!(editor.object_at(Point2::new(5.0, 5.0), 0.5), Some(id));
    }

    #[test]
    fn operation_assignment_round_trip() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let operation = editor.add_operation("Cut", OperationType::OutlineCutting);
        assert_eq!(editor.assign_operation(Some(&operation)), 1);
        assert_eq!(
            editor.document.object(&id).unwrap().operation_id.as_deref(),
            Some(operation.as_str())
        );
        assert_eq!(editor.selection_operation(), Some(operation.as_str()));
        assert_eq!(editor.assign_operation(None), 1);
        assert_eq!(editor.selection_operation(), None);
    }

    #[test]
    fn assigning_unknown_operation_does_nothing() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let before = editor.document.objects[0].operation_id.clone();
        assert_eq!(editor.assign_operation(Some("missing")), 0);
        assert_eq!(editor.document.objects[0].operation_id, before);
    }

    #[test]
    fn removing_operation_clears_references() {
        use crate::operations::OperationType;

        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let operation = editor.add_operation("Cut", OperationType::OutlineCutting);
        editor.assign_operation(Some(&operation));
        assert!(editor.remove_operation(&operation));
        assert!(
            editor
                .document
                .operations
                .iter()
                .all(|entry| entry.id != operation),
            "the removed entry is still present"
        );
        assert!(editor.document.objects[0].operation_id.is_none());
        assert!(editor.document.validate().is_ok());
        assert!(!editor.remove_operation("missing"));
    }

    #[test]
    fn mixed_selection_has_no_shared_operation() {
        use crate::operations::OperationType;

        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        let first = editor.document.objects[0].id.clone();
        let operation = editor.add_operation("Cut", OperationType::OutlineCutting);
        editor.document.object_mut(&first).unwrap().operation_id = Some(operation.clone());
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        assert_eq!(editor.selection_operation(), None);
    }

    #[test]
    fn applying_profile_creates_operation_and_assigns_it() {
        use crate::profiles::OperationProfile;

        let mut editor = editor();
        let object = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let mut profile =
            OperationProfile::new("Engrave", crate::operations::OperationType::LineEngraving);
        profile.params.speed = 2500.0;
        profile.params.power = 15.0;
        assert_eq!(editor.apply_operation_profile(&profile), 1);
        let operation = editor
            .document
            .operations
            .iter()
            .find(|operation| operation.name == "Engrave")
            .expect("the profile operation was not created");
        assert_eq!(editor.document.operations.len(), 2);
        assert_eq!(operation.params.speed, 2500.0);
        assert_eq!(
            editor
                .document
                .object(&object)
                .unwrap()
                .operation_id
                .as_deref(),
            Some(operation.id.as_str())
        );
    }

    #[test]
    fn applying_profile_without_selection_does_nothing() {
        use crate::profiles::OperationProfile;

        let mut editor = editor();
        let profile = OperationProfile::new("Cut", crate::operations::OperationType::Line);
        assert_eq!(editor.apply_operation_profile(&profile), 0);
        assert!(editor.document.operations.is_empty());
    }

    #[test]
    fn rotate_quarter_turn_swaps_bounds() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 15.0));
        assert!(editor.rotate_selection(std::f64::consts::FRAC_PI_2));
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((max.x - min.x - 5.0).abs() < 1e-6);
        assert!((max.y - min.y - 10.0).abs() < 1e-6);
        // The centre is preserved.
        assert!((f64::midpoint(min.x, max.x) - 15.0).abs() < 1e-6);
    }

    #[test]
    fn scale_doubles_size() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 5.0));
        assert!(editor.scale_selection(2.0, 2.0));
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((max.x - min.x - 20.0).abs() < 1e-6);
        assert!((max.y - min.y - 10.0).abs() < 1e-6);
    }

    #[test]
    fn invalid_scale_is_ignored() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 5.0));
        assert!(!editor.scale_selection(0.0, 1.0));
        assert!(!editor.scale_selection(-1.0, 1.0));
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((max.x - min.x - 10.0).abs() < 1e-6);
    }

    #[test]
    fn flip_keeps_bounds_and_can_be_undone() {
        let mut editor = editor();
        editor.add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0));
        assert!(editor.flip_selection(true));
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((max.x - min.x - 10.0).abs() < 1e-6);
        assert!(editor.undo().is_some());
        let (min, _max) = editor.selected_bounds().unwrap();
        assert!((min.x).abs() < 1e-6);
    }

    #[test]
    fn transforms_require_a_selection() {
        let mut editor = editor();
        assert!(!editor.rotate_selection(1.0));
        assert!(!editor.flip_selection(false));
    }

    #[test]
    fn raise_and_lower_move_one_step_and_keep_the_selected_order() {
        let mut editor = editor();
        let a = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let b = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        let c = editor
            .add_rectangle(Point2::new(40.0, 0.0), Point2::new(50.0, 10.0))
            .unwrap();
        let order = |editor: &EditorState| {
            editor
                .document
                .objects
                .iter()
                .map(|object| object.id.clone())
                .collect::<Vec<_>>()
        };
        editor.selection.clear();
        editor.selection.add(b.clone());
        assert_eq!(editor.raise_selection(), 1);
        assert_eq!(order(&editor), vec![a.clone(), c.clone(), b.clone()]);
        assert_eq!(editor.lower_selection(), 1);
        assert_eq!(order(&editor), vec![a.clone(), b.clone(), c.clone()]);
        // The top object cannot rise and the bottom one cannot fall.
        editor.selection.clear();
        editor.selection.add(c.clone());
        assert_eq!(editor.raise_selection(), 0);
        editor.selection.clear();
        editor.selection.add(a.clone());
        assert_eq!(editor.lower_selection(), 0);
        // A block of two moves together and keeps its internal order.
        editor.selection.clear();
        editor.selection.add(a.clone());
        editor.selection.add(b.clone());
        assert_eq!(editor.raise_selection(), 2);
        assert_eq!(order(&editor), vec![c, a, b]);
    }

    #[test]
    fn weld_unions_every_overlapping_shape_and_undoes_once() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(40.0, 20.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(20.0, 5.0), Point2::new(60.0, 25.0))
            .unwrap();
        let third = editor
            .add_rectangle(Point2::new(40.0, 10.0), Point2::new(80.0, 30.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        editor.selection.add(third);
        assert_eq!(editor.weld_selection().unwrap(), 1);
        assert_eq!(editor.document.objects.len(), 1);
        let (min, max) = editor.document.objects[0].bounds().unwrap();
        assert!((min.x).abs() < 1e-6);
        assert!((max.x - 80.0).abs() < 1e-6);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 3);
    }

    #[test]
    fn weld_keeps_disjoint_groups_apart_and_rejects_open_paths() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        editor.select_all();
        assert_eq!(editor.weld_selection().unwrap(), 2);
        assert_eq!(editor.document.objects.len(), 2);
        // An open path cannot be welded.
        let layer = editor.document.layers[0].id.clone();
        let open = Path::from_points(&[(0.0, 0.0), (5.0, 5.0)], false);
        editor
            .document
            .add_object(Object::new(layer, Shape::Path(open)));
        editor.select_all();
        assert!(editor.weld_selection().is_err());
    }

    #[test]
    fn corner_radius_applies_to_rectangles_and_clamps_to_half_the_side() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 6.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 20.0))
            .unwrap();
        let ellipse = editor
            .add_ellipse(Point2::new(40.0, 0.0), Point2::new(50.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second.clone());
        editor.selection.add(ellipse.clone());
        assert_eq!(editor.set_corner_radius(3.0), 2);
        for id in [&first, &second] {
            let Shape::Rect { corner_radius, .. } = &editor.document.object(id).unwrap().shape
            else {
                panic!("the rectangle turned into another shape");
            };
            assert!((corner_radius - 3.0).abs() < 1e-9);
        }
        assert!(matches!(
            editor.document.object(&ellipse).unwrap().shape,
            Shape::Ellipse { .. }
        ));
        assert_eq!(editor.set_corner_radius(100.0), 2);
        let Shape::Rect { corner_radius, .. } = &editor.document.object(&first).unwrap().shape
        else {
            panic!("the rectangle turned into another shape");
        };
        assert!((corner_radius - 3.0).abs() < 1e-9);
        assert!(editor.undo().is_some());
        let Shape::Rect { corner_radius, .. } = &editor.document.object(&first).unwrap().shape
        else {
            panic!("the rectangle turned into another shape");
        };
        assert!((corner_radius - 3.0).abs() < 1e-9);
    }

    #[test]
    fn convert_to_path_keeps_the_shape_in_place_and_undoes_once() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let ellipse = editor
            .add_ellipse(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        let before = editor.document.object(&rect).unwrap().bounds().unwrap();
        editor.selection.clear();
        editor.selection.add(rect.clone());
        editor.selection.add(ellipse.clone());
        assert_eq!(editor.convert_selection_to_paths(), 2);
        assert!(matches!(
            editor.document.object(&rect).unwrap().shape,
            Shape::Path(_)
        ));
        assert!(matches!(
            editor.document.object(&ellipse).unwrap().shape,
            Shape::Path(_)
        ));
        let after = editor.document.object(&rect).unwrap().bounds().unwrap();
        assert!((after.0.x - before.0.x).abs() < 1e-9);
        assert!((after.0.y - before.0.y).abs() < 1e-9);
        assert!((after.1.x - before.1.x).abs() < 1e-9);
        assert!((after.1.y - before.1.y).abs() < 1e-9);
        // Converting again is a no-op while both are already paths.
        assert_eq!(editor.convert_selection_to_paths(), 0);
        assert!(editor.undo().is_some());
        assert!(matches!(
            editor.document.object(&rect).unwrap().shape,
            Shape::Rect { .. }
        ));
    }

    #[test]
    fn convert_to_bitmap_replaces_selection_with_image() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(10.0, 20.0), Point2::new(30.0, 40.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(rect.clone());
        let id = editor.convert_selection_to_bitmap(96.0).unwrap();
        assert_eq!(editor.document.objects.len(), 1);
        let obj = editor.document.object(&id).unwrap();
        let Shape::Image(img) = &obj.shape else {
            panic!("expected image")
        };
        assert!(img.width_px > 0 && img.height_px > 0);
        let bounds = obj.bounds().unwrap();
        assert!((bounds.0.x - 10.0).abs() < 1e-6);
        assert!((bounds.0.y - 20.0).abs() < 1e-6);
        assert!(editor.undo().is_some());
        assert!(editor.document.object(&rect).is_some());
    }

    #[test]
    fn convert_to_cut_sets_outline_cutting_mode() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let layer_id = editor.document.object(&rect).unwrap().layer_id.clone();
        let op = editor.add_operation("FillOp", crate::operations::OperationType::Fill);
        if let Some(layer) = editor.document.layer_mut(&layer_id) {
            layer.operation_id = Some(op.clone());
        }
        if let Some(obj) = editor.document.object_mut(&rect) {
            obj.operation_id = Some(op.clone());
        }
        editor.selection.clear();
        editor.selection.add(rect.clone());
        let _changed = editor.convert_selection_to_cut();
        let op_id = editor
            .document
            .layer(&layer_id)
            .unwrap()
            .operation_id
            .clone()
            .unwrap();
        let op = editor
            .document
            .operations
            .iter()
            .find(|o| o.id == op_id)
            .unwrap();
        assert_eq!(op.op_type, crate::operations::OperationType::OutlineCutting);
        assert!(editor.undo().is_some());
    }

    #[test]
    fn reload_image_follows_the_file_and_drops_a_crop_that_no_longer_fits() {
        let path = std::env::temp_dir().join("bw_reload_image.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 0, 255]))
            .save(&path)
            .unwrap();
        let document = crate::import::raster::import_raster(&path).unwrap();
        let mut editor = editor();
        editor.set_document(document);
        let id = editor.document.objects[0].id.clone();
        if let Shape::Image(image) = &mut editor.document.objects[0].shape {
            image.settings.mode = crate::objects::ImageMode::Stucki;
            image.crop = Some(crate::objects::ImageCrop {
                x: 0,
                y: 0,
                width: 4,
                height: 4,
            });
        }
        image::RgbaImage::from_pixel(12, 6, image::Rgba([0, 0, 0, 255]))
            .save(&path)
            .unwrap();
        assert_eq!(editor.reload_image(&id).unwrap(), (12, 6));
        let Shape::Image(image) = &editor.document.objects[0].shape else {
            panic!("the object is not an image");
        };
        assert_eq!((image.width_px, image.height_px), (12, 6));
        assert_eq!(image.settings.mode, crate::objects::ImageMode::Stucki);
        assert!(image.crop.is_some());
        image::RgbaImage::from_pixel(3, 3, image::Rgba([0, 0, 0, 255]))
            .save(&path)
            .unwrap();
        assert_eq!(editor.reload_image(&id).unwrap(), (3, 3));
        let Shape::Image(image) = &editor.document.objects[0].shape else {
            panic!("the object is not an image");
        };
        assert!(image.crop.is_none(), "the stale crop survived");
        assert!(editor.undo().is_some());
        let Shape::Image(image) = &editor.document.objects[0].shape else {
            panic!("the object is not an image");
        };
        assert_eq!((image.width_px, image.height_px), (12, 6));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_barcode_is_one_grouped_undo_step() {
        let mut editor = editor();
        let count = editor.insert_barcode("AB", 0.5, 10.0, false).unwrap();
        assert_eq!(count, 20);
        assert_eq!(editor.document.objects.len(), 20);
        let group = editor.document.objects[0].group_id.clone();
        assert!(group.is_some());
        assert!(
            editor
                .document
                .objects
                .iter()
                .all(|object| object.group_id == group)
        );
        assert!(
            editor
                .document
                .objects
                .iter()
                .all(|object| object.operation_id.is_some())
        );
        assert_eq!(editor.selection.len(), 20);
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((min.x).abs() < 1e-9);
        assert!((max.y - 10.0).abs() < 1e-9);
        assert!((max.x - crate::barcode::width_mm("AB", 0.5).unwrap()).abs() < 1e-6);
        assert!(editor.undo().is_some());
        assert!(editor.document.objects.is_empty());
    }

    #[test]
    fn a_barcode_label_is_outlined_and_grouped_with_the_bars() {
        let mut editor = editor();
        let bars = editor.insert_barcode("AB", 0.5, 10.0, true).unwrap();
        assert_eq!(bars, 20);
        let objects = editor.document.objects.len();
        assert!(objects > bars, "the label did not add outlines");
        let text_objects = editor
            .document
            .objects
            .iter()
            .filter(|object| object.name == "Barcode text")
            .count();
        assert!(text_objects > 0);
        let group = editor.document.objects[0].group_id.clone();
        assert!(group.is_some());
        assert!(
            editor
                .document
                .objects
                .iter()
                .all(|object| object.group_id == group)
        );
        assert!(editor.undo().is_some());
        assert!(editor.document.objects.is_empty());
    }

    #[test]
    fn move_selection_to_places_the_minimum_corner_and_undoes_once() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(30.0, 30.0), Point2::new(40.0, 40.0))
            .unwrap();
        editor.selection.add(first);
        editor.selection.add(second);
        assert!(editor.move_selection_to(5.0, 7.0));
        let (min, _) = editor.selected_bounds().unwrap();
        assert!((min.x - 5.0).abs() < 1e-9);
        assert!((min.y - 7.0).abs() < 1e-9);
        assert!(editor.history.can_undo());
        editor.undo();
        let (min, _) = editor.selected_bounds().unwrap();
        assert!((min.x - 10.0).abs() < 1e-9);
        assert!((min.y - 10.0).abs() < 1e-9);
        assert!(!editor.move_selection_to(10.0, 10.0));
    }

    #[test]
    fn select_contained_shapes_keeps_the_container_and_the_inside_objects() {
        let mut editor = editor();
        let outer = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(100.0, 100.0))
            .unwrap();
        let inner = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
            .unwrap();
        let outside = editor
            .add_rectangle(Point2::new(120.0, 0.0), Point2::new(130.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(outer.clone());
        assert_eq!(editor.select_contained_shapes(), 1);
        assert!(editor.selection.contains(&outer));
        assert!(editor.selection.contains(&inner));
        assert!(!editor.selection.contains(&outside));
        // Without exactly one container nothing is added.
        assert_eq!(editor.select_contained_shapes(), 0);
    }

    #[test]
    fn select_open_shapes_skips_closed_and_plain_shapes() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let open = Path::from_points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false);
        let open_id = {
            let object = Object::new(layer.clone(), Shape::Path(open));
            let id = object.id.clone();
            editor.document.add_object(object);
            id
        };
        let closed = Path::from_points(&[(20.0, 0.0), (30.0, 0.0), (30.0, 10.0)], true);
        editor
            .document
            .add_object(Object::new(layer.clone(), Shape::Path(closed)));
        editor.add_rectangle(Point2::new(40.0, 0.0), Point2::new(50.0, 10.0));
        editor.select_open_shapes();
        assert_eq!(editor.selection.len(), 1);
        assert!(editor.selection.contains(&open_id));
    }

    #[test]
    fn align_left_matches_selection_bounds() {
        use crate::editor::alignment::AlignMode;

        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.add_rectangle(Point2::new(30.0, 20.0), Point2::new(40.0, 30.0));
        editor.select_all();
        assert!(editor.align_selection(AlignMode::Left));
        for object in &editor.document.objects {
            let (min, _) = object.bounds().unwrap();
            assert!((min.x).abs() < 1e-9);
        }
    }

    #[test]
    fn fillet_selection_rounds_rectangle_and_rejects_large_radius() {
        let mut ed = editor();
        let rect = ed
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(20.0, 10.0))
            .unwrap();
        ed.selection.clear();
        ed.selection.add(rect.clone());
        let changed = ed.fillet_selection(2.0).unwrap();
        assert_eq!(changed, 1);
        let obj = ed.document.object(&rect).unwrap();
        assert!(matches!(obj.shape, Shape::Path(_)));
        let (min, max) = obj.bounds().unwrap();
        assert!((min.x - 0.0).abs() < 1e-6);
        assert!((max.x - 20.0).abs() < 1e-6);
        assert!((min.y - 0.0).abs() < 1e-6);
        assert!((max.y - 10.0).abs() < 1e-6);
        assert!(ed.undo().is_some());

        let mut ed2 = editor();
        let rect2 = ed2
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(20.0, 10.0))
            .unwrap();
        ed2.selection.clear();
        ed2.selection.add(rect2);
        let err = ed2.fillet_selection(6.0).unwrap_err();
        assert!(err.contains("larger than a side"));
    }

    #[test]
    fn fillet_selection_rounds_internal_corner() {
        let mut ed = editor();
        let path = crate::geometry::Path::from_points(
            &[
                (0.0, 0.0),
                (20.0, 0.0),
                (20.0, 10.0),
                (10.0, 10.0),
                (10.0, 20.0),
                (0.0, 20.0),
            ],
            true,
        );
        let layer = ed.active_layer_id.clone();
        let obj = ed
            .document
            .add_object(Object::new(layer, Shape::Path(path)));
        let obj_id = obj.id.clone();
        ed.selection.clear();
        ed.selection.add(obj_id.clone());
        let changed = ed.fillet_selection(1.0).unwrap();
        assert_eq!(changed, 1);
        let shape = &ed.document.object(&obj_id).unwrap().shape;
        let Shape::Path(p) = shape else {
            panic!("expected path")
        };
        assert!(
            p.segments
                .iter()
                .any(|s| matches!(s, crate::geometry::path::Segment::Cubic(_)))
        );
    }

    #[test]
    fn move_selection_to_page_anchor_corners_and_sides() {
        use super::super::alignment::PageAnchor;
        let mut editor = editor();
        editor.document.width_mm = 200.0;
        editor.document.height_mm = 100.0;
        let rect = editor
            .add_rectangle(Point2::new(50.0, 30.0), Point2::new(70.0, 50.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(rect.clone());
        let margin = 5.0;
        let check = |editor: &mut EditorState, anchor: PageAnchor, ex: f64, ey: f64| {
            editor.selection.clear();
            editor.selection.add(rect.clone());
            assert!(editor.move_selection_to_page_anchor(anchor, margin));
            let (min, max) = editor.document.object(&rect).unwrap().bounds().unwrap();
            assert!(
                (min.x - ex).abs() < 1e-6,
                "{anchor:?} min.x {} != {ex}",
                min.x
            );
            assert!(
                (min.y - ey).abs() < 1e-6,
                "{anchor:?} min.y {} != {ey}",
                min.y
            );
            assert!((max.x - (ex + 20.0)).abs() < 1e-6);
            assert!((max.y - (ey + 20.0)).abs() < 1e-6);
        };
        check(&mut editor, PageAnchor::BottomLeft, 5.0, 5.0);
        check(&mut editor, PageAnchor::BottomRight, 175.0, 5.0);
        check(&mut editor, PageAnchor::TopLeft, 5.0, 75.0);
        check(&mut editor, PageAnchor::TopRight, 175.0, 75.0);
        check(&mut editor, PageAnchor::BottomCenter, 90.0, 5.0);
        check(&mut editor, PageAnchor::TopCenter, 90.0, 75.0);
        check(&mut editor, PageAnchor::MiddleLeft, 5.0, 40.0);
        check(&mut editor, PageAnchor::MiddleRight, 175.0, 40.0);
        assert!(editor.undo().is_some());
    }

    #[test]
    fn move_selection_together_keeps_relative_distances() {
        use super::super::alignment::MoveAxis;
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(50.0, 30.0), Point2::new(60.0, 40.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second.clone());
        let bounds =
            |state: &EditorState, id: &str| state.document.object(id).unwrap().bounds().unwrap();
        let (first_min, _) = bounds(&editor, &first);
        let (second_min, _) = bounds(&editor, &second);
        let gap = (second_min.x - first_min.x, second_min.y - first_min.y);
        let undo_len = editor.history.undo_len();

        assert!(editor.move_selection_together(MoveAxis::Horizontal, 12.5));
        let (first_h, _) = bounds(&editor, &first);
        let (second_h, _) = bounds(&editor, &second);
        assert!((first_h.x - (first_min.x + 12.5)).abs() < 1e-9);
        assert!((second_h.x - (second_min.x + 12.5)).abs() < 1e-9);
        assert!((first_h.y - first_min.y).abs() < 1e-9);
        assert!((second_h.y - second_min.y).abs() < 1e-9);
        assert!((second_h.x - first_h.x - gap.0).abs() < 1e-9);
        assert!((second_h.y - first_h.y - gap.1).abs() < 1e-9);

        assert!(editor.move_selection_together(MoveAxis::Vertical, -4.0));
        let (first_v, _) = bounds(&editor, &first);
        let (second_v, _) = bounds(&editor, &second);
        assert!((first_v.x - first_h.x).abs() < 1e-9);
        assert!((second_v.x - second_h.x).abs() < 1e-9);
        assert!((first_v.y - (first_h.y - 4.0)).abs() < 1e-9);
        assert!((second_v.y - (second_h.y - 4.0)).abs() < 1e-9);
        assert!((second_v.x - first_v.x - gap.0).abs() < 1e-9);
        assert!((second_v.y - first_v.y - gap.1).abs() < 1e-9);
        assert_eq!(editor.history.undo_len(), undo_len + 2);

        assert_eq!(editor.undo().as_deref(), Some("Move selection together"));
        assert_eq!(editor.undo().as_deref(), Some("Move selection together"));
        let (first_undone, _) = bounds(&editor, &first);
        let (second_undone, _) = bounds(&editor, &second);
        assert!((first_undone.x - first_min.x).abs() < 1e-9);
        assert!((first_undone.y - first_min.y).abs() < 1e-9);
        assert!((second_undone.x - second_min.x).abs() < 1e-9);
        assert!((second_undone.y - second_min.y).abs() < 1e-9);
    }

    #[test]
    fn move_selection_together_rejects_invalid_requests_without_history() {
        use super::super::alignment::MoveAxis;
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(id.clone());
        editor.document.object_mut(&id).unwrap().locked = true;
        let before = editor.document.clone();
        let undo_len = editor.history.undo_len();

        assert!(!editor.move_selection_together(MoveAxis::Horizontal, 0.0));
        assert!(!editor.move_selection_together(MoveAxis::Vertical, f64::NAN));
        assert!(!editor.move_selection_together(MoveAxis::Horizontal, f64::INFINITY));
        assert!(!editor.move_selection_together(MoveAxis::Horizontal, 5.0));
        editor.selection.clear();
        assert!(!editor.move_selection_together(MoveAxis::Horizontal, 5.0));
        assert_eq!(editor.document, before);
        assert_eq!(editor.history.undo_len(), undo_len);
    }

    #[test]
    fn single_object_aligns_to_page() {
        use crate::editor::alignment::AlignMode;

        let mut editor = editor();
        editor.add_rectangle(Point2::new(30.0, 20.0), Point2::new(40.0, 30.0));
        assert!(editor.align_selection(AlignMode::Left));
        let (min, _) = editor.selected_bounds().unwrap();
        assert!((min.x).abs() < 1e-9);
        assert!(editor.align_selection(AlignMode::Top));
        let (_, max) = editor.selected_bounds().unwrap();
        assert!((max.y - editor.document.height_mm).abs() < 1e-9);
    }

    #[test]
    fn rounding_one_corner_keeps_the_others_sharp() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        assert!(editor.round_corner_at(Point2::new(0.0, 0.0), 0.5, 2.0));
        let object = editor.document.object(&id).unwrap();
        let crate::document::Shape::Path(path) = &object.shape else {
            panic!("the rectangle did not become a path");
        };
        assert_eq!(
            path.segments
                .iter()
                .filter(|segment| matches!(segment, Segment::Cubic(_)))
                .count(),
            1
        );
        let (min, max) = object.bounds().unwrap();
        assert!(min.x.abs() < 1e-9 && min.y.abs() < 1e-9);
        assert!((max.x - 10.0).abs() < 1e-9 && (max.y - 10.0).abs() < 1e-9);
        assert!(editor.round_corner_at(Point2::new(10.0, 10.0), 0.5, 3.0));
        let object = editor.document.object(&id).unwrap();
        let crate::document::Shape::Path(path) = &object.shape else {
            panic!("the object is not a path");
        };
        assert_eq!(
            path.segments
                .iter()
                .filter(|segment| matches!(segment, Segment::Cubic(_)))
                .count(),
            2
        );
        assert!(!editor.round_corner_at(Point2::new(50.0, 50.0), 0.5, 2.0));
    }

    #[test]
    fn round_corner_anywhere_reaches_an_unselected_object() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        assert!(editor.round_corner_anywhere(Point2::new(10.0, 0.0), 0.5, 2.0));
        let object = editor.document.object(&id).unwrap();
        let crate::document::Shape::Path(path) = &object.shape else {
            panic!("the unselected rectangle did not become a path");
        };
        assert_eq!(
            path.segments
                .iter()
                .filter(|segment| matches!(segment, Segment::Cubic(_)))
                .count(),
            1
        );
        assert!(!editor.round_corner_anywhere(Point2::new(50.0, 50.0), 0.5, 2.0));
    }

    #[test]
    fn match_width_uses_the_first_selected_object_as_reference() {
        let mut editor = editor();
        let reference = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(20.0, 10.0))
            .unwrap();
        let other = editor
            .add_rectangle(Point2::new(30.0, 20.0), Point2::new(40.0, 30.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(reference);
        editor.selection.add(other.clone());
        assert!(editor.match_selection_size(true));
        let (min, max) = editor.document.object(&other).unwrap().bounds().unwrap();
        assert!((max.x - min.x - 20.0).abs() < 1e-9, "width not matched");
        assert!((max.y - min.y - 10.0).abs() < 1e-9, "height should stay");
        assert!((f64::midpoint(min.x, max.x) - 35.0).abs() < 1e-9);
        assert!((f64::midpoint(min.y, max.y) - 25.0).abs() < 1e-9);
        assert!(editor.undo().is_some());
        let (min, max) = editor.document.object(&other).unwrap().bounds().unwrap();
        assert!((max.x - min.x - 10.0).abs() < 1e-9, "undo did not restore");
    }

    #[test]
    fn match_height_uses_the_first_selected_object_as_reference() {
        let mut editor = editor();
        let reference = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 30.0))
            .unwrap();
        let other = editor
            .add_rectangle(Point2::new(20.0, 10.0), Point2::new(40.0, 20.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(reference);
        editor.selection.add(other.clone());
        assert!(editor.match_selection_size(false));
        let (min, max) = editor.document.object(&other).unwrap().bounds().unwrap();
        assert!((max.y - min.y - 30.0).abs() < 1e-9, "height not matched");
        assert!((max.x - min.x - 20.0).abs() < 1e-9, "width should stay");
    }

    #[test]
    fn match_size_needs_two_editable_objects_and_a_change() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        assert!(!editor.match_selection_size(true));
        assert!(!editor.match_selection_size(false));
        editor.add_rectangle(Point2::new(20.0, 20.0), Point2::new(30.0, 30.0));
        editor.select_all();
        assert!(!editor.match_selection_size(true), "nothing to change");
        let locked = editor
            .add_rectangle(Point2::new(40.0, 20.0), Point2::new(70.0, 30.0))
            .unwrap();
        editor.document.object_mut(&locked).unwrap().locked = true;
        editor.select_all();
        editor.selection.add(locked);
        assert!(
            !editor.match_selection_size(true),
            "the locked object is the only different one"
        );
    }

    #[test]
    fn distribute_evens_centres() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0));
        editor.add_rectangle(Point2::new(80.0, 0.0), Point2::new(90.0, 10.0));
        editor.select_all();
        assert!(editor.distribute_selection(true));
        let mut centers: Vec<f64> = editor
            .document
            .objects
            .iter()
            .map(|object| {
                let (min, max) = object.bounds().unwrap();
                f64::midpoint(min.x, max.x)
            })
            .collect();
        centers.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((centers[1] - centers[0] - (centers[2] - centers[1])).abs() < 1e-9);
    }

    #[test]
    fn distribute_requires_three_objects() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0));
        editor.select_all();
        assert!(!editor.distribute_selection(true));
        assert!(!editor.distribute_selection(false));
    }

    #[test]
    fn image_profile_applies_to_selected_images_only() {
        use crate::objects::{ImageMode, ImageObject};
        use crate::profiles::ImageProfile;

        let mut editor = editor();
        let layer_id = editor.document.layers[0].id.clone();
        editor.document.add_object(Object::new(
            layer_id.clone(),
            Shape::Image(ImageObject::new("photo.png", 10, 10, 96.0)),
        ));
        editor.document.add_object(Object::new(
            layer_id,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        ));
        editor.select_all();
        let mut profile = ImageProfile::new("Dither");
        profile.settings.mode = ImageMode::FloydSteinberg;
        profile.settings.contrast = 1.4;
        assert_eq!(editor.apply_image_profile(&profile), 1);
        match &editor.document.objects[0].shape {
            Shape::Image(image) => {
                assert_eq!(image.settings.mode, ImageMode::FloydSteinberg);
                assert!((image.settings.contrast - 1.4).abs() < 1e-9);
            }
            other => panic!("unexpected shape: {other:?}"),
        }
    }

    #[test]
    fn image_profile_without_selection_does_nothing() {
        use crate::profiles::ImageProfile;
        let mut editor = editor();
        assert_eq!(editor.apply_image_profile(&ImageProfile::new("x")), 0);
    }

    #[test]
    fn project_profile_sets_work_area_and_can_be_undone() {
        use crate::profiles::ProjectProfile;

        let mut editor = editor();
        let before = editor.document.width_mm;
        let profile = ProjectProfile::new("Small", 120.0, 80.0);
        assert!(editor.apply_project_profile(&profile));
        assert_eq!(editor.document.width_mm, 120.0);
        assert_eq!(editor.document.height_mm, 80.0);
        assert_eq!(editor.canvas.grid_spacing_mm, 10.0);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.width_mm, before);
    }

    #[test]
    fn invalid_project_profile_is_rejected() {
        use crate::profiles::ProjectProfile;

        let mut editor = editor();
        let mut profile = ProjectProfile::new("Bad", 0.0, 80.0);
        assert!(!editor.apply_project_profile(&profile));
        profile.width_mm = 100.0;
        profile.snap_mm = 0.0;
        assert!(!editor.apply_project_profile(&profile));
    }

    #[test]
    fn polygon_has_the_requested_number_of_sides() {
        let mut editor = editor();
        let id = editor
            .add_polygon(Point2::new(20.0, 20.0), Point2::new(30.0, 20.0), 6)
            .unwrap();
        let path = editor.document.object(&id).unwrap().world_path();
        assert!(path.closed);
        assert_eq!(path.segment_count(), 6);
        let (min, max) = editor.document.object(&id).unwrap().bounds().unwrap();
        assert!((min.x - 10.0).abs() < 1e-6);
        assert!((max.x - 30.0).abs() < 1e-6);
    }

    #[test]
    fn polygon_rejects_invalid_parameters() {
        let mut editor = editor();
        assert!(
            editor
                .add_polygon(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0), 2)
                .is_none()
        );
        assert!(
            editor
                .add_polygon(Point2::new(0.0, 0.0), Point2::new(0.0, 0.0), 6)
                .is_none()
        );
        assert_eq!(editor.document.objects.len(), 0);
    }

    #[test]
    fn polygon_is_undoable() {
        let mut editor = editor();
        editor.add_polygon(Point2::new(20.0, 20.0), Point2::new(25.0, 20.0), 5);
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 0);
    }

    #[test]
    fn freehand_stroke_becomes_a_polyline() {
        let mut editor = editor();
        let points = [
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 0.0),
            Point2::new(2.0, 1.0),
        ];
        let id = editor.add_polyline(&points, false).unwrap();
        let path = editor.document.object(&id).unwrap().world_path();
        assert_eq!(path.segment_count(), 2);
        assert!(!path.closed);
    }

    #[test]
    fn freehand_drops_duplicate_points_and_rejects_short_strokes() {
        let mut editor = editor();
        let points = [
            Point2::new(0.0, 0.0),
            Point2::new(0.0, 0.0),
            Point2::new(0.0, 0.0),
        ];
        assert!(editor.add_polyline(&points, false).is_none());
        let points = [Point2::new(0.0, 0.0), Point2::new(10.0, 0.0)];
        let id = editor.add_polyline(&points, true).unwrap();
        let path = editor.document.object(&id).unwrap().world_path();
        assert!(path.closed);
    }

    #[test]
    fn grid_duplication_places_copies_on_the_grid() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        assert_eq!(editor.duplicate_grid(2, 3, 20.0, 15.0), 5);
        assert_eq!(editor.document.objects.len(), 6);
        assert_eq!(editor.selection.len(), 5);
        let mut xs: Vec<f64> = editor
            .document
            .objects
            .iter()
            .map(|object| object.bounds().unwrap().0.x)
            .collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        assert_eq!(xs, vec![0.0, 20.0]);
    }

    #[test]
    fn grid_duplication_rejects_invalid_counts() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        assert_eq!(editor.duplicate_grid(0, 2, 10.0, 10.0), 0);
        assert_eq!(editor.duplicate_grid(2, 0, 10.0, 10.0), 0);
        assert_eq!(editor.duplicate_grid(101, 1, 10.0, 10.0), 0);
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn grid_duplication_is_undoable() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.duplicate_grid(2, 2, 20.0, 20.0);
        assert_eq!(editor.document.objects.len(), 4);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn grouping_selects_and_ungroups_together() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second.clone());
        assert!(editor.group_selection());
        assert_eq!(editor.group_members(&first).unwrap().len(), 2);
        editor.selection.clear();
        editor.select_at(Point2::new(0.0, 5.0), false, 0.5);
        assert_eq!(editor.selection.len(), 2);
        assert!(editor.ungroup_selection());
        assert!(editor.group_members(&first).is_none());
    }

    #[test]
    fn layers_can_be_duplicated_with_their_objects() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let layer = editor.document.layers[0].id.clone();
        let copy = editor.duplicate_layer(&layer).unwrap();
        assert_ne!(copy, layer);
        assert_eq!(editor.document.layers.len(), 2);
        assert_eq!(editor.document.objects.len(), 2);
        assert_eq!(
            editor
                .document
                .objects
                .iter()
                .filter(|object| object.layer_id == copy)
                .count(),
            1
        );
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.duplicate_layer("missing").is_none());
    }

    #[test]
    fn duplicating_a_layer_relinks_holes_to_the_copied_parent() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let mut outer = Object::new(
            layer.clone(),
            Shape::Rect {
                width: 20.0,
                height: 20.0,
                corner_radius: 0.0,
            },
        );
        outer.name = "Outer".to_string();
        let outer_id = outer.id.clone();
        let mut hole = Object::new(
            layer,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        hole.name = "Hole".to_string();
        hole.hole_of = Some(outer_id);
        editor.document.add_object(outer);
        editor.document.add_object(hole);
        let layer = editor.document.layers[0].id.clone();

        let copy = editor.duplicate_layer(&layer).unwrap();

        let copies: Vec<&Object> = editor
            .document
            .objects
            .iter()
            .filter(|object| object.layer_id == copy)
            .collect();
        assert_eq!(copies.len(), 2);
        let copy_outer = copies.iter().find(|object| object.name == "Outer").unwrap();
        let copy_hole = copies.iter().find(|object| object.name == "Hole").unwrap();
        assert_eq!(
            copy_hole.hole_of.as_deref(),
            Some(copy_outer.id.as_str()),
            "the copied hole points at the original parent"
        );
    }

    #[test]
    fn layers_can_be_reordered_for_the_cut_order() {
        let mut editor = editor();
        let first = editor.document.layers[0].id.clone();
        let second = editor.document.add_layer("Second").id.clone();
        let third = editor.document.add_layer("Third").id.clone();
        assert!(editor.move_layer(&third, -1));
        let ids: Vec<&str> = editor
            .document
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect();
        assert_eq!(ids, vec![first.as_str(), third.as_str(), second.as_str()]);
        let orders: Vec<u32> = editor
            .document
            .layers
            .iter()
            .map(|layer| layer.order)
            .collect();
        assert_eq!(
            orders,
            vec![0, 1, 2],
            "order must follow the layer sequence"
        );
        assert!(!editor.move_layer(&third, -5));
        assert!(!editor.move_layer("missing", 1));
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.layers[0].id, first);
        assert_eq!(editor.document.layers[2].id, third);
    }

    #[test]
    fn choosing_a_colour_creates_one_cut_entry() {
        let mut editor = editor();
        let id = editor.ensure_operation_for_colour("#E53935");
        assert_eq!(editor.document.operations.len(), 1);
        let operation = &editor.document.operations[0];
        assert_eq!(operation.id, id);
        assert_eq!(operation.params.color, "#e53935");
        assert_eq!(operation.name, "C00");
        assert_eq!(editor.ensure_operation_for_colour("#e53935"), id);
        assert_eq!(
            editor.document.operations.len(),
            1,
            "a second choice reuses the same entry"
        );
        assert_eq!(
            editor.operation_for_colour("#e53935").as_deref(),
            Some(id.as_str())
        );
        assert!(editor.operation_for_colour("#123456").is_none());
    }

    #[test]
    fn objects_are_grouped_by_their_drawing_colour() {
        let mut editor = editor();
        let a = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let b = editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0))
            .unwrap();
        let c = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(24.0, 4.0))
            .unwrap();
        for (id, colour) in [(&a, "#ff0000"), (&b, "#ff0000"), (&c, "#00ff00")] {
            editor.document.object_mut(id).unwrap().color = Some(colour.to_string());
        }
        editor.selection.clear();
        assert_eq!(editor.group_by_colour(), (1, 2));
        let first = editor.document.object(&a).unwrap().group_id.clone();
        assert_eq!(editor.document.object(&b).unwrap().group_id, first);
        assert!(editor.document.object(&c).unwrap().group_id.is_none());
        assert!(editor.undo().is_some());
        assert!(editor.document.object(&a).unwrap().group_id.is_none());
        editor.selection.add(a.clone());
        assert_eq!(
            editor.group_by_colour(),
            (1, 2),
            "the selected colour groups"
        );
        assert!(editor.undo().is_some());
        editor.selection.clear();
        editor.selection.add(c.clone());
        assert_eq!(
            editor.group_by_colour(),
            (0, 0),
            "a lone colour is not a group"
        );
    }

    #[test]
    fn objects_are_selected_by_their_drawing_colour() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        editor.add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0));
        editor.document.objects[0].color = Some("#e53935".to_string());
        editor.document.objects[1].color = None;
        let layer = editor.document.layers[0].id.clone();
        editor.document.layer_mut(&layer).unwrap().color = "#1e88e5".to_string();
        editor.selection.clear();
        assert_eq!(editor.select_by_color("#E53935"), 1);
        assert!(editor.selection.contains(&editor.document.objects[0].id));
        assert_eq!(
            editor.select_by_color("#1e88e5"),
            1,
            "the layer colour is the fallback"
        );
        assert!(editor.selection.contains(&editor.document.objects[1].id));
        assert_eq!(editor.select_by_color("not-a-colour"), 0);
    }

    #[test]
    fn layer_objects_can_be_selected_and_grouped() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        editor.add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0));
        let layer = editor.document.layers[0].id.clone();
        let other = editor.document.add_layer("Other").id.clone();
        editor.selection.clear();
        assert_eq!(editor.select_layer_objects(&layer), 2);
        assert_eq!(editor.select_layer_objects(&other), 0);
        assert_eq!(editor.group_layer_objects(&layer), 2);
        assert!(editor.document.objects[0].group_id.is_some());
        assert_eq!(editor.group_layer_objects(&other), 0);
    }

    #[test]
    fn objects_are_selected_by_colour() {
        use crate::document::Style;

        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        editor.add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0));
        editor.document.objects[0].style = Style {
            stroke: Some("#ff0000".to_string()),
            fill: None,
            stroke_width_mm: 0.2,
        };
        editor.selection.clear();
        assert_eq!(editor.select_by_color("#FF0000"), 1);
        assert!(editor.selection.contains(&editor.document.objects[0].id));
        assert_eq!(editor.select_by_color("not-a-colour"), 0);
    }

    #[test]
    fn group_selection_can_be_disabled() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second);
        assert!(editor.group_selection());
        editor.select_whole_group = false;
        editor.selection.clear();
        editor.select_at(Point2::new(0.0, 5.0), false, 0.5);
        assert_eq!(editor.selection.len(), 1);
        assert!(editor.selection.contains(&first));
        editor.select_whole_group = true;
        editor.selection.clear();
        editor.select_at(Point2::new(0.0, 5.0), false, 0.5);
        assert_eq!(editor.selection.len(), 2);
    }

    #[test]
    fn grouping_requires_two_objects() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        assert!(!editor.group_selection());
        assert!(!editor.ungroup_selection());
    }

    #[test]
    fn ungroup_keeps_objects_and_can_be_undone() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        let second = editor
            .add_line(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        editor.selection.add(first.clone());
        editor.selection.add(second);
        editor.group_selection();
        assert!(editor.ungroup_selection());
        assert_eq!(editor.document.objects.len(), 2);
        assert!(editor.undo().is_some());
        assert!(
            editor.document.object(&first).unwrap().group_id.is_some(),
            "undo restores the grouped state"
        );
    }

    #[test]
    fn grid_array_applies_margins_and_fill_order() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        let options = GridOptions {
            columns: 2,
            rows: 2,
            dx: 10.0,
            dy: 10.0,
            margin_x: 5.0,
            margin_y: 3.0,
            column_major: true,
            virtual_array: false,
        };
        assert_eq!(editor.duplicate_grid_with(&options), 3);
        let mut mins: Vec<(f64, f64)> = editor
            .document
            .objects
            .iter()
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| (min.x, min.y))
            .collect();
        mins.sort_by(|left, right| {
            left.0
                .partial_cmp(&right.0)
                .unwrap()
                .then(left.1.partial_cmp(&right.1).unwrap())
        });
        assert_eq!(
            mins,
            vec![(0.0, 0.0), (5.0, 13.0), (15.0, 3.0), (15.0, 13.0)]
        );
    }

    #[test]
    fn grid_fill_order_changes_the_document_order() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(2.0, 2.0));
        let row_major = GridOptions {
            columns: 2,
            rows: 2,
            dx: 10.0,
            dy: 10.0,
            ..GridOptions::default()
        };
        editor.duplicate_grid_with(&row_major);
        let x_row: Vec<f64> = editor
            .document
            .objects
            .iter()
            .skip(1)
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| min.x)
            .collect();
        assert_eq!(x_row, vec![10.0, 0.0, 10.0]);

        let mut editor = editor_with_one_rect();
        let column_major = GridOptions {
            columns: 2,
            rows: 2,
            dx: 10.0,
            dy: 10.0,
            column_major: true,
            ..GridOptions::default()
        };
        editor.duplicate_grid_with(&column_major);
        let x_column: Vec<f64> = editor
            .document
            .objects
            .iter()
            .skip(1)
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| min.x)
            .collect();
        assert_eq!(x_column, vec![0.0, 10.0, 10.0]);
    }

    fn editor_with_one_rect() -> EditorState {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(2.0, 2.0));
        editor
    }

    #[test]
    fn grid_array_rejects_bad_parameters() {
        let mut editor = editor_with_one_rect();
        let good = GridOptions::default();
        assert_eq!(editor.duplicate_grid_with(&good), 3);
        assert_eq!(
            editor.duplicate_grid_with(&GridOptions { columns: 0, ..good }),
            0
        );
        assert_eq!(
            editor.duplicate_grid_with(&GridOptions { rows: 101, ..good }),
            0
        );
        assert_eq!(
            editor.duplicate_grid_with(&GridOptions {
                dx: f64::NAN,
                ..good
            }),
            0
        );
    }

    #[test]
    fn selected_objects_move_to_the_front_and_back() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(2.0, 2.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(4.0, 0.0), Point2::new(6.0, 2.0))
            .unwrap();
        let third = editor
            .add_rectangle(Point2::new(8.0, 0.0), Point2::new(10.0, 2.0))
            .unwrap();
        let order = |editor: &EditorState| -> Vec<String> {
            editor
                .document
                .objects
                .iter()
                .map(|object| object.id.clone())
                .collect()
        };
        editor.selection.clear();
        editor.selection.add(first.clone());
        assert_eq!(editor.bring_selection_to_front(), 1);
        assert_eq!(
            order(&editor),
            vec![second.clone(), third.clone(), first.clone()]
        );
        assert!(editor.undo().is_some());
        editor.selection.clear();
        editor.selection.add(third.clone());
        assert_eq!(editor.send_selection_to_back(), 1);
        assert_eq!(order(&editor), vec![third, first, second]);
        editor.selection.clear();
        assert_eq!(editor.bring_selection_to_front(), 0);
    }

    #[test]
    fn selection_can_be_distributed_across_the_page() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        let third = editor
            .add_rectangle(Point2::new(80.0, 0.0), Point2::new(90.0, 10.0))
            .unwrap();
        editor.select_all();
        assert!(editor.distribute_selection_on_page(true));
        let centres: Vec<f64> = [first, second, third]
            .iter()
            .map(|id| {
                let (min, max) = editor.document.object(id).unwrap().bounds().unwrap();
                f64::midpoint(min.x, max.x)
            })
            .collect();
        assert!((centres[0] - 50.0).abs() < 1e-6);
        assert!((centres[1] - 100.0).abs() < 1e-6);
        assert!((centres[2] - 150.0).abs() < 1e-6);
        assert!(editor.undo().is_some());
        editor.selection.clear();
        assert!(!editor.distribute_selection_on_page(true));
    }

    #[test]
    fn selection_can_be_centred_on_the_page() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.select_all();
        assert!(editor.center_selection_on_page());
        let (min, max) = editor.document.object(&id).unwrap().bounds().unwrap();
        assert!((f64::midpoint(min.x, max.x) - 100.0).abs() < 1e-6);
        assert!((f64::midpoint(min.y, max.y) - 50.0).abs() < 1e-6);
        assert!(editor.undo().is_some());
        editor.selection.clear();
        assert!(!editor.center_selection_on_page());
    }

    #[test]
    fn zoom_to_selection_centres_the_bounds() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(20.0, 10.0), Point2::new(30.0, 20.0));
        editor.select_all();
        assert!(editor.zoom_to_selection(800.0, 600.0));
        let (min, max) = editor.selected_bounds().unwrap();
        let (mid_x, mid_y) = (f64::midpoint(min.x, max.x), f64::midpoint(min.y, max.y));
        let (screen_x, screen_y) = editor.canvas.doc_to_screen(mid_x, mid_y);
        assert!((screen_x - 400.0).abs() < 1e-6);
        assert!((screen_y - 300.0).abs() < 1e-6);
        editor.selection.clear();
        assert!(!editor.zoom_to_selection(800.0, 600.0));
    }

    #[test]
    fn operations_can_be_assigned_to_a_whole_layer() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0))
            .unwrap();
        let operation = editor.add_operation("Cut", OperationType::OutlineCutting);
        let layer = editor.document.layers[0].id.clone();
        let initial = editor.document.object(&first).unwrap().operation_id.clone();
        assert_eq!(
            editor.assign_operation_to_layer(&layer, Some(&operation)),
            2
        );
        for id in [&first, &second] {
            assert_eq!(
                editor.document.object(id).unwrap().operation_id.as_deref(),
                Some(operation.as_str())
            );
        }
        assert_eq!(
            editor.assign_operation_to_layer(&layer, Some(&operation)),
            0
        );
        assert!(editor.undo().is_some());
        assert_eq!(
            editor.document.object(&first).unwrap().operation_id,
            initial
        );
        assert_eq!(
            editor.assign_operation_to_layer(&layer, Some(&operation)),
            2
        );
        assert_eq!(editor.assign_operation_to_layer(&layer, None), 2);
        assert_eq!(
            editor.assign_operation_to_layer("missing", Some(&operation)),
            0
        );
        assert_eq!(editor.assign_operation_to_layer(&layer, Some("missing")), 0);
    }

    #[test]
    fn a_profile_can_be_applied_to_an_existing_operation() {
        use crate::operations::OperationType;
        use crate::profiles::OperationProfile;

        let mut editor = editor();
        let id = editor.add_operation("Cut", OperationType::OutlineCutting);
        let mut profile = OperationProfile::new("Fast cut", OperationType::OutlineCutting);
        profile.params.speed = 1800.0;
        profile.params.power = 70.0;
        assert_eq!(editor.apply_profile_to_operation(&id, &profile).unwrap(), 2);
        assert_eq!(editor.document.operations[0].params.speed, 1800.0);
        assert_eq!(editor.document.operations[0].params.power, 70.0);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.operations[0].params.speed, 1000.0);

        // Applying the same values again is a no-op.
        let operation = &mut editor.document.operations[0];
        operation.params = profile.params.clone();
        assert_eq!(editor.apply_profile_to_operation(&id, &profile).unwrap(), 0);

        let wrong = OperationProfile::new("Engrave", OperationType::LineEngraving);
        let error = editor.apply_profile_to_operation(&id, &wrong).unwrap_err();
        assert!(error.contains("not"));
        assert!(
            editor
                .apply_profile_to_operation("missing", &profile)
                .is_err()
        );
    }

    #[test]
    fn operation_dependencies_can_be_set() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let first = editor.add_operation("First", OperationType::Line);
        let second = editor.add_operation("Second", OperationType::Fill);
        assert!(editor.set_operation_dependency(&second, Some(&first)));
        assert_eq!(
            editor.document.operations[1].depends_on,
            vec![first.clone()]
        );
        assert!(editor.set_operation_dependency(&second, None));
        assert_eq!(editor.document.operations[1].depends_on.len(), 0);
        assert!(!editor.set_operation_dependency(&first, Some(&first)));
        assert!(!editor.set_operation_dependency(&first, Some("missing")));
        assert!(!editor.set_operation_dependency("missing", None));
        assert!(editor.undo().is_some());
        assert_eq!(
            editor.document.operations[1].depends_on,
            vec![first.clone()]
        );
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.operations[1].depends_on.len(), 0);
    }

    #[test]
    fn operations_can_be_duplicated() {
        use crate::operations::{OperationParams, OperationType};

        let mut editor = editor();
        let id = editor.add_operation("Cut", OperationType::OutlineCutting);
        if let Some(operation) = editor
            .document
            .operations
            .iter_mut()
            .find(|operation| operation.id == id)
        {
            operation.params = OperationParams {
                speed: 456.0,
                power: 78.0,
                passes: 3,
                line_interval_mm: 0.2,
                ..OperationParams::default()
            };
        }
        let copy = editor.duplicate_operation(&id).unwrap();
        assert_ne!(copy, id);
        assert_eq!(editor.document.operations.len(), 2);
        assert_eq!(editor.document.operations[1].id, copy);
        assert!(editor.document.operations[1].name.ends_with("copy"));
        assert_eq!(
            editor.document.operations[1].params,
            editor.document.operations[0].params
        );
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.operations.len(), 1);
        assert!(editor.duplicate_operation("missing").is_none());
    }

    #[test]
    fn operations_can_be_reordered() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let first = editor.add_operation("First", OperationType::OutlineCutting);
        let second = editor.add_operation("Second", OperationType::LineEngraving);
        let third = editor.add_operation("Third", OperationType::Fill);
        assert!(editor.move_operation(&third, -1));
        let order: Vec<&str> = editor
            .document
            .operations
            .iter()
            .map(|operation| operation.name.as_str())
            .collect();
        assert_eq!(order, vec!["First", "Third", "Second"]);
        assert!(editor.move_operation(&first, 1));
        let order: Vec<&str> = editor
            .document
            .operations
            .iter()
            .map(|operation| operation.name.as_str())
            .collect();
        assert_eq!(order, vec!["Third", "First", "Second"]);
        assert!(editor.undo().is_some());
        let order: Vec<&str> = editor
            .document
            .operations
            .iter()
            .map(|operation| operation.name.as_str())
            .collect();
        assert_eq!(order, vec!["First", "Third", "Second"]);
        let _ = second;
    }

    #[test]
    fn reordering_stops_at_the_ends() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let first = editor.add_operation("First", OperationType::OutlineCutting);
        let second = editor.add_operation("Second", OperationType::Fill);
        assert!(!editor.move_operation(&first, -1));
        assert!(!editor.move_operation(&second, 1));
        assert!(!editor.move_operation("missing", 1));
        assert_eq!(editor.document.operations.len(), 2);
    }

    #[test]
    fn reordering_keeps_object_assignments() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let first = editor.add_operation("First", OperationType::OutlineCutting);
        let second = editor.add_operation("Second", OperationType::Fill);
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.assign_operation(Some(&second));
        assert!(editor.move_operation(&second, -1));
        assert_eq!(
            editor.document.objects[0].operation_id.as_deref(),
            Some(second.as_str())
        );
        assert_eq!(editor.document.operations[0].id, second);
        assert_eq!(editor.document.operations[1].id, first);
    }

    fn area_of(editor: &EditorState, id: &str) -> f64 {
        let object = editor
            .document
            .objects
            .iter()
            .find(|object| object.id == id)
            .expect("object");
        let points: Vec<(f64, f64)> = object
            .world_path()
            .flatten(0.05)
            .into_iter()
            .map(|point| (point.x, point.y))
            .collect();
        crate::geometry::boolean::polygon_area(&points).abs()
    }

    #[test]
    fn union_merges_two_overlapping_shapes() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(2.0, 2.0), Point2::new(6.0, 6.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second);
        assert_eq!(
            editor
                .boolean_selection(crate::geometry::BooleanOp::Union)
                .unwrap(),
            1
        );
        assert_eq!(editor.document.objects.len(), 1);
        let id = editor.document.objects[0].id.clone();
        assert!((area_of(&editor, &id) - 28.0).abs() < 1e-3);
        assert!(editor.selection.contains(&id));
        assert!(editor.document.objects[0].name.starts_with("Union"));
    }

    #[test]
    fn difference_subtracts_the_upper_shape() {
        let mut editor = editor();
        let lower = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let upper = editor
            .add_rectangle(Point2::new(2.0, 2.0), Point2::new(6.0, 6.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(lower);
        editor.selection.add(upper);
        editor
            .boolean_selection(crate::geometry::BooleanOp::Difference)
            .unwrap();
        assert_eq!(editor.document.objects.len(), 1);
        let id = editor.document.objects[0].id.clone();
        assert!((area_of(&editor, &id) - 12.0).abs() < 1e-3);
    }

    #[test]
    fn boolean_keeps_style_and_operation() {
        use crate::operations::OperationType;

        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(2.0, 2.0), Point2::new(6.0, 6.0))
            .unwrap();
        let operation = editor.add_operation("Engrave", OperationType::LineEngraving);
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        editor.assign_operation(Some(&operation));
        editor
            .boolean_selection(crate::geometry::BooleanOp::Intersection)
            .unwrap();
        let object = &editor.document.objects[0];
        assert_eq!(object.operation_id.as_deref(), Some(operation.as_str()));
        assert_eq!(object.layer_id, editor.document.layers[0].id);
    }

    #[test]
    fn boolean_requires_two_closed_shapes() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        assert!(
            editor
                .boolean_selection(crate::geometry::BooleanOp::Union)
                .is_err()
        );
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(rect);
        editor.selection.add(line);
        let error = editor
            .boolean_selection(crate::geometry::BooleanOp::Union)
            .unwrap_err();
        assert!(error.contains("closed"));
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn boolean_without_area_is_rejected() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(14.0, 14.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        let error = editor
            .boolean_selection(crate::geometry::BooleanOp::Intersection)
            .unwrap_err();
        assert!(error.contains("no area"));
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn boolean_is_undoable() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(2.0, 2.0), Point2::new(6.0, 6.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        editor
            .boolean_selection(crate::geometry::BooleanOp::Union)
            .unwrap();
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn detects_duplicate_outlines() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let third = editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0))
            .unwrap();
        let groups = editor.duplicate_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0], vec![first, second]);
        assert!(!groups[0].contains(&third));
    }

    #[test]
    fn duplicate_removal_keeps_one_copy() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        assert_eq!(editor.remove_duplicates(), 2);
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 3);
    }

    #[test]
    fn duplicate_removal_does_nothing_without_duplicates() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0))
            .unwrap();
        assert_eq!(editor.remove_duplicates(), 0);
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn finds_intersections_between_selected_objects() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(2.0, 2.0), Point2::new(6.0, 6.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second.clone());
        let hits = editor.intersections();
        assert_eq!(hits.len(), 2);
        assert!(
            hits.iter()
                .all(|hit| hit.first == first && hit.second == second)
        );
        let points: Vec<(f64, f64)> = hits.iter().map(|hit| (hit.point.x, hit.point.y)).collect();
        assert!(points.contains(&(2.0, 4.0)));
        assert!(points.contains(&(4.0, 2.0)));
    }

    #[test]
    fn intersections_ignore_disjoint_outlines() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0))
            .unwrap();
        assert_eq!(editor.intersections().len(), 0);
    }

    #[test]
    fn intersections_use_the_whole_document_without_a_selection() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor
            .add_rectangle(Point2::new(2.0, 2.0), Point2::new(6.0, 6.0))
            .unwrap();
        editor.selection.clear();
        assert_eq!(editor.intersections().len(), 2);
    }

    #[test]
    fn trim_removes_the_parts_inside_the_trimmer() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        let trimmer = editor
            .add_rectangle(Point2::new(4.0, -1.0), Point2::new(6.0, 1.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(line);
        editor.selection.add(trimmer.clone());
        assert_eq!(editor.trim_selection().unwrap(), 1);
        let mut pieces: Vec<(f64, f64)> = editor
            .document
            .objects
            .iter()
            .filter(|object| object.id != trimmer)
            .filter_map(Object::bounds)
            .map(|(min, max)| (min.x, max.x))
            .collect();
        pieces.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap());
        assert_eq!(pieces.len(), 2);
        assert!((pieces[0].0 - 0.0).abs() < 1e-6);
        assert!((pieces[0].1 - 4.0).abs() < 1e-6);
        assert!((pieces[1].0 - 6.0).abs() < 1e-6);
        assert!((pieces[1].1 - 10.0).abs() < 1e-6);
        assert!(editor.document.object(&trimmer).is_some());
    }

    #[test]
    fn trim_removes_an_object_fully_inside() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(4.5, 0.0), Point2::new(5.5, 0.0))
            .unwrap();
        let trimmer = editor
            .add_rectangle(Point2::new(4.0, -1.0), Point2::new(6.0, 1.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(line.clone());
        editor.selection.add(trimmer);
        assert_eq!(editor.trim_selection().unwrap(), 1);
        assert!(editor.document.object(&line).is_none());
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn trim_rejects_an_open_or_non_crossing_trimmer() {
        let mut editor = editor();
        let first = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        let second = editor
            .add_line(Point2::new(0.0, 5.0), Point2::new(10.0, 5.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first.clone());
        editor.selection.add(second.clone());
        let error = editor.trim_selection().unwrap_err();
        assert!(error.contains("not a closed trimmer"), "{error}");
        editor.selection.clear();
        editor.selection.add(first);
        assert!(editor.trim_selection().is_err());
    }

    #[test]
    fn trim_is_undoable() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        let trimmer = editor
            .add_rectangle(Point2::new(4.0, -1.0), Point2::new(6.0, 1.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(line);
        editor.selection.add(trimmer);
        editor.trim_selection().unwrap();
        assert_eq!(editor.document.objects.len(), 3);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn delete_overlapping_segments_splits_shared_edges() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(20.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        assert_eq!(editor.delete_overlapping_segments().unwrap(), 2);
        // The first rectangle splits in two; the second keeps one run of three
        // segments. Nothing is closed any more, because the shared edge is gone.
        assert_eq!(editor.document.objects.len(), 3);
        for object in &editor.document.objects {
            assert!(matches!(&object.shape, Shape::Path(path) if !path.closed));
        }
    }

    #[test]
    fn delete_overlapping_segments_removes_identical_outlines() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        assert_eq!(editor.delete_overlapping_segments().unwrap(), 2);
        assert_eq!(editor.document.objects.len(), 0);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn delete_overlapping_segments_reports_nothing_found() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        let error = editor.delete_overlapping_segments().unwrap_err();
        assert!(error.contains("No overlapping"), "{error}");
    }

    #[test]
    fn outline_turns_a_closed_stroke_into_two_contours() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
            .unwrap();
        {
            let object = editor.document.object_mut(&rect).unwrap();
            object.style.stroke_width_mm = 2.0;
        }
        editor.selection.clear();
        editor.selection.add(rect);
        assert_eq!(editor.outline_selection().unwrap(), 2);
        assert_eq!(editor.document.objects.len(), 2);
        let mut bounds: Vec<_> = editor
            .document
            .objects
            .iter()
            .filter_map(Object::bounds)
            .map(|(min, max)| (min.x, min.y, max.x, max.y))
            .collect();
        bounds.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap());
        assert!((bounds[0].0 - 9.0).abs() < 1e-6);
        assert!((bounds[0].3 - 21.0).abs() < 1e-6);
        assert!((bounds[1].0 - 11.0).abs() < 1e-6);
        assert!((bounds[1].3 - 19.0).abs() < 1e-6);
        assert!(
            editor
                .document
                .objects
                .iter()
                .all(|object| { matches!(&object.shape, Shape::Path(path) if path.closed) })
        );
    }

    #[test]
    fn outline_turns_an_open_stroke_into_offsets() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        {
            let object = editor.document.object_mut(&line).unwrap();
            object.style.stroke_width_mm = 2.0;
        }
        editor.selection.clear();
        editor.selection.add(line);
        assert_eq!(editor.outline_selection().unwrap(), 2);
        assert_eq!(editor.document.objects.len(), 2);
        for object in &editor.document.objects {
            let path = object.world_path();
            assert!(!path.closed);
            let (min, max) = object.bounds().unwrap();
            assert!((max.y - min.y).abs() < 1e-6);
        }
        let mut heights: Vec<f64> = editor
            .document
            .objects
            .iter()
            .map(|object| object.bounds().unwrap().0.y)
            .collect();
        heights.sort_by(|left, right| left.partial_cmp(right).unwrap());
        assert!((heights[0] + 1.0).abs() < 1e-6);
        assert!((heights[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn outline_rejects_shapes_without_geometry() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        {
            let object = editor.document.object_mut(&line).unwrap();
            object.style.stroke_width_mm = 0.0;
        }
        editor.selection.clear();
        editor.selection.add(line);
        let error = editor.outline_selection().unwrap_err();
        assert!(error.contains("stroke width"), "{error}");
        editor.select_all();
        assert!(editor.outline_selection().is_err());
    }

    #[test]
    fn outline_is_undoable() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(rect);
        editor.outline_selection().unwrap();
        assert_eq!(editor.document.objects.len(), 2);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn join_paths_welds_the_nearest_ends() {
        let mut editor = editor();
        let first = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        let second = editor
            .add_line(Point2::new(10.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        let joined = editor.join_paths().unwrap();
        assert_eq!(editor.document.objects.len(), 1);
        let object = &editor.document.objects[0];
        assert_eq!(object.id, joined);
        assert_eq!(object.name, "Joined Path");
        assert!(editor.selection.contains(&joined));
        let path = object.world_path();
        assert!(!path.closed);
        // Two original lines already touch, so no extra segment is added.
        assert_eq!(path.segments.len(), 2);
        assert_eq!(path.start_point().unwrap(), Point2::new(0.0, 0.0));
        assert_eq!(path.last_point().unwrap(), Point2::new(10.0, 10.0));
    }

    #[test]
    fn join_paths_reverses_the_shorter_end() {
        let mut editor = editor();
        let first = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        // Drawn from the far end back to the shared end.
        let second = editor
            .add_line(Point2::new(10.0, 10.0), Point2::new(10.0, 0.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        editor.join_paths().unwrap();
        let path = editor.document.objects[0].world_path();
        assert_eq!(path.last_point().unwrap(), Point2::new(10.0, 10.0));
        assert_eq!(path.segments.len(), 2);
    }

    #[test]
    fn join_paths_bridges_a_gap() {
        let mut editor = editor();
        let first = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        let second = editor
            .add_line(Point2::new(20.0, 0.0), Point2::new(30.0, 0.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        editor.join_paths().unwrap();
        let path = editor.document.objects[0].world_path();
        assert_eq!(path.segments.len(), 3);
        assert_eq!(path.start_point().unwrap(), Point2::new(0.0, 0.0));
        assert_eq!(path.last_point().unwrap(), Point2::new(30.0, 0.0));
    }

    #[test]
    fn join_paths_rejects_invalid_selection() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        assert!(editor.join_paths().is_err());
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(line);
        editor.selection.add(rect);
        let error = editor.join_paths().unwrap_err();
        assert!(error.contains("not a path"), "{error}");
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn join_paths_is_undoable() {
        let mut editor = editor();
        let first = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        let second = editor
            .add_line(Point2::new(10.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(first);
        editor.selection.add(second);
        editor.join_paths().unwrap();
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn close_paths_closes_only_open_paths() {
        let mut editor = editor();
        let open = editor
            .add_polyline(
                &[
                    Point2::new(0.0, 0.0),
                    Point2::new(10.0, 0.0),
                    Point2::new(10.0, 10.0),
                ],
                false,
            )
            .unwrap();
        let closed = editor
            .add_polyline(
                &[
                    Point2::new(20.0, 0.0),
                    Point2::new(30.0, 0.0),
                    Point2::new(30.0, 10.0),
                ],
                true,
            )
            .unwrap();
        editor.select_all();
        assert_eq!(editor.close_paths().unwrap(), 1);
        let is_closed = |id: &str| {
            let object = editor
                .document
                .objects
                .iter()
                .find(|object| object.id == id)
                .unwrap();
            matches!(&object.shape, Shape::Path(path) if path.closed)
        };
        assert!(is_closed(&open));
        assert!(is_closed(&closed));
        assert!(editor.undo().is_some());
    }

    #[test]
    fn close_paths_reports_nothing_to_close() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(rect);
        let error = editor.close_paths().unwrap_err();
        assert!(error.contains("No open paths"), "{error}");
    }

    #[test]
    fn copy_cut_and_paste_round_trip() {
        let mut editor = editor();
        let original = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.select_all();
        let clipboard = editor.copy_selection();
        assert_eq!(clipboard.len(), 1);
        assert_eq!(editor.document.objects.len(), 1);
        assert_eq!(editor.paste_objects(&clipboard), 1);
        assert_eq!(editor.document.objects.len(), 2);
        let pasted = &editor.document.objects[1];
        assert_ne!(pasted.id, original);
        assert_eq!(pasted.style, editor.document.objects[0].style);
        assert_eq!(editor.selection.ids(), std::slice::from_ref(&pasted.id));

        editor.selection.clear();
        editor.selection.add(original.clone());
        let cut = editor.cut_selection();
        assert_eq!(cut.len(), 1);
        assert_eq!(editor.document.objects.len(), 1);
        assert!(editor.document.object(&original).is_none());
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn paste_without_a_clipboard_does_nothing() {
        let mut editor = editor();
        assert_eq!(editor.paste_objects(&[]), 0);
        assert_eq!(editor.document.objects.len(), 0);
    }

    #[test]
    fn paste_in_place_keeps_coordinates() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(10.0, 20.0), Point2::new(30.0, 40.0))
            .unwrap();
        let before = editor.document.object(&id).unwrap().bounds().unwrap();
        editor.selection.clear();
        editor.selection.add(id.clone());
        let clipboard = editor.copy_selection();

        let report = editor.paste_objects_in_place(&clipboard);

        assert_eq!(report.pasted, 1);
        let pasted = editor.document.objects.last().unwrap();
        let after = pasted.bounds().unwrap();
        assert!((after.0.x - before.0.x).abs() < 1e-9);
        assert!((after.0.y - before.0.y).abs() < 1e-9);
        assert!((after.1.x - before.1.x).abs() < 1e-9);
        assert!((after.1.y - before.1.y).abs() < 1e-9);
    }

    #[test]
    fn normal_paste_still_offsets_by_five() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(10.0, 20.0), Point2::new(30.0, 40.0))
            .unwrap();
        let before = editor.document.object(&id).unwrap().bounds().unwrap();
        editor.selection.clear();
        editor.selection.add(id);
        let clipboard = editor.copy_selection();

        editor.paste_objects(&clipboard);

        let after = editor.document.objects.last().unwrap().bounds().unwrap();
        assert!((after.0.x - (before.0.x + 5.0)).abs() < 1e-9);
        assert!((after.0.y - (before.0.y - 5.0)).abs() < 1e-9);
    }

    #[test]
    fn pasted_objects_get_new_ids_and_names() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(id.clone());
        let clipboard = editor.copy_selection();

        editor.paste_objects_in_place(&clipboard);

        let original = editor.document.object(&id).unwrap();
        let pasted = editor.document.objects.last().unwrap();
        assert_ne!(pasted.id, original.id);
        assert_eq!(pasted.name, format!("{} copy", original.name));
    }

    #[test]
    fn pasted_group_id_is_cleared() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.document.object_mut(&id).unwrap().group_id = Some("group".to_string());
        editor.selection.clear();
        editor.selection.add(id);
        let clipboard = editor.copy_selection();

        editor.paste_objects_in_place(&clipboard);

        assert!(editor.document.objects.last().unwrap().group_id.is_none());
    }

    #[test]
    fn hole_of_is_remapped_within_the_clipboard() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let mut outer = Object::new(
            layer.clone(),
            Shape::Rect {
                width: 20.0,
                height: 20.0,
                corner_radius: 0.0,
            },
        );
        let outer_id = outer.id.clone();
        let mut hole = Object::new(
            layer,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        hole.hole_of = Some(outer_id.clone());
        outer.name = "Outer".to_string();
        hole.name = "Hole".to_string();

        let report = editor.paste_objects_in_place(&[outer, hole]);

        assert_eq!(report.pasted, 2);
        assert_eq!(report.cleared_holes, 0);
        let pasted_outer = editor
            .document
            .objects
            .iter()
            .find(|object| object.name == "Outer copy")
            .unwrap();
        let pasted_hole = editor
            .document
            .objects
            .iter()
            .find(|object| object.name == "Hole copy")
            .unwrap();
        assert_eq!(
            pasted_hole.hole_of.as_deref(),
            Some(pasted_outer.id.as_str())
        );
        assert_ne!(pasted_hole.hole_of.as_deref(), Some(outer_id.as_str()));
    }

    #[test]
    fn a_hole_without_its_parent_clears_the_link_with_a_warning() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let mut hole = Object::new(
            layer,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        hole.hole_of = Some("missing-parent".to_string());

        let report = editor.paste_objects_in_place(&[hole]);

        assert_eq!(report.cleared_holes, 1);
        assert!(editor.document.objects.last().unwrap().hole_of.is_none());
    }

    #[test]
    fn an_empty_clipboard_is_a_no_op_without_undo() {
        let mut editor = editor();
        let report = editor.paste_objects_in_place(&[]);
        assert_eq!(report.pasted, 0);
        assert_eq!(report.cleared_holes, 0);
        assert!(editor.undo().is_none());
    }

    #[test]
    fn paste_in_place_is_one_undo_step() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(id);
        let clipboard = editor.copy_selection();
        let before = editor.document.objects.len();

        editor.paste_objects_in_place(&clipboard);
        assert_eq!(editor.document.objects.len(), before + 1);
        assert_eq!(editor.undo().as_deref(), Some("Paste in place"));
        assert_eq!(editor.document.objects.len(), before);
    }

    #[test]
    fn source_layer_is_preserved_or_falls_back() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let mut object = Object::new(
            "missing-layer",
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        object.layer_id = "missing-layer".to_string();

        editor.paste_objects_in_place(&[object]);

        assert_eq!(editor.document.objects.last().unwrap().layer_id, layer);
    }

    #[test]
    fn paste_in_place_selects_the_pasted_objects() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(id);
        let clipboard = editor.copy_selection();

        editor.paste_objects_in_place(&clipboard);

        assert_eq!(editor.selection.len(), 1);
        assert_eq!(
            editor.selection.ids()[0],
            editor.document.objects.last().unwrap().id
        );
    }

    fn add_rect(editor: &mut EditorState, size: f64, at: f64) -> String {
        editor
            .add_rectangle(Point2::new(at, at), Point2::new(at + size, at + size))
            .unwrap()
    }

    #[test]
    fn select_smaller_than_selected_uses_the_bounds_area() {
        let mut editor = editor();
        let reference = add_rect(&mut editor, 20.0, 0.0);
        let small = add_rect(&mut editor, 5.0, 30.0);
        let equal = add_rect(&mut editor, 20.0, 40.0);
        let bigger = add_rect(&mut editor, 30.0, 70.0);
        editor.selection.clear();
        editor.selection.add(reference.clone());

        let selected = editor.select_smaller_than_selected().unwrap();

        assert_eq!(selected, 1);
        assert!(editor.selection.contains(&small));
        assert!(!editor.selection.contains(&equal));
        assert!(!editor.selection.contains(&bigger));
        assert!(!editor.selection.contains(&reference));
    }

    #[test]
    fn select_smaller_requires_exactly_one_reference() {
        let mut editor = editor();
        let first = add_rect(&mut editor, 20.0, 0.0);
        let second = add_rect(&mut editor, 10.0, 30.0);
        editor.selection.clear();
        assert!(editor.select_smaller_than_selected().is_err());
        editor.selection.add(first);
        editor.selection.add(second);
        assert!(editor.select_smaller_than_selected().is_err());
    }

    #[test]
    fn locked_and_hidden_objects_are_ignored_by_the_smaller_selection() {
        let mut editor = editor();
        let reference = add_rect(&mut editor, 30.0, 0.0);
        let visible = add_rect(&mut editor, 5.0, 40.0);
        let locked = add_rect(&mut editor, 5.0, 50.0);
        let hidden = add_rect(&mut editor, 5.0, 60.0);
        editor.document.object_mut(&locked).unwrap().locked = true;
        editor.document.object_mut(&hidden).unwrap().visible = false;
        let hidden_layer = editor.document.add_layer("Hidden").id.clone();
        editor.document.layer_mut(&hidden_layer).unwrap().visible = false;
        let on_hidden_layer = add_rect(&mut editor, 5.0, 70.0);
        editor
            .document
            .object_mut(&on_hidden_layer)
            .unwrap()
            .layer_id = hidden_layer;
        editor.selection.clear();
        editor.selection.add(reference);

        let selected = editor.select_smaller_than_selected().unwrap();

        assert_eq!(selected, 1);
        assert!(editor.selection.contains(&visible));
        assert!(!editor.selection.contains(&locked));
        assert!(!editor.selection.contains(&hidden));
        assert!(!editor.selection.contains(&on_hidden_layer));
    }

    #[test]
    fn text_and_images_count_by_bounds() {
        let mut editor = editor();
        let reference = add_rect(&mut editor, 100.0, 0.0);
        let layer = editor.document.layers[0].id.clone();
        let text = Object::new(
            layer.clone(),
            Shape::Text(crate::objects::TextObject::default()),
        );
        let text_id = text.id.clone();
        editor.document.add_object(text);
        let image = Object::new(
            layer,
            Shape::Image(crate::objects::ImageObject::new("missing.png", 4, 4, 25.4)),
        );
        let image_id = image.id.clone();
        editor.document.add_object(image);
        editor.selection.clear();
        editor.selection.add(reference);

        let selected = editor.select_smaller_than_selected().unwrap();

        assert_eq!(selected, 2);
        assert!(editor.selection.contains(&text_id));
        assert!(editor.selection.contains(&image_id));
    }

    #[test]
    fn select_open_shapes_with_fill_selects_only_open_paths() {
        let mut editor = editor();
        let open_filled = editor
            .add_polyline(&[Point2::new(0.0, 0.0), Point2::new(10.0, 10.0)], false)
            .unwrap();
        let open_empty = editor
            .add_polyline(&[Point2::new(20.0, 0.0), Point2::new(30.0, 10.0)], false)
            .unwrap();
        let closed_filled = editor
            .add_polyline(
                &[
                    Point2::new(40.0, 0.0),
                    Point2::new(50.0, 0.0),
                    Point2::new(45.0, 10.0),
                ],
                true,
            )
            .unwrap();
        let rect = add_rect(&mut editor, 5.0, 60.0);
        for id in [&open_filled, &closed_filled, &rect] {
            editor.document.object_mut(id).unwrap().style.fill = Some("#ff0000".to_string());
        }

        let selected = editor.select_open_shapes_with_fill();

        assert_eq!(selected, 1);
        assert!(editor.selection.contains(&open_filled));
        assert!(!editor.selection.contains(&open_empty));
        assert!(!editor.selection.contains(&closed_filled));
        assert!(!editor.selection.contains(&rect));
    }

    #[test]
    fn selections_do_not_create_undo_steps() {
        let mut editor = editor();
        let reference = add_rect(&mut editor, 20.0, 0.0);
        let _small = add_rect(&mut editor, 5.0, 30.0);
        editor.selection.clear();
        editor.selection.add(reference);
        let history = editor.history.undo_len();

        editor.select_smaller_than_selected().unwrap();
        editor.select_open_shapes_with_fill();

        assert_eq!(editor.history.undo_len(), history);
    }

    fn add_rect_at(editor: &mut EditorState, width: f64, height: f64, x: f64, y: f64) -> String {
        editor
            .add_rectangle(Point2::new(x, y), Point2::new(x + width, y + height))
            .unwrap()
    }

    fn select_ids(editor: &mut EditorState, ids: &[&String]) {
        editor.selection.clear();
        for id in ids {
            editor.selection.add((*id).clone());
        }
    }

    #[test]
    fn dock_left_stacks_against_the_left_edge() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        let third = add_rect_at(&mut editor, 12.0, 6.0, 40.0, 5.0);
        select_ids(&mut editor, &[&first, &second, &third]);

        let report = editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        assert_eq!(report.moved, 3);
        let bounds = |id: &str| editor.document.object(id).unwrap().bounds().unwrap();
        let (second_min, second_max) = bounds(&second);
        let (third_min, third_max) = bounds(&third);
        let (first_min, first_max) = bounds(&first);
        assert!((second_min.x - 0.0).abs() < 1e-9);
        assert!((second_max.y - 34.0).abs() < 1e-9);
        assert!((third_min.x - 0.0).abs() < 1e-9);
        assert!((third_max.y - 28.0).abs() < 1e-9);
        assert!((first_min.x - 0.0).abs() < 1e-9);
        assert!((first_max.y - 20.0).abs() < 1e-9);
        assert!((second_min.y - third_max.y - 2.0).abs() < 1e-9);
        assert!((third_min.y - first_max.y - 2.0).abs() < 1e-9);
    }

    #[test]
    fn dock_right_aligns_the_right_edges() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        let third = add_rect_at(&mut editor, 12.0, 6.0, 40.0, 5.0);
        select_ids(&mut editor, &[&first, &second, &third]);

        editor.dock_selection(DockSide::Right, 2.0, false).unwrap();

        for id in [&first, &second, &third] {
            let (_, max) = editor.document.object(id).unwrap().bounds().unwrap();
            assert!((max.x - 52.0).abs() < 1e-9);
        }
    }

    #[test]
    fn dock_up_places_a_row_at_the_top() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        let third = add_rect_at(&mut editor, 12.0, 6.0, 40.0, 5.0);
        select_ids(&mut editor, &[&first, &second, &third]);

        editor.dock_selection(DockSide::Up, 2.0, false).unwrap();

        let bounds = |id: &str| editor.document.object(id).unwrap().bounds().unwrap();
        let (first_min, first_max) = bounds(&first);
        let (second_min, second_max) = bounds(&second);
        let (third_min, third_max) = bounds(&third);
        assert!((first_min.x - 0.0).abs() < 1e-9);
        assert!((second_min.x - 12.0).abs() < 1e-9);
        assert!((third_min.x - 18.0).abs() < 1e-9);
        for max in [first_max.y, second_max.y, third_max.y] {
            assert!((max - 34.0).abs() < 1e-9);
        }
    }

    #[test]
    fn dock_down_places_a_row_at_the_bottom() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        let third = add_rect_at(&mut editor, 12.0, 6.0, 40.0, 5.0);
        select_ids(&mut editor, &[&first, &second, &third]);

        editor.dock_selection(DockSide::Down, 2.0, false).unwrap();

        let bounds = |id: &str| editor.document.object(id).unwrap().bounds().unwrap();
        let (first_min, _) = bounds(&first);
        let (second_min, _) = bounds(&second);
        let (third_min, _) = bounds(&third);
        for min in [first_min.y, second_min.y, third_min.y] {
            assert!((min - 0.0).abs() < 1e-9);
        }
        assert!((second_min.x - 12.0).abs() < 1e-9);
        assert!((third_min.x - 18.0).abs() < 1e-9);
    }

    #[test]
    fn dock_order_follows_the_flow_axis() {
        let mut editor = editor();
        let bottom = add_rect_at(&mut editor, 4.0, 4.0, 0.0, 0.0);
        let top = add_rect_at(&mut editor, 4.0, 4.0, 0.0, 20.0);
        let middle = add_rect_at(&mut editor, 4.0, 4.0, 0.0, 10.0);
        select_ids(&mut editor, &[&bottom, &middle, &top]);

        editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        let top_bounds = editor.document.object(&top).unwrap().bounds().unwrap();
        let middle_bounds = editor.document.object(&middle).unwrap().bounds().unwrap();
        let bottom_bounds = editor.document.object(&bottom).unwrap().bounds().unwrap();
        assert!(top_bounds.1.y > middle_bounds.1.y);
        assert!(middle_bounds.1.y > bottom_bounds.1.y);
    }

    #[test]
    fn dock_zero_spacing_touches() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        select_ids(&mut editor, &[&first, &second]);

        editor.dock_selection(DockSide::Left, 0.0, false).unwrap();

        let (_, first_max) = editor.document.object(&first).unwrap().bounds().unwrap();
        let (second_min, _) = editor.document.object(&second).unwrap().bounds().unwrap();
        assert!((second_min.y - first_max.y).abs() < 1e-9);
    }

    #[test]
    fn preserve_spacing_keeps_the_original_gaps() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 17.0);
        select_ids(&mut editor, &[&first, &second]);
        let (first_min_before, first_max_before) =
            editor.document.object(&first).unwrap().bounds().unwrap();

        editor.dock_selection(DockSide::Left, 2.0, true).unwrap();

        let (first_min, first_max) = editor.document.object(&first).unwrap().bounds().unwrap();
        let (second_min, _) = editor.document.object(&second).unwrap().bounds().unwrap();
        assert!((second_min.y - first_max.y - 7.0).abs() < 1e-9);
        assert!((first_min.x - first_min_before.x).abs() < 1e-9);
        assert!((first_max.y - first_max_before.y).abs() < 1e-9);
    }

    #[test]
    fn dock_moves_without_scaling_or_rotating() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 6.0, 20.0, 30.0);
        select_ids(&mut editor, &[&first, &second]);
        let before = editor.document.object(&first).unwrap().clone();

        editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        let after = editor.document.object(&first).unwrap();
        assert_eq!(after.shape, before.shape);
        assert!((after.transform.a - before.transform.a).abs() < 1e-12);
        assert!((after.transform.d - before.transform.d).abs() < 1e-12);
        assert!((after.transform.b - before.transform.b).abs() < 1e-12);
        assert!((after.transform.c - before.transform.c).abs() < 1e-12);
    }

    #[test]
    fn dock_keeps_style_layer_and_operation() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        {
            let object = editor.document.object_mut(&first).unwrap();
            object.style.stroke = Some("#ff0000".to_string());
            object.operation_id = Some("engrave".to_string());
        }
        let layer = editor.document.object(&first).unwrap().layer_id.clone();
        select_ids(&mut editor, &[&first, &second]);

        editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        let object = editor.document.object(&first).unwrap();
        assert_eq!(object.style.stroke.as_deref(), Some("#ff0000"));
        assert_eq!(object.operation_id.as_deref(), Some("engrave"));
        assert_eq!(object.layer_id, layer);
    }

    #[test]
    fn one_object_is_a_no_op_without_undo() {
        let mut editor = editor();
        let only = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        select_ids(&mut editor, &[&only]);
        let history = editor.history.undo_len();

        let report = editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        assert_eq!(report.moved, 0);
        assert!(report.warnings.iter().any(|note| note == "Nothing to dock"));
        assert_eq!(editor.history.undo_len(), history);
    }

    #[test]
    fn locked_objects_are_skipped_with_a_note() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        let locked = add_rect_at(&mut editor, 5.0, 5.0, 40.0, 10.0);
        editor.document.object_mut(&locked).unwrap().locked = true;
        select_ids(&mut editor, &[&first, &second, &locked]);

        let report = editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        assert_eq!(report.moved, 2);
        assert!(
            report
                .warnings
                .iter()
                .any(|note| note == "1 locked shape(s) skipped")
        );
        let (locked_min, _) = editor.document.object(&locked).unwrap().bounds().unwrap();
        assert!((locked_min.x - 40.0).abs() < 1e-9);
    }

    #[test]
    fn all_locked_is_an_error() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        editor.document.object_mut(&first).unwrap().locked = true;
        editor.document.object_mut(&second).unwrap().locked = true;
        select_ids(&mut editor, &[&first, &second]);

        assert!(editor.dock_selection(DockSide::Left, 2.0, false).is_err());
    }

    #[test]
    fn groups_dock_as_a_unit() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 0.0, 15.0);
        let other = add_rect_at(&mut editor, 6.0, 6.0, 30.0, 5.0);
        editor.document.object_mut(&first).unwrap().group_id = Some("g".to_string());
        editor.document.object_mut(&second).unwrap().group_id = Some("g".to_string());
        select_ids(&mut editor, &[&first, &second, &other]);
        let offset_before = {
            let (a, _) = editor.document.object(&first).unwrap().bounds().unwrap();
            let (b, _) = editor.document.object(&second).unwrap().bounds().unwrap();
            (b.x - a.x, b.y - a.y)
        };

        let report = editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        assert_eq!(report.moved, 2);
        let offset_after = {
            let (a, _) = editor.document.object(&first).unwrap().bounds().unwrap();
            let (b, _) = editor.document.object(&second).unwrap().bounds().unwrap();
            (b.x - a.x, b.y - a.y)
        };
        assert!((offset_after.0 - offset_before.0).abs() < 1e-9);
        assert!((offset_after.1 - offset_before.1).abs() < 1e-9);
    }

    #[test]
    fn text_and_images_use_their_bounds() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let text = Object::new(
            layer.clone(),
            Shape::Text(crate::objects::TextObject::default()),
        );
        let text_id = text.id.clone();
        editor.document.add_object(text);
        let image = Object::new(
            layer,
            Shape::Image(crate::objects::ImageObject::new(
                "missing.png",
                10,
                10,
                25.4,
            )),
        );
        let image_id = image.id.clone();
        editor.document.add_object(image);
        select_ids(&mut editor, &[&text_id, &image_id]);

        editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        let (text_min, _) = editor.document.object(&text_id).unwrap().bounds().unwrap();
        let (image_min, _) = editor.document.object(&image_id).unwrap().bounds().unwrap();
        assert!((text_min.x - image_min.x).abs() < 1e-9);
    }

    #[test]
    fn dock_outside_the_page_warns() {
        let mut editor = EditorState::new(Document::new("Dock", 100.0, 30.0));
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 10.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 10.0);
        select_ids(&mut editor, &[&first, &second]);

        let report = editor.dock_selection(DockSide::Left, 50.0, false).unwrap();

        assert!(
            report
                .warnings
                .iter()
                .any(|note| note == "The docked group extends outside the page")
        );
    }

    #[test]
    fn dock_is_one_undo_step_with_the_side_name() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        select_ids(&mut editor, &[&first, &second]);
        let before = editor.document.object(&first).unwrap().bounds().unwrap();

        editor.dock_selection(DockSide::Left, 2.0, false).unwrap();
        assert_eq!(editor.undo().as_deref(), Some("Dock left"));
        let after = editor.document.object(&first).unwrap().bounds().unwrap();
        assert!((after.0.y - before.0.y).abs() < 1e-9);
    }

    #[test]
    fn selection_is_unchanged_after_docking() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        select_ids(&mut editor, &[&first, &second]);

        editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        let expected = [first, second];
        assert_eq!(editor.selection.ids(), expected.as_slice());
    }

    #[test]
    fn spacing_validation_and_limits() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 20.0, 30.0);
        select_ids(&mut editor, &[&first, &second]);
        assert!(
            editor
                .dock_selection(DockSide::Left, f64::NAN, false)
                .is_err()
        );
        assert!(editor.dock_selection(DockSide::Left, -1.0, false).is_err());
        assert!(
            editor
                .dock_selection(DockSide::Left, 1001.0, false)
                .is_err()
        );
    }

    #[test]
    fn arrays_dock_as_a_unit() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 4.0, 4.0, 0.0, 15.0);
        let other = add_rect_at(&mut editor, 6.0, 6.0, 30.0, 5.0);
        editor.document.object_mut(&first).unwrap().array_id = Some("array".to_string());
        editor.document.object_mut(&second).unwrap().array_id = Some("array".to_string());
        select_ids(&mut editor, &[&first, &second, &other]);

        let report = editor.dock_selection(DockSide::Left, 2.0, false).unwrap();

        assert_eq!(report.moved, 2);
    }

    #[test]
    fn duplicating_a_hole_relinks_the_copied_parent() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let mut outer = Object::new(
            layer.clone(),
            Shape::Rect {
                width: 20.0,
                height: 20.0,
                corner_radius: 0.0,
            },
        );
        outer.name = "Outer".to_string();
        let outer_id = outer.id.clone();
        let mut hole = Object::new(
            layer,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        hole.name = "Hole".to_string();
        hole.hole_of = Some(outer_id.clone());
        let hole_id = hole.id.clone();
        editor.document.add_object(outer);
        editor.document.add_object(hole);
        editor.selection.clear();
        editor.selection.add(outer_id.clone());
        editor.selection.add(hole_id.clone());

        editor.duplicate_selection();

        let copies: Vec<&Object> = editor
            .document
            .objects
            .iter()
            .filter(|object| object.name.ends_with(" copy"))
            .collect();
        assert_eq!(copies.len(), 2);
        let copy_outer = copies
            .iter()
            .find(|object| object.name == "Outer copy")
            .unwrap();
        let copy_hole = copies
            .iter()
            .find(|object| object.name == "Hole copy")
            .unwrap();
        assert_eq!(
            copy_hole.hole_of.as_deref(),
            Some(copy_outer.id.as_str()),
            "the duplicated hole points at the original parent"
        );
    }

    #[test]
    fn duplicating_a_group_creates_a_new_group() {
        let mut editor = editor();
        let first = add_rect_at(&mut editor, 10.0, 10.0, 0.0, 0.0);
        let second = add_rect_at(&mut editor, 5.0, 5.0, 20.0, 0.0);
        editor.document.object_mut(&first).unwrap().group_id = Some("group".to_string());
        editor.document.object_mut(&second).unwrap().group_id = Some("group".to_string());
        select_ids(&mut editor, &[&first, &second]);

        editor.duplicate_selection();

        let copies: Vec<&Object> = editor
            .document
            .objects
            .iter()
            .filter(|object| object.name.ends_with(" copy"))
            .collect();
        assert_eq!(copies.len(), 2);
        let group = copies[0].group_id.clone();
        assert!(group.is_some());
        assert_ne!(group.as_deref(), Some("group"));
        assert_eq!(copies[1].group_id, group);
    }

    #[test]
    fn deleting_an_outer_shape_clears_orphan_hole_links() {
        let mut editor = editor();
        let layer = editor.document.layers[0].id.clone();
        let outer = Object::new(
            layer.clone(),
            Shape::Rect {
                width: 20.0,
                height: 20.0,
                corner_radius: 0.0,
            },
        );
        let outer_id = outer.id.clone();
        let mut hole = Object::new(
            layer,
            Shape::Rect {
                width: 5.0,
                height: 5.0,
                corner_radius: 0.0,
            },
        );
        hole.hole_of = Some(outer_id.clone());
        let hole_id = hole.id.clone();
        editor.document.add_object(outer);
        editor.document.add_object(hole);
        select_ids(&mut editor, &[&outer_id]);

        editor.delete_selection();

        assert!(editor.document.object(&outer_id).is_none());
        assert!(editor.document.object(&hole_id).unwrap().hole_of.is_none());
    }

    #[test]
    fn invert_selection_skips_locked_and_hidden_objects() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(10.0, 0.0), Point2::new(14.0, 4.0))
            .unwrap();
        let third = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(24.0, 4.0))
            .unwrap();
        {
            let object = editor.document.object_mut(&third).unwrap();
            object.visible = false;
        }
        editor.selection.clear();
        editor.selection.add(first);
        assert_eq!(editor.invert_selection(), 1);
        assert!(editor.selection.contains(&second));
        assert!(!editor.selection.contains(&third));
    }

    #[test]
    fn locking_prevents_movement_until_unlocked() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor.select_all();
        assert_eq!(editor.lock_selection(), 1);
        assert!(editor.document.object(&id).unwrap().locked);
        editor.nudge_selection(10.0, 0.0);
        assert!((editor.document.object(&id).unwrap().bounds().unwrap().0.x).abs() < 1e-9);
        assert_eq!(editor.unlock_selection(), 1);
        editor.nudge_selection(10.0, 0.0);
        assert!((editor.document.object(&id).unwrap().bounds().unwrap().0.x - 10.0).abs() < 1e-9);
        assert!(editor.undo().is_some());
    }

    #[test]
    fn rotation_can_use_the_page_centre() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 2.0));
        editor.select_all();
        editor.transform_center = TransformCenter::Page;
        assert!(editor.rotate_selection(std::f64::consts::FRAC_PI_2));
        let (min, max) = editor.selected_bounds().unwrap();
        assert!(min.x > 140.0);
        assert!(max.y < 0.0);
    }

    #[test]
    fn each_object_can_rotate_around_its_own_centre() {
        let mut editor = editor();
        let first = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 2.0))
            .unwrap();
        let second = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 2.0))
            .unwrap();
        editor.select_all();
        editor.transform_center = TransformCenter::Object;
        editor.rotate_selection(std::f64::consts::FRAC_PI_2);
        for id in [first, second] {
            let (min, max) = editor.document.object(&id).unwrap().bounds().unwrap();
            assert!((max.x - min.x - 2.0).abs() < 1e-6);
            assert!((max.y - min.y - 10.0).abs() < 1e-6);
        }
        let (first_min, first_max) = editor
            .document
            .object(&editor.document.objects[0].id)
            .unwrap()
            .bounds()
            .unwrap();
        let (second_min, _) = editor
            .document
            .object(&editor.document.objects[1].id)
            .unwrap()
            .bounds()
            .unwrap();
        assert!((f64::midpoint(first_min.x, first_max.x) - 5.0).abs() < 1e-6);
        assert!((second_min.x - 24.0).abs() < 1e-6);
    }

    #[test]
    fn setting_the_size_scales_around_the_centre() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(10.0, 20.0), Point2::new(30.0, 30.0))
            .unwrap();
        editor.select_all();
        // Centre (20, 25): 20 x 10 becomes 40 x 20 around it.
        assert!(editor.set_selection_size(40.0, 20.0, false));
        let (min, max) = editor.document.object(&id).unwrap().bounds().unwrap();
        assert!((min.x - 0.0).abs() < 1e-6);
        assert!((min.y - 15.0).abs() < 1e-6);
        assert!((max.x - 40.0).abs() < 1e-6);
        assert!((max.y - 35.0).abs() < 1e-6);
    }

    #[test]
    fn preserving_proportions_uses_the_smaller_factor() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(20.0, 10.0));
        editor.select_all();
        assert!(editor.set_selection_size(40.0, 100.0, true));
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((max.x - min.x - 40.0).abs() < 1e-6);
        assert!((max.y - min.y - 20.0).abs() < 1e-6);
    }

    #[test]
    fn size_changes_are_validated_and_undoable() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.select_all();
        assert!(!editor.set_selection_size(0.0, 10.0, false));
        assert!(!editor.set_selection_size(f64::NAN, 10.0, false));
        assert!(editor.set_selection_size(20.0, 20.0, false));
        assert!(editor.undo().is_some());
        let (min, max) = editor.selected_bounds().unwrap();
        assert!((max.x - min.x - 10.0).abs() < 1e-6);
        editor.selection.clear();
        assert!(!editor.set_selection_size(5.0, 5.0, false));
    }

    #[test]
    fn skew_shears_the_selection() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        editor.select_all();
        let (_, before) = editor.selected_bounds().unwrap();
        assert!(editor.skew_selection(45.0, 0.0));
        let (after_min, after_max) = editor.selected_bounds().unwrap();
        assert!(after_max.x - after_min.x > before.x - 1e-9);
        assert!(editor.undo().is_some());
        assert!(!editor.skew_selection(0.0, 0.0));
        assert!(!editor.skew_selection(f64::NAN, 0.0));
    }

    #[test]
    fn resetting_bakes_the_transform_into_the_geometry() {
        let mut editor = editor();
        let id = editor
            .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 30.0))
            .unwrap();
        editor.select_all();
        editor.rotate_selection(std::f64::consts::FRAC_PI_4);
        let before: Vec<(f64, f64)> = editor
            .document
            .object(&id)
            .unwrap()
            .world_path()
            .flatten(0.1)
            .into_iter()
            .map(|point| (point.x, point.y))
            .collect();
        assert_eq!(editor.reset_transforms(), 1);
        let object = editor.document.object(&id).unwrap();
        assert_eq!(object.transform, Transform2::identity());
        let after: Vec<(f64, f64)> = object
            .world_path()
            .flatten(0.1)
            .into_iter()
            .map(|point| (point.x, point.y))
            .collect();
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
        }
        assert!(editor.undo().is_some());
        assert_ne!(
            editor.document.object(&id).unwrap().transform,
            Transform2::identity()
        );
    }

    #[test]
    fn linear_repeat_steps_by_the_offset() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let options = RepeatOptions {
            mode: RepeatMode::Linear,
            copies: 3,
            dx: 10.0,
            dy: 0.0,
            ..RepeatOptions::default()
        };
        assert_eq!(editor.repeat_selection(&options).unwrap(), 3);
        assert_eq!(editor.document.objects.len(), 4);
        let mut mins: Vec<f64> = editor
            .document
            .objects
            .iter()
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| min.x)
            .collect();
        mins.sort_by(|left, right| left.partial_cmp(right).unwrap());
        assert_eq!(mins, vec![0.0, 10.0, 20.0, 30.0]);
        assert_eq!(editor.selection.len(), 3);
    }

    #[test]
    fn repeat_by_distance_is_a_normalised_step() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        // A 3-4-5 step repeated twice covers 10 mm.
        let options = RepeatOptions {
            mode: RepeatMode::Linear,
            copies: 2,
            dx: 6.0,
            dy: 8.0,
            ..RepeatOptions::default()
        };
        editor.repeat_selection(&options).unwrap();
        let mut mins: Vec<(f64, f64)> = editor
            .document
            .objects
            .iter()
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| (min.x, min.y))
            .collect();
        mins.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap());
        assert_eq!(mins, vec![(0.0, 0.0), (6.0, 8.0), (12.0, 16.0)]);
    }

    #[test]
    fn linear_repeat_can_rotate_each_copy() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 2.0));
        let options = RepeatOptions {
            mode: RepeatMode::Linear,
            copies: 1,
            dx: 0.0,
            dy: 20.0,
            rotation_degrees: 90.0,
            ..RepeatOptions::default()
        };
        editor.repeat_selection(&options).unwrap();
        let copy = &editor.document.objects[1];
        let (min, max) = copy.bounds().unwrap();
        assert!((max.x - min.x - 2.0).abs() < 1e-6);
        assert!((max.y - min.y - 10.0).abs() < 1e-6);
    }

    #[test]
    fn circular_repeat_orbit() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let options = RepeatOptions {
            mode: RepeatMode::Circular,
            copies: 3,
            radius: 10.0,
            rotate_copies: false,
            ..RepeatOptions::default()
        };
        editor.repeat_selection(&options).unwrap();
        let centres: Vec<(f64, f64)> = editor
            .document
            .objects
            .iter()
            .skip(1)
            .filter_map(crate::document::Object::bounds)
            .map(|(min, max)| (f64::midpoint(min.x, max.x), f64::midpoint(min.y, max.y)))
            .collect();
        assert_eq!(centres.len(), 3);
        let expected = [
            (f64::midpoint(5.0, 5.0), 15.0),
            (-5.0, f64::midpoint(5.0, 5.0)),
            (f64::midpoint(5.0, 5.0), -5.0),
        ];
        for (index, expected) in expected.iter().enumerate() {
            assert!((centres[index].0 - expected.0).abs() < 1e-6);
            assert!((centres[index].1 - expected.1).abs() < 1e-6);
        }
    }

    #[test]
    fn circular_repeat_can_rotate_copies() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 2.0));
        let options = RepeatOptions {
            mode: RepeatMode::Circular,
            copies: 2,
            radius: 0.0,
            rotate_copies: true,
            ..RepeatOptions::default()
        };
        editor.repeat_selection(&options).unwrap();
        let copy = &editor.document.objects[1];
        let (min, max) = copy.bounds().unwrap();
        // 120 degrees is not a multiple of 90, so the bounds are no longer
        // axis-aligned with the original 10 x 2 rectangle.
        assert!((max.x - min.x - 10.0).abs() > 1e-3 || (max.y - min.y - 2.0).abs() > 1e-3);
    }

    #[test]
    fn repeat_requires_a_selection_and_valid_parameters() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        editor.selection.clear();
        assert!(editor.repeat_selection(&RepeatOptions::default()).is_err());
        editor.select_all();
        for options in [
            RepeatOptions {
                copies: 0,
                ..RepeatOptions::default()
            },
            RepeatOptions {
                copies: 101,
                ..RepeatOptions::default()
            },
            RepeatOptions {
                copies: 2,
                dx: f64::NAN,
                ..RepeatOptions::default()
            },
            RepeatOptions {
                copies: 2,
                mode: RepeatMode::Circular,
                radius: -1.0,
                ..RepeatOptions::default()
            },
        ] {
            assert!(editor.repeat_selection(&options).is_err());
        }
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn repeat_is_undoable_and_detaches_groups() {
        let mut editor = editor();
        editor.add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0));
        editor.add_rectangle(Point2::new(20.0, 0.0), Point2::new(24.0, 4.0));
        editor.select_all();
        assert!(editor.group_selection());
        assert!(editor.document.objects[0].group_id.is_some());
        let options = RepeatOptions {
            copies: 1,
            dx: 10.0,
            dy: 0.0,
            ..RepeatOptions::default()
        };
        editor.repeat_selection(&options).unwrap();
        assert_eq!(editor.document.objects.len(), 4);
        assert!(
            editor.document.objects[2..]
                .iter()
                .all(|object| object.group_id.is_none())
        );
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.objects.len(), 2);
    }

    #[test]
    fn text_converts_to_outline_paths() {
        let mut editor = editor();
        let id = editor.add_text(Point2::new(10.0, 20.0)).unwrap();
        if let Some(crate::document::Object {
            shape: Shape::Text(text),
            ..
        }) = editor.document.object_mut(&id)
        {
            text.content = "AB".to_string();
            text.size = 10.0;
        }
        let outlines = editor.convert_text_to_outlines(&id).unwrap();
        assert!(outlines.len() >= 2);
        assert!(editor.document.object(&id).is_none());
        assert_eq!(editor.document.objects.len(), outlines.len());
        assert_eq!(editor.selection.len(), outlines.len());
        for outline in &editor.document.objects {
            assert!(matches!(&outline.shape, Shape::Path(path) if path.closed));
            let (min, max) = outline.bounds().unwrap();
            assert!(max.x > min.x && max.y > min.y);
        }
        let min = editor
            .document
            .objects
            .iter()
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| min.x)
            .fold(f64::INFINITY, f64::min);
        assert!((9.0..=11.0).contains(&min));
        assert!(editor.undo().is_some());
        assert!(editor.document.object(&id).is_some());
    }

    #[test]
    fn text_outlines_follow_the_object_transform() {
        let mut editor = editor();
        let id = editor.add_text(Point2::new(0.0, 0.0)).unwrap();
        if let Some(object) = editor.document.object_mut(&id) {
            object.transform = Transform2::translate(30.0, 40.0);
            if let Shape::Text(text) = &mut object.shape {
                text.content = "I".to_string();
            }
        }
        let outlines = editor.convert_text_to_outlines(&id).unwrap();
        let min = futures_min_x(&editor, &outlines);
        assert!((30.0..32.0).contains(&min));
    }

    fn futures_min_x(editor: &EditorState, ids: &[String]) -> f64 {
        ids.iter()
            .filter_map(|id| editor.document.object(id))
            .filter_map(crate::document::Object::bounds)
            .map(|(min, _)| min.x)
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn text_conversion_rejects_other_shapes() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        assert!(editor.convert_text_to_outlines(&rect).is_err());
        assert!(editor.convert_text_to_outlines("missing").is_err());
    }

    #[test]
    fn text_follows_a_horizontal_path() {
        let mut editor = editor();
        let text = editor.add_text(Point2::new(0.0, 0.0)).unwrap();
        if let Some(crate::document::Object {
            shape: Shape::Text(content),
            ..
        }) = editor.document.object_mut(&text)
        {
            content.content = "AB".to_string();
        }
        let path = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(40.0, 0.0))
            .unwrap();
        let outlines = editor.fit_text_to_path(&text, &path).unwrap();
        assert!(outlines.len() >= 2);
        assert!(editor.document.object(&text).is_none());
        assert!(editor.document.object(&path).is_some());
        let (min, max) = editor.selected_bounds().unwrap();
        assert!(min.x >= -1.0 && max.x <= 41.0);
        assert!(min.y >= -0.5 && max.y <= 11.0);
    }

    #[test]
    fn text_rotates_with_a_vertical_path() {
        let mut editor = editor();
        let text = editor.add_text(Point2::new(0.0, 0.0)).unwrap();
        if let Some(crate::document::Object {
            shape: Shape::Text(content),
            ..
        }) = editor.document.object_mut(&text)
        {
            content.content = "AB".to_string();
        }
        let path = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(0.0, 40.0))
            .unwrap();
        editor.fit_text_to_path(&text, &path).unwrap();
        let (min, max) = editor.selected_bounds().unwrap();
        assert!(max.y - min.y > 8.0);
        assert!(max.x <= 1.0);
    }

    #[test]
    fn text_longer_than_the_path_is_scaled_down() {
        let mut editor = editor();
        let text = editor.add_text(Point2::new(0.0, 0.0)).unwrap();
        if let Some(crate::document::Object {
            shape: Shape::Text(content),
            ..
        }) = editor.document.object_mut(&text)
        {
            content.content = "ABCDEFGH".to_string();
        }
        let path = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(5.0, 0.0))
            .unwrap();
        editor.fit_text_to_path(&text, &path).unwrap();
        let (min, max) = editor.selected_bounds().unwrap();
        assert!(max.x - min.x <= 5.0 + 1e-6);
        assert!(max.x > 3.0);
    }

    #[test]
    fn fitting_rejects_invalid_pairs() {
        let mut editor = editor();
        let text = editor.add_text(Point2::new(0.0, 0.0)).unwrap();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        assert!(editor.fit_text_to_path(&rect, &text).is_err());
        assert!(editor.fit_text_to_path(&text, &text).is_err());
        assert!(editor.fit_text_to_path(&text, "missing").is_err());
        assert!(editor.fit_text_to_path("missing", &rect).is_err());
    }

    #[test]
    fn bezier_nodes_become_a_path() {
        use crate::geometry::path::Node;

        let mut editor = editor();
        let nodes = [
            Node {
                point: Point2::new(0.0, 0.0),
                handle_in: None,
                handle_out: Some(Point2::new(3.0, 3.0)),
            },
            Node {
                point: Point2::new(10.0, 0.0),
                handle_in: Some(Point2::new(7.0, 3.0)),
                handle_out: None,
            },
        ];
        let id = editor.add_bezier_nodes(&nodes, false).unwrap();
        let path = editor.document.object(&id).unwrap().world_path();
        assert!(!path.closed);
        assert!(matches!(
            path.segments[0],
            crate::geometry::path::Segment::Cubic(_)
        ));
        assert!(editor.add_bezier_nodes(&nodes[..1], false).is_none());

        let closed = editor
            .add_bezier_nodes(&[nodes[0], nodes[1]], true)
            .unwrap();
        assert!(editor.document.object(&closed).unwrap().world_path().closed);
    }

    #[test]
    fn an_image_can_be_relinked() {
        use crate::objects::{ImageCrop, ImageObject};

        let mut editor = editor();
        // Build an image object directly, since the editor has no image tool.
        let layer = editor.document.layers[0].id.clone();
        let mut image = ImageObject::new("old.png", 100, 50, 96.0);
        image.crop = Some(ImageCrop {
            x: 10,
            y: 10,
            width: 50,
            height: 30,
        });
        let object = Object::new(layer, Shape::Image(image));
        let image_id = object.id.clone();
        editor.document.add_object(object);

        assert!(
            editor
                .relink_image(&image_id, std::path::Path::new("new.png"), 40, 20)
                .is_ok()
        );
        let Shape::Image(image) = &editor.document.object(&image_id).unwrap().shape else {
            panic!("expected image");
        };
        assert_eq!(image.path, "new.png");
        assert_eq!(image.effective_size_px(), (40, 20));
        assert!(image.crop.is_none());
        assert!(editor.undo().is_some());
        let text = editor.add_text(Point2::new(0.0, 0.0)).unwrap();
        assert!(
            editor
                .relink_image(&text, std::path::Path::new("x.png"), 4, 4)
                .is_err()
        );
        assert!(
            editor
                .relink_image("missing", std::path::Path::new("x.png"), 4, 4)
                .is_err()
        );
    }

    #[test]
    fn zoom_uses_the_configured_step() {
        let mut editor = editor();
        editor.zoom_step = 2.0;
        editor.canvas.zoom = 1.0;
        editor.zoom_in();
        assert!((editor.canvas.zoom - 2.0).abs() < 1e-9);
        editor.zoom_in();
        assert!((editor.canvas.zoom - 4.0).abs() < 1e-9);
        editor.zoom_out();
        assert!((editor.canvas.zoom - 2.0).abs() < 1e-9);
        editor.canvas.zoom = crate::editor::canvas::MAX_ZOOM;
        editor.zoom_in();
        assert!((editor.canvas.zoom - crate::editor::canvas::MAX_ZOOM).abs() < 1e-9);
        editor.canvas.zoom = crate::editor::canvas::MIN_ZOOM;
        editor.zoom_out();
        assert!((editor.canvas.zoom - crate::editor::canvas::MIN_ZOOM).abs() < 1e-9);
    }

    #[test]
    fn guides_can_be_added_removed_and_snapped_to() {
        let mut editor = editor();
        let guide = editor.add_guide(true, 25.0).unwrap();
        assert_eq!(editor.document.guides.len(), 1);
        editor.snap_guides = true;
        editor.snap_tolerance_px = 3.0;
        assert_eq!(
            editor.snap(Point2::new(10.0, 24.5)),
            Point2::new(10.0, 25.0)
        );
        editor.snap_guides = false;
        assert_eq!(
            editor.snap(Point2::new(10.0, 24.5)),
            Point2::new(10.0, 24.5)
        );
        editor.guides_visible = false;
        editor.snap_guides = true;
        assert_eq!(
            editor.snap(Point2::new(10.0, 24.5)),
            Point2::new(10.0, 24.5)
        );

        editor.guides_visible = true;
        assert!(editor.remove_guide(&guide));
        assert_eq!(editor.document.guides.len(), 0);
        assert!(editor.undo().is_some());
        assert_eq!(editor.document.guides.len(), 1);
        assert!(!editor.remove_guide("missing"));
        assert!(editor.add_guide(false, f64::NAN).is_none());
    }

    #[test]
    fn text_is_inserted_at_the_click() {
        let mut editor = editor();
        let id = editor.add_text(Point2::new(12.0, 34.0)).unwrap();
        let object = editor.document.object(&id).unwrap();
        let crate::document::Shape::Text(text) = &object.shape else {
            panic!("expected text");
        };
        assert_eq!(text.content, "Text");
        assert!((text.x - 12.0).abs() < 1e-9);
        assert!((text.y - 34.0).abs() < 1e-9);
        assert!(editor.selection.contains(&id));
        let (min, max) = object.bounds().unwrap();
        assert!(max.x > min.x && max.y > min.y);
    }

    #[test]
    fn star_has_twice_as_many_nodes_as_tips() {
        let mut editor = editor();
        let id = editor
            .add_star(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0), 5, 0.5)
            .unwrap();
        let object = editor.document.object(&id).unwrap();
        let path = object.world_path();
        assert!(path.closed);
        assert_eq!(path.nodes().len(), 10);
        let first = path.nodes()[0].point;
        assert!((first.x - 10.0).abs() < 1e-9);
        assert!(first.y.abs() < 1e-9);
        let inner = path.nodes()[1].point;
        assert!((inner.x * inner.x + inner.y * inner.y).sqrt() - 5.0 < 1e-9);
        let (min, max) = object.bounds().unwrap();
        assert!(min.x >= -10.0 && max.x <= 10.0);
    }

    #[test]
    fn star_rejects_invalid_parameters() {
        let mut editor = editor();
        assert!(
            editor
                .add_star(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0), 2, 0.5)
                .is_none()
        );
        assert!(
            editor
                .add_star(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0), 5, 0.0)
                .is_none()
        );
        assert!(
            editor
                .add_star(Point2::new(0.0, 0.0), Point2::new(0.0, 0.0), 5, 0.5)
                .is_none()
        );
        assert_eq!(editor.document.objects.len(), 0);
    }

    #[test]
    fn offset_expands_and_contracts_a_rectangle() {
        let mut editor = editor();
        let rect = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        assert_eq!(editor.offset_selection(2.0).unwrap(), 1);
        assert!((area_of(&editor, &rect) - 196.0).abs() < 1e-3);
        assert!(editor.undo().is_some());
        assert_eq!(editor.offset_selection(-2.0).unwrap(), 1);
        assert!((area_of(&editor, &rect) - 36.0).abs() < 1e-3);
    }

    #[test]
    fn offset_removes_a_collapsed_shape() {
        let mut editor = editor();
        let small = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(2.0, 2.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(small);
        let error = editor.offset_selection(-5.0).unwrap_err();
        assert!(error.contains("too large"));
        assert_eq!(editor.document.objects.len(), 1);
    }

    #[test]
    fn offset_requires_a_selection_and_a_distance() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(4.0, 4.0))
            .unwrap();
        editor.selection.clear();
        assert!(editor.offset_selection(1.0).is_err());
        editor.select_all();
        assert!(editor.offset_selection(0.0).is_err());
        assert!(editor.offset_selection(f64::NAN).is_err());
    }

    #[test]
    fn offset_skips_open_paths() {
        let mut editor = editor();
        let line = editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        editor.selection.clear();
        editor.selection.add(line);
        let error = editor.offset_selection(1.0).unwrap_err();
        assert!(error.contains("closed"));
    }

    #[test]
    fn node_snapping_pulls_to_a_corner() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.canvas.zoom = 1.0;
        editor.snap_nodes = true;
        editor.snap_tolerance_px = 8.0;
        let snapped = editor.snap(Point2::new(10.4, 9.6));
        assert_eq!(snapped, Point2::new(10.0, 10.0));
    }

    #[test]
    fn endpoint_snapping_uses_open_path_ends() {
        let mut editor = editor();
        editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(20.0, 0.0))
            .unwrap();
        editor.snap_nodes = false;
        editor.snap_endpoints = true;
        editor.snap_tolerance_px = 8.0;
        assert_eq!(editor.snap(Point2::new(20.5, 0.4)), Point2::new(20.0, 0.0));
        // A point near the middle of the line is not an endpoint target.
        assert_eq!(editor.snap(Point2::new(10.0, 0.2)), Point2::new(10.0, 0.2));
    }

    #[test]
    fn centre_snapping_uses_object_bounds() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(10.0, 20.0), Point2::new(30.0, 40.0))
            .unwrap();
        editor.snap_centers = true;
        editor.snap_tolerance_px = 8.0;
        assert_eq!(
            editor.snap(Point2::new(20.4, 30.3)),
            Point2::new(20.0, 30.0)
        );
    }

    #[test]
    fn object_snapping_respects_the_pull_radius() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.snap_nodes = true;
        editor.snap_tolerance_px = 4.0;
        // 4 px at 1 px/mm is 4 mm, so 5 mm away is outside the radius.
        assert_eq!(editor.object_snap(Point2::new(15.0, 15.0)), None);
        assert_eq!(
            editor.object_snap(Point2::new(12.0, 12.0)),
            Some(Point2::new(10.0, 10.0))
        );
    }

    #[test]
    fn object_snapping_wins_over_the_grid() {
        let mut editor = editor();
        editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.3, 0.0))
            .unwrap();
        editor.snap_endpoints = true;
        editor.snap_enabled = true;
        editor.snap_step_mm = 1.0;
        editor.snap_tolerance_px = 8.0;
        // The grid would give (10, 0); the endpoint pulls to (10.3, 0).
        assert_eq!(editor.snap(Point2::new(10.4, 0.2)), Point2::new(10.3, 0.0));
    }

    #[test]
    fn snapping_is_off_by_default() {
        let editor = editor();
        assert!(!editor.snap_nodes);
        assert!(!editor.snap_endpoints);
        assert!(!editor.snap_centers);
        assert!(!editor.snap_midpoints);
        assert!(!editor.snap_intersections);
        assert!(!editor.snap_limits);
        assert_eq!(editor.object_snap(Point2::new(1.0, 1.0)), None);
    }

    #[test]
    fn midpoint_snapping_uses_the_segment_centre() {
        let mut editor = editor();
        editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 0.0))
            .unwrap();
        editor.snap_midpoints = true;
        assert_eq!(editor.snap(Point2::new(5.4, 0.3)), Point2::new(5.0, 0.0));
    }

    #[test]
    fn limit_snapping_uses_bounds_corners_and_edges() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 20.0))
            .unwrap();
        editor.snap_limits = true;
        assert_eq!(editor.snap(Point2::new(0.3, 19.6)), Point2::new(0.0, 20.0));
        assert_eq!(editor.snap(Point2::new(5.4, 20.3)), Point2::new(5.0, 20.0));
    }

    #[test]
    fn intersection_snapping_finds_crossings() {
        let mut editor = editor();
        editor
            .add_line(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor
            .add_line(Point2::new(0.0, 10.0), Point2::new(10.0, 0.0))
            .unwrap();
        editor.snap_intersections = true;
        editor.snap_tolerance_px = 3.0;
        assert_eq!(editor.snap(Point2::new(5.3, 4.7)), Point2::new(5.0, 5.0));
        assert_eq!(editor.snap(Point2::new(2.0, 8.0)), Point2::new(2.0, 8.0));
    }

    #[test]
    fn snapping_rounds_points() {
        let mut editor = editor();
        editor.snap_enabled = true;
        editor.snap_step_mm = 5.0;
        let snapped = editor.snap(Point2::new(12.0, 13.0));
        assert!((snapped.x - 10.0).abs() < 1e-9);
        assert!((snapped.y - 15.0).abs() < 1e-9);
    }

    #[test]
    fn undo_and_redo_report_action_names() {
        let mut editor = editor();
        editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        editor.record_action("Move");
        editor.move_selection(2.0, 0.0);

        assert_eq!(editor.history.undo_label(), Some("Move"));
        assert_eq!(editor.undo().as_deref(), Some("Move"));
        assert_eq!(editor.history.redo_label(), Some("Move"));
        assert_eq!(editor.redo().as_deref(), Some("Move"));
        assert_eq!(editor.undo().as_deref(), Some("Move"));
        assert_eq!(editor.undo().as_deref(), Some("Draw Rectangle"));
    }

    #[test]
    fn layer_flash_toggles_without_mutating_the_document() {
        let mut editor = editor();
        let active = editor.active_layer_id.clone();
        let other = editor.document.add_layer("Other").id.clone();
        let shown = editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
            .unwrap();
        let hidden = editor
            .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
            .unwrap();
        editor.document.object_mut(&hidden).unwrap().visible = false;
        let mut on_other = Object::new(
            other,
            Shape::Rect {
                width: 10.0,
                height: 10.0,
                corner_radius: 0.0,
            },
        );
        on_other.transform = Transform2::translate(40.0, 0.0);
        editor.document.add_object(on_other);

        let before = editor.document.clone();
        let undo_len = editor.history.undo_len();
        let revision = editor.geometry_revision;
        assert!(!editor.layer_flash);
        assert_eq!(editor.flashed_objects().len(), 0);

        assert!(editor.toggle_layer_flash());
        assert!(editor.layer_flash);
        let flashed = editor.flashed_objects();
        assert_eq!(flashed.len(), 1);
        assert_eq!(flashed[0].id, shown);
        assert_eq!(flashed[0].layer_id, active);

        assert!(!editor.toggle_layer_flash());
        assert!(!editor.layer_flash);
        assert_eq!(editor.flashed_objects().len(), 0);
        assert_eq!(editor.document, before);
        assert_eq!(editor.history.undo_len(), undo_len);
        assert_eq!(editor.geometry_revision, revision);
    }
}
