use super::*;
use crate::geometry::Point2;

/// Interactive AccessKit nodes in the tree that have no accessible name.
fn unnamed_interactive(harness: &egui_kittest::Harness<'static, BeamBurinApp>) -> Vec<String> {
    use egui_kittest::kittest::NodeT as _;

    let mut unnamed = Vec::new();
    for node in harness.root().children_recursive() {
        let accesskit = node.accesskit_node();
        let role = accesskit.role();
        let label = accesskit.label().unwrap_or_default();
        let value = accesskit.value().unwrap_or_default();
        let interactive = matches!(
            role,
            egui::accesskit::Role::Button
                | egui::accesskit::Role::CheckBox
                | egui::accesskit::Role::ComboBox
                | egui::accesskit::Role::Slider
                | egui::accesskit::Role::SpinButton
                | egui::accesskit::Role::TextInput
                | egui::accesskit::Role::RadioButton
                | egui::accesskit::Role::MenuItem
                | egui::accesskit::Role::Tab
        );
        if interactive && label.trim().is_empty() {
            unnamed.push(format!("{role:?} value={value:?}"));
        }
    }
    unnamed
}

/// Whether the image object with this id has its negative switch on.
fn image_is_negative(document: &crate::document::Document, id: &str) -> bool {
    let object = document.object(id).expect("the image is missing");
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    image.settings.invert
}

#[test]
fn invert_color_image_swaps_light_and_dark() {
    let image = egui::ColorImage::new([1, 1], vec![egui::Color32::from_rgb(10, 20, 30)]);
    let inverted = super::invert_color_image(image);
    assert_eq!(inverted.pixels[0], egui::Color32::from_rgb(245, 235, 225));
}

#[test]
fn preview_marks_burn_black() {
    let bitmap = crate::raster::RasterBitmap {
        width: 2,
        height: 1,
        power: vec![255, 0],
    };
    let image = preview_color_image(&bitmap, false);
    assert_eq!(image.size, [2, 1]);
    assert_eq!(image.pixels[0], egui::Color32::BLACK);
    assert_eq!(image.pixels[1], egui::Color32::WHITE);
}

#[test]
fn burn_map_colours_burned_and_unburned_pixels() {
    let bitmap = crate::raster::RasterBitmap {
        width: 2,
        height: 1,
        power: vec![255, 0],
    };
    let image = preview_color_image(&bitmap, true);
    assert_eq!(image.size, [2, 1]);
    assert_eq!(image.pixels[0], egui::Color32::from_rgb(0xFF, 0x7A, 0x1A));
    assert_eq!(image.pixels[1], egui::Color32::from_rgb(16, 17, 19));
    assert_ne!(image.pixels[0], egui::Color32::BLACK);
    assert_ne!(image.pixels[1], egui::Color32::WHITE);
}

#[test]
fn preview_downscales_large_bitmaps() {
    let bitmap = crate::raster::RasterBitmap {
        width: 1000,
        height: 500,
        power: vec![0; 500_000],
    };
    let image = preview_color_image(&bitmap, false);
    assert!(image.size[0] <= 320);
    assert!(image.size[1] <= 320);
    assert_eq!(image.size[0], 250);
}

#[test]
fn preview_handles_single_pixel() {
    let bitmap = crate::raster::RasterBitmap {
        width: 1,
        height: 1,
        power: vec![255],
    };
    let image = preview_color_image(&bitmap, false);
    assert_eq!(image.size, [1, 1]);
    assert_eq!(image.pixels[0], egui::Color32::BLACK);
    let burn_image = preview_color_image(&bitmap, true);
    assert_eq!(
        burn_image.pixels[0],
        egui::Color32::from_rgb(0xFF, 0x7A, 0x1A)
    );
}

#[test]
fn the_tour_has_short_non_empty_steps() {
    let steps = tour_steps();
    assert!(steps.len() >= 4);
    for (title, body) in steps {
        assert_ne!(*title, "");
        assert_ne!(*body, "");
    }
}

#[test]
fn the_measurement_hud_formats_draw_and_marquee_values() {
    let measure = DragState::Draw {
        tool: Tool::Measure,
        start: Point2::new(0.0, 0.0),
        end: Point2::new(3.0, 4.0),
        constrain: false,
    };
    let text = drag_measurement(Some(&measure)).unwrap();
    assert!(text.contains("5.00 mm"), "{text}");
    assert!(text.contains("53.1"), "{text}");

    let rectangle = DragState::Draw {
        tool: Tool::Rect,
        start: Point2::new(10.0, 5.0),
        end: Point2::new(0.0, 0.0),
        constrain: false,
    };
    assert_eq!(
        drag_measurement(Some(&rectangle)).unwrap(),
        "10.00 × 5.00 mm"
    );

    let polygon = DragState::Draw {
        tool: Tool::Polygon,
        start: Point2::new(0.0, 0.0),
        end: Point2::new(0.0, 2.5),
        constrain: false,
    };
    assert_eq!(drag_measurement(Some(&polygon)).unwrap(), "r 2.50 mm");

    let marquee = DragState::Marquee {
        start: Point2::new(0.0, 0.0),
        end: Point2::new(2.0, 1.5),
        additive: false,
    };
    assert_eq!(drag_measurement(Some(&marquee)).unwrap(), "2.00 × 1.50 mm");

    assert!(drag_measurement(None).is_none());
    let moving = DragState::Move {
        last: Point2::new(1.0, 1.0),
        recorded: true,
    };
    assert!(drag_measurement(Some(&moving)).is_none());
}

#[test]
fn the_palette_finds_objects_layers_operations_and_parameters() {
    let mut document = Document::new("Test", 100.0, 100.0);
    document.layers[0].name = "Engraving".to_string();
    let layer_id = document.layers[0].id.clone();
    let mut object = crate::document::Object::new(
        layer_id,
        Shape::Rect {
            width: 5.0,
            height: 5.0,
            corner_radius: 0.0,
        },
    );
    object.name = "Logo plate".to_string();
    document.add_object(object);
    document.operations.push(crate::operations::Operation::new(
        "Deep cut",
        crate::operations::OperationType::OutlineCutting,
    ));
    document.parameters = vec![crate::parameters::Parameter::new("feed", "900")];

    assert_eq!(filter_objects(&document, "logo").len(), 1);
    assert_eq!(filter_objects(&document, "RECTANGLE").len(), 1);
    assert_eq!(filter_objects(&document, "zzz").len(), 0);
    assert_eq!(filter_objects(&document, "").len(), 0);

    let layers = filter_named(document.layers.iter(), "engra", |layer| layer.name.as_str());
    assert_eq!(layers.len(), 1);
    let operations = filter_named(document.operations.iter(), "deep", |operation| {
        operation.name.as_str()
    });
    assert_eq!(operations.len(), 1);
    let parameters = filter_named(document.parameters.iter(), "FEED", |parameter| {
        parameter.name.as_str()
    });
    assert_eq!(parameters.len(), 1);
    assert_eq!(
        filter_named(document.parameters.iter(), "none", |parameter| {
            parameter.name.as_str()
        })
        .len(),
        0
    );
}

#[test]
fn the_palette_filters_entries_case_insensitively() {
    let entries = crate::commands::ALL;
    assert_eq!(filter_palette(entries, "").len(), entries.len());
    assert_eq!(filter_palette(entries, "   ").len(), entries.len());
    let labels = |query: &str| -> Vec<&'static str> {
        filter_palette(entries, query)
            .into_iter()
            .map(|index| entries[index].label)
            .collect()
    };
    assert!(labels("undo").contains(&"Undo"));
    assert!(labels("UNDO").contains(&"Undo"));
    assert!(labels("g-code").contains(&"Export G-code..."));
    assert!(labels("preferences").contains(&"Preferences..."));
    assert_eq!(labels("zzzzzz").len(), 0);
    // The key and the category are searchable too, not just the label.
    assert!(labels("file.save").contains(&"Save"));
    assert!(labels("help").contains(&"Keyboard shortcuts"));
    let mut seen = std::collections::HashSet::new();
    for command in entries {
        assert_ne!(command.label, "");
        assert!(
            seen.insert(command.label),
            "duplicate palette label {}",
            command.label
        );
    }
}

#[test]
fn object_context_menu_matches_the_selection() {
    let none = object_context_actions(0, false, false);
    assert!(none.contains(&ContextAction::Cut));
    assert!(!none.contains(&ContextAction::Group));
    assert!(!none.contains(&ContextAction::EditNodes));
    assert!(!none.contains(&ContextAction::TextToOutlines));

    let pair = object_context_actions(2, false, false);
    assert!(pair.contains(&ContextAction::Group));
    assert!(pair.contains(&ContextAction::CutSettings));
    assert!(pair.contains(&ContextAction::SelectSameColour));
    assert!(!pair.contains(&ContextAction::EditNodes));

    let text = object_context_actions(1, true, false);
    assert!(text.contains(&ContextAction::EditNodes));
    assert!(text.contains(&ContextAction::EditText));
    assert!(text.contains(&ContextAction::TextToOutlines));
    assert!(!text.contains(&ContextAction::Group));

    let image = object_context_actions(1, false, true);
    assert!(image.contains(&ContextAction::AdjustImage));
    assert!(image.contains(&ContextAction::TraceImage));
    assert!(image.contains(&ContextAction::VectorizeImage));
    assert!(image.contains(&ContextAction::CenterlineImage));
    assert!(!image.contains(&ContextAction::TextToOutlines));
    assert!(!none.contains(&ContextAction::TraceImage));
}

#[test]
fn opening_a_layer_cut_entry_binds_it() {
    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    app.open_cut_settings_for_layer(&layer);
    assert!(app.cuts_open, "the cut settings did not open");
    let operation = app
        .active_operation
        .clone()
        .expect("no cut entry became active");
    let document = &app.editor.document;
    assert_eq!(
        document.operations[0].params.color, "#000000",
        "the cut entry does not use the layer colour"
    );
    assert_eq!(
        document.layer(&layer).unwrap().operation_id.as_deref(),
        Some(operation.as_str()),
        "the layer was not bound to its cut entry"
    );
    assert_eq!(
        document.objects[0].operation_id.as_deref(),
        Some(operation.as_str()),
        "the object was not bound to the cut entry"
    );
}

#[test]
fn the_object_menu_opens_the_cut_settings_of_its_layer() {
    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    app.run_context_action(ContextAction::CutSettings);
    assert!(app.cuts_open, "the cut settings did not open");
    let operation = app
        .active_operation
        .clone()
        .expect("no cut entry became active");
    let document = &app.editor.document;
    let entry = document
        .operations
        .iter()
        .find(|entry| entry.id == operation)
        .expect("the cut entry is missing");
    assert_eq!(entry.params.color, "#000000");
    assert_eq!(
        document.layer(&layer).unwrap().operation_id.as_deref(),
        Some(operation.as_str()),
        "the layer was not bound to the cut entry"
    );
    assert_eq!(
        document.objects[0].operation_id.as_deref(),
        Some(operation.as_str()),
        "the object was not bound to the cut entry"
    );
}

#[test]
fn the_object_menu_selects_the_same_colour_across_layers() {
    let mut app = ui_test_app();
    let first = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
        .expect("the first rectangle was not added");
    let second_layer = app.editor.document.add_layer("Layer 2").id.clone();
    app.editor.active_layer_id = second_layer;
    let second = app
        .editor
        .add_rectangle(Point2::new(30.0, 10.0), Point2::new(40.0, 20.0))
        .expect("the second rectangle was not added");
    for id in [&first, &second] {
        app.editor.document.object_mut(id).unwrap().color = Some("#e53935".to_string());
    }
    app.editor.selection.clear();
    app.editor.selection.add(first.clone());
    app.run_context_action(ContextAction::SelectSameColour);
    assert_eq!(app.editor.selection.len(), 2, "the other layer was missed");
    assert!(app.editor.selection.contains(&second));
    assert!(app.status.contains("#e53935"), "{}", app.status);
}

#[test]
fn the_row_menu_deletes_the_cut_entry() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    assert_eq!(
        harness.state().editor.document.operations.len(),
        1,
        "drawing did not create the cut entry"
    );
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    harness.get_by_label("Delete cut entry").click_accesskit();
    harness.run();
    let document = &harness.state().editor.document;
    assert!(
        document.operations.is_empty(),
        "the cut entry was not deleted"
    );
    assert!(
        document.layer(&layer).unwrap().operation_id.is_none(),
        "the layer kept the deleted cut entry"
    );
    assert!(
        document.objects[0].operation_id.is_none(),
        "the object kept the deleted cut entry"
    );
}

#[test]
fn remove_duplicates_report_has_preview_and_undoable_action() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
        .unwrap();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
        .unwrap();
    app.editor
        .add_rectangle(Point2::new(30.0, 0.0), Point2::new(40.0, 10.0))
        .unwrap();
    assert_eq!(app.editor.document.objects.len(), 3);

    let mut harness = ui_harness(app);
    harness.run();
    harness.state_mut().report_duplicates();
    harness.run();
    assert_eq!(
        harness.state().file_report.as_ref().unwrap().action,
        "Duplicate geometry"
    );
    assert!(!harness.state().file_report.as_ref().unwrap().is_clean());
    assert_eq!(harness.state().editor.document.objects.len(), 3);

    harness.get_by_label("Remove duplicates").click_accesskit();
    harness.run();
    assert_eq!(harness.state().editor.document.objects.len(), 2);
    assert!(
        harness
            .state()
            .status
            .contains("Removed 1 duplicate object(s)")
    );

    harness.state_mut().undo();
    harness.run();
    assert_eq!(harness.state().editor.document.objects.len(), 3);
}

#[test]
fn flash_layer_toggles_a_view_state_without_editing_the_document() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
        .unwrap();
    let before = app.editor.document.clone();
    let undo_len = app.editor.history.undo_len();
    let mut harness = ui_harness(app);
    harness.run();

    harness.get_by_label("Flash layer").click_accesskit();
    harness.run();
    assert!(harness.state().editor.layer_flash);
    assert_eq!(harness.state().editor.flashed_objects().len(), 1);
    assert_eq!(harness.state().editor.document, before);
    assert_eq!(harness.state().editor.history.undo_len(), undo_len);

    harness.get_by_label("Flash layer").click_accesskit();
    harness.run();
    assert!(!harness.state().editor.layer_flash);
    assert_eq!(harness.state().editor.flashed_objects().len(), 0);
    assert_eq!(harness.state().editor.document, before);
    assert_eq!(harness.state().editor.history.undo_len(), undo_len);
}

#[test]
fn canvas_context_menu_offers_work_area_commands() {
    let actions = canvas_context_actions();
    assert!(actions.contains(&ContextAction::Paste));
    assert!(actions.contains(&ContextAction::SelectAll));
    assert!(
        actions.contains(&ContextAction::GroupByColour),
        "the work-area menu has no colour grouping"
    );
    assert!(actions.contains(&ContextAction::ZoomIn));
    assert!(actions.contains(&ContextAction::FitPage));
    assert!(actions.contains(&ContextAction::DocumentProperties));
    assert!(actions.contains(&ContextAction::Preferences));
    assert!(!actions.contains(&ContextAction::Cut));
    assert!(!actions.contains(&ContextAction::Delete));
}

#[test]
fn opening_a_dialog_uses_the_in_app_browser() {
    let mut app = BeamBurinApp::new(None);
    app.open_dialog(FileMode::ExportGcode);
    let dialog = app.dialog.as_ref().expect("the dialog is open");
    assert_eq!(dialog.mode, FileMode::ExportGcode);
    assert!(
        std::path::Path::new(&dialog.file_name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("nc")),
        "{}",
        dialog.file_name
    );
}

#[test]
fn undo_status_names_the_action() {
    let mut app = BeamBurinApp::new(None);
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    app.editor.record_action("Move");
    app.editor.move_selection(2.0, 0.0);

    assert_eq!(app.undo_label(), "Undo Move");
    app.undo();
    assert_eq!(app.status, "Undo Move");
    assert_eq!(app.redo_label(), "Redo Move");
    app.redo();
    assert_eq!(app.status, "Redo Move");
}

fn ui_harness(app: BeamBurinApp) -> egui_kittest::Harness<'static, BeamBurinApp> {
    egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, app| app.show(ui), app)
}

fn open_image_more(harness: &mut egui_kittest::Harness<'static, BeamBurinApp>) {
    use egui_kittest::kittest::Queryable as _;
    // The panel is open when the image window appears; click only when closed.
    if harness.query_by_label("Burn map").is_none()
        && harness.query_by_label("More options").is_some()
    {
        harness.get_by_label("More options").click_accesskit();
        harness.run();
    }
}

fn ui_temp_path(prefix: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "beamburin_ui_{prefix}_{}_{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn ui_test_app() -> BeamBurinApp {
    let mut app = BeamBurinApp::new_for_ui_test();
    app.preferences = crate::config::preferences::AppPreferences::default();
    app.preferences_path = ui_temp_path("preferences");
    app.recovery_path = ui_temp_path("recovery");
    app.profiles_path = ui_temp_path("profiles");
    app.machines_path = ui_temp_path("machines");
    app.last_autosave = std::time::Instant::now();
    app.tour_open = false;
    app.recovery_prompt_open = false;
    app.machine_wizard_open = false;
    app.machines = crate::machines::MachineLibrary::default();
    app
}

fn wait_for_task(harness: &mut egui_kittest::Harness<'static, BeamBurinApp>) {
    let ctx = harness.ctx.clone();
    for _ in 0..600 {
        harness.state_mut().advance(&ctx);
        harness.step();
        if harness.state().task.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("a background task did not finish");
}

#[test]
fn the_window_title_is_sent_once_per_change() {
    let mut app = ui_test_app();
    assert!(
        app.pending_title().is_some(),
        "the first title was not sent to the window manager"
    );
    assert!(
        app.pending_title().is_none(),
        "the title is sent on every frame, which asks for a repaint every frame"
    );
    app.editor.document.name = "panel".to_string();
    assert!(
        app.pending_title().is_some(),
        "a changed title was not sent"
    );
}

#[test]
fn frames_are_presented_without_waiting_for_vertical_blank() {
    // Waiting for vertical blank costs about a second per frame on the small
    // board's virtual display (measured with --frame-log).
    let wgpu = crate::app::wgpu_configuration();
    assert_eq!(
        wgpu.surface.present_mode,
        eframe::wgpu::PresentMode::AutoNoVsync,
        "the editor waits for vertical blank"
    );
}

#[test]
fn the_ui_keeps_the_menus_and_the_toolbar_align_actions() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    for label in [
        "File",
        "Edit",
        "Draw",
        "Operations",
        "Materials and profiles",
        "Arrange",
        "View",
        "Help",
    ] {
        assert!(
            harness.query_by_label(label).is_some(),
            "missing menu {label}"
        );
    }
    assert!(
        harness.query_all_by_label("Align").next().is_none(),
        "the Align menu should be gone"
    );
    for label in [
        "Align left",
        "Align centre horizontally",
        "Align right",
        "Align top",
        "Align centre vertically",
        "Align bottom",
        "Distribute horizontally",
        "Distribute vertically",
    ] {
        assert!(
            harness.query_by_label(label).is_some(),
            "missing toolbar action {label}"
        );
    }
    harness.get_by_label("File").click();
    harness.run();
    for entry in [
        "New",
        "Open...",
        "Save",
        "Export G-code...",
        "Export SVG...",
    ] {
        assert!(
            harness.query_all_by_label(entry).next().is_some(),
            "missing File entry {entry}"
        );
    }
}

#[test]
fn the_side_panel_switches_between_properties_and_tool() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    assert!(harness.query_by_label("Properties").is_some());
    harness.get_by_label("Tool").click();
    harness.run();
    assert!(
        harness.query_by_label("In progress").is_some(),
        "the Tool tab did not show its content"
    );
    harness.get_by_label("Properties").click();
    harness.run();
    assert!(
        harness.query_by_label("Document").is_some(),
        "the Properties tab did not come back"
    );
}

#[test]
fn a_selected_object_exposes_the_plus_and_minus_controls() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    if let Some(id) = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0))
    {
        app.editor.selection.add(id);
    }
    let mut harness = ui_harness(app);
    harness.run();
    assert!(harness.query_by_label("Position (mm)").is_some());
    assert!(
        harness.query_all_by_label("+").count() >= 5,
        "the size/position plus controls are missing"
    );
    assert!(
        harness.query_all_by_label("-").count() >= 5,
        "the size/position minus controls are missing"
    );
}

#[test]
fn every_top_level_menu_opens_with_its_main_entry() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    for (menu, entry) in [
        ("File", "Export G-code..."),
        ("Edit", "Select all"),
        ("Draw", "Rectangle"),
        ("Operations", "Cuts / Layers..."),
        ("Materials and profiles", "Materials and operations..."),
        ("Arrange", "Bring to front"),
        ("View", "Command palette..."),
        ("Help", "About BeamBurin"),
    ] {
        harness.get_by_label(menu).click_accesskit();
        harness.run();
        assert!(
            harness.query_all_by_label(entry).next().is_some(),
            "missing {entry} in {menu}"
        );
        harness.key_press(egui::Key::Escape);
        harness.run();
    }
}

#[test]
fn the_about_dialog_shows_version_build_and_link() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Help").click_accesskit();
    harness.run();
    harness.get_by_label("About BeamBurin").click_accesskit();
    harness.run();
    assert!(harness.query_by_label("BeamBurin").is_some());
    let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
    assert!(
        harness.query_by_label(&version).is_some(),
        "missing {version}"
    );
    let build = crate::about::info().build_line();
    assert!(harness.query_by_label(&build).is_some(), "missing {build}");
    assert!(
        harness.query_by_label(crate::about::REPOSITORY).is_some(),
        "missing the project link"
    );
    assert!(
        harness
            .query_by_label("No automatic update check: updates are manual.")
            .is_some(),
        "missing the update-check note"
    );
    assert!(
        harness
            .query_all_by_label("Check for Updates")
            .next()
            .is_none(),
        "the About build must not offer an update check"
    );
}

