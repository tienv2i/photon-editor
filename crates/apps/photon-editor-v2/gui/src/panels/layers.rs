use std::collections::{HashMap, HashSet};

use comp_egui_kit::{
    Icon, active_palette, paint_alpha_checkerboard, paint_icon, toolbar_icon_button,
};
use editor_core::{LayerContent, SharedDocumentStore, fetch_layer_mask_thumbnail};
use editor_protocol::{
    AdjustmentSpec, BlendMode, DocumentId, DocumentSummary, EditorCommand, LayerEditTarget,
    LayerId, LayerKind, LayerMaskMode, LayerSummary,
};
use egui::{
    ColorImage, ComboBox, DragValue, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::commands::{AdjustmentMenuKind, CommandId};
use crate::icons::{PatchyIcon, patchy_icon_button};
use crate::session::ActiveGesture;

const THUMB_SIZE_PX: u32 = 28;

/// Persistent UI state for the Patchy-style Layers panel:
/// name filter, inline rename state, drag-reorder state, and revision-keyed live thumbnail caches.
#[derive(Default)]
pub struct LayersPanelState {
    pub name_filter: String,
    renaming_layer: Option<LayerId>,
    rename_buf: String,
    dragging_layer: Option<(LayerId, usize)>,
    thumb_cache: HashMap<(DocumentId, LayerId), (u64, TextureHandle)>,
    mask_thumb_cache: HashMap<(DocumentId, LayerId), (u64, TextureHandle)>,
}

impl LayersPanelState {
    fn get_or_update_thumbnail(
        &mut self,
        ctx: &egui::Context,
        store: &SharedDocumentStore,
        doc: &DocumentSummary,
        layer: &LayerSummary,
    ) -> Option<TextureHandle> {
        if layer.kind != LayerKind::Raster {
            return None;
        }
        let key = (doc.id, layer.id);
        if let Some((rev, tex)) = self.thumb_cache.get(&key)
            && *rev == layer.thumb_revision
        {
            return Some(tex.clone());
        }
        let rgba = {
            let guard = store.read().ok()?;
            let real_doc = guard.get(doc.id)?;
            let real_layer = real_doc.layers.iter().find(|l| l.meta.id == layer.id)?;
            match &real_layer.content {
                LayerContent::Raster(surface) => surface.render_thumbnail(
                    THUMB_SIZE_PX,
                    real_doc.canvas_width,
                    real_doc.canvas_height,
                    real_layer.meta.offset_x,
                    real_layer.meta.offset_y,
                ),
                _ => return None,
            }
        };
        let image = ColorImage::from_rgba_unmultiplied(
            [THUMB_SIZE_PX as usize, THUMB_SIZE_PX as usize],
            &rgba,
        );
        let tex = ctx.load_texture(
            format!("v2_layer_thumb_{}_{}", doc.id.0, layer.id.0),
            image,
            TextureOptions::LINEAR,
        );
        self.thumb_cache
            .insert(key, (layer.thumb_revision, tex.clone()));
        Some(tex)
    }

    fn get_or_update_mask_thumbnail(
        &mut self,
        ctx: &egui::Context,
        store: &SharedDocumentStore,
        doc: &DocumentSummary,
        layer: &LayerSummary,
    ) -> Option<TextureHandle> {
        if !layer.has_mask {
            return None;
        }
        let key = (doc.id, layer.id);
        if let Some((rev, tex)) = self.mask_thumb_cache.get(&key)
            && *rev == layer.mask_thumb_revision
        {
            return Some(tex.clone());
        }
        let cached = fetch_layer_mask_thumbnail(store, doc.id, layer.id)?;
        let side = cached.size as usize;
        if cached.rgba8.len() != side * side * 4 {
            return None;
        }
        let image = ColorImage::from_rgba_unmultiplied([side, side], &cached.rgba8);
        let tex = ctx.load_texture(
            format!("v2_layer_mask_thumb_{}_{}", doc.id.0, layer.id.0),
            image,
            TextureOptions::LINEAR,
        );
        self.mask_thumb_cache
            .insert(key, (layer.mask_thumb_revision, tex.clone()));
        Some(tex)
    }

    pub fn prune_thumbnails(&mut self, doc: &DocumentSummary) {
        self.thumb_cache.retain(|&(doc_id, layer_id), _| {
            doc_id != doc.id || doc.layers.iter().any(|l| l.id == layer_id)
        });
        self.mask_thumb_cache.retain(|&(doc_id, layer_id), _| {
            doc_id != doc.id || doc.layers.iter().any(|l| l.id == layer_id && l.has_mask)
        });
    }
}

/// Patchy-style Layers panel:
/// - Top row: Blend Mode + Opacity %
/// - Lock + Name Filter row
/// - Middle: Scrollable hierarchical layer stack with live pixel/mask thumbnails, drag-reorder,
///   mask link/target switching, inline rename, adjustment edit, & context menu
/// - Bottom: Flat action footer (`New Layer`, `New Group`, `New Adjustment Layer`, `Add Mask`, `Duplicate`, `Delete`)
#[allow(clippy::too_many_arguments)]
pub fn show_layers_panel(
    ui: &mut Ui,
    store: &SharedDocumentStore,
    doc: Option<&DocumentSummary>,
    panel: &mut LayersPanelState,
    gesture: ActiveGesture,
    commands: &mut Vec<EditorCommand>,
    ui_command: &mut Option<CommandId>,
    edit_adjustment: &mut Option<(LayerId, AdjustmentSpec)>,
) {
    let palette = active_palette(ui.ctx());
    let locked = gesture.is_active();
    let Some(doc) = doc else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("No document open").color(palette.text_muted));
        });
        return;
    };

    panel.prune_thumbnails(doc);

    let active_layer = doc
        .active_layer_id
        .and_then(|id| doc.layers.iter().find(|l| l.id == id));

    // Blend Mode + Opacity row (Patchy blend row)
    ui.add_enabled_ui(!locked && active_layer.is_some(), |ui| {
        ui.horizontal(|ui| {
            let current_blend = active_layer.map_or(BlendMode::Normal, |l| l.blend_mode);
            ComboBox::from_id_salt("v2_layer_blend_mode")
                .width((ui.available_width() - 92.0).max(96.0))
                .selected_text(current_blend.label())
                .show_ui(ui, |ui| {
                    for mode in BlendMode::ALL {
                        if ui
                            .selectable_label(mode == current_blend, mode.label())
                            .clicked()
                            && let Some(layer) = active_layer
                        {
                            commands.push(EditorCommand::SetLayerBlendMode {
                                layer_id: layer.id,
                                blend_mode: mode,
                            });
                        }
                    }
                });

            let mut opacity_pct = active_layer.map_or(100.0, |l| (l.opacity * 100.0).round());
            ui.label(
                RichText::new("Op:")
                    .size(11.0)
                    .color(palette.text_secondary),
            );
            if ui
                .add(
                    DragValue::new(&mut opacity_pct)
                        .range(0.0..=100.0)
                        .suffix("%")
                        .max_decimals(0)
                        .speed(1.0),
                )
                .changed()
                && let Some(layer) = active_layer
            {
                commands.push(EditorCommand::SetLayerOpacity {
                    layer_id: layer.id,
                    opacity: (opacity_pct / 100.0).clamp(0.0, 1.0),
                    gesture_id: Some("v2-layer-opacity".to_owned()),
                });
            }
        });
    });

    // Lock + Name filter row (Patchy layer-panel-filter.md)
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!locked && active_layer.is_some(), |ui| {
            let is_locked = active_layer.is_some_and(|l| l.locked);
            let is_alpha_locked = active_layer.is_some_and(|l| l.alpha_lock);
            if toolbar_icon_button(
                ui,
                if is_locked { Icon::Lock } else { Icon::Unlock },
                is_locked,
                active_layer.is_some(),
                "Lock Layer",
                22.0,
            )
            .clicked()
                && let Some(layer) = active_layer
            {
                commands.push(EditorCommand::SetLayerLocked {
                    layer_id: layer.id,
                    locked: !layer.locked,
                });
            }
            if toolbar_icon_button(
                ui,
                Icon::Grid,
                is_alpha_locked,
                active_layer.is_some(),
                "Lock Transparent Pixels",
                22.0,
            )
            .clicked()
                && let Some(layer) = active_layer
            {
                commands.push(EditorCommand::SetLayerAlphaLock {
                    layer_id: layer.id,
                    alpha_lock: !layer.alpha_lock,
                });
            }
        });

        let filter_w = (ui.available_width()
            - if panel.name_filter.is_empty() {
                0.0
            } else {
                22.0
            })
        .max(60.0);
        ui.add_sized(
            [filter_w, 22.0],
            TextEdit::singleline(&mut panel.name_filter).hint_text("Filter layers…"),
        );
        if !panel.name_filter.is_empty()
            && toolbar_icon_button(ui, Icon::Close, false, true, "Clear Filter", 20.0).clicked()
        {
            panel.name_filter.clear();
        }
    });

    ui.separator();

    // Reserve footer space so footer buttons stay pinned at bottom (Patchy / AGENTS rule)
    let footer_h = 30.0;
    let list_h = (ui.available_height() - footer_h - 6.0).max(60.0);

    let depth_map = compute_layer_depths(&doc.layers);
    let hidden_by_collapsed_group = compute_collapsed_descendants(&doc.layers);
    let filter_lower = panel.name_filter.trim().to_lowercase();
    let layer_count = doc.layers.len();

    let mut drop_target: Option<(usize, f32, Rect)> = None;

    egui::ScrollArea::vertical()
        .id_salt("v2_layers_scroll")
        .auto_shrink([false, false])
        .min_scrolled_height(list_h)
        .max_height(list_h)
        .show(ui, |ui| {
            for (stack_idx, layer) in doc.layers.iter().enumerate().rev() {
                if hidden_by_collapsed_group.contains(&layer.id) {
                    continue;
                }
                if !filter_lower.is_empty() && !layer.name.to_lowercase().contains(&filter_lower) {
                    continue;
                }
                let depth = depth_map.get(&layer.id).copied().unwrap_or(0);
                let is_active = doc.active_layer_id == Some(layer.id);
                let is_selected = doc.selected_layer_ids.contains(&layer.id) || is_active;

                let thumb_tex = panel.get_or_update_thumbnail(ui.ctx(), store, doc, layer);
                let mask_tex = panel.get_or_update_mask_thumbnail(ui.ctx(), store, doc, layer);

                let row_w = ui.available_width();
                let (row_rect, row_resp) =
                    ui.allocate_exact_size(Vec2::new(row_w, 32.0), Sense::click_and_drag());
                if is_selected {
                    ui.painter().rect_filled(row_rect, 0, palette.bg_selected);
                } else if row_resp.hovered() {
                    ui.painter().rect_filled(row_rect, 0, palette.bg_hover);
                }

                // Drag-to-reorder layer stack
                if row_resp.drag_started_by(egui::PointerButton::Primary)
                    && !locked
                    && panel.renaming_layer.is_none()
                    && filter_lower.is_empty()
                {
                    panel.dragging_layer = Some((layer.id, stack_idx));
                }
                if let Some((drag_id, _)) = panel.dragging_layer
                    && drag_id != layer.id
                    && let Some(ptr) = ui.ctx().pointer_latest_pos()
                    && row_rect.contains(ptr)
                {
                    let upper_half = ptr.y < row_rect.center().y;
                    let line_y = if upper_half {
                        row_rect.top()
                    } else {
                        row_rect.bottom()
                    };
                    let target_idx = if upper_half {
                        (stack_idx + 1).min(layer_count.saturating_sub(1))
                    } else {
                        stack_idx
                    };
                    drop_target = Some((target_idx, line_y, row_rect));
                }

                let mut start_rename = false;
                let mut open_adj_edit = false;
                let mut thumb_consumed_click = false;
                ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        // Eye toggle
                        if toolbar_icon_button(
                            ui,
                            if layer.visible {
                                Icon::Eye
                            } else {
                                Icon::EyeOff
                            },
                            false,
                            !locked,
                            "Toggle Visibility",
                            22.0,
                        )
                        .clicked()
                        {
                            commands.push(EditorCommand::SetLayerVisibility {
                                layer_id: layer.id,
                                visible: !layer.visible,
                            });
                        }

                        // Tree indent
                        if depth > 0 {
                            ui.add_space(depth as f32 * 14.0);
                        }

                        // Group disclosure chevron
                        if layer.kind == LayerKind::Group {
                            let (chev_rect, chev_resp) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                            paint_icon(
                                ui.painter(),
                                chev_rect.shrink(2.0),
                                if layer.group_expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                },
                                palette.text_secondary,
                            );
                            if chev_resp.clicked() && !locked {
                                commands.push(EditorCommand::SetGroupExpanded {
                                    layer_id: layer.id,
                                    expanded: !layer.group_expanded,
                                });
                            }
                        }

                        // Clipping mask bent arrow indicator
                        if layer.clipped_to_below {
                            let (clip_rect, _) =
                                ui.allocate_exact_size(Vec2::new(10.0, 20.0), Sense::hover());
                            let c = palette.text_muted;
                            let x = clip_rect.center().x;
                            let p = ui.painter();
                            p.line_segment(
                                [
                                    Pos2::new(x, clip_rect.top() + 3.0),
                                    Pos2::new(x, clip_rect.bottom() - 4.0),
                                ],
                                Stroke::new(1.2, c),
                            );
                            p.line_segment(
                                [
                                    Pos2::new(x - 3.0, clip_rect.bottom() - 7.0),
                                    Pos2::new(x, clip_rect.bottom() - 4.0),
                                ],
                                Stroke::new(1.2, c),
                            );
                            p.line_segment(
                                [
                                    Pos2::new(x + 3.0, clip_rect.bottom() - 7.0),
                                    Pos2::new(x, clip_rect.bottom() - 4.0),
                                ],
                                Stroke::new(1.2, c),
                            );
                        }

                        // Live thumbnail (Raster) or crisp kind badge
                        let editing_pixels =
                            is_active && doc.active_edit_target == LayerEditTarget::Pixels;
                        let (thumb_rect, thumb_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if let Some(tex) = thumb_tex {
                            paint_alpha_checkerboard(ui.painter(), thumb_rect, 4.0);
                            ui.painter().image(
                                tex.id(),
                                thumb_rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                            ui.painter().rect_stroke(
                                thumb_rect,
                                0,
                                (
                                    if editing_pixels && layer.has_mask {
                                        1.5
                                    } else {
                                        1.0
                                    },
                                    if editing_pixels && layer.has_mask {
                                        palette.accent
                                    } else {
                                        palette.border_strong
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                        } else {
                            let kind_icon = match layer.kind {
                                LayerKind::Group => Icon::Folder,
                                LayerKind::Text => Icon::Text,
                                LayerKind::Vector => Icon::PenTool,
                                LayerKind::Adjustment => Icon::Sliders,
                                LayerKind::Raster => Icon::Layers,
                            };
                            paint_icon(
                                ui.painter(),
                                thumb_rect.shrink(4.0),
                                kind_icon,
                                if layer.visible {
                                    palette.text_secondary
                                } else {
                                    palette.text_muted
                                },
                            );
                            if editing_pixels && layer.has_mask {
                                ui.painter().rect_stroke(
                                    thumb_rect,
                                    0,
                                    (1.5, palette.accent),
                                    StrokeKind::Inside,
                                );
                            }
                        }
                        if thumb_resp.double_clicked()
                            && !locked
                            && layer.kind == LayerKind::Adjustment
                        {
                            open_adj_edit = true;
                            thumb_consumed_click = true;
                        } else if thumb_resp.clicked() && !locked {
                            thumb_consumed_click = true;
                            commands.push(EditorCommand::SelectLayers {
                                layer_ids: vec![layer.id],
                                active_layer_id: Some(layer.id),
                            });
                            commands.push(EditorCommand::SetLayerEditTarget {
                                layer_id: layer.id,
                                target: LayerEditTarget::Pixels,
                            });
                        }

                        // Mask link toggle + Live Mask thumbnail if present (Patchy/Photoshop)
                        if layer.has_mask {
                            let (link_rect, link_resp) =
                                ui.allocate_exact_size(Vec2::new(14.0, 20.0), Sense::click());
                            paint_mask_link_icon(
                                ui.painter(),
                                link_rect,
                                layer.mask_linked,
                                if layer.mask_linked {
                                    palette.text_secondary
                                } else {
                                    palette.text_muted
                                },
                            );
                            if link_resp
                                .on_hover_text(if layer.mask_linked {
                                    "Unlink Layer Mask"
                                } else {
                                    "Link Layer Mask"
                                })
                                .clicked()
                                && !locked
                            {
                                thumb_consumed_click = true;
                                commands.push(EditorCommand::SetLayerMaskLinked {
                                    layer_id: layer.id,
                                    linked: !layer.mask_linked,
                                });
                            }

                            let editing_mask =
                                is_active && doc.active_edit_target == LayerEditTarget::Mask;
                            let (mask_rect, mask_resp) =
                                ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                            if let Some(mtex) = mask_tex {
                                ui.painter().image(
                                    mtex.id(),
                                    mask_rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            } else {
                                ui.painter().rect_filled(mask_rect, 0, egui::Color32::WHITE);
                            }
                            ui.painter().rect_stroke(
                                mask_rect,
                                0,
                                (
                                    if editing_mask { 1.5 } else { 1.0 },
                                    if editing_mask {
                                        palette.accent
                                    } else {
                                        palette.border_strong
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                            if mask_resp.on_hover_text("Select Layer Mask").clicked() && !locked {
                                thumb_consumed_click = true;
                                commands.push(EditorCommand::SelectLayers {
                                    layer_ids: vec![layer.id],
                                    active_layer_id: Some(layer.id),
                                });
                                commands.push(EditorCommand::SetLayerEditTarget {
                                    layer_id: layer.id,
                                    target: LayerEditTarget::Mask,
                                });
                            }
                        }

                        // Inline rename or layer name
                        if panel.renaming_layer == Some(layer.id) {
                            let edit = ui.add_sized(
                                [(ui.available_width() - 20.0).max(50.0), 22.0],
                                TextEdit::singleline(&mut panel.rename_buf),
                            );
                            edit.request_focus();
                            let commit =
                                ui.input(|i| i.key_pressed(egui::Key::Enter)) || edit.lost_focus();
                            let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                            if cancel {
                                panel.renaming_layer = None;
                            } else if commit {
                                let next = panel.rename_buf.trim().to_owned();
                                if !next.is_empty() && next != layer.name {
                                    commands.push(EditorCommand::RenameLayer {
                                        layer_id: layer.id,
                                        name: next,
                                    });
                                }
                                panel.renaming_layer = None;
                            }
                        } else {
                            let name_color = if layer.visible {
                                palette.text_primary
                            } else {
                                palette.text_muted
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&layer.name).size(12.0).color(name_color),
                                )
                                .truncate(),
                            );
                        }

                        // Trailing lock indicator
                        if layer.locked {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (lock_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        lock_rect,
                                        Icon::Lock,
                                        palette.text_muted,
                                    );
                                },
                            );
                        }
                    });
                });

                if !thumb_consumed_click && row_resp.double_clicked() && !locked {
                    if layer.kind == LayerKind::Adjustment {
                        open_adj_edit = true;
                    } else {
                        start_rename = true;
                    }
                } else if !thumb_consumed_click && row_resp.clicked() && !locked {
                    let ctrl = ui.input(|i| i.modifiers.command);
                    let mut next_ids = if ctrl {
                        let mut ids = doc.selected_layer_ids.clone();
                        if let Some(pos) = ids.iter().position(|id| *id == layer.id) {
                            if ids.len() > 1 {
                                ids.remove(pos);
                            }
                        } else {
                            ids.push(layer.id);
                        }
                        ids
                    } else {
                        vec![layer.id]
                    };
                    if next_ids.is_empty() {
                        next_ids.push(layer.id);
                    }
                    commands.push(EditorCommand::SelectLayers {
                        layer_ids: next_ids,
                        active_layer_id: Some(layer.id),
                    });
                    if doc.active_edit_target != LayerEditTarget::Pixels {
                        commands.push(EditorCommand::SetLayerEditTarget {
                            layer_id: layer.id,
                            target: LayerEditTarget::Pixels,
                        });
                    }
                }

                // Right-click layer context menu (Patchy layer-panel.md)
                row_resp.context_menu(|ui| {
                    crate::menus::apply_menu_popup_style(ui);
                    if layer.kind == LayerKind::Adjustment
                        && ui.button("Edit Adjustment…").clicked()
                    {
                        open_adj_edit = true;
                        ui.close();
                    }
                    if ui.button("Rename Layer").clicked() {
                        start_rename = true;
                        ui.close();
                    }
                    if ui.button("Duplicate Layer").clicked() {
                        commands.push(EditorCommand::DuplicateLayer { layer_id: layer.id });
                        ui.close();
                    }
                    if ui
                        .button(if layer.clipped_to_below {
                            "Release Clipping Mask"
                        } else {
                            "Create Clipping Mask"
                        })
                        .clicked()
                    {
                        commands.push(EditorCommand::SetLayerClipped {
                            layer_id: layer.id,
                            clipped: !layer.clipped_to_below,
                        });
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add_enabled(stack_idx + 1 < layer_count, egui::Button::new("Move Up"))
                        .clicked()
                    {
                        commands.push(EditorCommand::ReorderLayer {
                            layer_id: layer.id,
                            new_index: stack_idx + 1,
                        });
                        ui.close();
                    }
                    if ui
                        .add_enabled(stack_idx > 0, egui::Button::new("Move Down"))
                        .clicked()
                    {
                        commands.push(EditorCommand::ReorderLayer {
                            layer_id: layer.id,
                            new_index: stack_idx - 1,
                        });
                        ui.close();
                    }
                    ui.separator();
                    if layer.has_mask {
                        if ui.button("Delete Layer Mask").clicked() {
                            commands.push(EditorCommand::RemoveLayerMask { layer_id: layer.id });
                            ui.close();
                        }
                    } else if ui.button("Add Layer Mask").clicked() {
                        commands.push(EditorCommand::AddLayerMask {
                            layer_id: layer.id,
                            mode: LayerMaskMode::RevealAll,
                        });
                        ui.close();
                    }
                    if ui
                        .button(if layer.locked {
                            "Unlock Layer"
                        } else {
                            "Lock Layer"
                        })
                        .clicked()
                    {
                        commands.push(EditorCommand::SetLayerLocked {
                            layer_id: layer.id,
                            locked: !layer.locked,
                        });
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Delete Layer").clicked() {
                        commands.push(EditorCommand::DeleteLayer { layer_id: layer.id });
                        ui.close();
                    }
                });

                if open_adj_edit
                    && let Ok(guard) = store.read()
                    && let Some(real_doc) = guard.get(doc.id)
                    && let Some(real_layer) = real_doc.layers.iter().find(|l| l.meta.id == layer.id)
                    && let Some(spec) = real_layer.adjustment_spec()
                {
                    *edit_adjustment = Some((layer.id, spec.clone()));
                }
                if start_rename {
                    panel.renaming_layer = Some(layer.id);
                    panel.rename_buf = layer.name.clone();
                }
            }

            if let Some((_, line_y, target_rect)) = drop_target {
                ui.painter().hline(
                    target_rect.x_range(),
                    line_y,
                    Stroke::new(2.0, palette.accent),
                );
            }
        });

    if let Some((drag_id, orig_idx)) = panel.dragging_layer
        && ui.input(|i| i.pointer.any_released())
    {
        panel.dragging_layer = None;
        if let Some((target_idx, _, _)) = drop_target
            && target_idx != orig_idx
        {
            commands.push(EditorCommand::ReorderLayer {
                layer_id: drag_id,
                new_index: target_idx,
            });
        }
    }

    ui.separator();

    // Footer action strip (Patchy layers footer)
    ui.horizontal(|ui| {
        if patchy_icon_button(
            ui,
            PatchyIcon::NewLayer,
            false,
            !locked,
            "New Layer (Ctrl+Shift+N)",
            24.0,
        )
        .clicked()
        {
            *ui_command = Some(CommandId::NewLayer);
        }
        if patchy_icon_button(
            ui,
            PatchyIcon::NewGroup,
            false,
            !locked,
            "New Group (Ctrl+G)",
            24.0,
        )
        .clicked()
        {
            *ui_command = Some(CommandId::NewLayerGroup);
        }
        if patchy_icon_button(
            ui,
            PatchyIcon::Mask,
            false,
            !locked && active_layer.is_some(),
            "Add Layer Mask",
            24.0,
        )
        .clicked()
        {
            *ui_command = Some(CommandId::AddLayerMask);
        }
        ui.add_enabled_ui(!locked, |ui| {
            ui.menu_button("Adj", |ui| {
                crate::menus::apply_menu_popup_style(ui);
                let items = [
                    (
                        "Brightness/Contrast…",
                        AdjustmentMenuKind::BrightnessContrast,
                    ),
                    ("Levels…", AdjustmentMenuKind::Levels),
                    ("Curves…", AdjustmentMenuKind::Curves),
                    ("Exposure…", AdjustmentMenuKind::Exposure),
                    ("Vibrance…", AdjustmentMenuKind::Vibrance),
                    ("Hue/Saturation…", AdjustmentMenuKind::HueSaturation),
                    ("Color Balance…", AdjustmentMenuKind::ColorBalance),
                    ("Black & White…", AdjustmentMenuKind::BlackAndWhite),
                    ("Photo Filter…", AdjustmentMenuKind::PhotoFilter),
                    ("Channel Mixer…", AdjustmentMenuKind::ChannelMixer),
                    ("Color Lookup…", AdjustmentMenuKind::ColorLookup),
                    ("Invert", AdjustmentMenuKind::Invert),
                    ("Posterize…", AdjustmentMenuKind::Posterize),
                    ("Threshold…", AdjustmentMenuKind::Threshold),
                    ("Gradient Map…", AdjustmentMenuKind::GradientMap),
                    ("Selective Color…", AdjustmentMenuKind::SelectiveColor),
                    ("Desaturate", AdjustmentMenuKind::Desaturate),
                ];
                for (label, kind) in items {
                    if ui.add(egui::Button::new(label)).clicked() {
                        *ui_command = Some(CommandId::NewAdjustmentLayer(kind));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("New Adjustment Layer");
        });
        if patchy_icon_button(
            ui,
            PatchyIcon::Duplicate,
            false,
            !locked && active_layer.is_some(),
            "Duplicate Layer (Ctrl+J)",
            24.0,
        )
        .clicked()
        {
            *ui_command = Some(CommandId::DuplicateLayer);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if patchy_icon_button(
                ui,
                PatchyIcon::Trash,
                false,
                !locked && active_layer.is_some(),
                "Delete Layer",
                24.0,
            )
            .clicked()
            {
                *ui_command = Some(CommandId::DeleteLayer);
            }
        });
    });
}

fn paint_mask_link_icon(painter: &egui::Painter, rect: Rect, linked: bool, color: egui::Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.2, color);
    if linked {
        // Two interlocked vertical capsules
        let top = Rect::from_center_size(Pos2::new(c.x, c.y - 2.5), Vec2::new(5.0, 6.0));
        let bot = Rect::from_center_size(Pos2::new(c.x, c.y + 2.5), Vec2::new(5.0, 6.0));
        painter.rect_stroke(top, 2, stroke, StrokeKind::Middle);
        painter.rect_stroke(bot, 2, stroke, StrokeKind::Middle);
    } else {
        // Subtle dot indicating unlinked
        painter.circle_stroke(c, 2.0, stroke);
    }
}

fn compute_layer_depths(layers: &[LayerSummary]) -> HashMap<LayerId, usize> {
    let parent_by_id: HashMap<LayerId, Option<LayerId>> =
        layers.iter().map(|l| (l.id, l.parent_id)).collect();
    let mut depths = HashMap::with_capacity(layers.len());
    for layer in layers {
        let mut depth = 0;
        let mut cursor = layer.parent_id;
        while let Some(pid) = cursor {
            if depth > 16 {
                break;
            }
            depth += 1;
            cursor = parent_by_id.get(&pid).copied().flatten();
        }
        depths.insert(layer.id, depth);
    }
    depths
}

fn compute_collapsed_descendants(layers: &[LayerSummary]) -> HashSet<LayerId> {
    let by_id: HashMap<LayerId, &LayerSummary> = layers.iter().map(|l| (l.id, l)).collect();
    let mut hidden = HashSet::new();
    for layer in layers {
        let mut cursor = layer.parent_id;
        let mut guard = 0;
        while let Some(pid) = cursor {
            guard += 1;
            if guard > 16 {
                break;
            }
            if let Some(parent) = by_id.get(&pid) {
                if !parent.group_expanded {
                    hidden.insert(layer.id);
                    break;
                }
                cursor = parent.parent_id;
            } else {
                break;
            }
        }
    }
    hidden
}
