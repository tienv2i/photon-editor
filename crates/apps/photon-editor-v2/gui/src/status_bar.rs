use comp_egui_kit::active_palette;
use editor_protocol::{DocumentSummary, EditorState};
use egui::{DragValue, Frame, Margin, RichText, Ui};

use crate::canvas::{MAX_ZOOM, MIN_ZOOM, ZOOM_PRESETS};
use crate::commands::CommandId;
use crate::icons::{PatchyIcon, patchy_icon_button};
use crate::session::{DocumentSession, StatusFeedback};

#[derive(Default)]
pub struct StatusBarOutcome {
    pub command: Option<CommandId>,
    pub set_zoom: Option<f32>,
}

/// Patchy-style Bottom Status Bar:
/// `[Zoom %][Presets ▾] [Fit] [100%] | Document Info (fixed width) | Selection Readout | Message`
pub fn show_status_bar(
    ui: &mut Ui,
    state: &EditorState,
    doc: Option<&DocumentSummary>,
    session: Option<&DocumentSession>,
    feedback: Option<&StatusFeedback>,
) -> StatusBarOutcome {
    let mut out = StatusBarOutcome::default();
    let palette = active_palette(ui.ctx());
    let frame = Frame::new()
        .fill(palette.bg_surface)
        .inner_margin(Margin::symmetric(8, 3));

    let resp = egui::Panel::bottom("status_bar")
        .exact_size(30.0)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let has_doc = doc.is_some();
                let current_zoom = session.map_or(1.0, |s| s.display_zoom);
                let is_fit = session.is_some_and(DocumentSession::is_fit);

                // Zoom % field
                let mut percent = f64::from(current_zoom) * 100.0;
                let decimals = if percent < 100.0 {
                    2
                } else if percent < 1000.0 {
                    1
                } else {
                    0
                };
                if ui
                    .add_enabled(
                        has_doc,
                        DragValue::new(&mut percent)
                            .range(f64::from(MIN_ZOOM) * 100.0..=f64::from(MAX_ZOOM) * 100.0)
                            .suffix("%")
                            .max_decimals(decimals)
                            .speed(1.0),
                    )
                    .changed()
                {
                    out.set_zoom = Some((percent / 100.0) as f32);
                }

                // Zoom presets popup (Patchy: 800% down to 12.5%)
                ui.add_enabled_ui(has_doc, |ui| {
                    ui.menu_button("v", |ui| {
                        crate::menus::apply_menu_popup_style(ui);
                        ui.set_min_width(96.0);
                        for &preset in ZOOM_PRESETS.iter().rev() {
                            let label = if preset < 1.0 {
                                format!("{:.1}%", preset * 100.0)
                            } else {
                                format!("{:.0}%", preset * 100.0)
                            };
                            let selected = (current_zoom - preset).abs() < 0.005;
                            if ui.selectable_label(selected, label).clicked() {
                                out.set_zoom = Some(preset);
                                ui.close();
                            }
                        }
                    });
                });

                if patchy_icon_button(
                    ui,
                    PatchyIcon::Fit,
                    is_fit && has_doc,
                    has_doc,
                    "Fit on Screen (Ctrl+0)",
                    22.0,
                )
                .clicked()
                {
                    out.command = Some(CommandId::FitOnScreen);
                }
                if patchy_icon_button(
                    ui,
                    PatchyIcon::ZoomReset,
                    !is_fit && (current_zoom - 1.0).abs() < 0.005 && has_doc,
                    has_doc,
                    "100% Actual Pixels (Ctrl+1)",
                    22.0,
                )
                .clicked()
                {
                    out.command = Some(CommandId::ActualPixels);
                }

                // Document Info (Patchy fixed-width centered slot)
                if let Some(doc) = doc {
                    ui.separator();
                    let info_text = format!("{} × {} px · RGB 8-bit", doc.width, doc.height);
                    ui.add_sized(
                        [185.0, 20.0],
                        egui::Label::new(
                            RichText::new(info_text)
                                .size(11.5)
                                .color(palette.text_secondary),
                        )
                        .truncate(),
                    );
                    ui.separator();

                    // Selection Readout (only shown when a selection exists)
                    if let Some(sel) = &doc.selection {
                        let [x, y, w, h] = sel.bounds_px;
                        ui.label(
                            RichText::new(format!("X: {x}  Y: {y}  W: {w}  H: {h} px"))
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                        ui.separator();
                    }
                }

                // Status feedback or protocol error
                if let Some(err) = state.last_error.as_ref() {
                    ui.colored_label(palette.danger, &err.message);
                } else if let Some(fb) = feedback {
                    let color = if fb.is_error {
                        palette.danger
                    } else {
                        palette.text_secondary
                    };
                    ui.colored_label(color, &fb.message);
                }
            });
        });
    let r = resp.response.rect;
    ui.painter().hline(
        r.x_range(),
        r.top() + 0.5,
        egui::Stroke::new(1.0, palette.border),
    );

    out
}
