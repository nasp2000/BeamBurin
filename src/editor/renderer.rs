#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

use crate::color::parse_hex_color;
use crate::document::{Object, Shape};
use crate::editor::EditorState;
use crate::geometry::{Path, Point2};

/// A shape being dragged out with a drawing tool, in document millimetres.
#[derive(Debug, Clone)]
pub enum PreviewShape {
    Rect { start: Point2, end: Point2 },
    Ellipse { start: Point2, end: Point2 },
    Line { start: Point2, end: Point2 },
    Polyline(Vec<Point2>),
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub dark: bool,
}

impl Theme {
    pub fn canvas_background(self) -> Color32 {
        if self.dark {
            Color32::from_rgb(35, 40, 49)
        } else {
            Color32::from_rgb(233, 237, 242)
        }
    }

    pub fn page_background(self) -> Color32 {
        if self.dark {
            Color32::from_rgb(46, 52, 64)
        } else {
            Color32::WHITE
        }
    }

    pub fn page_border(self) -> Color32 {
        if self.dark {
            Color32::from_rgb(73, 83, 102)
        } else {
            Color32::from_rgb(195, 203, 214)
        }
    }

    pub fn grid(self) -> Color32 {
        if self.dark {
            Color32::from_rgb(59, 65, 76)
        } else {
            Color32::from_rgb(215, 220, 227)
        }
    }

    pub fn ruler(self) -> Color32 {
        if self.dark {
            Color32::from_rgb(148, 155, 168)
        } else {
            Color32::from_rgb(110, 116, 128)
        }
    }

    pub fn selection(self) -> Color32 {
        Color32::from_rgb(78, 161, 220)
    }

    pub fn preview(self) -> Color32 {
        Color32::from_rgb(92, 150, 255)
    }

    /// Outline of the material area the job is clipped to.
    pub fn material(self) -> Color32 {
        Color32::from_rgb(58, 136, 238)
    }

    pub fn object_color(self, color: Option<&str>, fallback: Color32) -> Color32 {
        color
            .and_then(parse_hex_color)
            .map_or(fallback, |(r, g, b)| Color32::from_rgb(r, g, b))
    }
}

pub fn screen_pos(rect: Rect, editor: &EditorState, point: Point2) -> Pos2 {
    let (x, y) = editor.canvas.doc_to_screen(point.x, point.y);
    Pos2::new(rect.min.x + x as f32, rect.min.y + y as f32)
}

pub type ImageTextures = std::collections::HashMap<String, egui::TextureId>;

/// Extra layers painted over the document: toolpaths, image previews and the
/// playback position.
#[derive(Default)]
pub struct CanvasOverlays<'a> {
    pub toolpaths: Option<&'a [crate::gcode::Toolpath]>,
    pub images: Option<&'a ImageTextures>,
    pub playback: Option<(&'a crate::gcode::Playback, f64)>,
    /// Proposed nesting positions, before they are applied.
    pub nest: Option<&'a [crate::editor::NestPlacement]>,
    /// Label each toolpath with its position in the job.
    pub show_order: bool,
    /// Smart alignment guides: `(vertical, coordinate)` in document millimetres.
    pub guides: Option<&'a [(bool, f64)]>,
}

pub fn paint_canvas(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    theme: Theme,
    preview: Option<PreviewShape>,
    overlays: &CanvasOverlays<'_>,
) {
    painter.rect_filled(rect, 0.0, theme.canvas_background());
    paint_page(painter, rect, editor, theme);
    paint_material_limits(painter, rect, editor, theme);
    if editor.canvas.grid_visible {
        paint_grid(painter, rect, editor, theme);
    }
    if let Some(images) = overlays.images {
        paint_guides(painter, rect, editor);
        paint_objects(painter, rect, editor, theme, images);
    } else {
        let empty = ImageTextures::new();
        paint_objects(painter, rect, editor, theme, &empty);
    }
    paint_layer_flash(painter, rect, editor);
    if let Some(toolpaths) = overlays.toolpaths {
        paint_toolpaths(painter, rect, editor, toolpaths, overlays.show_order);
    }
    if let Some((playback, progress)) = overlays.playback {
        paint_playback(painter, rect, editor, playback, progress);
    }
    paint_nodes(painter, rect, editor);
    if let Some(guides) = overlays.guides {
        paint_smart_guides(painter, rect, editor, guides);
    }
    if let Some(placements) = overlays.nest {
        paint_nest(painter, rect, editor, placements);
    }
    paint_rulers(painter, rect, editor, theme);
    if let Some(preview) = preview {
        paint_preview(painter, rect, editor, theme, preview);
    }
    paint_selection(painter, rect, editor, theme);
}

