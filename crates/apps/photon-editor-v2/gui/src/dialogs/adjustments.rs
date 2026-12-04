use comp_egui_kit::{
    ButtonVariant, DesignTokens, DialogAction, DialogFooterButton, DialogFooterSpec, ScrubberSpec,
    SegmentOption, active_palette, color_picker_dialog, labeled_scrubber, segmented_control_sized,
    setting_row, setting_toggle_row, sharp_button, sharp_modal_dialog_opts,
};
use editor_core::filters::CompiledAdjustment;
use editor_core::{SharedDocumentStore, render_document_preview_rgba};
use editor_protocol::{
    AdjustmentSpec, CurvePoint, DocumentId, DocumentSummary, GradientMapStop, LayerEditTarget,
    LayerId, LevelsChannelSpec,
};
use egui::{
    Color32, ColorImage, ComboBox, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2,
};

use super::adjustment_presets::{
    BLACK_AND_WHITE_PRESETS, CHANNEL_MIXER_PRESETS, COLOR_LOOKUP_PRESETS, CURVES_PRESETS,
    GRADIENT_MAP_PRESETS, HUE_SAT_PRESETS, LEVELS_PRESETS, NamedAdjustmentPreset,
    PHOTO_FILTER_PRESETS, gradient_map_stops_from_preset,
};

