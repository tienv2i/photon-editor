use comp_egui_kit::{DesignTokens, active_palette};
use editor_protocol::DocumentSummary;
use egui::{
    Align, Area, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Order, Pos2, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Vec2,
};

use crate::commands::{COMMANDS, CommandDef, CommandId, is_command_enabled};
use crate::session::ActiveGesture;

/// Patchy-style Command Search / Quick Palette (`Ctrl+K`).
#[derive(Default)]
pub struct CommandSearchPalette {
    open: bool,
    query: String,
    selected_idx: usize,
    focus_input: bool,
}

impl CommandSearchPalette {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected_idx = 0;
        self.focus_input = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.selected_idx = 0;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        doc: Option<&DocumentSummary>,
        gesture: ActiveGesture,
    ) -> Option<CommandId> {
        if !self.open {
            return None;
        }

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close();
            return None;
        }

        let matches = filter_commands(&self.query, doc, gesture);
        if matches.is_empty() {
            self.selected_idx = 0;
        } else if self.selected_idx >= matches.len() {
            self.selected_idx = matches.len() - 1;
        }

        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && !matches.is_empty() {
            self.selected_idx = (self.selected_idx + 1) % matches.len();
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowUp)) && !matches.is_empty() {
            self.selected_idx = if self.selected_idx == 0 {
                matches.len() - 1
            } else {
                self.selected_idx - 1
            };
        }

        let mut chosen: Option<CommandId> = None;
        if ctx.input(|i| i.key_pressed(Key::Enter))
            && let Some((def, enabled)) = matches.get(self.selected_idx)
            && *enabled
        {
            chosen = Some(def.id);
        }

        let viewport = ctx.content_rect();
        let pal = active_palette(ctx);

        // Transparent backdrop to dismiss on outside click.
        Area::new(Id::unique("photon_v2_cmd_search_backdrop"))
            .order(Order::Middle)
            .fixed_pos(viewport.min)
            .constrain(false)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(viewport, Sense::click());
                ui.painter().rect_filled(
                    viewport,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 72),
                );
                if resp.clicked() {
                    self.close();
                }
            });

        if !self.open {
            return None;
        }

        let width = 460.0f32.min((viewport.width() - 32.0).max(280.0));
        let pos = Pos2::new(
            viewport.center().x - width * 0.5,
            (viewport.top() + viewport.height() * 0.14).max(viewport.top() + 36.0),
        );

        Area::new(Id::unique("photon_v2_cmd_search_window"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .constrain(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.0, pal.border_strong))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        let edit = ui.add_sized(
                            [width - 16.0, DesignTokens::CONTROL_HEIGHT],
                            TextEdit::singleline(&mut self.query)
                                .hint_text("Search commands, adjustments, filters, tools…"),
                        );
                        if self.focus_input {
                            edit.request_focus();
                            self.focus_input = false;
                        }
                        if edit.changed() {
                            self.selected_idx = 0;
                        }

                        ui.add_space(6.0);
                        let max_h = (viewport.height() * 0.5).clamp(160.0, 340.0);
                        ScrollArea::vertical()
                            .id_salt("v2_cmd_search_list")
                            .max_height(max_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                if matches.is_empty() {
                                    ui.label(
                                        RichText::new("No matching commands").color(pal.text_muted),
                                    );
                                    return;
                                }
                                for (idx, (def, enabled)) in matches.iter().enumerate() {
                                    let selected = idx == self.selected_idx;
                                    let row_w = ui.available_width();
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, 26.0),
                                        Sense::click(),
                                    );
                                    if selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::ZERO,
                                            pal.bg_selected,
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::ZERO,
                                            Stroke::new(1.0, pal.accent),
                                            StrokeKind::Inside,
                                        );
                                    } else if resp.hovered() && *enabled {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::ZERO,
                                            pal.bg_hover,
                                        );
                                    }

                                    let cat = command_category(def.id);
                                    ui.scope_builder(
                                        egui::UiBuilder::new()
                                            .max_rect(rect.shrink2(Vec2::new(8.0, 0.0))),
                                        |ui| {
                                            ui.horizontal_centered(|ui| {
                                                let fg = if *enabled {
                                                    pal.text_primary
                                                } else {
                                                    pal.text_muted
                                                };
                                                ui.label(RichText::new(def.label).color(fg));
                                                ui.label(
                                                    RichText::new(cat)
                                                        .size(DesignTokens::TEXT_CAPTION)
                                                        .color(pal.text_muted),
                                                );
                                                if let Some(sc) = def.shortcut {
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(sc.display)
                                                                    .size(
                                                                        DesignTokens::TEXT_CAPTION,
                                                                    )
                                                                    .color(pal.text_secondary),
                                                            );
                                                        },
                                                    );
                                                }
                                            });
                                        },
                                    );

                                    if resp.hovered() {
                                        self.selected_idx = idx;
                                    }
                                    if resp.clicked() && *enabled {
                                        chosen = Some(def.id);
                                    }
                                }
                            });
                    });
            });

        if chosen.is_some() {
            self.close();
        }
        chosen
    }
}