/// Draw the document guides.
fn paint_guides(painter: &Painter, rect: Rect, editor: &EditorState) {
    if !editor.guides_visible || editor.document.guides.is_empty() {
        return;
    }
    let color = Color32::from_rgb(0, 150, 200);
    for guide in &editor.document.guides {
        let points = if guide.horizontal {
            [
                screen_pos(rect, editor, Point2::new(0.0, guide.position)),
                screen_pos(
                    rect,
                    editor,
                    Point2::new(editor.document.width_mm, guide.position),
                ),
            ]
        } else {
            [
                screen_pos(rect, editor, Point2::new(guide.position, 0.0)),
                screen_pos(
                    rect,
                    editor,
                    Point2::new(guide.position, editor.document.height_mm),
                ),
            ]
        };
        painter.line_segment(points, Stroke::new(1.0, color));
    }
}

/// Draw millimetre rulers along the top and left edges.
fn paint_rulers(painter: &Painter, rect: Rect, editor: &EditorState, theme: Theme) {
    if !editor.show_rulers {
        return;
    }
    let band = 18.0;
    let background = if theme.dark {
        Color32::from_rgb(39, 43, 52)
    } else {
        Color32::from_rgb(246, 247, 249)
    };
    let color = if theme.dark {
        Color32::from_rgb(148, 155, 168)
    } else {
        Color32::from_rgb(110, 116, 128)
    };
    let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), band));
    let left = Rect::from_min_size(rect.min, Vec2::new(band, rect.height()));
    painter.rect_filled(top, 0.0, background);
    painter.rect_filled(left, 0.0, background);
    painter.line_segment(
        [
            Pos2::new(rect.min.x, rect.min.y + band),
            Pos2::new(rect.max.x, rect.min.y + band),
        ],
        Stroke::new(1.0, color),
    );
    painter.line_segment(
        [
            Pos2::new(rect.min.x + band, rect.min.y),
            Pos2::new(rect.min.x + band, rect.max.y),
        ],
        Stroke::new(1.0, color),
    );
    let step = editor.canvas.effective_grid_spacing().max(1.0);
    let label_step = step * 5.0;
    let labelled = |value: f64| ((value / label_step).round() * label_step - value).abs() < 1e-6;
    let mut x = 0.0;
    while x <= editor.document.width_mm + 1e-9 {
        let screen_x = rect.min.x + editor.canvas.doc_to_screen(x, 0.0).0 as f32;
        if screen_x >= rect.min.x + band && screen_x <= rect.max.x {
            painter.line_segment(
                [
                    Pos2::new(screen_x, rect.min.y + band - 5.0),
                    Pos2::new(screen_x, rect.min.y + band),
                ],
                Stroke::new(1.0, color),
            );
            if labelled(x) {
                painter.text(
                    Pos2::new(screen_x, rect.min.y + 1.0),
                    Align2::CENTER_TOP,
                    format!("{x:.0}"),
                    FontId::monospace(9.0),
                    color,
                );
            }
        }
        x += step;
    }
    let mut y = 0.0;
    while y <= editor.document.height_mm + 1e-9 {
        let screen_y = rect.min.y + editor.canvas.doc_to_screen(0.0, y).1 as f32;
        if screen_y >= rect.min.y + band && screen_y <= rect.max.y {
            painter.line_segment(
                [
                    Pos2::new(rect.min.x + band - 5.0, screen_y),
                    Pos2::new(rect.min.x + band, screen_y),
                ],
                Stroke::new(1.0, color),
            );
            if labelled(y) {
                painter.text(
                    Pos2::new(rect.min.x + 1.0, screen_y),
                    Align2::LEFT_CENTER,
                    format!("{y:.0}"),
                    FontId::monospace(9.0),
                    color,
                );
            }
        }
        y += step;
    }
}

