//! Short, consistent contextual help for panels and windows.
//!
//! Tooltips explain one control; these sections explain the task of a whole
//! panel. They start collapsed so they do not displace the controls, are
//! reachable with Tab and the keyboard, and expose their text as a normal
//! AccessKit label when opened.

use crate::ui::icons::{self, Icon};
use egui::Ui;

/// One help section. Keyed so tests and callers never depend on the title.
pub struct Topic {
    pub key: &'static str,
    pub title: &'static str,
    pub text: &'static str,
}

/// Every contextual help section, in the order they tend to appear.
pub const TOPICS: &[Topic] = &[
    Topic {
        key: "file_dialog",
        title: "Files and folders",
        text: "Browse folders, type a path or file name, or focus the file list and use the arrow keys. Enter opens the highlighted folder or chooses the file. Show all files reveals formats the current action can still reject.",
    },
    Topic {
        key: "properties",
        title: "Properties",
        text: "The top shows the document size and unit. With an object selected, the panel edits its position, size, style and, for images, the preparation settings. Every change applies immediately and can be undone.",
    },
    Topic {
        key: "layers",
        title: "Layers",
        text: "Each row is a layer with visibility, lock, colour, cut entry and object count. The mode menu picks the cut entry shared by the layer; the arrows change the cutting order. Flash layer outlines the active layer's visible shapes temporarily; it is a view setting and never changes the drawing.",
    },
    Topic {
        key: "cuts",
        title: "Cuts and output",
        text: "A cut entry stores speed, power, passes, fill and output for every layer bound to it. Expressions can replace a numeric field with a formula over the document parameters.",
    },
    Topic {
        key: "export_image",
        title: "PNG export",
        text: "Exports the page, drawing or selection as a raster image. Resolution and size set the pixel grid; margin and offset add blank space around the output.",
    },
    Topic {
        key: "export_vector",
        title: "Vector export",
        text: "Exports the page, drawing or selection to SVG, DXF, PDF, EPS or HPGL. Choose the layers and the format options; elements that cannot be represented are listed after the export.",
    },
    Topic {
        key: "export_presets",
        title: "Export presets",
        text: "Presets store the export options you use often. Apply one to fill the current dialog, or save the current settings under a name.",
    },
    Topic {
        key: "config_bundle",
        title: "Configuration bundle",
        text: "Exports or imports a versioned bundle with preferences and libraries (profiles, art library and machines). The whole bundle is validated before import; a corrupt or incompatible file is rejected with a readable error.",
    },
    Topic {
        key: "image_adjust",
        title: "Adjust image",
        text: "Prepares the selected image for engraving: mode, tone, dithering, crop, masks and dot mode. Dot mode places short point cuts on a spacing/size grid only where the prepared image burns; grayscale levels set dot power. The preview shows the current settings; Apply updates the object and Cancel keeps the previous ones. There is no separate image pass-through output in G-code; grayscale engraving with variable power is the equivalent.",
    },
    Topic {
        key: "preview",
        title: "Preview and playback",
        text: "Shows the planned toolpaths and plays the job back. Playback speed and position affect only this preview, never the exported G-code.",
    },
];

/// Look up a section by key.
pub fn topic(key: &str) -> &'static Topic {
    TOPICS
        .iter()
        .find(|topic| topic.key == key)
        .unwrap_or_else(|| panic!("unknown contextual help key: {key}"))
}

/// Add a compact help icon whose tooltip explains this panel.
///
/// Hovering shows the whole section, so the help arrives without a click. The
/// icon still opens the same text in a popup for keyboard and screen-reader
/// users, and its accessible name stays "Help for <title>".
pub fn button(ui: &mut Ui, key: &str) -> egui::Response {
    let topic = topic(key);
    let icon = icons::image_at(ui.ctx(), Icon::Help, 16.0);
    let response = ui.menu_button(icon, |ui| {
        ui.set_max_width(360.0);
        ui.strong(topic.title);
        ui.label(topic.text);
    });
    response.response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("Help for {}", topic.title),
        )
    });
    response.response.on_hover_ui(|ui| {
        ui.set_max_width(360.0);
        ui.strong(format!("Help for {}", topic.title));
        ui.label(topic.text);
    })
}

#[cfg(test)]
mod tests {
    use super::{TOPICS, topic};

    #[test]
    fn every_help_topic_has_a_useful_single_paragraph() {
        use std::collections::BTreeSet;

        let mut keys = BTreeSet::new();
        assert!(TOPICS.len() >= 9, "too few contextual help sections");
        for topic in TOPICS {
            assert!(keys.insert(topic.key), "duplicate help key {}", topic.key);
            assert_ne!(topic.title.trim(), "");
            assert!(
                !topic.text.trim().is_empty(),
                "{} has no help text",
                topic.key
            );
            assert_eq!(topic.text.trim(), topic.text, "{} has padding", topic.key);
            assert!(
                topic.text.len() >= 60,
                "{} is too short to explain the panel",
                topic.key
            );
            assert!(
                !topic.text.contains('\n'),
                "{} is not a single paragraph",
                topic.key
            );
        }
        assert_eq!(topic("cuts").title, "Cuts and output");
    }

    #[test]
    fn g27_image_passthrough_is_documented_as_format_difference() {
        let image_help = topic("image_adjust").text;
        assert!(image_help.contains("no separate image pass-through output in G-code"));
        assert!(image_help.contains("grayscale engraving with variable power is the equivalent"));
    }
}