#[test]
fn the_edit_menu_selects_the_open_shapes() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.document.layers[0].id.clone();
    let open = crate::geometry::Path::from_points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false);
    let open_id = {
        let object =
            crate::document::Object::new(layer.clone(), crate::document::Shape::Path(open));
        let id = object.id.clone();
        app.editor.document.add_object(object);
        id
    };
    app.editor
        .add_rectangle(Point2::new(20.0, 20.0), Point2::new(30.0, 30.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Edit").click_accesskit();
    harness.run();
    harness.get_by_label("Select open shapes").click_accesskit();
    harness.run();
    let app = harness.state();
    assert_eq!(
        app.editor.selection.len(),
        1,
        "the wrong objects were selected"
    );
    assert!(app.editor.selection.contains(&open_id));
}

#[test]
fn the_arrange_menu_converts_a_rectangle_to_a_path() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0))
        .expect("the rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness.get_by_label("Convert ⏵").click_accesskit();
    harness.run();
    harness.get_by_label("Convert to path").click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .object(&id)
        .expect("the object disappeared");
    assert!(
        matches!(object.shape, crate::document::Shape::Path(_)),
        "the rectangle was not converted"
    );
}

#[test]
fn the_arrange_menu_matches_the_width_of_the_first_selection() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let reference = app
        .editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(20.0, 10.0))
        .expect("the reference rectangle was not added");
    let other = app
        .editor
        .add_rectangle(Point2::new(30.0, 20.0), Point2::new(40.0, 30.0))
        .expect("the second rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(reference);
    app.editor.selection.add(other.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness.get_by_label("Transform ⏵").click_accesskit();
    harness.run();
    harness.get_by_label("Match width").click_accesskit();
    harness.run();
    let (min, max) = harness
        .state()
        .editor
        .document
        .object(&other)
        .expect("the second rectangle disappeared")
        .bounds()
        .expect("the second rectangle has no bounds");
    assert!(
        (max.x - min.x - 20.0).abs() < 1e-9,
        "the width was not matched"
    );
    assert!(
        (max.y - min.y - 10.0).abs() < 1e-9,
        "the height should not change"
    );
}

#[test]
fn the_text_properties_can_force_upper_case() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_text(Point2::new(10.0, 10.0))
        .expect("the text object was not added");
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Force upper case")
        .click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .object(&id)
        .expect("the text disappeared");
    let crate::document::Shape::Text(text) = &object.shape else {
        panic!("the object is not text");
    };
    assert!(text.uppercase, "the upper-case switch did not apply");
}

#[test]
fn the_arrange_menu_welds_overlapping_shapes() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let first = app
        .editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(40.0, 20.0))
        .expect("the first rectangle was not added");
    let second = app
        .editor
        .add_rectangle(Point2::new(20.0, 5.0), Point2::new(60.0, 25.0))
        .expect("the second rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(first);
    app.editor.selection.add(second);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness.get_by_label("Combine ⏵").click_accesskit();
    harness.run();
    harness.get_by_label("Weld shapes").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.document.objects.len(),
        1,
        "the weld left more than one object"
    );
    let (min, max) = harness.state().editor.document.objects[0]
        .bounds()
        .expect("the welded object has no bounds");
    assert!((min.x).abs() < 1e-6);
    assert!((max.x - 60.0).abs() < 1e-6);
}

#[test]
fn the_radius_button_rounds_the_corner_clicked_next() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0))
        .expect("the rectangle was not added");
    app.editor.selection.clear();
    app.offset_distance = 3.0;
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Radius")
        .click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().pending_corner_radius,
        Some(3.0),
        "the button did not arm the radius shown below it"
    );
    assert!(
        harness.state().status.contains("Click a corner or point"),
        "status is {}",
        harness.state().status
    );
    // A real pointer click on the corner must consume the armed radius. Two
    // probes over the canvas give the millimetre to pixel mapping.
    harness.hover_at(egui::pos2(500.0, 400.0));
    harness.run();
    let probe = harness
        .state()
        .cursor_doc
        .expect("the canvas did not report the pointer");
    harness.hover_at(egui::pos2(700.0, 400.0));
    harness.run();
    let probe_right = harness
        .state()
        .cursor_doc
        .expect("the canvas did not report the pointer");
    let zoom = 200.0 / (probe_right.x - probe.x);
    #[allow(clippy::cast_possible_truncation)]
    let corner = egui::pos2(
        (500.0 + (10.0 - probe.x) * zoom) as f32,
        (400.0 + (probe.y - 10.0) * zoom) as f32,
    );
    harness.hover_at(corner);
    harness.run();
    harness.drag_at(corner);
    harness.run();
    harness.drop_at(corner);
    harness.run();
    let state = harness.state();
    assert!(
        state.pending_corner_radius.is_none(),
        "the radius stayed armed after the click"
    );
    let object = state
        .editor
        .document
        .object(&id)
        .expect("the rectangle disappeared");
    let crate::document::Shape::Path(path) = &object.shape else {
        panic!("the unselected rectangle did not become a path");
    };
    assert_eq!(
        path.segments
            .iter()
            .filter(|segment| matches!(segment, crate::geometry::path::Segment::Cubic(_)))
            .count(),
        1
    );
}

#[test]
fn the_arrange_menu_sets_and_clears_the_corner_radius() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0))
        .expect("the rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness.get_by_label("Convert ⏵").click_accesskit();
    harness.run();
    harness.get_by_label("Corner radius...").click_accesskit();
    harness.run();
    assert!(
        harness.state().corner_radius_open,
        "the corner radius window did not open"
    );
    harness.state_mut().corner_radius_value = 2.0;
    harness.run();
    harness.get_by_label("Apply").click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .object(&id)
        .expect("the rectangle disappeared");
    let crate::document::Shape::Rect { corner_radius, .. } = object.shape else {
        panic!("the object is not a rectangle");
    };
    assert!(
        (corner_radius - 2.0).abs() < 1e-9,
        "radius is {corner_radius}"
    );
    assert!(!harness.state().corner_radius_open);

    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness.get_by_label("Convert ⏵").click_accesskit();
    harness.run();
    harness
        .get_by_label("Clear corner radius")
        .click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .object(&id)
        .expect("the rectangle disappeared");
    let crate::document::Shape::Rect { corner_radius, .. } = object.shape else {
        panic!("the object is not a rectangle");
    };
    assert!(corner_radius.abs() < 1e-9, "radius is {corner_radius}");
}

#[test]
fn the_edit_menu_selects_the_layer_and_clears_the_selection() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
        .expect("the first rectangle was not added");
    app.editor
        .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
        .expect("the second rectangle was not added");
    app.editor.selection.clear();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Edit").click_accesskit();
    harness.run();
    harness
        .get_by_label("Select all on layer")
        .click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.selection.len(),
        2,
        "the layer objects were not selected"
    );
    harness.get_by_label("Edit").click_accesskit();
    harness.run();
    harness.get_by_label("Select none").click_accesskit();
    harness.run();
    assert!(
        harness.state().editor.selection.is_empty(),
        "the selection was not cleared"
    );
}

#[test]
fn the_arrange_menu_moves_the_selection_to_a_position() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0))
        .expect("the rectangle was not added");
    app.editor.selection.add(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness
        .get_by_label("Move to position...")
        .click_accesskit();
    harness.run();
    let app = harness.state();
    assert!(app.position_open, "the position window did not open");
    assert!((app.position_x - 10.0).abs() < 1e-9);
    assert!((app.position_y - 10.0).abs() < 1e-9);
    assert!(harness.query_by_label("Apply").is_some());
    assert!(harness.query_by_label("Cancel").is_some());
    harness.state_mut().position_x = 25.0;
    harness.run();
    harness.get_by_label("Apply").click_accesskit();
    harness.run();
    let app = harness.state();
    assert!(!app.position_open, "the window stayed open");
    let (min, _) = app
        .editor
        .selected_bounds()
        .expect("the selection disappeared");
    assert!((min.x - 25.0).abs() < 1e-9, "x is {}", min.x);
    assert!((min.y - 10.0).abs() < 1e-9, "y is {}", min.y);
}

#[test]
fn the_arrange_menu_brings_the_selection_forward_one_step() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let first = app
        .editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0))
        .expect("the first rectangle was not added");
    let second = app
        .editor
        .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0))
        .expect("the second rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(first.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Arrange").click_accesskit();
    harness.run();
    harness.get_by_label("Bring forward").click_accesskit();
    harness.run();
    let ids: Vec<String> = harness
        .state()
        .editor
        .document
        .objects
        .iter()
        .map(|object| object.id.clone())
        .collect();
    assert_eq!(
        ids,
        vec![second, first],
        "the order did not change by one step"
    );
}

#[test]
fn toolbar_toggles_and_history_change_the_model() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    let grid = harness.state().editor.canvas.grid_visible;
    harness.get_by_label("Grid").click();
    harness.run();
    assert_ne!(harness.state().editor.canvas.grid_visible, grid);
    harness.get_by_label("Snap").click();
    harness.run();
    assert!(harness.state().editor.snap_enabled);
    harness.get_by_label_contains("Undo").click();
    harness.run();
    assert_eq!(harness.state().editor.document.objects.len(), 0);
    harness.get_by_label_contains("Redo").click();
    harness.run();
    assert_eq!(harness.state().editor.document.objects.len(), 1);
}

#[test]
fn the_export_dialog_and_the_command_palette_open() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command palette...").click();
    harness.run();
    assert!(
        harness.state().palette_open,
        "the View menu did not open the command palette"
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        !harness.state().palette_open,
        "Escape did not close the command palette"
    );
    harness.get_by_label("Export G-code...").click();
    harness.run();
    assert!(
        harness.query_by_label("File name:").is_some(),
        "the export dialog did not open"
    );
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(
        harness.query_by_label("File name:").is_none(),
        "the export dialog did not close"
    );
}

#[test]
fn the_layer_buttons_add_and_remove_a_layer() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    let start = harness.state().editor.document.layers.len();
    harness.get_by_label("+ Layer").click();
    harness.run();
    assert_eq!(
        harness.state().editor.document.layers.len(),
        start + 1,
        "+ Layer did not add a layer"
    );
    let added = harness.state().editor.active_layer_id.clone();
    assert_eq!(
        harness
            .state()
            .editor
            .document
            .layer(&added)
            .map(|layer| layer.name.clone()),
        Some(format!("Layer {}", start + 1)),
        "the new layer is not active"
    );
    harness.get_by_label("- Layer").click();
    harness.run();
    assert_eq!(
        harness.state().editor.document.layers.len(),
        start,
        "- Layer did not remove the active layer"
    );
    assert!(
        harness.state().editor.document.layer(&added).is_none(),
        "the removed layer is still present"
    );
}

#[test]
fn a_layer_mode_assignment_reaches_every_object() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    let combo = harness
        .get_all_by_role(egui::accesskit::Role::ComboBox)
        .next()
        .expect("the layer mode combo is missing");
    combo.click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
        .click();
    harness.run();
    let document = &harness.state().editor.document;
    let operation = document
        .operations
        .iter()
        .find(|operation| operation.op_type == crate::operations::OperationType::Fill)
        .expect("the mode did not create a cut entry");
    assert!(
        document
            .objects_on_layer(&layer)
            .iter()
            .all(|object| object.operation_id.as_deref() == Some(operation.id.as_str())),
        "the mode was not assigned to the layer objects"
    );
    assert_eq!(
        document.layer(&layer).unwrap().operation_id.as_deref(),
        Some(operation.id.as_str()),
        "the layer did not keep its cut entry"
    );
}

#[test]
fn the_layer_switches_change_the_layer_and_the_mode() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let operation = app.editor.add_operation(
        "Mode 1".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    app.editor
        .assign_operation_to_layer(&layer, Some(operation.as_str()));
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Air")
        .click_accesskit();
    harness.run();
    assert!(
        harness
            .state()
            .editor
            .document
            .operations
            .iter()
            .find(|entry| entry.id == operation)
            .expect("the operation is missing")
            .params
            .air_assist,
        "Air did not enable air assist"
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Show")
        .click_accesskit();
    harness.run();
    assert!(
        !harness
            .state()
            .editor
            .document
            .layer(&layer)
            .expect("the layer is missing")
            .visible,
        "Show did not hide the layer"
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Output")
        .click();
    harness.run();
    assert!(
        !harness
            .state()
            .editor
            .document
            .operations
            .iter()
            .find(|entry| entry.id == operation)
            .expect("the operation is missing")
            .enabled,
        "Output did not disable the mode"
    );
}

#[test]
fn the_preferences_window_switches_sections() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Preferences...").click();
    harness.run();
    assert!(
        harness.state().preferences_open,
        "the preferences window did not open"
    );
    for (label, section) in [
        ("Interface", crate::config::preferences::Section::Interface),
        (
            "Drawing and snapping",
            crate::config::preferences::Section::Drawing,
        ),
        (
            "Files and backup",
            crate::config::preferences::Section::Files,
        ),
        ("Shortcuts", crate::config::preferences::Section::Shortcuts),
    ] {
        harness.get_by_label(label).click_accesskit();
        harness.run();
        assert!(
            harness.state().preferences_section == section,
            "the {label} section was not selected"
        );
    }
}

#[test]
fn save_as_suggests_the_project_extension_and_can_be_cancelled() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Save as...").click();
    harness.run();
    let dialog = harness
        .state()
        .dialog
        .as_ref()
        .expect("the save dialog did not open");
    assert_eq!(dialog.mode, FileMode::SaveProject);
    assert!(
        std::path::Path::new(&dialog.file_name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("bwp")),
        "the suggested name is not a project: {}",
        dialog.file_name
    );
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(
        harness.state().dialog.is_none(),
        "Cancel did not close the dialog"
    );
}

#[test]
fn a_new_layer_gets_a_colour_and_a_cut_entry() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("+ Layer").click();
    harness.run();
    let document = &harness.state().editor.document;
    assert_eq!(document.layers.len(), 2, "+ Layer did not add a layer");
    let added = &document.layers[1];
    assert_eq!(
        added.color, "#1e88e5",
        "the new layer reused another colour"
    );
    let operation = document
        .operations
        .iter()
        .find(|operation| operation.params.color == "#1e88e5")
        .expect("the new layer has no cut entry");
    assert_eq!(
        added.operation_id.as_deref(),
        Some(operation.id.as_str()),
        "the new layer is not bound to its cut entry"
    );
    assert_eq!(operation.name, "C00");
}

#[test]
fn the_row_menu_opens_from_the_speeds_cell() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #e53935")
        .click_accesskit();
    harness.run();
    harness
        .get_all_by_label("1000 / 20")
        .next()
        .expect("the speeds cell is missing")
        .click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("Cut settings").is_some(),
        "the row menu did not open from the speeds cell"
    );
}

#[test]
fn deleting_a_layer_removes_its_unused_cut_entry() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("+ Layer").click();
    harness.run();
    assert_eq!(harness.state().editor.document.operations.len(), 1);
    harness.get_by_label("- Layer").click();
    harness.run();
    assert_eq!(
        harness.state().editor.document.layers.len(),
        1,
        "the layer was not deleted"
    );
    assert!(
        harness.state().editor.document.operations.is_empty(),
        "the orphan cut entry survived the layer"
    );
}

#[test]
fn a_cut_entry_used_by_another_layer_survives() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let first = app.editor.active_layer_id.clone();
    let second = app.editor.document.add_layer("Layer 2").id.clone();
    app.editor.active_layer_id = second.clone();
    let operation = app.editor.ensure_operation_for_colour("#1e88e5");
    for layer in [&first, &second] {
        app.editor.document.layer_mut(layer).unwrap().operation_id = Some(operation.clone());
    }
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("- Layer").click();
    harness.run();
    assert!(
        harness.state().editor.document.layer(&first).is_some(),
        "the wrong layer was deleted"
    );
    assert_eq!(
        harness.state().editor.document.operations.len(),
        1,
        "the shared cut entry was deleted"
    );
}

#[test]
fn the_cut_switches_wait_for_a_cut_entry() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    let air = harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Air");
    assert!(
        air.accesskit_node().is_disabled(),
        "Air is clickable without a cut entry"
    );
    let output = harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Output");
    assert!(
        output.accesskit_node().is_disabled(),
        "Output is clickable without a cut entry"
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #1e88e5")
        .click_accesskit();
    harness.run();
    let air = harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Air");
    assert!(
        !air.accesskit_node().is_disabled(),
        "Air stayed disabled after the cut entry was created"
    );
}

#[test]
fn the_row_menu_selects_every_object_of_its_colour() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0));
    app.editor
        .add_rectangle(Point2::new(30.0, 10.0), Point2::new(40.0, 20.0));
    let layer = app.editor.active_layer_id.clone();
    for object in &mut app.editor.document.objects {
        object.color = Some("#e53935".to_string());
    }
    app.editor.document.layer_mut(&layer).unwrap().color = "#e53935".to_string();
    app.editor.selection.clear();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    harness.get_by_label("Select this colour").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.selection.len(),
        2,
        "select this colour missed an object"
    );
}

#[test]
fn the_row_menu_adds_and_edits_the_cut_entry() {
    use egui_kittest::kittest::Queryable as _;

    let app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("Layer Layer 1").is_none(),
        "the row menu repeats the Layer prefix"
    );
    assert!(
        harness.query_by_label("Add cut entry").is_some(),
        "the row menu has no cut entry action"
    );
    harness.get_by_label("Add cut entry").click_accesskit();
    harness.run();
    harness.get_by_label("OK").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.document.operations.len(),
        1,
        "the row menu did not create the cut entry"
    );
    assert!(
        harness
            .state()
            .editor
            .document
            .layer(&layer)
            .expect("the layer is missing")
            .operation_id
            .is_some(),
        "the layer did not keep its cut entry"
    );

    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    for label in ["Speed (mm/min)", "Power (%)", "Passes", "DPI"] {
        assert!(
            harness.query_by_label(label).is_some(),
            "the row menu is missing {label}"
        );
    }
    harness.get_by_label("Cancel").click_accesskit();
    harness.run();
    assert!(
        harness.query_by_label("Speed (mm/min)").is_none(),
        "Cancel did not close the row settings"
    );
}

#[test]
fn the_row_settings_cancel_and_ok_control_the_edit() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #e53935")
        .click_accesskit();
    harness.run();

    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    harness
        .get_all_by_role(egui::accesskit::Role::ComboBox)
        .last()
        .expect("the dialog mode combo is missing")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
        .click();
    harness.run();
    harness.get_by_label("Cancel").click_accesskit();
    harness.run();
    let red = |harness: &egui_kittest::Harness<'static, BeamBurinApp>| {
        harness
            .state()
            .editor
            .document
            .operations
            .iter()
            .find(|entry| entry.params.color == "#e53935")
            .map(|entry| entry.op_type)
    };
    assert_eq!(
        red(&harness),
        Some(crate::operations::OperationType::OutlineCutting),
        "Cancel kept the edit"
    );

    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    harness
        .get_all_by_role(egui::accesskit::Role::ComboBox)
        .last()
        .expect("the dialog mode combo is missing")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
        .click();
    harness.run();
    harness.get_by_label("OK").click_accesskit();
    harness.run();
    assert_eq!(
        red(&harness),
        Some(crate::operations::OperationType::Fill),
        "OK dropped the edit"
    );
    assert!(harness.state_mut().editor.undo().is_some());
    assert_eq!(
        red(&harness),
        Some(crate::operations::OperationType::OutlineCutting),
        "the dialog edit is not undoable"
    );
}

#[test]
fn drawing_after_deleting_the_cut_entry_creates_it_again() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    harness.get_by_label("Delete cut entry").click_accesskit();
    harness.run();
    assert!(
        harness.state().editor.document.operations.is_empty(),
        "the cut entry was not deleted"
    );

    harness
        .state_mut()
        .editor
        .add_rectangle(Point2::new(40.0, 10.0), Point2::new(60.0, 25.0));
    harness.run();
    let document = &harness.state().editor.document;
    assert_eq!(
        document.operations.len(),
        1,
        "drawing did not create the cut entry"
    );
    let entry = &document.operations[0];
    assert_eq!(
        entry.op_type,
        crate::operations::OperationType::OutlineCutting,
        "the new entry does not use the default mode"
    );
    assert_eq!(entry.params.speed, 1000.0);
    assert_eq!(entry.params.power, 20.0);
    assert_eq!(
        document.layer(&layer).unwrap().operation_id.as_deref(),
        Some(entry.id.as_str()),
        "the layer was not bound to the new entry"
    );
    assert!(
        document
            .objects
            .iter()
            .all(|object| object.operation_id.as_deref() == Some(entry.id.as_str())),
        "an object was left without a cut entry"
    );
}

#[test]
fn enter_confirms_the_row_settings() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    assert!(harness.query_by_label("Cancel").is_some());
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(
        harness.query_by_label("Cancel").is_none(),
        "Enter did not confirm the dialog"
    );
}

#[test]
fn the_row_settings_warns_about_a_shared_cut_entry() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let first = app.editor.active_layer_id.clone();
    let second = app.editor.document.add_layer("Layer 2").id.clone();
    let operation = app.editor.ensure_operation_for_colour("#000000");
    for layer in [&first, &second] {
        app.editor.document.layer_mut(layer).unwrap().operation_id = Some(operation.clone());
    }
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Shared with Layer 2")
            .is_some(),
        "the dialog does not say the entry is shared"
    );
}

#[test]
fn the_palette_marks_a_custom_colour() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor.document.layer_mut(&layer).unwrap().color = "#123456".to_string();
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness.query_by_label("Custom colour #123456").is_some(),
        "the palette does not mark the custom colour"
    );
}