/// Draw the proposed nesting positions.
fn paint_nest(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    placements: &[crate::editor::NestPlacement],
) {
    let color = Color32::from_rgb(230, 140, 20);
    for placement in placements {
        let min = screen_pos(rect, editor, placement.min);
        let max = screen_pos(
            rect,
            editor,
            Point2::new(
                placement.min.x + placement.width,
                placement.min.y + placement.height,
            ),
        );
        let frame = Rect::from_two_pos(min, max);
        painter.rect_filled(
            frame,
            0.0,
            Color32::from_rgba_unmultiplied(230, 140, 20, 28),
        );
        painter.rect_stroke(
            frame,
            0.0,
            Stroke::new(1.5, color),
            egui::StrokeKind::Inside,
        );
    }
}

/// Draw the editable nodes and handles of the path under editing.
fn paint_nodes(painter: &Painter, rect: Rect, editor: &EditorState) {
    if !editor.is_editing_nodes() {
        return;
    }
    let accent = Color32::from_rgb(78, 161, 220);
    let handle_color = Color32::from_rgb(120, 170, 220);
    let points = editor.node_points();
    let handles = editor.node_handles();
    for (index, point) in points.iter().enumerate() {
        let center = screen_pos(rect, editor, *point);
        if let Some((handle_in, handle_out)) = handles.get(index) {
            for handle in [handle_in, handle_out].into_iter().flatten() {
                let handle_pos = screen_pos(rect, editor, *handle);
                painter.line_segment([center, handle_pos], Stroke::new(1.0, handle_color));
                match editor.handle_style {
                    crate::editor::state::HandleStyle::Circle => {
                        painter.circle_filled(handle_pos, 3.0, handle_color);
                    }
                    crate::editor::state::HandleStyle::Square => {
                        painter.rect_filled(
                            Rect::from_center_size(handle_pos, Vec2::splat(6.0)),
                            0.0,
                            handle_color,
                        );
                    }
                }
            }
        }
        let selected = editor.node_is_selected(index);
        let size = if selected { 4.5 } else { 3.5 };
        let square = Rect::from_center_size(center, egui::vec2(size * 2.0, size * 2.0));
        painter.rect_filled(square, 0.0, if selected { accent } else { Color32::WHITE });
        painter.rect_stroke(
            square,
            0.0,
            Stroke::new(1.0, accent),
            egui::StrokeKind::Outside,
        );
    }
}

