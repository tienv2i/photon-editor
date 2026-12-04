use comp_egui_kit::active_palette;
use editor_protocol::{DocumentSummary, EditorState};
use egui::{RichText, Ui};

use crate::session::DocumentSession;

pub fn show_properties_panel(ui: &mut Ui, doc: Option<&DocumentSummary>) {
    let palette = active_palette(ui.ctx());
    let Some(doc) = doc else {
        ui.label(RichText::new("No document open").color(palette.text_muted));
        return;
    };

    if let Some(layer) = doc
        .active_layer_id
        .and_then(|id| doc.layers.iter().find(|l| l.id == id))
    {
        ui.strong(&layer.name);
        ui.add_space(4.0);
        kv_line(ui, "Kind", &format!("{:?}", layer.kind));
        kv_line(
            ui,
            "Offset",
            &format!("{}, {} px", layer.offset_x, layer.offset_y),
        );
        kv_line(
            ui,
            "Opacity",
            &format!("{}%", (layer.opacity * 100.0).round() as i32),
        );
        kv_line(ui, "Blend", layer.blend_mode.label());
        if layer.has_mask {
            kv_line(
                ui,
                "Mask",
                if layer.mask_enabled {
                    "Enabled"
                } else {
                    "Disabled"
                },
            );
        }
    } else {
        ui.strong(&doc.title);
        ui.add_space(4.0);
        kv_line(ui, "Canvas", &format!("{} × {} px", doc.width, doc.height));
        kv_line(ui, "Layers", &doc.layers.len().to_string());
    }
}

pub fn show_info_panel(
    ui: &mut Ui,
    state: &EditorState,
    doc: Option<&DocumentSummary>,
    session: Option<&DocumentSession>,
) {
    let palette = active_palette(ui.ctx());
    let Some(doc) = doc else {
        ui.label(RichText::new("No document open").color(palette.text_muted));
        return;
    };
    kv_line(
        ui,
        "Document",
        &format!("{} × {} px", doc.width, doc.height),
    );
    kv_line(ui, "Layers", &doc.layers.len().to_string());
    kv_line(ui, "Tool", state.active_tool.short_name());
    if let Some(s) = session {
        kv_line(ui, "Zoom", &format!("{:.1}%", s.display_zoom * 100.0));
    }
    kv_line(
        ui,
        "Color",
        &format!(
            "FG #{:02X}{:02X}{:02X} · BG #{:02X}{:02X}{:02X}",
            state.fg_color[0],
            state.fg_color[1],
            state.fg_color[2],
            state.bg_color[0],
            state.bg_color[1],
            state.bg_color[2]
        ),
    );
}

fn kv_line(ui: &mut Ui, key: &str, value: &str) {
    let palette = active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_sized(
            [72.0, 18.0],
            egui::Label::new(RichText::new(key).size(11.5).color(palette.text_secondary)),
        );
        ui.add(
            egui::Label::new(RichText::new(value).size(11.5).color(palette.text_primary))
                .truncate(),
        );
    });
}
