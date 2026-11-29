use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::document::{Document, Object, Shape};
use crate::editor::EditorState;
use crate::errors::{BeamError, Result};
use crate::geometry::{Point2, Transform2};
use crate::operations::{OperationType, OvercutUnit};

/// MCP server state: one open document, mirroring the editor's commands.
///
/// The protocol is JSON-RPC 2.0 over stdio. Every tool calls the same library
/// code as the GUI, so what an agent tests here is what the application does.
#[derive(Debug)]
pub struct McpServer {
    editor: EditorState,
    path: Option<PathBuf>,
    clipboard: Vec<Object>,
    checkpoints: crate::checkpoints::Checkpoints,
    jobs: crate::jobs::Jobs,
    policy: crate::policy::Policy,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    fn font_of(&self, id: &str) -> String {
        self.editor
            .document
            .objects
            .iter()
            .find(|object| object.id == id)
            .and_then(|object| match &object.shape {
                crate::document::Shape::Text(text) => Some(text.font.clone()),
                _ => None,
            })
            .unwrap_or_else(|| crate::textfont::BUNDLED_NAME.to_string())
    }

    /// Swap the editor used by the server, returning the previous one.
    ///
    /// Used by the live bridge to execute a request against the document that is
    /// open in the GUI, then put it back.
    pub fn replace_editor(&mut self, editor: EditorState) -> EditorState {
        std::mem::replace(&mut self.editor, editor)
    }

    pub fn new() -> Self {
        Self {
            editor: EditorState::new(Document::default()),
            path: None,
            clipboard: Vec::new(),
            checkpoints: crate::checkpoints::Checkpoints::new(),
            jobs: crate::jobs::Jobs::new(),
            policy: crate::policy::Policy::unrestricted(),
        }
    }

    /// Add the structured result envelope every tool shares.
    ///
    /// `ok` and `disabled_reason` describe the call, `changed_ids` names the
    /// objects that were added, removed or edited and `undo_label` says what the
    /// new undo step will restore.
    fn describe_change(&self, value: Value, before: &Document) -> Value {
        let after = &self.editor.document;
        let mut changed: Vec<String> = Vec::new();
        for object in &after.objects {
            match before
                .objects
                .iter()
                .find(|candidate| candidate.id == object.id)
            {
                Some(previous) if previous == object => {}
                _ => changed.push(object.id.clone()),
            }
        }
        for object in &before.objects {
            if after
                .objects
                .iter()
                .all(|candidate| candidate.id != object.id)
            {
                changed.push(object.id.clone());
            }
        }
        let document_changed = before != after;
        let undo_label = if document_changed {
            self.editor.history.undo_label().map(str::to_string)
        } else {
            None
        };
        match value {
            Value::Object(mut map) => {
                // `check_job` already uses `ok` for the preflight verdict; keep it.
                map.entry("ok").or_insert_with(|| json!(true));
                map.insert("undo_label".to_string(), json!(undo_label));
                map.insert("changed_ids".to_string(), json!(changed));
                map.insert("disabled_reason".to_string(), Value::Null);
                map.entry("warnings").or_insert_with(|| json!([]));
                Value::Object(map)
            }
            other => json!({
                "ok": true,
                "result": other,
                "undo_label": undo_label,
                "changed_ids": changed,
                "disabled_reason": null,
                "warnings": [],
            }),
        }
    }

    /// Apply the session restrictions (workspace, read-only).
    pub fn set_policy(&mut self, policy: crate::policy::Policy) {
        self.policy = policy;
    }

    /// The restrictions this session runs under.
    pub fn policy(&self) -> &crate::policy::Policy {
        &self.policy
    }

    fn read_resource(&self, params: &Value) -> Result<Value> {
        let uri = params
            .get("uri")
            .and_then(Value::as_str)
            .ok_or_else(|| missing("uri"))?;
        let content = crate::mcp_content::read(uri, &self.editor.document)
            .map_err(BeamError::InvalidInput)?;
        Ok(json!({"contents": [content]}))
    }