/// Draw the part of the job already simulated and the laser head.
fn paint_playback(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    playback: &crate::gcode::Playback,
    progress_mm: f64,
) {
    use crate::gcode::MoveKind;

    let cut_color = Color32::from_rgb(235, 90, 40);
    let travel_color = Color32::from_rgb(120, 170, 220);
    let mut travelled = 0.0;
    for (index, segment) in playback.segments.iter().enumerate() {
        if travelled >= progress_mm {
            break;
        }
        let Some(from) = playback.from_point(index) else {
            continue;
        };
        let remaining = progress_mm - travelled;
        let ratio = if segment.length > 0.0 {
            (remaining / f64::from(segment.length)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let to_point = segment.to_point();
        let to = Point2::new(
            from.x + (to_point.x - from.x) * ratio,
            from.y + (to_point.y - from.y) * ratio,
        );
        let (width, color) = match segment.kind {
            MoveKind::Cut => (2.0, cut_color),
            MoveKind::Travel => (1.0, travel_color),
        };
        painter.line_segment(
            [screen_pos(rect, editor, from), screen_pos(rect, editor, to)],
            Stroke::new(width, color),
        );
        travelled += f64::from(segment.length);
    }
    if let Some(position) = playback.position_at(progress_mm) {
        let head = screen_pos(rect, editor, position.point);
        let color = match position.kind {
            MoveKind::Cut => cut_color,
            MoveKind::Travel => travel_color,
        };
        painter.circle_filled(head, 5.0, color);
        painter.circle_stroke(head, 5.0, Stroke::new(1.0, Color32::WHITE));
    }
}

fn paint_toolpaths(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    toolpaths: &[crate::gcode::Toolpath],
    show_order: bool,
) {
    const PALETTE: [Color32; 6] = [
        Color32::from_rgb(220, 80, 60),
        Color32::from_rgb(60, 140, 220),
        Color32::from_rgb(70, 170, 90),
        Color32::from_rgb(200, 140, 40),
        Color32::from_rgb(160, 90, 200),
        Color32::from_rgb(60, 170, 170),
    ];
    for (index, toolpath) in toolpaths.iter().enumerate() {
        // One colour per operation, so paths that share power and feed match.
        let color = match toolpath.operation_id.as_deref() {
            Some(id) => {
                let operation = editor
                    .document
                    .operations
                    .iter()
                    .position(|operation| operation.id == id)
                    .unwrap_or(index);
                PALETTE[operation % PALETTE.len()]
            }
            None => PALETTE[index % PALETTE.len()],
        };
        if show_order {
            if let Some(start) = toolpath.start() {
                painter.text(
                    screen_pos(rect, editor, start) + Vec2::new(3.0, -3.0),
                    Align2::LEFT_BOTTOM,
                    format!("{}", index + 1),
                    FontId::proportional(11.0),
                    color,
                );
            }
        }
        let mut previous: Option<Pos2> = None;
        for movement in &toolpath.moves {
            let point = screen_pos(rect, editor, Point2::new(movement.x, movement.y));
            match movement.kind {
                crate::gcode::MoveKind::Travel => previous = None,
                crate::gcode::MoveKind::Cut => {
                    if let Some(previous) = previous {
                        painter.line_segment([previous, point], Stroke::new(1.2, color));
                    }
                    previous = Some(point);
                }
            }
        }
    }
}

fn page_screen_rect(rect: Rect, editor: &EditorState) -> Rect {
    let (x0, y0) = editor.canvas.doc_to_screen(0.0, editor.document.height_mm);
    let (x1, y1) = editor.canvas.doc_to_screen(editor.document.width_mm, 0.0);
    Rect::from_min_max(
        Pos2::new(rect.min.x + x0 as f32, rect.min.y + y0 as f32),
        Pos2::new(rect.min.x + x1 as f32, rect.min.y + y1 as f32),
    )
}

fn paint_page(painter: &Painter, rect: Rect, editor: &EditorState, theme: Theme) {
    let page = page_screen_rect(rect, editor).intersect(rect);
    if page.is_positive() {
        painter.rect_filled(page, 0.0, theme.page_background());
        painter.rect_stroke(
            page,
            0.0,
            Stroke::new(1.0, theme.page_border()),
            egui::StrokeKind::Inside,
        );
    }
}

/// Draw the material rectangle and the restricted areas over the page.
fn paint_material_limits(painter: &Painter, rect: Rect, editor: &EditorState, theme: Theme) {
    if let Some(stock) = editor.document.stock {
        paint_limit(painter, rect, editor, stock, theme.material(), 18);
    }
    for area in &editor.document.restricted_areas {
        paint_limit(
            painter,
            rect,
            editor,
            *area,
            Color32::from_rgb(200, 60, 60),
            26,
        );
    }
}

/// Draw one rectangle in document coordinates, clipped to the canvas.
fn paint_limit(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    zone: crate::document::MaterialZone,
    color: Color32,
    fill_alpha: u8,
) {
    let area = Rect::from_two_pos(
        screen_pos(rect, editor, Point2::new(zone.x_mm, zone.max_y())),
        screen_pos(rect, editor, Point2::new(zone.max_x(), zone.y_mm)),
    )
    .intersect(rect);
    if !area.is_positive() {
        return;
    }
    painter.rect_filled(
        area,
        0.0,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), fill_alpha),
    );
    painter.rect_stroke(area, 0.0, Stroke::new(1.5, color), egui::StrokeKind::Inside);
}

fn paint_grid(painter: &Painter, rect: Rect, editor: &EditorState, theme: Theme) {
    let spacing = editor.canvas.effective_grid_spacing();
    if spacing <= 0.0 {
        return;
    }
    let page = page_screen_rect(rect, editor);
    let page = page.intersect(rect);
    if !page.is_positive() {
        return;
    }
    let stroke = Stroke::new(1.0, theme.grid());
    let mut x = 0.0;
    while x <= editor.document.width_mm + 1e-9 {
        let (sx, _) = editor.canvas.doc_to_screen(x, 0.0);
        let sx = rect.min.x + sx as f32;
        if sx >= page.min.x && sx <= page.max.x {
            painter.line_segment(
                [Pos2::new(sx, page.min.y), Pos2::new(sx, page.max.y)],
                stroke,
            );
        }
        x += spacing;
    }
    let mut y = 0.0;
    while y <= editor.document.height_mm + 1e-9 {
        let (_, sy) = editor.canvas.doc_to_screen(0.0, y);
        let sy = rect.min.y + sy as f32;
        if sy >= page.min.y && sy <= page.max.y {
            painter.line_segment(
                [Pos2::new(page.min.x, sy), Pos2::new(page.max.x, sy)],
                stroke,
            );
        }
        y += spacing;
    }
}