const MAX_PREVIEW_SIDE: u32 = 1024;
const SELECTIVE_COLOR_NAMES: [&str; 9] = [
    "Reds", "Yellows", "Greens", "Cyans", "Blues", "Magentas", "Whites", "Neutrals", "Blacks",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentTargetMode {
    Destructive,
    NewLayer,
    EditLayer(LayerId),
}

#[derive(Debug, Clone)]
pub enum AdjustmentDialogAction {
    None,
    ApplyDestructive(AdjustmentSpec),
    AddLayer {
        name: String,
        spec: AdjustmentSpec,
    },
    UpdateLayer {
        layer_id: LayerId,
        spec: AdjustmentSpec,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorPickerTarget {
    PhotoFilter,
    BlackWhiteTint,
    GradientStop(usize),
}

pub struct AdjustmentDialog {
    open: bool,
    mode: AdjustmentTargetMode,
    spec: AdjustmentSpec,
    initial_spec: AdjustmentSpec,
    live_preview: bool,
    preset_label: String,
    levels_channel: usize,
    curves_channel: usize,
    curves_drag_idx: Option<usize>,
    color_balance_tone: usize,
    cm_channel: usize,
    selective_color_idx: usize,
    gm_selected_stop: usize,
    color_picker_target: Option<ColorPickerTarget>,
    color_picker_rgb: [u8; 3],
    cached_doc_rev: Option<(DocumentId, u64)>,
    base_rgba: Vec<u8>,
    base_size: [usize; 2],
    histograms: [[u32; 256]; 4],
    rendered_spec: Option<AdjustmentSpec>,
    preview_tex: Option<TextureHandle>,
}

impl Default for AdjustmentDialog {
    fn default() -> Self {
        Self {
            open: false,
            mode: AdjustmentTargetMode::Destructive,
            spec: AdjustmentSpec::default_brightness_contrast(),
            initial_spec: AdjustmentSpec::default_brightness_contrast(),
            live_preview: true,
            preset_label: "Default".to_owned(),
            levels_channel: 0,
            curves_channel: 0,
            curves_drag_idx: None,
            color_balance_tone: 1,
            cm_channel: 0,
            selective_color_idx: 0,
            gm_selected_stop: 0,
            color_picker_target: None,
            color_picker_rgb: [236, 138, 0],
            cached_doc_rev: None,
            base_rgba: Vec::new(),
            base_size: [0, 0],
            histograms: [[0; 256]; 4],
            rendered_spec: None,
            preview_tex: None,
        }
    }
}

impl AdjustmentDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, spec: AdjustmentSpec, mode: AdjustmentTargetMode) {
        self.spec = spec.clone();
        self.initial_spec = spec;
        self.mode = mode;
        self.open = true;
        self.live_preview = true;
        self.preset_label = "Default".to_owned();
        self.levels_channel = 0;
        self.curves_channel = 0;
        self.curves_drag_idx = None;
        self.color_balance_tone = 1;
        self.cm_channel = 0;
        self.selective_color_idx = 0;
        self.gm_selected_stop = 0;
        self.color_picker_target = None;
        self.rendered_spec = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.color_picker_target = None;
        self.rendered_spec = None;
        self.preview_tex = None;
    }

    /// Updates the cached preview texture + histograms for the active document and returns the
    /// live-preview texture handle to draw on the canvas when `live_preview` is enabled.
    pub fn sync_live_preview(
        &mut self,
        ctx: &egui::Context,
        doc: Option<&DocumentSummary>,
        store: &SharedDocumentStore,
    ) -> Option<&TextureHandle> {
        if !self.open {
            return None;
        }
        let doc = doc?;
        let doc_key = (doc.id, doc.doc_revision);
        if self.cached_doc_rev != Some(doc_key) {
            if let Some((pw, ph, _rev, rgba)) =
                render_document_preview_rgba(store, doc.id, MAX_PREVIEW_SIDE)
            {
                if rgba.len() == (pw as usize) * (ph as usize) * 4 {
                    self.histograms = compute_histograms(&rgba);
                    self.base_rgba = rgba;
                    self.base_size = [pw as usize, ph as usize];
                    self.cached_doc_rev = Some(doc_key);
                    self.rendered_spec = None;
                } else {
                    self.base_rgba.clear();
                    self.base_size = [0, 0];
                    self.preview_tex = None;
                    return None;
                }
            } else {
                self.base_rgba.clear();
                self.base_size = [0, 0];
                self.preview_tex = None;
                return None;
            }
        }
        if !self.live_preview || self.base_rgba.is_empty() {
            return None;
        }
        if self.rendered_spec.as_ref() != Some(&self.spec) || self.preview_tex.is_none() {
            let compiled = CompiledAdjustment::compile(&self.spec);
            let mut out = self.base_rgba.clone();
            for px in out.as_chunks_mut::<4>().0 {
                if px[3] == 0 {
                    continue;
                }
                let [nr, ng, nb] = compiled.apply_rgb(px[0], px[1], px[2]);
                px[0] = nr;
                px[1] = ng;
                px[2] = nb;
            }
            let image = ColorImage::from_rgba_unmultiplied(self.base_size, &out);
            let tex = ctx.load_texture("photon_v2_adj_live_preview", image, TextureOptions::LINEAR);
            self.preview_tex = Some(tex);
            self.rendered_spec = Some(self.spec.clone());
        }
        self.preview_tex.as_ref()
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        doc: Option<&DocumentSummary>,
    ) -> AdjustmentDialogAction {
        if !self.open {
            return AdjustmentDialogAction::None;
        }

        let can_confirm = match (self.mode, doc) {
            (_, None) => false,
            (AdjustmentTargetMode::NewLayer | AdjustmentTargetMode::EditLayer(_), Some(_)) => true,
            (AdjustmentTargetMode::Destructive, Some(d)) => {
                let active = d
                    .active_layer_id
                    .and_then(|aid| d.layers.iter().find(|l| l.id == aid));
                if let Some(layer) = active {
                    if layer.locked {
                        false
                    } else if d.active_edit_target == LayerEditTarget::Mask {
                        layer.has_mask && self.spec.supports_mask_target()
                    } else {
                        true
                    }
                } else {
                    false
                }
            }
        };

        let title = match self.mode {
            AdjustmentTargetMode::Destructive => self.spec.label().to_owned(),
            AdjustmentTargetMode::NewLayer => format!("New {} Layer", self.spec.label()),
            AdjustmentTargetMode::EditLayer(_) => format!("Edit {} Layer", self.spec.label()),
        };

        let width = match &self.spec {
            AdjustmentSpec::Levels { .. } | AdjustmentSpec::Curves { .. } => 420.0,
            _ => 396.0,
        };

        let live_preview = self.live_preview;
        let footer = DialogFooterSpec::custom(
            vec![
                DialogFooterButton::new(
                    DialogAction::Extra(1),
                    if live_preview {
                        "Live Preview: On"
                    } else {
                        "Live Preview: Off"
                    },
                    ButtonVariant::Secondary,
                )
                .with_selected(live_preview),
                DialogFooterButton::new(
                    DialogAction::RestoreDefault,
                    "Reset",
                    ButtonVariant::Secondary,
                ),
            ],
            vec![
                DialogFooterButton::new(DialogAction::Ok, "Apply", ButtonVariant::Primary)
                    .with_enabled(can_confirm),
                DialogFooterButton::new(DialogAction::Cancel, "Cancel", ButtonVariant::Secondary),
            ],
        );

        let mut open = self.open;
        let out = sharp_modal_dialog_opts(
            ctx,
            "photon_v2_adjustment_dialog",
            &title,
            width,
            340.0,
            true,
            &mut open,
            &footer,
            |ui| {
                self.render_body(ui);
            },
        );

        // Secondary level-2 color picker modal (for Photo Filter, B&W Tint, Gradient Map Stop).
        if let Some(target) = self.color_picker_target {
            let mut picker_open = true;
            let confirmed = color_picker_dialog(
                ctx,
                "photon_v2_adj_color_picker",
                &mut picker_open,
                &mut self.color_picker_rgb,
            )
            .applied;
            if confirmed {
                let rgb = self.color_picker_rgb;
                match target {
                    ColorPickerTarget::PhotoFilter => {
                        if let AdjustmentSpec::PhotoFilter { color, .. } = &mut self.spec {
                            *color = rgb;
                        }
                    }
                    ColorPickerTarget::BlackWhiteTint => {
                        if let AdjustmentSpec::BlackAndWhite { tint, .. } = &mut self.spec {
                            *tint = Some(rgb);
                        }
                    }
                    ColorPickerTarget::GradientStop(idx) => {
                        if let AdjustmentSpec::GradientMap { stops, .. } = &mut self.spec
                            && let Some(stop) = stops.get_mut(idx)
                        {
                            stop.color = rgb;
                        }
                    }
                }
            }
            if !picker_open {
                self.color_picker_target = None;
            }
        }

        if !open {
            self.close();
            return AdjustmentDialogAction::None;
        }

        match out.and_then(|o| o.action) {
            Some(DialogAction::Extra(1)) => {
                self.live_preview = !self.live_preview;
                AdjustmentDialogAction::None
            }
            Some(DialogAction::RestoreDefault) => {
                self.spec = default_spec_for_variant(&self.spec);
                self.preset_label = "Default".to_owned();
                self.curves_drag_idx = None;
                AdjustmentDialogAction::None
            }
            Some(DialogAction::Ok) if can_confirm => {
                let spec = self.spec.clone();
                let mode = self.mode;
                self.close();
                match mode {
                    AdjustmentTargetMode::Destructive => {
                        AdjustmentDialogAction::ApplyDestructive(spec)
                    }
                    AdjustmentTargetMode::NewLayer => AdjustmentDialogAction::AddLayer {
                        name: spec.label().to_owned(),
                        spec,
                    },
                    AdjustmentTargetMode::EditLayer(layer_id) => {
                        AdjustmentDialogAction::UpdateLayer { layer_id, spec }
                    }
                }
            }
            Some(DialogAction::Cancel) => {
                self.close();
                AdjustmentDialogAction::None
            }
            _ => AdjustmentDialogAction::None,
        }
    }

    fn render_body(&mut self, ui: &mut Ui) {
        let pal = active_palette(ui.ctx());
        let mut open_picker: Option<(ColorPickerTarget, [u8; 3])> = None;

        // Preset bar for kinds that ship Patchy built-in presets.
        if let Some(presets) = named_presets_for(&self.spec) {
            setting_row(ui, "Preset", |ui, ctrl_w| {
                ComboBox::from_id_salt("adj_v2_preset")
                    .width(ctrl_w)
                    .selected_text(&self.preset_label)
                    .show_ui(ui, |ui| {
                        for preset in presets {
                            if ui
                                .selectable_label(self.preset_label == preset.name, preset.name)
                                .clicked()
                            {
                                self.spec = (preset.build)();
                                self.preset_label = preset.name.to_owned();
                            }
                        }
                    });
            });
            ui.add_space(4.0);
        }

        match &mut self.spec {
            AdjustmentSpec::BrightnessContrast {
                brightness,
                contrast,
                use_legacy,
            } => {
                scrubber_row(
                    ui,
                    "Brightness",
                    "adj_bc_b",
                    brightness,
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui, "Contrast", "adj_bc_c", contrast, -100.0, 100.0, 0.0, 1.0, 0, "",
                );
                setting_toggle_row(ui, "Use Legacy", use_legacy, "");
            }
            AdjustmentSpec::Exposure {
                exposure,
                offset,
                gamma,
            } => {
                scrubber_row(
                    ui,
                    "Exposure",
                    "adj_exp_e",
                    exposure,
                    -5.0,
                    5.0,
                    0.0,
                    0.02,
                    2,
                    " EV",
                );
                scrubber_row(
                    ui,
                    "Offset",
                    "adj_exp_o",
                    offset,
                    -0.5,
                    0.5,
                    0.0,
                    0.005,
                    3,
                    "",
                );
                scrubber_row(ui, "Gamma", "adj_exp_g", gamma, 0.1, 4.0, 1.0, 0.02, 2, "");
            }
            AdjustmentSpec::HueSaturation {
                hue,
                saturation,
                lightness,
                colorize,
            } => {
                scrubber_row(
                    ui, "Hue", "adj_hs_h", hue, -180.0, 180.0, 0.0, 1.0, 0, " deg",
                );
                scrubber_row(
                    ui,
                    "Saturation",
                    "adj_hs_s",
                    saturation,
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Lightness",
                    "adj_hs_l",
                    lightness,
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                setting_toggle_row(ui, "Colorize", colorize, "");
            }
            AdjustmentSpec::ColorBalance {
                shadows,
                midtones,
                highlights,
                preserve_luminosity,
            } => {
                setting_row(ui, "Tone", |ui, ctrl_w| {
                    let opts = [
                        SegmentOption {
                            id: "cb_sh",
                            label: "Shadows",
                            icon: None,
                            tooltip: "",
                        },
                        SegmentOption {
                            id: "cb_mid",
                            label: "Midtones",
                            icon: None,
                            tooltip: "",
                        },
                        SegmentOption {
                            id: "cb_hi",
                            label: "Highlights",
                            icon: None,
                            tooltip: "",
                        },
                    ];
                    if let Some(i) = segmented_control_sized(
                        ui,
                        &opts,
                        self.color_balance_tone,
                        ctrl_w,
                        DesignTokens::CONTROL_HEIGHT,
                    )
                    .clicked_index
                    {
                        self.color_balance_tone = i;
                    }
                });
                let active = match self.color_balance_tone {
                    0 => shadows,
                    2 => highlights,
                    _ => midtones,
                };
                scrubber_row(
                    ui,
                    "Cyan / Red",
                    "adj_cb_cr",
                    &mut active[0],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Magenta / Green",
                    "adj_cb_mg",
                    &mut active[1],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Yellow / Blue",
                    "adj_cb_yb",
                    &mut active[2],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                setting_toggle_row(ui, "Preserve Luminosity", preserve_luminosity, "");
            }
            AdjustmentSpec::Vibrance {
                vibrance,
                saturation,
            } => {
                scrubber_row(
                    ui,
                    "Vibrance",
                    "adj_vib_v",
                    vibrance,
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Saturation",
                    "adj_vib_s",
                    saturation,
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
            }
            AdjustmentSpec::Levels {
                rgb,
                red,
                green,
                blue,
            } => {
                setting_row(ui, "Channel", |ui, ctrl_w| {
                    let labels = ["RGB", "Red", "Green", "Blue"];
                    ComboBox::from_id_salt("adj_lv_ch")
                        .width(ctrl_w)
                        .selected_text(labels[self.levels_channel.min(3)])
                        .show_ui(ui, |ui| {
                            for (i, label) in labels.iter().enumerate() {
                                ui.selectable_value(&mut self.levels_channel, i, *label);
                            }
                        });
                });
                let ch: &mut LevelsChannelSpec = match self.levels_channel {
                    1 => red,
                    2 => green,
                    3 => blue,
                    _ => rgb,
                };
                paint_levels_histogram(
                    ui,
                    &self.histograms[self.levels_channel.min(3)],
                    self.levels_channel,
                    ch,
                );
                ui.add_space(4.0);
                let mut ib = ch.input_black as f32;
                let mut iw = ch.input_white as f32;
                let mut ob = ch.output_black as f32;
                let mut ow = ch.output_white as f32;
                scrubber_row(
                    ui,
                    "Input Black",
                    "adj_lv_ib",
                    &mut ib,
                    0.0,
                    253.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Gamma",
                    "adj_lv_gm",
                    &mut ch.gamma,
                    0.1,
                    4.0,
                    1.0,
                    0.02,
                    2,
                    "",
                );
                scrubber_row(
                    ui,
                    "Input White",
                    "adj_lv_iw",
                    &mut iw,
                    2.0,
                    255.0,
                    255.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Output Black",
                    "adj_lv_ob",
                    &mut ob,
                    0.0,
                    255.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                scrubber_row(
                    ui,
                    "Output White",
                    "adj_lv_ow",
                    &mut ow,
                    0.0,
                    255.0,
                    255.0,
                    1.0,
                    0,
                    "",
                );
                ch.input_black = (ib.round() as u8).min(ch.input_white.saturating_sub(2));
                ch.input_white = (iw.round() as u8).max(ch.input_black.saturating_add(2));
                ch.output_black = ob.round().clamp(0.0, 255.0) as u8;
                ch.output_white = ow.round().clamp(0.0, 255.0) as u8;
            }
            AdjustmentSpec::Curves {
                rgb,
                red,
                green,
                blue,
            } => {
                setting_row(ui, "Channel", |ui, ctrl_w| {
                    let labels = ["RGB", "Red", "Green", "Blue"];
                    ComboBox::from_id_salt("adj_crv_ch")
                        .width(ctrl_w)
                        .selected_text(labels[self.curves_channel.min(3)])
                        .show_ui(ui, |ui| {
                            for (i, label) in labels.iter().enumerate() {
                                if ui
                                    .selectable_value(&mut self.curves_channel, i, *label)
                                    .changed()
                                {
                                    self.curves_drag_idx = None;
                                }
                            }
                        });
                });
                let pts = match self.curves_channel {
                    1 => red,
                    2 => green,
                    3 => blue,
                    _ => rgb,
                };
                interactive_curves_graph(
                    ui,
                    pts,
                    &self.histograms[self.curves_channel.min(3)],
                    self.curves_channel,
                    &mut self.curves_drag_idx,
                );
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Click to add, drag to edit, right-click to remove")
                            .size(DesignTokens::TEXT_CAPTION)
                            .color(pal.text_muted),
                    );
                });
            }
            AdjustmentSpec::BlackAndWhite {
                reds,
                yellows,
                greens,
                cyans,
                blues,
                magentas,
                tint,
            } => {
                scrubber_row(
                    ui, "Reds", "adj_bw_r", reds, -200.0, 300.0, 40.0, 1.0, 0, "%",
                );
                scrubber_row(
                    ui, "Yellows", "adj_bw_y", yellows, -200.0, 300.0, 60.0, 1.0, 0, "%",
                );
                scrubber_row(
                    ui, "Greens", "adj_bw_g", greens, -200.0, 300.0, 40.0, 1.0, 0, "%",
                );
                scrubber_row(
                    ui, "Cyans", "adj_bw_c", cyans, -200.0, 300.0, 60.0, 1.0, 0, "%",
                );
                scrubber_row(
                    ui, "Blues", "adj_bw_b", blues, -200.0, 300.0, 20.0, 1.0, 0, "%",
                );
                scrubber_row(
                    ui, "Magentas", "adj_bw_m", magentas, -200.0, 300.0, 80.0, 1.0, 0, "%",
                );
                let mut tint_on = tint.is_some();
                if setting_toggle_row(ui, "Tint", &mut tint_on, "").changed() {
                    *tint = if tint_on { Some([225, 211, 179]) } else { None };
                }
                if let Some(rgb) = *tint {
                    setting_row(ui, "Tint Color", |ui, ctrl_w| {
                        if color_swatch_button(ui, ctrl_w, rgb) {
                            open_picker = Some((ColorPickerTarget::BlackWhiteTint, rgb));
                        }
                    });
                }
            }
            AdjustmentSpec::Threshold { level } => {
                let mut lv = *level as f32;
                scrubber_row(
                    ui,
                    "Threshold Level",
                    "adj_thr_lv",
                    &mut lv,
                    1.0,
                    255.0,
                    128.0,
                    1.0,
                    0,
                    "",
                );
                *level = lv.round().clamp(1.0, 255.0) as u8;
            }
            AdjustmentSpec::Posterize { levels } => {
                let mut lv = *levels as f32;
                scrubber_row(
                    ui,
                    "Levels",
                    "adj_post_lv",
                    &mut lv,
                    2.0,
                    64.0,
                    4.0,
                    1.0,
                    0,
                    "",
                );
                *levels = lv.round().clamp(2.0, 64.0) as u8;
            }
            AdjustmentSpec::Invert | AdjustmentSpec::Desaturate => {
                ui.label(
                    RichText::new("Ready to apply to the active layer.").color(pal.text_secondary),
                );
            }
            AdjustmentSpec::PhotoFilter {
                color,
                density,
                preserve_luminosity,
            } => {
                let current_name = PHOTO_FILTER_PRESETS
                    .iter()
                    .find(|p| p.color == *color)
                    .map(|p| p.name)
                    .unwrap_or("Custom");
                setting_row(ui, "Filter", |ui, ctrl_w| {
                    ComboBox::from_id_salt("adj_pf_preset")
                        .width(ctrl_w)
                        .selected_text(current_name)
                        .show_ui(ui, |ui| {
                            for preset in PHOTO_FILTER_PRESETS {
                                if ui
                                    .selectable_label(*color == preset.color, preset.name)
                                    .clicked()
                                {
                                    *color = preset.color;
                                }
                            }
                        });
                });
                setting_row(ui, "Color", |ui, ctrl_w| {
                    if color_swatch_button(ui, ctrl_w, *color) {
                        open_picker = Some((ColorPickerTarget::PhotoFilter, *color));
                    }
                });
                scrubber_row(
                    ui,
                    "Density",
                    "adj_pf_den",
                    density,
                    1.0,
                    100.0,
                    25.0,
                    1.0,
                    0,
                    "%",
                );
                setting_toggle_row(ui, "Preserve Luminosity", preserve_luminosity, "");
            }
            AdjustmentSpec::ChannelMixer {
                red,
                green,
                blue,
                gray,
                monochrome,
            } => {
                setting_toggle_row(ui, "Monochrome", monochrome, "");
                if !*monochrome {
                    setting_row(ui, "Output Channel", |ui, ctrl_w| {
                        let opts = [
                            SegmentOption {
                                id: "cm_r",
                                label: "Red",
                                icon: None,
                                tooltip: "",
                            },
                            SegmentOption {
                                id: "cm_g",
                                label: "Green",
                                icon: None,
                                tooltip: "",
                            },
                            SegmentOption {
                                id: "cm_b",
                                label: "Blue",
                                icon: None,
                                tooltip: "",
                            },
                        ];
                        if let Some(i) = segmented_control_sized(
                            ui,
                            &opts,
                            self.cm_channel,
                            ctrl_w,
                            DesignTokens::CONTROL_HEIGHT,
                        )
                        .clicked_index
                        {
                            self.cm_channel = i;
                        }
                    });
                }
                let row = if *monochrome {
                    gray
                } else {
                    match self.cm_channel {
                        1 => green,
                        2 => blue,
                        _ => red,
                    }
                };
                scrubber_row(
                    ui,
                    "Red",
                    "adj_cm_r",
                    &mut row[0],
                    -200.0,
                    200.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Green",
                    "adj_cm_g",
                    &mut row[1],
                    -200.0,
                    200.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Blue",
                    "adj_cm_b",
                    &mut row[2],
                    -200.0,
                    200.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Constant",
                    "adj_cm_k",
                    &mut row[3],
                    -200.0,
                    200.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
            }
            AdjustmentSpec::GradientMap { stops, reverse } => {
                setting_row(ui, "Preset", |ui, ctrl_w| {
                    ComboBox::from_id_salt("adj_gm_preset")
                        .width(ctrl_w)
                        .selected_text(&self.preset_label)
                        .show_ui(ui, |ui| {
                            for preset in GRADIENT_MAP_PRESETS {
                                if ui
                                    .selectable_label(self.preset_label == preset.name, preset.name)
                                    .clicked()
                                {
                                    *stops = gradient_map_stops_from_preset(preset);
                                    self.preset_label = preset.name.to_owned();
                                    self.gm_selected_stop = 0;
                                }
                            }
                        });
                });
                paint_gradient_map_bar(ui, stops, *reverse, &mut self.gm_selected_stop);
                ui.add_space(4.0);
                if self.gm_selected_stop >= stops.len() && !stops.is_empty() {
                    self.gm_selected_stop = stops.len() - 1;
                }
                if let Some(stop) = stops.get_mut(self.gm_selected_stop) {
                    let stop_idx = self.gm_selected_stop;
                    setting_row(ui, "Stop Color", |ui, ctrl_w| {
                        if color_swatch_button(ui, ctrl_w, stop.color) {
                            open_picker =
                                Some((ColorPickerTarget::GradientStop(stop_idx), stop.color));
                        }
                    });
                    let mut pct = stop.pos * 100.0;
                    scrubber_row(
                        ui,
                        "Stop Position",
                        "adj_gm_pos",
                        &mut pct,
                        0.0,
                        100.0,
                        50.0,
                        1.0,
                        0,
                        "%",
                    );
                    stop.pos = (pct / 100.0).clamp(0.0, 1.0);
                }
                ui.horizontal(|ui| {
                    if sharp_button(ui, "Add Stop", ButtonVariant::Secondary, false).clicked()
                        && stops.len() < 8
                    {
                        stops.push(GradientMapStop {
                            pos: 0.5,
                            color: [128, 128, 128],
                        });
                        stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
                        self.gm_selected_stop = stops.len() / 2;
                    }
                    if stops.len() > 2
                        && sharp_button(ui, "Remove Stop", ButtonVariant::Secondary, false)
                            .clicked()
                    {
                        stops.remove(self.gm_selected_stop.min(stops.len() - 1));
                        self.gm_selected_stop = self.gm_selected_stop.min(stops.len() - 1);
                    }
                });
                setting_toggle_row(ui, "Reverse", reverse, "");
            }
            AdjustmentSpec::SelectiveColor { relative, colors } => {
                let idx = self.selective_color_idx.min(8);
                setting_row(ui, "Colors", |ui, ctrl_w| {
                    ComboBox::from_id_salt("adj_sc_range")
                        .width(ctrl_w)
                        .selected_text(SELECTIVE_COLOR_NAMES[idx])
                        .show_ui(ui, |ui| {
                            for (i, name) in SELECTIVE_COLOR_NAMES.iter().enumerate() {
                                ui.selectable_value(&mut self.selective_color_idx, i, *name);
                            }
                        });
                });
                let cmyk = &mut colors[self.selective_color_idx.min(8)];
                scrubber_row(
                    ui,
                    "Cyan",
                    "adj_sc_c",
                    &mut cmyk[0],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Magenta",
                    "adj_sc_m",
                    &mut cmyk[1],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Yellow",
                    "adj_sc_y",
                    &mut cmyk[2],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Black",
                    "adj_sc_k",
                    &mut cmyk[3],
                    -100.0,
                    100.0,
                    0.0,
                    1.0,
                    0,
                    "%",
                );
                let mut method = usize::from(!*relative);
                setting_row(ui, "Method", |ui, ctrl_w| {
                    let opts = [
                        SegmentOption {
                            id: "sc_rel",
                            label: "Relative",
                            icon: None,
                            tooltip: "",
                        },
                        SegmentOption {
                            id: "sc_abs",
                            label: "Absolute",
                            icon: None,
                            tooltip: "",
                        },
                    ];
                    if let Some(i) = segmented_control_sized(
                        ui,
                        &opts,
                        method,
                        ctrl_w,
                        DesignTokens::CONTROL_HEIGHT,
                    )
                    .clicked_index
                    {
                        method = i;
                    }
                });
                *relative = method == 0;
            }
            AdjustmentSpec::ColorLookup { preset, intensity } => {
                let selected_name = COLOR_LOOKUP_PRESETS
                    .iter()
                    .find(|p| p.id == preset.as_str())
                    .map(|p| p.name)
                    .unwrap_or("None (Identity)");
                setting_row(ui, "3D LUT Look", |ui, ctrl_w| {
                    ComboBox::from_id_salt("adj_lut_preset")
                        .width(ctrl_w)
                        .selected_text(selected_name)
                        .show_ui(ui, |ui| {
                            for item in COLOR_LOOKUP_PRESETS {
                                if ui
                                    .selectable_label(preset.as_str() == item.id, item.name)
                                    .clicked()
                                {
                                    *preset = item.id.to_owned();
                                }
                            }
                        });
                });
                scrubber_row(
                    ui,
                    "Intensity",
                    "adj_lut_int",
                    intensity,
                    0.0,
                    100.0,
                    100.0,
                    1.0,
                    0,
                    "%",
                );
            }
        }

        if let Some((target, rgb)) = open_picker {
            self.color_picker_target = Some(target);
            self.color_picker_rgb = rgb;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn scrubber_row(
    ui: &mut Ui,
    label: &str,
    id_salt: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    default_value: f32,
    step: f32,
    decimals: usize,
    suffix: &str,
) {
    setting_row(ui, label, |ui, _ctrl_w| {
        labeled_scrubber(
            ui,
            value,
            &ScrubberSpec {
                id_salt,
                label: "",
                min,
                max,
                default_value,
                step,
                decimals,
                suffix,
            },
        );
    });
}

fn color_swatch_button(ui: &mut Ui, width: f32, rgb: [u8; 3]) -> bool {
    let pal = active_palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, DesignTokens::CONTROL_HEIGHT),
        Sense::click(),
    );
    let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, pal.bg_surface);
    let swatch = Rect::from_min_size(
        Pos2::new(rect.left() + 4.0, rect.top() + 4.0),
        Vec2::new(28.0, (rect.height() - 8.0).max(8.0)),
    );
    p.rect_filled(swatch, CornerRadius::ZERO, fill);
    p.rect_stroke(
        swatch,
        CornerRadius::ZERO,
        Stroke::new(1.0, pal.border_strong),
        StrokeKind::Inside,
    );
    p.text(
        Pos2::new(swatch.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
        egui::FontId::proportional(DesignTokens::TEXT_BODY),
        pal.text_primary,
    );
    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(
            1.0,
            if resp.hovered() {
                pal.accent
            } else {
                pal.border_strong
            },
        ),
        StrokeKind::Inside,
    );
    resp.clicked()
}

fn compute_histograms(rgba: &[u8]) -> [[u32; 256]; 4] {
    let mut h = [[0u32; 256]; 4];
    for px in rgba.as_chunks::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        let r = px[0] as usize;
        let g = px[1] as usize;
        let b = px[2] as usize;
        let luma = ((px[0] as u32 * 54 + px[1] as u32 * 183 + px[2] as u32 * 19) >> 8) as usize;
        h[0][luma.min(255)] += 1;
        h[1][r] += 1;
        h[2][g] += 1;
        h[3][b] += 1;
    }
    h
}

fn channel_stroke_color(channel: usize, fallback: Color32) -> Color32 {
    match channel {
        1 => Color32::from_rgb(230, 80, 80),
        2 => Color32::from_rgb(80, 210, 100),
        3 => Color32::from_rgb(80, 145, 240),
        _ => fallback,
    }
}

fn paint_levels_histogram(
    ui: &mut Ui,
    bins: &[u32; 256],
    channel: usize,
    spec: &LevelsChannelSpec,
) {
    let pal = active_palette(ui.ctx());
    let w = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 84.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, pal.bg_canvas);
    paint_histogram_bars(
        p,
        rect.shrink(2.0),
        bins,
        channel_stroke_color(channel, pal.text_secondary),
    );

    let inner = rect.shrink(2.0);
    let x_for = |v: u8| inner.left() + (v as f32 / 255.0) * inner.width();
    let x_black = x_for(spec.input_black);
    let x_white = x_for(spec.input_white);
    let mid_t = 0.5f32.powf(spec.gamma.clamp(0.1, 4.0));
    let x_mid = x_black + (x_white - x_black) * mid_t;
    p.line_segment(
        [
            Pos2::new(x_black, inner.top()),
            Pos2::new(x_black, inner.bottom()),
        ],
        Stroke::new(1.5, Color32::from_rgb(40, 40, 40)),
    );
    p.line_segment(
        [
            Pos2::new(x_mid, inner.top()),
            Pos2::new(x_mid, inner.bottom()),
        ],
        Stroke::new(1.0, pal.accent),
    );
    p.line_segment(
        [
            Pos2::new(x_white, inner.top()),
            Pos2::new(x_white, inner.bottom()),
        ],
        Stroke::new(1.5, Color32::WHITE),
    );
    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, pal.border_strong),
        StrokeKind::Inside,
    );
}

