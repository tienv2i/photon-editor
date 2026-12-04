pub mod color;
pub mod history;
pub mod layers;
pub mod properties;

use comp_egui_kit::active_palette;
use editor_core::SharedDocumentStore;
use editor_protocol::{AdjustmentSpec, DocumentSummary, EditorCommand, EditorState, LayerId};
use egui::{Frame, Margin, Rect, Sense, StrokeKind, Ui, Vec2};

use crate::commands::CommandId;
use crate::icons::{PatchyIcon, paint_patchy_icon};
use crate::panels::color::ColorPanelState;
use crate::panels::layers::LayersPanelState;
use crate::session::{ActiveGesture, BottomDockTab, DocumentSession, WorkspaceUiState};

#[derive(Default)]
pub struct RightDockOutcome {
    pub commands: Vec<EditorCommand>,
    pub ui_command: Option<CommandId>,
    pub edit_adjustment: Option<(LayerId, AdjustmentSpec)>,
    pub ui_state_changed: bool,
}

/// Patchy-style Right Panel Column:
/// Top: Color (expanded, compact)
/// Middle: Layers (expanded, fill section taking remaining height)
/// Bottom: Properties | History | Info (tabbed group, collapsed by default)
#[allow(clippy::too_many_arguments)]
pub fn show_right_dock(
    ui: &mut Ui,
    store: &SharedDocumentStore,
    state: &EditorState,
    doc: Option<&DocumentSummary>,
    session: Option<&DocumentSession>,
    ui_state: &mut WorkspaceUiState,
    color_panel: &mut ColorPanelState,
    layers_panel: &mut LayersPanelState,
    gesture: ActiveGesture,
) -> RightDockOutcome {
    let mut out = RightDockOutcome::default();
    if !ui_state.has_any_right_panel() {
        return out;
    }

    let palette = active_palette(ui.ctx());
    let frame = Frame::new()
        .fill(palette.bg_surface)
        .inner_margin(Margin::same(0));

    let panel_resp = egui::Panel::right("right_dock_column")
        .default_size(ui_state.right_dock_width)
        .size_range(220.0..=460.0)
        .resizable(true)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            let new_w = ui.available_width();
            if (new_w - ui_state.right_dock_width).abs() > 1.0 && new_w >= 220.0 {
                ui_state.right_dock_width = new_w;
                out.ui_state_changed = true;
            }

            // 1. Top section: Color (compact height)
            if ui_state.color_visible {
                if (ui_state.show_panel_titles || !ui_state.color_expanded)
                    && section_header(ui, "Color", ui_state.color_expanded)
                {
                    ui_state.color_expanded = !ui_state.color_expanded;
                    out.ui_state_changed = true;
                }
                if ui_state.color_expanded {
                    Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                        color::show_color_panel(ui, state, color_panel, &mut out.commands);
                    });
                }
                section_divider(ui);
            }

            // 3. Bottom pinned tabbed section: Properties | History | Info (Patchy default: collapsed)
            let has_bottom_group =
                ui_state.properties_visible || ui_state.history_visible || ui_state.info_visible;
            if has_bottom_group {
                ui_state.ensure_valid_bottom_tab();
                let bottom_height = if ui_state.bottom_group_expanded {
                    220.0
                } else {
                    32.0
                };
                egui::Panel::bottom("right_dock_bottom_group")
                    .exact_size(bottom_height)
                    .show_separator_line(false)
                    .frame(Frame::new().fill(palette.bg_surface))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        section_divider(ui);
                        if bottom_tab_group_header(ui, ui_state) {
                            out.ui_state_changed = true;
                        }
                        if ui_state.bottom_group_expanded {
                            section_divider(ui);
                            Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                match ui_state.bottom_group_tab {
                                    BottomDockTab::Properties => {
                                        properties::show_properties_panel(ui, doc);
                                    }
                                    BottomDockTab::History => {
                                        history::show_history_panel(
                                            ui,
                                            doc,
                                            gesture,
                                            &mut out.commands,
                                        );
                                    }
                                    BottomDockTab::Info => {
                                        properties::show_info_panel(ui, state, doc, session);
                                    }
                                }
                            });
                        }
                    });
            }

            // 2. Middle fill section: Layers (takes remaining vertical space)
            if ui_state.layers_visible {
                if (ui_state.show_panel_titles || !ui_state.layers_expanded)
                    && section_header(ui, "Layers", ui_state.layers_expanded)
                {
                    ui_state.layers_expanded = !ui_state.layers_expanded;
                    out.ui_state_changed = true;
                }
                if ui_state.layers_expanded {
                    Frame::new()
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            layers::show_layers_panel(
                                ui,
                                store,
                                doc,
                                layers_panel,
                                gesture,
                                &mut out.commands,
                                &mut out.ui_command,
                                &mut out.edit_adjustment,
                            );
                        });
                }
            }
        });
    let r = panel_resp.response.rect;
    ui.painter().vline(
        r.left() + 0.5,
        r.y_range(),
        egui::Stroke::new(1.0, palette.border),
    );

    out
}