fn paint_objects(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    theme: Theme,
    images: &ImageTextures,
) {
    let document = &editor.document;
    for layer in &document.layers {
        if !layer.visible {
            continue;
        }
        let layer_color = Color32::from_rgb(layer.rgb().0, layer.rgb().1, layer.rgb().2);
        for object in document
            .objects
            .iter()
            .filter(|object| object.layer_id == layer.id && object.visible)
        {
            let object_color = object
                .color
                .as_deref()
                .and_then(parse_hex_color)
                .map_or(layer_color, |(r, g, b)| Color32::from_rgb(r, g, b));
            paint_object(painter, rect, editor, theme, object, object_color, images);
        }
    }
}

#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn paint_object(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    theme: Theme,
    object: &Object,
    layer_color: Color32,
    images: &ImageTextures,
) {
    let stroke_color = object
        .color
        .as_deref()
        .and_then(parse_hex_color)
        .map_or_else(
            || theme.object_color(object.style.stroke.as_deref(), layer_color),
            |(r, g, b)| Color32::from_rgb(r, g, b),
        );
    let width = (object.style.stroke_width_mm * editor.canvas.zoom) as f32;
    let stroke = Stroke::new(width.max(1.0), stroke_color);
    let fill_color = object
        .style
        .fill
        .as_deref()
        .and_then(parse_hex_color)
        .map(|(r, g, b)| Color32::from_rgb(r, g, b));

    match &object.shape {
        Shape::Text(text) => {
            let scale = f64::midpoint(
                object.transform.a.hypot(object.transform.b),
                object.transform.c.hypot(object.transform.d),
            );
            let size = (text.size * scale * editor.canvas.zoom) as f32;
            if size >= 3.0 {
                let color = fill_color.unwrap_or(stroke_color);
                // New font families become active at the start of the next
                // pass, so the first frame that uses one must fall back to the
                // built-in family instead of panicking.
                let font_name = crate::textfont::variant(&text.font, text.bold, text.italic);
                let family = crate::textfont::family(&font_name);
                let family = if painter
                    .ctx()
                    .fonts(|fonts| fonts.families().contains(&family))
                {
                    family
                } else {
                    egui::FontFamily::Proportional
                };
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    &text.rendered(),
                    0.0,
                    egui::TextFormat {
                        font_id: FontId::new(size, family),
                        color,
                        extra_letter_spacing: (text.letter_spacing * scale * editor.canvas.zoom)
                            as f32,
                        line_height: Some((text.line_height() * scale * editor.canvas.zoom) as f32),
                        ..egui::TextFormat::default()
                    },
                );
                // Draw from the block's top-left; `left` already applies the
                // text alignment, so the layout itself stays left-aligned.
                let top_left = object.transform.apply(Point2::new(
                    text.left(),
                    text.block_bottom() + text.block_height(),
                ));
                painter.galley(
                    screen_pos(rect, editor, top_left),
                    painter.layout_job(job),
                    color,
                );
            }
        }
        Shape::Image(image) => {
            let Some((min, max)) = object.bounds() else {
                return;
            };
            let p0 = screen_pos(rect, editor, Point2::new(min.x, max.y));
            let p1 = screen_pos(rect, editor, Point2::new(max.x, min.y));
            let image_rect = Rect::from_two_pos(p0, p1);
            if let Some(texture) = images.get(&object.id) {
                painter.image(
                    *texture,
                    image_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            painter.rect_stroke(
                image_rect,
                0.0,
                Stroke::new(1.0, stroke_color),
                egui::StrokeKind::Inside,
            );
            if editor.selection.contains(&object.id) {
                if let Some(crop) = image.crop {
                    let scale_x = image_rect.width() / image.width_px as f32;
                    let scale_y = image_rect.height() / image.height_px as f32;
                    let mask_rect = Rect::from_min_max(
                        Pos2::new(
                            image_rect.left() + crop.x as f32 * scale_x,
                            image_rect.top() + crop.y as f32 * scale_y,
                        ),
                        Pos2::new(
                            image_rect.left() + (crop.x + crop.width) as f32 * scale_x,
                            image_rect.top() + (crop.y + crop.height) as f32 * scale_y,
                        ),
                    );
                    let points = [
                        mask_rect.left_top(),
                        mask_rect.right_top(),
                        mask_rect.right_bottom(),
                        mask_rect.left_bottom(),
                        mask_rect.left_top(),
                    ];
                    painter.extend(egui::Shape::dashed_line(
                        &points,
                        Stroke::new(1.0, Color32::from_rgb(255, 140, 0)),
                        5.0,
                        3.0,
                    ));
                }
            }
            let _ = image;
        }
        _ => {
            if let Some((min, max)) = object.bounds() {
                if let Some(fill) = fill_color {
                    if is_axis_aligned(&object.transform) {
                        let p0 = screen_pos(rect, editor, Point2::new(min.x, max.y));
                        let p1 = screen_pos(rect, editor, Point2::new(max.x, min.y));
                        let fill_rect = Rect::from_two_pos(p0, p1);
                        if matches!(object.shape, Shape::Rect { .. }) {
                            painter.rect_filled(fill_rect, 0.0, fill);
                        } else if matches!(object.shape, Shape::Ellipse { .. }) {
                            painter.add(egui::Shape::ellipse_filled(
                                fill_rect.center(),
                                fill_rect.size() / 2.0,
                                fill,
                            ));
                        }
                    }
                }
            }
            let path = object.world_path();
            paint_path(painter, rect, editor, &path, stroke);
        }
    }
}

fn is_axis_aligned(transform: &crate::geometry::Transform2) -> bool {
    transform.b.abs() < 1e-9 && transform.c.abs() < 1e-9
}

/// Temporary highlight of the active layer's visible shapes. This is a paint
/// pass only: it reads the document and never changes it.
fn paint_layer_flash(painter: &Painter, rect: Rect, editor: &EditorState) {
    if !editor.layer_flash {
        return;
    }
    let stroke = Stroke::new(3.0, Color32::from_rgb(255, 196, 40));
    for object in editor.flashed_objects() {
        paint_path(painter, rect, editor, &object.world_path(), stroke);
    }
}

fn paint_path(painter: &Painter, rect: Rect, editor: &EditorState, path: &Path, stroke: Stroke) {
    let points = path.flatten(0.15);
    if points.len() < 2 {
        return;
    }
    let screen: Vec<Pos2> = points
        .iter()
        .map(|point| screen_pos(rect, editor, *point))
        .collect();
    if path.closed {
        painter.add(egui::Shape::closed_line(screen, stroke));
    } else {
        painter.add(egui::Shape::line(screen, stroke));
    }
}

fn paint_selection(painter: &Painter, rect: Rect, editor: &EditorState, theme: Theme) {
    if !editor.show_selection || editor.selection.is_empty() {
        return;
    }
    let color = crate::color::parse_hex_color(&editor.selection_color)
        .map_or_else(|| theme.selection(), |(r, g, b)| Color32::from_rgb(r, g, b));
    let stroke = Stroke::new(1.5, color);
    if let Some((min, max)) = editor.selected_bounds() {
        let p0 = screen_pos(rect, editor, Point2::new(min.x, max.y));
        let p1 = screen_pos(rect, editor, Point2::new(max.x, min.y));
        let bounds = Rect::from_two_pos(p0, p1).expand(2.0);
        // One object is marked by its handles alone: a dashed rectangle on top
        // of a single drawing reads as a second outline. The frame is only
        // needed to show the shared bounds of a multi-selection.
        if editor.selection.len() > 1 {
            painter.extend(egui::Shape::dashed_line(
                &[
                    bounds.left_top(),
                    bounds.right_top(),
                    bounds.right_bottom(),
                    bounds.left_bottom(),
                    bounds.left_top(),
                ],
                stroke,
                6.0,
                4.0,
            ));
        }
        let centre = bounds.center();
        for handle in [
            bounds.left_top(),
            bounds.center_top(),
            bounds.right_top(),
            bounds.right_center(),
            bounds.right_bottom(),
            bounds.center_bottom(),
            bounds.left_bottom(),
            bounds.left_center(),
        ] {
            painter.rect_filled(Rect::from_center_size(handle, Vec2::splat(7.0)), 1.0, color);
        }
        painter.rect_filled(
            Rect::from_center_size(centre, Vec2::splat(9.0)),
            1.0,
            Color32::from_rgb(46, 160, 67),
        );
        if bounds.width() > 48.0 && bounds.height() > 48.0 {
            for corner in [
                bounds.left_top(),
                bounds.right_top(),
                bounds.right_bottom(),
                bounds.left_bottom(),
            ] {
                let direction = corner - centre;
                let length = direction.length();
                if length <= 1.0 {
                    continue;
                }
                let handle = corner + direction / length * 18.0;
                painter.circle_stroke(handle, 5.0, stroke);
            }
        }
    }
    // Selected objects keep their drawing colour; the dashed bounds above are
    // the only selection tint, so nothing is painted twice.
}

fn paint_smart_guides(painter: &Painter, rect: Rect, editor: &EditorState, guides: &[(bool, f64)]) {
    let stroke = Stroke::new(1.0, Color32::from_rgb(235, 90, 190));
    for (vertical, position) in guides {
        if *vertical {
            let x = screen_pos(rect, editor, Point2::new(*position, 0.0)).x;
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                stroke,
            );
        } else {
            let y = screen_pos(rect, editor, Point2::new(0.0, *position)).y;
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                stroke,
            );
        }
    }
}

