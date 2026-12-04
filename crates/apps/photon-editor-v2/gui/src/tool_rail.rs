use comp_egui_kit::active_palette;
use editor_protocol::{EditorState, EditorTool};
use egui::{Color32, Frame, Margin, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};

use crate::commands::CommandId;
use crate::icons::{PatchyIcon, paint_patchy_icon, patchy_icon_button};
use crate::session::ActiveGesture;

type ToolVariant = (PatchyIcon, EditorTool, &'static str);
type ToolSlot = &'static [ToolVariant];

/// Patchy's tool palette order in separator-delimited clusters.
/// Multi-variant slots show a bottom-right flyout corner triangle; right-click opens the flyout.
const TOOL_CLUSTERS: &[&[ToolSlot]] = &[
    &[
        &[(
            PatchyIcon::ToolMove,
            EditorTool::ObjectSelect,
            "Select / Move (V)",
        )],
        &[
            (
                PatchyIcon::ToolMarquee,
                EditorTool::SelectRect,
                "Rectangular Marquee (M)",
            ),
            (
                PatchyIcon::ToolMarquee,
                EditorTool::SelectEllipse,
                "Elliptical Marquee",
            ),
        ],
        &[(PatchyIcon::ToolLasso, EditorTool::SelectLasso, "Lasso (L)")],
        &[(
            PatchyIcon::ToolWand,
            EditorTool::SelectMagicWand,
            "Magic Wand (W)",
        )],
        &[(PatchyIcon::ToolCrop, EditorTool::Crop, "Crop (C)")],
    ],
    &[
        &[(PatchyIcon::ToolBrush, EditorTool::Brush, "Brush (B)")],
        &[(PatchyIcon::ToolEraser, EditorTool::Eraser, "Eraser (E)")],
        &[
            (
                PatchyIcon::ToolGradient,
                EditorTool::Gradient,
                "Gradient (G)",
            ),
            (
                PatchyIcon::ToolGradient,
                EditorTool::PaintBucket,
                "Paint Bucket",
            ),
        ],
    ],
    &[
        &[(PatchyIcon::ToolPen, EditorTool::Pen, "Pen (P)")],
        &[(
            PatchyIcon::ToolPathSelect,
            EditorTool::PathSelect,
            "Path Select (A)",
        )],
        &[(PatchyIcon::ToolRect, EditorTool::Shape, "Shape (U)")],
        &[(PatchyIcon::ToolText, EditorTool::Text, "Type (T)")],
    ],
    &[
        &[(
            PatchyIcon::ToolEyedropper,
            EditorTool::Eyedropper,
            "Eyedropper (I)",
        )],
        &[(PatchyIcon::ToolPan, EditorTool::Hand, "Hand (H)")],
        &[(PatchyIcon::ToolZoom, EditorTool::Zoom, "Zoom (Z)")],
    ],
];

pub fn tool_icon(tool: EditorTool) -> PatchyIcon {
    for cluster in TOOL_CLUSTERS {
        for slot in *cluster {
            for &(icon, entry, _) in *slot {
                if entry == tool {
                    return icon;
                }
            }
        }
    }
    PatchyIcon::ToolMove
}

pub struct ToolRailOutcome {
    pub command: Option<CommandId>,
    pub pick_fg_color: bool,
    pub pick_bg_color: bool,
}

pub fn show_tool_rail(
    ui: &mut Ui,
    state: &EditorState,
    has_document: bool,
    space_panning: bool,
    gesture: ActiveGesture,
) -> ToolRailOutcome {
    let palette = active_palette(ui.ctx());
    let mut out = ToolRailOutcome {
        command: None,
        pick_fg_color: false,
        pick_bg_color: false,
    };

    let frame = Frame::new()
        .fill(palette.bg_surface)
        .inner_margin(Margin::symmetric(4, 6));

    let resp = egui::Panel::left("tool_rail")
        .exact_size(43.0)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            let active_tool = if space_panning {
                EditorTool::Hand
            } else {
                state.active_tool
            };
            let locked = gesture.is_active();

            // Reserve space at bottom for Patchy's ToolPaletteFooter (color well + quick mask).
            let footer_height = 76.0;
            let tools_height = (ui.available_height() - footer_height).max(40.0);

            egui::ScrollArea::vertical()
                .id_salt("v2_tool_rail_scroll")
                .max_height(tools_height)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for (cluster_idx, cluster) in TOOL_CLUSTERS.iter().enumerate() {
                            if cluster_idx > 0 {
                                ui.add_space(2.0);
                                let (sep_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(26.0, 1.0), Sense::hover());
                                ui.painter().rect_filled(sep_rect, 0, palette.border_strong);
                                ui.add_space(2.0);
                            }
                            for slot in *cluster {
                                let (icon, tool, tooltip) = slot
                                    .iter()
                                    .copied()
                                    .find(|&(_, t, _)| t == active_tool)
                                    .unwrap_or(slot[0]);
                                let selected = active_tool == tool;
                                let tip = if slot.len() > 1 {
                                    format!("{tooltip} (Right-click for variants)")
                                } else {
                                    tooltip.to_owned()
                                };
                                let btn_resp =
                                    patchy_icon_button(ui, icon, selected, !locked, &tip, 30.0);
                                // Crisp corner flyout indicator for multi-tool slots (Patchy/Photoshop)
                                if slot.len() > 1 {
                                    let r = btn_resp.rect;
                                    let c = Pos2::new(r.right() - 2.0, r.bottom() - 2.0);
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        vec![
                                            c,
                                            Pos2::new(c.x - 4.0, c.y),
                                            Pos2::new(c.x, c.y - 4.0),
                                        ],
                                        palette.text_muted,
                                        egui::Stroke::NONE,
                                    ));
                                    btn_resp.context_menu(|ui| {
                                        crate::menus::apply_menu_popup_style(ui);
                                        for &(_, var_tool, var_label) in *slot {
                                            let prefix = if active_tool == var_tool {
                                                "*  "
                                            } else {
                                                "    "
                                            };
                                            if ui
                                                .add(egui::Button::new(format!(
                                                    "{prefix}{var_label}"
                                                )))
                                                .clicked()
                                            {
                                                out.command = Some(CommandId::SelectTool(var_tool));
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                                if btn_resp.clicked() {
                                    out.command = Some(CommandId::SelectTool(tool));
                                }
                            }
                        }
                    });
                });

            // Push footer to bottom (Patchy ToolPaletteFooter).
            let spare = (ui.available_height() - footer_height).max(0.0);
            if spare > 0.0 {
                ui.add_space(spare);
            }
            ui.vertical_centered(|ui| {
                let (well_rect, _) = ui.allocate_exact_size(Vec2::new(35.0, 36.0), Sense::hover());
                let bg_rect = Rect::from_min_size(
                    Pos2::new(well_rect.left() + 12.0, well_rect.top() + 12.0),
                    Vec2::splat(20.0),
                );
                let fg_rect = Rect::from_min_size(
                    Pos2::new(well_rect.left() + 2.0, well_rect.top() + 2.0),
                    Vec2::splat(20.0),
                );
                let swap_rect = Rect::from_min_size(
                    Pos2::new(well_rect.right() - 12.0, well_rect.top()),
                    Vec2::splat(12.0),
                );
                let reset_rect = Rect::from_min_size(
                    Pos2::new(well_rect.left(), well_rect.bottom() - 12.0),
                    Vec2::splat(12.0),
                );

                // Background swatch (lower-right)
                let bg_resp = ui
                    .interact(bg_rect, ui.scope_id().with("bg_swatch"), Sense::click())
                    .on_hover_text("Set Background Color");
                paint_swatch(ui.painter(), bg_rect, state.bg_color, palette.border_strong);
                if bg_resp.clicked() {
                    out.pick_bg_color = true;
                }

                // Foreground swatch (upper-left, overlapping)
                let fg_resp = ui
                    .interact(fg_rect, ui.scope_id().with("fg_swatch"), Sense::click())
                    .on_hover_text("Set Foreground Color");
                paint_swatch(ui.painter(), fg_rect, state.fg_color, palette.border_strong);
                if fg_resp.clicked() {
                    out.pick_fg_color = true;
                }

                // Swap glyph (upper-right)
                let swap_resp = ui
                    .interact(swap_rect, ui.scope_id().with("swap_colors"), Sense::click())
                    .on_hover_text("Swap Foreground & Background (X)");
                paint_patchy_icon(ui.painter(), swap_rect, PatchyIcon::SwapColors, true);
                if swap_resp.clicked() {
                    out.command = Some(CommandId::SwapColors);
                }

                // Default Black/White glyph (lower-left)
                let reset_resp = ui
                    .interact(
                        reset_rect,
                        ui.scope_id().with("reset_colors"),
                        Sense::click(),
                    )
                    .on_hover_text("Default Foreground & Background (D)");
                paint_patchy_icon(ui.painter(), reset_rect, PatchyIcon::DefaultColors, true);
                if reset_resp.clicked() {
                    out.command = Some(CommandId::ResetColors);
                }

                ui.add_space(4.0);
                // Quick Mask button under the color well (Patchy footer)
                let qm_icon = if state.quick_mask_mode {
                    PatchyIcon::QuickMaskOn
                } else {
                    PatchyIcon::QuickMask
                };
                if patchy_icon_button(
                    ui,
                    qm_icon,
                    state.quick_mask_mode,
                    has_document && !locked,
                    "Edit in Quick Mask Mode (Q)",
                    26.0,
                )
                .clicked()
                {
                    out.command = Some(CommandId::ToggleQuickMask);
                }
            });
        });
    let r = resp.response.rect;
    ui.painter().vline(
        r.right() - 0.5,
        r.y_range(),
        egui::Stroke::new(1.0, palette.border),
    );

    out
}

fn paint_swatch(painter: &egui::Painter, rect: Rect, rgba: [u8; 4], border: Color32) {
    painter.rect_filled(
        rect,
        0,
        Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]),
    );
    painter.rect_stroke(rect, 0, (1.0, border), StrokeKind::Inside);
}