fn paint_histogram_bars(p: &egui::Painter, rect: Rect, bins: &[u32; 256], color: Color32) {
    let max_v = bins.iter().copied().max().unwrap_or(1).max(1) as f32;
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110);
    let bar_w = (rect.width() / 256.0).max(1.0);
    for (i, &count) in bins.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let h = ((count as f32 / max_v).sqrt() * rect.height()).max(1.0);
        let x = rect.left() + (i as f32 / 256.0) * rect.width();
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(x, rect.bottom() - h),
                Pos2::new(x + bar_w, rect.bottom()),
            ),
            CornerRadius::ZERO,
            fill,
        );
    }
}

fn interactive_curves_graph(
    ui: &mut Ui,
    pts: &mut Vec<CurvePoint>,
    bins: &[u32; 256],
    channel: usize,
    drag_idx: &mut Option<usize>,
) {
    let pal = active_palette(ui.ctx());
    let w = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 180.0), Sense::click_and_drag());
    let inner = rect.shrink(6.0);
    let to_screen = |pt: CurvePoint| {
        Pos2::new(
            inner.left() + pt.x.clamp(0.0, 1.0) * inner.width(),
            inner.bottom() - pt.y.clamp(0.0, 1.0) * inner.height(),
        )
    };
    let from_screen = |pos: Pos2| CurvePoint {
        x: ((pos.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0),
        y: ((inner.bottom() - pos.y) / inner.height().max(1.0)).clamp(0.0, 1.0),
    };

    // Right-click removes interior point.
    if resp.secondary_clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && pts.len() > 2
        && let Some((idx, _)) = pts
            .iter()
            .enumerate()
            .skip(1)
            .take(pts.len().saturating_sub(2))
            .min_by(|(_, a), (_, b)| {
                to_screen(**a)
                    .distance(pos)
                    .total_cmp(&to_screen(**b).distance(pos))
            })
        && to_screen(pts[idx]).distance(pos) <= 14.0
    {
        pts.remove(idx);
        *drag_idx = None;
    }

    // Primary press: pick existing point or insert a new point.
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let hit = pts
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                to_screen(**a)
                    .distance(pos)
                    .total_cmp(&to_screen(**b).distance(pos))
            })
            .filter(|(_, p)| to_screen(**p).distance(pos) <= 12.0)
            .map(|(i, _)| i);
        if let Some(i) = hit {
            *drag_idx = Some(i);
        } else if pts.len() < 16 {
            let new_pt = from_screen(pos);
            pts.push(new_pt);
            pts.sort_by(|a, b| a.x.total_cmp(&b.x));
            *drag_idx = pts
                .iter()
                .position(|p| (p.x - new_pt.x).abs() < 1e-4 && (p.y - new_pt.y).abs() < 1e-4);
        }
    }

    if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(idx) = *drag_idx
        && let Some(pos) = resp.interact_pointer_pos()
        && idx < pts.len()
    {
        let mut p = from_screen(pos);
        if idx == 0 {
            p.x = 0.0;
        } else if idx + 1 == pts.len() {
            p.x = 1.0;
        } else {
            let lo = pts[idx - 1].x + 0.01;
            let hi = pts[idx + 1].x - 0.01;
            p.x = p.x.clamp(lo, hi.max(lo));
        }
        pts[idx] = p;
    }
    if resp.drag_stopped() {
        *drag_idx = None;
    }

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, pal.bg_canvas);
    paint_histogram_bars(
        p,
        inner,
        bins,
        channel_stroke_color(channel, pal.text_muted),
    );

    // 4x4 grid + identity diagonal.
    for i in 1..4 {
        let f = i as f32 / 4.0;
        let x = inner.left() + f * inner.width();
        let y = inner.top() + f * inner.height();
        p.line_segment(
            [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
            Stroke::new(1.0, pal.border),
        );
        p.line_segment(
            [Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)],
            Stroke::new(1.0, pal.border),
        );
    }
    p.line_segment(
        [
            Pos2::new(inner.left(), inner.bottom()),
            Pos2::new(inner.right(), inner.top()),
        ],
        Stroke::new(1.0, pal.border_strong),
    );

    // Curve polyline sampled from sorted control points.
    let line_color = channel_stroke_color(channel, pal.accent);
    if pts.len() >= 2 {
        let samples: Vec<Pos2> = (0..=64)
            .map(|i| {
                let x = i as f32 / 64.0;
                let y = eval_curve_piecewise(pts, x);
                to_screen(CurvePoint { x, y })
            })
            .collect();
        p.add(egui::Shape::line(samples, Stroke::new(1.75, line_color)));
    }
    for (i, pt) in pts.iter().enumerate() {
        let c = to_screen(*pt);
        let active = *drag_idx == Some(i);
        p.circle_filled(
            c,
            if active { 5.0 } else { 4.0 },
            if active { pal.accent } else { Color32::WHITE },
        );
        p.circle_stroke(
            c,
            if active { 5.0 } else { 4.0 },
            Stroke::new(1.25, Color32::BLACK),
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, pal.border_strong),
        StrokeKind::Inside,
    );
}