    fn read_prompt(params: &Value) -> Result<Value> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| missing("name"))?;
        let arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        crate::mcp_content::prompt(name, &arguments).map_err(BeamError::InvalidInput)
    }

    /// Handle one JSON-RPC request and return the response object.
    pub fn handle(&mut self, request: &Value) -> Value {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}, "resources": {}, "prompts": {}},
                "serverInfo": {"name": "beamburin", "version": env!("CARGO_PKG_VERSION")}
            })),
            "resources/list" => Ok(json!({
                "resources": crate::mcp_content::resources()
            })),
            "resources/read" => self.read_resource(&params),
            "prompts/list" => Ok(json!({
                "prompts": crate::mcp_content::prompts()
            })),
            "prompts/get" => Self::read_prompt(&params),
            "tools/list" => Ok(json!({"tools": tool_definitions()})),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
                let before = self.editor.document.clone();
                match self.call_tool(&name, &arguments) {
                    Ok(value) => Ok(self.describe_change(value, &before)),
                    Err(error) => Err(error),
                }
            }
            "ping" => Ok(json!({})),
            other => Err(BeamError::InvalidInput(format!("unknown method: {other}"))),
        };
        match result {
            Ok(value) => json!({"jsonrpc": "2.0", "id": id, "result": value}),
            Err(error) => {
                let message = error.to_string();
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32000,
                        "message": message,
                        "data": {"ok": false, "disabled_reason": message}
                    }
                })
            }
        }
    }

    /// Apply several tools atomically.
    ///
    /// The whole editor state is snapshotted; on the first failure it is restored
    /// and the error names the step. On success the per-step undo entries are
    /// replaced by one batch entry.
    pub fn apply_batch(&mut self, steps: &[Value]) -> Result<Value> {
        if steps.is_empty() {
            return Err(BeamError::InvalidInput(
                "the batch has no steps".to_string(),
            ));
        }
        if steps.len() > 200 {
            return Err(BeamError::InvalidInput(
                "a batch is limited to 200 steps".to_string(),
            ));
        }
        for step in steps {
            let tool = step
                .get("tool")
                .and_then(Value::as_str)
                .ok_or_else(|| missing("tool"))?;
            if matches!(
                tool,
                "apply_batch"
                    | "open_project"
                    | "save_project"
                    | "import_file"
                    | "import_config_bundle"
                    | "export_config_bundle"
                    | "export_svg"
                    | "export_dxf"
                    | "export_gcode"
                    | "export_print"
                    | "start_job"
            ) {
                return Err(BeamError::InvalidInput(format!(
                    "'{tool}' cannot run inside a batch"
                )));
            }
        }
        let before = self.editor.clone();
        let before_clipboard = self.clipboard.clone();
        let before_path = self.path.clone();
        let mut results = Vec::with_capacity(steps.len());
        for (index, step) in steps.iter().enumerate() {
            let tool = step.get("tool").and_then(Value::as_str).unwrap_or_default();
            let arguments = step.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match self.call_tool(tool, &arguments) {
                Ok(value) => results.push(json!({
                    "index": index,
                    "tool": tool,
                    "result": value,
                })),
                Err(error) => {
                    self.editor = before;
                    self.clipboard = before_clipboard;
                    self.path = before_path;
                    return Err(BeamError::InvalidInput(format!(
                        "step {index} ({tool}) failed: {error}"
                    )));
                }
            }
        }
        let document_before = before.document;
        self.editor.history = before.history;
        self.editor.history.record(&document_before, "Agent batch");
        let ids = self.editor.selection.ids().to_vec();
        for id in ids {
            if self.editor.document.object(&id).is_none() {
                self.editor.selection.remove(&id);
            }
        }
        Ok(json!({
            "ok": true,
            "applied": steps.len(),
            "results": results,
        }))
    }

    /// Resolve the optional `area`/`margin_mm` pair of the vector exports.
    fn export_area_argument(&self, arguments: &Value) -> Result<Option<crate::export::Area>> {
        let Some(value) = arguments.get("area") else {
            if arguments.get("margin_mm").is_some() {
                return Err(BeamError::InvalidInput(
                    "margin_mm needs an area".to_string(),
                ));
            }
            return Ok(None);
        };
        let area = crate::export::Area {
            x: number(value, "x_mm").ok_or_else(|| missing("x_mm"))?,
            y: number(value, "y_mm").ok_or_else(|| missing("y_mm"))?,
            width: number(value, "width_mm").ok_or_else(|| missing("width_mm"))?,
            height: number(value, "height_mm").ok_or_else(|| missing("height_mm"))?,
        };
        let margin = number(arguments, "margin_mm").unwrap_or(0.0);
        let allow = arguments
            .get("allow_outside_page")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(Some(crate::export::expand_area_with(
            area,
            margin,
            self.editor.document.width_mm,
            self.editor.document.height_mm,
            allow,
        )))
    }

    /// Resolve the optional `area` argument of `export_print`.
    fn print_area(&self, arguments: &Value) -> Result<Option<crate::export::Area>> {
        let Some(value) = arguments.get("area") else {
            return Ok(None);
        };
        if value.is_object() {
            return Ok(Some(crate::export::Area {
                x: number(value, "x").ok_or_else(|| missing("x"))?,
                y: number(value, "y").ok_or_else(|| missing("y"))?,
                width: number(value, "width").ok_or_else(|| missing("width"))?,
                height: number(value, "height").ok_or_else(|| missing("height"))?,
            }));
        }
        let name = value.as_str().ok_or_else(|| {
            BeamError::InvalidInput(
                "area must be page, drawing, selection or a rectangle".to_string(),
            )
        })?;
        if name == "page" {
            return Ok(None);
        }
        let objects: Vec<&crate::document::Object> = match name {
            "drawing" => self
                .editor
                .document
                .objects
                .iter()
                .filter(|object| {
                    object.visible
                        && self
                            .editor
                            .document
                            .layer(&object.layer_id)
                            .is_some_and(|layer| layer.visible)
                })
                .collect(),
            "selection" => {
                let ids: Vec<String> = arguments.get("ids").and_then(Value::as_array).map_or_else(
                    || self.editor.selection.ids().to_vec(),
                    |values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    },
                );
                ids.iter()
                    .filter_map(|id| self.editor.document.object(id))
                    .collect()
            }
            other => {
                return Err(BeamError::InvalidInput(format!(
                    "unknown print area '{other}'; use page, drawing, selection or a rectangle"
                )));
            }
        };
        let mut min = crate::geometry::Point2::new(f64::INFINITY, f64::INFINITY);
        let mut max = crate::geometry::Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for object in objects {
            if let Some((low, high)) = object.bounds() {
                min.x = min.x.min(low.x);
                min.y = min.y.min(low.y);
                max.x = max.x.max(high.x);
                max.y = max.y.max(high.y);
            }
        }
        if !min.x.is_finite() || !min.y.is_finite() {
            return Err(BeamError::InvalidInput(
                "the print area has no content".to_string(),
            ));
        }
        Ok(Some(crate::export::Area {
            x: min.x,
            y: min.y,
            width: max.x - min.x,
            height: max.y - min.y,
        }))
    }

    /// A path argument resolved against the session workspace.
    fn path_argument(&self, arguments: &Value, key: &str) -> Result<Option<PathBuf>> {
        match path_argument(arguments, key) {
            Some(path) => Ok(Some(
                self.policy
                    .resolve(&path)
                    .map_err(BeamError::InvalidInput)?,
            )),
            None => Ok(None),
        }
    }

    fn required_path(&self, arguments: &Value, key: &str) -> Result<PathBuf> {
        self.path_argument(arguments, key)?
            .ok_or_else(|| missing(key))
    }

    #[allow(clippy::too_many_lines)]
    fn call_tool(&mut self, name: &str, arguments: &Value) -> Result<Value> {
        self.policy
            .check_tool(name)
            .map_err(BeamError::InvalidInput)?;
        match name {
            "get_status" => Ok(self.status()),
            "new_project" => {
                let width = number(arguments, "width_mm").unwrap_or(300.0);
                let height = number(arguments, "height_mm").unwrap_or(200.0);
                let project = string(arguments, "name").unwrap_or_else(|| "Untitled".to_string());
                let document = Document::new(project, width, height);
                document.validate().map_err(BeamError::InvalidInput)?;
                self.editor.set_document(document);
                self.path = None;
                Ok(self.status())
            }
            "open_project" => {
                let path = self.required_path(arguments, "path")?;
                self.editor.load(&path)?;
                self.path = Some(path);
                Ok(self.status())
            }
            "save_project" => {
                let path = match self.path_argument(arguments, "path")? {
                    Some(path) => Some(path),
                    None => match &self.path {
                        Some(path) => {
                            Some(self.policy.resolve(path).map_err(BeamError::InvalidInput)?)
                        }
                        None => None,
                    },
                };
                let path = path.ok_or_else(|| {
                    BeamError::InvalidInput(
                        "no project path: pass 'path' or open a project".to_string(),
                    )
                })?;
                self.editor.save(&path)?;
                self.path = Some(path.clone());
                Ok(json!({"status": "saved", "path": path.display().to_string()}))
            }
            "export_config_bundle" => {
                let path = self.required_path(arguments, "path")?;
                let bundle = crate::config::bundle::ConfigBundle::new(
                    crate::config::preferences::AppPreferences::load_or_default(
                        &crate::config::preferences::default_path(),
                    )
                    .map_err(BeamError::InvalidInput)?,
                    crate::profiles::load_or_default(&crate::profiles::default_path())?,
                    crate::art_library::load_or_default(&crate::art_library::default_path())?,
                    crate::machines::MachineLibrary::load_or_default(
                        &crate::machines::default_path(),
                    )
                    .map_err(BeamError::InvalidInput)?,
                );
                bundle.save(&path).map_err(BeamError::InvalidInput)?;
                Ok(json!({"status": "exported", "path": path.display().to_string()}))
            }
            "import_config_bundle" => {
                let path = self.required_path(arguments, "path")?;
                let bundle = crate::config::bundle::ConfigBundle::load(&path)
                    .map_err(BeamError::InvalidInput)?;
                bundle
                    .preferences
                    .save(&crate::config::preferences::default_path())
                    .map_err(BeamError::InvalidInput)?;
                crate::profiles::save(&bundle.profiles, &crate::profiles::default_path())?;
                crate::art_library::save(&bundle.art_library, &crate::art_library::default_path())?;
                bundle
                    .machines
                    .save(&crate::machines::default_path())
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"status": "imported", "path": path.display().to_string()}))
            }
            "import_file" => {
                let path = self.required_path(arguments, "path")?;
                let outcome = crate::import::format::import_with_report(&path)?;
                let format = crate::import::format::detect_format(&path);
                let mut document = outcome.document;
                if let Some(stem) = path.file_stem().and_then(|value| value.to_str()) {
                    document.name = stem.to_string();
                }
                self.editor.set_document(document);
                // A drawing import replaces the drawing, so the previous
                // project path must not be reused by a later save; only a
                // project file keeps its own path.
                self.path = if matches!(format, "bwp" | "archive") {
                    Some(path.clone())
                } else {
                    None
                };
                Ok(json!({
                    "objects": self.editor.document.objects.len(),
                    "format": format,
                    "path": self.path.as_ref().map(|path| path.display().to_string()),
                    "warnings": outcome.warnings
                }))
            }
            "add_rectangle" => {
                let width = positive(arguments, "width")?;
                let height = positive(arguments, "height")?;
                let x = number(arguments, "x").unwrap_or(0.0);
                let y = number(arguments, "y").unwrap_or(0.0);
                let id = self.add_shape(
                    Shape::Rect {
                        width,
                        height,
                        corner_radius: number(arguments, "corner_radius").unwrap_or(0.0),
                    },
                    Transform2::translate(x, y),
                )?;
                Ok(json!({"id": id, "objects": self.editor.document.objects.len()}))
            }
            "add_circle" => {
                let radius = positive(arguments, "radius")?;
                let x = number(arguments, "x").unwrap_or(0.0);
                let y = number(arguments, "y").unwrap_or(0.0);
                let id = self.add_shape(
                    Shape::Ellipse {
                        rx: radius,
                        ry: radius,
                    },
                    Transform2::translate(x, y),
                )?;
                Ok(json!({"id": id, "objects": self.editor.document.objects.len()}))
            }
            "add_text" => {
                let x = number(arguments, "x").unwrap_or(0.0);
                let y = number(arguments, "y").unwrap_or(0.0);
                self.editor.selection.clear();
                let id = self
                    .editor
                    .add_text(Point2::new(x, y))
                    .ok_or_else(|| BeamError::InvalidInput("cannot add text".to_string()))?;
                if let Some(content) = string(arguments, "content") {
                    if let Some(object) = self.editor.document.object_mut(&id) {
                        if let Shape::Text(text) = &mut object.shape {
                            text.content = content;
                        }
                    }
                }
                if let Some(size) = number(arguments, "size") {
                    if let Some(object) = self.editor.document.object_mut(&id) {
                        if let Shape::Text(text) = &mut object.shape {
                            text.size = size.max(0.1);
                        }
                    }
                }
                Ok(json!({"id": id, "objects": self.editor.document.objects.len()}))
            }
            "add_line" => {
                let x1 = number(arguments, "x1").ok_or_else(|| missing("x1"))?;
                let y1 = number(arguments, "y1").ok_or_else(|| missing("y1"))?;
                let x2 = number(arguments, "x2").ok_or_else(|| missing("x2"))?;
                let y2 = number(arguments, "y2").ok_or_else(|| missing("y2"))?;
                let mut path = crate::geometry::Path::new();
                path.push(crate::geometry::path::Segment::Line {
                    from: Point2::new(x1, y1),
                    to: Point2::new(x2, y2),
                });
                let id = self.add_shape(Shape::Path(path), Transform2::identity())?;
                Ok(json!({"id": id, "objects": self.editor.document.objects.len()}))
            }
            "list_objects" => {
                let objects: Vec<Value> = self
                    .editor
                    .document
                    .objects
                    .iter()
                    .map(|object| {
                        let bounds = object.bounds().map(|(min, max)| {
                            json!({
                                "min": [min.x, min.y],
                                "max": [max.x, max.y]
                            })
                        });
                        json!({
                            "id": object.id,
                            "name": object.name,
                            "type": object.shape.kind_name(),
                            "layer": object.layer_id,
                            "operation": object.operation_id,
                            "bounds": bounds
                        })
                    })
                    .collect();
                Ok(json!({"objects": objects}))
            }
            "checkpoint" => {
                let name = string(arguments, "name").unwrap_or_else(|| {
                    format!("checkpoint {}", self.checkpoints.len().saturating_add(1))
                });
                let index = self.checkpoints.push(name.clone(), &self.editor.document);
                Ok(json!({
                    "index": index,
                    "name": name,
                    "total": self.checkpoints.len(),
                }))
            }
            "restore_checkpoint" => {
                let index = if let Some(index) = arguments.get("index").and_then(Value::as_u64) {
                    usize::try_from(index).map_err(|_| {
                        BeamError::InvalidInput("the checkpoint index is too large".to_string())
                    })?
                } else {
                    let name = string(arguments, "name").ok_or_else(|| {
                        BeamError::InvalidInput("pass a checkpoint index or name".to_string())
                    })?;
                    self.checkpoints.find(&name).ok_or_else(|| {
                        BeamError::InvalidInput(format!("unknown checkpoint: {name}"))
                    })?
                };
                let document = self.checkpoints.get(index).ok_or_else(|| {
                    BeamError::InvalidInput(format!("unknown checkpoint index: {index}"))
                })?;
                let name = self
                    .checkpoints
                    .name(index)
                    .unwrap_or("checkpoint")
                    .to_string();
                self.editor
                    .record_action(&format!("Restore checkpoint '{name}'"));
                self.editor.document = document;
                let ids = self.editor.selection.ids().to_vec();
                for id in ids {
                    if self.editor.document.object(&id).is_none() {
                        self.editor.selection.remove(&id);
                    }
                }
                Ok(json!({
                    "index": index,
                    "name": name,
                    "objects": self.editor.document.objects.len(),
                }))
            }
            "list_checkpoints" => Ok(json!({
                "checkpoints": (0..self.checkpoints.len())
                    .map(|index| json!({
                        "index": index,
                        "name": self.checkpoints.name(index),
                    }))
                    .collect::<Vec<_>>(),
            })),
            "list_parameters" => {
                let document = &self.editor.document;
                let values = crate::parameters::resolved(&document.parameters);
                let parameters: Vec<Value> = document
                    .parameters
                    .iter()
                    .zip(values)
                    .map(|(parameter, (_, value))| {
                        let mut entry = json!({
                            "name": parameter.name,
                            "expression": parameter.expression,
                            "unit": parameter.unit,
                        });
                        match value {
                            Ok(value) => entry["value"] = json!(value),
                            Err(error) => entry["error"] = json!(error),
                        }
                        entry
                    })
                    .collect();
                let operations: Vec<Value> = document
                    .operations
                    .iter()
                    .filter(|operation| !operation.params.expressions.is_empty())
                    .map(|operation| {
                        let expressions: Vec<Value> = operation
                            .params
                            .expressions
                            .iter()
                            .map(|(field, expression)| {
                                match crate::parameters::evaluate(expression, &document.parameters)
                                {
                                    Ok(value) => json!({
                                        "field": field,
                                        "expression": expression,
                                        "value": value,
                                    }),
                                    Err(error) => json!({
                                        "field": field,
                                        "expression": expression,
                                        "error": error,
                                    }),
                                }
                            })
                            .collect();
                        json!({
                            "id": operation.id,
                            "name": operation.name,
                            "expressions": expressions,
                        })
                    })
                    .collect();
                Ok(json!({"parameters": parameters, "operations": operations}))
            }
            "set_parameters" => {
                let list = arguments
                    .get("parameters")
                    .and_then(Value::as_array)
                    .ok_or_else(|| missing("parameters"))?;
                let mut parameters = Vec::with_capacity(list.len());
                for entry in list {
                    let name = entry
                        .get("name")
                        .and_then(Value::as_str)
                        .ok_or_else(|| missing("name"))?;
                    let expression = entry
                        .get("expression")
                        .and_then(Value::as_str)
                        .ok_or_else(|| missing("expression"))?;
                    let mut parameter = crate::parameters::Parameter::new(name, expression);
                    parameter.unit = entry
                        .get("unit")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    parameters.push(parameter);
                }
                let mut candidate = self.editor.document.clone();
                candidate.parameters = parameters;
                candidate.validate().map_err(BeamError::InvalidInput)?;
                self.editor.record_action("Set parameters");
                self.editor.document = candidate;
                Ok(json!({"parameters": self.editor.document.parameters.len()}))
            }
            "set_operation_expressions" => {
                let id = string(arguments, "operation").ok_or_else(|| missing("operation"))?;
                let entries = arguments
                    .get("expressions")
                    .and_then(Value::as_object)
                    .ok_or_else(|| missing("expressions"))?;
                let mut expressions = std::collections::BTreeMap::new();
                for (field, value) in entries {
                    if !crate::operations::model::EXPRESSION_FIELDS.contains(&field.as_str()) {
                        return Err(BeamError::InvalidInput(format!(
                            "unknown expression field: {field}"
                        )));
                    }
                    let expression = value.as_str().ok_or_else(|| missing("expression value"))?;
                    if !expression.trim().is_empty() {
                        expressions.insert(field.clone(), expression.to_string());
                    }
                }
                let index = self
                    .editor
                    .document
                    .operations
                    .iter()
                    .position(|operation| operation.id == id || operation.name == id)
                    .ok_or_else(|| BeamError::InvalidInput(format!("unknown operation: {id}")))?;
                let mut candidate = self.editor.document.clone();
                candidate.operations[index].params.expressions = expressions;
                candidate.validate().map_err(BeamError::InvalidInput)?;
                self.editor.record_action("Set expressions");
                self.editor.document = candidate;
                Ok(json!({
                    "operation": self.editor.document.operations[index].id,
                    "expressions": self.editor.document.operations[index].params.expressions,
                }))
            }
            "list_layers" => {
                let layers: Vec<Value> = self
                    .editor
                    .document
                    .layers
                    .iter()
                    .map(|layer| {
                        json!({
                            "id": layer.id,
                            "name": layer.name,
                            "color": layer.color,
                            "visible": layer.visible,
                            "locked": layer.locked,
                            "objects": self.editor.document.objects_on_layer(&layer.id).len()
                        })
                    })
                    .collect();
                Ok(json!({"layers": layers}))
            }
            "add_layer" => {
                let name = string(arguments, "name").ok_or_else(|| missing("name"))?;
                let id = self.editor.document.add_layer(name).id.clone();
                Ok(json!({"id": id, "layers": self.editor.document.layers.len()}))
            }
            "delete_objects" => {
                let ids = arguments
                    .get("ids")
                    .and_then(Value::as_array)
                    .ok_or_else(|| missing("ids"))?;
                // Only record a history step when there is something to remove,
                // so an unknown id does not leave an empty undo entry.
                let existing: Vec<String> = ids
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|id| self.editor.document.object(id).is_some())
                    .map(str::to_string)
                    .collect();
                if !existing.is_empty() {
                    self.editor.record_action("Delete objects");
                }
                for id in &existing {
                    self.editor.document.remove_object(id);
                    self.editor.selection.remove(id);
                }
                Ok(
                    json!({"removed": existing.len(), "objects": self.editor.document.objects.len()}),
                )
            }
            "create_operation" => {
                let name = string(arguments, "name").unwrap_or_else(|| "Operation".to_string());
                let op_type = parse_operation_type(
                    string(arguments, "type")
                        .as_deref()
                        .unwrap_or("outline_cutting"),
                )?;
                let id = self.editor.add_operation(name, op_type);
                if let Some(operation) = self
                    .editor
                    .document
                    .operations
                    .iter_mut()
                    .find(|operation| operation.id == id)
                {
                    if let Some(speed) = number(arguments, "speed") {
                        operation.params.speed = speed;
                    }
                    if let Some(power) = number(arguments, "power") {
                        operation.params.power = power;
                    }
                    if let Some(min_power) = arguments.get("min_power") {
                        operation.params.min_power = min_power.as_f64();
                    }
                    if let Some(passes) = number(arguments, "passes") {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let passes = passes.max(1.0) as u32;
                        operation.params.passes = passes;
                    }
                    if let Some(interval) = number(arguments, "line_interval_mm") {
                        operation.params.line_interval_mm = interval;
                    }
                    if let Some(angle) = number(arguments, "fill_angle_degrees") {
                        operation.params.fill_angle_degrees = angle;
                    }
                    if let Some(v) = number(arguments, "fill_angle_increment_degrees") {
                        operation.params.fill_angle_increment_degrees = v;
                    }
                    if let Some(v) = number(arguments, "fill_pass_count") {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        {
                            operation.params.fill_pass_count = (v.round() as u32).clamp(1, 100);
                        }
                    }
                    if let Some(margin) = number(arguments, "fill_margin_mm") {
                        operation.params.fill_margin_mm = margin;
                    }
                    if let Some(offset) = number(arguments, "fill_offset_mm") {
                        operation.params.fill_offset_mm = offset;
                    }
                    if let Some(alternate) =
                        arguments.get("fill_alternate").and_then(Value::as_bool)
                    {
                        operation.params.fill_alternate = alternate;
                    }
                    if let Some(overcut) = number(arguments, "overcut") {
                        operation.params.overcut = overcut;
                    }
                    if let Some(unit) = string(arguments, "overcut_unit") {
                        operation.params.overcut_unit = parse_overcut_unit(&unit)?;
                    }
                    if let Some(perforation) = arguments.get("perforation").and_then(Value::as_bool)
                    {
                        operation.params.perforation = perforation;
                    }
                    if let Some(length) = number(arguments, "perforation_length_mm") {
                        operation.params.perforation_length_mm = length;
                    }
                    if let Some(gap) = number(arguments, "perforation_gap_mm") {
                        operation.params.perforation_gap_mm = gap;
                    }
                    if let Some(sub_layers) = arguments.get("sub_layers").and_then(Value::as_array)
                    {
                        operation.sub_layers.clear();
                        for (index, entry) in sub_layers.iter().enumerate() {
                            let mut sub = crate::operations::SubLayer::new(
                                entry
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&format!("Sub-layer {}", index + 1)),
                                operation.params.clone(),
                            );
                            if let Some(enabled) = entry.get("enabled").and_then(Value::as_bool) {
                                sub.enabled = enabled;
                            }
                            if let Some(params) = entry.get("params").and_then(Value::as_object) {
                                apply_operation_params(&mut sub.params, params)?;
                            }
                            sub.validate().map_err(BeamError::InvalidInput)?;
                            operation.sub_layers.push(sub);
                        }
                    }
                    operation.validate().map_err(BeamError::InvalidInput)?;
                }
                Ok(json!({"id": id, "operations": self.editor.document.operations.len()}))
            }
            "assign_operation_to_layer" => {
                let operation =
                    string(arguments, "operation").ok_or_else(|| missing("operation"))?;
                let layer = string(arguments, "layer")
                    .unwrap_or_else(|| self.editor.active_layer_id.clone());
                let assigned = self
                    .editor
                    .assign_operation_to_layer(&layer, Some(&operation));
                Ok(json!({"assigned": assigned, "layer": layer}))
            }
            "set_operation_dependency" => {
                let operation =
                    string(arguments, "operation").ok_or_else(|| missing("operation"))?;
                let depends_on = arguments.get("depends_on").and_then(Value::as_str);
                if !self.editor.set_operation_dependency(&operation, depends_on) {
                    return Err(BeamError::InvalidInput(
                        "cannot set that operation dependency".to_string(),
                    ));
                }
                Ok(json!({"operation": operation}))
            }
            "duplicate_operation" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                let copy = self
                    .editor
                    .duplicate_operation(&id)
                    .ok_or_else(|| BeamError::InvalidInput(format!("unknown operation: {id}")))?;
                Ok(json!({
                    "id": copy,
                    "operations": self.editor.document.operations.len()
                }))
            }
            "assign_operation" => {
                let operation =
                    string(arguments, "operation").ok_or_else(|| missing("operation"))?;
                let ids: Vec<String> = arguments.get("ids").and_then(Value::as_array).map_or_else(
                    || {
                        self.editor
                            .document
                            .objects
                            .iter()
                            .map(|object| object.id.clone())
                            .collect()
                    },
                    |values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    },
                );
                let mut assigned = 0;
                for id in ids {
                    if let Some(object) = self.editor.document.object_mut(&id) {
                        object.operation_id = Some(operation.clone());
                        assigned += 1;
                    }
                }
                Ok(json!({"assigned": assigned}))
            }
            "boolean" => {
                let operation =
                    string(arguments, "operation").ok_or_else(|| missing("operation"))?;
                let op = parse_boolean_op(&operation)?;
                let ids = arguments
                    .get("ids")
                    .and_then(Value::as_array)
                    .ok_or_else(|| missing("ids"))?;
                self.select_ids(ids)?;
                let contours = self
                    .editor
                    .boolean_selection(op)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "contours": contours,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "offset" => {
                let distance = number(arguments, "distance").ok_or_else(|| missing("distance"))?;
                self.select_scope(arguments)?;
                let count = self
                    .editor
                    .offset_selection(distance)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "offset": count,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "wobble_selection" => {
                self.select_scope(arguments)?;
                let options = crate::geometry::wobble::WobbleOptions {
                    amplitude_mm: number(arguments, "amplitude").unwrap_or(0.5),
                    wavelength_mm: number(arguments, "wavelength").unwrap_or(4.0),
                    seed: arguments.get("seed").and_then(Value::as_u64).unwrap_or(1),
                };
                let report = self
                    .editor
                    .wobble_selection(options)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "objects": report.objects,
                    "segments": report.segments,
                    "bounds": report.bounds.map(|(low, high)| json!({
                        "min_x": low.x, "min_y": low.y,
                        "max_x": high.x, "max_y": high.y
                    })),
                    "converted_text": report.converted_text
                }))
            }
            "resize_selection" => {
                self.select_scope(arguments)?;
                let width = number(arguments, "width").ok_or_else(|| missing("width"))?;
                let height = number(arguments, "height").ok_or_else(|| missing("height"))?;
                let preserve = arguments
                    .get("preserve_proportions")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !self.editor.set_selection_size(width, height, preserve) {
                    return Err(BeamError::InvalidInput(
                        "cannot resize the selection".to_string(),
                    ));
                }
                Ok(self.status())
            }
            "skew_selection" => {
                self.select_scope(arguments)?;
                let x = number(arguments, "x_degrees").unwrap_or(0.0);
                let y = number(arguments, "y_degrees").unwrap_or(0.0);
                if !self.editor.skew_selection(x, y) {
                    return Err(BeamError::InvalidInput(
                        "cannot skew the selection".to_string(),
                    ));
                }
                Ok(self.status())
            }
            "reset_transforms" => {
                self.select_scope(arguments)?;
                let count = self.editor.reset_transforms();
                Ok(json!({"reset": count}))
            }
            "bring_to_front" => {
                self.select_scope(arguments)?;
                let changed = self.editor.bring_selection_to_front();
                Ok(json!({"moved": changed}))
            }
            "send_to_back" => {
                self.select_scope(arguments)?;
                let changed = self.editor.send_selection_to_back();
                Ok(json!({"moved": changed}))
            }
            "center_on_page" => {
                self.select_scope(arguments)?;
                let centered = self.editor.center_selection_on_page();
                Ok(json!({"centered": centered}))
            }
            "distribute_on_page" => {
                self.select_scope(arguments)?;
                let horizontal = string(arguments, "axis").as_deref() != Some("vertical");
                let distributed = self.editor.distribute_selection_on_page(horizontal);
                Ok(json!({"distributed": distributed}))
            }
            "copy_objects" => {
                self.select_scope(arguments)?;
                self.clipboard = self.editor.copy_selection();
                Ok(json!({"copied": self.clipboard.len()}))
            }
            "cut_objects" => {
                self.select_scope(arguments)?;
                self.clipboard = self.editor.cut_selection();
                Ok(json!({
                    "cut": self.clipboard.len(),
                    "objects": self.editor.document.objects.len()
                }))
            }
            "paste_objects" => {
                let pasted = self.editor.paste_objects(&self.clipboard);
                Ok(json!({
                    "pasted": pasted,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "paste_in_place" => {
                let report = self.editor.paste_objects_in_place(&self.clipboard);
                let message = if report.pasted == 0 {
                    "Nothing to paste in place"
                } else if report.cleared_holes > 0 {
                    "Pasted; some hole links were cleared"
                } else {
                    "Pasted in place"
                };
                Ok(json!({
                    "pasted": report.pasted,
                    "cleared_holes": report.cleared_holes,
                    "objects": self.editor.document.objects.len(),
                    "message": message
                }))
            }
            "select_smaller_than_selected" => {
                let selected = self
                    .editor
                    .select_smaller_than_selected()
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"selected": selected}))
            }
            "select_open_shapes_with_fill" => {
                let selected = self.editor.select_open_shapes_with_fill();
                Ok(json!({"selected": selected}))
            }
            "dock_objects" => {
                self.select_scope(arguments)?;
                let side = match string(arguments, "side").as_deref() {
                    Some("left") => crate::editor::state::DockSide::Left,
                    Some("right") => crate::editor::state::DockSide::Right,
                    Some("up") => crate::editor::state::DockSide::Up,
                    Some("down") => crate::editor::state::DockSide::Down,
                    Some(other) => {
                        return Err(BeamError::InvalidInput(format!(
                            "unknown dock side '{other}'; use left, right, up or down"
                        )));
                    }
                    None => return Err(missing("side")),
                };
                let spacing = number(arguments, "spacing").unwrap_or(2.0);
                let preserve = arguments
                    .get("preserve")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let report = self
                    .editor
                    .dock_selection(side, spacing, preserve)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "moved": report.moved,
                    "warnings": report.warnings,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "invert_selection" => {
                let count = self.editor.invert_selection();
                Ok(json!({"selected": count}))
            }
            "lock_objects" => {
                self.select_scope(arguments)?;
                let count = self.editor.lock_selection();
                Ok(json!({"locked": count}))
            }
            "unlock_objects" => {
                self.select_scope(arguments)?;
                let count = self.editor.unlock_selection();
                Ok(json!({"unlocked": count}))
            }
            "duplicate_grid" => {
                self.select_scope(arguments)?;
                let options = crate::editor::GridOptions {
                    columns: usize::try_from(
                        arguments
                            .get("columns")
                            .and_then(Value::as_u64)
                            .unwrap_or(2),
                    )
                    .unwrap_or(2),
                    rows: usize::try_from(
                        arguments.get("rows").and_then(Value::as_u64).unwrap_or(2),
                    )
                    .unwrap_or(2),
                    dx: number(arguments, "dx").unwrap_or(10.0),
                    dy: number(arguments, "dy").unwrap_or(10.0),
                    margin_x: number(arguments, "margin_x").unwrap_or(0.0),
                    margin_y: number(arguments, "margin_y").unwrap_or(0.0),
                    column_major: arguments
                        .get("column_major")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    virtual_array: false,
                };
                let created = self.editor.duplicate_grid_with(&options);
                Ok(json!({
                    "created": created,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "create_array" => {
                self.select_scope(arguments)?;
                let layout = array_layout(arguments)?;
                let ids = self.editor.selection.ids().to_vec();
                let id = self
                    .editor
                    .create_array(layout, &ids)
                    .map_err(BeamError::InvalidInput)?;
                let copies = self
                    .editor
                    .document
                    .array(&id)
                    .map_or(0, |array| array.layout.cells().saturating_sub(1));
                Ok(json!({"array": id, "copies": copies}))
            }
            "edit_array" => {
                let id = string(arguments, "array").ok_or_else(|| missing("array"))?;
                let layout = array_layout(arguments)?;
                let copies = self
                    .editor
                    .update_array(&id, layout)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"array": id, "copies": copies}))
            }
            "add_to_array" => {
                let id = string(arguments, "array").ok_or_else(|| missing("array"))?;
                let ids = string_list(arguments, "ids")?;
                let count = self
                    .editor
                    .add_to_array(&id, &ids)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"array": id, "added": count}))
            }
            "remove_from_array" => {
                let id = string(arguments, "array").ok_or_else(|| missing("array"))?;
                let ids = string_list(arguments, "ids")?;
                let count = self
                    .editor
                    .remove_from_array(&id, &ids)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"array": id, "removed": count}))
            }
            "duplicate_array" => {
                let id = string(arguments, "array").ok_or_else(|| missing("array"))?;
                let dx = number(arguments, "dx").unwrap_or(10.0);
                let dy = number(arguments, "dy").unwrap_or(0.0);
                let new_id = self
                    .editor
                    .duplicate_array(&id, dx, dy)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"array": new_id}))
            }
            "flatten_array" => {
                let id = string(arguments, "array").ok_or_else(|| missing("array"))?;
                let count = self
                    .editor
                    .flatten_array(&id)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"flattened": count}))
            }
            "list_arrays" => {
                let arrays: Vec<Value> = self
                    .editor
                    .document
                    .arrays
                    .iter()
                    .map(|array| {
                        json!({
                            "id": array.id,
                            "name": array.name,
                            "sources": &array.source_ids,
                            "cells": array.layout.cells(),
                            "layout": &array.layout
                        })
                    })
                    .collect();
                Ok(json!({"arrays": arrays, "count": arrays.len()}))
            }
            "mirror_across_line" => {
                self.select_scope(arguments)?;
                let line = arguments
                    .get("line")
                    .and_then(Value::as_array)
                    .ok_or_else(|| missing("line"))?;
                if line.len() != 2 {
                    return Err(BeamError::InvalidInput(
                        "line needs exactly two points".to_string(),
                    ));
                }
                let point = |value: &Value| -> Result<crate::geometry::Point2> {
                    let x = value
                        .get("x")
                        .and_then(Value::as_f64)
                        .ok_or_else(|| missing("x"))?;
                    let y = value
                        .get("y")
                        .and_then(Value::as_f64)
                        .ok_or_else(|| missing("y"))?;
                    Ok(crate::geometry::Point2::new(x, y))
                };
                let a = point(&line[0])?;
                let b = point(&line[1])?;
                let ids = self.editor.selection.ids().to_vec();
                let report = self
                    .editor
                    .mirror_ids_across_line(&ids, a, b)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "mirrored": report.mirrored,
                    "converted_text": report.converted_text,
                    "axis": [[a.x, a.y], [b.x, b.y]]
                }))
            }
            "fillet_selection" => {
                self.select_scope(arguments)?;
                let radius = positive(arguments, "radius")?;
                let changed = self
                    .editor
                    .fillet_selection(radius)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"changed": changed, "radius": radius}))
            }
            "two_point_rotate_scale" => {
                self.select_scope(arguments)?;
                let point = |key: &str| -> Result<crate::geometry::Point2> {
                    let value = arguments.get(key).ok_or_else(|| missing(key))?;
                    let x = value
                        .get("x")
                        .and_then(Value::as_f64)
                        .ok_or_else(|| missing("x"))?;
                    let y = value
                        .get("y")
                        .and_then(Value::as_f64)
                        .ok_or_else(|| missing("y"))?;
                    Ok(crate::geometry::Point2::new(x, y))
                };
                let pivot = point("pivot")?;
                let from = point("from")?;
                let to = point("to")?;
                let scale = arguments
                    .get("scale")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ids = self.editor.selection.ids().to_vec();
                let report = self
                    .editor
                    .two_point_ids(&ids, pivot, from, to, scale)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "transformed": report.transformed,
                    "angle_degrees": report.angle_degrees,
                    "scale": report.scale,
                    "converted_text": report.converted_text
                }))
            }
            "shape_maker" => {
                self.select_scope(arguments)?;
                let report = self
                    .editor
                    .shape_maker(number(arguments, "tolerance"))
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "shapes": report.shapes,
                    "holes": report.holes,
                    "ignored": report.open_chains_ignored
                }))
            }
            "trace_image" => {
                let options = trace_options(arguments);
                let id = string(arguments, "id");
                let path = string(arguments, "path").map(std::path::PathBuf::from);
                let paths = string_list(arguments, "paths")
                    .ok()
                    .map(|items| {
                        items
                            .into_iter()
                            .map(std::path::PathBuf::from)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let delete = arguments
                    .get("delete_source")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !paths.is_empty() {
                    if id.is_some() || path.is_some() || delete {
                        return Err(BeamError::InvalidInput(
                            "trace_image with paths cannot use id, path or delete_source"
                                .to_string(),
                        ));
                    }
                    let report = self
                        .editor
                        .trace_images(&paths, &options)
                        .map_err(BeamError::InvalidInput)?;
                    return Ok(json!({
                        "files": report.files.iter().map(|file| json!({
                            "path": file.path,
                            "objects": file.objects,
                            "contours": file.contours,
                            "holes": file.holes,
                            "error": file.error,
                        })).collect::<Vec<_>>(),
                        "traced_files": report.traced_files,
                        "failed_files": report.failed_files,
                        "objects": report.objects,
                    }));
                }
                if id.is_none() == path.is_none() {
                    return Err(BeamError::InvalidInput(
                        "trace_image needs exactly one of id, path, or paths".to_string(),
                    ));
                }
                if delete && id.is_none() {
                    return Err(BeamError::InvalidInput(
                        "delete_source needs an image id".to_string(),
                    ));
                }
                let report = self
                    .editor
                    .trace_image(id.as_deref(), path.as_deref(), &options, delete)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "objects": report.objects,
                    "contours": report.contours,
                    "holes": report.holes,
                    "warnings": []
                }))
            }
            "warp_selection" => {
                self.select_scope(arguments)?;
                let points = point_list(arguments, "points")?;
                if points.len() != 4 {
                    return Err(BeamError::InvalidInput(
                        "points needs exactly four corners".to_string(),
                    ));
                }
                let report = self
                    .editor
                    .warp_selection([points[0], points[1], points[2], points[3]])
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "objects": report.objects,
                    "segments": report.segments,
                    "bounds": report.bounds.map(|(low, high)| json!({
                        "min_x": low.x, "min_y": low.y,
                        "max_x": high.x, "max_y": high.y
                    }))
                }))
            }
            "deform_selection" => {
                self.select_scope(arguments)?;
                let points = point_list(arguments, "points")?;
                if points.len() != 16 {
                    return Err(BeamError::InvalidInput(
                        "points needs exactly sixteen nodes".to_string(),
                    ));
                }
                let mut nodes = [[crate::geometry::Point2::origin(); 4]; 4];
                for (index, point) in points.iter().enumerate() {
                    nodes[index / 4][index % 4] = *point;
                }
                let report = self
                    .editor
                    .deform_selection(nodes)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "objects": report.objects,
                    "segments": report.segments,
                    "bounds": report.bounds.map(|(low, high)| json!({
                        "min_x": low.x, "min_y": low.y,
                        "max_x": high.x, "max_y": high.y
                    }))
                }))
            }
            "taper_warp" => {
                self.select_scope(arguments)?;
                let orientation = match string(arguments, "orientation").as_deref() {
                    Some("bottom") => crate::geometry::warp::TaperOrientation::Bottom,
                    Some("left") => crate::geometry::warp::TaperOrientation::Left,
                    Some("right") => crate::geometry::warp::TaperOrientation::Right,
                    _ => crate::geometry::warp::TaperOrientation::Top,
                };
                let spec = crate::geometry::warp::TaperSpec {
                    top_width: number(arguments, "top_width").unwrap_or(20.0),
                    bottom_width: number(arguments, "bottom_width").unwrap_or(40.0),
                    length: number(arguments, "length").unwrap_or(50.0),
                    orientation,
                    diameters: arguments
                        .get("diameters")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    wrap_fraction: number(arguments, "wrap_fraction").unwrap_or(100.0),
                };
                let report = self
                    .editor
                    .taper_warp(spec)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "objects": report.objects,
                    "segments": report.segments,
                    "bounds": report.bounds.map(|(low, high)| json!({
                        "min_x": low.x, "min_y": low.y,
                        "max_x": high.x, "max_y": high.y
                    }))
                }))
            }
            "apply_image_mask" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let shapes = string_list(arguments, "shapes")?;
                let keep = arguments
                    .get("keep_shapes")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let invert = arguments
                    .get("invert")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let report = self
                    .editor
                    .apply_image_mask(&image, &shapes, keep, invert)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "mask_paths": report.paths,
                    "kept": keep,
                    "shapes_removed": report.shapes_removed
                }))
            }
            "remove_image_mask" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let removed = self
                    .editor
                    .remove_image_mask(&image)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"removed": removed}))
            }
            "crop_image" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let shapes = string_list(arguments, "shapes")?;
                let report = self
                    .editor
                    .crop_image_to_shapes(&image, &shapes)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "crop": report.crop,
                    "width_mm": report.width_mm,
                    "height_mm": report.height_mm
                }))
            }
            "apply_image_crop_path" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let shapes = string_list(arguments, "shapes")?;
                let report = self
                    .editor
                    .apply_image_crop_path(&image, &shapes)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"paths": report.paths, "shapes_removed": report.shapes_removed}))
            }
            "remove_image_crop_path" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let removed = self
                    .editor
                    .remove_image_crop_path(&image)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"removed": removed}))
            }
            "flatten_image_crop" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let path = self
                    .editor
                    .flatten_image_crop(&image)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"path": path}))
            }
            "remove_image_crop" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let removed = self
                    .editor
                    .remove_image_crop(&image)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"removed": removed}))
            }
            "set_image_dot_mode" => {
                let image = string(arguments, "image").ok_or_else(|| missing("image"))?;
                let enabled = arguments
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| missing("enabled"))?;
                let spacing_mm = number(arguments, "spacing_mm").unwrap_or(0.5);
                let size_mm = number(arguments, "size_mm").unwrap_or(0.2);
                let changed = self
                    .editor
                    .set_image_dot_mode(&image, enabled, spacing_mm, size_mm)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "image": image,
                    "enabled": enabled,
                    "spacing_mm": spacing_mm,
                    "size_mm": size_mm,
                    "changed": changed
                }))
            }
            "move_selection_to_page_anchor" => {
                self.select_scope(arguments)?;
                let anchor_name = string(arguments, "anchor").ok_or_else(|| missing("anchor"))?;
                let margin_mm = number(arguments, "margin_mm").unwrap_or(0.0);
                let anchor = match anchor_name.as_str() {
                    "top_left" | "top-left" => crate::editor::alignment::PageAnchor::TopLeft,
                    "top_center" | "top-center" | "top" => {
                        crate::editor::alignment::PageAnchor::TopCenter
                    }
                    "top_right" | "top-right" => crate::editor::alignment::PageAnchor::TopRight,
                    "middle_left" | "middle-left" | "left" => {
                        crate::editor::alignment::PageAnchor::MiddleLeft
                    }
                    "middle_right" | "middle-right" | "right" => {
                        crate::editor::alignment::PageAnchor::MiddleRight
                    }
                    "bottom_left" | "bottom-left" => {
                        crate::editor::alignment::PageAnchor::BottomLeft
                    }
                    "bottom_center" | "bottom-center" | "bottom" => {
                        crate::editor::alignment::PageAnchor::BottomCenter
                    }
                    "bottom_right" | "bottom-right" => {
                        crate::editor::alignment::PageAnchor::BottomRight
                    }
                    _ => {
                        return Err(BeamError::InvalidInput(format!(
                            "unknown anchor: {anchor_name}"
                        )));
                    }
                };
                let moved = self.editor.move_selection_to_page_anchor(anchor, margin_mm);
                Ok(json!({"moved": moved, "anchor": anchor_name, "margin_mm": margin_mm}))
            }
            "move_selection_together" => {
                self.select_scope(arguments)?;
                let axis_name = string(arguments, "axis").ok_or_else(|| missing("axis"))?;
                let axis = match axis_name.as_str() {
                    "horizontal" | "h" => crate::editor::alignment::MoveAxis::Horizontal,
                    "vertical" | "v" => crate::editor::alignment::MoveAxis::Vertical,
                    _ => {
                        return Err(BeamError::InvalidInput(format!(
                            "unknown axis: {axis_name}"
                        )));
                    }
                };
                let distance_mm =
                    number(arguments, "distance_mm").ok_or_else(|| missing("distance_mm"))?;
                let moved = self.editor.move_selection_together(axis, distance_mm);
                Ok(json!({
                    "moved": moved,
                    "axis": axis_name,
                    "distance_mm": distance_mm
                }))
            }
            "set_start_point" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                let x = number(arguments, "x").ok_or_else(|| missing("x"))?;
                let y = number(arguments, "y").ok_or_else(|| missing("y"))?;
                let start = self
                    .editor
                    .set_start_point(&id, crate::geometry::Point2::new(x, y))
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"start": [start.x, start.y]}))
            }
            "reverse_path" => {
                self.select_scope(arguments)?;
                let count = self
                    .editor
                    .reverse_paths()
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"reversed": count}))
            }
            "reset_start_point" => {
                self.select_scope(arguments)?;
                let count = self
                    .editor
                    .reset_start_points()
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"reset": count}))
            }
            "cut_shapes" => {
                self.select_scope(arguments)?;
                let cutter = string(arguments, "cutter").ok_or_else(|| missing("cutter"))?;
                let report = self
                    .editor
                    .cut_shapes(Some(&cutter))
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "pieces": report.pieces,
                    "removed": report.removed,
                    "warnings": report.warnings,
                    "cutter_removed": true
                }))
            }
            "split_path" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                let x = number(arguments, "x").ok_or_else(|| missing("x"))?;
                let y = number(arguments, "y").ok_or_else(|| missing("y"))?;
                let pieces = self
                    .editor
                    .split_path_at(&id, crate::geometry::Point2::new(x, y))
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"pieces": pieces, "joined": false}))
            }
            "break_apart" => {
                self.select_scope(arguments)?;
                let report = self.editor.break_apart().map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "released": report.released,
                    "outlines": report.outlines
                }))
            }
            "convert_to_path" => {
                self.select_scope(arguments)?;
                let count = self.editor.convert_selection_to_paths();
                Ok(json!({"converted": count}))
            }
            "convert_to_bitmap" => {
                self.select_scope(arguments)?;
                let dpi = number(arguments, "dpi").unwrap_or(300.0);
                let id = self.editor.convert_selection_to_bitmap(dpi)?;
                Ok(json!({"image_id": id}))
            }
            "convert_to_cut" => {
                self.select_scope(arguments)?;
                let changed = self.editor.convert_selection_to_cut();
                Ok(json!({"operations_changed": changed}))
            }
            "repeat" => {
                let mode = match string(arguments, "mode").as_deref().unwrap_or("linear") {
                    "linear" => crate::editor::RepeatMode::Linear,
                    "circular" => crate::editor::RepeatMode::Circular,
                    other => {
                        return Err(BeamError::InvalidInput(format!(
                            "unknown repeat mode: {other}"
                        )));
                    }
                };
                self.select_scope(arguments)?;
                let copies = number(arguments, "copies").unwrap_or(3.0).max(1.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let copies = copies.min(100.0) as usize;
                let options = crate::editor::RepeatOptions {
                    mode,
                    copies,
                    dx: number(arguments, "dx").unwrap_or(10.0),
                    dy: number(arguments, "dy").unwrap_or(0.0),
                    radius: number(arguments, "radius").unwrap_or(20.0),
                    rotation_degrees: number(arguments, "rotation_degrees").unwrap_or(0.0),
                    rotate_copies: arguments
                        .get("rotate_copies")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                };
                let created = self
                    .editor
                    .repeat_selection(&options)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "created": created,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "nest" => {
                let spacing = number(arguments, "spacing").unwrap_or(1.0);
                let margin = number(arguments, "margin").unwrap_or(0.0);
                let rotation = arguments
                    .get("rotation")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let apply = arguments
                    .get("apply")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(ids) = arguments.get("ids").and_then(Value::as_array) {
                    self.select_ids(ids)?;
                } else {
                    self.editor.selection.clear();
                    for object in &self.editor.document.objects {
                        if object.bounds().is_some() {
                            self.editor.selection.add(object.id.clone());
                        }
                    }
                }
                let proposal = self
                    .editor
                    .nest_selection(spacing, margin, rotation)
                    .map_err(BeamError::InvalidInput)?;
                let placements: Vec<Value> = proposal
                    .placements
                    .iter()
                    .map(|placement| {
                        json!({
                            "id": placement.object_id,
                            "min": [placement.min.x, placement.min.y],
                            "width": placement.width,
                            "height": placement.height,
                            "rotated": placement.rotated
                        })
                    })
                    .collect();
                let moved = if apply {
                    self.editor.apply_nest(&proposal)
                } else {
                    0
                };
                Ok(json!({
                    "placements": placements,
                    "unplaced": proposal.unplaced,
                    "utilization": proposal.utilization(),
                    "moved": moved,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "begin_node_edit" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                self.editor
                    .begin_node_edit(&id)
                    .map_err(BeamError::InvalidInput)?;
                Ok(self.node_state())
            }
            "end_node_edit" => {
                self.editor.end_node_edit();
                Ok(json!({"editing": false}))
            }
            "list_nodes" => Ok(self.node_state()),
            "move_node" => {
                let index = index_argument(arguments, "index")?;
                let x = number(arguments, "x").ok_or_else(|| missing("x"))?;
                let y = number(arguments, "y").ok_or_else(|| missing("y"))?;
                self.editor.node_selection.clear();
                self.editor.node_selection.push(index);
                if !self.editor.set_selected_node_position(Point2::new(x, y)) {
                    return Err(BeamError::InvalidInput(format!("cannot move node {index}")));
                }
                Ok(self.node_state())
            }
            "insert_node" => {
                let segment = index_argument(arguments, "segment")?;
                let t = number(arguments, "t").unwrap_or(0.5);
                let index = self.editor.insert_node_at(segment, t).ok_or_else(|| {
                    BeamError::InvalidInput(format!("cannot insert into segment {segment}"))
                })?;
                Ok(json!({
                    "node": index,
                    "nodes": self.editor.node_points().len()
                }))
            }
            "delete_node" => {
                let index = index_argument(arguments, "index")?;
                self.editor.node_selection.clear();
                self.editor.node_selection.push(index);
                let removed = self.editor.delete_selected_nodes();
                Ok(json!({
                    "removed": removed,
                    "nodes": self.editor.node_points().len(),
                    "editing": self.editor.is_editing_nodes()
                }))
            }
            "convert_node" => {
                let index = index_argument(arguments, "index")?;
                let smooth = arguments
                    .get("smooth")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                self.editor.node_selection.clear();
                self.editor.node_selection.push(index);
                let converted = self.editor.convert_selected_nodes(smooth);
                Ok(json!({
                    "converted": converted,
                    "nodes": self.editor.node_points().len()
                }))
            }
            "simplify_path" => {
                let tolerance =
                    number(arguments, "tolerance").ok_or_else(|| missing("tolerance"))?;
                let nodes = self
                    .editor
                    .simplify_selected_path(tolerance)
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({"nodes": nodes}))
            }
            "align_handles" => {
                let index = index_argument(arguments, "index")?;
                self.editor.node_selection.clear();
                self.editor.node_selection.push(index);
                let aligned = self.editor.align_selected_node_handles();
                Ok(json!({"aligned": aligned}))
            }
            "fit_text_to_path" => {
                let text = string(arguments, "text").ok_or_else(|| missing("text"))?;
                let path = string(arguments, "path").ok_or_else(|| missing("path"))?;
                let font = self.font_of(&text);
                let data = crate::textfont::read(&font);
                let outlines = self
                    .editor
                    .fit_text_to_path_with_font(&text, &path, Some(&data))
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "outlines": outlines.len(),
                    "objects": self.editor.document.objects.len()
                }))
            }
            "text_to_outlines" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                let font = self.font_of(&id);
                let data = crate::textfont::read(&font);
                let outlines = self
                    .editor
                    .convert_text_to_outlines_with_font(&id, Some(&data))
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "outlines": outlines.len(),
                    "objects": self.editor.document.objects.len()
                }))
            }
            "outline_stroke" => {
                self.select_scope(arguments)?;
                let count = self
                    .editor
                    .outline_selection()
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "contours": count,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "trim" => {
                self.select_scope(arguments)?;
                let count = self
                    .editor
                    .trim_selection()
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "trimmed": count,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "delete_overlapping_segments" => {
                self.select_scope(arguments)?;
                let count = self
                    .editor
                    .delete_overlapping_segments()
                    .map_err(BeamError::InvalidInput)?;
                Ok(json!({
                    "changed": count,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "join_paths" => {
                self.select_scope(arguments)?;
                let id = self.editor.join_paths().map_err(BeamError::InvalidInput)?;
                Ok(json!({"id": id, "objects": self.editor.document.objects.len()}))
            }
            "close_paths" => {
                self.select_scope(arguments)?;
                let count = self.editor.close_paths().map_err(BeamError::InvalidInput)?;
                Ok(json!({"closed": count}))
            }
            "find_duplicates" => {
                let groups = self.editor.duplicate_groups();
                Ok(json!({"groups": groups, "count": groups.len()}))
            }
            "remove_duplicates" => {
                let removed = self.editor.remove_duplicates();
                Ok(json!({
                    "removed": removed,
                    "objects": self.editor.document.objects.len()
                }))
            }
            "find_intersections" => {
                let hits: Vec<Value> = self
                    .editor
                    .intersections()
                    .iter()
                    .map(|hit| {
                        json!({
                            "first": hit.first,
                            "second": hit.second,
                            "point": [hit.point.x, hit.point.y]
                        })
                    })
                    .collect();
                Ok(json!({"intersections": hits, "count": hits.len()}))
            }
            "export_svg" => {
                let path = self.required_path(arguments, "path")?;
                let area = self.export_area_argument(arguments)?;
                let options = crate::export::SvgOptions {
                    area,
                    allow_outside_page: arguments
                        .get("allow_outside_page")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    ..crate::export::SvgOptions::default()
                };
                let text = crate::export::export_svg_with_options(&self.editor.document, &options)?;
                std::fs::write(&path, text)?;
                Ok(json!({"path": path.display().to_string()}))
            }
            "export_dxf" => {
                let path = self.required_path(arguments, "path")?;
                let area = self.export_area_argument(arguments)?;
                let options = crate::export::DxfOptions {
                    area,
                    allow_outside_page: arguments
                        .get("allow_outside_page")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    ..crate::export::DxfOptions::default()
                };
                let text = crate::export::export_dxf_with_options(&self.editor.document, &options)?;
                std::fs::write(&path, text)?;
                Ok(json!({"path": path.display().to_string()}))
            }
            "export_gcode" => {
                let path = self.required_path(arguments, "path")?;
                let options = job_options_from_arguments(arguments);
                let report = crate::gcode::export_job(&self.editor.document, &path, &options)?;
                Ok(json!({
                    "path": path.display().to_string(),
                    "lines": report.lines,
                    "bytes": report.bytes,
                    "paths": report.paths,
                    "seconds": report.seconds,
                    "warnings": report.warnings
                }))
            }
            "export_print" => {
                let path = self.required_path(arguments, "path")?;
                let colour = match string(arguments, "colour").as_deref() {
                    Some("colour" | "color" | "keep" | "colours" | "colors") => {
                        crate::print::PrintColour::KeepColours
                    }
                    _ => crate::print::PrintColour::BlackOnly,
                };
                let paper = match arguments.get("paper") {
                    Some(Value::String(name)) => match name.to_ascii_lowercase().as_str() {
                        "letter" => crate::print::Paper::Letter,
                        "a3" => crate::print::Paper::A3,
                        "legal" => crate::print::Paper::Legal,
                        "a4" => crate::print::Paper::A4,
                        other => {
                            return Err(BeamError::InvalidInput(format!(
                                "unknown paper '{other}'; use a4, letter, a3, legal or a size"
                            )));
                        }
                    },
                    Some(value) if value.is_object() => crate::print::Paper::Custom {
                        width_mm: number(value, "width_mm").ok_or_else(|| missing("width_mm"))?,
                        height_mm: number(value, "height_mm")
                            .ok_or_else(|| missing("height_mm"))?,
                    },
                    Some(_) => {
                        return Err(BeamError::InvalidInput(
                            "paper must be a name or a width/height object".to_string(),
                        ));
                    }
                    None => crate::print::Paper::A4,
                };
                let scale = match arguments.get("scale") {
                    Some(Value::String(name)) if name == "fit" => crate::print::PrintScale::Fit,
                    Some(Value::Number(value)) => {
                        crate::print::PrintScale::Percent(value.as_f64().unwrap_or(100.0))
                    }
                    Some(_) => {
                        return Err(BeamError::InvalidInput(
                            "scale must be a percentage or 'fit'".to_string(),
                        ));
                    }
                    None => crate::print::PrintScale::Percent(100.0),
                };
                let margins = match arguments.get("margins") {
                    Some(Value::Array(values)) if values.len() == 4 => {
                        let mut margins = [0.0; 4];
                        for (slot, value) in margins.iter_mut().zip(values) {
                            *slot = value.as_f64().ok_or_else(|| missing("margins"))?;
                        }
                        margins
                    }
                    Some(Value::Number(value)) => {
                        let margin = value.as_f64().unwrap_or(0.0);
                        [margin; 4]
                    }
                    Some(_) => {
                        return Err(BeamError::InvalidInput(
                            "margins must be a number or four numbers".to_string(),
                        ));
                    }
                    None => [5.0; 4],
                };
                let dpi = arguments
                    .get("dpi")
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok())
                    .unwrap_or(300);
                let options = crate::print::PrintOptions {
                    colour,
                    area: self.print_area(arguments)?,
                    paper,
                    landscape: arguments
                        .get("landscape")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    scale,
                    margins_mm: margins,
                    dpi,
                    include_marks: arguments
                        .get("marks")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                };
                let raster = crate::print::render_print_raster(&self.editor.document, &options)?;
                crate::print::write_print_pdf(&raster, &options, &path)?;
                Ok(json!({
                    "path": path.display().to_string(),
                    "pages": 1,
                    "dpi": raster.dpi,
                    "width_px": raster.width_px,
                    "height_px": raster.height_px,
                    "scale": raster.scale,
                    "warnings": raster.warnings
                }))
            }
            "check_job" => {
                let report = if arguments.get("path").is_some() {
                    let path = self.required_path(arguments, "path")?;
                    if crate::import::format::detect_format(&path) == "unknown" {
                        return Err(BeamError::InvalidInput(format!(
                            "check_job reads a project or drawing file; '{}' is not one. \
                             Export the job and open it in the external preview instead.",
                            path.display()
                        )));
                    }
                    let outcome = crate::import::format::import_with_report(&path)?;
                    crate::preflight::check(&outcome.document)
                } else {
                    crate::preflight::check(&self.editor.document)
                };
                Ok(report.to_json())
            }
            "apply_batch" => {
                let steps = arguments
                    .get("steps")
                    .and_then(Value::as_array)
                    .ok_or_else(|| missing("steps"))?;
                self.apply_batch(steps)
            }
            "start_job" => {
                let tool = string(arguments, "tool").ok_or_else(|| missing("tool"))?;
                let job_arguments = arguments
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let path = self.required_path(&job_arguments, "path")?;
                let options = if tool == "export_gcode" {
                    job_options_from_arguments(&job_arguments)
                } else {
                    crate::gcode::JobOptions::default()
                };
                let id = self
                    .jobs
                    .start_export(&tool, &self.editor.document, &path, options)?;
                Ok(json!({
                    "job_id": id,
                    "tool": tool,
                    "path": path.display().to_string(),
                }))
            }
            "job_status" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                self.jobs
                    .status(&id)
                    .ok_or_else(|| BeamError::InvalidInput(format!("unknown job: {id}")))
            }
            "cancel_job" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                self.jobs
                    .cancel(&id)
                    .ok_or_else(|| BeamError::InvalidInput(format!("unknown job: {id}")))
            }
            "list_constraints" => Ok(json!({
                "constraints": self
                    .editor
                    .document
                    .constraints
                    .iter()
                    .map(|constraint| json!({
                        "id": constraint.id,
                        "kind": constraint.kind.key(),
                        "label": constraint.kind.label(),
                        "value": constraint.kind.value(),
                        "enabled": constraint.enabled,
                        "description": constraint.describe(),
                    }))
                    .collect::<Vec<_>>(),
            })),
            "add_constraint" => {
                let kind = parse_constraint(arguments)?;
                let constraint = crate::constraints::Constraint::new(kind);
                let id = constraint.id.clone();
                let mut candidate = self.editor.document.clone();
                candidate.constraints.push(constraint);
                candidate.validate().map_err(BeamError::InvalidInput)?;
                self.editor.record_action("Add constraint");
                self.editor.document = candidate;
                Ok(json!({
                    "id": id,
                    "constraints": self.editor.document.constraints.len(),
                }))
            }
            "remove_constraint" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                let mut candidate = self.editor.document.clone();
                let before = candidate.constraints.len();
                candidate
                    .constraints
                    .retain(|constraint| constraint.id != id);
                if candidate.constraints.len() == before {
                    return Err(BeamError::InvalidInput(format!("unknown constraint: {id}")));
                }
                self.editor.record_action("Remove constraint");
                self.editor.document = candidate;
                Ok(json!({"removed": id, "constraints": before - 1}))
            }
            "set_constraint_value" => {
                let id = string(arguments, "id").ok_or_else(|| missing("id"))?;
                let value = number(arguments, "value").ok_or_else(|| missing("value"))?;
                let mut candidate = self.editor.document.clone();
                let constraint = candidate
                    .constraints
                    .iter_mut()
                    .find(|constraint| constraint.id == id)
                    .ok_or_else(|| BeamError::InvalidInput(format!("unknown constraint: {id}")))?;
                if !constraint.kind.set_value(value) {
                    return Err(BeamError::InvalidInput(format!(
                        "'{id}' has no driving value"
                    )));
                }
                candidate.validate().map_err(BeamError::InvalidInput)?;
                self.editor.record_action("Set dimension");
                self.editor.document = candidate;
                Ok(json!({"id": id, "value": value}))
            }
            "solve_constraints" => {
                let requested = ids(arguments);
                // An id may name a constraint or an object; an object selects
                // every constraint attached to it. Unknown ids are refused
                // instead of silently solving nothing.
                let ids = match requested {
                    Some(list) => {
                        let mut constraint_ids: Vec<String> = Vec::new();
                        for id in &list {
                            if self
                                .editor
                                .document
                                .constraints
                                .iter()
                                .any(|constraint| &constraint.id == id)
                            {
                                constraint_ids.push(id.clone());
                            } else if self.editor.document.object(id).is_some() {
                                for constraint in &self.editor.document.constraints {
                                    if constraint.kind.object_ids().contains(&id.as_str())
                                        && !constraint_ids.contains(&constraint.id)
                                    {
                                        constraint_ids.push(constraint.id.clone());
                                    }
                                }
                            } else {
                                return Err(BeamError::InvalidInput(format!(
                                    "unknown constraint or object: {id}"
                                )));
                            }
                        }
                        Some(constraint_ids)
                    }
                    None => None,
                };
                let (solved, report) =
                    crate::constraints::solve(&self.editor.document, ids.as_deref())?;
                if report.constraints > 0 {
                    self.editor.record_action("Solve constraints");
                    self.editor.document = solved;
                    let selected = self.editor.selection.ids().to_vec();
                    for id in selected {
                        if self.editor.document.object(&id).is_none() {
                            self.editor.selection.remove(&id);
                        }
                    }
                }
                Ok(json!({
                    "constraints": report.constraints,
                    "iterations": report.iterations,
                    "residual": report.residual,
                    "moved_nodes": report.moved_nodes,
                }))
            }
            "list_commands" => {
                let query = string(arguments, "query")
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();
                let matches = |text: &str| query.is_empty() || text.to_lowercase().contains(&query);
                let mut commands: Vec<Value> = crate::commands::ALL
                    .iter()
                    .filter(|command| {
                        matches(command.label)
                            || matches(command.key)
                            || matches(command.category.label())
                            || matches(command.summary)
                    })
                    .map(crate::commands::PaletteCommand::to_json)
                    .collect();
                let tools: Vec<Value> = tool_definitions()
                    .into_iter()
                    .filter_map(|tool| {
                        let name = tool["name"].as_str()?.to_string();
                        let summary = tool["description"].as_str().unwrap_or_default().to_string();
                        (matches(&name) || matches(&summary))
                            .then(|| json!({"kind": "tool", "name": name, "summary": summary}))
                    })
                    .collect();
                commands.extend(tools);
                Ok(json!({"count": commands.len(), "commands": commands}))
            }
            "describe_command" => {
                let key = string(arguments, "id")
                    .or_else(|| string(arguments, "name"))
                    .ok_or_else(|| missing("id"))?;
                if let Some(command) = crate::commands::find(&key) {
                    return Ok(command.to_json());
                }
                let tool = tool_definitions()
                    .into_iter()
                    .find(|tool| tool["name"].as_str() == Some(key.as_str()));
                match tool {
                    Some(tool) => Ok(json!({
                        "kind": "tool",
                        "name": tool["name"],
                        "summary": tool["description"],
                        "input_schema": tool["inputSchema"],
                    })),
                    None => Err(BeamError::InvalidInput(format!(
                        "unknown command or tool: {key}"
                    ))),
                }
            }
            "inspect" => {
                let ids = ids(arguments);
                let mut report = crate::inspection::inspect(&self.editor.document, ids.as_deref());
                report["selection"] = json!(self.editor.selection.ids());
                report["active_tool"] = json!(self.editor.tool.label());
                Ok(report)
            }
            "measure" => {
                let ids = ids(arguments);
                let include_hidden = arguments
                    .get("include_hidden")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(crate::inspection::measure(
                    &self.editor.document,
                    ids.as_deref(),
                    include_hidden,
                ))
            }
            "estimate" => {
                let options = job_options_from_arguments(arguments);
                let report = crate::gcode::render_report(&self.editor.document, &options)?;
                Ok(json!({
                    "paths": report.paths,
                    "lines": report.lines,
                    "bytes": report.bytes,
                    "seconds": report.seconds,
                    "warnings": report.warnings
                }))
            }
            other => Err(BeamError::InvalidInput(format!("unknown tool: {other}"))),
        }
    }

    /// Select the objects named by `ids`, or every object when it is absent.
    /// Node editing state as JSON for the tools above.
    fn node_state(&self) -> Value {
        let points = self.editor.node_points();
        let handles = self.editor.node_handles();
        let nodes: Vec<Value> = points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                let (handle_in, handle_out) = handles.get(index).copied().unwrap_or((None, None));
                json!({
                    "index": index,
                    "point": [point.x, point.y],
                    "handle_in": handle_in.map(|handle| [handle.x, handle.y]),
                    "handle_out": handle_out.map(|handle| [handle.x, handle.y]),
                    "selected": self.editor.node_is_selected(index)
                })
            })
            .collect();
        json!({
            "editing": self.editor.is_editing_nodes(),
            "object": self.editor.node_object,
            "nodes": nodes
        })
    }

    fn select_scope(&mut self, arguments: &Value) -> Result<()> {
        if let Some(ids) = arguments.get("ids").and_then(Value::as_array) {
            return self.select_ids(ids);
        }
        self.editor.selection.clear();
        for object in &self.editor.document.objects {
            self.editor.selection.add(object.id.clone());
        }
        Ok(())
    }

    fn select_ids(&mut self, ids: &[Value]) -> Result<()> {
        let mut resolved = Vec::with_capacity(ids.len());
        for id in ids {
            let id = id
                .as_str()
                .ok_or_else(|| BeamError::InvalidInput("ids must be strings".to_string()))?;
            if self.editor.document.object(id).is_none() {
                return Err(BeamError::InvalidInput(format!("unknown object id: {id}")));
            }
            resolved.push(id.to_string());
        }
        self.editor.selection.clear();
        for id in resolved {
            self.editor.selection.add(id);
        }
        Ok(())
    }

    fn add_shape(&mut self, shape: Shape, transform: Transform2) -> Result<String> {
        let (layer_id, layer_color) = self
            .editor
            .document
            .layers
            .iter()
            .find(|layer| !layer.locked)
            .map(|layer| (layer.id.clone(), layer.color.clone()))
            .ok_or_else(|| BeamError::InvalidInput("no unlocked layer".to_string()))?;
        self.editor
            .record_action(&format!("Draw {}", shape.kind_name()));
        let operation = self
            .editor
            .document
            .layer(&layer_id)
            .and_then(|layer| layer.operation_id.clone())
            .filter(|id| {
                self.editor
                    .document
                    .operations
                    .iter()
                    .any(|entry| entry.id.as_str() == id.as_str())
            })
            .or_else(|| self.editor.operation_for_colour(&layer_color))
            .unwrap_or_else(|| self.editor.ensure_operation_for_colour(&layer_color));
        if let Some(layer) = self.editor.document.layer_mut(&layer_id) {
            layer.operation_id = Some(operation.clone());
        }
        let mut object = Object::new(layer_id, shape).with_transform(transform);
        object.color = Some(layer_color);
        object.operation_id = Some(operation);
        let id = object.id.clone();
        self.editor.document.add_object(object);
        Ok(id)
    }

    fn status(&self) -> Value {
        let document = &self.editor.document;
        json!({
            "name": document.name,
            "width_mm": document.width_mm,
            "height_mm": document.height_mm,
            "unit": document.unit.label(),
            "layers": document.layers.len(),
            "objects": document.objects.len(),
            "operations": document.operations.len(),
            "path": self.path.as_ref().map(|path| path.display().to_string()),
            "dirty": self.editor.history.can_undo()
                || (self.path.is_none()
                    && (!self.editor.document.objects.is_empty()
                        || !self.editor.document.operations.is_empty())),
            "read_only": self.policy.read_only(),
            "workspace": self.policy.workspace().map(|path| path.display().to_string()),
        })
    }

    /// Serve JSON-RPC over stdin/stdout until end of input.
    pub fn serve_stdio(&mut self) -> Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let response = match serde_json::from_str::<Value>(&line) {
                Ok(request) => self.handle(&request),
                Err(error) => json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {error}")}
                }),
            };
            writeln!(stdout, "{response}")?;
            stdout.flush()?;
        }
        Ok(())
    }
}

