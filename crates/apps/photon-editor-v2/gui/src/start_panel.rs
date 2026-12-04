use std::path::Path;

use comp_egui_kit::{
    ButtonVariant, DesignTokens, Icon, active_palette, paint_icon, sharp_button,
    toolbar_icon_button,
};
use egui::{Frame, Margin, RichText, Sense, StrokeKind, TextEdit, Ui, Vec2};

use crate::commands::CommandId;

#[derive(Default)]
pub struct StartPanelOutcome {
    pub command: Option<CommandId>,
    pub open_recent: Option<String>,
    pub remove_recent: Option<String>,
    pub clear_recent: bool,
}

/// Patchy-style Home / Start Panel shown when no document tabs are open.
pub fn show_start_panel(
    ui: &mut Ui,
    recent_files: &[String],
    filter_query: &mut String,
) -> StartPanelOutcome {
    let mut out = StartPanelOutcome::default();
    let palette = active_palette(ui.ctx());
    let avail = ui.available_size();
    let content_w = (avail.x - 48.0).clamp(380.0, 760.0);

    ui.vertical_centered(|ui| {
        let top_pad = if recent_files.is_empty() {
            (avail.y * 0.24).clamp(24.0, 140.0)
        } else {
            (avail.y * 0.10).clamp(20.0, 72.0)
        };
        ui.add_space(top_pad);

        ui.allocate_ui_with_layout(
            Vec2::new(content_w, avail.y - top_pad - 24.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                // Header + primary action buttons beside it (Patchy StartPanel layout).
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Photon Editor v2")
                                .size(26.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                        ui.label(
                            RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                                .size(13.0)
                                .strong()
                                .color(palette.text_secondary),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("Fast layered raster & vector image editor")
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if sharp_button(ui, "Open…", ButtonVariant::Secondary, true)
                            .on_hover_text("Open an existing image or document (Ctrl+O)")
                            .clicked()
                        {
                            out.command = Some(CommandId::OpenFile);
                        }
                        if sharp_button(ui, "New Document", ButtonVariant::Primary, true)
                            .on_hover_text("Create a new document (Ctrl+N)")
                            .clicked()
                        {
                            out.command = Some(CommandId::NewDocument);
                        }
                    });
                });

                if recent_files.is_empty() {
                    return;
                }

                ui.add_space(18.0);
                ui.separator();
                ui.add_space(12.0);

                // Recent Files header + filter + Clear
                ui.horizontal(|ui| {
                    ui.strong("Recent Files");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !recent_files.is_empty() && ui.button("Clear").clicked() {
                            out.clear_recent = true;
                        }
                        ui.add_sized(
                            [180.0, DesignTokens::CONTROL_HEIGHT - 2.0],
                            TextEdit::singleline(filter_query).hint_text("Filter recent…"),
                        );
                    });
                });
                ui.add_space(8.0);

                let query = filter_query.trim().to_lowercase();
                let matching: Vec<&String> = recent_files
                    .iter()
                    .filter(|path| {
                        if query.is_empty() {
                            return true;
                        }
                        let lower = path.to_lowercase();
                        query.split_whitespace().all(|term| lower.contains(term))
                    })
                    .collect();

                Frame::new()
                    .fill(palette.bg_surface)
                    .stroke((1.0, palette.border))
                    .corner_radius(0)
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        if matching.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.add_space(28.0);
                                ui.label(
                                    RichText::new(if recent_files.is_empty() {
                                        "No recent files yet. Create a new document or open an image."
                                    } else {
                                        "No matching recent files."
                                    })
                                    .color(palette.text_secondary),
                                );
                                ui.add_space(28.0);
                            });
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("v2_start_recent_scroll")
                                .max_height((ui.available_height() - 16.0).clamp(120.0, 380.0))
                                .show(ui, |ui| {
                                    for path in matching {
                                        let file_name = Path::new(path)
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or(path);
                                        let parent = Path::new(path)
                                            .parent()
                                            .and_then(|p| p.to_str())
                                            .unwrap_or("");
                                        let row_w = ui.available_width();
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(row_w, 34.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(rect, 0, palette.bg_hover);
                                            ui.painter().rect_stroke(
                                                rect,
                                                0,
                                                (1.0, palette.border),
                                                StrokeKind::Inside,
                                            );
                                        }
                                        let icon_rect = egui::Rect::from_center_size(
                                            egui::pos2(rect.left() + 16.0, rect.center().y),
                                            Vec2::splat(16.0),
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            icon_rect,
                                            Icon::ImageFile,
                                            palette.text_secondary,
                                        );
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 32.0, rect.top() + 5.0),
                                            egui::Align2::LEFT_TOP,
                                            file_name,
                                            egui::FontId::proportional(12.5),
                                            palette.text_primary,
                                        );
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 32.0, rect.top() + 19.0),
                                            egui::Align2::LEFT_TOP,
                                            parent,
                                            egui::FontId::proportional(10.5),
                                            palette.text_muted,
                                        );

                                        let remove_rect = egui::Rect::from_center_size(
                                            egui::pos2(rect.right() - 16.0, rect.center().y),
                                            Vec2::splat(20.0),
                                        );
                                        let mut remove_clicked = false;
                                        if resp.hovered() {
                                            ui.scope_builder(
                                                egui::UiBuilder::new().max_rect(remove_rect),
                                                |ui| {
                                                    if toolbar_icon_button(
                                                        ui,
                                                        Icon::Close,
                                                        false,
                                                        true,
                                                        "Remove from Recent",
                                                        18.0,
                                                    )
                                                    .clicked()
                                                    {
                                                        remove_clicked = true;
                                                    }
                                                },
                                            );
                                        }

                                        if remove_clicked {
                                            out.remove_recent = Some(path.clone());
                                        } else if resp.on_hover_text(path).clicked() {
                                            out.open_recent = Some(path.clone());
                                        }
                                    }
                                });
                        }
                    });
            },
        );
    });

    out
}