#[test]
fn the_row_settings_delete_layer_is_undoable() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor.document.add_layer("Layer 2");
    let second = app.editor.document.layers[1].id.clone();
    app.editor.active_layer_id = second;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 2").click_secondary();
    harness.run();
    harness.get_by_label("Delete layer").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.document.layers.len(),
        1,
        "the layer was not deleted"
    );
    assert!(
        harness.state_mut().editor.undo().is_some(),
        "the dialog delete is not undoable"
    );
    assert_eq!(
        harness.state().editor.document.layers.len(),
        2,
        "undo did not restore the layer"
    );
}

#[test]
fn the_row_menu_opens_the_full_cut_settings() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #e53935")
        .click_accesskit();
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    harness.get_by_label("All settings...").click_accesskit();
    harness.run();
    assert!(
        harness.state().cuts_open,
        "the full cut settings did not open"
    );
    assert!(
        harness.query_by_label("Cut settings").is_some(),
        "the Cuts window has no settings"
    );
}

#[test]
fn the_preview_window_opens_with_playback_controls() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Preview and G-code...").click();
    harness.run();
    assert!(
        harness.state().preview_open,
        "the preview window did not open"
    );
    for label in ["Play", "Stop", "Refresh", "Speed"] {
        assert!(
            harness.query_by_label(label).is_some(),
            "the preview is missing {label}"
        );
    }
}

#[test]
fn exporting_gcode_from_the_dialog_writes_the_file() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("export_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let operation = app.editor.add_operation(
        "Cut".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    app.editor
        .assign_operation_to_layer(&layer, Some(operation.as_str()));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Export G-code...").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.nc");
    assert!(
        path.is_file(),
        "the export did not write {}",
        path.display()
    );
    let text = std::fs::read_to_string(&path).expect("cannot read the exported file");
    assert!(text.contains("G21"), "the export is missing G21");
    assert!(
        harness.state().status.contains("Export G-code"),
        "the export was not reported: {}",
        harness.state().status
    );
}

#[test]
fn importing_an_svg_from_the_dialog_loads_its_objects() {
    use egui_kittest::kittest::Queryable as _;

    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/examples");
    let directory = ui_temp_path("import_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    std::fs::copy(
        assets.join("corpus_shapes.svg"),
        directory.join("drawing.svg"),
    )
    .expect("cannot copy the SVG fixture");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import SVG or DXF...").click();
    harness.run();
    harness
        .get_all_by_label("Open")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Open button is missing")
        .click();
    harness.step();
    wait_for_task(&mut harness);
    assert!(
        !harness.state().editor.document.objects.is_empty(),
        "the import produced no objects"
    );
}

#[test]
fn single_key_tool_shortcuts_change_the_tool() {
    let mut harness = ui_harness(ui_test_app());
    harness.run();
    for (key, tool) in [
        (egui::Key::R, crate::editor::Tool::Rect),
        (egui::Key::E, crate::editor::Tool::Ellipse),
        (egui::Key::L, crate::editor::Tool::Line),
        (egui::Key::V, crate::editor::Tool::Select),
    ] {
        harness.key_press(key);
        harness.run();
        assert_eq!(
            harness.state().editor.tool,
            tool,
            "{key:?} did not select {tool:?}"
        );
    }
}

#[test]
fn delete_removes_the_selected_object() {
    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    assert_eq!(harness.state().editor.document.objects.len(), 1);
    harness.key_press(egui::Key::Delete);
    harness.run();
    assert_eq!(
        harness.state().editor.document.objects.len(),
        0,
        "Delete did not remove the selection"
    );
}

#[test]
fn the_command_palette_runs_the_first_match() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command palette...").click();
    harness.run();
    let before = harness.state().editor.canvas.grid_visible;
    harness
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .last()
        .expect("the palette entry field is missing")
        .type_text("toggle grid");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_ne!(
        harness.state().editor.canvas.grid_visible,
        before,
        "the palette did not run the grid command"
    );
}

#[test]
fn the_palette_closes_the_selected_open_path() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.document.layers[0].id.clone();
    let open = crate::geometry::Path::from_points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false);
    let id = {
        let object = crate::document::Object::new(layer, crate::document::Shape::Path(open));
        let id = object.id.clone();
        app.editor.document.add_object(object);
        id
    };
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    app.palette_open = true;
    app.palette_focus = true;
    app.palette_query.clear();
    let mut harness = ui_harness(app);
    harness.run();
    assert_eq!(harness.state().editor.selection.len(), 1);
    harness
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .last()
        .expect("the palette entry field is missing")
        .type_text("close paths");
    harness.run();
    assert_eq!(
        harness.state().editor.selection.len(),
        1,
        "the selection was lost while typing: {}",
        harness.state().status
    );
    harness.key_press(egui::Key::Enter);
    harness.run();
    let app = harness.state();
    let object = app
        .editor
        .document
        .object(&id)
        .expect("the path disappeared");
    assert!(
        object.shape.to_path().is_closed(),
        "the palette did not close the path: {}",
        app.status
    );
}

#[test]
fn opening_the_palette_keeps_the_selection() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0))
        .expect("the rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command palette...").click();
    harness.run();
    assert!(harness.state().palette_open, "the palette did not open");
    assert_eq!(
        harness.state().editor.selection.len(),
        1,
        "opening the palette cleared the selection: {}",
        harness.state().status
    );
}

#[test]
fn the_image_properties_can_reload_the_file() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("reload_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.editor.selection.clear();
    app.editor.selection.add(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Reload").click_accesskit();
    harness.run();
    assert!(
        harness.state().status.contains("Reloaded the image"),
        "the reload did not run: {}",
        harness.state().status
    );
}

#[test]
fn the_toolbar_opens_the_image_import_dialog() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Import image...").click_accesskit();
    harness.run();
    let app = harness.state();
    let dialog = app.dialog.as_ref().expect("the dialog did not open");
    assert_eq!(dialog.mode, FileMode::ImportImage);
    assert!(
        harness.query_by_label_contains("PNG").is_some(),
        "the image filter hint is missing"
    );
}

#[test]
fn the_draw_menu_inserts_a_barcode() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Draw").click_accesskit();
    harness.run();
    harness.get_by_label("Barcode...").click_accesskit();
    harness.run();
    assert!(
        harness.state().barcode_open,
        "the barcode window did not open"
    );
    harness.get_by_label("Insert").click_accesskit();
    harness.run();
    assert!(
        harness.state().editor.document.objects.len() > 10,
        "the barcode did not create bars"
    );
    assert!(
        !harness.state().barcode_open,
        "the barcode window stayed open"
    );
    assert!(matches!(
        harness.state().editor.document.operations.as_slice(),
        [_, ..]
    ));
    assert!(
        harness
            .state()
            .editor
            .document
            .objects
            .iter()
            .any(|object| object.name == "Barcode text"),
        "the human-readable label is missing"
    );
}

#[test]
fn a_broken_svg_is_rejected_without_touching_the_document() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("bad_import_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    std::fs::write(directory.join("drawing.svg"), "<svg><g>")
        .expect("cannot write the broken fixture");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import SVG or DXF...").click();
    harness.run();
    harness
        .get_all_by_label("Open")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Open button is missing")
        .click();
    harness.step();
    wait_for_task(&mut harness);
    assert!(
        harness.state().editor.document.objects.is_empty(),
        "the broken SVG added objects"
    );
    assert!(
        harness.state().status.contains("Import failed"),
        "the failure was not reported: {}",
        harness.state().status
    );
}

#[test]
fn the_property_plus_moves_the_object() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    let before = harness.state().editor.document.objects[0].transform.tx;
    harness
        .get_all_by_label("+")
        .find(|node| node.rect().min.x > 700.0)
        .expect("the first property plus control is missing")
        .click_accesskit();
    harness.run();
    let after = harness.state().editor.document.objects[0].transform.tx;
    assert!(
        (after - before - 1.0).abs() < 0.001,
        "the X plus moved the object by {}",
        after - before
    );
}

#[test]
fn preview_play_and_stop_change_the_playback_state() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Preview and G-code...").click();
    harness.run();
    harness.get_by_label("Play").click();
    harness.run();
    assert!(
        harness.state().playback_playing,
        "Play did not start the playback"
    );
    harness.get_by_label("Pause").click_accesskit();
    harness.run();
    assert!(
        !harness.state().playback_playing,
        "Pause did not stop the playback"
    );
    harness.get_by_label("Play").click_accesskit();
    harness.run();
    harness.get_by_label("Stop").click();
    harness.run();
    assert!(
        !harness.state().playback_playing,
        "Stop did not end the playback"
    );
    assert_eq!(harness.state().playback_progress, 0.0);
}

#[test]
fn a_preference_checkbox_updates_the_preferences() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Preferences...").click();
    harness.run();
    assert!(
        harness.state().preferences.general.confirm_destructive,
        "confirmations should start enabled"
    );
    harness
        .get_by_label("Confirm before discarding unsaved changes")
        .click_accesskit();
    harness.run();
    assert!(
        !harness.state().preferences.general.confirm_destructive,
        "the checkbox did not change the preference"
    );
    let path = harness.state().preferences_path.clone();
    assert!(path.is_file(), "the preferences were not written to disk");
    let saved = crate::config::preferences::AppPreferences::load_or_default(&path)
        .expect("cannot read the saved preferences");
    assert!(
        !saved.general.confirm_destructive,
        "the saved preferences kept the old value"
    );
}

#[test]
fn the_cuts_window_lists_the_output_options() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Cuts / Layers...").click();
    harness.run();
    assert!(harness.state().cuts_open, "the cuts window did not open");
    for label in [
        "G-code dialect",
        "Decimals",
        "Arcs (G2/G3)",
        "CRLF line endings",
    ] {
        assert!(
            harness.query_by_label(label).is_some(),
            "the cuts window is missing {label}"
        );
    }
}

#[test]
fn the_cuts_window_sets_the_job_origin() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Cuts / Layers...").click();
    harness.run();
    let radios: Vec<_> = harness
        .get_all_by_role(egui::accesskit::Role::RadioButton)
        .collect();
    assert_eq!(radios.len(), 9, "the origin grid is not three by three");
    radios[4].click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().gcode_origin,
        crate::gcode::JobOrigin::Centre,
        "the centre origin was not selected"
    );
}

#[test]
fn the_width_plus_resizes_the_object() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    let before = harness
        .state()
        .editor
        .selected_bounds()
        .expect("the object is not selected");
    let before_width = before.1.x - before.0.x;
    harness
        .get_all_by_label("+")
        .filter(|node| node.rect().min.x > 700.0)
        .nth(2)
        .expect("the width plus control is missing")
        .click_accesskit();
    harness.run();
    let after = harness
        .state()
        .editor
        .selected_bounds()
        .expect("the object is not selected");
    let after_width = after.1.x - after.0.x;
    assert!(
        (after_width - before_width - 1.0).abs() < 0.01,
        "the width plus changed the width by {}",
        after_width - before_width
    );
}

#[test]
fn the_layer_menu_duplicates_a_layer_with_its_objects() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let operation = app.editor.add_operation(
        "Cut".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    app.editor
        .assign_operation_to_layer(&layer, Some(operation.as_str()));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("Duplicate layer").is_some(),
        "the row menu did not open"
    );
    harness.get_by_label("Duplicate layer").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.document.layers.len(),
        2,
        "Duplicate layer did not add a layer"
    );
    assert_eq!(
        harness.state().editor.document.objects.len(),
        2,
        "the copied layer did not copy its objects"
    );
}

#[test]
fn estimate_reports_a_job_for_the_current_document() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let operation = app.editor.add_operation(
        "Cut".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    app.editor
        .assign_operation_to_layer(&layer, Some(operation.as_str()));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Estimate").click_accesskit();
    harness.run();
    let job = harness
        .state()
        .job
        .as_ref()
        .expect("Estimate did not build a job");
    assert!(job.paths > 0, "the job has no paths");
    assert!(job.lines > 0, "the job has no lines");
    assert!(
        harness.query_by_label_contains("Paths:").is_some(),
        "the job report is not shown"
    );
}

#[test]
fn the_cuts_window_toggles_output_options() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Cuts / Layers...").click();
    harness.run();
    assert!(harness.state().gcode_comments);
    harness.get_by_label("Comments").click_accesskit();
    harness.run();
    assert!(!harness.state().gcode_comments, "Comments did not turn off");
    assert!(!harness.state().gcode_arcs);
    harness.get_by_label("Arcs (G2/G3)").click_accesskit();
    harness.run();
    assert!(harness.state().gcode_arcs, "Arcs (G2/G3) did not turn on");
}

#[test]
fn the_property_y_and_height_controls_resize_the_object() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    let before = harness
        .state()
        .editor
        .selected_bounds()
        .expect("no selection");
    let before_height = before.1.y - before.0.y;
    harness
        .get_all_by_label("+")
        .filter(|node| node.rect().min.x > 700.0)
        .nth(1)
        .expect("the Y plus control is missing")
        .click_accesskit();
    harness.run();
    assert!(
        (harness.state().editor.document.objects[0].transform.ty - before.0.y - 1.0).abs() < 0.01,
        "the Y plus did not move the object down"
    );
    harness
        .get_all_by_label("+")
        .filter(|node| node.rect().min.x > 700.0)
        .nth(3)
        .expect("the height plus control is missing")
        .click_accesskit();
    harness.run();
    let after = harness
        .state()
        .editor
        .selected_bounds()
        .expect("no selection");
    let after_height = after.1.y - after.0.y;
    assert!(
        (after_height - before_height - 1.0).abs() < 0.01,
        "the height plus changed the height by {}",
        after_height - before_height
    );
}

#[test]
fn saving_over_an_existing_file_asks_before_replacing() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("replace_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let target = directory.join("untitled.bwp");
    std::fs::write(&target, "keep me").expect("cannot create the existing project");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Save as...").click();
    harness.run();
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Save button is missing")
        .click_accesskit();
    harness.run();
    assert!(
        harness.state().pending_file.is_some(),
        "the replace prompt did not open"
    );
    assert!(
        harness.query_by_label("Replace").is_some(),
        "the Replace button is missing"
    );
    harness.get_by_label("Cancel").click_accesskit();
    harness.run();
    assert!(
        harness.state().pending_file.is_none(),
        "Cancel did not dismiss the replace prompt"
    );
    assert_eq!(
        std::fs::read_to_string(&target).expect("the file disappeared"),
        "keep me",
        "Cancel overwrote the existing file"
    );
}

#[test]
fn the_licenses_window_shows_the_notices() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Help").click();
    harness.run();
    harness.get_by_label("Licenses...").click();
    // The notices are a large text block; a fixed number of steps avoids
    // waiting for a canvas repaint that the modal window keeps requesting.
    harness.run_steps(3);
    assert!(
        harness.state().licenses_open,
        "the licenses window did not open"
    );
    assert!(
        harness
            .query_by_label_contains("Third-party notices")
            .is_some(),
        "the notices are not shown"
    );
    assert!(
        harness.query_by_label_contains("DejaVu Sans").is_some(),
        "the bundled font licence is missing"
    );
}

#[test]
fn a_saved_project_opens_through_the_dialog() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("open_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("untitled.bwp");
    let document = crate::document::Document {
        name: "Loaded project".to_string(),
        ..Default::default()
    };
    crate::document::serialization::save_to_file(&document, &path)
        .expect("cannot write the project fixture");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Open...").click();
    harness.run();
    harness
        .get_all_by_label("Open")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Open button is missing")
        .click_accesskit();
    harness.step();
    wait_for_task(&mut harness);
    assert_eq!(
        harness.state().editor.document.name,
        "Loaded project",
        "the project was not loaded"
    );
    assert_eq!(
        harness.state().current_path.as_deref(),
        Some(path.as_path()),
        "the current path was not set"
    );
}

#[test]
fn the_theme_preference_switches_to_light() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    assert!(
        harness.state().dark_mode,
        "the default theme should be dark"
    );
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Dark mode").click_accesskit();
    harness.run();
    assert!(
        !harness.state().dark_mode,
        "the Dark mode toggle did not switch the live theme"
    );
    let ctx = harness.ctx.clone();
    harness.state_mut().advance(&ctx);
    assert_eq!(
        harness.state().preferences.general.theme,
        "light",
        "the theme preference did not follow the toggle"
    );
    let path = harness.state().preferences_path.clone();
    let saved = crate::config::preferences::AppPreferences::load_or_default(&path)
        .expect("cannot read the saved preferences");
    assert_eq!(
        saved.general.theme, "light",
        "the saved preferences kept the old theme"
    );
}

#[test]
fn save_as_adds_the_project_extension() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("extension_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Save as...").click();
    harness.run();
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("the save dialog did not open")
        .file_name = "plan".to_string();
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Save button is missing")
        .click_accesskit();
    harness.step();
    wait_for_task(&mut harness);
    assert!(
        directory.join("plan.bwp").is_file(),
        "the save dialog did not append .bwp"
    );
}

#[test]
fn saving_clears_the_dirty_marker_and_updates_recent() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("save_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("saved.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    assert!(app.title().ends_with('*'));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 40.0)
        .expect("the Save menu entry is missing")
        .click_accesskit();
    harness.step();
    assert!(path.is_file());
    let state = harness.state();
    assert_eq!(state.saved_snapshot.as_ref(), Some(&state.editor.document));
    assert!(!state.title().ends_with('*'));
    assert_eq!(
        state.preferences.general.recent_projects.first(),
        Some(&path.display().to_string())
    );
}

#[test]
fn the_unsaved_changes_dialog_saves_before_continuing() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("unsaved_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("dirty.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("New").click();
    harness.run();
    assert!(harness.query_by_label("Unsaved changes").is_some());
    assert!(harness.query_all_by_label("Save").next().is_some());
    assert!(harness.query_by_label("Discard").is_some());
    assert!(harness.query_by_label("Cancel").is_some());
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 100.0)
        .expect("the dialog Save button is missing")
        .click_accesskit();
    harness.step();
    assert!(path.is_file(), "Save did not write the project");
    assert_eq!(harness.state().editor.document.objects.len(), 0);
    assert!(harness.state().current_path.is_none());
    assert!(harness.state().confirm.is_none());
}

#[test]
fn recent_projects_respect_the_unsaved_guard() {
    let directory = ui_temp_path("recent_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("recent.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    assert!(app.save());
    app.editor
        .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0));

    app.recent_target = Some(path.clone());
    app.request(PendingAction::OpenRecent);
    assert_eq!(app.confirm, Some(PendingAction::OpenRecent));
    assert_eq!(app.recent_target.as_deref(), Some(path.as_path()));
    app.confirm = None;
    app.recent_target = None;
    assert_eq!(app.editor.document.objects.len(), 2);

    app.saved_snapshot = Some(app.editor.document.clone());
    app.recent_target = Some(path.clone());
    app.request(PendingAction::OpenRecent);
    assert!(app.confirm.is_none());
    assert!(app.recent_target.is_none());
    assert!(app.task.is_some(), "the recent project was not opened");
}

#[test]
fn opening_a_corrupt_project_keeps_the_current_document() {
    let directory = ui_temp_path("corrupt_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("broken.bwp");
    std::fs::write(&path, "{ not a project").expect("cannot write the broken fixture");
    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let before = app.editor.document.clone();

    app.open_path(&path);

    assert_eq!(app.editor.document, before);
    assert!(app.status.starts_with("Open failed"), "{}", app.status);
}

#[test]
fn recovering_a_project_uses_the_backup() {
    let directory = ui_temp_path("recover_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("recovered.bwp");
    let mut first = crate::document::Document {
        name: "From backup".to_string(),
        ..Default::default()
    };
    first.add_object(crate::document::Object::new(
        first.layers[0].id.clone(),
        crate::document::Shape::Rect {
            width: 10.0,
            height: 10.0,
            corner_radius: 0.0,
        },
    ));
    crate::document::serialization::save_to_file_with_backup(&first, &path, true).unwrap();
    let second = crate::document::Document {
        name: "Current".to_string(),
        ..Default::default()
    };
    crate::document::serialization::save_to_file_with_backup(&second, &path, true).unwrap();
    assert!(crate::document::serialization::backup_path(&path).is_file());

    let mut app = ui_test_app();
    app.recover_project(&path);

    assert_eq!(app.editor.document.name, "From backup");
    assert_eq!(app.editor.document.objects.len(), 1);
    assert_eq!(app.current_path.as_deref(), Some(path.as_path()));
    assert!(app.saved_snapshot.is_none());
    assert!(app.status.starts_with("Recovered"), "{}", app.status);
}

#[test]
fn saving_a_project_archive_round_trips() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("archive_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Save project with images...").click();
    harness.run();
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("the archive dialog did not open")
        .file_name = "roundtrip".to_string();
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Save button is missing")
        .click_accesskit();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("roundtrip.bwpz");
    assert!(path.is_file(), "the archive was not written");
    let document = crate::project_archive::read_archive(&path, &directory)
        .expect("the archive could not be read back");
    assert_eq!(document.objects.len(), 1);
}

#[test]
fn the_import_dialog_rejects_an_unknown_extension() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("reject_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import SVG or DXF...").click();
    harness.run();
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("the import dialog did not open")
        .file_name = "notes.txt".to_string();
    harness
        .get_all_by_label("Open")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Open button is missing")
        .click_accesskit();
    harness.run();
    let dialog = harness
        .state()
        .dialog
        .as_ref()
        .expect("the import dialog closed on an invalid name");
    assert!(
        dialog.error.is_some(),
        "the import dialog did not report the extension"
    );
}

