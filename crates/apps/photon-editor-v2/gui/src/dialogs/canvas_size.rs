use comp_egui_kit::{
    ButtonVariant, ColorPresetOption, DesignTokens, DialogAction, DialogFooterButton,
    DialogFooterSpec, RATIO_PRESETS, SizeBinding, SizeField, active_palette, color_picker_dialog,
    fit_ratio_to_grid, format_ratio, lora_presets_for, preset_color_dropdown, setting_row,
    sharp_modal_dialog_opts, width_height_ratio,
};
use editor_protocol::EditorCommand;
use egui::{
    Color32, ComboBox, CornerRadius, Painter, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

const MAX_SIDE: u32 = 16_384;

const EXT_BACKGROUNDS: [ColorPresetOption<'static>; 5] = [
    ColorPresetOption {
        label: "Keep Current",
        swatch_rgb: None,
        is_checkerboard: false,
        is_custom: false,
    },
    ColorPresetOption {
        label: "Transparent",
        swatch_rgb: None,
        is_checkerboard: true,
        is_custom: false,
    },
    ColorPresetOption {
        label: "White",
        swatch_rgb: Some([255; 3]),
        is_checkerboard: false,
        is_custom: false,
    },
    ColorPresetOption {
        label: "Black",
        swatch_rgb: Some([0; 3]),
        is_checkerboard: false,
        is_custom: false,
    },
    ColorPresetOption {
        label: "Custom…",
        swatch_rgb: None,
        is_checkerboard: false,
        is_custom: true,
    },
];

/// Classic Photon Canvas Size dialog (`Ctrl+Alt+C`):
/// 2-column `setting_row` grid aligned to one right edge:
/// `Current`, `Width / Height / Ratio` (`SizeBinding`), `Preset` (Ratio + LoRA 1024/768),
/// vector 3×3 `Anchor` grid, `Background` color dropdown, and `Live Preview | Reset — Apply | Cancel`.
pub struct CanvasSizeDialog {
    open: bool,
    orig_w: u32,
    orig_h: u32,
    binding: SizeBinding,
    anchor_col: usize,
    anchor_row: usize,
    bg_choice: usize,
    custom_rgb: [u8; 3],
    picker_open: bool,
    live_preview: bool,
}

impl Default for CanvasSizeDialog {
    fn default() -> Self {
        Self {
            open: false,
            orig_w: 1024,
            orig_h: 768,
            binding: SizeBinding::new(1024, 768),
            anchor_col: 1,
            anchor_row: 1,
            bg_choice: 0,
            custom_rgb: [255, 255, 255],
            picker_open: false,
            live_preview: true,
        }
    }
}

impl CanvasSizeDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, width: u32, height: u32) {
        self.orig_w = width.max(1);
        self.orig_h = height.max(1);
        self.binding.reset(self.orig_w, self.orig_h);
        self.anchor_col = 1;
        self.anchor_row = 1;
        self.open = true;
    }

    fn effective_dimensions(&self) -> (u32, u32) {
        let [w, h] = self.binding.pixel_size();
        (w.clamp(1, MAX_SIDE), h.clamp(1, MAX_SIDE))
    }

    /// Returns the live preview canvas rectangle `[x0, y0, x1, y1]` in document pixel space
    /// when the dialog is open and `Live Preview` is enabled.
    pub fn live_preview_rect(&self) -> Option<[f32; 4]> {
        if !self.open || !self.live_preview {
            return None;
        }
        let (new_w, new_h) = self.effective_dimensions();
        let anchor_x = self.anchor_col as f32 * 0.5;
        let anchor_y = self.anchor_row as f32 * 0.5;
        let x0 = -(new_w as f32 - self.orig_w as f32) * anchor_x;
        let y0 = -(new_h as f32 - self.orig_h as f32) * anchor_y;
        Some([x0, y0, x0 + new_w as f32, y0 + new_h as f32])
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<EditorCommand> {
        if !self.open {
            return None;
        }
        let picker_was_open = self.picker_open;
        if color_picker_dialog(
            ctx,
            "v2-canvas-ext-color",
            &mut self.picker_open,
            &mut self.custom_rgb,
        )
        .applied
        {
            self.bg_choice = 4;
        }

        let footer = DialogFooterSpec::custom(
            vec![
                DialogFooterButton::new(
                    DialogAction::Extra(1),
                    if self.live_preview {
                        "Live Preview: On"
                    } else {
                        "Live Preview: Off"
                    },
                    ButtonVariant::Secondary,
                )
                .with_selected(self.live_preview)
                .with_enabled(!picker_was_open),
                DialogFooterButton::new(DialogAction::Extra(0), "Reset", ButtonVariant::Secondary)
                    .with_enabled(!picker_was_open),
            ],
            vec![
                DialogFooterButton::new(DialogAction::Ok, "Apply", ButtonVariant::Primary)
                    .with_enabled(!picker_was_open),
                DialogFooterButton::new(DialogAction::Cancel, "Cancel", ButtonVariant::Secondary)
                    .with_enabled(!picker_was_open),
            ],
        );

        let mut open = self.open;
        let palette = active_palette(ctx);
        let outcome = sharp_modal_dialog_opts(
            ctx,
            "v2-canvas-size",
            "Canvas Size",
            420.0,
            400.0,
            true,
            &mut open,
            &footer,
            |ui| {
                ui.add_enabled_ui(!picker_was_open, |ui| {
                    let (target_w, target_h) = self.effective_dimensions();

                    setting_row(ui, "Current", |ui, _ctrl_w| {
                        ui.label(
                            RichText::new(format!("{} × {} px", self.orig_w, self.orig_h))
                                .color(palette.text_secondary),
                        );
                    });

                    let mut size_nodes = Vec::new();
                    ui.push_id("v2_canvas_size_binding", |ui| {
                        width_height_ratio(ui, &mut self.binding, &mut size_nodes);
                    });

                    ui.add_space(4.0);
                    let src_dims = [self.orig_w.max(1), self.orig_h.max(1)];
                    let presets_1024 = lora_presets_for(1024, Some(src_dims));
                    let presets_768 = lora_presets_for(768, Some(src_dims));
                    let active_ratio = (!self.binding.blank
                        && self.binding.locks.is_locked(SizeField::Ratio))
                    .then_some(self.binding.ratio.max(1e-4));
                    let preset_label = if let Some(r) = active_ratio {
                        RATIO_PRESETS
                            .iter()
                            .find(|(_, pr)| (*pr - r).abs() < 1e-3)
                            .map(|(lbl, _)| format!("{lbl} · {target_w}×{target_h}"))
                            .unwrap_or_else(|| {
                                format!("{} · {target_w}×{target_h}", format_ratio(r))
                            })
                    } else if let Some(p) = presets_1024
                        .iter()
                        .chain(presets_768.iter())
                        .find(|p| p.width == target_w && p.height == target_h)
                    {
                        format!("{} · {}×{}", p.label, p.width, p.height)
                    } else if (target_w, target_h) != (self.orig_w, self.orig_h) {
                        format!("Custom · {target_w}×{target_h}")
                    } else {
                        "Free".to_owned()
                    };

                    setting_row(ui, "Preset", |ui, ctrl_w| {
                        ComboBox::from_id_salt("v2_canvas_size_preset")
                            .width(ctrl_w)
                            .truncate()
                            .selected_text(&preset_label)
                            .show_ui(ui, |ui| {
                                let is_free = active_ratio.is_none();
                                if ui.selectable_label(is_free, "Free").clicked()
                                    && self.binding.locks.is_locked(SizeField::Ratio)
                                {
                                    self.binding.toggle_lock(SizeField::Ratio);
                                }
                                for (lbl, r) in RATIO_PRESETS {
                                    let [pw_r, ph_r] = fit_ratio_to_grid(r, src_dims);
                                    let selected =
                                        active_ratio.is_some_and(|cur| (cur - r).abs() < 1e-3);
                                    if ui
                                        .selectable_label(
                                            selected,
                                            format!("{lbl} · {pw_r}×{ph_r}"),
                                        )
                                        .clicked()
                                    {
                                        if !self.binding.locks.is_locked(SizeField::Ratio) {
                                            if self.binding.locks.locked_count() >= 2 {
                                                self.binding.toggle_lock(SizeField::Height);
                                            }
                                            self.binding.toggle_lock(SizeField::Ratio);
                                        }
                                        self.binding.set_ratio_value(r);
                                        self.binding.set_pixels_preserving_ratio(
                                            pw_r.clamp(16, MAX_SIDE),
                                            ph_r.clamp(16, MAX_SIDE),
                                            false,
                                        );
                                    }
                                }
                                ui.separator();
                                ui.label(
                                    RichText::new("LoRA 1024")
                                        .size(DesignTokens::TEXT_CAPTION)
                                        .color(palette.text_muted),
                                );
                                for p in &presets_1024 {
                                    let selected = p.width == target_w && p.height == target_h;
                                    if ui
                                        .selectable_label(
                                            selected,
                                            format!("{} · {}×{}", p.label, p.width, p.height),
                                        )
                                        .clicked()
                                    {
                                        if self.binding.locks.is_locked(SizeField::Ratio) {
                                            self.binding.toggle_lock(SizeField::Ratio);
                                        }
                                        self.binding.set_pixels(
                                            p.width.clamp(16, MAX_SIDE),
                                            p.height.clamp(16, MAX_SIDE),
                                        );
                                    }
                                }
                                ui.separator();
                                ui.label(
                                    RichText::new("LoRA 768")
                                        .size(DesignTokens::TEXT_CAPTION)
                                        .color(palette.text_muted),
                                );
                                for p in &presets_768 {
                                    let selected = p.width == target_w && p.height == target_h;
                                    if ui
                                        .selectable_label(
                                            selected,
                                            format!("{} · {}×{}", p.label, p.width, p.height),
                                        )
                                        .clicked()
                                    {
                                        if self.binding.locks.is_locked(SizeField::Ratio) {
                                            self.binding.toggle_lock(SizeField::Ratio);
                                        }
                                        self.binding.set_pixels(
                                            p.width.clamp(16, MAX_SIDE),
                                            p.height.clamp(16, MAX_SIDE),
                                        );
                                    }
                                }
                            });
                    });

                    // Anchor 3x3 row aligned with setting_row columns
                    ui.add_space(4.0);
                    let row_w = ui.available_width().max(200.0);
                    let label_w = (row_w * 0.36).clamp(96.0, 156.0);
                    let gap = 8.0_f32;
                    let cell = 30.0_f32;
                    let cell_gap = 2.0_f32;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.add_sized(
                            [label_w, DesignTokens::CONTROL_HEIGHT],
                            egui::Label::new(
                                RichText::new("Anchor")
                                    .size(DesignTokens::TEXT_CONTROL)
                                    .color(palette.text_secondary),
                            ),
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(cell_gap);
                            for row in 0..3 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::splat(cell_gap);
                                    for col in 0..3 {
                                        let is_anchor =
                                            row == self.anchor_row && col == self.anchor_col;
                                        let (rect, resp) = ui
                                            .allocate_exact_size(Vec2::splat(cell), Sense::click());
                                        let fill = if is_anchor {
                                            palette.bg_selected
                                        } else if resp.hovered() {
                                            palette.bg_hover
                                        } else {
                                            palette.bg_elevated
                                        };
                                        let border = if is_anchor {
                                            palette.accent
                                        } else {
                                            palette.border_strong
                                        };
                                        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::ZERO,
                                            (1.0, border),
                                            StrokeKind::Inside,
                                        );
                                        paint_anchor_vector(
                                            ui.painter(),
                                            rect,
                                            col as i32 - self.anchor_col as i32,
                                            row as i32 - self.anchor_row as i32,
                                            if is_anchor {
                                                palette.accent
                                            } else {
                                                palette.text_secondary
                                            },
                                        );
                                        if resp.clicked() {
                                            self.anchor_col = col;
                                            self.anchor_row = row;
                                        }
                                    }
                                });
                            }
                        });
                    });

                    ui.add_space(4.0);
                    setting_row(ui, "Background", |ui, ctrl_w| {
                        let out = preset_color_dropdown(
                            ui,
                            "v2_canvas_ext_bg",
                            &EXT_BACKGROUNDS,
                            self.bg_choice,
                            self.custom_rgb,
                            ctrl_w,
                        );
                        if let Some(idx) = out.selected_index {
                            self.bg_choice = idx;
                        }
                        self.picker_open |= out.open_custom_picker;
                    });
                });
            },
        );
        self.open = open;
        let outcome = outcome?;

        if outcome.action == Some(DialogAction::Extra(1)) {
            self.live_preview = !self.live_preview;
            return None;
        }
        if outcome.action == Some(DialogAction::Extra(0)) {
            self.binding.reset(self.orig_w, self.orig_h);
            self.anchor_col = 1;
            self.anchor_row = 1;
            self.bg_choice = 0;
            return None;
        }
        let submit = !picker_was_open
            && !self.picker_open
            && (outcome.action == Some(DialogAction::Ok)
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)));
        if outcome.action == Some(DialogAction::Cancel) || submit {
            self.open = false;
        }
        if submit {
            let (width, height) = self.effective_dimensions();
            let background = match self.bg_choice {
                0 => None,
                1 => Some(None),
                2 => Some(Some([255, 255, 255])),
                3 => Some(Some([0, 0, 0])),
                _ => Some(Some(self.custom_rgb)),
            };
            Some(EditorCommand::ResizeCanvas {
                width,
                height,
                anchor_x: self.anchor_col as f32 * 0.5,
                anchor_y: self.anchor_row as f32 * 0.5,
                background,
            })
        } else {
            None
        }
    }
}

/// Paints a crisp vector center dot or directional arrow inside a 3×3 anchor cell
/// (independent of font glyphs — zero missing-glyph boxes).
fn paint_anchor_vector(painter: &Painter, rect: Rect, dx: i32, dy: i32, color: Color32) {
    let center = rect.center();
    let sx = dx.signum();
    let sy = dy.signum();
    if sx == 0 && sy == 0 {
        painter.circle_filled(center, 3.8, color);
        return;
    }
    if dx.abs() > 1 || dy.abs() > 1 {
        return;
    }
    let dir = Vec2::new(sx as f32, sy as f32).normalized();
    let perp = Vec2::new(-dir.y, dir.x);
    let half_len = 5.5;
    let start = center - dir * half_len;
    let tip = center + dir * half_len;
    let stroke = Stroke::new(1.5, color);
    painter.line_segment([start, tip], stroke);

    let head_base = tip - dir * 3.8;
    let left_wing = head_base + perp * 3.2;
    let right_wing = head_base - perp * 3.2;
    painter.line_segment([tip, left_wing], stroke);
    painter.line_segment([tip, right_wing], stroke);
}