#[allow(clippy::too_many_lines)]
fn tool_definitions() -> Vec<Value> {
    vec![
        tool(
            "get_status",
            "Document summary: size, layers, objects, operations and dirty state.",
        ),
        tool_with(
            "new_project",
            "Create a new empty project.",
            json!({"type": "object", "properties": {
                "name": {"type": "string"},
                "width_mm": {"type": "number"},
                "height_mm": {"type": "number"}
            }}),
        ),
        tool_with(
            "open_project",
            "Open a .bwp project.",
            json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
        ),
        tool_with(
            "save_project",
            "Save the open project (optionally to a new path).",
            json!({"type": "object", "properties": {"path": {"type": "string"}}}),
        ),
        tool_with(
            "export_config_bundle",
            "Export preferences and libraries (profiles, art library, machines) as a versioned configuration bundle.",
            json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
        ),
        tool_with(
            "import_config_bundle",
            "Import a versioned configuration bundle. The bundle is fully validated before replacing preferences and libraries.",
            json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
        ),
        tool_with(
            "import_file",
            "Import an SVG or DXF file.",
            json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
        ),
        tool_with(
            "add_rectangle",
            "Add a rectangle in millimetres.",
            json!({"type": "object", "properties": {
                "x": {"type": "number"}, "y": {"type": "number"},
                "width": {"type": "number"}, "height": {"type": "number"},
                "corner_radius": {"type": "number"}
            }, "required": ["width", "height"]}),
        ),
        tool_with(
            "add_circle",
            "Add a circle in millimetres.",
            json!({"type": "object", "properties": {
                "x": {"type": "number"}, "y": {"type": "number"}, "radius": {"type": "number"}
            }, "required": ["radius"]}),
        ),
        tool_with(
            "add_text",
            "Add a text object at a point, optionally with content and size.",
            json!({"type": "object", "properties": {
                "x": {"type": "number"},
                "y": {"type": "number"},
                "content": {"type": "string"},
                "size": {"type": "number"}
            }}),
        ),
        tool_with(
            "add_line",
            "Add a line in millimetres.",
            json!({"type": "object", "properties": {
                "x1": {"type": "number"}, "y1": {"type": "number"},
                "x2": {"type": "number"}, "y2": {"type": "number"}
            }, "required": ["x1", "y1", "x2", "y2"]}),
        ),
        tool(
            "list_objects",
            "List objects with type, layer, operation and bounds.",
        ),
        tool(
            "list_layers",
            "List layers with visibility, lock and object counts.",
        ),
        tool(
            "list_parameters",
            "List document parameters with their values, plus the operation expressions that use them.",
        ),
        tool_with(
            "set_parameters",
            "Replace the document parameters; names, expressions and units are validated.",
            json!({"type": "object", "properties": {
                "parameters": {"type": "array", "items": {"type": "object", "properties": {
                    "name": {"type": "string"},
                    "expression": {"type": "string"},
                    "unit": {"type": "string"}
                }, "required": ["name", "expression"]}}
            }, "required": ["parameters"]}),
        ),
        tool_with(
            "set_operation_expressions",
            "Set the expressions that override numeric cut fields; an empty string clears a field.",
            json!({"type": "object", "properties": {
                "operation": {"type": "string"},
                "expressions": {"type": "object"}
            }, "required": ["operation", "expressions"]}),
        ),
        tool_with(
            "add_layer",
            "Add a layer.",
            json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        ),
        tool_with(
            "delete_objects",
            "Delete objects by id.",
            json!({"type": "object", "properties": {"ids": {"type": "array", "items": {"type": "string"}}}, "required": ["ids"]}),
        ),
        tool_with(
            "create_operation",
            "Create an operation and optionally set its parameters.",
            json!({"type": "object", "properties": {
                "name": {"type": "string"},
                "type": {"type": "string"},
                "speed": {"type": "number"},
                "power": {"type": "number"},
                "min_power": {"type": ["number", "null"]},
                "passes": {"type": "integer"},
                "line_interval_mm": {"type": "number"},
                "fill_angle_degrees": {"type": "number"},
                "fill_angle_increment_degrees": {"type": "number"},
                "fill_pass_count": {"type": "integer", "minimum": 1, "maximum": 100},
                "fill_margin_mm": {"type": "number"},
                "fill_offset_mm": {"type": "number"},
                "fill_alternate": {"type": "boolean"},
                "overcut": {"type": "number"},
                "overcut_unit": {"type": "string", "enum": ["mm", "percent"]},
                "cut_through_start_mm": {"type": "number"},
                "cut_through_end_mm": {"type": "number"},
                "perforation": {"type": "boolean"},
                "perforation_length_mm": {"type": "number"},
                "perforation_gap_mm": {"type": "number"},
                "flood_fill": {"type": "boolean"},
                "sub_layers": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": {"type": "string"},
                            "enabled": {"type": "boolean"},
                            "params": {"type": "object"}
                        }
                    }
                }
            }}),
        ),
        tool_with(
            "assign_operation_to_layer",
            "Assign an operation to every object of a layer (active layer by default).",
            json!({"type": "object", "properties": {
                "operation": {"type": "string"},
                "layer": {"type": "string"}
            }, "required": ["operation"]}),
        ),
        tool_with(
            "set_operation_dependency",
            "Make an operation run after another one (omit depends_on to clear).",
            json!({"type": "object", "properties": {
                "operation": {"type": "string"},
                "depends_on": {"type": "string"}
            }, "required": ["operation"]}),
        ),
        tool_with(
            "duplicate_operation",
            "Duplicate an operation, keeping its parameters.",
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        ),
        tool_with(
            "assign_operation",
            "Assign an operation to objects (all objects when ids are omitted).",
            json!({"type": "object", "properties": {
                "operation": {"type": "string"},
                "ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["operation"]}),
        ),
        tool_with(
            "boolean",
            "Combine exactly two closed shapes (union, difference, intersection, xor).",
            json!({"type": "object", "properties": {
                "operation": {"type": "string"},
                "ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["operation", "ids"]}),
        ),
        tool_with(
            "offset",
            "Offset closed shapes in millimetres; positive expands, negative contracts.",
            json!({"type": "object", "properties": {
                "distance": {"type": "number"},
                "ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["distance"]}),
        ),
        tool_with(
            "wobble_selection",
            "Apply a deterministic hand-drawn wobble to selected shapes. Same seed, wavelength and amplitude give the same result.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "amplitude": {"type": "number"},
                "wavelength": {"type": "number"},
                "seed": {"type": "integer"}
            }}),
        ),
        tool_with(
            "resize_selection",
            "Scale the selection (all objects when ids are omitted) to an exact size.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "width": {"type": "number"},
                "height": {"type": "number"},
                "preserve_proportions": {"type": "boolean"}
            }, "required": ["width", "height"]}),
        ),
        tool_with(
            "skew_selection",
            "Shear the selection (all objects when ids are omitted) around its centre.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "x_degrees": {"type": "number"},
                "y_degrees": {"type": "number"}
            }}),
        ),
        tool(
            "reset_transforms",
            "Bake the selected objects' transforms into their geometry.",
        ),
        tool_with(
            "bring_to_front",
            "Move the selected objects to the top of the drawing order.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "send_to_back",
            "Move the selected objects to the bottom of the drawing order.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "center_on_page",
            "Centre the selected objects on the work area.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "distribute_on_page",
            "Spread the selected objects evenly across the work area.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "axis": {"type": "string"}
            }}),
        ),
        tool_with(
            "copy_objects",
            "Copy the selected objects (all when ids are omitted) to the in-app clipboard.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "cut_objects",
            "Cut the selected objects to the in-app clipboard.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool(
            "paste_objects",
            "Paste the in-app clipboard, offset by 5 mm.",
        ),
        tool(
            "paste_in_place",
            "Paste the in-app clipboard at its stored coordinates.",
        ),
        tool_with(
            "dock_objects",
            "Pack the selected objects against one side of their combined box.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "side": {"type": "string", "enum": ["left", "right", "up", "down"]},
                "spacing": {"type": "number"},
                "preserve": {"type": "boolean"}
            }, "required": ["side"]}),
        ),
        tool(
            "select_smaller_than_selected",
            "Select the shapes with a smaller bounding-box area than the single selected shape.",
        ),
        tool(
            "select_open_shapes_with_fill",
            "Select open paths that still have a fill set.",
        ),
        tool(
            "invert_selection",
            "Select every object that is not selected.",
        ),
        tool_with(
            "lock_objects",
            "Lock the selected objects.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "unlock_objects",
            "Unlock the selected objects.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "duplicate_grid",
            "Duplicate the selection in a grid with spacing, margins and fill order.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "columns": {"type": "integer"},
                "rows": {"type": "integer"},
                "dx": {"type": "number"},
                "dy": {"type": "number"},
                "margin_x": {"type": "number"},
                "margin_y": {"type": "number"},
                "column_major": {"type": "boolean"}
            }}),
        ),
        tool_with(
            "shape_maker",
            "Close selected paths within the join tolerance and union them into new shapes.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "tolerance": {"type": "number"}
            }}),
        ),
        tool_with(
            "trace_image",
            "Trace image(s) into outlines or centrelines. Provide id, path, or paths for batch tracing with the same settings.",
            json!({"type": "object", "properties": {
                "id": {"type": "string"},
                "path": {"type": "string"},
                "paths": {"type": "array", "items": {"type": "string"}},
                "mode": {"type": "string", "enum": ["outline", "centerline"]},
                "threshold": {"type": "integer"},
                "threshold_low": {"type": "integer"},
                "threshold_high": {"type": "integer"},
                "invert": {"type": "boolean"},
                "transparency": {"type": "boolean"},
                "smooth": {"type": "boolean"},
                "tolerance": {"type": "number"},
                "corner_degrees": {"type": "number"},
                "min_area": {"type": "number"},
                "min_hole": {"type": "number"},
                "delete_source": {"type": "boolean"}
            }}),
        ),
        tool_with(
            "warp_selection",
            "Warp the selection into a quadrilateral given by four corners (BL, BR, TL, TR).",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "points": {"type": "array", "minItems": 4, "maxItems": 4, "items": {
                    "type": "object",
                    "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
                    "required": ["x", "y"]
                }}
            }, "required": ["points"]}),
        ),
        tool_with(
            "deform_selection",
            "Deform the selection through a 4x4 lattice given row by row.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "points": {"type": "array", "minItems": 16, "maxItems": 16, "items": {
                    "type": "object",
                    "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
                    "required": ["x", "y"]
                }}
            }, "required": ["points"]}),
        ),
        tool_with(
            "taper_warp",
            "Apply a taper warp with top and bottom widths.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "top_width": {"type": "number"},
                "bottom_width": {"type": "number"},
                "length": {"type": "number"},
                "orientation": {"type": "string", "enum": ["top", "bottom", "left", "right"]},
                "diameters": {"type": "boolean"},
                "wrap_fraction": {"type": "number"}
            }}),
        ),
        tool_with(
            "apply_image_mask",
            "Use closed shapes as a vector mask for one image.",
            json!({"type": "object", "properties": {
                "image": {"type": "string"},
                "shapes": {"type": "array", "items": {"type": "string"}},
                "keep_shapes": {"type": "boolean"},
                "invert": {"type": "boolean"}
            }, "required": ["image", "shapes"]}),
        ),
        tool_with(
            "remove_image_mask",
            "Clear an image's vector mask.",
            json!({"type": "object", "properties": {"image": {"type": "string"}}, "required": ["image"]}),
        ),
        tool_with(
            "crop_image",
            "Crop one image to the bounding box of closed shapes.",
            json!({"type": "object", "properties": {
                "image": {"type": "string"},
                "shapes": {"type": "array", "items": {"type": "string"}}
            }, "required": ["image", "shapes"]}),
        ),
        tool_with(
            "apply_image_crop_path",
            "Apply closed shapes as a non-rectangular crop path on one image.",
            json!({"type": "object", "properties": {
                "image": {"type": "string"},
                "shapes": {"type": "array", "items": {"type": "string"}}
            }, "required": ["image", "shapes"]}),
        ),
        tool_with(
            "remove_image_crop_path",
            "Clear an image's path crop (keeps rectangular crop).",
            json!({"type": "object", "properties": {"image": {"type": "string"}}, "required": ["image"]}),
        ),
        tool_with(
            "flatten_image_crop",
            "Flatten current crop (rectangular/path) into a new PNG and replace image source.",
            json!({"type": "object", "properties": {"image": {"type": "string"}}, "required": ["image"]}),
        ),
        tool_with(
            "remove_image_crop",
            "Clear an image's crop (rectangular and path).",
            json!({"type": "object", "properties": {"image": {"type": "string"}}, "required": ["image"]}),
        ),
        tool_with(
            "set_image_dot_mode",
            "Enable or disable dot mode for one image raster. Spacing defaults to 0.5 mm and dot size to 0.2 mm; dots burn only where the prepared image burns and grayscale levels set dot power.",
            json!({"type": "object", "properties": {
                "image": {"type": "string"},
                "enabled": {"type": "boolean"},
                "spacing_mm": {"type": "number"},
                "size_mm": {"type": "number"}
            }, "required": ["image", "enabled"]}),
        ),
        tool_with(
            "move_selection_to_page_anchor",
            "Move selected objects to one of the eight page anchors (corners/sides) with an optional margin in mm.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "anchor": {"type": "string", "enum": ["top_left","top_center","top_right","middle_left","middle_right","bottom_left","bottom_center","bottom_right"]},
                "margin_mm": {"type": "number"}
            }, "required": ["anchor"]}),
        ),
        tool_with(
            "move_selection_together",
            "Move the selection as a group horizontally or vertically by a signed distance in mm, keeping relative distances.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "axis": {"type": "string", "enum": ["horizontal","vertical","h","v"]},
                "distance_mm": {"type": "number"}
            }, "required": ["axis", "distance_mm"]}),
        ),
        tool_with(
            "mirror_across_line",
            "Mirror the selected shapes across a line given by two points.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "line": {"type": "array", "minItems": 2, "maxItems": 2, "items": {
                    "type": "object",
                    "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
                    "required": ["x", "y"]
                }}
            }, "required": ["line"]}),
        ),
        tool_with(
            "fillet_selection",
            "Fillet all corners of selected shapes with a radius in mm. Radius larger than a side is rejected.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "radius": {"type": "number"}
            }, "required": ["radius"]}),
        ),
        tool_with(
            "two_point_rotate_scale",
            "Rotate and optionally scale the selection around an explicit pivot.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "pivot": {"type": "object", "properties": {"x": {"type": "number"}, "y": {"type": "number"}}, "required": ["x", "y"]},
                "from": {"type": "object", "properties": {"x": {"type": "number"}, "y": {"type": "number"}}, "required": ["x", "y"]},
                "to": {"type": "object", "properties": {"x": {"type": "number"}, "y": {"type": "number"}}, "required": ["x", "y"]},
                "scale": {"type": "boolean"}
            }, "required": ["pivot", "from", "to"]}),
        ),
        tool_with(
            "set_start_point",
            "Set a path's start at the point closest to x and y.",
            json!({"type": "object", "properties": {
                "id": {"type": "string"},
                "x": {"type": "number"},
                "y": {"type": "number"}
            }, "required": ["id", "x", "y"]}),
        ),
        tool_with(
            "reverse_path",
            "Reverse the selected paths.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "reset_start_point",
            "Reset the selected paths to the canonical start.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "cut_shapes",
            "Cut the selected targets with one closed cutter, keeping the inside.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "cutter": {"type": "string"}
            }, "required": ["cutter"]}),
        ),
        tool_with(
            "split_path",
            "Split a path at the point closest to x and y.",
            json!({"type": "object", "properties": {
                "id": {"type": "string"},
                "x": {"type": "number"},
                "y": {"type": "number"},
                "join": {"type": "boolean"}
            }, "required": ["id", "x", "y"]}),
        ),
        tool_with(
            "break_apart",
            "Release holes and convert text to outlines.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "convert_to_path",
            "Convert selected rectangles and ellipses to paths.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "convert_to_bitmap",
            "Rasterize the selection into one bitmap image at the given DPI.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "dpi": {"type": "number"}
            }}),
        ),
        tool_with(
            "convert_to_cut",
            "Change selected objects' operations/layers to OutlineCutting (cut mode).",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "create_array",
            "Create a virtual array from the selected shapes or the ids given.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "kind": {"type": "string", "enum": ["grid", "circular"]},
                "columns": {"type": "integer"},
                "rows": {"type": "integer"},
                "spacing_x": {"type": "number"},
                "spacing_y": {"type": "number"},
                "spacing": {"type": "string", "enum": ["gap", "pitch"]},
                "column_major": {"type": "boolean"},
                "angle_degrees": {"type": "number"},
                "mirror_columns": {"type": "boolean"},
                "mirror_rows": {"type": "boolean"},
                "shift_fraction": {"type": "number"},
                "center_x": {"type": "number"},
                "center_y": {"type": "number"},
                "copies": {"type": "integer"},
                "start": {"type": "number"},
                "step": {"type": "number"},
                "rotate_copies": {"type": "boolean"}
            }}),
        ),
        tool_with(
            "edit_array",
            "Change the layout of an existing virtual array.",
            json!({"type": "object", "properties": {
                "array": {"type": "string"},
                "kind": {"type": "string", "enum": ["grid", "circular"]},
                "columns": {"type": "integer"},
                "rows": {"type": "integer"},
                "spacing_x": {"type": "number"},
                "spacing_y": {"type": "number"},
                "spacing": {"type": "string", "enum": ["gap", "pitch"]},
                "column_major": {"type": "boolean"},
                "angle_degrees": {"type": "number"},
                "mirror_columns": {"type": "boolean"},
                "mirror_rows": {"type": "boolean"},
                "shift_fraction": {"type": "number"},
                "center_x": {"type": "number"},
                "center_y": {"type": "number"},
                "copies": {"type": "integer"},
                "start": {"type": "number"},
                "step": {"type": "number"},
                "rotate_copies": {"type": "boolean"}
            }, "required": ["array"]}),
        ),
        tool_with(
            "add_to_array",
            "Add shapes to an array as extra base shapes.",
            json!({"type": "object", "properties": {
                "array": {"type": "string"},
                "ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["array", "ids"]}),
        ),
        tool_with(
            "remove_from_array",
            "Remove base shapes from an array, keeping them in the document.",
            json!({"type": "object", "properties": {
                "array": {"type": "string"},
                "ids": {"type": "array", "items": {"type": "string"}}
            }, "required": ["array", "ids"]}),
        ),
        tool_with(
            "duplicate_array",
            "Duplicate an array and its base shapes, offset by dx and dy.",
            json!({"type": "object", "properties": {
                "array": {"type": "string"},
                "dx": {"type": "number"},
                "dy": {"type": "number"}
            }, "required": ["array"]}),
        ),
        tool_with(
            "flatten_array",
            "Turn every copy of an array into an independent object.",
            json!({"type": "object", "properties": {
                "array": {"type": "string"}
            }, "required": ["array"]}),
        ),
        tool(
            "list_arrays",
            "List the virtual arrays and their cell counts.",
        ),
        tool_with(
            "repeat",
            "Duplicate the selection linearly or around a circle.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "mode": {"type": "string"},
                "copies": {"type": "integer"},
                "dx": {"type": "number"},
                "dy": {"type": "number"},
                "radius": {"type": "number"},
                "rotation_degrees": {"type": "number"},
                "rotate_copies": {"type": "boolean"}
            }}),
        ),
        tool_with(
            "nest",
            "Nest the selected parts (all objects when ids are omitted) into the work area.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "spacing": {"type": "number"},
                "margin": {"type": "number"},
                "rotation": {"type": "boolean"},
                "apply": {"type": "boolean"}
            }}),
        ),
        tool_with(
            "begin_node_edit",
            "Start editing the nodes of one path (converts primitives to paths).",
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        ),
        tool("end_node_edit", "Stop node editing."),
        tool(
            "list_nodes",
            "List the edited path's nodes with points, handles and selection.",
        ),
        tool_with(
            "move_node",
            "Move one node to an absolute position in millimetres.",
            json!({"type": "object", "properties": {
                "index": {"type": "integer"},
                "x": {"type": "number"},
                "y": {"type": "number"}
            }, "required": ["index", "x", "y"]}),
        ),
        tool_with(
            "insert_node",
            "Insert a node on a segment at parameter t (0..1).",
            json!({"type": "object", "properties": {
                "segment": {"type": "integer"},
                "t": {"type": "number"}
            }, "required": ["segment"]}),
        ),
        tool_with(
            "delete_node",
            "Delete one node of the edited path.",
            json!({"type": "object", "properties": {"index": {"type": "integer"}}, "required": ["index"]}),
        ),
        tool_with(
            "convert_node",
            "Convert one node to a smooth curve (default) or a corner.",
            json!({"type": "object", "properties": {
                "index": {"type": "integer"},
                "smooth": {"type": "boolean"}
            }, "required": ["index"]}),
        ),
        tool_with(
            "simplify_path",
            "Simplify the edited path within a tolerance in millimetres.",
            json!({"type": "object", "properties": {
                "tolerance": {"type": "number"}
            }, "required": ["tolerance"]}),
        ),
        tool_with(
            "align_handles",
            "Align one node's two handles into a straight line.",
            json!({"type": "object", "properties": {"index": {"type": "integer"}}, "required": ["index"]}),
        ),
        tool_with(
            "fit_text_to_path",
            "Lay a text's first line along another object's path as outlines.",
            json!({"type": "object", "properties": {
                "text": {"type": "string"},
                "path": {"type": "string"}
            }, "required": ["text", "path"]}),
        ),
        tool_with(
            "text_to_outlines",
            "Replace a text object with vector outlines from the bundled font.",
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        ),
        tool_with(
            "outline_stroke",
            "Replace strokes by their outline contours (all objects when ids are omitted).",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "trim",
            "Trim the selected shapes with the last selected closed shape as the trimmer.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "delete_overlapping_segments",
            "Remove segments shared exactly by two selected paths.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "join_paths",
            "Join open paths into one path (all objects when ids are omitted).",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "close_paths",
            "Close open paths (all objects when ids are omitted).",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool(
            "find_duplicates",
            "List groups of objects whose outlines are identical.",
        ),
        tool(
            "remove_duplicates",
            "Remove duplicate outlines, keeping the first copy.",
        ),
        tool(
            "find_intersections",
            "List outline intersections between the selected objects or the whole document.",
        ),
        tool_with(
            "export_svg",
            "Export the current document as SVG, optionally framed by an area and margin.",
            json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "area": {"type": "object", "properties": {
                    "x_mm": {"type": "number"},
                    "y_mm": {"type": "number"},
                    "width_mm": {"type": "number"},
                    "height_mm": {"type": "number"}
                }, "required": ["x_mm", "y_mm", "width_mm", "height_mm"]},
                "margin_mm": {"type": "number"},
                "allow_outside_page": {"type": "boolean"}
            }, "required": ["path"]}),
        ),
        tool_with(
            "export_dxf",
            "Export the current document as DXF, optionally framed by an area and margin.",
            json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "area": {"type": "object", "properties": {
                    "x_mm": {"type": "number"},
                    "y_mm": {"type": "number"},
                    "width_mm": {"type": "number"},
                    "height_mm": {"type": "number"}
                }, "required": ["x_mm", "y_mm", "width_mm", "height_mm"]},
                "margin_mm": {"type": "number"},
                "allow_outside_page": {"type": "boolean"}
            }, "required": ["path"]}),
        ),
        tool_with(
            "export_gcode",
            "Export a GRBL-compatible G-code job.",
            json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "travel_speed_mm_min": {"type": "number"},
                "assisted_ordering": {"type": "boolean"},
                "offset_to_origin": {"type": "boolean"},
                "origin": {"type": "string"},
                "remove_overlaps": {"type": "boolean"},
                "cuts_last": {"type": "boolean"}
            }, "required": ["path"]}),
        ),
        tool_with(
            "export_print",
            "Write a one-page print PDF with the chosen paper, scale and colour mode.",
            json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "colour": {"type": "string", "enum": ["black", "colour"]},
                "paper": {
                    "oneOf": [
                        {"type": "string", "enum": ["a4", "letter", "a3", "legal"]},
                        {"type": "object", "properties": {
                            "width_mm": {"type": "number"},
                            "height_mm": {"type": "number"}
                        }, "required": ["width_mm", "height_mm"]}
                    ]
                },
                "landscape": {"type": "boolean"},
                "scale": {"oneOf": [
                    {"type": "number"},
                    {"type": "string", "enum": ["fit"]}
                ]},
                "margins": {"oneOf": [
                    {"type": "number"},
                    {"type": "array", "minItems": 4, "maxItems": 4, "items": {"type": "number"}}
                ]},
                "dpi": {"type": "integer", "enum": [150, 300, 600]},
                "area": {"oneOf": [
                    {"type": "string", "enum": ["page", "drawing", "selection"]},
                    {"type": "object", "properties": {
                        "x": {"type": "number"},
                        "y": {"type": "number"},
                        "width": {"type": "number"},
                        "height": {"type": "number"}
                    }, "required": ["x", "y", "width", "height"]}
                ]},
                "ids": {"type": "array", "items": {"type": "string"}},
                "marks": {"type": "boolean"}
            }, "required": ["path"]}),
        ),
        tool_with(
            "start_job",
            "Render an export in the background and return a job id; poll it with job_status.",
            json!({"type": "object", "properties": {
                "tool": {"type": "string", "enum": ["export_gcode", "export_svg", "export_dxf"]},
                "arguments": {"type": "object"}
            }, "required": ["tool", "arguments"]}),
        ),
        tool_with(
            "job_status",
            "State, result or error of a background job.",
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        ),
        tool_with(
            "cancel_job",
            "Ask a running background job to stop; a finished job is left alone.",
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        ),
        tool_with(
            "list_commands",
            "List application commands and MCP tools with stable keys, categories and shortcuts.",
            json!({"type": "object", "properties": {
                "query": {"type": "string"}
            }}),
        ),
        tool_with(
            "describe_command",
            "Describe one application command or MCP tool by key or name.",
            json!({"type": "object", "properties": {
                "id": {"type": "string"}
            }, "required": ["id"]}),
        ),
        tool_with(
            "list_constraints",
            "List the geometric constraints with their driving values.",
            json!({"type": "object", "properties": {}}),
        ),
        tool_with(
            "add_constraint",
            "Add a geometric constraint between path nodes: coincident, horizontal, vertical, distance, angle, parallel, perpendicular or tangent.",
            json!({"type": "object", "properties": {
                "kind": {"type": "string"},
                "a": {"type": "object"},
                "b": {"type": "object"},
                "c": {"type": "object"},
                "value": {"type": "number"}
            }, "required": ["kind", "a", "b"]}),
        ),
        tool_with(
            "remove_constraint",
            "Remove a constraint by id.",
            json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        ),
        tool_with(
            "set_constraint_value",
            "Change the driving distance or angle of a constraint.",
            json!({"type": "object", "properties": {
                "id": {"type": "string"},
                "value": {"type": "number"}
            }, "required": ["id", "value"]}),
        ),
        tool_with(
            "solve_constraints",
            "Solve the enabled constraints, or those on the listed constraint or object ids, and update the path nodes.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "inspect",
            "Describe the project: layers, objects, operations, parameters, stock and selection. Read-only.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}}
            }}),
        ),
        tool_with(
            "measure",
            "Measure lengths, areas, bounds and job distances for the document or a subset. Read-only.",
            json!({"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "string"}},
                "include_hidden": {"type": "boolean"}
            }}),
        ),
        tool_with(
            "checkpoint",
            "Store a named snapshot of the current document; the session keeps the last 16.",
            json!({"type": "object", "properties": {"name": {"type": "string"}}}),
        ),
        tool_with(
            "restore_checkpoint",
            "Restore a checkpoint by index or name; the restore is one undo step.",
            json!({"type": "object", "properties": {
                "index": {"type": "integer", "minimum": 0},
                "name": {"type": "string"}
            }}),
        ),
        tool(
            "list_checkpoints",
            "List the checkpoints kept in this session.",
        ),
        tool("estimate", "Estimate job paths, lines, bytes and duration."),
        tool_with(
            "check_job",
            "Preflight the document (or a project file): errors and warnings with codes, before exporting.",
            json!({"type": "object", "properties": {"path": {"type": "string"}}}),
        ),
        tool_with(
            "apply_batch",
            "Apply several tools atomically: all-or-nothing, one undo step, the failing step is named.",
            json!({"type": "object", "properties": {
                "steps": {"type": "array", "items": {"type": "object", "properties": {
                    "tool": {"type": "string"},
                    "arguments": {"type": "object"}
                }, "required": ["tool"]}}
            }, "required": ["steps"]}),
        ),
    ]
}