#[test]
fn the_recovery_prompt_loads_the_autosaved_draft() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let document = crate::document::Document {
        name: "Recovered draft".to_string(),
        ..Default::default()
    };
    crate::document::serialization::save_recovery(&document, &app.recovery_path)
        .expect("cannot write the recovery fixture");
    app.recovery_prompt_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Open draft").click();
    harness.run();
    assert!(
        !harness.state().recovery_prompt_open,
        "the prompt stayed open"
    );
    assert_eq!(
        harness.state().editor.document.name,
        "Recovered draft",
        "the draft was not loaded"
    );
}

#[test]
fn exporting_svg_from_the_dialog_writes_the_file() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("svg_export_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export SVG...").click();
    harness.run();
    assert!(
        harness.state().export_svg_open,
        "the SVG export options did not open"
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Text as paths")
        .click_accesskit();
    harness.run();
    assert!(
        harness.state().export_svg_text_paths,
        "the text-as-paths switch did not apply"
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Embed images")
        .click_accesskit();
    harness.run();
    assert!(
        harness.state().export_svg_embed_images,
        "the embed-images switch did not apply"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.svg");
    assert!(path.is_file(), "the SVG export did not write the file");
    let text = std::fs::read_to_string(&path).expect("cannot read the SVG");
    assert!(text.contains("<svg"), "the export is not an SVG");
}

#[test]
fn exporting_the_selection_as_svg_crops_the_viewbox() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("svg_selection_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let id = app.editor.document.objects[0].id.clone();
    app.editor.selection.clear();
    app.editor.selection.add(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export selection ⏵").click();
    harness.run();
    harness.get_by_label("As SVG...").click();
    harness.run();
    assert!(
        harness.state().export_svg_selection,
        "the selection area was not preselected"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.svg");
    let text = std::fs::read_to_string(&path).expect("cannot read the SVG");
    assert!(
        text.contains("width=\"20mm\" height=\"15mm\" viewBox=\"0 0 20 15\""),
        "the viewBox does not match the selection: {text}"
    );
}

#[test]
fn exporting_the_selection_as_svg_keeps_the_margin() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("svg_margin_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let id = app.editor.document.objects[0].id.clone();
    app.editor.selection.clear();
    app.editor.selection.add(id);
    app.export_vector_margin_mm = 5.0;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export selection ⏵").click();
    harness.run();
    harness.get_by_label("As SVG...").click();
    harness.run();
    assert_eq!(
        harness.state().export_vector_margin_mm,
        5.0,
        "the margin was not kept"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.svg");
    let text = std::fs::read_to_string(&path).expect("cannot read the SVG");
    assert!(
        text.contains("width=\"30mm\" height=\"25mm\" viewBox=\"0 0 30 25\""),
        "the margin was not applied to the selection: {text}"
    );
}

#[test]
fn exporting_svg_from_the_drawing_area_crops_to_the_content() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("svg_drawing_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    app.editor.selection.clear();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export SVG...").click();
    harness.run();
    harness.get_by_label("Drawing").click();
    harness.run();
    assert!(
        harness.state().export_vector_drawing,
        "the drawing area was not selected"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.svg");
    let text = std::fs::read_to_string(&path).expect("cannot read the SVG");
    assert!(
        text.contains("width=\"20mm\" height=\"15mm\" viewBox=\"0 0 20 15\""),
        "the drawing area does not match the content: {text}"
    );
}

#[test]
fn exporting_svg_from_only_the_active_layer() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("svg_active_layer_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let first = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(15.0, 15.0));
    let second = app.editor.document.add_layer("Second").id.clone();
    app.editor.active_layer_id = second.clone();
    app.editor
        .add_rectangle(Point2::new(20.0, 20.0), Point2::new(30.0, 30.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export SVG...").click();
    harness.run();
    harness.get_by_label("Only active").click();
    harness.run();
    assert_eq!(
        harness.state().export_svg_layer_ids,
        vec![second.clone()],
        "the active-layer choice did not apply"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.svg");
    let text = std::fs::read_to_string(&path).expect("cannot read the SVG");
    assert!(text.contains(&format!("id=\"{second}\"")), "{text}");
    assert!(!text.contains(&format!("id=\"{first}\"")), "{text}");
}

#[test]
fn exporting_the_selection_as_pdf_writes_only_the_selected_object() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("pdf_selection_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(15.0, 12.0));
    app.editor
        .add_rectangle(Point2::new(30.0, 5.0), Point2::new(40.0, 12.0));
    let first = app.editor.document.objects[0].id.clone();
    app.editor.selection.clear();
    app.editor.selection.add(first);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export selection ⏵").click();
    harness.run();
    harness.get_by_label("As PDF...").click();
    harness.run();
    assert!(
        harness.state().export_vector_open,
        "the PDF export options did not open"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.pdf");
    let text = std::fs::read_to_string(&path).expect("cannot read the PDF");
    assert!(
        text.contains("/MediaBox [0 0 28.346457 19.84252]"),
        "the PDF page should match the selection: {text}"
    );
    assert_eq!(
        text.matches("S\n").count(),
        1,
        "the PDF should contain only the selected rectangle"
    );
}

#[test]
fn exporting_text_as_pdf_paths_writes_a_stroked_path() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("pdf_text_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor.add_text(Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export PDF...").click();
    harness.run();
    assert!(
        harness.state().export_vector_open,
        "the PDF export options did not open"
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Text as paths")
        .click_accesskit();
    harness.run();
    assert!(
        harness.state().export_vector_text_paths,
        "the text-as-paths switch did not apply"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.pdf");
    let text = std::fs::read_to_string(&path).expect("cannot read the PDF");
    assert!(
        text.contains(" m\n"),
        "the text outline was not written: {text}"
    );
    assert!(
        text.contains("S\n"),
        "the text outline was not stroked: {text}"
    );
}

#[test]
fn exporting_dxf_from_the_dialog_writes_the_file() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("dxf_export_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export DXF...").click();
    harness.run();
    assert!(
        harness.state().export_dxf_open,
        "the DXF export options did not open"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.dxf");
    assert!(path.is_file(), "the DXF export did not write the file");
    let text = std::fs::read_to_string(&path).expect("cannot read the DXF");
    assert!(text.contains("SECTION"), "the export is not a DXF");
    assert!(text.contains("ENTITIES"), "the DXF has no entities");
}

#[test]
fn exporting_text_as_dxf_paths_writes_polylines() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("dxf_text_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor.add_text(Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export DXF...").click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Text as paths")
        .click_accesskit();
    harness.run();
    assert!(
        harness.state().export_dxf_text_paths,
        "the text-as-paths switch did not apply"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.dxf");
    let text = std::fs::read_to_string(&path).expect("cannot read the DXF");
    assert!(
        text.contains("LWPOLYLINE"),
        "the outlined text was not written: {text}"
    );
}

#[test]
fn the_dialog_can_show_unsupported_files() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("show_all_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    std::fs::write(directory.join("notes.txt"), "not a drawing")
        .expect("cannot write the unsupported file");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import SVG or DXF...").click();
    harness.run();
    assert!(
        harness.query_by_label("notes.txt").is_none(),
        "an unsupported file was listed before Show all files"
    );
    harness.get_by_label("Show all files").click_accesskit();
    harness.run();
    assert!(
        harness.query_by_label("notes.txt").is_some(),
        "Show all files did not list the text file"
    );
}

#[test]
fn importing_a_png_creates_an_image_object() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("image_import_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("drawing.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([220, 40, 40, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Import SVG or DXF...").click();
    harness.run();
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("the import dialog did not open")
        .file_name = "drawing.png".to_string();
    harness
        .get_all_by_label("Open")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Open button is missing")
        .click_accesskit();
    harness.step();
    wait_for_task(&mut harness);
    let document = &harness.state().editor.document;
    assert_eq!(document.objects.len(), 1, "the image was not imported");
    assert!(
        matches!(document.objects[0].shape, crate::document::Shape::Image(_)),
        "the imported object is not an image"
    );
}

#[test]
fn exporting_an_image_from_the_dialog_writes_a_png() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_export_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();
    assert!(
        harness.state().export_image_open,
        "the image export options did not open"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    assert!(path.is_file(), "the image export did not write the file");
    let bytes = std::fs::read(&path).expect("cannot read the PNG");
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "the file is not a PNG"
    );
}

#[test]
fn exporting_the_selection_as_an_image_crops_to_it() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_selection_export_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let id = app.editor.document.objects[0].id.clone();
    app.editor.selection.clear();
    app.editor.selection.add(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export selection ⏵").click();
    harness.run();
    harness.get_by_label("As image...").click();
    harness.run();
    assert!(
        harness.state().export_image_selection,
        "the selection area was not preselected"
    );
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    assert!(path.is_file(), "the image export did not write the file");
    let (width, height) = image::image_dimensions(&path).expect("cannot read the PNG size");
    // 20 x 15 mm at 96 dpi is about 76 x 57 px, not the full 300 x 200 mm page.
    assert!(
        (75..=77).contains(&width) && (56..=58).contains(&height),
        "the PNG is {width} x {height} px instead of the selection size"
    );
}

#[test]
fn the_image_export_options_make_a_transparent_png() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_transparent_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let id = app.editor.document.objects[0].id.clone();
    app.editor.selection.clear();
    app.editor.selection.add(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Transparent")
        .click_accesskit();
    harness.run();
    assert!(harness.state().export_image_transparent);
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    let picture = image::open(&path).expect("cannot read the PNG").to_rgba8();
    assert_eq!(
        picture.get_pixel(0, 0)[3],
        0,
        "the background is not transparent"
    );
}

#[test]
fn the_image_export_options_use_an_explicit_size() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_custom_size_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Custom")
        .click_accesskit();
    harness.run();
    assert!(harness.state().export_image_custom_size);
    harness.state_mut().export_image_width_px = 42;
    harness.state_mut().export_image_height_px = 24;
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    let picture = image::open(&path).expect("cannot read the PNG");
    assert_eq!((picture.width(), picture.height()), (42, 24));
}

#[test]
fn the_image_export_options_pick_a_dpi_preset() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_dpi_preset_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();

    // Custom keeps the free-form field available.
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Resolution")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Custom...")
        .click();
    harness.run();
    assert!(
        harness.state().export_image_dpi_custom,
        "the custom resolution was not selected"
    );
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::SpinButton, "Exact DPI")
            .is_some(),
        "the exact resolution field is missing when custom is selected"
    );

    // The preset sets the value and hides the free-form field again.
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Resolution")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "300 dpi")
        .click();
    harness.run();
    assert!(
        (harness.state().export_image_dpi - 300.0).abs() < f64::EPSILON,
        "the 300 dpi preset did not reach the export options"
    );
    assert!(
        !harness.state().export_image_dpi_custom,
        "the preset left the custom field open"
    );

    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    let (width, height) = image::image_dimensions(&path).expect("cannot read the PNG size");
    // The 300 x 200 mm page at 300 dpi, rounded to whole pixels.
    assert_eq!(
        (width, height),
        (3543, 2362),
        "the PNG is {width} x {height} px instead of 300 dpi"
    );
}

#[test]
fn the_image_export_options_add_a_margin() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_margin_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.editor.document.width_mm = 10.0;
    app.editor.document.height_mm = 10.0;
    app.export_image_dpi = 25.4;
    app.export_image_margin_mm = 1.0;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    let picture = image::open(&path).expect("cannot read the PNG");
    assert_eq!((picture.width(), picture.height()), (12, 12));
}

#[test]
fn the_image_export_options_fit_the_drawing() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("png_drawing_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.export_image_dpi = 10.0;
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let hidden = app.editor.document.add_layer("Hidden").id.clone();
    app.editor.document.layer_mut(&hidden).unwrap().visible = false;
    app.editor.active_layer_id = hidden;
    app.editor
        .add_rectangle(Point2::new(100.0, 100.0), Point2::new(200.0, 180.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();
    harness.get_by_label("Drawing").click();
    harness.run();
    assert!(harness.state().export_image_drawing);
    harness.get_by_label("Export").click();
    harness.run();
    harness.get_by_label("Export").click();
    harness.step();
    wait_for_task(&mut harness);
    let path = directory.join("untitled.png");
    let picture = image::open(&path).expect("cannot read the PNG");
    assert_eq!((picture.width(), picture.height()), (8, 6));
}

#[test]
fn the_command_palette_filters_by_query() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command palette...").click();
    harness.run();
    harness
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .last()
        .expect("the palette entry field is missing")
        .type_text("grid");
    harness.run();
    assert!(
        harness.query_by_label_contains("Toggle grid").is_some(),
        "the palette did not keep the grid command"
    );
}

#[test]
fn a_focused_text_field_blocks_tool_shortcuts() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Command palette...").click();
    harness.run();
    harness.key_press(egui::Key::R);
    harness.run();
    assert_eq!(
        harness.state().editor.tool,
        crate::editor::Tool::Select,
        "a shortcut fired while the palette field had focus"
    );
}

#[test]
fn the_cut_settings_toggle_fill_and_power_options() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let operation = app
        .editor
        .add_operation("Cut".to_string(), crate::operations::OperationType::Fill);
    app.active_operation = Some(operation.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Cuts / Layers...").click();
    harness.run();
    assert!(
        harness
            .state()
            .editor
            .document
            .operations
            .iter()
            .find(|entry| entry.id == operation)
            .expect("the operation is missing")
            .params
            .fill_alternate
    );
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Bi-directional fill")
        .click_accesskit();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Cross-hatch")
        .click_accesskit();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Constant power")
        .click_accesskit();
    harness.run();
    let params = &harness
        .state()
        .editor
        .document
        .operations
        .iter()
        .find(|entry| entry.id == operation)
        .expect("the operation is missing")
        .params;
    assert!(
        !params.fill_alternate,
        "Bi-directional fill did not turn off"
    );
    assert!(params.cross_hatch, "Cross-hatch did not turn on");
    assert!(params.constant_power, "Constant power did not turn on");
}

#[test]
fn the_image_adjust_window_edits_the_settings() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("adjust_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    assert!(
        harness.query_by_label_contains("burned").is_some(),
        "the burn coverage is missing"
    );
    for label in [
        "Target DPI",
        "Image mode",
        "Line interval (mm)",
        "Contrast",
        "Brightness",
        "Negative image",
        "Auto levels",
        "Grey mix",
        "Despeckle",
        "Enhance denoise",
        "Histogram",
    ] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "the image window is missing {label}"
        );
    }
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Negative image")
        .click_accesskit();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "3×3 median")
        .click_accesskit();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Invert display")
        .click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .objects
        .iter()
        .find(|object| object.id == id)
        .expect("the image disappeared");
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    assert!(image.settings.invert, "the negative switch did not apply");
    assert!(
        image.settings.despeckle,
        "the despeckle switch did not apply"
    );
    assert!(
        harness.state().image_invert_display,
        "the invert-display switch did not apply"
    );
}

#[test]
fn the_image_adjust_auto_levels_uses_the_histogram() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("auto_levels_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("gradient.png");
    let mut picture = image::RgbaImage::new(16, 16);
    for (x, _y, pixel) in picture.enumerate_pixels_mut() {
        let value = 10 + x * 230 / 15;
        let value = u8::try_from(value).unwrap_or(255);
        *pixel = image::Rgba([value, value, value, 255]);
    }
    picture.save(&path).expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    harness.get_by_label("Auto levels").click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .objects
        .iter()
        .find(|object| object.id == id)
        .expect("the image disappeared");
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    assert_eq!(image.settings.black_clip, 10);
    assert_eq!(image.settings.white_clip, 240);
}

#[test]
fn the_image_adjust_target_sets_the_working_size_and_interval() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("target_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_target_width_mm = 100.0;
    app.image_target_dpi = 254.0;
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    harness.get_by_label("Apply target").click_accesskit();
    harness.run();
    let object = harness
        .state()
        .editor
        .document
        .objects
        .iter()
        .find(|object| object.id == id)
        .expect("the image disappeared");
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    assert_eq!(image.settings.target_width_px, 1000);
    assert_eq!(image.settings.target_height_px, 1000);
    assert!(
        (image.settings.line_interval_mm - 0.1).abs() < 1e-5,
        "the line interval is {}",
        image.settings.line_interval_mm
    );
}

#[test]
fn the_image_adjust_window_applies_every_preset() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("preset_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    for (label, mode, contrast) in [
        ("Photo", crate::objects::ImageMode::Jarvis, 1.15),
        ("Wood", crate::objects::ImageMode::Stucki, 1.25),
        ("Metal", crate::objects::ImageMode::Atkinson, 1.4),
        ("Acrylic", crate::objects::ImageMode::FloydSteinberg, 1.1),
        ("Newsprint", crate::objects::ImageMode::Newsprint, 1.2),
        ("Sketch", crate::objects::ImageMode::Sketch, 1.3),
    ] {
        harness.get_by_label(label).click_accesskit();
        harness.run();
        let object = harness
            .state()
            .editor
            .document
            .objects
            .iter()
            .find(|object| object.id == id)
            .expect("the image disappeared");
        let crate::document::Shape::Image(image) = &object.shape else {
            panic!("the object is not an image");
        };
        assert_eq!(
            image.settings.mode, mode,
            "the {label} preset did not apply"
        );
        assert!(
            (image.settings.contrast - contrast).abs() < f32::EPSILON,
            "the {label} preset kept contrast {}",
            image.settings.contrast
        );
    }
}

#[test]
fn escape_cancels_the_image_adjustments() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("escape_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust_snapshot = Some(app.editor.document.clone());
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Negative image")
        .click_accesskit();
    harness.run();
    // The dialog applies the settings live, so the document already changed.
    let app = harness.state();
    assert!(image_is_negative(&app.editor.document, &id));
    harness.key_press(egui::Key::Escape);
    harness.run();
    let app = harness.state();
    assert!(app.image_adjust.is_none(), "the window stayed open");
    assert!(
        !image_is_negative(&app.editor.document, &id),
        "escape kept the adjustment"
    );
    assert!(app.image_adjust_snapshot.is_none());
}

#[test]
fn cancel_restores_every_image_touched_by_apply_to_selected() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("cancel_all_images_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let mut document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let layer = document.layers[0].id.clone();
    let second = crate::document::Object::new(layer, document.objects[0].shape.clone());
    let second_id = second.id.clone();
    document.add_object(second);
    let first_id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.editor.selection.add(first_id.clone());
    app.editor.selection.add(second_id.clone());
    app.image_adjust_snapshot = Some(app.editor.document.clone());
    app.image_adjust = Some(first_id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Negative image")
        .click_accesskit();
    harness.run();
    harness
        .get_by_label("Apply to selected images")
        .click_accesskit();
    harness.run();
    let app = harness.state();
    assert!(image_is_negative(&app.editor.document, &first_id));
    assert!(
        image_is_negative(&app.editor.document, &second_id),
        "the second image was not touched"
    );
    harness.get_by_label("Cancel").click_accesskit();
    harness.run();
    let app = harness.state();
    assert!(app.image_adjust.is_none(), "the window stayed open");
    assert!(!image_is_negative(&app.editor.document, &first_id));
    assert!(
        !image_is_negative(&app.editor.document, &second_id),
        "cancel kept the settings on the second image"
    );
}

#[test]
fn the_image_preview_can_zoom() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("zoom_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    harness.get_by_value("Fit").click_accesskit();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "2×")
        .click_accesskit();
    harness.run();
    assert!(
        (harness.state().image_preview_zoom - 2.0).abs() < f32::EPSILON,
        "the preview zoom did not change"
    );
}

#[test]
fn compare_with_original_shows_the_opening_settings_without_losing_the_edit() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("compare_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust_snapshot = Some(app.editor.document.clone());
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    let mode_of = |app: &BeamBurinApp| {
        let object = app
            .editor
            .document
            .object(&id)
            .expect("the image disappeared");
        let crate::document::Shape::Image(image) = &object.shape else {
            panic!("the object is not an image");
        };
        image.settings.mode
    };
    harness.get_by_label("Wood").click_accesskit();
    harness.run();
    assert_eq!(mode_of(harness.state()), crate::objects::ImageMode::Stucki);

    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Compare with original")
        .click_accesskit();
    harness.run();
    assert_eq!(
        mode_of(harness.state()),
        crate::objects::ImageMode::Grayscale,
        "compare did not show the opening settings"
    );
    assert_eq!(
        harness
            .state()
            .image_adjust_edit
            .expect("the edit was lost")
            .mode,
        crate::objects::ImageMode::Stucki
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Compare with original")
        .click_accesskit();
    harness.run();
    assert_eq!(
        mode_of(harness.state()),
        crate::objects::ImageMode::Stucki,
        "the edit did not come back"
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Compare with original")
        .click_accesskit();
    harness.run();
    harness.get_by_label("OK").click_accesskit();
    harness.run();
    let app = harness.state();
    assert!(app.image_adjust.is_none(), "the window stayed open");
    assert_eq!(
        mode_of(app),
        crate::objects::ImageMode::Stucki,
        "closing while comparing lost the edit"
    );
    assert!(app.editor.history.can_undo());
}

#[test]
fn the_image_mask_can_be_cleared_and_cancelled() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("mask_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let mut document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let crop = crate::objects::ImageCrop {
        x: 1,
        y: 1,
        width: 4,
        height: 4,
    };
    let crate::document::Shape::Image(image) = &mut document
        .object_mut(&id)
        .expect("the image is missing")
        .shape
    else {
        panic!("the object is not an image");
    };
    image.crop = Some(crop);
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust_snapshot = Some(app.editor.document.clone());
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    assert!(
        harness.query_by_label("Mask").is_some(),
        "the mask controls are missing"
    );
    harness.get_by_label("Full image").click_accesskit();
    harness.run();
    let crop_of = |app: &BeamBurinApp| {
        let object = app
            .editor
            .document
            .object(&id)
            .expect("the image disappeared");
        let crate::document::Shape::Image(image) = &object.shape else {
            panic!("the object is not an image");
        };
        image.crop
    };
    assert!(
        crop_of(harness.state()).is_none(),
        "Full image kept the mask"
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        crop_of(harness.state()),
        Some(crop),
        "Cancel did not restore the mask"
    );
}

#[test]
fn the_image_colour_mask_toggles_and_cancels() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("colour_mask_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust_snapshot = Some(app.editor.document.clone());
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    let colours_of = |app: &BeamBurinApp| {
        let object = app
            .editor
            .document
            .object(&id)
            .expect("the image disappeared");
        let crate::document::Shape::Image(image) = &object.shape else {
            panic!("the object is not an image");
        };
        image.mask_colours.clone()
    };
    let button = "Mask colour #e53935";
    harness.get_by_label(button).click_accesskit();
    harness.run();
    assert_eq!(
        colours_of(harness.state()),
        vec!["#e53935".to_string()],
        "the mask colour was not selected"
    );
    harness.get_by_label(button).click_accesskit();
    harness.run();
    assert!(
        colours_of(harness.state()).is_empty(),
        "the mask colour was not deselected"
    );
    harness.get_by_label(button).click_accesskit();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        colours_of(harness.state()).is_empty(),
        "Cancel kept the colour mask"
    );
}

#[test]
fn the_mask_tools_apply_invert_and_clear_a_vector_mask() {
    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    let image_object = crate::document::Object::new(
        layer,
        crate::document::Shape::Image(crate::objects::ImageObject::new(
            "photo.png",
            100,
            100,
            96.0,
        )),
    );
    let image_id = image_object.id.clone();
    app.editor.document.add_object(image_object);
    let vector = app
        .editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(20.0, 20.0))
        .expect("the mask rectangle was not added");
    app.editor.selection.clear();
    app.editor.selection.add(image_id.clone());
    app.editor.selection.add(vector.clone());
    app.apply_image_vector_mask(false);
    let image = |app: &BeamBurinApp| {
        let object = app
            .editor
            .document
            .object(&image_id)
            .expect("the image disappeared");
        let crate::document::Shape::Image(image) = &object.shape else {
            panic!("the object is not an image");
        };
        image.clone()
    };
    let masked = image(&app);
    assert_eq!(masked.mask_paths.len(), 1, "the mask path was not stored");
    assert!(masked.mask_paths[0].is_closed());
    assert!(
        app.editor.document.object(&vector).is_none(),
        "the mask shape was not baked in"
    );
    assert!(app.editor.selection.contains(&image_id));
    app.set_image_mask_inverted(true);
    assert!(image(&app).mask_invert, "the mask was not inverted");
    app.clear_image_mask();
    let cleared = image(&app);
    assert!(cleared.mask_paths.is_empty(), "the mask was not cleared");
    assert!(!cleared.mask_invert);
}

