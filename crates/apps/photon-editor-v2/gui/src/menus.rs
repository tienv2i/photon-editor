use editor_protocol::{DocumentSummary, EditorState};
use egui::{Button, Frame, Margin, Ui};

use crate::commands::{
    AdjustmentMenuKind, CommandId, FilterMenuKind, command_def, is_command_enabled, shortcut_text,
};
use crate::session::{ActiveGesture, DocumentSession, ThemeChoice, WorkspaceUiState};

#[derive(Default)]
pub struct MenuOutcome {
    pub command: Option<CommandId>,
    pub open_recent: Option<String>,
    pub clear_recent: bool,
    pub set_theme: Option<ThemeChoice>,
}

/// Unified padding, spacing, row height, and width for all dropdown & context menus in v2.
pub fn apply_menu_popup_style(ui: &mut Ui) {
    let sp = ui.spacing_mut();
    sp.button_padding = egui::vec2(10.0, 4.0);
    sp.item_spacing = egui::vec2(8.0, 2.0);
    sp.interact_size.y = 24.0;
    sp.menu_margin = Margin::same(4);
    sp.menu_spacing = 2.0;
    ui.set_min_width(210.0);
}

fn menu_popup(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    ui.menu_button(title, |ui| {
        apply_menu_popup_style(ui);
        add_contents(ui);
    });
}