fn paint_preview(
    painter: &Painter,
    rect: Rect,
    editor: &EditorState,
    theme: Theme,
    preview: PreviewShape,
) {
    let stroke = Stroke::new(1.5, theme.preview());
    match preview {
        PreviewShape::Rect { start, end } | PreviewShape::Ellipse { start, end } => {
            let p0 = screen_pos(
                rect,
                editor,
                Point2::new(start.x.min(end.x), start.y.max(end.y)),
            );
            let p1 = screen_pos(
                rect,
                editor,
                Point2::new(start.x.max(end.x), start.y.min(end.y)),
            );
            let preview_rect = Rect::from_two_pos(p0, p1);
            if matches!(preview, PreviewShape::Rect { .. }) {
                painter.rect_stroke(preview_rect, 0.0, stroke, egui::StrokeKind::Middle);
            } else {
                painter.add(egui::Shape::ellipse_stroke(
                    preview_rect.center(),
                    preview_rect.size() / 2.0,
                    stroke,
                ));
            }
        }
        PreviewShape::Line { start, end } => {
            painter.line_segment(
                [
                    screen_pos(rect, editor, start),
                    screen_pos(rect, editor, end),
                ],
                stroke,
            );
        }
        PreviewShape::Polyline(points) => {
            let screen: Vec<Pos2> = points
                .iter()
                .map(|point| screen_pos(rect, editor, *point))
                .collect();
            if screen.len() >= 2 {
                painter.add(egui::Shape::line(screen, stroke));
            }
        }
    }
}