#[test]
fn the_text_editor_updates_the_object_and_undoes_once() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let id = app
        .editor
        .add_text(Point2::new(10.0, 20.0))
        .expect("the text was not added");
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    harness.state_mut().open_text_editor();
    harness.run();
    harness.state_mut().text_editor_draft.content = "Hello\nworld".to_string();
    harness.get_by_label("OK").click_accesskit();
    harness.run();
    let content = |app: &BeamBurinApp| {
        let object = app
            .editor
            .document
            .object(&id)
            .expect("the text disappeared");
        let crate::document::Shape::Text(text) = &object.shape else {
            panic!("the object is not text");
        };
        text.content.clone()
    };
    assert_eq!(content(harness.state()), "Hello\nworld");
    harness.state_mut().undo();
    assert_eq!(content(harness.state()), "Text");
}

#[test]
fn the_image_adjust_duplicates_and_deletes_a_preset() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("preset_copy_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    app.selected_image_profile = Some("builtin-photo-wood".to_string());
    let mut harness = ui_harness(app);
    harness.run();
    let before = harness.state().profiles.images.len();
    harness.get_by_label("Duplicate preset").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().profiles.images.len(),
        before + 1,
        "the preset was not duplicated"
    );
    let copy = harness
        .state()
        .profiles
        .images
        .last()
        .expect("no profile was added");
    assert!(!copy.builtin, "the copy is still marked built-in");
    assert!(copy.name.contains("copy"), "the copy kept the old name");
    harness.get_by_label("Delete preset").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().profiles.images.len(),
        before,
        "the copied preset was not deleted"
    );
}

#[test]
fn the_image_adjust_can_save_the_current_settings_as_a_profile() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("save_profile_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id.clone());
    let before = app.profiles.images.len();
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    harness.get_by_label("Wood").click_accesskit();
    harness.run();
    harness.get_by_label("Save as profile").click_accesskit();
    harness.run();
    let app = harness.state();
    assert_eq!(
        app.profiles.images.len(),
        before + 1,
        "the settings were not saved as a profile"
    );
    let profile = app.profiles.images.last().expect("no profile was added");
    assert!(!profile.builtin);
    assert!(profile.name.starts_with("Image profile"));
    assert_eq!(profile.settings.mode, crate::objects::ImageMode::Stucki);
    assert!(
        (profile.settings.contrast - 1.25).abs() < f32::EPSILON,
        "the profile kept contrast {}",
        profile.settings.contrast
    );
    assert_eq!(app.profile_message, "Profiles saved");
}

#[test]
fn the_image_adjust_shows_the_cut_entry_and_the_estimate() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("cut_entry_image_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let mut document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document
        .objects
        .first()
        .expect("the import produced no object")
        .id
        .clone();
    let mut operation = crate::operations::Operation::new(
        "Photo engraving",
        crate::operations::OperationType::ImageProcessing,
    );
    operation.params.speed = 1000.0;
    operation.params.power = 20.0;
    operation.params.passes = 2;
    let operation_id = operation.id.clone();
    document.operations.push(operation);
    document
        .object_mut(&id)
        .expect("the image is missing")
        .operation_id = Some(operation_id);
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    let mut harness = ui_harness(app);
    harness.run();
    open_image_more(&mut harness);
    assert!(
        harness.query_by_label_contains("mm/min").is_some(),
        "the cut entry summary is missing"
    );
    assert!(
        harness.query_by_label_contains("Estimated:").is_some(),
        "the engraving estimate is missing"
    );
}

#[test]
fn compare_operations_lists_entries_and_empty_state() {
    use egui_kittest::kittest::Queryable as _;

    let app = ui_test_app();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Compare operations...").click();
    harness.run();
    assert!(
        harness.query_by_label("Compare operations").is_some(),
        "the compare window did not open"
    );
    assert!(
        harness.query_by_label("No operations yet.").is_some(),
        "the empty state is missing"
    );
    harness.key_press(egui::Key::Escape);
    harness.run();

    let mut app = ui_test_app();
    let fast = app.editor.add_operation(
        "Fast".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    let slow = app.editor.add_operation(
        "Slow".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    if let Some(entry) = app
        .editor
        .document
        .operations
        .iter_mut()
        .find(|entry| entry.id == fast)
    {
        entry.params.speed = 1200.0;
        entry.params.power = 80.0;
        entry.params.passes = 3;
        entry.enabled = false;
    }
    if let Some(entry) = app
        .editor
        .document
        .operations
        .iter_mut()
        .find(|entry| entry.id == slow)
    {
        entry.params.speed = 600.0;
        entry.params.power = 40.0;
        entry.params.passes = 1;
    }
    let objects_before = app.editor.document.objects.len();
    let undo_before = app.editor.history.undo_len();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Compare operations...").click();
    harness.run();
    for label in ["Fast", "Slow", "1200 mm/min", "80 %", "yes", "no"] {
        assert!(
            harness.query_by_label(label).is_some(),
            "the compare table is missing {label}"
        );
    }
    assert_eq!(
        harness.state().editor.document.objects.len(),
        objects_before,
        "comparing changed the document"
    );
    assert_eq!(
        harness.state().editor.history.undo_len(),
        undo_before,
        "comparing recorded an undo step"
    );
}

#[test]
fn the_layer_menu_deletes_an_empty_layer() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let second = app.editor.document.add_layer("Layer 2").id.clone();
    app.editor.active_layer_id = second.clone();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 2").click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("Delete layer").is_some(),
        "the row menu did not open"
    );
    harness.get_by_label("Delete layer").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().editor.document.layers.len(),
        1,
        "the empty layer was not deleted"
    );
    assert!(
        harness.state().editor.document.layer(&second).is_none(),
        "the deleted layer is still present"
    );
}

#[test]
fn the_material_test_and_registration_windows_open() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Material test...").click();
    harness.run();
    assert!(harness.state().material_test_open);
    for label in ["Columns / rows", "Speed range (mm/min)", "Power range (%)"] {
        assert!(
            harness.query_by_label(label).is_some(),
            "the material test is missing {label}"
        );
    }
    harness.key_press(egui::Key::Escape);
    harness.run();

    harness.get_by_label("Operations").click();
    harness.run();
    harness.get_by_label("Registration marks...").click();
    harness.run();
    assert!(harness.state().regmarks_open);
    for label in ["Size (mm)", "Margin (mm)", "Style"] {
        assert!(
            harness.query_by_label(label).is_some(),
            "the registration marks are missing {label}"
        );
    }
}

#[test]
fn registration_marks_reuse_their_layer() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    for _ in 0..2 {
        harness.get_by_label("Operations").click();
        harness.run();
        harness.get_by_label("Registration marks...").click();
        harness.run();
        harness.get_by_label("Add marks").click_accesskit();
        harness.run();
    }
    let layers: Vec<&str> = harness
        .state()
        .editor
        .document
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .collect();
    assert_eq!(
        layers
            .iter()
            .filter(|name| **name == "Registration marks")
            .count(),
        1,
        "a second registration layer was created"
    );
    assert!(
        harness.state().editor.document.objects.len() > 1,
        "the marks were not added"
    );
}

#[test]
fn the_drawing_colour_strip_colours_the_selected_layer() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #e53935")
        .click_accesskit();
    harness.run();
    assert_eq!(
        harness
            .state()
            .editor
            .document
            .layer(&layer)
            .expect("the layer is missing")
            .color,
        "#e53935",
        "the palette did not colour the selected layer"
    );
    let document = &harness.state().editor.document;
    let operation = document
        .operations
        .iter()
        .find(|operation| operation.params.color == "#e53935")
        .expect("the palette did not create a cut entry");
    assert_eq!(
        document.objects[0].operation_id.as_deref(),
        Some(operation.id.as_str()),
        "the object did not adopt the colour's cut entry"
    );
    assert!(
        harness.state().status.contains("new cut entry"),
        "the new cut entry was not reported: {}",
        harness.state().status
    );
}

#[test]
fn the_palette_reuses_an_existing_cut_entry() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let operation = app.editor.add_operation(
        "Red cut".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    if let Some(entry) = app
        .editor
        .document
        .operations
        .iter_mut()
        .find(|entry| entry.id == operation)
    {
        entry.params.color = "#e53935".to_string();
    }
    let layer = app.editor.active_layer_id.clone();
    app.editor.document.layer_mut(&layer).unwrap().color = "#e53935".to_string();
    app.editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(30.0, 25.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #e53935")
        .click_accesskit();
    harness.run();
    let document = &harness.state().editor.document;
    assert_eq!(
        document.operations.len(),
        1,
        "an existing cut entry should be reused"
    );
    assert_eq!(
        document.objects[0].operation_id.as_deref(),
        Some(operation.as_str())
    );
    assert!(
        !harness.state().status.contains("new cut entry"),
        "the reused cut entry was reported as new"
    );
}

#[test]
fn the_palette_creates_a_cut_entry_for_the_active_layer() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    app.editor.selection.clear();
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Drawing colour #1e88e5")
        .click_accesskit();
    harness.run();
    let document = &harness.state().editor.document;
    assert_eq!(
        document.layer(&layer).expect("the layer is missing").color,
        "#1e88e5"
    );
    assert_eq!(
        document.operations.len(),
        1,
        "choosing a colour should create its cut entry"
    );
    assert_eq!(document.operations[0].params.color, "#1e88e5");
}

#[test]
fn the_image_export_dialog_applies_a_saved_preset() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.preferences.image_export_presets.saved.push(
        crate::config::preferences::ImageExportPreset {
            name: "Print".to_string(),
            dpi: 300.0,
            dpi_custom: false,
            transparent: true,
            margin_mm: 3.0,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            custom_size: false,
            width_px: 1000,
            height_px: 1000,
            keep_aspect: true,
            drawing: true,
            selection: false,
            allow_outside_page: true,
        },
    );
    app.editor
        .add_rectangle(Point2::new(5.0, 5.0), Point2::new(25.0, 20.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Export image...").click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Preset")
        .click();
    harness.run();
    harness.get_by_label("Print").click();
    harness.run();
    assert!(
        harness
            .query_by_label("Allow margin outside the page")
            .is_some(),
        "the outside-page checkbox is missing"
    );
    let state = harness.state();
    assert_eq!(state.export_image_dpi, 300.0);
    assert!((state.export_image_margin_mm - 3.0).abs() < f64::EPSILON);
    assert!(
        state.export_image_transparent,
        "transparency was not applied"
    );
    assert!(state.export_image_drawing, "the framing was not applied");
    assert!(
        state.export_image_allow_outside_page,
        "the outside-page flag was not applied"
    );
}

#[test]
fn the_import_preview_reports_conflicts_and_keeps_both() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let existing = crate::config::preferences::ImageExportPreset {
        name: "Same".to_string(),
        dpi: 300.0,
        dpi_custom: false,
        transparent: false,
        margin_mm: 0.0,
        offset_x_mm: 0.0,
        offset_y_mm: 0.0,
        custom_size: false,
        width_px: 100,
        height_px: 100,
        keep_aspect: true,
        drawing: false,
        selection: false,
        allow_outside_page: false,
    };
    app.preferences
        .image_export_presets
        .saved
        .push(existing.clone());
    let mut imported = existing.clone();
    imported.dpi = 600.0;
    let path = ui_temp_path("presets_import.bwp-presets");
    crate::config::presets_file::export_image(
        &crate::config::preferences::ImageExportPresetPrefs {
            saved: vec![imported],
        },
        &path,
    )
    .unwrap();
    let file = crate::config::presets_file::read_file(
        &path,
        crate::config::presets_file::PresetKind::Image,
    )
    .unwrap();
    let _ = std::fs::remove_file(&path);
    app.preset_file_kind = crate::config::presets_file::PresetKind::Image;
    app.pending_preset_import = Some(file);
    app.preset_import_label = "image-presets.bwp-presets".to_string();
    app.preset_import_open = true;
    app.preset_import_error = None;
    app.preset_conflict = crate::config::presets_file::ConflictPolicy::Skip;
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness.query_by_label("Import image presets").is_some(),
        "the import preview did not open"
    );
    assert!(
        harness.query_by_label("Conflicts: Same").is_some(),
        "the conflict list is missing"
    );
    harness.get_by_label("Keep both").click_accesskit();
    harness.run();
    harness.get_by_label("Import").click_accesskit();
    harness.run();
    let preferences = &harness.state().preferences;
    assert_eq!(preferences.image_export_presets.saved.len(), 2);
    assert_eq!(preferences.image_export_presets.saved[1].name, "Same (2)");
    assert!((preferences.image_export_presets.saved[1].dpi - 600.0).abs() < f64::EPSILON);
    assert!(!harness.state().preset_import_open);
}

#[test]
fn the_vector_preset_picker_only_lists_the_open_format() {
    use egui_kittest::kittest::Queryable as _;

    let preset = |name: &str, format: &str| crate::config::preferences::VectorExportPreset {
        name: name.to_string(),
        format: format.to_string(),
        text_as_paths: false,
        arcs: false,
        margin_mm: 0.0,
        dxf_unit: "mm".to_string(),
        embed_images: false,
        area: "page".to_string(),
        layers: Vec::new(),
        allow_outside_page: false,
    };
    let mut app = ui_test_app();
    app.preferences
        .vector_export_presets
        .saved
        .push(preset("Sheet SVG", "svg"));
    app.preferences
        .vector_export_presets
        .saved
        .push(preset("Sheet DXF", "dxf"));
    app.open_export_svg(false);
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Preset")
        .click();
    harness.run();
    assert!(
        harness.query_by_label("Sheet SVG").is_some(),
        "the SVG preset is not offered in the SVG dialog"
    );
    assert!(
        harness.query_by_label("Sheet DXF").is_none(),
        "a DXF preset leaked into the SVG dialog"
    );
}

#[test]
fn the_export_presets_window_saves_image_and_vector_options() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.export_presets_open = true;
    let first_layer = app.editor.document.layers[0].id.clone();
    let second_layer = app.editor.document.add_layer("Layer 2").id.clone();
    app.export_image_dpi = 300.0;
    app.export_image_margin_mm = 4.0;
    app.export_image_custom_size = true;
    app.export_image_keep_aspect = false;
    app.export_image_drawing = false;
    app.export_image_selection = true;
    app.image_export_preset_name = "Photo".to_string();
    app.export_dxf_text_paths = true;
    app.export_dxf_arcs = true;
    app.export_dxf_unit = crate::export::DxfUnit::Inches;
    app.export_vector_margin_mm = 6.0;
    app.export_vector_drawing = true;
    app.vector_export_preset_name = "DXF arcs".to_string();
    app.vector_export_preset_format = "dxf".to_string();
    app.export_dxf_layer_ids = vec![
        first_layer.clone(),
        second_layer.clone(),
        "missing-layer".to_string(),
    ];
    let mut harness = ui_harness(app);
    harness.run();

    harness.get_by_label("Save image options").click_accesskit();
    harness.run();
    harness
        .get_by_label("Save vector options")
        .click_accesskit();
    harness.run();
    {
        let state = harness.state_mut();
        state.export_svg_embed_images = true;
        state.vector_export_preset_name = "SVG embedded".to_string();
        state.vector_export_preset_format = "svg".to_string();
    }
    harness.run();
    harness
        .get_by_label("Save vector options")
        .click_accesskit();
    harness.run();

    let preferences = &harness.state().preferences;
    assert_eq!(
        preferences.image_export_presets.saved.len(),
        1,
        "the image preset was not saved"
    );
    let image = preferences
        .image_export_presets
        .find("Photo")
        .expect("the image preset disappeared");
    assert!((image.dpi - 300.0).abs() < f64::EPSILON);
    assert!((image.margin_mm - 4.0).abs() < f64::EPSILON);
    assert!(!image.keep_aspect, "the aspect link was not saved");
    assert!(!image.drawing, "the image framing was not saved");
    assert!(image.selection, "the image selection framing was not saved");
    let vector = preferences
        .vector_export_presets
        .find("DXF arcs")
        .expect("the vector preset disappeared");
    assert_eq!(vector.format, "dxf");
    assert!(vector.text_as_paths);
    assert!(vector.arcs);
    assert!((vector.margin_mm - 6.0).abs() < f64::EPSILON);
    assert_eq!(vector.dxf_unit, "in");
    assert_eq!(vector.area, "drawing", "the vector framing was not saved");
    assert_eq!(
        vector.layers,
        vec![
            first_layer.clone(),
            second_layer.clone(),
            "missing-layer".to_string()
        ],
        "the vector layer set was not saved"
    );
    let svg = preferences
        .vector_export_presets
        .find("SVG embedded")
        .expect("the SVG preset disappeared");
    assert!(svg.embed_images, "the SVG preset lost the embedding switch");
    let image = image.clone();
    let vector = vector.clone();
    let svg = svg.clone();

    let state = harness.state_mut();
    state.export_image_dpi = 96.0;
    state.export_image_keep_aspect = true;
    state.export_image_drawing = true;
    state.export_image_selection = false;
    state.export_vector_drawing = false;
    state.export_dxf_arcs = false;
    state.export_dxf_unit = crate::export::DxfUnit::Millimetres;
    state.export_vector_margin_mm = 0.0;
    state.export_svg_embed_images = false;
    state.apply_image_export_preset(&image);
    state.apply_vector_export_preset(&vector);
    state.apply_vector_export_preset(&svg);
    assert!(
        state.export_svg_embed_images,
        "the SVG preset embedding switch was not applied"
    );
    assert!((state.export_image_dpi - 300.0).abs() < f64::EPSILON);
    assert!(
        !state.export_image_keep_aspect,
        "the preset aspect link was not applied"
    );
    assert!(
        !state.export_image_drawing,
        "the image drawing framing was not cleared"
    );
    assert!(
        state.export_image_selection,
        "the image selection framing was not applied"
    );
    assert!(
        state.export_vector_drawing,
        "the vector framing was not applied"
    );
    assert!(state.export_dxf_arcs, "the vector preset was not applied");
    assert_eq!(
        state.export_dxf_unit,
        crate::export::DxfUnit::Inches,
        "the preset unit was not applied"
    );
    assert!(
        (state.export_vector_margin_mm - 6.0).abs() < f64::EPSILON,
        "the preset margin was not applied"
    );
    assert_eq!(
        state.export_dxf_layer_ids,
        vec![first_layer.clone(), second_layer.clone()],
        "the preset layer set was not applied or kept a missing layer"
    );
    let mut bare = vector.clone();
    bare.layers.clear();
    state.export_dxf_layer_ids = vec![second_layer.clone()];
    state.apply_vector_export_preset(&bare);
    assert_eq!(
        state.export_dxf_layer_ids,
        vec![second_layer.clone()],
        "a preset without layers replaced the current selection"
    );
    let mut foreign = vector.clone();
    foreign.layers = vec!["only-missing".to_string()];
    state.export_dxf_layer_ids = vec![second_layer.clone()];
    state.apply_vector_export_preset(&foreign);
    assert_eq!(
        state.export_dxf_layer_ids,
        vec![second_layer.clone()],
        "a preset with no matching layer cleared the current selection"
    );
}