pub fn show_menu_bar(
    ui: &mut Ui,
    frame: Frame,
    state: &EditorState,
    doc: Option<&DocumentSummary>,
    session: Option<&DocumentSession>,
    ui_state: &WorkspaceUiState,
    gesture: ActiveGesture,
) -> MenuOutcome {
    let mut out = MenuOutcome::default();
    let resp = egui::Panel::top("menu_bar")
        .exact_size(30.0)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    menu_popup(ui, "File", |ui| {
                        menu_cmd(ui, CommandId::NewDocument, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::OpenFile, doc, gesture, &mut out.command);
                        menu_popup(ui, "Open Recent", |ui| {
                            if ui_state.recent_files.is_empty() {
                                ui.add_enabled(false, Button::new("No Recent Files"));
                            } else {
                                for path in ui_state.recent_files.iter().take(12) {
                                    let name = std::path::Path::new(path)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(path);
                                    if ui.add(Button::new(name)).on_hover_text(path).clicked() {
                                        out.open_recent = Some(path.clone());
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.add(Button::new("Clear Recent Files")).clicked() {
                                    out.clear_recent = true;
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        menu_cmd(ui, CommandId::SaveDocument, doc, gesture, &mut out.command);
                        menu_cmd(
                            ui,
                            CommandId::SaveDocumentAs,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_cmd(
                            ui,
                            CommandId::ExportDocument,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_cmd(ui, CommandId::CloseDocument, doc, gesture, &mut out.command);
                        ui.separator();
                        menu_cmd(ui, CommandId::Quit, doc, gesture, &mut out.command);
                    });

                    menu_popup(ui, "Edit", |ui| {
                        menu_cmd(ui, CommandId::Undo, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::Redo, doc, gesture, &mut out.command);
                        ui.separator();
                        menu_cmd(ui, CommandId::Cut, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::Copy, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::CopyMerged, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::Paste, doc, gesture, &mut out.command);
                        menu_cmd(
                            ui,
                            CommandId::PasteIntoSelection,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_cmd(ui, CommandId::FreeTransform, doc, gesture, &mut out.command);
                        ui.separator();
                        menu_cmd(ui, CommandId::SwapColors, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::ResetColors, doc, gesture, &mut out.command);
                    });

                    menu_popup(ui, "Image", |ui| {
                        menu_popup(ui, "Adjustments", |ui| {
                            // Tonal adjustments (exact Patchy order)
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::BrightnessContrast),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Levels),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Curves),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Exposure),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            // Color adjustments
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Vibrance),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::HueSaturation),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::ColorBalance),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::BlackAndWhite),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::PhotoFilter),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::ChannelMixer),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::ColorLookup),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            // Remapping adjustments
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Invert),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Posterize),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Threshold),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::GradientMap),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::SelectiveColor),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            // One-step & Auto adjustments
                            menu_cmd(
                                ui,
                                CommandId::Adjust(AdjustmentMenuKind::Desaturate),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(ui, CommandId::AutoTone, doc, gesture, &mut out.command);
                            menu_cmd(ui, CommandId::AutoContrast, doc, gesture, &mut out.command);
                            menu_cmd(ui, CommandId::AutoColor, doc, gesture, &mut out.command);
                        });
                        ui.separator();
                        menu_cmd(ui, CommandId::ImageSize, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::CanvasSize, doc, gesture, &mut out.command);
                        menu_popup(ui, "Rotate / Flip", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::ImageRotate90Cw,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::ImageRotate90Ccw,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::ImageRotate180,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            menu_cmd(
                                ui,
                                CommandId::ImageFlipHorizontal,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::ImageFlipVertical,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_cmd(
                            ui,
                            CommandId::CropToSelection,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_cmd(
                            ui,
                            CommandId::DuplicateDocument,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                    });

                    menu_popup(ui, "Layer", |ui| {
                        menu_popup(ui, "New", |ui| {
                            menu_cmd(ui, CommandId::NewLayer, doc, gesture, &mut out.command);
                            menu_cmd(ui, CommandId::NewLayerGroup, doc, gesture, &mut out.command);
                            ui.separator();
                            menu_cmd(ui, CommandId::LayerViaCopy, doc, gesture, &mut out.command);
                            menu_cmd(ui, CommandId::LayerViaCut, doc, gesture, &mut out.command);
                        });
                        menu_popup(ui, "New Adjustment Layer", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(
                                    AdjustmentMenuKind::BrightnessContrast,
                                ),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Levels),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Curves),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Exposure),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Vibrance),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::HueSaturation),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::ColorBalance),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::BlackAndWhite),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::PhotoFilter),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::ChannelMixer),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::ColorLookup),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Invert),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Posterize),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Threshold),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::GradientMap),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::SelectiveColor),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Desaturate),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_cmd(
                            ui,
                            CommandId::DuplicateLayer,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_cmd(ui, CommandId::DeleteLayer, doc, gesture, &mut out.command);
                        ui.separator();
                        menu_popup(ui, "Layer Mask", |ui| {
                            menu_cmd(ui, CommandId::AddLayerMask, doc, gesture, &mut out.command);
                            menu_cmd(
                                ui,
                                CommandId::AddLayerMaskHideAll,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::AddLayerMaskFromSelection,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            menu_cmd(
                                ui,
                                CommandId::ApplyLayerMask,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::DeleteLayerMask,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::InvertLayerMask,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_popup(ui, "Rotate / Flip", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::LayerRotate90Cw,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::LayerRotate90Ccw,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::LayerRotate180,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            ui.separator();
                            menu_cmd(
                                ui,
                                CommandId::LayerFlipHorizontal,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::LayerFlipVertical,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_cmd(
                            ui,
                            CommandId::FitLayerToCanvas,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                    });

                    menu_popup(ui, "Select", |ui| {
                        menu_cmd(ui, CommandId::SelectAll, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::Deselect, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::Reselect, doc, gesture, &mut out.command);
                        menu_cmd(
                            ui,
                            CommandId::InvertSelection,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_cmd(
                            ui,
                            CommandId::FillSelectionForeground,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_cmd(
                            ui,
                            CommandId::ClearSelectionPixels,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_check(
                            ui,
                            CommandId::ToggleQuickMask,
                            state.quick_mask_mode,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                    });

                    menu_popup(ui, "Filter", |ui| {
                        menu_cmd(
                            ui,
                            CommandId::RepeatLastFilter,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_popup(ui, "Blur", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::GaussianBlur),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::BoxBlur),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::MotionBlur),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_popup(ui, "Sharpen", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::UnsharpMask),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::Sharpen),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_popup(ui, "Noise", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::AddNoise),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::Median),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_popup(ui, "Pixelate", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::Mosaic),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        menu_popup(ui, "Other", |ui| {
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::HighPass),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_cmd(
                                ui,
                                CommandId::Filter(FilterMenuKind::Vignette),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                    });

                    menu_popup(ui, "View", |ui| {
                        menu_cmd(ui, CommandId::ZoomIn, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::ZoomOut, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::FitOnScreen, doc, gesture, &mut out.command);
                        menu_cmd(ui, CommandId::ActualPixels, doc, gesture, &mut out.command);
                        ui.separator();
                        menu_check(
                            ui,
                            CommandId::ToggleExtras,
                            session.is_none_or(|s| s.extras_visible),
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_popup(ui, "Show", |ui| {
                            menu_check(
                                ui,
                                CommandId::ToggleGuides,
                                state.show_guides,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_check(
                                ui,
                                CommandId::ToggleGrid,
                                state.show_grid,
                                doc,
                                gesture,
                                &mut out.command,
                            );
                            menu_check(
                                ui,
                                CommandId::TogglePixelGrid,
                                session.is_none_or(|s| s.pixel_grid_visible),
                                doc,
                                gesture,
                                &mut out.command,
                            );
                        });
                        ui.separator();
                        menu_check(
                            ui,
                            CommandId::ToggleRulers,
                            state.show_rulers,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_cmd(ui, CommandId::ClearGuides, doc, gesture, &mut out.command);
                        menu_check(
                            ui,
                            CommandId::ToggleSnap,
                            state.snap_enabled,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                    });

                    menu_popup(ui, "Window", |ui| {
                        menu_check(
                            ui,
                            CommandId::ToggleColorPanel,
                            ui_state.color_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_check(
                            ui,
                            CommandId::ToggleHistoryPanel,
                            ui_state.history_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_check(
                            ui,
                            CommandId::ToggleInfoPanel,
                            ui_state.info_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_check(
                            ui,
                            CommandId::ToggleLayersPanel,
                            ui_state.layers_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_check(
                            ui,
                            CommandId::TogglePropertiesPanel,
                            ui_state.properties_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_check(
                            ui,
                            CommandId::ToggleToolPalette,
                            ui_state.tool_palette_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_check(
                            ui,
                            CommandId::ToggleOptionsBar,
                            ui_state.options_bar_visible,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        ui.separator();
                        menu_check(
                            ui,
                            CommandId::TogglePanelTitles,
                            ui_state.show_panel_titles,
                            doc,
                            gesture,
                            &mut out.command,
                        );
                        menu_cmd(ui, CommandId::ResetPanels, doc, gesture, &mut out.command);
                        ui.separator();
                        menu_popup(ui, "Theme", |ui| {
                            let dark_label = if ui_state.theme == ThemeChoice::Dark {
                                "*  Dark"
                            } else {
                                "    Dark"
                            };
                            if ui.add(Button::new(dark_label)).clicked() {
                                out.set_theme = Some(ThemeChoice::Dark);
                                ui.close();
                            }
                            let light_label = if ui_state.theme == ThemeChoice::Light {
                                "*  Light"
                            } else {
                                "    Light"
                            };
                            if ui.add(Button::new(light_label)).clicked() {
                                out.set_theme = Some(ThemeChoice::Light);
                                ui.close();
                            }
                        });
                    });

                    menu_popup(ui, "Help", |ui| {
                        menu_cmd(ui, CommandId::CommandSearch, doc, gesture, &mut out.command);
                        ui.separator();
                        ui.add_enabled(false, Button::new("Photon Editor v2 (Patchy Layout Core)"));
                    });
                });
            });
        });
    let r = resp.response.rect;
    let border = comp_egui_kit::active_palette(ui.ctx()).border;
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        egui::Stroke::new(1.0, border),
    );
    out
}

fn menu_cmd(
    ui: &mut Ui,
    id: CommandId,
    doc: Option<&DocumentSummary>,
    gesture: ActiveGesture,
    selected: &mut Option<CommandId>,
) {
    let label = command_def(id).map_or("", |d| d.label);
    let enabled = is_command_enabled(id, doc, gesture);
    let mut btn = Button::new(label);
    let shortcut = shortcut_text(id);
    if !shortcut.is_empty() {
        btn = btn.shortcut_text(shortcut);
    }
    if ui.add_enabled(enabled, btn).clicked() {
        *selected = Some(id);
        ui.close();
    }
}

fn menu_check(
    ui: &mut Ui,
    id: CommandId,
    checked: bool,
    doc: Option<&DocumentSummary>,
    gesture: ActiveGesture,
    selected: &mut Option<CommandId>,
) {
    let label = command_def(id).map_or("", |d| d.label);
    let enabled = is_command_enabled(id, doc, gesture);
    let text = if checked {
        format!("*  {label}")
    } else {
        format!("    {label}")
    };
    let mut btn = Button::new(text);
    let shortcut = shortcut_text(id);
    if !shortcut.is_empty() {
        btn = btn.shortcut_text(shortcut);
    }
    if ui.add_enabled(enabled, btn).clicked() {
        *selected = Some(id);
        ui.close();
    }
}

pub fn menu_bar_frame(ui: &Ui) -> Frame {
    let palette = comp_egui_kit::active_palette(ui.ctx());
    Frame::new()
        .fill(palette.bg_surface)
        .inner_margin(Margin::symmetric(8, 3))
}
