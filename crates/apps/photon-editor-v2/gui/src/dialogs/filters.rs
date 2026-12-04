use comp_egui_kit::{
    ButtonVariant, DialogAction, DialogFooterButton, DialogFooterSpec, ScrubberSpec,
    labeled_scrubber, setting_row, setting_toggle_row, sharp_modal_dialog_opts,
};
use editor_core::filters::{apply_filter_to_mask, apply_filter_to_surface};
use editor_core::{SharedDocumentStore, composite_rect_layers};
use editor_protocol::{DocumentId, DocumentSummary, EditorCommand, FilterSpec, LayerEditTarget};
use egui::{ColorImage, TextureHandle, TextureOptions, Ui};

const MAX_PREVIEW_SIDE: u32 = 1024;

pub struct FilterDialog {
    open: bool,
    spec: FilterSpec,
    live_preview: bool,
    rendered_key: Option<(DocumentId, u64, FilterSpec)>,
    preview_tex: Option<TextureHandle>,
}

impl Default for FilterDialog {
    fn default() -> Self {
        Self {
            open: false,
            spec: FilterSpec::GaussianBlur { radius: 4.0 },
            live_preview: true,
            rendered_key: None,
            preview_tex: None,
        }
    }
}

impl FilterDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, spec: FilterSpec) {
        self.spec = spec;
        self.open = true;
        self.live_preview = true;
        self.rendered_key = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.rendered_key = None;
        self.preview_tex = None;
    }

    /// Computes a pixel-accurate Live Preview texture (respecting active layer, mask target,
    /// alpha lock, and selection) whenever the filter spec or document revision changes.
    pub fn sync_live_preview(
        &mut self,
        ctx: &egui::Context,
        doc: Option<&DocumentSummary>,
        store: &SharedDocumentStore,
    ) -> Option<&TextureHandle> {
        if !self.open || !self.live_preview {
            return None;
        }
        let doc_sum = doc?;
        let next_key = (doc_sum.id, doc_sum.doc_revision, self.spec.clone());
        if self.rendered_key.as_ref() == Some(&next_key) && self.preview_tex.is_some() {
            return self.preview_tex.as_ref();
        }

        let rendered = {
            let guard = store.read().ok()?;
            let doc = guard.get(doc_sum.id)?;
            let cw = doc.canvas_width.max(1);
            let ch = doc.canvas_height.max(1);
            let mut layers = doc.layers.clone();
            let active_id = doc.active_layer_id;
            let edit_target = doc.active_edit_target;
            let selection = doc.selection.clone();
            let bg = doc.effective_background();
            drop(guard);

            if let Some(aid) = active_id
                && let Some(layer) = layers.iter_mut().find(|l| l.meta.id == aid)
                && !layer.meta.locked
            {
                if edit_target == LayerEditTarget::Mask && self.spec.supports_mask_target() {
                    if let Some(mask) = layer.mask.as_mut() {
                        let modified = apply_filter_to_mask(
                            mask,
                            layer.meta.mask_offset_x,
                            layer.meta.mask_offset_y,
                            cw,
                            ch,
                            selection.as_ref(),
                            &self.spec,
                        );
                        for (coord, entry) in modified {
                            mask.set_tile(coord, Some(entry));
                        }
                    }
                } else {
                    let ox = layer.meta.offset_x;
                    let oy = layer.meta.offset_y;
                    let alpha_lock = layer.meta.alpha_lock;
                    if let Some(surf) = layer.raster_surface_mut() {
                        let modified = apply_filter_to_surface(
                            surf,
                            ox,
                            oy,
                            cw,
                            ch,
                            selection.as_ref(),
                            alpha_lock,
                            &self.spec,
                        );
                        for (coord, entry) in modified {
                            surf.set_tile(coord, Some(entry));
                        }
                    }
                }
            }

            let max_side = cw.max(ch);
            if max_side <= MAX_PREVIEW_SIDE {
                let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
                composite_rect_layers(&layers, bg, 0, 0, cw, ch, &mut out);
                (cw, ch, out)
            } else {
                let scale = MAX_PREVIEW_SIDE as f32 / max_side as f32;
                let pw = ((cw as f32 * scale).round() as u32).max(1);
                let ph = ((ch as f32 * scale).round() as u32).max(1);
                let mut full = vec![0u8; (cw as usize) * (ch as usize) * 4];
                composite_rect_layers(&layers, bg, 0, 0, cw, ch, &mut full);
                let mut small = vec![0u8; (pw as usize) * (ph as usize) * 4];
                for y in 0..ph {
                    let sy = ((y as u64 * ch as u64) / ph as u64).min(ch as u64 - 1) as usize;
                    for x in 0..pw {
                        let sx = ((x as u64 * cw as u64) / pw as u64).min(cw as u64 - 1) as usize;
                        let sidx = (sy * cw as usize + sx) * 4;
                        let didx = (y as usize * pw as usize + x as usize) * 4;
                        small[didx..didx + 4].copy_from_slice(&full[sidx..sidx + 4]);
                    }
                }
                (pw, ph, small)
            }
        };

        let (pw, ph, rgba) = rendered;
        if rgba.len() != (pw as usize) * (ph as usize) * 4 {
            return None;
        }
        let img = ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], &rgba);
        let tex = ctx.load_texture("photon_v2_filter_live_preview", img, TextureOptions::LINEAR);
        self.rendered_key = Some(next_key);
        self.preview_tex = Some(tex);
        self.preview_tex.as_ref()
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        doc: Option<&DocumentSummary>,
    ) -> Option<(EditorCommand, FilterSpec)> {
        if !self.open {
            return None;
        }
        let can_confirm = doc
            .and_then(|d| {
                let layer = d
                    .active_layer_id
                    .and_then(|aid| d.layers.iter().find(|l| l.id == aid))?;
                if layer.locked {
                    return Some(false);
                }
                if d.active_edit_target == LayerEditTarget::Mask {
                    return Some(layer.has_mask && self.spec.supports_mask_target());
                }
                Some(true)
            })
            .unwrap_or(false);

        let title = self.spec.label().to_owned();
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
            "photon_v2_filter_dialog",
            &title,
            396.0,
            240.0,
            true,
            &mut open,
            &footer,
            |ui| {
                self.render_body(ui);
            },
        );

        if !open {
            self.close();
            return None;
        }

        match out.and_then(|o| o.action) {
            Some(DialogAction::Extra(1)) => {
                self.live_preview = !self.live_preview;
                None
            }
            Some(DialogAction::RestoreDefault) => {
                self.spec = default_filter_for_variant(&self.spec);
                None
            }
            Some(DialogAction::Ok) if can_confirm => {
                let spec = self.spec.clone();
                self.close();
                Some((EditorCommand::ApplyFilter { spec: spec.clone() }, spec))
            }
            Some(DialogAction::Cancel) => {
                self.close();
                None
            }
            _ => None,
        }
    }

    fn render_body(&mut self, ui: &mut Ui) {
        match &mut self.spec {
            FilterSpec::GaussianBlur { radius } => {
                scrubber_row(
                    ui,
                    "Radius",
                    "flt_gblur_r",
                    radius,
                    0.2,
                    64.0,
                    4.0,
                    0.2,
                    1,
                    " px",
                );
            }
            FilterSpec::BoxBlur { radius } => {
                let mut r = *radius as f32;
                scrubber_row(
                    ui,
                    "Radius",
                    "flt_bblur_r",
                    &mut r,
                    1.0,
                    48.0,
                    4.0,
                    1.0,
                    0,
                    " px",
                );
                *radius = r.round().clamp(1.0, 48.0) as u32;
            }
            FilterSpec::MotionBlur {
                angle_deg,
                distance,
            } => {
                scrubber_row(
                    ui,
                    "Angle",
                    "flt_mblur_a",
                    angle_deg,
                    -180.0,
                    180.0,
                    0.0,
                    1.0,
                    0,
                    " deg",
                );
                scrubber_row(
                    ui,
                    "Distance",
                    "flt_mblur_d",
                    distance,
                    1.0,
                    128.0,
                    12.0,
                    1.0,
                    0,
                    " px",
                );
            }
            FilterSpec::UnsharpMask {
                amount,
                radius,
                threshold,
            } => {
                scrubber_row(
                    ui,
                    "Amount",
                    "flt_usm_a",
                    amount,
                    1.0,
                    500.0,
                    100.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Radius",
                    "flt_usm_r",
                    radius,
                    0.2,
                    32.0,
                    2.0,
                    0.1,
                    1,
                    " px",
                );
                let mut thr = *threshold as f32;
                scrubber_row(
                    ui,
                    "Threshold",
                    "flt_usm_t",
                    &mut thr,
                    0.0,
                    255.0,
                    0.0,
                    1.0,
                    0,
                    "",
                );
                *threshold = thr.round().clamp(0.0, 255.0) as u8;
            }
            FilterSpec::Sharpen { strength } => {
                scrubber_row(
                    ui,
                    "Strength",
                    "flt_shp_s",
                    strength,
                    0.1,
                    5.0,
                    1.0,
                    0.05,
                    2,
                    "",
                );
            }
            FilterSpec::HighPass { radius } => {
                scrubber_row(
                    ui, "Radius", "flt_hp_r", radius, 0.5, 64.0, 3.0, 0.2, 1, " px",
                );
            }
            FilterSpec::AddNoise {
                amount,
                gaussian,
                monochromatic,
                seed,
            } => {
                scrubber_row(
                    ui,
                    "Amount",
                    "flt_noise_a",
                    amount,
                    1.0,
                    200.0,
                    15.0,
                    1.0,
                    0,
                    "%",
                );
                setting_toggle_row(ui, "Gaussian", gaussian, "");
                setting_toggle_row(ui, "Monochromatic", monochromatic, "");
                let mut s = (*seed % 9999) as f32;
                scrubber_row(
                    ui,
                    "Seed",
                    "flt_noise_s",
                    &mut s,
                    0.0,
                    9999.0,
                    42.0,
                    1.0,
                    0,
                    "",
                );
                *seed = s.round().clamp(0.0, 9999.0) as u64;
            }
            FilterSpec::Median { radius } => {
                let mut r = *radius as f32;
                scrubber_row(
                    ui,
                    "Radius",
                    "flt_med_r",
                    &mut r,
                    1.0,
                    16.0,
                    2.0,
                    1.0,
                    0,
                    " px",
                );
                *radius = r.round().clamp(1.0, 16.0) as u32;
            }
            FilterSpec::Mosaic { cell_size } => {
                let mut c = *cell_size as f32;
                scrubber_row(
                    ui,
                    "Cell Size",
                    "flt_mos_c",
                    &mut c,
                    2.0,
                    128.0,
                    12.0,
                    1.0,
                    0,
                    " px",
                );
                *cell_size = c.round().clamp(2.0, 128.0) as u32;
            }
            FilterSpec::Vignette {
                amount,
                midpoint,
                feather,
            } => {
                scrubber_row(
                    ui,
                    "Amount",
                    "flt_vig_a",
                    amount,
                    -100.0,
                    100.0,
                    -45.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Midpoint",
                    "flt_vig_m",
                    midpoint,
                    0.0,
                    100.0,
                    50.0,
                    1.0,
                    0,
                    "%",
                );
                scrubber_row(
                    ui,
                    "Feather",
                    "flt_vig_f",
                    feather,
                    1.0,
                    100.0,
                    50.0,
                    1.0,
                    0,
                    "%",
                );
            }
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

fn default_filter_for_variant(spec: &FilterSpec) -> FilterSpec {
    match spec {
        FilterSpec::GaussianBlur { .. } => FilterSpec::GaussianBlur { radius: 4.0 },
        FilterSpec::BoxBlur { .. } => FilterSpec::BoxBlur { radius: 4 },
        FilterSpec::MotionBlur { .. } => FilterSpec::MotionBlur {
            angle_deg: 0.0,
            distance: 12.0,
        },
        FilterSpec::UnsharpMask { .. } => FilterSpec::UnsharpMask {
            amount: 100.0,
            radius: 2.0,
            threshold: 0,
        },
        FilterSpec::Sharpen { .. } => FilterSpec::Sharpen { strength: 1.0 },
        FilterSpec::HighPass { .. } => FilterSpec::HighPass { radius: 3.0 },
        FilterSpec::AddNoise { .. } => FilterSpec::AddNoise {
            amount: 15.0,
            gaussian: true,
            monochromatic: false,
            seed: 42,
        },
        FilterSpec::Median { .. } => FilterSpec::Median { radius: 2 },
        FilterSpec::Mosaic { .. } => FilterSpec::Mosaic { cell_size: 12 },
        FilterSpec::Vignette { .. } => FilterSpec::Vignette {
            amount: -45.0,
            midpoint: 50.0,
            feather: 50.0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::document::EditorDocument;
    use editor_core::{Layer, new_shared_document_store};
    use editor_protocol::LayerId;
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn all_filter_dialogs_render_without_panic() {
        let store = new_shared_document_store();
        let doc_id = DocumentId(1);
        let doc_obj = EditorDocument::new(
            doc_id,
            "FilterTest".to_owned(),
            None,
            256,
            128,
            vec![Layer::new_empty_raster(LayerId(1), "Layer 1".to_owned())],
            "New",
            32,
            64 * 1024 * 1024,
        );
        let doc = doc_obj.summary();
        store.write().unwrap().documents.push(doc_obj);

        let ctx = egui::Context::default();
        let specs = [
            FilterSpec::GaussianBlur { radius: 4.0 },
            FilterSpec::BoxBlur { radius: 4 },
            FilterSpec::MotionBlur {
                angle_deg: 0.0,
                distance: 12.0,
            },
            FilterSpec::UnsharpMask {
                amount: 100.0,
                radius: 2.0,
                threshold: 0,
            },
            FilterSpec::Sharpen { strength: 1.0 },
            FilterSpec::HighPass { radius: 3.0 },
            FilterSpec::AddNoise {
                amount: 15.0,
                gaussian: true,
                monochromatic: false,
                seed: 42,
            },
            FilterSpec::Median { radius: 2 },
            FilterSpec::Mosaic { cell_size: 12 },
            FilterSpec::Vignette {
                amount: -45.0,
                midpoint: 50.0,
                feather: 50.0,
            },
        ];
        for spec in specs {
            let mut dlg = FilterDialog::default();
            dlg.open(spec);
            for _ in 0..2 {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    let tex = dlg.sync_live_preview(ui.ctx(), Some(&doc), &store);
                    assert!(tex.is_some(), "filter live preview texture should build");
                    let _ = dlg.show(ui.ctx(), Some(&doc));
                });
                out.textures_delta.clear();
            }
        }
    }
}