#[test]
fn the_export_presets_window_keeps_selection_framing() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.export_presets_open = true;
    app.export_dxf_selection = true;
    app.export_vector_drawing = false;
    app.vector_export_preset_format = "dxf".to_string();
    app.vector_export_preset_name = "Selected".to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_label("Save vector options")
        .click_accesskit();
    harness.run();
    let preset = harness
        .state()
        .preferences
        .vector_export_presets
        .find("Selected")
        .expect("the selection preset disappeared")
        .clone();
    assert_eq!(preset.area, "selection");
    let state = harness.state_mut();
    state.export_dxf_selection = false;
    state.export_vector_drawing = true;
    state.apply_vector_export_preset(&preset);
    assert!(
        state.export_dxf_selection,
        "the selection framing was not applied"
    );
    assert!(
        !state.export_vector_drawing,
        "selection and drawing framing overlapped"
    );
    {
        let state = harness.state_mut();
        state.vector_export_preset_format = "svg".to_string();
        state.vector_export_preset_name = "Selected SVG".to_string();
        state.export_svg_selection = true;
        state.export_vector_drawing = false;
    }
    harness.run();
    harness
        .get_by_label("Save vector options")
        .click_accesskit();
    harness.run();
    let svg = harness
        .state()
        .preferences
        .vector_export_presets
        .find("Selected SVG")
        .expect("the SVG selection preset disappeared")
        .clone();
    assert_eq!(svg.area, "selection");
    let state = harness.state_mut();
    state.export_svg_selection = false;
    state.export_dxf_selection = true;
    state.apply_vector_export_preset(&svg);
    assert!(
        state.export_svg_selection,
        "the SVG selection framing was not applied"
    );
    assert!(
        !state.export_dxf_selection,
        "the DXF selection framing leaked into SVG"
    );
}

#[test]
fn the_image_more_options_are_visible_and_can_be_reopened() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("image_more_panel");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("cannot write the PNG fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the PNG");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness.query_by_label("Burn map").is_some(),
        "the More options panel is hidden when the image window opens"
    );
    harness.get_by_label("More options").click_accesskit();
    harness.run();
    assert!(
        harness.query_by_label("Burn map").is_none(),
        "the More options panel did not collapse"
    );
    harness.get_by_label("More options").click_accesskit();
    harness.run();
    assert!(
        harness.query_by_label("Burn map").is_some(),
        "the More options panel did not reopen"
    );
}

#[test]
fn the_main_dialogs_expose_named_accessibility_nodes() {
    use egui_kittest::kittest::Queryable as _;

    let mut audits: Vec<(&str, Vec<String>)> = Vec::new();

    let mut app = ui_test_app();
    app.open_dialog(FileMode::OpenProject);
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("file dialog", unnamed_interactive(&harness)));
    harness.get_by_label("Path").focus();
    harness.run();
    assert!(
        harness.get_by_label("Path").is_focused(),
        "the path field did not take focus"
    );
    harness.get_by_label("File name:").focus();
    harness.run();
    assert!(
        harness.get_by_label("File name:").is_focused(),
        "the file name field did not take focus"
    );

    let directory = ui_temp_path("a11y_image");
    std::fs::create_dir_all(&directory).expect("temp");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("png");
    let document = crate::import::raster::import_raster(&path).expect("import");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("adjust image", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.open_trace_image(Some(id));
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("trace image", unnamed_interactive(&harness)));
    open_image_more(&mut harness);
    audits.push(("adjust image more", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.open_export_svg(false);
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("export svg", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.export_presets_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("export presets", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.open_export_image(false);
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("export png", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.open_export_dxf(false);
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("export dxf", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.open_export_vector(FileMode::ExportPdf, false);
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("export pdf", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.preview_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("preview", unnamed_interactive(&harness)));

    let mut app = ui_test_app();
    app.cuts_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    audits.push(("cuts", unnamed_interactive(&harness)));

    for (name, unnamed) in audits {
        assert!(
            unnamed.is_empty(),
            "{name} has interactive nodes without an accessible name: {unnamed:?}"
        );
    }

    let mut app = ui_test_app();
    app.status = "Accessibility status".to_string();
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Accessibility status")
            .is_some(),
        "the status bar is not exposed as a named live region"
    );
}

#[test]
fn the_file_list_is_one_focus_stop_with_arrow_navigation() {
    use egui_kittest::kittest::NodeT as _;
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("file_list_focus");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    std::fs::write(directory.join("one.svg"), "<svg/>").expect("cannot write the fixture");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    app.open_dialog(FileMode::OpenProject);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Files").focus();
    harness.run();
    harness.key_press(egui::Key::ArrowDown);
    harness.run();
    assert_eq!(
        harness.get_by_label("File name:").value().as_deref(),
        Some("one.svg"),
        "the arrow key did not select the first file"
    );
    harness.key_press(egui::Key::Tab);
    harness.run();
    let focused = harness
        .root()
        .children_recursive()
        .find(egui_kittest::Node::is_focused)
        .map(|node| {
            let accesskit = node.accesskit_node();
            format!("{:?}/{:?}", accesskit.role(), accesskit.label())
        });
    assert_eq!(
        focused.as_deref(),
        Some("CheckBox/Some(\"Show all files\")"),
        "Tab should leave the list for the next control, not a file row"
    );
}

#[test]
fn the_main_dialogs_keep_a_logical_focus_order() {
    use egui_kittest::kittest::NodeT as _;
    use egui_kittest::kittest::Queryable as _;

    fn focused_label(harness: &egui_kittest::Harness<'static, BeamBurinApp>) -> String {
        harness
            .root()
            .children_recursive()
            .find(egui_kittest::Node::is_focused)
            .and_then(|node| node.accesskit_node().label())
            .unwrap_or_default()
    }

    fn focus_labels(
        harness: &mut egui_kittest::Harness<'static, BeamBurinApp>,
        start: &str,
        steps: usize,
    ) -> Vec<String> {
        harness.get_by_label(start).focus();
        harness.run();
        let mut labels = Vec::new();
        for _ in 0..steps {
            labels.push(focused_label(harness));
            harness.key_press(egui::Key::Tab);
            harness.run();
        }
        labels
    }

    let mut app = ui_test_app();
    app.open_dialog(FileMode::OpenProject);
    let mut harness = ui_harness(app);
    harness.run();
    assert_eq!(
        focus_labels(&mut harness, "Path", 3),
        vec!["Path", "Go", "New folder"],
        "the file dialog does not follow its visual order"
    );

    let mut app = ui_test_app();
    app.export_presets_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Close").focus();
    harness.run();
    harness.key_press(egui::Key::Tab);
    harness.run();
    let after_close = focused_label(&harness);
    assert!(
        ![
            "File",
            "Edit",
            "Draw",
            "Operations",
            "Materials and profiles",
            "Arrange",
            "View",
            "Help",
        ]
        .contains(&after_close.as_str()),
        "Tab left the export presets dialog for the menu bar: {after_close}"
    );

    let mut app = ui_test_app();
    app.cuts_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    assert_eq!(
        focus_labels(&mut harness, "G-code dialect", 3),
        vec!["G-code dialect", "Smooth paths (mm)", "Decimals"],
        "the cuts dialog does not follow its visual order"
    );

    let directory = ui_temp_path("focus_image");
    std::fs::create_dir_all(&directory).expect("temp");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("png");
    let document = crate::import::raster::import_raster(&path).expect("import");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("More options").click_accesskit();
    harness.run();
    assert_eq!(
        focus_labels(&mut harness, "Image mode", 7),
        vec![
            "Image mode",
            "Negative image",
            "Dot mode",
            "Cells per inch",
            "Line interval (mm)",
            "Halftone angle",
            "Contrast"
        ],
        "the image settings do not follow their visual order"
    );
}

#[test]
fn every_window_exposes_named_accessibility_nodes() {
    use egui_kittest::kittest::Queryable as _;

    fn click(harness: &mut egui_kittest::Harness<'static, BeamBurinApp>, label: &str) {
        if harness.query_by_label(label).is_some() {
            harness.get_by_label(label).click_accesskit();
            harness.run();
        }
    }

    fn check(harness: &egui_kittest::Harness<'static, BeamBurinApp>, name: &str) {
        let unnamed = unnamed_interactive(harness);
        assert!(
            unnamed.is_empty(),
            "{name} has interactive nodes without an accessible name: {unnamed:?}"
        );
    }

    fn audit(name: &str, configure: impl FnOnce(&mut BeamBurinApp)) {
        let mut app = ui_test_app();
        configure(&mut app);
        let mut harness = ui_harness(app);
        harness.run();
        let unnamed = unnamed_interactive(&harness);
        assert!(
            unnamed.is_empty(),
            "{name} has interactive nodes without an accessible name: {unnamed:?}"
        );
    }

    use crate::config::preferences::Section;
    for section in Section::ALL {
        audit(&format!("preferences {section:?}"), |app| {
            app.preferences_open = true;
            app.preferences_section = section;
        });
    }

    audit("palette", |app| app.palette_open = true);
    audit("shortcuts", |app| app.help_shortcuts_open = true);
    audit("history", |app| app.history_open = true);
    audit("tour", |app| app.tour_open = true);
    audit("workspaces", |app| app.workspaces_open = true);
    audit("interface presets", |app| app.interface_presets_open = true);
    audit("profiles", |app| app.profiles_open = true);
    audit("machines", |app| app.machines_open = true);
    audit("machine wizard", |app| app.machine_wizard_open = true);
    audit("constraints", |app| app.constraints_open = true);
    audit("recipes", |app| app.recipes_open = true);
    audit("parameters", |app| app.parameters_open = true);
    audit("parameters with entry", |app| {
        app.editor
            .document
            .parameters
            .push(crate::parameters::Parameter::new("feed", "1200"));
        app.parameters_open = true;
    });
    audit("document properties", |app| app.doc_properties_open = true);
    audit("guides", |app| app.guides_open = true);
    audit("operations compare", |app| {
        app.operations_compare_open = true;
    });
    audit("operations compare with entries", |app| {
        app.editor.add_operation(
            "Cut".to_string(),
            crate::operations::OperationType::OutlineCutting,
        );
        app.operations_compare_open = true;
    });
    audit("registration marks", |app| app.regmarks_open = true);
    audit("material test", |app| app.material_test_open = true);
    audit("image test", |app| app.image_test_open = true);
    audit("text editor", |app| app.text_editor_open = true);
    audit("corner radius", |app| app.corner_radius_open = true);
    audit("position", |app| app.position_open = true);
    audit("barcode", |app| app.barcode_open = true);
    audit("skew", |app| app.skew_open = true);
    audit("repeat", |app| app.repeat_open = true);
    audit("nest", |app| app.nest_open = true);
    audit("simplify", |app| app.simplify_open = true);
    audit("offset", |app| app.offset_open = true);
    audit("grid array", |app| app.grid_array_open = true);
    audit("recovery", |app| app.recovery_prompt_open = true);
    audit("assistant", |app| app.assistant_open = true);
    audit("constraints distance", |app| {
        app.constraints_open = true;
        app.constraint_kind_key = "distance".to_string();
    });
    audit("repeat circular", |app| {
        app.repeat_open = true;
        app.repeat_options.mode = crate::editor::RepeatMode::Circular;
    });
    audit("cuts with entry", |app| {
        let operation = app.editor.add_operation(
            "Cut".to_string(),
            crate::operations::OperationType::OutlineCutting,
        );
        app.active_operation = Some(operation);
        app.cuts_open = true;
    });
    audit("row settings", |app| {
        let layer = app.editor.active_layer_id.clone();
        app.row_settings = Some(layer);
    });
    audit("row settings with cut", |app| {
        let layer = app.editor.active_layer_id.clone();
        let operation = app.editor.add_operation(
            "Cut".to_string(),
            crate::operations::OperationType::OutlineCutting,
        );
        app.editor
            .assign_operation_to_layer(&layer, Some(operation.as_str()));
        app.row_settings = Some(layer);
    });
    audit("replace file", |app| {
        app.pending_file = Some((
            FileMode::ExportSvg,
            std::path::PathBuf::from("/tmp/beamburin-audit.svg"),
        ));
    });
    audit("unsaved changes", |app| {
        app.confirm = Some(PendingAction::New);
    });
    audit("file report", |app| {
        app.file_report = Some(crate::report::FileReport::new(
            "Export SVG",
            "/tmp/beamburin-audit.svg",
        ));
        app.report_open = true;
    });
    {
        let mut app = ui_test_app();
        app.task = Some(crate::task::BackgroundTask::spawn("Importing", |_| {
            std::thread::sleep(std::time::Duration::from_millis(750));
            None
        }));
        let mut harness = ui_harness(app);
        harness.step();
        check(&harness, "working");
    }
    audit("external gcode", |app| {
        app.external_gcode = Some((
            std::path::PathBuf::from("/tmp/beamburin-audit.gcode"),
            crate::gcode::external::parse("G0 X0 Y0\n"),
        ));
        app.external_gcode_open = true;
    });

    let mut app = ui_test_app();
    let operation = app.editor.add_operation(
        "Cut".to_string(),
        crate::operations::OperationType::OutlineCutting,
    );
    app.active_operation = Some(operation);
    app.cuts_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_by_label("Expressions (optional)")
        .click_accesskit();
    harness.run();
    let unnamed = unnamed_interactive(&harness);
    assert!(
        unnamed.is_empty(),
        "cuts expressions has interactive nodes without an accessible name: {unnamed:?}"
    );

    let mut app = ui_test_app();
    app.profiles_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    click(&mut harness, "Plywood 3 mm");
    check(&harness, "material profile editor");
    if harness
        .query_by_role_and_label(egui::accesskit::Role::Button, "Outline cut")
        .is_some()
    {
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Outline cut")
            .click_accesskit();
        harness.run();
    }
    check(&harness, "operation profile editor");
    click(&mut harness, "Photo engraving");
    check(&harness, "image profile editor");
    click(&mut harness, "A3 landscape (420 × 297)");
    check(&harness, "project profile editor");
}

#[test]
fn every_visible_pointer_target_meets_the_target_size_rule() {
    use egui_kittest::kittest::NodeT as _;

    fn circle_hits_rect(center: egui::Pos2, radius: f32, rect: egui::Rect) -> bool {
        let closest = egui::pos2(
            center.x.clamp(rect.min.x, rect.max.x),
            center.y.clamp(rect.min.y, rect.max.y),
        );
        center.distance(closest) < radius
    }

    for dark in [true, false] {
        let mut app = ui_test_app();
        app.dark_mode = dark;
        let mut harness = ui_harness(app);
        harness.run();
        let mut targets = Vec::new();
        for node in harness.root().children_recursive() {
            let accesskit = node.accesskit_node();
            let role = accesskit.role();
            let interactive = matches!(
                role,
                egui::accesskit::Role::Button
                    | egui::accesskit::Role::CheckBox
                    | egui::accesskit::Role::ComboBox
                    | egui::accesskit::Role::RadioButton
                    | egui::accesskit::Role::Slider
                    | egui::accesskit::Role::SpinButton
                    | egui::accesskit::Role::TextInput
            );
            if interactive {
                targets.push((role, accesskit.label().unwrap_or_default(), node.rect()));
            }
        }
        for (index, (role, label, rect)) in targets.iter().enumerate() {
            let size_ok = rect.width() >= 23.5 && rect.height() >= 23.5;
            if size_ok {
                continue;
            }
            let center = rect.center();
            let blocked = targets
                .iter()
                .enumerate()
                .any(|(other_index, (_, _, other))| {
                    other_index != index
                        && *other != *rect
                        && circle_hits_rect(center, 12.0, *other)
                });
            assert!(
                !blocked,
                "{role:?} {label:?} is {:.1}x{:.1} and another target lies inside its 24 px circle",
                rect.width(),
                rect.height()
            );
        }
    }
}

#[test]
fn the_context_help_icon_explains_the_panel_on_hover() {
    use egui_kittest::kittest::Queryable as _;

    let topic = crate::ui::help::topic("properties");
    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness
        .get_by_label(&format!("Help for {}", topic.title))
        .hover();
    harness.run();
    assert!(
        harness.query_by_label(topic.text).is_some(),
        "hovering the help icon did not show the panel text"
    );
}

#[test]
fn the_main_windows_offer_context_help() {
    use egui_kittest::kittest::Queryable as _;

    fn check(harness: &mut egui_kittest::Harness<'static, BeamBurinApp>, key: &str) {
        let topic = crate::ui::help::topic(key);
        let label = format!("Help for {}", topic.title);
        assert!(
            harness.query_by_label(&label).is_some(),
            "{key} has no contextual help button"
        );
        harness.get_by_label(&label).click_accesskit();
        harness.run();
        assert!(
            harness.query_by_label(topic.text).is_some(),
            "the {key} help did not open its text"
        );
        harness.key_press(egui::Key::Escape);
        harness.run();
    }

    let app = ui_test_app();
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "layers");
    check(&mut harness, "properties");

    let mut app = ui_test_app();
    app.open_dialog(FileMode::OpenProject);
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "file_dialog");

    let mut app = ui_test_app();
    app.open_export_image(false);
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "export_image");

    let mut app = ui_test_app();
    app.open_export_svg(false);
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "export_vector");

    let mut app = ui_test_app();
    app.open_export_dxf(false);
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "export_vector");

    let mut app = ui_test_app();
    app.open_export_vector(FileMode::ExportPdf, false);
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "export_vector");

    let mut app = ui_test_app();
    app.export_presets_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "export_presets");

    let mut app = ui_test_app();
    app.preview_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "preview");

    let mut app = ui_test_app();
    app.cuts_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "cuts");

    let directory = ui_temp_path("help_image");
    std::fs::create_dir_all(&directory).expect("temp");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("png");
    let document = crate::import::raster::import_raster(&path).expect("import");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    let mut harness = ui_harness(app);
    harness.run();
    check(&mut harness, "image_adjust");
}

#[test]
fn collect_images_uses_the_menu_and_rewrites_paths_with_one_undo() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("collect_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let source = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&source)
        .expect("png");
    let document = crate::import::raster::import_raster(&source).expect("import");
    let project = directory.join("job.bwp");
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.current_path = Some(project.clone());
    let undo_before = app.editor.history.undo_len();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Collect images...").click_accesskit();
    harness.step();
    let state = harness.state();
    let assets = directory.join("job_assets");
    assert!(assets.is_dir(), "the assets folder was not created");
    let copied: Vec<_> = std::fs::read_dir(&assets)
        .expect("read assets")
        .filter_map(Result::ok)
        .collect();
    assert_eq!(copied.len(), 1, "the image was not copied");
    let object = state.editor.document.objects.first().expect("no object");
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    assert!(
        image.path.contains("job_assets"),
        "the path was not rewritten: {}",
        image.path
    );
    assert!(
        std::path::Path::new(&image.path).is_file(),
        "the rewritten path does not exist"
    );
    assert!(
        state.status.contains("Collect images"),
        "unexpected status: {}",
        state.status
    );
    assert_eq!(
        state.editor.history.undo_len(),
        undo_before + 1,
        "collect did not record one undo step"
    );
    assert!(
        state.file_report.is_some(),
        "the collect report was not shown"
    );
}

#[test]
fn collect_images_without_changes_or_on_failure_records_no_undo() {
    let directory = ui_temp_path("collect_empty_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let project = directory.join("job.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(project);
    let undo_before = app.editor.history.undo_len();
    app.collect_images();
    assert_eq!(app.status, "The project has no images");
    assert_eq!(app.editor.history.undo_len(), undo_before);

    // Block the assets directory with a regular file so creation fails.
    let directory = ui_temp_path("collect_blocked_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let source = directory.join("photo.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]))
        .save(&source)
        .expect("png");
    let document = crate::import::raster::import_raster(&source).expect("import");
    let project = directory.join("job.bwp");
    std::fs::write(directory.join("job_assets"), "blocked").expect("blocker");
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.current_path = Some(project);
    let undo_before = app.editor.history.undo_len();
    app.collect_images();
    assert!(
        app.status.starts_with("Collect failed"),
        "unexpected status: {}",
        app.status
    );
    assert_eq!(
        app.editor.history.undo_len(),
        undo_before,
        "a failed collect left an undo step"
    );
}

#[test]
fn document_properties_opens_from_the_menu_and_undoes_once() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Document properties...").click();
    harness.run();
    assert!(
        harness.query_by_label("Document properties").is_some(),
        "the properties window did not open"
    );
    assert!(
        harness.query_all_by_label("Name").next().is_some(),
        "the properties window has no Name field"
    );
    assert!(
        harness.query_all_by_label("Width").next().is_some(),
        "the properties window has no Width field"
    );
    let undo_before = harness.state().editor.history.undo_len();
    harness.state_mut().editor.document.name = "Renamed".to_string();
    harness.state_mut().editor.document.width_mm = 210.0;
    harness.get_by_label("Document properties").focus();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    let state = harness.state();
    assert_eq!(state.editor.document.name, "Renamed");
    assert!(
        (state.editor.document.width_mm - 210.0).abs() < 1e-9,
        "the width edit was lost"
    );
    assert_eq!(
        state.editor.history.undo_len(),
        undo_before + 1,
        "closing with changes did not record one undo step"
    );
    harness.state_mut().undo();
    assert_eq!(harness.state().editor.document.name, "Untitled");

    // Reopen and close without changes: no new undo step.
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Document properties...").click();
    harness.run();
    let undo_before = harness.state().editor.history.undo_len();
    harness.get_by_label("Document properties").focus();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        harness.state().editor.history.undo_len(),
        undo_before,
        "an unchanged close recorded an undo step"
    );
}

