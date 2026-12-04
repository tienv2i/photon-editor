use comp_egui_kit::{
    ButtonVariant, DialogAction, DialogFooterButton, DialogFooterSpec, PAPER_PRESETS,
    STANDARD_SIZE_PRESETS, SizeBinding, active_palette, setting_row, sharp_modal_dialog_opts,
    width_height_ratio,
};
use editor_protocol::{EditorCommand, EditorResample};
use egui::{ComboBox, RichText};

/// Image Size dialog (`Ctrl+Alt+I`) combining Photon's `SizeBinding` (`W / H / Ratio` constraints),
/// shared `STANDARD_SIZE_PRESETS` / `PAPER_PRESETS`, and Rule #16 footer
/// (`Live Preview` + `Reset` on left, `Apply` | `Cancel` on right, `transparent_backdrop: true`).
pub struct ImageSizeDialog {
    open: bool,
    orig_w: u32,
    orig_h: u32,
    binding: SizeBinding,
    resample: EditorResample,
    live_preview: bool,
    preset_label: String,
}

impl Default for ImageSizeDialog {
    fn default() -> Self {
        Self {
            open: false,
            orig_w: 1024,
            orig_h: 768,
            binding: SizeBinding::new(1024, 768),
            resample: EditorResample::Bicubic,
            live_preview: true,
            preset_label: "Custom".to_owned(),
        }
    }
}

impl ImageSizeDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, width: u32, height: u32) {
        self.orig_w = width.max(1);
        self.orig_h = height.max(1);
        self.binding.reset(self.orig_w, self.orig_h);
        self.preset_label = "Custom".to_owned();
        self.open = true;
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<EditorCommand> {
        if !self.open {
            return None;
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
                .with_selected(self.live_preview),
                DialogFooterButton::new(DialogAction::Extra(0), "Reset", ButtonVariant::Secondary),
            ],
            vec![
                DialogFooterButton::new(DialogAction::Ok, "Apply", ButtonVariant::Primary),
                DialogFooterButton::new(DialogAction::Cancel, "Cancel", ButtonVariant::Secondary),
            ],
        );

        let mut open = self.open;
        let palette = active_palette(ctx);
        let outcome = sharp_modal_dialog_opts(
            ctx,
            "v2-image-size",
            "Image Size",
            440.0,
            370.0,
            true,
            &mut open,
            &footer,
            |ui| {
                let [new_w, new_h] = self.binding.pixel_size();
                let cur_mp = f64::from(self.orig_w) * f64::from(self.orig_h) / 1_000_000.0;
                let new_mp = f64::from(new_w) * f64::from(new_h) / 1_000_000.0;
                ui.label(
                    RichText::new(format!(
                        "Current: {} × {} px ({cur_mp:.2} MP)  ·  New: {} × {} px ({new_mp:.2} MP)",
                        self.orig_w, self.orig_h, new_w, new_h
                    ))
                    .size(11.5)
                    .color(palette.text_secondary),
                );
                ui.separator();

                // Shared Photon Size & Paper Presets
                setting_row(ui, "Preset", |ui, w| {
                    ComboBox::from_id_salt("v2_img_size_preset")
                        .width(w)
                        .selected_text(&self.preset_label)
                        .show_ui(ui, |ui| {
                            ui.label(
                                RichText::new("Standard / Display")
                                    .size(10.5)
                                    .color(palette.text_muted),
                            );
                            for preset in STANDARD_SIZE_PRESETS {
                                let label = format!(
                                    "{} ({}×{})",
                                    preset.label, preset.width, preset.height
                                );
                                if ui
                                    .selectable_label(self.preset_label == preset.label, label)
                                    .clicked()
                                {
                                    self.binding.set_pixels(preset.width, preset.height);
                                    self.preset_label = preset.label.to_owned();
                                }
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("Paper & Photo (300 DPI)")
                                    .size(10.5)
                                    .color(palette.text_muted),
                            );
                            for preset in PAPER_PRESETS {
                                let label = format!(
                                    "{} ({}×{})",
                                    preset.label, preset.width, preset.height
                                );
                                if ui
                                    .selectable_label(self.preset_label == preset.label, label)
                                    .clicked()
                                {
                                    self.binding.set_pixels(preset.width, preset.height);
                                    self.preset_label = preset.label.to_owned();
                                }
                            }
                        });
                });

                // Shared Photon W / H / Ratio constraint widget (`SizeBinding`)
                let mut nodes = Vec::new();
                if width_height_ratio(ui, &mut self.binding, &mut nodes) {
                    self.preset_label = "Custom".to_owned();
                }

                ui.separator();
                setting_row(ui, "Resample", |ui, w| {
                    ComboBox::from_id_salt("v2_img_size_resample")
                        .width(w)
                        .selected_text(self.resample.label())
                        .show_ui(ui, |ui| {
                            for mode in EditorResample::ALL {
                                ui.selectable_value(&mut self.resample, mode, mode.label());
                            }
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
            self.preset_label = "Custom".to_owned();
            return None;
        }
        let submit = outcome.action == Some(DialogAction::Ok)
            || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        if outcome.action == Some(DialogAction::Cancel) || submit {
            self.open = false;
        }
        let [width, height] = self.binding.pixel_size();
        if submit && (width != self.orig_w || height != self.orig_h) {
            Some(EditorCommand::ResizeImage {
                width,
                height,
                resample: self.resample,
                pad_rgba: None,
            })
        } else {
            None
        }
    }
}