fn tool(name: &str, description: &str) -> Value {
    tool_with(
        name,
        description,
        json!({"type": "object", "properties": {}}),
    )
}

#[allow(clippy::needless_pass_by_value)]
fn tool_with(name: &str, description: &str, schema: Value) -> Value {
    json!({"name": name, "description": description, "inputSchema": schema})
}

fn point_list(arguments: &Value, key: &str) -> Result<Vec<crate::geometry::Point2>> {
    let values = arguments
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| missing(key))?;
    values
        .iter()
        .map(|value| {
            let x = value
                .get("x")
                .and_then(Value::as_f64)
                .ok_or_else(|| missing("x"))?;
            let y = value
                .get("y")
                .and_then(Value::as_f64)
                .ok_or_else(|| missing("y"))?;
            Ok(crate::geometry::Point2::new(x, y))
        })
        .collect()
}

fn string_list(arguments: &Value, key: &str) -> Result<Vec<String>> {
    let values = arguments
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| missing(key))?;
    values
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| BeamError::InvalidInput(format!("{key} must be strings")))
        })
        .collect()
}

fn trace_options(arguments: &Value) -> crate::trace::TraceOptions {
    let mode = match string(arguments, "mode").as_deref().unwrap_or("outline") {
        "centerline" => crate::trace::TraceMode::Centerline,
        _ => crate::trace::TraceMode::Outline,
    };
    let low = arguments
        .get("threshold_low")
        .and_then(Value::as_u64)
        .or_else(|| arguments.get("threshold").and_then(Value::as_u64));
    let threshold = if let Some(value) = low {
        crate::trace::ThresholdSource::Custom {
            low: u8::try_from(value).unwrap_or(128),
            high: u8::try_from(
                arguments
                    .get("threshold_high")
                    .and_then(Value::as_u64)
                    .unwrap_or(255),
            )
            .unwrap_or(255),
            invert: arguments
                .get("invert")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    } else {
        crate::trace::ThresholdSource::ImageSettings
    };
    crate::trace::TraceOptions {
        mode,
        threshold,
        transparency: arguments
            .get("transparency")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        tolerance_mm: number(arguments, "tolerance").unwrap_or(0.2),
        corner_degrees: number(arguments, "corner_degrees").unwrap_or(40.0),
        min_area_mm2: number(arguments, "min_area").unwrap_or(0.0),
        min_hole_mm2: number(arguments, "min_hole").unwrap_or(0.0),
        smooth: arguments
            .get("smooth")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    }
}

fn array_layout(arguments: &Value) -> Result<crate::document::ArrayLayout> {
    let kind = string(arguments, "kind").unwrap_or_else(|| "grid".to_string());
    let layout = if kind == "circular" {
        crate::document::ArrayLayout::Circular {
            center_x: number(arguments, "center_x").unwrap_or(0.0),
            center_y: number(arguments, "center_y").unwrap_or(0.0),
            copies: usize::try_from(arguments.get("copies").and_then(Value::as_u64).unwrap_or(6))
                .unwrap_or(6),
            start_degrees: number(arguments, "start").unwrap_or(0.0),
            step_degrees: number(arguments, "step").unwrap_or(60.0),
            rotate_copies: arguments
                .get("rotate_copies")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        }
    } else if kind == "path" {
        crate::document::ArrayLayout::Path {
            path_id: string(arguments, "path_id").ok_or_else(|| missing("path_id"))?,
            copies: usize::try_from(arguments.get("copies").and_then(Value::as_u64).unwrap_or(4))
                .unwrap_or(4),
            start_offset_mm: number(arguments, "start_offset_mm").unwrap_or(0.0),
            spacing_mm: number(arguments, "spacing_mm").unwrap_or(0.0),
            rotate_to_tangent: arguments
                .get("rotate_to_tangent")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    } else {
        crate::document::ArrayLayout::Grid {
            columns: usize::try_from(
                arguments
                    .get("columns")
                    .and_then(Value::as_u64)
                    .unwrap_or(2),
            )
            .unwrap_or(2),
            rows: usize::try_from(arguments.get("rows").and_then(Value::as_u64).unwrap_or(2))
                .unwrap_or(2),
            spacing_x_mm: number(arguments, "spacing_x").unwrap_or(10.0),
            spacing_y_mm: number(arguments, "spacing_y").unwrap_or(10.0),
            spacing: match string(arguments, "spacing").as_deref() {
                Some("pitch") => crate::document::Spacing::Pitch,
                _ => crate::document::Spacing::Gap,
            },
            angle_degrees: number(arguments, "angle_degrees").unwrap_or(0.0),
            column_major: arguments
                .get("column_major")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            mirror_columns: arguments
                .get("mirror_columns")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            mirror_rows: arguments
                .get("mirror_rows")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            shift_fraction: number(arguments, "shift_fraction").unwrap_or(0.0),
        }
    };
    layout.validate().map_err(BeamError::InvalidInput)?;
    Ok(layout)
}

fn number(arguments: &Value, key: &str) -> Option<f64> {
    arguments.get(key).and_then(Value::as_f64)
}

fn positive(arguments: &Value, key: &str) -> Result<f64> {
    let value = number(arguments, key).ok_or_else(|| missing(key))?;
    if value <= 0.0 {
        return Err(BeamError::InvalidInput(format!("'{key}' must be positive")));
    }
    Ok(value)
}

/// Parse a node reference such as `{"object_id": "...", "node": 0}`.
fn node_ref(arguments: &Value, key: &str) -> Result<crate::constraints::NodeRef> {
    let value = arguments.get(key).ok_or_else(|| missing(key))?;
    let object_id = value
        .get("object_id")
        .or_else(|| value.get("object"))
        .and_then(Value::as_str)
        .ok_or_else(|| missing("object_id"))?;
    let node = value
        .get("node")
        .and_then(Value::as_u64)
        .ok_or_else(|| missing("node"))?;
    Ok(crate::constraints::NodeRef::new(
        object_id,
        usize::try_from(node)
            .map_err(|_| BeamError::InvalidInput("the node index is too large".to_string()))?,
    ))
}

/// Parse one constraint from a tool call.
fn job_options_from_arguments(arguments: &Value) -> crate::gcode::JobOptions {
    let mut options = crate::gcode::JobOptions::default();
    if let Some(v) = number(arguments, "travel_speed_mm_min") {
        if v.is_finite() && (1.0..=1_000_000.0).contains(&v) {
            options.travel_speed_mm_min = v;
        }
    }
    if let Some(v) = arguments.get("assisted_ordering").and_then(Value::as_bool) {
        options.assisted_ordering = v;
    }
    if let Some(v) = arguments.get("offset_to_origin").and_then(Value::as_bool) {
        options.offset_to_origin = v;
    }
    if let Some(v) = arguments.get("remove_overlaps").and_then(Value::as_bool) {
        options.remove_overlaps = v;
    }
    if let Some(origin) = string(arguments, "origin") {
        options.origin = match origin
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "bottom_left" | "bl" => crate::gcode::JobOrigin::BottomLeft,
            "bottom_centre" | "bottom_center" | "bc" => crate::gcode::JobOrigin::BottomCentre,
            "bottom_right" | "br" => crate::gcode::JobOrigin::BottomRight,
            "middle_left" | "ml" => crate::gcode::JobOrigin::MiddleLeft,
            "centre" | "center" | "c" => crate::gcode::JobOrigin::Centre,
            "middle_right" | "mr" => crate::gcode::JobOrigin::MiddleRight,
            "top_left" | "tl" => crate::gcode::JobOrigin::TopLeft,
            "top_centre" | "top_center" | "tc" => crate::gcode::JobOrigin::TopCentre,
            "top_right" | "tr" => crate::gcode::JobOrigin::TopRight,
            _ => options.origin,
        };
    }
    options
}

fn parse_constraint(arguments: &Value) -> Result<crate::constraints::ConstraintKind> {
    use crate::constraints::ConstraintKind;
    let kind = string(arguments, "kind").ok_or_else(|| missing("kind"))?;
    let value = number(arguments, "value");
    Ok(match kind.as_str() {
        "coincident" => ConstraintKind::Coincident {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
        },
        "horizontal" => ConstraintKind::Horizontal {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
        },
        "vertical" => ConstraintKind::Vertical {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
        },
        "distance" => ConstraintKind::Distance {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
            value_mm: value.ok_or_else(|| missing("value"))?,
        },
        "angle" => ConstraintKind::Angle {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
            c: node_ref(arguments, "c")?,
            degrees: value.ok_or_else(|| missing("value"))?,
        },
        "parallel" => ConstraintKind::Parallel {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
        },
        "perpendicular" => ConstraintKind::Perpendicular {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
        },
        "tangent" => ConstraintKind::Tangent {
            a: node_ref(arguments, "a")?,
            b: node_ref(arguments, "b")?,
        },
        other => {
            return Err(BeamError::InvalidInput(format!(
                "unknown constraint kind: {other}"
            )));
        }
    })
}

/// The `ids` array, when present and made of strings.
fn ids(arguments: &Value) -> Option<Vec<String>> {
    arguments
        .get("ids")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
}

fn string(arguments: &Value, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn missing(key: &str) -> BeamError {
    BeamError::InvalidInput(format!("missing argument: {key}"))
}

fn path_argument(arguments: &Value, key: &str) -> Option<PathBuf> {
    string(arguments, key)
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
}

fn index_argument(arguments: &Value, key: &str) -> Result<usize> {
    let value = arguments
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| missing(key))?;
    usize::try_from(value).map_err(|_| BeamError::InvalidInput(format!("{key} is too large")))
}

fn parse_boolean_op(value: &str) -> Result<crate::geometry::BooleanOp> {
    match value {
        "union" => Ok(crate::geometry::BooleanOp::Union),
        "difference" | "subtract" => Ok(crate::geometry::BooleanOp::Difference),
        "intersection" => Ok(crate::geometry::BooleanOp::Intersection),
        "xor" | "symmetric_difference" => Ok(crate::geometry::BooleanOp::Xor),
        other => Err(BeamError::InvalidInput(format!(
            "unknown boolean operation: {other}"
        ))),
    }
}

fn parse_operation_type(value: &str) -> Result<OperationType> {
    match value {
        "line" => Ok(OperationType::Line),
        "line_engraving" => Ok(OperationType::LineEngraving),
        "fill" => Ok(OperationType::Fill),
        "fill_with_outline" => Ok(OperationType::FillWithOutline),
        "fill_with_offset" => Ok(OperationType::FillWithOffset),
        "outline_cutting" => Ok(OperationType::OutlineCutting),
        "image_processing" => Ok(OperationType::ImageProcessing),
        "custom" => Ok(OperationType::Custom),
        other => Err(BeamError::InvalidInput(format!(
            "unknown operation type: {other}"
        ))),
    }
}

fn parse_overcut_unit(value: &str) -> Result<OvercutUnit> {
    match value {
        "mm" | "millimetres" | "millimeters" => Ok(OvercutUnit::Millimetres),
        "percent" | "percentage" | "%" => Ok(OvercutUnit::Percent),
        other => Err(BeamError::InvalidInput(format!(
            "unknown overcut unit: {other}"
        ))),
    }
}

#[allow(clippy::too_many_lines)]
fn apply_operation_params(
    params: &mut crate::operations::OperationParams,
    values: &serde_json::Map<String, Value>,
) -> Result<()> {
    if let Some(speed) = values.get("speed").and_then(Value::as_f64) {
        params.speed = speed;
    }
    if let Some(power) = values.get("power").and_then(Value::as_f64) {
        params.power = power;
    }
    if let Some(min_power) = values.get("min_power") {
        params.min_power = min_power.as_f64();
    }
    if let Some(passes) = values.get("passes").and_then(Value::as_f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            params.passes = passes.max(1.0) as u32;
        }
    }
    if let Some(interval) = values.get("line_interval_mm").and_then(Value::as_f64) {
        params.line_interval_mm = interval;
    }
    if let Some(angle) = values.get("fill_angle_degrees").and_then(Value::as_f64) {
        params.fill_angle_degrees = angle;
    }
    if let Some(v) = values
        .get("fill_angle_increment_degrees")
        .and_then(Value::as_f64)
    {
        params.fill_angle_increment_degrees = v;
    }
    if let Some(v) = values.get("fill_pass_count").and_then(Value::as_u64) {
        params.fill_pass_count = u32::try_from(v).unwrap_or(u32::MAX);
    }
    if let Some(margin) = values.get("fill_margin_mm").and_then(Value::as_f64) {
        params.fill_margin_mm = margin;
    }
    if let Some(offset) = values.get("fill_offset_mm").and_then(Value::as_f64) {
        params.fill_offset_mm = offset;
    }
    if let Some(alternate) = values.get("fill_alternate").and_then(Value::as_bool) {
        params.fill_alternate = alternate;
    }
    if let Some(overcut) = values.get("overcut").and_then(Value::as_f64) {
        params.overcut = overcut;
    }
    if let Some(unit) = values.get("overcut_unit").and_then(Value::as_str) {
        params.overcut_unit = parse_overcut_unit(unit)?;
    }
    if let Some(perforation) = values.get("perforation").and_then(Value::as_bool) {
        params.perforation = perforation;
    }
    if let Some(length) = values.get("perforation_length_mm").and_then(Value::as_f64) {
        params.perforation_length_mm = length;
    }
    if let Some(gap) = values.get("perforation_gap_mm").and_then(Value::as_f64) {
        params.perforation_gap_mm = gap;
    }
    if let Some(tabs) = values.get("tabs").and_then(Value::as_f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            params.tabs = tabs.round().clamp(0.0, 20.0) as u32;
        }
    }
    if let Some(width) = values.get("tab_width_mm").and_then(Value::as_f64) {
        params.tab_width_mm = width;
    }
    if let Some(spacing) = values.get("tab_spacing_mm").and_then(Value::as_f64) {
        params.tab_spacing_mm = spacing;
    }
    if let Some(lead_in) = values.get("lead_in_mm").and_then(Value::as_f64) {
        params.lead_in_mm = lead_in;
    }
    if let Some(lead_out) = values.get("lead_out_mm").and_then(Value::as_f64) {
        params.lead_out_mm = lead_out;
    }
    if let Some(curved) = values.get("curved_leads").and_then(Value::as_bool) {
        params.curved_leads = curved;
    }
    if let Some(v) = values.get("cut_through_start_mm").and_then(Value::as_f64) {
        params.cut_through_start_mm = v;
    }
    if let Some(v) = values.get("cut_through_end_mm").and_then(Value::as_f64) {
        params.cut_through_end_mm = v;
    }
    if let Some(v) = values.get("flood_fill").and_then(Value::as_bool) {
        params.flood_fill = v;
    }
    if let Some(air) = values.get("air_assist").and_then(Value::as_bool) {
        params.air_assist = air;
    }
    if let Some(constant) = values.get("constant_power").and_then(Value::as_bool) {
        params.constant_power = constant;
    }
    if let Some(cross_hatch) = values.get("cross_hatch").and_then(Value::as_bool) {
        params.cross_hatch = cross_hatch;
    }
    if let Some(overscan) = values.get("overscan_mm").and_then(Value::as_f64) {
        params.overscan_mm = overscan;
    }
    if let Some(ramp_length) = values.get("ramp_length_mm").and_then(Value::as_f64) {
        params.ramp_length_mm = ramp_length;
    }
    if let Some(kerf) = values.get("kerf_mm").and_then(Value::as_f64) {
        params.kerf_mm = kerf;
    }
    if let Some(color) = values.get("color").and_then(Value::as_str) {
        params.color = color.to_string();
    }
    Ok(())
}