#[test]
fn relink_follows_the_properties_button_and_updates_the_path() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("relink_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let old_path = directory.join("old.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&old_path)
        .expect("png");
    let new_path = directory.join("new.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([220, 30, 30, 255]))
        .save(&new_path)
        .expect("png");
    let document = crate::import::raster::import_raster(&old_path).expect("import");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Relink...").click_accesskit();
    harness.run();
    assert_eq!(
        harness.state().relink_target.as_deref(),
        Some(id.as_str()),
        "the relink target was not set"
    );
    assert!(
        harness
            .state()
            .dialog
            .as_ref()
            .is_some_and(|dialog| { dialog.mode == crate::ui::file_dialog::FileMode::RelinkImage }),
        "the relink dialog did not open"
    );
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("dialog missing")
        .file_name = "new.png".to_string();
    harness.get_by_label("Relink").click_accesskit();
    harness.run();
    let state = harness.state();
    let object = state.editor.document.object(&id).expect("image missing");
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    assert!(
        image.path.ends_with("new.png"),
        "the path was not relinked: {}",
        image.path
    );
    assert!(
        state.status.contains("Relinked image"),
        "unexpected status: {}",
        state.status
    );

    // A missing file reports instead of relinking.
    let mut app = ui_test_app();
    app.relink_target = Some(id.clone());
    app.relink_image(&directory.join("gone.png"));
    assert!(app.status.starts_with("Relink failed"), "{}", app.status);
    assert!(app.relink_target.is_none());
}

#[test]
fn moved_project_assets_are_relinked_on_open() {
    let first = ui_temp_path("moved_first");
    std::fs::create_dir_all(&first).expect("cannot create the temporary directory");
    let source = first.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&source)
        .expect("png");
    let document = crate::import::raster::import_raster(&source).expect("import");
    let project = first.join("job.bwp");
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.current_path = Some(project.clone());
    app.collect_images();
    assert!(app.status.contains("Collect images"), "{}", app.status);
    crate::document::serialization::save_to_file(&app.editor.document, &project).expect("save");

    let second = ui_temp_path("moved_second");
    let moved = second.join("first");
    std::fs::create_dir_all(&second).expect("cannot create the temporary directory");
    std::fs::rename(&first, &moved).expect("move");
    assert!(!first.exists());
    let moved_project = moved.join("job.bwp");
    assert!(moved_project.is_file());

    let mut app = ui_test_app();
    app.open_path(&moved_project);
    assert_eq!(app.editor.document.objects.len(), 1);
    let object = &app.editor.document.objects[0];
    let crate::document::Shape::Image(image) = &object.shape else {
        panic!("the object is not an image");
    };
    assert!(
        std::path::Path::new(&image.path).is_file(),
        "the moved image path is broken: {}",
        image.path
    );
    assert!(
        crate::raster::image_dimensions(std::path::Path::new(&image.path)).is_ok(),
        "the moved preview cannot be read"
    );
    let warnings = app
        .file_report
        .as_ref()
        .map(|report| report.warnings.join(" "))
        .unwrap_or_default();
    assert!(
        warnings.contains("Relinked 1 image(s)"),
        "the open did not report the repair: {warnings}"
    );
}

#[test]
fn external_gcode_preview_opens_and_rejects_bad_files() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("gcode_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let good = directory.join("job.nc");
    std::fs::write(&good, "G0 X0 Y0\nG1 X10 Y0 F600\n").expect("nc");
    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Preview external G-code...").click();
    harness.run();
    assert!(
        harness
            .state()
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.mode == crate::ui::file_dialog::FileMode::PreviewGcode),
        "the preview dialog did not open"
    );
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("dialog missing")
        .file_name = "job.nc".to_string();
    harness
        .get_all_by_label("Open")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Open button is missing")
        .click_accesskit();
    harness.run();
    if harness.query_by_label("Replace file?").is_some() {
        harness.get_by_label("Replace").click_accesskit();
        harness.run();
    }
    assert!(
        harness.state().external_gcode_open,
        "the external preview did not open"
    );
    assert!(
        harness.state().status.contains("cut move"),
        "unexpected status: {}",
        harness.state().status
    );
    assert!(harness.query_by_label("External G-code").is_some());

    let mut app = ui_test_app();
    app.preview_external_gcode(&directory.join("missing.nc"));
    assert!(app.status.starts_with("Cannot read"), "{}", app.status);
    assert!(!app.external_gcode_open);
}

#[test]
fn switching_tools_cancels_a_pending_draw_or_sketch() {
    let mut app = ui_test_app();
    app.editor.tool = crate::editor::Tool::Bezier;
    app.pen_nodes.push(crate::geometry::path::Node {
        point: Point2::new(0.0, 0.0),
        handle_in: None,
        handle_out: None,
    });
    app.pen_drag_start = Some(Point2::new(1.0, 1.0));
    let mut harness = ui_harness(app);
    harness.run();
    assert_eq!(harness.state().pen_nodes.len(), 1);
    harness.state_mut().editor.tool = crate::editor::Tool::Pan;
    harness.run();
    assert!(
        harness.state().pen_nodes.is_empty(),
        "pen nodes survived leaving the Bezier tool"
    );
    assert!(
        harness.state().pen_drag_start.is_none(),
        "the pending pen drag survived the tool switch"
    );

    // A line drag started with Line must not continue after switching to Pan.
    let mut app = ui_test_app();
    app.editor.tool = crate::editor::Tool::Line;
    app.drag = Some(crate::app::DragState::Draw {
        tool: crate::editor::Tool::Line,
        start: Point2::new(0.0, 0.0),
        end: Point2::new(5.0, 5.0),
        constrain: false,
    });
    app.editor.tool = crate::editor::Tool::Pan;
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
    app.update_drag(rect, egui::pos2(100.0, 100.0));
    assert!(
        app.drag.is_none(),
        "a stale Draw drag survived the tool switch"
    );

    // A freehand sketch must not continue after leaving Pencil.
    let mut app = ui_test_app();
    app.editor.tool = crate::editor::Tool::Pencil;
    app.drag = Some(crate::app::DragState::Sketch {
        points: vec![Point2::new(0.0, 0.0)],
    });
    app.editor.tool = crate::editor::Tool::Select;
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
    app.update_drag(rect, egui::pos2(100.0, 100.0));
    assert!(app.drag.is_none(), "a stale Sketch survived leaving Pencil");
}

#[test]
fn layer_row_menu_renames_duplicates_and_deletes_without_merge() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("Duplicate layer").is_some(),
        "the row menu has no duplicate action"
    );
    assert!(
        harness.query_by_label("Delete layer").is_some(),
        "the row menu has no delete action"
    );
    assert!(
        harness.query_all_by_label("Merge").next().is_none()
            && harness.query_all_by_label("Merge layers").next().is_none(),
        "a merge action exists but the plan has no merge semantics to test"
    );
    harness.get_by_label("Duplicate layer").click_accesskit();
    harness.run();
    assert_eq!(harness.state().editor.document.layers.len(), 2);
    assert_eq!(harness.state().editor.document.objects.len(), 2);

    // Rename through the row settings, then OK keeps the name.
    harness.get_by_label("Layer 1").click_secondary();
    harness.run();
    let layer_id = harness.state().editor.document.layers[0].id.clone();
    harness
        .state_mut()
        .editor
        .document
        .layer_mut(&layer_id)
        .expect("layer missing")
        .name = "Cutting".to_string();
    harness.get_by_label("OK").click_accesskit();
    harness.run();
    assert_eq!(harness.state().editor.document.layers[0].name, "Cutting");
    assert!(harness.state().editor.history.can_undo());
}

#[test]
fn escape_closes_the_supported_dialogs_without_changing_the_document() {
    use egui_kittest::kittest::Queryable as _;

    for (label, open) in [
        ("Document properties", "Document properties..."),
        ("Registration marks", "Registration marks..."),
        ("Material test", "Material test..."),
    ] {
        let mut app = ui_test_app();
        app.editor
            .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
        let undo_before = app.editor.history.undo_len();
        let mut harness = ui_harness(app);
        harness.run();
        let menu = if label == "Document properties" {
            "File"
        } else {
            "Operations"
        };
        harness.get_by_label(menu).click();
        harness.run();
        harness.get_by_label(open).click();
        harness.run();
        let is_open = match label {
            "Document properties" => harness.state().doc_properties_open,
            "Registration marks" => harness.state().regmarks_open,
            _ => harness.state().material_test_open,
        };
        assert!(is_open, "{label} did not open");
        harness.get_by_label(label).focus();
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        let is_open = match label {
            "Document properties" => harness.state().doc_properties_open,
            "Registration marks" => harness.state().regmarks_open,
            _ => harness.state().material_test_open,
        };
        assert!(!is_open, "{label} ignored Escape");
        assert_eq!(
            harness.state().editor.history.undo_len(),
            undo_before,
            "{label} changed the undo history on Escape"
        );
        assert_eq!(
            harness.state().editor.document.objects.len(),
            1,
            "{label} changed the document on Escape"
        );
    }

    // Export presets has no Escape handler yet: it stays open (documented gap).
    let mut app = ui_test_app();
    app.export_presets_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        harness.query_by_label("Export presets").is_some(),
        "the presets window unexpectedly closed on Escape"
    );
}

#[test]
fn quit_guard_dialog_offers_save_discard_cancel() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("quit_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("dirty.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    app.request(PendingAction::Quit);
    assert_eq!(app.confirm, Some(PendingAction::Quit));
    let mut harness = ui_harness(app);
    harness.run();
    assert!(harness.query_by_label("Unsaved changes").is_some());
    harness.get_by_label("Cancel").click_accesskit();
    harness.run();
    assert!(!harness.state().quit_requested, "Cancel still quits");
    assert_eq!(harness.state().editor.document.objects.len(), 1);

    harness.state_mut().request(PendingAction::Quit);
    harness.run();
    harness.get_by_label("Discard").click_accesskit();
    harness.step();
    assert!(
        harness.state().quit_requested,
        "Discard did not confirm the quit"
    );
}

#[test]
fn quit_guard_save_writes_the_project_then_quits() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("quit_save_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("dirty.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    app.request(PendingAction::Quit);
    let mut harness = ui_harness(app);
    harness.run();
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 100.0)
        .expect("the dialog Save button is missing")
        .click_accesskit();
    harness.step();
    assert!(path.is_file(), "Save did not write the project");
    assert!(
        harness.state().quit_requested,
        "the pending quit did not run after Save"
    );
}

#[test]
fn machine_wizard_creates_or_skips_profile() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.machine_wizard_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness
            .query_by_label("Welcome - machine profile")
            .is_some()
    );
    harness.get_by_label("Skip for now").click_accesskit();
    harness.run();
    assert!(!harness.state().machine_wizard_open);
    assert!(harness.state().machines.first_run_done);

    let mut app = ui_test_app();
    app.machine_wizard_open = true;
    app.machine_editor.name = "D3 Test Machine".to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Create profile").click_accesskit();
    harness.run();
    assert!(!harness.state().machine_wizard_open);
    assert!(
        harness
            .state()
            .machines
            .machines
            .iter()
            .any(|machine| machine.name == "D3 Test Machine"),
        "the wizard did not create the profile"
    );
    assert!(
        harness.state().status.contains("D3 Test Machine"),
        "unexpected status: {}",
        harness.state().status
    );
}

#[test]
fn tour_walks_all_steps_and_finishes() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.tour_open = true;
    app.tour_step = 0;
    let mut harness = ui_harness(app);
    harness.run();
    assert!(harness.query_by_label("Welcome to BeamBurin").is_some());
    for step in 1..=5 {
        assert!(
            harness
                .query_by_label(&format!("Step {step} of 5"))
                .is_some(),
            "missing tour step {step}"
        );
        if step < 5 {
            harness.get_by_label("Next").click_accesskit();
            harness.run();
        }
    }
    harness.get_by_label("Finish").click_accesskit();
    harness.run();
    assert!(!harness.state().tour_open);
    assert!(harness.state().preferences.general.tour_seen);

    let mut app = ui_test_app();
    app.tour_open = true;
    app.tour_step = 2;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Back").click_accesskit();
    harness.run();
    assert_eq!(harness.state().tour_step, 1);
    harness.get_by_label("Skip").click_accesskit();
    harness.run();
    assert!(!harness.state().tour_open);
}

#[test]
fn panels_toggle_with_function_keys() {
    let mut harness = ui_harness(ui_test_app());
    harness.run();
    assert!(harness.state().show_layers_panel);
    assert!(harness.state().show_properties_panel);
    harness.key_press(egui::Key::F9);
    harness.run();
    assert!(!harness.state().show_layers_panel);
    assert!(harness.state().show_properties_panel);
    harness.key_press(egui::Key::F10);
    harness.run();
    assert!(!harness.state().show_properties_panel);
    harness.key_press(egui::Key::F9);
    harness.run();
    assert!(harness.state().show_layers_panel);
}

#[test]
fn nudge_moves_selection_with_and_without_shift() {
    let mut app = ui_test_app();
    let id = app
        .editor
        .add_rectangle(Point2::new(10.0, 10.0), Point2::new(20.0, 20.0))
        .expect("rectangle");
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    let mut harness = ui_harness(app);
    harness.run();
    let (before, _) = harness
        .state()
        .editor
        .document
        .object(&id)
        .unwrap()
        .bounds()
        .unwrap();
    let undo_before = harness.state().editor.history.undo_len();
    harness.key_press(egui::Key::ArrowRight);
    harness.run();
    let (after, _) = harness
        .state()
        .editor
        .document
        .object(&id)
        .unwrap()
        .bounds()
        .unwrap();
    assert!(
        (after.x - before.x - 1.0).abs() < 1e-9,
        "nudge did not move by the base step: {before:?} -> {after:?}"
    );
    assert_eq!(harness.state().editor.history.undo_len(), undo_before + 1);
    harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowRight);
    harness.run();
    let (fine, _) = harness
        .state()
        .editor
        .document
        .object(&id)
        .unwrap()
        .bounds()
        .unwrap();
    assert!(
        (fine.x - after.x - 0.1).abs() < 1e-9,
        "shift-nudge did not move by the fine step: {after:?} -> {fine:?}"
    );
}

#[test]
fn cursor_readout_shows_document_coordinates() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.cursor_doc = Some(Point2::new(12.5, 33.25));
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness.query_by_label_contains("X 12.5").is_some()
            && harness.query_by_label_contains("Y 33.25").is_some(),
        "the cursor readout is missing"
    );

    let mut app = ui_test_app();
    app.cursor_doc = None;
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness.query_by_label("X --  Y -- mm").is_some(),
        "the empty cursor readout is missing"
    );
}

#[test]
fn theme_toggle_persists_across_save_and_reload() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    assert!(harness.state().dark_mode);
    harness.get_by_label("View").click();
    harness.run();
    harness.get_by_label("Dark mode").click_accesskit();
    harness.run();
    assert!(!harness.state().dark_mode);
    let path = harness.state().preferences_path.clone();
    let ctx = harness.ctx.clone();
    harness.state_mut().advance(&ctx);
    let saved = crate::config::preferences::AppPreferences::load_or_default(&path)
        .expect("cannot read the saved preferences");
    assert_eq!(saved.general.theme, "light");
    drop(harness);
    let reloaded = crate::config::preferences::AppPreferences::load_or_default(&path)
        .expect("cannot reload the saved preferences");
    assert_eq!(reloaded.general.theme, "light");
}

#[test]
fn autosave_writes_recovery_only_when_dirty_and_due() {
    let mut app = ui_test_app();
    let recovery = app.recovery_path.clone();
    let _ = std::fs::remove_file(&recovery);
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(5.0, 5.0));
    app.last_autosave = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(31))
        .unwrap();
    let mut harness = ui_harness(app);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().autosave(&ctx);
    assert!(
        recovery.is_file(),
        "a dirty document past the interval was not autosaved"
    );

    let mut app = ui_test_app();
    let recovery = app.recovery_path.clone();
    let _ = std::fs::remove_file(&recovery);
    app.last_autosave = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(31))
        .unwrap();
    let mut harness = ui_harness(app);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().autosave(&ctx);
    assert!(
        !recovery.exists(),
        "a clean document must not write a recovery file"
    );
}

#[test]
fn corrupt_preferences_fall_back_to_defaults() {
    let directory = ui_temp_path("prefs_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("preferences.json");
    std::fs::write(&path, "{ not json").expect("cannot write the broken fixture");
    assert!(
        crate::config::preferences::AppPreferences::load_or_default(&path).is_err(),
        "a corrupt file must not load"
    );
    let fallbacked =
        crate::config::preferences::AppPreferences::load_or_default(&path).unwrap_or_default();
    assert_eq!(fallbacked.general.theme, "dark");

    let mut prefs = crate::config::preferences::AppPreferences::default();
    prefs.general.theme = "light".to_string();
    prefs.save(&path).expect("cannot save preferences");
    let reloaded = crate::config::preferences::AppPreferences::load_or_default(&path)
        .expect("cannot reload preferences");
    assert_eq!(reloaded.general.theme, "light");
}

#[test]
fn task_window_cancel_discards_the_result() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    app.task = Some(crate::task::BackgroundTask::spawn("Importing", |_| {
        std::thread::sleep(std::time::Duration::from_millis(750));
        None
    }));
    let mut harness = ui_harness(app);
    harness.step();
    assert!(harness.query_by_label("Working").is_some());
    harness.get_by_label("Cancel").click_accesskit();
    harness.step();
    assert!(harness.state().task.is_none());
    assert!(
        harness.state().status.contains("Cancelled"),
        "unexpected status: {}",
        harness.state().status
    );
}

#[test]
fn paste_from_clipboard_falls_back_without_a_system_clipboard() {
    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let id = app.editor.document.objects[0].id.clone();
    app.editor.selection.clear();
    app.editor.selection.add(id);
    app.clipboard = app.editor.copy_selection();
    let before = app.editor.document.objects.len();
    app.paste_from_clipboard();
    assert!(
        app.editor.document.objects.len() >= before,
        "internal paste lost objects"
    );
    assert!(app.editor.document.validate().is_ok());

    let mut app = ui_test_app();
    app.clipboard.clear();
    let before = app.editor.document.objects.len();
    app.paste_from_clipboard();
    assert!(app.editor.document.validate().is_ok());
    assert!(
        app.editor.document.objects.len() <= before + 1,
        "an empty paste created unexpected objects"
    );
}

#[test]
fn merge_imported_reassigns_layers_and_undoes() {
    let mut app = ui_test_app();
    let active = app.editor.active_layer_id.clone();
    let other = app.editor.document.add_layer("Other").id.clone();
    let mut foreign = crate::document::Document::default();
    let mut object = crate::document::Object::new(
        other,
        crate::document::Shape::Rect {
            width: 5.0,
            height: 5.0,
            corner_radius: 0.0,
        },
    );
    object.operation_id = Some("some-op".to_string());
    foreign.add_object(object);
    let before = app.editor.document.objects.len();
    app.merge_imported(foreign, "Paste SVG");
    assert_eq!(app.editor.document.objects.len(), before + 1);
    let pasted = app.editor.document.objects.last().unwrap();
    assert_eq!(pasted.layer_id, active);
    assert!(pasted.operation_id.is_none());
    app.editor.undo();
    assert_eq!(app.editor.document.objects.len(), before);
}

#[test]
fn canvas_pan_moves_the_view_and_toolbar_zoom_works() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let (x0, y0) = (app.editor.canvas.pan_x, app.editor.canvas.pan_y);
    app.editor.canvas.pan(40.0, -25.0);
    assert_eq!(app.editor.canvas.pan_x, x0 + 40.0);
    assert_eq!(app.editor.canvas.pan_y, y0 - 25.0);
    app.editor.canvas.reset_pan();
    assert_eq!(app.editor.canvas.pan_x, 0.0);

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    let zoom_before = harness.state().editor.canvas.zoom;
    harness.get_by_label("+").click();
    harness.run();
    assert!(
        harness.state().editor.canvas.zoom > zoom_before,
        "toolbar zoom-in did nothing"
    );
    harness.get_by_label("-").click();
    harness.run();
    assert!(
        (harness.state().editor.canvas.zoom - zoom_before).abs() < 1e-9,
        "toolbar zoom-out did not restore the zoom"
    );
}