/// Toolbar colour swatch helper.
pub fn color_swatch(ui: &mut egui::Ui, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, color);
    ui.painter().rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, Color32::from_gray(100)),
        egui::StrokeKind::Inside,
    );
    response
}

/// Cursor label in millimetres for the status bar.
pub fn format_mm(value: f64) -> String {
    if value.abs() >= 100.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::geometry::Transform2;

    fn colour_of(shape: &egui::Shape) -> Option<Color32> {
        match shape {
            egui::Shape::Path(path) => match path.stroke.color {
                egui::epaint::ColorMode::Solid(color) => Some(color),
                egui::epaint::ColorMode::UV(_) => None,
            },
            egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
            egui::Shape::Rect(rect) => Some(rect.stroke.color),
            egui::Shape::Circle(circle) => Some(circle.stroke.color),
            _ => None,
        }
    }

    /// Paint the fixture and report: red drawing strokes, selection-coloured
    /// line segments, selection-coloured paths, and selection-coloured filled
    /// handles.
    fn selection_paint_counts(widths: &[f64]) -> (usize, usize, usize, usize) {
        let mut document = Document::default();
        let layer = document.layers[0].id.clone();
        let mut ids = Vec::new();
        let mut x = 10.0;
        for width in widths {
            let mut object = Object::new(
                layer.clone(),
                Shape::Rect {
                    width: *width,
                    height: 150.0,
                    corner_radius: 0.0,
                },
            );
            object.transform = Transform2::translate(x, 10.0);
            object.color = Some("#e53935".to_string());
            ids.push(object.id.clone());
            document.add_object(object);
            x += 210.0;
        }
        let mut editor = EditorState::new(document);
        for id in ids {
            editor.selection.add(id);
        }
        editor.selection_color = "#1e88e5".to_string();
        let images = ImageTextures::new();

        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..egui::RawInput::default()
        };
        let mut output = egui::Context::default().run_ui(input, |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
            let theme = Theme { dark: true };
            paint_objects(ui.painter(), rect, &editor, theme, &images);
            paint_selection(ui.painter(), rect, &editor, theme);
        });
        output.textures_delta.clear();

        let mut red = 0;
        let mut segments = 0;
        let mut paths = 0;
        let mut handles = 0;
        let selection = Color32::from_rgb(30, 136, 229);
        for clipped in &output.shapes {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                if rect.fill == selection {
                    handles += 1;
                    continue;
                }
            }
            let Some(color) = colour_of(&clipped.shape) else {
                continue;
            };
            let rgb = (color.r(), color.g(), color.b());
            if rgb == (229, 57, 53) {
                red += 1;
            }
            if rgb == (30, 136, 229) {
                match &clipped.shape {
                    egui::Shape::LineSegment { .. } => segments += 1,
                    egui::Shape::Path(_) => paths += 1,
                    _ => {}
                }
            }
        }
        (red, segments, paths, handles)
    }

    #[test]
    fn a_single_selection_has_no_second_blue_outline() {
        let (red, segments, paths, handles) = selection_paint_counts(&[200.0]);
        assert!(red > 0, "the object lost its drawing colour");
        assert_eq!(
            segments, 0,
            "a single selection drew a second outline over the drawing"
        );
        assert_eq!(
            paths, 0,
            "a selected object was repainted in the selection colour"
        );
        assert!(
            handles >= 8,
            "the selection handles are missing ({handles} handles)"
        );
    }

    #[test]
    fn a_multi_selection_keeps_the_dashed_frame() {
        let (red, segments, paths, handles) = selection_paint_counts(&[100.0, 100.0]);
        assert!(red > 0, "the objects lost their drawing colour");
        assert!(
            segments >= 8,
            "the group bounds frame is not dashed ({segments} segments)"
        );
        assert_eq!(
            paths, 0,
            "a selected object was repainted in the selection colour"
        );
        assert!(handles >= 8, "the selection handles are missing");
    }

    #[test]
    fn layer_flash_outlines_only_visible_shapes_on_the_active_layer() {
        let mut document = Document::default();
        let active = document.layers[0].id.clone();
        let other = document.add_layer("Other").id.clone();
        for (layer, x, visible) in [
            (active.clone(), 0.0, true),
            (active.clone(), 40.0, false),
            (other, 80.0, true),
        ] {
            let mut object = Object::new(
                layer,
                Shape::Rect {
                    width: 20.0,
                    height: 20.0,
                    corner_radius: 0.0,
                },
            );
            object.transform = Transform2::translate(x, 10.0);
            object.visible = visible;
            document.add_object(object);
        }
        let mut editor = EditorState::new(document);
        editor.active_layer_id = active;

        let flash_count = |editor: &EditorState| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..egui::RawInput::default()
            };
            let mut output = egui::Context::default().run_ui(input, |ui| {
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
                paint_layer_flash(ui.painter(), rect, &editor);
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter(|clipped| {
                    colour_of(&clipped.shape) == Some(Color32::from_rgb(255, 196, 40))
                })
                .count()
        };

        editor.layer_flash = true;
        assert_eq!(flash_count(&editor), 1);
        editor.layer_flash = false;
        assert_eq!(flash_count(&editor), 0);
    }
}