fn eval_curve_piecewise(pts: &[CurvePoint], x: f32) -> f32 {
    if pts.is_empty() {
        return x;
    }
    if x <= pts[0].x {
        return pts[0].y;
    }
    let last = pts.len() - 1;
    if x >= pts[last].x {
        return pts[last].y;
    }
    for pair in pts.windows(2) {
        if x >= pair[0].x && x <= pair[1].x {
            let t = ((x - pair[0].x) / (pair[1].x - pair[0].x).max(1e-6)).clamp(0.0, 1.0);
            return (pair[0].y + (pair[1].y - pair[0].y) * t).clamp(0.0, 1.0);
        }
    }
    pts[last].y
}

fn paint_gradient_map_bar(
    ui: &mut Ui,
    stops: &[GradientMapStop],
    reverse: bool,
    selected_stop: &mut usize,
) {
    let pal = active_palette(ui.ctx());
    let w = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let p = ui.painter();
    let mut sorted = stops.to_vec();
    sorted.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let slices = 64usize;
    let sw = rect.width() / slices as f32;
    for i in 0..slices {
        let t_raw = (i as f32 + 0.5) / slices as f32;
        let t = if reverse { 1.0 - t_raw } else { t_raw };
        let c = sample_stops(&sorted, t);
        let x0 = rect.left() + i as f32 * sw;
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(x0, rect.top()),
                Pos2::new(x0 + sw + 0.5, rect.bottom()),
            ),
            CornerRadius::ZERO,
            Color32::from_rgb(c[0], c[1], c[2]),
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, pal.border_strong),
        StrokeKind::Inside,
    );

    // Stop markers along bottom edge; clicking selects nearest stop.
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && !stops.is_empty()
    {
        let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        if let Some((best, _)) = stops
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.pos - t).abs().total_cmp(&(b.pos - t).abs()))
        {
            *selected_stop = best;
        }
    }
    for (i, stop) in stops.iter().enumerate() {
        let x = rect.left() + stop.pos.clamp(0.0, 1.0) * rect.width();
        let marker = Rect::from_center_size(Pos2::new(x, rect.bottom() - 4.0), Vec2::new(8.0, 8.0));
        p.rect_filled(
            marker,
            CornerRadius::ZERO,
            Color32::from_rgb(stop.color[0], stop.color[1], stop.color[2]),
        );
        p.rect_stroke(
            marker,
            CornerRadius::ZERO,
            Stroke::new(
                if i == *selected_stop { 2.0 } else { 1.0 },
                if i == *selected_stop {
                    pal.accent
                } else {
                    Color32::WHITE
                },
            ),
            StrokeKind::Outside,
        );
    }
}