#[test]
fn project_and_prefs_round_trip_across_instances() {
    let directory = ui_temp_path("roundtrip_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let project = directory.join("job.bwp");
    let mut app = ui_test_app();
    app.editor.document.name = "Round trip".to_string();
    app.editor
        .add_rectangle(Point2::new(1.0, 2.0), Point2::new(11.0, 12.0));
    crate::document::serialization::save_to_file(&app.editor.document, &project)
        .expect("cannot save the project");
    app.preferences.general.theme = "light".to_string();
    let prefs_path = directory.join("preferences.json");
    app.preferences
        .save(&prefs_path)
        .expect("cannot save prefs");

    let mut reopened = ui_test_app();
    reopened.open_path(&project);
    assert_eq!(reopened.editor.document.name, "Round trip");
    assert_eq!(reopened.editor.document.objects.len(), 1);
    let reloaded = crate::config::preferences::AppPreferences::load_or_default(&prefs_path)
        .expect("cannot reload prefs");
    assert_eq!(reloaded.general.theme, "light");

    let missing = directory.join("gone.bwp");
    let mut app = ui_test_app();
    let before = app.editor.document.clone();
    app.open_path(&missing);
    assert_eq!(app.editor.document, before);
    assert!(app.status.starts_with("Open failed"), "{}", app.status);
}

#[test]
fn keyboard_tab_moves_focus_in_material_test() {
    fn labels(
        harness: &mut egui_kittest::Harness<'static, BeamBurinApp>,
        steps: usize,
    ) -> Vec<String> {
        use egui_kittest::kittest::NodeT as _;
        let mut seen = Vec::new();
        for _ in 0..steps {
            harness.key_press(egui::Key::Tab);
            harness.run();
            let focused = harness
                .root()
                .children_recursive()
                .find_map(|node| {
                    let accesskit = node.accesskit_node();
                    accesskit
                        .is_focused()
                        .then(|| accesskit.label().unwrap_or_default())
                })
                .unwrap_or_default();
            seen.push(focused);
        }
        seen
    }

    let mut app = ui_test_app();
    app.material_test_open = true;
    let mut harness = ui_harness(app);
    harness.run();
    let seen = labels(&mut harness, 6);
    assert!(
        seen.iter().any(|label| !label.is_empty()),
        "Tab never reached a labelled widget: {seen:?}"
    );
}

/// Drag the primary pointer from `from` to `to`, one frame per step.
fn drag_pointer(
    harness: &mut egui_kittest::Harness<'static, BeamBurinApp>,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    harness.event(egui::Event::PointerMoved(from));
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.event(egui::Event::PointerMoved(to));
    harness.step();
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
}

#[test]
fn the_wheel_zooms_in_small_steps() {
    let mut harness = ui_harness(ui_test_app());
    harness.run();
    let centre = harness.state().canvas_rect.center();
    harness.event(egui::Event::PointerMoved(centre));
    harness.step();
    let before = harness.state().editor.canvas.zoom;
    // One small wheel event, the size of a trackpad nudge.
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 6.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.step();
    let after = harness.state().editor.canvas.zoom;
    assert!(after > before, "the wheel did not zoom in");
    let ratio = after / before;
    assert!(
        ratio < 1.03,
        "one wheel event jumped the zoom by {:.1}%",
        (ratio - 1.0) * 100.0
    );
    // Scrolling back undoes it.
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -6.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.step();
    let back = harness.state().editor.canvas.zoom;
    assert!(
        (back - before).abs() < before * 0.02,
        "the wheel zoom is not symmetric: {before} -> {after} -> {back}"
    );
}

#[test]
fn the_toolbar_zoom_readout_does_not_shift_the_controls() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = ui_harness(ui_test_app());
    harness.run();
    harness.state_mut().editor.canvas.set_zoom_percent(10.0);
    harness.step();
    let narrow = harness.get_by_label("Fit").rect().min.x;
    harness.state_mut().editor.canvas.set_zoom_percent(400.0);
    harness.step();
    let wide = harness.get_by_label("Fit").rect().min.x;
    assert!(
        (narrow - wide).abs() < 0.5,
        "the toolbar shifts with the zoom digits: {narrow} -> {wide}"
    );
}

#[test]
fn the_docked_panels_can_be_stretched() {
    let mut harness = ui_harness(ui_test_app());
    harness.run();
    let edge = harness.state().canvas_rect.min.x;
    let y = harness.state().canvas_rect.center().y;
    // The Layers dock used to be locked; its edge is the canvas' left border.
    drag_pointer(
        &mut harness,
        egui::pos2(edge - 2.0, y),
        egui::pos2(edge + 78.0, y),
    );
    let wider = harness.state().canvas_rect.min.x;
    assert!(
        wider > edge + 40.0,
        "the Layers dock did not stretch: {edge} -> {wider}"
    );
    // And it can be pulled back in.
    let edge = wider;
    drag_pointer(
        &mut harness,
        egui::pos2(edge - 2.0, y),
        egui::pos2(edge - 58.0, y),
    );
    let narrower = harness.state().canvas_rect.min.x;
    assert!(
        narrower < edge - 20.0,
        "the Layers dock did not shrink again: {edge} -> {narrower}"
    );
}

#[test]
fn the_trace_dialog_creates_centreline_paths() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("trace_dialog");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("stroke.png");
    let mut picture = image::RgbImage::new(40, 40);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let stroke = (10..30).contains(&x) && (18..22).contains(&y);
        *pixel = if stroke {
            image::Rgb([0, 0, 0])
        } else {
            image::Rgb([255, 255, 255])
        };
    }
    picture.save(&path).expect("cannot write the fixture");

    let document = crate::import::raster::import_raster(&path).expect("cannot import the image");
    let image_id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.open_trace_image(Some(image_id.clone()));
    let mut harness = ui_harness(app);
    harness.run();
    assert!(harness.query_by_label("Trace image").is_some());
    harness.get_by_label("Centerline").click_accesskit();
    harness.run();
    harness.get_by_label("Trace").click_accesskit();
    harness.run();
    assert!(!harness.state().trace_open, "the dialog stayed open");
    let traced: Vec<_> = harness
        .state()
        .editor
        .document
        .objects
        .iter()
        .filter(|object| object.id != image_id)
        .collect();
    assert_ne!(traced.len(), 0, "the trace created no paths");
    assert!(
        traced.iter().all(|object| !object.shape.to_path().closed),
        "a centreline trace produced closed outlines"
    );
    assert!(
        harness.state().status.contains("centre"),
        "unexpected status: {}",
        harness.state().status
    );
}

#[test]
fn the_trace_dialog_honours_the_smoothing_switch() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("trace_dialog_smooth");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("ring.png");
    let mut picture = image::RgbImage::new(48, 48);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let dx = f64::from(x) - 24.0;
        let dy = f64::from(y) - 24.0;
        let radius = dx.hypot(dy);
        let ring = (10.0..20.0).contains(&radius);
        *pixel = if ring {
            image::Rgb([0, 0, 0])
        } else {
            image::Rgb([255, 255, 255])
        };
    }
    picture.save(&path).expect("cannot write the fixture");

    let document = crate::import::raster::import_raster(&path).expect("cannot import the image");
    let image_id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.open_trace_image(Some(image_id.clone()));
    app.trace_options.smooth = false;
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Trace").click_accesskit();
    harness.run();
    let straight: Vec<_> = harness
        .state()
        .editor
        .document
        .objects
        .iter()
        .filter(|object| object.id != image_id)
        .collect();
    assert_ne!(straight.len(), 0, "the straight trace created no paths");
    assert!(
        straight.iter().all(|object| object
            .shape
            .to_path()
            .segments
            .iter()
            .all(|segment| matches!(segment, crate::geometry::path::Segment::Line { .. }))),
        "straight tracing still produced curves"
    );
}

#[test]
fn the_image_dialog_exposes_the_halftone_cells_control() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("cells_control");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("photo.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([30, 120, 220, 255]))
        .save(&path)
        .expect("png");
    let document = crate::import::raster::import_raster(&path).expect("import");
    let id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.image_adjust = Some(id);
    let mut harness = ui_harness(app);
    harness.run();
    assert!(
        harness.query_by_label("Cells per inch").is_some(),
        "the halftone resolution control is missing"
    );
    assert!(
        harness.query_by_label("Line interval (mm)").is_some(),
        "the line interval control is missing"
    );
}

#[test]
fn tracing_a_blank_image_reports_and_keeps_the_dialog_open() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("trace_blank");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("blank.png");
    image::RgbImage::from_pixel(16, 16, image::Rgb([255, 255, 255]))
        .save(&path)
        .expect("cannot write the fixture");
    let document = crate::import::raster::import_raster(&path).expect("cannot import the image");
    let image_id = document.objects[0].id.clone();
    let mut app = ui_test_app();
    app.editor.set_document(document);
    app.open_trace_image(Some(image_id));
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("Trace").click_accesskit();
    harness.run();
    assert!(
        harness.state().trace_open,
        "the dialog closed after an empty trace"
    );
    assert!(
        harness.state().status.contains("no burnable"),
        "unexpected status: {}",
        harness.state().status
    );
    assert_eq!(harness.state().editor.document.objects.len(), 1);
}

#[test]
fn node_edit_toolbar_exposes_existing_node_operations() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = ui_test_app();
    let layer = app.editor.active_layer_id.clone();
    let path = crate::geometry::Path::from_points(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0)], false);
    let object = crate::document::Object::new(layer, crate::document::Shape::Path(path));
    let id = object.id.clone();
    app.editor.document.objects.push(object);
    app.editor.selection.clear();
    app.editor.selection.add(id.clone());
    app.editor.begin_node_edit(&id).expect("enter node editing");

    let mut harness = ui_harness(app);
    harness.run();

    for label in [
        "Corner",
        "Smooth",
        "Delete node",
        "Align handles",
        "Open path",
        "Split node",
        "Extend path",
        "Simplify...",
        "Exit nodes",
    ] {
        assert!(
            harness.query_all_by_label(label).count() > 0,
            "missing node toolbar control {label}"
        );
    }

    // "Exit nodes" is unique to the contextual toolbar.
    harness.get_by_label("Exit nodes").click_accesskit();
    harness.run();
    assert!(
        !harness.state().editor.is_editing_nodes(),
        "exit button should leave node editing"
    );
}

// Helpers for the data-safety cases and for driving real cut widgets.
fn set_spin_value(harness: &egui_kittest::Harness<'static, BeamBurinApp>, label: &str, value: f64) {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    let node = harness.get_by_role_and_label(egui::accesskit::Role::SpinButton, label);
    let (target_node, target_tree) = node.accesskit_node().locate();
    harness.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(value)),
            target_node,
            target_tree,
        },
    ));
}

fn cut_settings_app() -> (BeamBurinApp, String) {
    let mut app = ui_test_app();
    let operation =
        crate::operations::Operation::new("Cut", crate::operations::OperationType::OutlineCutting);
    let operation_id = operation.id.clone();
    app.editor.document.operations.push(operation);
    let object = crate::document::Object::new(
        app.editor.document.layers[0].id.clone(),
        crate::document::Shape::Path(crate::geometry::Path::from_points(
            &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
            true,
        )),
    );
    let object_id = object.id.clone();
    app.editor.document.add_object(object);
    app.editor
        .document
        .assign_operation(&object_id, Some(operation_id.clone()));
    app.cuts_open = true;
    app.active_operation = Some(operation_id.clone());
    (app, operation_id)
}

fn operation_params(app: &BeamBurinApp, id: &str) -> crate::operations::OperationParams {
    app.editor
        .document
        .operations
        .iter()
        .find(|operation| operation.id == id)
        .expect("the cut operation disappeared")
        .params
        .clone()
}

#[test]
fn new_project_guard_cancel_and_discard_keep_the_old_file() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("new_guard_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("dirty.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();

    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("New").click();
    harness.run();
    assert!(harness.query_by_label("Unsaved changes").is_some());
    let dirty = harness.state().editor.document.clone();
    harness.get_by_label("Cancel").click_accesskit();
    harness.run();
    assert_eq!(harness.state().editor.document, dirty);
    assert_eq!(
        harness.state().current_path.as_deref(),
        Some(path.as_path())
    );
    assert!(harness.state().confirm.is_none());
    assert!(!path.exists(), "Cancel wrote the unsaved project");

    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("New").click();
    harness.run();
    harness.get_by_label("Discard").click_accesskit();
    harness.step();
    harness.run();
    assert!(
        harness.state().editor.document.objects.is_empty(),
        "Discard kept the old objects"
    );
    assert!(harness.state().current_path.is_none());
    assert!(!path.exists(), "Discard wrote the unsaved project");
}

#[test]
fn save_as_writes_a_new_path_keeps_the_original_and_updates_the_title() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("save_as_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let original = directory.join("original.bwp");
    let renamed = directory.join("renamed.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(original.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    crate::document::serialization::save_to_file(&app.editor.document, &original)
        .expect("cannot write the original project");
    app.saved_snapshot = Some(app.editor.document.clone());
    let original_bytes = std::fs::read(&original).expect("cannot read the original project");
    app.editor
        .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();

    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Save as...").click();
    harness.run();
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("the save dialog did not open")
        .file_name = "renamed.bwp".to_string();
    harness
        .get_all_by_label("Save")
        .find(|node| node.rect().min.y > 90.0)
        .expect("the dialog Save button is missing")
        .click_accesskit();
    harness.step();
    wait_for_task(&mut harness);

    assert!(renamed.is_file(), "Save as did not write the new path");
    assert_eq!(
        std::fs::read(&original).expect("cannot reread the original project"),
        original_bytes,
        "Save as changed the old file"
    );
    let state = harness.state();
    assert_eq!(state.current_path.as_deref(), Some(renamed.as_path()));
    assert!(state.title().starts_with("renamed.bwp"));
    assert!(
        !state.title().ends_with('*'),
        "Save as left the title dirty"
    );
    assert!(state.status.starts_with("Saved"), "{}", state.status);
}

#[test]
fn recent_projects_menu_reopens_the_saved_project() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("recent_menu_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("recent.bwp");
    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    crate::document::serialization::save_to_file(&app.editor.document, &path)
        .expect("cannot write the project fixture");
    app.saved_snapshot = Some(app.editor.document.clone());
    app.preferences
        .general
        .recent_projects
        .insert(0, path.display().to_string());
    app.editor
        .add_rectangle(Point2::new(20.0, 0.0), Point2::new(30.0, 10.0));
    let mut harness = ui_harness(app);
    harness.run();

    harness.get_by_label("File").click();
    harness.run();
    harness
        .query_by_label_contains("Recent projects")
        .expect("the Recent projects submenu is missing")
        .click();
    harness.run();
    harness.get_by_label("recent.bwp").click_accesskit();
    harness.run();
    harness.get_by_label("Discard").click_accesskit();
    harness.step();
    wait_for_task(&mut harness);

    assert_eq!(harness.state().editor.document.objects.len(), 1);
    assert_eq!(
        harness.state().current_path.as_deref(),
        Some(path.as_path())
    );
}

#[test]
fn opening_a_future_project_version_keeps_the_current_document() {
    let directory = ui_temp_path("future_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("future.bwp");
    let document = crate::document::Document {
        format_version: u32::MAX,
        ..Default::default()
    };
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&document).expect("cannot serialise the fixture"),
    )
    .expect("cannot write the future-version fixture");

    let mut app = ui_test_app();
    app.editor
        .add_rectangle(Point2::new(0.0, 0.0), Point2::new(10.0, 10.0));
    let before = app.editor.document.clone();

    app.open_path(&path);

    assert_eq!(app.editor.document, before);
    assert!(app.status.starts_with("Open failed"), "{}", app.status);
}

#[test]
fn recovering_a_project_through_the_dialog_uses_the_backup() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    let directory = ui_temp_path("recover_dialog_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("recovered.bwp");
    let mut first = crate::document::Document {
        name: "From backup".to_string(),
        ..Default::default()
    };
    first.add_object(crate::document::Object::new(
        first.layers[0].id.clone(),
        crate::document::Shape::Rect {
            width: 10.0,
            height: 10.0,
            corner_radius: 0.0,
        },
    ));
    crate::document::serialization::save_to_file_with_backup(&first, &path, true)
        .expect("cannot write the backup fixture");
    let current = crate::document::Document {
        name: "Current".to_string(),
        ..Default::default()
    };
    crate::document::serialization::save_to_file_with_backup(&current, &path, true)
        .expect("cannot write the current fixture");

    let mut app = ui_test_app();
    app.preferences.general.default_directory = directory.display().to_string();
    let mut harness = ui_harness(app);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label("Recover project...").click();
    harness.run();
    harness
        .state_mut()
        .dialog
        .as_mut()
        .expect("the recovery dialog did not open")
        .file_name = "recovered.bwp".to_string();
    harness
        .get_all_by_label("Open")
        .find(|node| !node.accesskit_node().is_disabled())
        .expect("the dialog Open button is missing")
        .click_accesskit();
    harness.step();
    wait_for_task(&mut harness);

    assert_eq!(harness.state().editor.document.name, "From backup");
    assert_eq!(harness.state().editor.document.objects.len(), 1);
    assert!(
        harness.state().status.starts_with("Recovered"),
        "{}",
        harness.state().status
    );
}

#[test]
fn recovery_prompt_discard_keeps_the_last_saved_document() {
    use egui_kittest::kittest::Queryable as _;

    let directory = ui_temp_path("recovery_discard_dir");
    std::fs::create_dir_all(&directory).expect("cannot create the temporary directory");
    let path = directory.join("last.bwp");
    let saved = crate::document::Document {
        name: "Last saved".to_string(),
        ..Default::default()
    };
    crate::document::serialization::save_to_file(&saved, &path)
        .expect("cannot write the saved project");
    let draft = crate::document::Document {
        name: "Autosaved draft".to_string(),
        ..Default::default()
    };

    let mut app = ui_test_app();
    app.current_path = Some(path.clone());
    app.editor.set_document(saved.clone());
    crate::document::serialization::save_recovery(&draft, &app.recovery_path)
        .expect("cannot write the recovery fixture");
    app.recovery_prompt_open = true;
    let mut harness = ui_harness(app);
    harness.run();

    harness.get_by_label("Discard").click_accesskit();
    harness.step();
    harness.run();

    assert!(!harness.state().recovery_prompt_open);
    assert_eq!(harness.state().editor.document.name, "Last saved");
    assert_eq!(
        harness.state().current_path.as_deref(),
        Some(path.as_path())
    );
    assert!(!harness.state().recovery_path.exists());
    assert!(harness.state().status.starts_with("Discarded"));
}

#[test]
fn g01_overcut_controls_drive_the_job() {
    use egui_kittest::kittest::Queryable as _;

    let (app, operation_id) = cut_settings_app();
    let mut harness = ui_harness(app);
    harness.run();
    assert!(harness.query_by_label("Cut settings").is_some());

    set_spin_value(&harness, "Overcut", 5.0);
    harness.run();
    let params = operation_params(harness.state(), &operation_id);
    assert!((params.overcut - 5.0).abs() < 1e-9, "{params:?}");
    assert_eq!(
        params.overcut_unit,
        crate::operations::OvercutUnit::Millimetres
    );
    let (toolpaths, warnings) =
        crate::gcode::job::build_toolpaths(&harness.state().editor.document);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!((toolpaths[0].overcut_length() - 5.0).abs() < 1e-9);
    let (gcode, _) = crate::gcode::job::render_job(
        &harness.state().editor.document,
        &crate::gcode::job::JobOptions::default(),
    )
    .expect("the overcut job did not render");
    assert!(gcode.contains("X5 Y0"), "{gcode}");

    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Overcut")
        .click_accesskit();
    harness.run();
    harness.get_by_label("%").click_accesskit();
    harness.run();
    set_spin_value(&harness, "Overcut", 10.0);
    harness.run();
    let params = operation_params(harness.state(), &operation_id);
    assert_eq!(params.overcut_unit, crate::operations::OvercutUnit::Percent);
    assert!((params.overcut - 10.0).abs() < 1e-9, "{params:?}");
    let (gcode, _) = crate::gcode::job::render_job(
        &harness.state().editor.document,
        &crate::gcode::job::JobOptions::default(),
    )
    .expect("the percentage overcut job did not render");
    assert!(gcode.contains("X4 Y0"), "{gcode}");
}

#[test]
fn g02_power_range_controls_drive_the_job() {
    use egui_kittest::kittest::Queryable as _;

    let (app, operation_id) = cut_settings_app();
    let mut harness = ui_harness(app);
    harness.run();

    set_spin_value(&harness, "Max power (%)", 60.0);
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Power range")
        .click_accesskit();
    harness.run();
    set_spin_value(&harness, "Min power (%)", 15.0);
    harness.run();

    let params = operation_params(harness.state(), &operation_id);
    assert!((params.power - 60.0).abs() < 1e-9, "{params:?}");
    assert_eq!(params.min_power, Some(15.0));
    let (toolpaths, _) = crate::gcode::job::build_toolpaths(&harness.state().editor.document);
    assert_eq!(toolpaths[0].power, 600.0);
    assert_eq!(toolpaths[0].min_power, Some(150.0));
    let (gcode, _) = crate::gcode::job::render_job(
        &harness.state().editor.document,
        &crate::gcode::job::JobOptions::default(),
    )
    .expect("the ranged job did not render");
    assert!(gcode.contains("S150-S600"), "{gcode}");
}

#[test]
fn g03_perforation_controls_drive_the_job() {
    use egui_kittest::kittest::Queryable as _;

    let (app, operation_id) = cut_settings_app();
    let mut harness = ui_harness(app);
    harness.run();

    let (before, _) = crate::gcode::job::build_toolpaths(&harness.state().editor.document);
    let baseline_length = before[0].cut_length();
    let baseline_moves = before[0].moves.len();
    let (baseline_gcode, _) = crate::gcode::job::render_job(
        &harness.state().editor.document,
        &crate::gcode::job::JobOptions::default(),
    )
    .expect("the baseline job did not render");
    let baseline_travels = baseline_gcode.matches("G0 X").count();

    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Perforation")
        .click_accesskit();
    harness.run();
    set_spin_value(&harness, "Perforation length (mm)", 4.0);
    harness.run();
    set_spin_value(&harness, "Perforation gap (mm)", 2.0);
    harness.run();

    let params = operation_params(harness.state(), &operation_id);
    assert!(params.perforation);
    assert!((params.perforation_length_mm - 4.0).abs() < 1e-9);
    assert!((params.perforation_gap_mm - 2.0).abs() < 1e-9);
    let (after, _) = crate::gcode::job::build_toolpaths(&harness.state().editor.document);
    assert!(after[0].cut_length() < baseline_length - 1.0);
    assert!(after[0].moves.len() > baseline_moves);
    let (gcode, _) = crate::gcode::job::render_job(
        &harness.state().editor.document,
        &crate::gcode::job::JobOptions::default(),
    )
    .expect("the perforated job did not render");
    assert!(
        gcode.matches("G0 X").count() > baseline_travels,
        "the perforation gaps did not add travel moves to the G-code"
    );
}

#[test]
fn g27_passthrough_is_explained_by_the_live_tooltip() {
    use egui_kittest::kittest::Queryable as _;

    let (app, _) = cut_settings_app();
    let mut harness = ui_harness(app);
    harness.run();

    harness
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "Power range")
        .hover();
    harness.run();

    assert!(
        harness
            .query_by_label_contains("no separate image pass-through output in G-code")
            .is_some(),
        "hovering Power range did not explain the pass-through difference"
    );
    assert!(
        harness
            .query_by_label_contains("grayscale engraving with variable power is the equivalent")
            .is_some(),
        "the tooltip did not name the equivalent"
    );
}
