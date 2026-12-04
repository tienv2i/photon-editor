use comp_egui_kit::{Icon, active_palette, paint_icon};
use editor_protocol::{DocumentId, DocumentSummary};
use egui::{Frame, Margin, PointerButton, Rect, Sense, StrokeKind, Ui, Vec2};

use crate::session::ActiveGesture;

#[derive(Default)]
pub struct DocTabsOutcome {
    pub select_doc: Option<DocumentId>,
    pub close_doc: Option<DocumentId>,
    pub close_others: Option<DocumentId>,
}

/// Patchy-style Document Tab Bar with dirty indicator (`*`), close button (`×`),
/// middle-click close, and context menu.
pub fn show_doc_tabs(
    ui: &mut Ui,
    documents: &[DocumentSummary],
    active_doc_id: Option<DocumentId>,
    gesture: ActiveGesture,
) -> DocTabsOutcome {
    let mut out = DocTabsOutcome::default();
    if documents.is_empty() {
        return out;
    }

    let palette = active_palette(ui.ctx());
    let frame = Frame::new()
        .fill(palette.bg_app)
        .inner_margin(Margin::symmetric(4, 0));

    let resp = egui::Panel::top("document_tabs")
        .exact_size(29.0)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("v2_doc_tabs_scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let locked = gesture.is_active();
                        for doc in documents {
                            let is_active = Some(doc.id) == active_doc_id;
                            let title = if doc.dirty {
                                format!("{} *", doc.title)
                            } else {
                                doc.title.clone()
                            };
                            let text_galley = ui.painter().layout_no_wrap(
                                title,
                                egui::FontId::proportional(12.0),
                                if is_active {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                },
                            );
                            let tab_w = (text_galley.size().x + 36.0).clamp(96.0, 220.0);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(tab_w, 25.0), Sense::click());

                            let fill = if is_active {
                                palette.bg_surface
                            } else if resp.hovered() {
                                palette.bg_hover
                            } else {
                                palette.bg_app
                            };
                            let painter = ui.painter().with_clip_rect(rect);
                            painter.rect_filled(rect, 0, fill);
                            if is_active {
                                painter.rect_stroke(
                                    rect,
                                    0,
                                    (1.0, palette.border_strong),
                                    StrokeKind::Inside,
                                );
                                // Top accent indicator
                                let accent_bar = Rect::from_min_max(
                                    rect.left_top(),
                                    egui::pos2(rect.right(), rect.top() + 2.0),
                                );
                                painter.rect_filled(accent_bar, 0, palette.accent);
                            }

                            let close_rect = Rect::from_center_size(
                                egui::pos2(rect.right() - 12.0, rect.center().y),
                                Vec2::splat(14.0),
                            );
                            let close_resp = ui.interact(
                                close_rect,
                                ui.scope_id().with(("tab_close", doc.id.0)),
                                Sense::click(),
                            );

                            let text_pos = egui::pos2(
                                rect.left() + 8.0,
                                rect.center().y - text_galley.size().y * 0.5,
                            );
                            let text_clip = Rect::from_min_max(
                                rect.min,
                                egui::pos2(close_rect.left() - 4.0, rect.bottom()),
                            );
                            ui.painter().with_clip_rect(text_clip).galley(
                                text_pos,
                                text_galley,
                                palette.text_primary,
                            );

                            let show_close = is_active || resp.hovered() || close_resp.hovered();
                            if show_close {
                                if close_resp.hovered() {
                                    ui.painter().rect_filled(close_rect, 0, palette.bg_elevated);
                                }
                                paint_icon(
                                    ui.painter(),
                                    close_rect.shrink(2.0),
                                    Icon::Close,
                                    if close_resp.hovered() {
                                        palette.text_primary
                                    } else {
                                        palette.text_secondary
                                    },
                                );
                            }

                            if !locked {
                                if close_resp.clicked() || resp.clicked_by(PointerButton::Middle) {
                                    out.close_doc = Some(doc.id);
                                } else if resp.clicked() && !is_active {
                                    out.select_doc = Some(doc.id);
                                }
                            }

                            resp.context_menu(|ui| {
                                crate::menus::apply_menu_popup_style(ui);
                                if ui.button("Close").clicked() {
                                    out.close_doc = Some(doc.id);
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        documents.len() > 1,
                                        egui::Button::new("Close Others"),
                                    )
                                    .clicked()
                                {
                                    out.close_others = Some(doc.id);
                                    ui.close();
                                }
                            });
                        }
                    });
                });
        });
    let r = resp.response.rect;
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        egui::Stroke::new(1.0, palette.border),
    );

    out
}