fn sample_stops(stops: &[GradientMapStop], t: f32) -> [u8; 3] {
    if stops.is_empty() {
        let v = (t.clamp(0.0, 1.0) * 255.0).round() as u8;
        return [v, v, v];
    }
    if t <= stops[0].pos || stops.len() == 1 {
        return stops[0].color;
    }
    let last = stops.len() - 1;
    if t >= stops[last].pos {
        return stops[last].color;
    }
    for pair in stops.windows(2) {
        if t >= pair[0].pos && t <= pair[1].pos {
            let frac = ((t - pair[0].pos) / (pair[1].pos - pair[0].pos).max(1e-6)).clamp(0.0, 1.0);
            return [
                (pair[0].color[0] as f32
                    + (pair[1].color[0] as f32 - pair[0].color[0] as f32) * frac)
                    .round() as u8,
                (pair[0].color[1] as f32
                    + (pair[1].color[1] as f32 - pair[0].color[1] as f32) * frac)
                    .round() as u8,
                (pair[0].color[2] as f32
                    + (pair[1].color[2] as f32 - pair[0].color[2] as f32) * frac)
                    .round() as u8,
            ];
        }
    }
    stops[last].color
}

fn named_presets_for(spec: &AdjustmentSpec) -> Option<&'static [NamedAdjustmentPreset]> {
    match spec {
        AdjustmentSpec::Levels { .. } => Some(LEVELS_PRESETS),
        AdjustmentSpec::Curves { .. } => Some(CURVES_PRESETS),
        AdjustmentSpec::HueSaturation { .. } => Some(HUE_SAT_PRESETS),
        AdjustmentSpec::BlackAndWhite { .. } => Some(BLACK_AND_WHITE_PRESETS),
        AdjustmentSpec::ChannelMixer { .. } => Some(CHANNEL_MIXER_PRESETS),
        _ => None,
    }
}

