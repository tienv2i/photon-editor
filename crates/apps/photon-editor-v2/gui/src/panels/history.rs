use comp_egui_kit::active_palette;
use editor_protocol::{DocumentSummary, EditorCommand};
use egui::{RichText, Ui};

use crate::session::ActiveGesture;

/// Patchy-style History panel showing `Original` + undo states, clickable to jump.
pub fn show_history_panel(
    ui: &mut Ui,
    doc: Option<&DocumentSummary>,
    gesture: ActiveGesture,
    commands: &mut Vec<EditorCommand>,
) {
    let palette = active_palette(ui.ctx());
    let Some(doc) = doc else {
        ui.label(RichText::new("No document open").color(palette.text_muted));
        return;
    };
    let locked = gesture.is_active();

    egui::ScrollArea::vertical()
        .id_salt("v2_history_scroll")
        .show(ui, |ui| {
            let at_original = doc.history_cursor == 0;
            if ui
                .add_enabled(!locked, egui::Button::selectable(at_original, "Original"))
                .clicked()
            {
                commands.push(EditorCommand::JumpHistory { index: 0 });
            }
            for item in &doc.history {
                let target_index = item.index + 1;
                let is_future = target_index > doc.history_cursor;
                let text = RichText::new(&item.label).color(if is_future {
                    palette.text_muted
                } else {
                    palette.text_primary
                });
                if ui
                    .add_enabled(!locked, egui::Button::selectable(item.is_current, text))
                    .clicked()
                {
                    commands.push(EditorCommand::JumpHistory {
                        index: target_index,
                    });
                }
            }
        });
}