fn filter_commands(
    query: &str,
    doc: Option<&DocumentSummary>,
    gesture: ActiveGesture,
) -> Vec<(&'static CommandDef, bool)> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let mut out: Vec<(&'static CommandDef, bool)> = COMMANDS
        .iter()
        .filter(|def| def.id != CommandId::CommandSearch)
        .filter(|def| {
            if tokens.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {}",
                def.label.to_ascii_lowercase(),
                command_category(def.id).to_ascii_lowercase(),
                def.shortcut
                    .map(|s| s.display.to_ascii_lowercase())
                    .unwrap_or_default()
            );
            tokens.iter().all(|tok| hay.contains(tok.as_str()))
        })
        .map(|def| (def, is_command_enabled(def.id, doc, gesture)))
        .collect();
    // Enabled commands first, preserving menu order within each bucket.
    out.sort_by_key(|(_, enabled)| !*enabled);
    out.truncate(40);
    out
}

fn command_category(id: CommandId) -> &'static str {
    match id {
        CommandId::NewDocument
        | CommandId::OpenFile
        | CommandId::SaveDocument
        | CommandId::SaveDocumentAs
        | CommandId::ExportDocument
        | CommandId::CloseDocument
        | CommandId::Quit => "File",
        CommandId::Undo
        | CommandId::Redo
        | CommandId::Cut
        | CommandId::Copy
        | CommandId::CopyMerged
        | CommandId::Paste
        | CommandId::PasteIntoSelection
        | CommandId::FreeTransform
        | CommandId::SwapColors
        | CommandId::ResetColors => "Edit",
        CommandId::Adjust(_)
        | CommandId::AutoTone
        | CommandId::AutoContrast
        | CommandId::AutoColor => "Image > Adjustments",
        CommandId::ImageSize
        | CommandId::CanvasSize
        | CommandId::ImageRotate90Cw
        | CommandId::ImageRotate90Ccw
        | CommandId::ImageRotate180
        | CommandId::ImageFlipHorizontal
        | CommandId::ImageFlipVertical
        | CommandId::CropToSelection
        | CommandId::DuplicateDocument => "Image",
        CommandId::NewAdjustmentLayer(_) => "Layer > Adjustment Layer",
        CommandId::NewLayer
        | CommandId::NewLayerGroup
        | CommandId::LayerViaCopy
        | CommandId::LayerViaCut
        | CommandId::DuplicateLayer
        | CommandId::DeleteLayer
        | CommandId::AddLayerMask
        | CommandId::AddLayerMaskHideAll
        | CommandId::AddLayerMaskFromSelection
        | CommandId::ApplyLayerMask
        | CommandId::DeleteLayerMask
        | CommandId::InvertLayerMask
        | CommandId::LayerRotate90Cw
        | CommandId::LayerRotate90Ccw
        | CommandId::LayerRotate180
        | CommandId::LayerFlipHorizontal
        | CommandId::LayerFlipVertical
        | CommandId::FitLayerToCanvas => "Layer",
        CommandId::SelectAll
        | CommandId::Deselect
        | CommandId::Reselect
        | CommandId::InvertSelection
        | CommandId::FillSelectionForeground
        | CommandId::ClearSelectionPixels
        | CommandId::ToggleQuickMask => "Select",
        CommandId::RepeatLastFilter | CommandId::Filter(_) => "Filter",
        CommandId::ZoomIn
        | CommandId::ZoomOut
        | CommandId::FitOnScreen
        | CommandId::ActualPixels
        | CommandId::ToggleExtras
        | CommandId::ToggleRulers
        | CommandId::ToggleGuides
        | CommandId::ClearGuides
        | CommandId::ToggleGrid
        | CommandId::ToggleSnap
        | CommandId::TogglePixelGrid => "View",
        CommandId::ToggleColorPanel
        | CommandId::ToggleLayersPanel
        | CommandId::TogglePropertiesPanel
        | CommandId::ToggleHistoryPanel
        | CommandId::ToggleInfoPanel
        | CommandId::ToggleToolPalette
        | CommandId::ToggleOptionsBar
        | CommandId::TogglePanelTitles
        | CommandId::ResetPanels
        | CommandId::CommandSearch => "Window",
        CommandId::SelectTool(_) => "Tool",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;

    #[test]
    fn command_search_filters_and_renders_without_panic() {
        let mut palette = CommandSearchPalette::default();
        palette.open();
        palette.query = "curves".to_owned();
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = palette.show(ui.ctx(), None, ActiveGesture::None);
        });
        out.textures_delta.clear();
        let hits = filter_commands("curves", None, ActiveGesture::None);
        assert!(
            hits.len() >= 2,
            "expected Curves adjustment & layer matches"
        );
    }
}