fn section_divider(ui: &mut Ui) {
    let palette = active_palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, palette.border);
}

fn section_header(ui: &mut Ui, title: &str, expanded: bool) -> bool {
    let palette = active_palette(ui.ctx());
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    let fill = if resp.hovered() {
        palette.bg_hover
    } else {
        palette.bg_elevated
    };
    ui.painter().rect_filled(rect, 0, fill);
    let chevron_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Vec2::splat(12.0),
    );
    paint_patchy_icon(
        ui.painter(),
        chevron_rect,
        if expanded {
            PatchyIcon::ChevronDown
        } else {
            PatchyIcon::ChevronRight
        },
        true,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.0),
        palette.text_primary,
    );
    // Patchy rule: single click expands collapsed, double click collapses expanded (or click chevron).
    if !expanded && resp.clicked() {
        return true;
    }
    if expanded
        && (resp.double_clicked()
            || (resp.clicked()
                && chevron_rect
                    .expand(4.0)
                    .contains(resp.interact_pointer_pos().unwrap_or_default())))
    {
        return true;
    }
    false
}

fn bottom_tab_group_header(ui: &mut Ui, ui_state: &mut WorkspaceUiState) -> bool {
    let palette = active_palette(ui.ctx());
    let mut changed = false;
    let (row_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 31.0), Sense::hover());
    ui.painter().rect_filled(row_rect, 0, palette.bg_elevated);

    ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(4.0);
            let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            paint_patchy_icon(
                ui.painter(),
                chev_rect.shrink(3.0),
                if ui_state.bottom_group_expanded {
                    PatchyIcon::ChevronDown
                } else {
                    PatchyIcon::ChevronRight
                },
                true,
            );
            if chev_resp.clicked() {
                ui_state.bottom_group_expanded = !ui_state.bottom_group_expanded;
                changed = true;
            }

            let tabs = [
                (
                    BottomDockTab::Properties,
                    "Properties",
                    ui_state.properties_visible,
                ),
                (BottomDockTab::History, "History", ui_state.history_visible),
                (BottomDockTab::Info, "Info", ui_state.info_visible),
            ];
            for (tab, label, visible) in tabs {
                if !visible {
                    continue;
                }
                let selected = ui_state.bottom_group_tab == tab && ui_state.bottom_group_expanded;
                let font_id = egui::FontId::proportional(11.5);
                let galley = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    font_id.clone(),
                    palette.text_primary,
                );
                let tab_w = galley.size().x + 14.0;
                let (tab_rect, resp) =
                    ui.allocate_exact_size(Vec2::new(tab_w, 24.0), Sense::click());
                if selected {
                    ui.painter().rect_filled(tab_rect, 0, palette.bg_selected);
                    ui.painter().rect_stroke(
                        tab_rect,
                        0,
                        (1.0, palette.border_strong),
                        StrokeKind::Inside,
                    );
                } else if resp.hovered() {
                    ui.painter().rect_filled(tab_rect, 0, palette.bg_hover);
                }
                ui.painter().text(
                    egui::pos2(tab_rect.center().x, tab_rect.center().y - 0.5),
                    egui::Align2::CENTER_CENTER,
                    label,
                    font_id,
                    if selected {
                        palette.text_primary
                    } else {
                        palette.text_secondary
                    },
                );
                if resp.clicked() {
                    if ui_state.bottom_group_tab == tab && ui_state.bottom_group_expanded {
                        ui_state.bottom_group_expanded = false;
                    } else {
                        ui_state.bottom_group_tab = tab;
                        ui_state.bottom_group_expanded = true;
                    }
                    changed = true;
                }
            }
        });
    });

    changed
}