fn default_spec_for_variant(spec: &AdjustmentSpec) -> AdjustmentSpec {
    match spec {
        AdjustmentSpec::BrightnessContrast { .. } => AdjustmentSpec::default_brightness_contrast(),
        AdjustmentSpec::Exposure { .. } => AdjustmentSpec::default_exposure(),
        AdjustmentSpec::HueSaturation { .. } => AdjustmentSpec::default_hue_saturation(),
        AdjustmentSpec::ColorBalance { .. } => AdjustmentSpec::default_color_balance(),
        AdjustmentSpec::Vibrance { .. } => AdjustmentSpec::default_vibrance(),
        AdjustmentSpec::Levels { .. } => AdjustmentSpec::default_levels(),
        AdjustmentSpec::Curves { .. } => AdjustmentSpec::default_curves(),
        AdjustmentSpec::BlackAndWhite { .. } => AdjustmentSpec::default_black_and_white(),
        AdjustmentSpec::Invert => AdjustmentSpec::Invert,
        AdjustmentSpec::Desaturate => AdjustmentSpec::Desaturate,
        AdjustmentSpec::Threshold { .. } => AdjustmentSpec::Threshold { level: 128 },
        AdjustmentSpec::Posterize { .. } => AdjustmentSpec::Posterize { levels: 4 },
        AdjustmentSpec::PhotoFilter { .. } => AdjustmentSpec::default_photo_filter(),
        AdjustmentSpec::ChannelMixer { .. } => AdjustmentSpec::default_channel_mixer(),
        AdjustmentSpec::GradientMap { .. } => AdjustmentSpec::default_gradient_map(),
        AdjustmentSpec::SelectiveColor { .. } => AdjustmentSpec::default_selective_color(),
        AdjustmentSpec::ColorLookup { .. } => AdjustmentSpec::default_color_lookup(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::document::EditorDocument;
    use editor_core::{Layer, new_shared_document_store};

    #[test]
    fn all_adjustment_dialogs_render_without_panic() {
        let store = new_shared_document_store();
        let doc_id = DocumentId(1);
        let doc_obj = EditorDocument::new(
            doc_id,
            "Test".to_owned(),
            None,
            800,
            400,
            vec![Layer::new_empty_raster(LayerId(1), "Layer 1".to_owned())],
            "New",
            32,
            64 * 1024 * 1024,
        );
        let doc = doc_obj.summary();
        store.write().unwrap().documents.push(doc_obj);

        let ctx = egui::Context::default();
        let specs = [
            AdjustmentSpec::default_brightness_contrast(),
            AdjustmentSpec::default_levels(),
            AdjustmentSpec::default_curves(),
            AdjustmentSpec::default_exposure(),
            AdjustmentSpec::default_vibrance(),
            AdjustmentSpec::default_hue_saturation(),
            AdjustmentSpec::default_color_balance(),
            AdjustmentSpec::default_black_and_white(),
            AdjustmentSpec::default_photo_filter(),
            AdjustmentSpec::default_channel_mixer(),
            AdjustmentSpec::default_color_lookup(),
            AdjustmentSpec::Invert,
            AdjustmentSpec::Posterize { levels: 4 },
            AdjustmentSpec::Threshold { level: 128 },
            AdjustmentSpec::default_gradient_map(),
            AdjustmentSpec::default_selective_color(),
            AdjustmentSpec::Desaturate,
        ];
        for spec in specs {
            let mut dlg = AdjustmentDialog::default();
            dlg.open(spec, AdjustmentTargetMode::Destructive);
            for _ in 0..3 {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    let tex = dlg.sync_live_preview(ui.ctx(), Some(&doc), &store);
                    assert!(
                        tex.is_some(),
                        "live preview texture should build for active doc"
                    );
                    let _ = dlg.show(ui.ctx(), Some(&doc));
                });
                out.textures_delta.clear();
            }
        }
    }
}