#[allow(dead_code)]
fn _unused(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::needless_pass_by_value)]
    fn call(server: &mut McpServer, name: &str, arguments: Value) -> Value {
        server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        }))
    }

    #[test]
    fn initialize_and_list_tools() {
        let mut server = McpServer::new();
        let init = server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}));
        assert_eq!(init["result"]["serverInfo"]["name"], "beamburin");
        let list = server.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let tools = list["result"]["tools"].as_array().unwrap();
        assert!(tools.len() >= 15);
    }

    #[test]
    fn a_batch_applies_every_step_as_one_undo_entry() {
        let mut server = McpServer::new();
        let steps = json!([
            {"tool": "add_rectangle", "arguments": {"width": 10.0, "height": 5.0}},
            {"tool": "add_circle", "arguments": {"radius": 2.0, "x": 20.0}}
        ]);
        let result = server.apply_batch(steps.as_array().unwrap()).unwrap();
        assert_eq!(result["applied"], 2);
        assert_eq!(server.editor.document.objects.len(), 2);
        assert_eq!(server.editor.history.undo_len(), 1);
        assert_eq!(server.editor.history.undo_label(), Some("Agent batch"));
    }

    #[test]
    fn a_failed_batch_restores_the_document_and_history() {
        let mut server = McpServer::new();
        let steps = json!([
            {"tool": "add_rectangle", "arguments": {"width": 10.0, "height": 5.0}},
            {"tool": "add_circle", "arguments": {"radius": -1.0}},
            {"tool": "add_rectangle", "arguments": {"width": 1.0, "height": 1.0}}
        ]);
        let error = server.apply_batch(steps.as_array().unwrap()).unwrap_err();
        assert!(error.to_string().contains("step 1 (add_circle)"), "{error}");
        assert_eq!(server.editor.document.objects.len(), 0);
        assert_eq!(server.editor.history.undo_len(), 0);
    }

    #[test]
    fn a_batch_rejects_file_tools() {
        let mut server = McpServer::new();
        let steps = json!([{"tool": "save_project", "arguments": {"path": "/tmp/x.bwp"}}]);
        assert!(server.apply_batch(steps.as_array().unwrap()).is_err());
        let empty: Vec<serde_json::Value> = Vec::new();
        assert!(server.apply_batch(&empty).is_err());
    }

    #[test]
    fn check_job_reports_warnings_and_errors() {
        let mut server = McpServer::new();
        let report = call(&mut server, "check_job", json!({}));
        assert!(report["result"]["ok"].as_bool().unwrap());
        assert!(
            report["result"]["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|issue| issue["code"] == "empty-document")
        );

        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        call(
            &mut server,
            "add_text",
            json!({"x": 1.0, "y": 1.0, "content": "hi"}),
        );
        let report = call(&mut server, "check_job", json!({}));
        assert!(
            report["result"]["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|issue| issue["code"] == "text-not-outlined")
        );
    }

    #[test]
    fn a_read_only_session_refuses_changes() {
        let mut server = McpServer::new();
        server.set_policy(crate::policy::Policy::new(None, true).unwrap());
        let refused = call(
            &mut server,
            "add_rectangle",
            json!({"width": 5.0, "height": 5.0}),
        );
        assert!(refused.get("error").is_some());
        assert_eq!(server.editor.document.objects.len(), 0);
        let allowed = call(&mut server, "inspect", json!({}));
        assert!(allowed.get("error").is_none(), "{allowed}");
        let status = call(&mut server, "get_status", json!({}));
        assert_eq!(status["result"]["read_only"], true);
    }

    #[test]
    fn a_workspace_confines_project_paths() {
        let folder =
            std::env::temp_dir().join(format!("beamburin_mcp_workspace_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut server = McpServer::new();
        server.set_policy(crate::policy::Policy::new(Some(folder.clone()), false).unwrap());
        let saved = call(&mut server, "save_project", json!({"path": "part.bwp"}));
        assert!(saved.get("error").is_none(), "{saved}");
        assert!(folder.join("part.bwp").is_file());
        let outside = std::env::temp_dir().join("beamburin_mcp_outside.bwp");
        let _ = std::fs::remove_file(&outside);
        let refused = call(
            &mut server,
            "save_project",
            json!({"path": outside.to_string_lossy()}),
        );
        assert!(refused.get("error").is_some());
        assert!(!outside.is_file());
        let opened = call(&mut server, "open_project", json!({"path": "part.bwp"}));
        assert!(opened.get("error").is_none(), "{opened}");
        let status = call(&mut server, "get_status", json!({}));
        let expected = folder.canonicalize().unwrap();
        assert_eq!(
            status["result"]["workspace"],
            expected.to_string_lossy().as_ref()
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn an_import_clears_the_previous_project_path() {
        let folder =
            std::env::temp_dir().join(format!("beamburin_mcp_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("drawing.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20"><rect x="1" y="1" width="10" height="5"/></svg>"#,
        )
        .unwrap();
        let mut server = McpServer::new();
        server.set_policy(crate::policy::Policy::new(Some(folder.clone()), false).unwrap());
        let saved = call(&mut server, "save_project", json!({"path": "part.bwp"}));
        assert!(saved.get("error").is_none(), "{saved}");
        let imported = call(&mut server, "import_file", json!({"path": "drawing.svg"}));
        assert!(imported.get("error").is_none(), "{imported}");
        assert_eq!(imported["result"]["objects"], 1);
        assert!(imported["result"]["path"].is_null());
        let status = call(&mut server, "get_status", json!({}));
        assert!(status["result"]["path"].is_null(), "{status}");
        assert_eq!(status["result"]["dirty"], true);
        // Saving now needs an explicit path; it must not reuse part.bwp.
        let reused = call(&mut server, "save_project", json!({}));
        assert!(reused.get("error").is_some());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn check_job_refuses_a_job_file_and_outside_paths() {
        let folder =
            std::env::temp_dir().join(format!("beamburin_mcp_check_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("out.nc"), "G21\nG90\nM5\n").unwrap();
        let mut server = McpServer::new();
        server.set_policy(crate::policy::Policy::new(Some(folder.clone()), false).unwrap());
        let job = call(&mut server, "check_job", json!({"path": "out.nc"}));
        let message = job["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("not one"), "{message}");
        let outside = call(&mut server, "check_job", json!({"path": "/etc/hostname"}));
        assert!(outside.get("error").is_some());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn solve_constraints_accepts_an_object_id() {
        let mut server = McpServer::new();
        let line = call(
            &mut server,
            "add_line",
            json!({"x1": 0.0, "y1": 0.0, "x2": 10.0, "y2": 5.0}),
        );
        let id = line["result"]["id"].as_str().unwrap().to_string();
        let added = call(
            &mut server,
            "add_constraint",
            json!({
                "kind": "horizontal",
                "a": {"object_id": id, "node": 0},
                "b": {"object_id": id, "node": 1}
            }),
        );
        assert!(added.get("error").is_none(), "{added}");
        let solved = call(&mut server, "solve_constraints", json!({"ids": [id]}));
        assert!(solved.get("error").is_none(), "{solved}");
        assert_eq!(solved["result"]["constraints"], 1);
        assert!(solved["result"]["moved_nodes"].as_u64().unwrap() >= 1);
        let unknown = call(&mut server, "solve_constraints", json!({"ids": ["nope"]}));
        assert!(unknown.get("error").is_some());
    }

    #[test]
    fn checkpoints_restore_by_index_and_name() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let saved = call(&mut server, "checkpoint", json!({"name": "before circle"}));
        assert_eq!(saved["result"]["index"], 0);
        call(&mut server, "add_circle", json!({"radius": 2.0}));
        assert_eq!(server.editor.document.objects.len(), 2);

        let restored = call(
            &mut server,
            "restore_checkpoint",
            json!({"name": "before circle"}),
        );
        assert_eq!(restored["result"]["objects"], 1);
        assert_eq!(server.editor.document.objects.len(), 1);
        assert_eq!(
            server.editor.history.undo_label(),
            Some("Restore checkpoint 'before circle'")
        );
        let label = server.editor.undo();
        assert_eq!(label.as_deref(), Some("Restore checkpoint 'before circle'"));
        assert_eq!(server.editor.document.objects.len(), 2);

        let by_index = call(&mut server, "restore_checkpoint", json!({"index": 0}));
        assert_eq!(by_index["result"]["objects"], 1);
        let listed = call(&mut server, "list_checkpoints", json!({}));
        assert_eq!(listed["result"]["checkpoints"][0]["name"], "before circle");
    }

    #[test]
    fn unknown_checkpoints_are_rejected_and_the_ring_is_bounded() {
        let mut server = McpServer::new();
        let missing = call(&mut server, "restore_checkpoint", json!({"name": "nope"}));
        assert!(missing.get("error").is_some());
        let missing = call(&mut server, "restore_checkpoint", json!({"index": 3}));
        assert!(missing.get("error").is_some());
        let missing = call(&mut server, "restore_checkpoint", json!({}));
        assert!(missing.get("error").is_some());
        for index in 0..20 {
            call(
                &mut server,
                "checkpoint",
                json!({"name": format!("cp{index}")}),
            );
        }
        let listed = call(&mut server, "list_checkpoints", json!({}));
        let checkpoints = listed["result"]["checkpoints"].as_array().unwrap();
        assert_eq!(checkpoints.len(), crate::checkpoints::MAX_CHECKPOINTS);
        assert_eq!(checkpoints[0]["name"], "cp4");
        assert_eq!(checkpoints[0]["index"], 0);
    }

    #[test]
    fn inspect_describes_the_project_and_selection() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let id = server.editor.document.objects[0].id.clone();
        call(&mut server, "copy_objects", json!({"ids": [id.clone()]}));
        let report = call(&mut server, "inspect", json!({}));
        let report = &report["result"];
        assert_eq!(report["counts"]["objects"], 1);
        assert_eq!(report["objects"][0]["kind"], "Rectangle");
        assert_eq!(report["selection"][0], id);
        assert_eq!(report["layers"][0]["objects"], 1);
    }

    #[test]
    fn inspect_accepts_an_id_filter() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        call(&mut server, "add_circle", json!({"radius": 2.0}));
        let second = server.editor.document.objects[1].id.clone();
        let report = call(&mut server, "inspect", json!({"ids": [second]}));
        assert_eq!(report["result"]["objects"].as_array().unwrap().len(), 1);
        assert_eq!(report["result"]["counts"]["objects"], 2);
    }

    #[test]
    fn measure_reports_lengths_and_job_distances_without_changing_anything() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let before = server.editor.document.clone();
        let history = server.editor.history.undo_len();
        let report = call(&mut server, "measure", json!({}));
        let report = &report["result"];
        assert_eq!(report["objects"], 1);
        assert!((report["length_mm"].as_f64().unwrap() - 30.0).abs() < 1e-6);
        assert!((report["bounds_mm"]["width"].as_f64().unwrap() - 10.0).abs() < 1e-6);
        assert!(report["job"]["travel_mm"].as_f64().unwrap() >= 0.0);
        assert_eq!(server.editor.document, before);
        assert_eq!(server.editor.history.undo_len(), history);
    }

    #[test]
    fn move_selection_together_through_tools_keeps_spacing() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 10.0, "y": 10.0, "width": 10.0, "height": 5.0}),
        );
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 40.0, "y": 30.0, "width": 10.0, "height": 5.0}),
        );
        let ids: Vec<String> = server
            .editor
            .document
            .objects
            .iter()
            .map(|object| object.id.clone())
            .collect();
        let before: Vec<(f64, f64)> = server
            .editor
            .document
            .objects
            .iter()
            .map(|object| {
                let (min, _) = object.bounds().unwrap();
                (min.x, min.y)
            })
            .collect();
        let history = server.editor.history.undo_len();
        let gap = (before[1].0 - before[0].0, before[1].1 - before[0].1);

        let moved = call(
            &mut server,
            "move_selection_together",
            json!({"ids": ids.clone(), "axis": "h", "distance_mm": 7.5}),
        );
        assert!(moved["result"]["moved"].as_bool().unwrap());
        assert_eq!(moved["result"]["undo_label"], "Move selection together");
        assert_eq!(server.editor.history.undo_len(), history + 1);

        let after: Vec<(f64, f64)> = ids
            .iter()
            .map(|id| {
                let (min, _) = server.editor.document.object(id).unwrap().bounds().unwrap();
                (min.x, min.y)
            })
            .collect();
        for (previous, current) in before.iter().zip(&after) {
            assert!((current.0 - (previous.0 + 7.5)).abs() < 1e-9);
            assert!((current.1 - previous.1).abs() < 1e-9);
        }
        assert!((after[1].0 - after[0].0 - gap.0).abs() < 1e-9);
        assert!((after[1].1 - after[0].1 - gap.1).abs() < 1e-9);

        let bad = call(
            &mut server,
            "move_selection_together",
            json!({"ids": ids, "axis": "sideways", "distance_mm": 1.0}),
        );
        assert!(bad.get("error").is_some());
        assert_eq!(server.editor.history.undo_len(), history + 1);
    }

    #[test]
    fn parameters_and_expressions_work_through_tools() {
        let mut server = McpServer::new();
        let set = call(
            &mut server,
            "set_parameters",
            json!({"parameters": [
                {"name": "feed", "expression": "1200", "unit": "mm/min"},
                {"name": "twice", "expression": "feed * 2"}
            ]}),
        );
        assert_eq!(set["result"]["parameters"], 2);
        let listed = call(&mut server, "list_parameters", json!({}));
        let listed = &listed["result"];
        assert_eq!(listed["parameters"][0]["value"], 1200.0);
        assert_eq!(listed["parameters"][1]["value"], 2400.0);
        assert_eq!(listed["parameters"][0]["unit"], "mm/min");

        let operation = call(
            &mut server,
            "create_operation",
            json!({"name": "Fast cut", "type": "outline_cutting"}),
        );
        let id = operation["result"]["id"].as_str().unwrap().to_string();
        let set = call(
            &mut server,
            "set_operation_expressions",
            json!({"operation": id, "expressions": {"speed": "twice"}}),
        );
        assert!(set.get("error").is_none(), "{set}");
        let listed = call(&mut server, "list_parameters", json!({}));
        let expression = &listed["result"]["operations"][0]["expressions"][0];
        assert_eq!(expression["field"], "speed");
        assert_eq!(expression["value"], 2400.0);
    }

    #[test]
    fn invalid_parameters_leave_the_document_untouched() {
        let mut server = McpServer::new();
        let before = server.editor.document.clone();
        let rejected = call(
            &mut server,
            "set_parameters",
            json!({"parameters": [
                {"name": "a", "expression": "b"},
                {"name": "b", "expression": "a"}
            ]}),
        );
        assert!(rejected.get("error").is_some());
        assert_eq!(server.editor.document, before);
        assert_eq!(server.editor.history.undo_len(), 0);

        let unknown = call(
            &mut server,
            "set_operation_expressions",
            json!({"operation": "missing", "expressions": {"speed": "1"}}),
        );
        assert!(unknown.get("error").is_some());
        let id = call(
            &mut server,
            "create_operation",
            json!({"name": "Cut", "type": "outline_cutting"}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let bad_field = call(
            &mut server,
            "set_operation_expressions",
            json!({"operation": id, "expressions": {"unknown": "1"}}),
        );
        assert!(bad_field.get("error").is_some());
        let bad_expression = call(
            &mut server,
            "set_operation_expressions",
            json!({"operation": id, "expressions": {"speed": "missing + 1"}}),
        );
        assert!(bad_expression.get("error").is_some());
    }

    fn wait_for_job(server: &mut McpServer, id: &str) -> serde_json::Value {
        for _ in 0..400 {
            let status = call(server, "job_status", json!({"id": id}));
            let state = status["result"]["state"].as_str().unwrap_or("running");
            if state != "running" {
                return status;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("job {id} never finished");
    }

    #[test]
    fn a_background_export_reports_its_result() {
        let path =
            std::env::temp_dir().join(format!("beamburin_mcp_job_{}.nc", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let started = call(
            &mut server,
            "start_job",
            json!({
                "tool": "export_gcode",
                "arguments": {"path": path.to_string_lossy()}
            }),
        );
        assert!(started.get("error").is_none(), "{started}");
        let id = started["result"]["job_id"].as_str().unwrap().to_string();
        let status = wait_for_job(&mut server, &id);
        assert_eq!(status["result"]["state"], "done");
        assert!(status["result"]["result"]["lines"].as_u64().unwrap() > 0);
        assert!(path.is_file());
        // The document was not touched by the export.
        assert_eq!(server.editor.document.objects.len(), 1);
        assert_eq!(status["result"]["changed_ids"].as_array().unwrap().len(), 0);
        let missing = call(&mut server, "job_status", json!({"id": "job-999"}));
        assert!(missing.get("error").is_some());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unsupported_or_unknown_jobs_are_refused() {
        let mut server = McpServer::new();
        let refused = call(
            &mut server,
            "start_job",
            json!({"tool": "export_pdf", "arguments": {"path": "/tmp/x.pdf"}}),
        );
        assert!(refused.get("error").is_some());
        let missing = call(&mut server, "cancel_job", json!({"id": "job-1"}));
        assert!(missing.get("error").is_some());
        let no_path = call(
            &mut server,
            "start_job",
            json!({"tool": "export_svg", "arguments": {}}),
        );
        assert!(no_path.get("error").is_some());
    }

    #[test]
    fn export_print_writes_a_pdf_and_is_refused_read_only() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let path =
            std::env::temp_dir().join(format!("beamburin_mcp_print_{}.pdf", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let printed = call(
            &mut server,
            "export_print",
            json!({
                "path": path.to_string_lossy(),
                "area": "drawing",
                "margins": 0.0,
                "dpi": 300
            }),
        );
        assert!(printed.get("error").is_none(), "{printed}");
        assert!(path.is_file());
        assert_eq!(printed["result"]["pages"], 1);
        assert_eq!(printed["result"]["dpi"], 300);
        assert_eq!(server.editor.document.objects.len(), 1);
        let _ = std::fs::remove_file(&path);

        server.set_policy(crate::policy::Policy::new(None, true).unwrap());
        let refused = call(
            &mut server,
            "export_print",
            json!({"path": path.to_string_lossy()}),
        );
        assert!(refused.get("error").is_some(), "{refused}");
        assert!(!path.exists());
    }

    #[test]
    fn export_svg_honours_an_extended_area_and_margin() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let path =
            std::env::temp_dir().join(format!("beamburin_mcp_area_{}.svg", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let exported = call(
            &mut server,
            "export_svg",
            json!({
                "path": path.to_string_lossy(),
                "area": {"x_mm": -5.0, "y_mm": -5.0, "width_mm": 20.0, "height_mm": 15.0},
                "margin_mm": 2.0,
                "allow_outside_page": true
            }),
        );
        assert!(exported.get("error").is_none(), "{exported}");
        let svg = std::fs::read_to_string(&path).unwrap();
        assert!(svg.contains("width=\"24mm\" height=\"19mm\""), "{svg}");
        assert!(svg.contains("viewBox=\"0 0 24 19\""), "{svg}");
        let _ = std::fs::remove_file(&path);

        let missing_area = call(
            &mut server,
            "export_svg",
            json!({"path": path.to_string_lossy(), "margin_mm": 2.0}),
        );
        assert!(missing_area.get("error").is_some(), "{missing_area}");
    }

    #[test]
    fn every_result_carries_the_shared_envelope() {
        let mut server = McpServer::new();
        let added = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let result = &added["result"];
        assert_eq!(result["ok"], true);
        assert!(result["disabled_reason"].is_null());
        let changed = result["changed_ids"].as_array().unwrap();
        assert_eq!(changed.len(), 1);
        assert_eq!(
            changed[0].as_str().unwrap(),
            server.editor.document.objects[0].id
        );
        assert_eq!(result["undo_label"], "Draw Rectangle");
        assert!(result["warnings"].is_array());

        let status = call(&mut server, "get_status", json!({}));
        assert_eq!(status["result"]["changed_ids"].as_array().unwrap().len(), 0);
        assert!(status["result"]["undo_label"].is_null());

        let failed = call(&mut server, "add_circle", json!({"radius": -1.0}));
        assert_eq!(failed["error"]["data"]["ok"], false);
        assert!(
            failed["error"]["data"]["disabled_reason"]
                .as_str()
                .unwrap()
                .contains("must be positive")
        );

        // A preflight verdict keeps its own `ok`, even though the call worked.
        let report = call(&mut server, "check_job", json!({}));
        assert_eq!(report["result"]["ok"], true);
        assert!(report["result"]["warnings"].is_array());
    }

    #[test]
    fn a_failed_preflight_keeps_the_verdict_and_the_envelope() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        server
            .editor
            .document
            .operations
            .push(crate::operations::Operation {
                id: "gone".to_string(),
                name: "Gone".to_string(),
                op_type: crate::operations::OperationType::OutlineCutting,
                params: crate::operations::OperationParams::default(),
                enabled: true,
                depends_on: Vec::new(),
                sub_layers: Vec::new(),
            });
        server.editor.document.objects[0].operation_id = Some("gone".to_string());
        server.editor.document.operations.clear();
        let report = call(&mut server, "check_job", json!({}));
        assert_eq!(report["result"]["ok"], false);
        assert_eq!(report["result"]["changed_ids"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn constraints_can_be_added_and_solved_through_tools() {
        let mut server = McpServer::new();
        let added = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let object = added["result"]["changed_ids"][0]
            .as_str()
            .unwrap()
            .to_string();
        let constraint = call(
            &mut server,
            "add_constraint",
            json!({
                "kind": "distance",
                "a": {"object_id": object, "node": 0},
                "b": {"object_id": object, "node": 1},
                "value": 20.0
            }),
        );
        assert!(constraint.get("error").is_none(), "{constraint}");
        let id = constraint["result"]["id"].as_str().unwrap().to_string();
        let listed = call(&mut server, "list_constraints", json!({}));
        assert_eq!(listed["result"]["constraints"][0]["kind"], "distance");

        let solved = call(&mut server, "solve_constraints", json!({}));
        assert!(solved.get("error").is_none(), "{solved}");
        assert_eq!(solved["result"]["constraints"], 1);
        assert_eq!(solved["result"]["undo_label"], "Solve constraints");
        let points: Vec<crate::geometry::Point2> = server
            .editor
            .document
            .object(&object)
            .unwrap()
            .world_path()
            .nodes()
            .into_iter()
            .map(|node| node.point)
            .collect();
        let distance = points[0].distance(points[1]);
        assert!((distance - 20.0).abs() < 1e-5, "{distance}");

        let changed = call(
            &mut server,
            "set_constraint_value",
            json!({"id": id, "value": 35.0}),
        );
        assert!(changed.get("error").is_none(), "{changed}");
        call(&mut server, "solve_constraints", json!({}));
        let points: Vec<crate::geometry::Point2> = server
            .editor
            .document
            .object(&object)
            .unwrap()
            .world_path()
            .nodes()
            .into_iter()
            .map(|node| node.point)
            .collect();
        assert!((points[0].distance(points[1]) - 35.0).abs() < 1e-5);

        let removed = call(&mut server, "remove_constraint", json!({"id": id}));
        assert!(removed.get("error").is_none(), "{removed}");
        assert_eq!(server.editor.document.constraints.len(), 0);
        let missing = call(&mut server, "remove_constraint", json!({"id": "nope"}));
        assert!(missing.get("error").is_some());
    }

    #[test]
    fn bad_constraints_are_refused() {
        let mut server = McpServer::new();
        let added = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let object = added["result"]["changed_ids"][0]
            .as_str()
            .unwrap()
            .to_string();
        let unknown = call(
            &mut server,
            "add_constraint",
            json!({"kind": "magic", "a": {"object_id": object}, "b": {"object_id": object}}),
        );
        assert!(unknown.get("error").is_some());
        let bad_node = call(
            &mut server,
            "add_constraint",
            json!({
                "kind": "coincident",
                "a": {"object_id": object, "node": 99},
                "b": {"object_id": object, "node": 0}
            }),
        );
        assert!(bad_node.get("error").is_some());
        assert_eq!(server.editor.document.constraints.len(), 0);
        let no_value = call(
            &mut server,
            "add_constraint",
            json!({
                "kind": "distance",
                "a": {"object_id": object, "node": 0},
                "b": {"object_id": object, "node": 1}
            }),
        );
        assert!(no_value.get("error").is_some());
    }

    #[test]
    fn the_command_catalog_is_searchable() {
        let mut server = McpServer::new();
        let all = call(&mut server, "list_commands", json!({}));
        let entries = all["result"]["commands"].as_array().unwrap();
        assert!(entries.iter().any(|entry| entry["id"] == "file.save"));
        assert!(
            entries
                .iter()
                .any(|entry| entry["kind"] == "tool" && entry["name"] == "add_rectangle")
        );
        let filtered = call(&mut server, "list_commands", json!({"query": "save"}));
        let filtered = filtered["result"]["commands"].as_array().unwrap();
        assert!(filtered.iter().any(|entry| entry["id"] == "file.save-as"));
        assert!(!filtered.iter().any(|entry| entry["id"] == "view.zoom-in"));

        let described = call(&mut server, "describe_command", json!({"id": "edit.undo"}));
        assert_eq!(described["result"]["kind"], "command");
        assert_eq!(described["result"]["shortcut"], "Ctrl+Z");
        let described = call(
            &mut server,
            "describe_command",
            json!({"id": "add_rectangle"}),
        );
        assert_eq!(described["result"]["kind"], "tool");
        assert!(described["result"]["input_schema"].is_object());
        let missing = call(&mut server, "describe_command", json!({"id": "nope"}));
        assert!(missing.get("error").is_some());
    }

    #[test]
    fn resources_and_prompts_are_served() {
        let mut server = McpServer::new();
        let init = server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}));
        assert!(init["result"]["capabilities"]["resources"].is_object());
        assert!(init["result"]["capabilities"]["prompts"].is_object());

        let listed = server.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "resources/list"}));
        assert_eq!(listed["result"]["resources"].as_array().unwrap().len(), 4);
        let read = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "resources/read",
            "params": {"uri": "beamburin://document/summary"}
        }));
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("\"project\""));
        let missing = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "resources/read",
            "params": {"uri": "beamburin://nope"}
        }));
        assert!(missing.get("error").is_some());

        let listed = server.handle(&json!({"jsonrpc": "2.0", "id": 5, "method": "prompts/list"}));
        assert_eq!(listed["result"]["prompts"].as_array().unwrap().len(), 4);
        let got = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "prompts/get",
            "params": {"name": "prepare_job", "arguments": {"material": "3 mm plywood"}}
        }));
        assert!(
            got["result"]["messages"][0]["content"]["text"]
                .as_str()
                .unwrap()
                .contains("3 mm plywood")
        );
        let missing = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "prompts/get",
            "params": {"name": "nope"}
        }));
        assert!(missing.get("error").is_some());
    }

    #[test]
    fn new_project_and_status() {
        let mut server = McpServer::new();
        let response = call(
            &mut server,
            "new_project",
            json!({"name": "MCP", "width_mm": 120.0, "height_mm": 80.0}),
        );
        assert_eq!(response["result"]["width_mm"], 120.0);
        assert_eq!(response["result"]["layers"], 1);
    }

    #[test]
    fn draw_list_and_delete() {
        let mut server = McpServer::new();
        let created = call(
            &mut server,
            "add_rectangle",
            json!({"x": 5.0, "y": 5.0, "width": 20.0, "height": 10.0}),
        );
        let id = created["result"]["id"].as_str().unwrap().to_string();
        let list = call(&mut server, "list_objects", json!({}));
        assert_eq!(list["result"]["objects"].as_array().unwrap().len(), 1);
        assert_eq!(list["result"]["objects"][0]["type"], "Rectangle");
        let deleted = call(&mut server, "delete_objects", json!({"ids": [id]}));
        assert_eq!(deleted["result"]["removed"], 1);
        assert_eq!(deleted["result"]["undo_label"], "Delete objects");
        assert_eq!(server.editor.history.undo_label(), Some("Delete objects"));
        server.editor.undo();
        assert_eq!(server.editor.document.objects.len(), 1);
    }

    #[test]
    fn boolean_and_offset_tools() {
        let mut server = McpServer::new();
        let first = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let second = call(
            &mut server,
            "add_rectangle",
            json!({"x": 5.0, "y": 5.0, "width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let union = call(
            &mut server,
            "boolean",
            json!({"operation": "union", "ids": [first, second]}),
        );
        assert_eq!(union["result"]["contours"], 1);
        assert_eq!(union["result"]["objects"], 1);
        let id = server.editor.document.objects[0].id.clone();
        let offset = call(&mut server, "offset", json!({"distance": 1.0, "ids": [id]}));
        assert_eq!(offset["result"]["offset"], 1);
        assert_eq!(server.editor.document.objects.len(), 1);
    }

    #[test]
    fn text_outline_tool() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_text",
            json!({"x": 10.0, "y": 20.0, "content": "AB", "size": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let outlines = call(&mut server, "text_to_outlines", json!({"id": id}));
        assert!(outlines["result"]["outlines"].as_u64().unwrap() >= 2);
        assert!(server.editor.document.object(&id).is_none());
        let missing = call(&mut server, "text_to_outlines", json!({"id": "missing"}));
        assert!(missing.get("error").is_some());
    }

    #[test]
    fn fit_text_to_path_tool() {
        let mut server = McpServer::new();
        let text = call(
            &mut server,
            "add_text",
            json!({"x": 0.0, "y": 0.0, "content": "AB", "size": 8.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let path = call(
            &mut server,
            "add_line",
            json!({"x1": 0.0, "y1": 0.0, "x2": 40.0, "y2": 0.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let fitted = call(
            &mut server,
            "fit_text_to_path",
            json!({"text": text, "path": path}),
        );
        assert!(fitted["result"]["outlines"].as_u64().unwrap() >= 2);
        assert!(server.editor.document.object(&text).is_none());
        assert!(server.editor.document.object(&path).is_some());
        assert!(
            call(
                &mut server,
                "fit_text_to_path",
                json!({"text": "x", "path": path})
            )
            .get("error")
            .is_some()
        );
    }

    #[test]
    fn operation_dependency_tool() {
        let mut server = McpServer::new();
        let first = call(
            &mut server,
            "create_operation",
            json!({"name": "First", "type": "line", "speed": 500.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let second = call(
            &mut server,
            "create_operation",
            json!({"name": "Second", "type": "fill", "speed": 900.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let set = call(
            &mut server,
            "set_operation_dependency",
            json!({"operation": second, "depends_on": first}),
        );
        assert!(set.get("error").is_none());
        assert_eq!(
            server.editor.document.operations[1].depends_on,
            vec![first.clone()]
        );
        let clear = call(
            &mut server,
            "set_operation_dependency",
            json!({"operation": second}),
        );
        assert!(clear.get("error").is_none());
        assert_eq!(server.editor.document.operations[1].depends_on.len(), 0);
        let bad = call(
            &mut server,
            "set_operation_dependency",
            json!({"operation": second, "depends_on": "missing"}),
        );
        assert!(bad.get("error").is_some());
    }

    #[test]
    fn overcut_is_set_through_create_operation() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "create_operation",
            json!({
                "name": "Cut",
                "type": "outline_cutting",
                "overcut": 10.0,
                "overcut_unit": "percent"
            }),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let operation = server
            .editor
            .document
            .operations
            .iter()
            .find(|operation| operation.id == id)
            .unwrap();
        assert!((operation.params.overcut - 10.0).abs() < 1e-9);
        assert_eq!(operation.params.overcut_unit, OvercutUnit::Percent);
        let bad = call(
            &mut server,
            "create_operation",
            json!({"name": "Bad", "type": "line", "overcut": 10.0, "overcut_unit": "furlongs"}),
        );
        assert!(bad.get("error").is_some());
    }

    #[test]
    fn min_power_is_set_through_create_operation() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "create_operation",
            json!({
                "name": "Photo",
                "type": "image_processing",
                "power": 40.0,
                "min_power": 10.0
            }),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let operation = server
            .editor
            .document
            .operations
            .iter()
            .find(|operation| operation.id == id)
            .unwrap();
        assert_eq!(operation.params.min_power, Some(10.0));
        let bad = call(
            &mut server,
            "create_operation",
            json!({"name": "Bad", "type": "line", "power": 20.0, "min_power": 30.0}),
        );
        assert!(bad.get("error").is_some(), "{bad}");
    }

    #[test]
    fn perforation_is_set_through_create_operation() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "create_operation",
            json!({
                "name": "Dashed",
                "type": "outline_cutting",
                "perforation": true,
                "perforation_length_mm": 2.0,
                "perforation_gap_mm": 1.5
            }),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let operation = server
            .editor
            .document
            .operations
            .iter()
            .find(|operation| operation.id == id)
            .unwrap();
        assert!(operation.params.perforation);
        assert!((operation.params.perforation_length_mm - 2.0).abs() < 1e-9);
        assert!((operation.params.perforation_gap_mm - 1.5).abs() < 1e-9);
        let bad = call(
            &mut server,
            "create_operation",
            json!({
                "name": "Bad",
                "type": "line",
                "perforation": true,
                "perforation_length_mm": 0.0
            }),
        );
        assert!(bad.get("error").is_some(), "{bad}");
    }

    #[test]
    fn layer_operation_tool() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 2.0, "height": 2.0}),
        );
        let operation = call(
            &mut server,
            "create_operation",
            json!({"name": "Cut", "type": "outline_cutting"}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let assigned = call(
            &mut server,
            "assign_operation_to_layer",
            json!({"operation": operation}),
        );
        assert_eq!(assigned["result"]["assigned"], 1);
        assert!(server.editor.document.objects[0].operation_id.is_some());
    }

    #[test]
    fn duplicate_operation_tool() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "create_operation",
            json!({"name": "Cut", "type": "outline_cutting", "speed": 700.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let copy = call(&mut server, "duplicate_operation", json!({"id": id}));
        assert_eq!(copy["result"]["operations"], 2);
        let copy_id = copy["result"]["id"].as_str().unwrap();
        let source = server
            .editor
            .document
            .operations
            .iter()
            .find(|operation| operation.id == id)
            .unwrap();
        let duplicated = server
            .editor
            .document
            .operations
            .iter()
            .find(|operation| operation.id == copy_id)
            .unwrap();
        assert_eq!(source.params, duplicated.params);
        assert!(
            call(&mut server, "duplicate_operation", json!({"id": "missing"}))
                .get("error")
                .is_some()
        );
    }

    #[test]
    fn transform_tools() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 10.0, "y": 10.0, "width": 20.0, "height": 10.0}),
        );
        assert!(
            call(
                &mut server,
                "resize_selection",
                json!({"width": 40.0, "height": 20.0})
            )
            .get("error")
            .is_none()
        );
        let bounds =
            call(&mut server, "list_objects", json!({}))["result"]["objects"][0]["bounds"].clone();
        let width = bounds["max"][0].as_f64().unwrap() - bounds["min"][0].as_f64().unwrap();
        assert!((width - 40.0).abs() < 1e-6);
        assert!(
            call(&mut server, "skew_selection", json!({"x_degrees": 30.0}))
                .get("error")
                .is_none()
        );
        let reset = call(&mut server, "reset_transforms", json!({}));
        assert_eq!(reset["result"]["reset"], 1);
    }

    #[test]
    fn ordering_and_centering_tools() {
        let mut server = McpServer::new();
        let first = call(
            &mut server,
            "add_rectangle",
            json!({"width": 2.0, "height": 2.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 10.0, "width": 2.0, "height": 2.0}),
        );
        let front = call(&mut server, "bring_to_front", json!({"ids": [first]}));
        assert_eq!(front["result"]["moved"], 1);
        assert_eq!(server.editor.document.objects[1].id, first);
        let centered = call(&mut server, "center_on_page", json!({"ids": [first]}));
        assert_eq!(centered["result"]["centered"], true);
        let (min, max) = server
            .editor
            .document
            .object(&first)
            .unwrap()
            .bounds()
            .unwrap();
        assert!((f64::midpoint(min.x, max.x) - 150.0).abs() < 1e-6);
        let back = call(&mut server, "send_to_back", json!({"ids": [first]}));
        assert_eq!(back["result"]["moved"], 1);
        assert_eq!(server.editor.document.objects[0].id, first);
    }

    #[test]
    fn clipboard_and_lock_tools() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"width": 4.0, "height": 4.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            call(&mut server, "copy_objects", json!({"ids": [id]}))["result"]["copied"],
            1
        );
        assert_eq!(
            call(&mut server, "paste_objects", json!({}))["result"]["pasted"],
            1
        );
        assert_eq!(server.editor.document.objects.len(), 2);
        let locked = call(&mut server, "lock_objects", json!({"ids": [id]}));
        assert_eq!(locked["result"]["locked"], 1);
        assert!(server.editor.document.object(&id).unwrap().locked);
        let unlocked = call(&mut server, "unlock_objects", json!({"ids": [id]}));
        assert_eq!(unlocked["result"]["unlocked"], 1);
        let cut = call(&mut server, "cut_objects", json!({"ids": [id]}));
        assert_eq!(cut["result"]["cut"], 1);
        assert_eq!(cut["result"]["objects"], 1);
        assert_eq!(
            call(&mut server, "invert_selection", json!({}))["result"]["selected"],
            1
        );
    }

    #[test]
    fn grid_tool_uses_margins() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 2.0, "height": 2.0}),
        );
        let grid = call(
            &mut server,
            "duplicate_grid",
            json!({"columns": 2, "rows": 1, "dx": 10.0, "margin_x": 5.0}),
        );
        assert_eq!(grid["result"]["created"], 1);
        let object = &server.editor.document.objects[1];
        let (min, _) = object.bounds().unwrap();
        assert!((min.x - 15.0).abs() < 1e-9);
    }

    #[test]
    fn paste_in_place_and_selection_tools() {
        let mut server = McpServer::new();
        let reference = call(
            &mut server,
            "add_rectangle",
            json!({"x": 10.0, "y": 10.0, "width": 30.0, "height": 30.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let small = call(
            &mut server,
            "add_rectangle",
            json!({"x": 50.0, "width": 5.0, "height": 5.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        call(&mut server, "copy_objects", json!({"ids": [reference]}));

        let pasted = call(&mut server, "paste_in_place", json!({}));
        assert_eq!(pasted["result"]["pasted"], 1);
        assert_eq!(pasted["result"]["cleared_holes"], 0);
        assert_eq!(server.editor.document.objects.len(), 3);
        let pasted_id = server.editor.selection.ids()[0].clone();
        let (original_min, original_max) = server
            .editor
            .document
            .object(&reference)
            .unwrap()
            .bounds()
            .unwrap();
        let (pasted_min, pasted_max) = server
            .editor
            .document
            .object(&pasted_id)
            .unwrap()
            .bounds()
            .unwrap();
        assert!((pasted_min.x - original_min.x).abs() < 1e-9);
        assert!((pasted_max.y - original_max.y).abs() < 1e-9);

        call(&mut server, "copy_objects", json!({"ids": [reference]}));
        let smaller = call(&mut server, "select_smaller_than_selected", json!({}));
        assert_eq!(smaller["result"]["selected"], 1);
        assert!(server.editor.selection.contains(&small));

        let open = call(&mut server, "select_open_shapes_with_fill", json!({}));
        assert_eq!(open["result"]["selected"], 0);

        let empty = call(&mut server, "paste_in_place", json!({}));
        assert_eq!(empty.get("error"), None);
    }

    #[test]
    fn dock_objects_tool_packs_the_selection() {
        let mut server = McpServer::new();
        let first = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let second = call(
            &mut server,
            "add_rectangle",
            json!({"x": 20.0, "y": 30.0, "width": 4.0, "height": 4.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let docked = call(
            &mut server,
            "dock_objects",
            json!({"ids": [first.clone(), second.clone()], "side": "left", "spacing": 2.0}),
        );
        assert!(docked.get("error").is_none(), "{docked}");
        assert_eq!(docked["result"]["moved"], 2);
        let (first_min, _) = server
            .editor
            .document
            .object(&first)
            .unwrap()
            .bounds()
            .unwrap();
        let (second_min, _) = server
            .editor
            .document
            .object(&second)
            .unwrap()
            .bounds()
            .unwrap();
        assert!((first_min.x - second_min.x).abs() < 1e-9);
        let refused = call(&mut server, "dock_objects", json!({"side": "sideways"}));
        assert!(refused.get("error").is_some());
    }

    #[test]
    fn split_path_tool_divides_an_open_path() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_line",
            json!({"x1": 0.0, "y1": 0.0, "x2": 20.0, "y2": 0.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let split = call(
            &mut server,
            "split_path",
            json!({"id": id, "x": 10.0, "y": 0.0}),
        );
        assert!(split.get("error").is_none(), "{split}");
        assert_eq!(split["result"]["pieces"], 2);
        assert_eq!(server.editor.document.objects.len(), 2);
        assert!(
            server
                .editor
                .document
                .objects
                .iter()
                .all(|object| matches!(&object.shape, crate::document::Shape::Path(_))),
            "split pieces must stay paths"
        );
        server.editor.undo();
        assert_eq!(server.editor.document.objects.len(), 1);
        let bad = call(
            &mut server,
            "split_path",
            json!({"id": "missing", "x": 0.0, "y": 0.0}),
        );
        assert!(bad.get("error").is_some(), "{bad}");
        assert_eq!(server.editor.document.objects.len(), 1);
    }

    #[test]
    fn break_apart_tool_outlines_text() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_text",
            json!({"x": 5.0, "y": 5.0, "content": "Hi"}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let broken = call(&mut server, "break_apart", json!({"ids": [id]}));
        assert!(broken.get("error").is_none(), "{broken}");
        assert!(broken["result"]["outlines"].as_u64().unwrap() > 0);
        assert!(
            server
                .editor
                .document
                .objects
                .iter()
                .all(|object| !matches!(object.shape, crate::document::Shape::Text(_))),
            "the text object must be replaced by outlines"
        );
        server.editor.undo();
        assert_eq!(server.editor.document.objects.len(), 1);
        assert!(
            matches!(
                server.editor.document.objects[0].shape,
                crate::document::Shape::Text(_)
            ),
            "undo must restore the text"
        );

        let mut plain = McpServer::new();
        call(
            &mut plain,
            "add_rectangle",
            json!({"width": 4.0, "height": 4.0}),
        );
        let nothing = call(&mut plain, "break_apart", json!({}));
        assert!(nothing.get("error").is_some(), "{nothing}");
        assert_eq!(plain.editor.document.objects.len(), 1);
    }

    #[test]
    fn cut_shapes_tool_keeps_the_inside() {
        let mut server = McpServer::new();
        let target = call(
            &mut server,
            "add_rectangle",
            json!({"x": 0.0, "y": 0.0, "width": 40.0, "height": 20.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let cutter = call(
            &mut server,
            "add_rectangle",
            json!({"x": 15.0, "y": -5.0, "width": 20.0, "height": 30.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let cut = call(
            &mut server,
            "cut_shapes",
            json!({"ids": [target.clone(), cutter.clone()], "cutter": cutter.clone()}),
        );
        assert!(cut.get("error").is_none(), "{cut}");
        assert_eq!(cut["result"]["pieces"], 1);
        assert!(server.editor.document.object(&cutter).is_none());
        assert_eq!(server.editor.document.objects.len(), 1);
        server.editor.undo();
        assert_eq!(server.editor.document.objects.len(), 2);

        let bad = call(
            &mut server,
            "cut_shapes",
            json!({"ids": [target], "cutter": "missing"}),
        );
        assert!(bad.get("error").is_some(), "{bad}");
        assert_eq!(server.editor.document.objects.len(), 2);
    }

    #[test]
    fn two_point_tool_rotates_and_optionally_scales() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"x": 10.0, "y": 0.0, "width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let rotated = call(
            &mut server,
            "two_point_rotate_scale",
            json!({
                "ids": [id],
                "pivot": {"x": 0.0, "y": 0.0},
                "from": {"x": 10.0, "y": 0.0},
                "to": {"x": 0.0, "y": 20.0},
                "scale": false
            }),
        );
        assert!(rotated.get("error").is_none(), "{rotated}");
        assert!((rotated["result"]["angle_degrees"].as_f64().unwrap() - 90.0).abs() < 1e-6);
        assert!((rotated["result"]["scale"].as_f64().unwrap() - 1.0).abs() < 1e-9);
        let (min, _) = server
            .editor
            .document
            .object(&id)
            .unwrap()
            .bounds()
            .unwrap();
        assert!((min.x + 10.0).abs() < 1e-6, "{min:?}");
        assert!((min.y - 10.0).abs() < 1e-6, "{min:?}");

        let scaled = call(
            &mut server,
            "two_point_rotate_scale",
            json!({
                "ids": [id],
                "pivot": {"x": 0.0, "y": 0.0},
                "from": {"x": 10.0, "y": 0.0},
                "to": {"x": 0.0, "y": 20.0},
                "scale": true
            }),
        );
        assert!(scaled.get("error").is_none(), "{scaled}");
        assert!((scaled["result"]["scale"].as_f64().unwrap() - 2.0).abs() < 1e-9);

        let short = call(
            &mut server,
            "two_point_rotate_scale",
            json!({
                "ids": [id],
                "pivot": {"x": 0.0, "y": 0.0},
                "from": {"x": 0.1, "y": 0.0},
                "to": {"x": 0.0, "y": 20.0}
            }),
        );
        assert!(short.get("error").is_some(), "{short}");
        let missing = call(
            &mut server,
            "two_point_rotate_scale",
            json!({"ids": [id], "from": {"x": 1.0, "y": 0.0}, "to": {"x": 0.0, "y": 1.0}}),
        );
        assert!(missing.get("error").is_some(), "{missing}");
    }

    #[test]
    fn repeat_tool_copies_objects() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"width": 5.0, "height": 5.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let linear = call(
            &mut server,
            "repeat",
            json!({"ids": [id], "mode": "linear", "copies": 2, "dx": 10.0}),
        );
        assert_eq!(linear["result"]["created"], 2);
        assert_eq!(linear["result"]["objects"], 3);
        let circular = call(
            &mut server,
            "repeat",
            json!({"ids": [id], "mode": "circular", "copies": 3, "radius": 10.0}),
        );
        assert_eq!(circular["result"]["created"], 3);
        let bad = call(&mut server, "repeat", json!({"mode": "spiral"}));
        assert!(bad.get("error").is_some());
    }

    #[test]
    fn drawing_over_mcp_creates_and_links_a_cut_entry() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let document = &server.editor.document;
        assert_eq!(document.operations.len(), 1);
        let entry = &document.operations[0];
        assert_eq!(
            entry.op_type,
            crate::operations::OperationType::OutlineCutting
        );
        assert_eq!(entry.params.speed, 1000.0);
        let object = document.object(&id).expect("the rectangle is missing");
        assert_eq!(object.operation_id.as_deref(), Some(entry.id.as_str()));
        assert_eq!(object.color.as_deref(), Some("#000000"));
        assert_eq!(
            document.layers[0].operation_id.as_deref(),
            Some(entry.id.as_str())
        );
    }

    #[test]
    fn nest_tool_proposes_and_applies() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 10.0, "y": 10.0, "width": 20.0, "height": 15.0}),
        );
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 50.0, "y": 50.0, "width": 10.0, "height": 20.0}),
        );
        let preview = call(&mut server, "nest", json!({"spacing": 1.0}));
        assert_eq!(preview["result"]["placements"].as_array().unwrap().len(), 2);
        assert_eq!(preview["result"]["moved"], 0);
        let applied = call(&mut server, "nest", json!({"spacing": 1.0, "apply": true}));
        assert_eq!(applied["result"]["moved"], 2);
        for object in &server.editor.document.objects {
            let (min, _) = object.bounds().unwrap();
            assert!(min.x >= 0.0 && min.y >= 0.0);
        }
    }

    #[test]
    fn node_editing_tools() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let started = call(&mut server, "begin_node_edit", json!({"id": id}));
        assert_eq!(started["result"]["editing"], true);
        assert_eq!(started["result"]["nodes"].as_array().unwrap().len(), 4);
        let moved = call(
            &mut server,
            "move_node",
            json!({"index": 0, "x": -2.0, "y": -2.0}),
        );
        assert_eq!(moved["result"]["nodes"][0]["point"][0], -2.0);
        let inserted = call(&mut server, "insert_node", json!({"segment": 0, "t": 0.5}));
        assert_eq!(inserted["result"]["nodes"], 5);
        let converted = call(
            &mut server,
            "convert_node",
            json!({"index": 1, "smooth": true}),
        );
        assert_eq!(converted["result"]["converted"], 1);
        let deleted = call(&mut server, "delete_node", json!({"index": 1}));
        assert_eq!(deleted["result"]["removed"], 1);
        assert_eq!(deleted["result"]["nodes"], 4);
        let list = call(&mut server, "list_nodes", json!({}));
        assert_eq!(list["result"]["editing"], true);
        call(
            &mut server,
            "convert_node",
            json!({"index": 0, "smooth": true}),
        );
        let aligned = call(&mut server, "align_handles", json!({"index": 0}));
        assert_eq!(aligned["result"]["aligned"], 1);
        call(&mut server, "end_node_edit", json!({}));
        assert!(!server.editor.is_editing_nodes());
    }

    #[test]
    fn trim_and_overlap_tools() {
        let mut server = McpServer::new();
        let line = call(
            &mut server,
            "add_line",
            json!({"x1": 0.0, "y1": 0.0, "x2": 10.0, "y2": 0.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let trimmer = call(
            &mut server,
            "add_rectangle",
            json!({"x": 4.0, "y": -1.0, "width": 2.0, "height": 2.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let result = call(&mut server, "trim", json!({"ids": [line, trimmer]}));
        assert_eq!(result["result"]["trimmed"], 1);
        assert_eq!(result["result"]["objects"], 3);
        let error = call(&mut server, "delete_overlapping_segments", json!({}));
        assert!(error.get("error").is_some());
    }

    #[test]
    fn outline_tool_creates_contours() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let outline = call(&mut server, "outline_stroke", json!({"ids": [id]}));
        assert_eq!(outline["result"]["contours"], 2);
        assert_eq!(outline["result"]["objects"], 2);
    }

    #[test]
    fn join_and_close_tools() {
        let mut server = McpServer::new();
        let first = call(
            &mut server,
            "add_line",
            json!({"x1": 0.0, "y1": 0.0, "x2": 10.0, "y2": 0.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let second = call(
            &mut server,
            "add_line",
            json!({"x1": 10.0, "y1": 0.0, "x2": 10.0, "y2": 10.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let joined = call(&mut server, "join_paths", json!({"ids": [first, second]}));
        assert_eq!(joined["result"]["objects"], 1);
        let close = call(&mut server, "close_paths", json!({}));
        assert_eq!(close["result"]["closed"], 1);
        assert!(matches!(
            server.editor.document.objects[0].shape,
            Shape::Path(ref path) if path.closed
        ));
    }

    #[test]
    fn duplicate_and_intersection_tools() {
        let mut server = McpServer::new();
        let first = call(
            &mut server,
            "add_rectangle",
            json!({"width": 4.0, "height": 4.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 4.0, "height": 4.0}),
        );
        call(
            &mut server,
            "add_rectangle",
            json!({"x": 2.0, "y": 2.0, "width": 4.0, "height": 4.0}),
        );
        let duplicates = call(&mut server, "find_duplicates", json!({}));
        assert_eq!(duplicates["result"]["count"], 1);
        assert_eq!(
            duplicates["result"]["groups"][0][0].as_str().unwrap(),
            first
        );
        let intersections = call(&mut server, "find_intersections", json!({}));
        // The two copies overlap each other collinearly and give no crossing,
        // but each one crosses the offset rectangle twice.
        assert_eq!(intersections["result"]["count"], 4);
        let removed = call(&mut server, "remove_duplicates", json!({}));
        assert_eq!(removed["result"]["removed"], 1);
        assert_eq!(removed["result"]["objects"], 2);
    }

    #[test]
    fn boolean_rejects_bad_input() {
        let mut server = McpServer::new();
        let id = call(
            &mut server,
            "add_rectangle",
            json!({"width": 4.0, "height": 4.0}),
        )["result"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let unknown = call(
            &mut server,
            "boolean",
            json!({"operation": "union", "ids": [id.clone(), "missing"]}),
        );
        assert!(unknown.get("error").is_some());
        let single = call(
            &mut server,
            "boolean",
            json!({"operation": "union", "ids": [id]}),
        );
        assert!(single.get("error").is_some());
        let operation = call(
            &mut server,
            "boolean",
            json!({"operation": "teleport", "ids": [id]}),
        );
        assert!(operation.get("error").is_some());
        assert_eq!(server.editor.document.objects.len(), 1);
    }

    #[test]
    fn invalid_dimensions_are_rejected() {
        let mut server = McpServer::new();
        let response = call(
            &mut server,
            "add_rectangle",
            json!({"width": 0.0, "height": 10.0}),
        );
        assert!(response.get("error").is_some());
        assert_eq!(server.editor.document.objects.len(), 0);
    }

    #[test]
    fn operation_and_gcode_flow() {
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_rectangle",
            json!({"width": 10.0, "height": 5.0}),
        );
        let operation = call(
            &mut server,
            "create_operation",
            json!({"name": "Cut", "type": "outline_cutting", "speed": 800.0, "power": 60.0, "passes": 1}),
        );
        let operation_id = operation["result"]["id"].as_str().unwrap().to_string();
        let assigned = call(
            &mut server,
            "assign_operation",
            json!({"operation": operation_id}),
        );
        assert_eq!(assigned["result"]["assigned"], 1);
        let estimate = call(&mut server, "estimate", json!({}));
        assert_eq!(estimate["result"]["paths"], 1);
        assert!(estimate["result"]["seconds"].as_f64().unwrap() > 0.0);

        let path = std::env::temp_dir().join("beamburin_mcp_job.nc");
        let _ = std::fs::remove_file(&path);
        let exported = call(
            &mut server,
            "export_gcode",
            json!({"path": path.to_string_lossy()}),
        );
        assert!(exported.get("error").is_none());
        assert!(std::fs::read_to_string(&path).unwrap().contains("F800"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_and_open_round_trip() {
        let path = std::env::temp_dir().join("beamburin_mcp_project.bwp");
        let _ = std::fs::remove_file(&path);
        let mut server = McpServer::new();
        call(
            &mut server,
            "add_circle",
            json!({"x": 10.0, "y": 10.0, "radius": 4.0}),
        );
        let saved = call(
            &mut server,
            "save_project",
            json!({"path": path.to_string_lossy()}),
        );
        assert_eq!(saved["result"]["status"], "saved");

        let mut reopened = McpServer::new();
        let opened = call(
            &mut reopened,
            "open_project",
            json!({"path": path.to_string_lossy()}),
        );
        assert_eq!(opened["result"]["objects"], 1);
        assert_eq!(
            reopened.editor.document.objects[0].shape.kind_name(),
            "Ellipse"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unknown_tool_and_missing_arguments_error() {
        let mut server = McpServer::new();
        assert!(call(&mut server, "nope", json!({})).get("error").is_some());
        assert!(
            call(&mut server, "add_line", json!({"x1": 0.0}))
                .get("error")
                .is_some()
        );
        assert!(
            call(&mut server, "import_file", json!({}))
                .get("error")
                .is_some()
        );
    }

    #[test]
    fn parse_error_is_reported() {
        let mut server = McpServer::new();
        let response = server.handle(&json!({"jsonrpc": "2.0", "id": 9, "method": "unknown"}));
        assert_eq!(response["error"]["code"], -32000);
        assert_eq!(response["id"], 9);
    }

    #[test]
    fn import_svg_into_server() {
        let path = std::env::temp_dir().join("beamburin_mcp_import.svg");
        std::fs::write(
            &path,
            "<svg width=\"20\" height=\"10\"><rect width=\"5\" height=\"5\"/></svg>",
        )
        .unwrap();
        let mut server = McpServer::new();
        let response = call(
            &mut server,
            "import_file",
            json!({"path": path.to_string_lossy()}),
        );
        assert_eq!(response["result"]["objects"], 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn operation_type_is_validated() {
        let mut server = McpServer::new();
        let response = call(
            &mut server,
            "create_operation",
            json!({"name": "Bad", "type": "teleport"}),
        );
        assert!(response.get("error").is_some());
    }
}
