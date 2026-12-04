//! Opt-in L2 sharp-corner (`CornerRadius::ZERO`) UI extension for studio IDE apps
//! (e.g. `photon-editor-v2`) without affecting rounded defaults of Viewer, Manager, or Editor v1.

use egui::{
    Align, Align2, Area, Color32, Context, CornerRadius, FontId, Id, Layout, Order, Pos2, Rect,
    Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::dialogs::{DialogAction, DialogFooterButton, DialogFooterSpec};
use crate::icons::{Icon, paint_icon};
use crate::theme::{DesignTokens, active_palette};
use crate::widgets::ButtonVariant;

pub struct SharpDialogOutcome<R> {
    pub body: R,
    pub action: Option<DialogAction>,
}

/// Resolves a dialog's top-left position from its normalized `[0.0..=1.0]` proportional anchor
/// within the viewport's usable travel range (`viewport` inset by `margin` minus `dlg_size`).
/// `(0.5, 0.5)` is always exact center across any viewport resize.
pub fn resolve_proportional_dialog_pos(
    viewport: Rect,
    dlg_size: Vec2,
    margin: f32,
    norm: Vec2,
) -> Pos2 {
    let min_x = viewport.left() + margin;
    let max_x = (viewport.right() - margin - dlg_size.x).max(min_x);
    let min_y = viewport.top() + margin;
    let max_y = (viewport.bottom() - margin - dlg_size.y).max(min_y);
    let nx = norm.x.clamp(0.0, 1.0);
    let ny = norm.y.clamp(0.0, 1.0);
    Pos2::new(min_x + nx * (max_x - min_x), min_y + ny * (max_y - min_y))
}

/// Updates the normalized `[0.0..=1.0]` proportional anchor from a dragged top-left `pos`.
/// Axes with zero travel range preserve `prev_norm` so shrinking to a tight window and expanding
/// back restores the user's original percentage placement.
pub fn update_proportional_dialog_norm(
    viewport: Rect,
    dlg_size: Vec2,
    margin: f32,
    pos: Pos2,
    prev_norm: Vec2,
) -> Vec2 {
    let min_x = viewport.left() + margin;
    let max_x = (viewport.right() - margin - dlg_size.x).max(min_x);
    let min_y = viewport.top() + margin;
    let max_y = (viewport.bottom() - margin - dlg_size.y).max(min_y);
    let travel_x = max_x - min_x;
    let travel_y = max_y - min_y;
    Vec2::new(
        if travel_x > 1e-3 {
            ((pos.x - min_x) / travel_x).clamp(0.0, 1.0)
        } else {
            prev_norm.x
        },
        if travel_y > 1e-3 {
            ((pos.y - min_y) / travel_y).clamp(0.0, 1.0)
        } else {
            prev_norm.y
        },
    )
}

/// Applies `CornerRadius::ZERO` across all `egui::Visuals` (windows, menus, buttons, inputs).
/// Opt-in per app: call after `ThemeController::sync` so other apps keep their rounded chrome.
pub fn apply_sharp_visuals(ctx: &Context) {
    let border = active_palette(ctx).border_strong;
    ctx.all_styles_mut(|style| {
        let zero = CornerRadius::ZERO;
        style.visuals.window_corner_radius = zero;
        style.visuals.menu_corner_radius = zero;
        style.visuals.widgets.noninteractive.corner_radius = zero;
        style.visuals.widgets.inactive.corner_radius = zero;
        style.visuals.widgets.hovered.corner_radius = zero;
        style.visuals.widgets.active.corner_radius = zero;
        style.visuals.widgets.open.corner_radius = zero;
        style.visuals.window_stroke = Stroke::new(1.0, border);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.interact_size = Vec2::new(36.0, DesignTokens::CONTROL_HEIGHT);
        style.spacing.menu_margin = egui::Margin::same(4);
        style.spacing.menu_spacing = 2.0;
        style.spacing.menu_width = 210.0;
    });
}

/// Sharp-corner button (`CornerRadius::ZERO`) with optically centered text and generous padding.
pub fn sharp_button(ui: &mut Ui, label: &str, variant: ButtonVariant, enabled: bool) -> Response {
    let palette = active_palette(ui.ctx());
    let font_id = FontId::proportional(DesignTokens::TEXT_CONTROL);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), Color32::WHITE);
    let btn_w = (galley.size().x + 24.0).max(72.0);
    let btn_h = (galley.size().y + 12.0).max(DesignTokens::CONTROL_HEIGHT);

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(btn_w, btn_h), sense);

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, text_color, stroke) = match variant {
        ButtonVariant::Primary => (
            if pressed {
                palette.accent.gamma_multiply(0.85)
            } else if hovered {
                palette.accent_hover
            } else {
                palette.accent
            },
            Color32::WHITE,
            Stroke::new(1.0, palette.accent),
        ),
        ButtonVariant::Danger => (
            if hovered {
                palette.danger.gamma_multiply(0.9)
            } else {
                palette.danger
            },
            Color32::WHITE,
            Stroke::new(1.0, palette.danger),
        ),
        ButtonVariant::Secondary => (
            if pressed {
                palette.bg_pressed
            } else if hovered {
                palette.bg_hover
            } else {
                palette.bg_elevated
            },
            if enabled {
                palette.text_primary
            } else {
                palette.text_muted
            },
            Stroke::new(1.0, palette.border_strong),
        ),
        ButtonVariant::Ghost => (
            if hovered {
                palette.bg_hover
            } else {
                Color32::TRANSPARENT
            },
            if enabled {
                palette.text_primary
            } else {
                palette.text_muted
            },
            Stroke::NONE,
        ),
        ButtonVariant::Toggle { active } => {
            if active {
                (
                    palette.bg_selected,
                    palette.text_primary,
                    Stroke::new(1.0, palette.accent),
                )
            } else {
                (
                    if hovered {
                        palette.bg_hover
                    } else {
                        palette.bg_elevated
                    },
                    if enabled {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                    Stroke::new(1.0, palette.border_strong),
                )
            }
        }
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
    }
    // Optical vertical centering (compensates Noto Sans tall ascender so text never hugs bottom).
    painter.text(
        Pos2::new(rect.center().x, rect.center().y - 0.5),
        Align2::CENTER_CENTER,
        label,
        font_id,
        text_color,
    );
    response
}

/// Sharp-corner embedded modal dialog with a compact `28 pt` seamless title bar:
/// - `CornerRadius::ZERO` on outer wrapper, title bar, close button, and footer buttons
/// - Title bar spans 100% of the exact dialog width (zero border/corner mismatch)
/// - Draggable title bar, proportional `%` re-anchoring on window resize, backdrop scrim, `Esc` close
#[allow(clippy::too_many_arguments)]
pub fn sharp_modal_dialog<R>(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    width: f32,
    height: f32,
    open: &mut bool,
    footer: &DialogFooterSpec<'_>,
    add_body: impl FnOnce(&mut Ui) -> R,
) -> Option<SharpDialogOutcome<R>> {
    sharp_modal_dialog_opts(
        ctx, id_salt, title, width, height, false, open, footer, add_body,
    )
}

#[derive(Clone, Copy, Debug)]
struct SharpDialogState {
    norm: Vec2,
    size: Vec2,
    size_locked: bool,
}

/// Extended [`sharp_modal_dialog`] with `transparent_backdrop` (keeps canvas un-dimmed for
/// Live Preview dialogs like Image Size, Canvas Size, Adjustments, and Filters):
/// - Auto-fits width & height on open so content shows without scrollbars when viewport allows
/// - Bottom-right corner resize grip; body flexes & scrolls while Title Bar and Footer stay pinned
/// - Proportional `%` re-anchoring when the OS window resizes
#[allow(clippy::too_many_arguments)]
pub fn sharp_modal_dialog_opts<R>(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    width: f32,
    height: f32,
    transparent_backdrop: bool,
    open: &mut bool,
    footer: &DialogFooterSpec<'_>,
    add_body: impl FnOnce(&mut Ui) -> R,
) -> Option<SharpDialogOutcome<R>> {
    let state_id = Id::unique(("photon_sharp_dialog_state", id_salt));
    if !*open {
        ctx.data_mut(|d| d.remove::<SharpDialogState>(state_id));
        return None;
    }

    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        *open = false;
        ctx.data_mut(|d| d.remove::<SharpDialogState>(state_id));
        return None;
    }

    let viewport = ctx.content_rect();
    let palette = active_palette(ctx);

    // Blocking backdrop scrim (Order::Middle under Order::Foreground)
    let scrim_color = if transparent_backdrop {
        Color32::TRANSPARENT
    } else {
        Color32::from_black_alpha(120)
    };
    Area::new(Id::unique(("photon_sharp_dialog_backdrop", id_salt)))
        .order(Order::Middle)
        .fixed_pos(viewport.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(viewport.size(), Sense::click_and_drag());
            if scrim_color != Color32::TRANSPARENT {
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, scrim_color);
            }
        });

    let margin = 12.0;
    let max_vp_w = (viewport.width() - margin * 2.0).max(280.0);
    let max_vp_h = (viewport.height() - margin * 2.0).max(160.0);
    let min_w = width.min(320.0).min(max_vp_w);
    let min_h = 160.0_f32.min(max_vp_h);

    let mut dstate = ctx
        .data_mut(|d| d.get_temp::<SharpDialogState>(state_id))
        .unwrap_or(SharpDialogState {
            norm: Vec2::splat(0.5),
            size: Vec2::new(width.clamp(min_w, max_vp_w), height.clamp(min_h, max_vp_h)),
            size_locked: false,
        });

    let dlg_w = dstate.size.x.clamp(min_w, max_vp_w);
    let dlg_h = dstate.size.y.clamp(min_h, max_vp_h);
    let dlg_size = Vec2::new(dlg_w, dlg_h);
    let pos = resolve_proportional_dialog_pos(viewport, dlg_size, margin, dstate.norm);

    let mut close_clicked = false;
    let mut drag_delta = Vec2::ZERO;
    let mut resize_delta = Vec2::ZERO;
    let mut body_out = None;
    let mut footer_action = None;
    let mut measured_content = Vec2::ZERO;
    let mut body_view_size = Vec2::ZERO;

    let title_h = 28.0;
    let pad = 12.0;
    let footer_h = if footer.is_empty() { 0.0 } else { 46.0 };

    // `resolve_proportional_dialog_pos` already clamps `pos..pos+dlg_size` inside `viewport.shrink(margin)`.
    // Disable `Area`'s own `constrain` so an overflowing child inside the body can never inflate
    // `AreaState::size` and artificially block dragging toward the right/bottom window edges.
    Area::new(Id::unique(("photon_sharp_dialog_window", id_salt)))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(dlg_size, Sense::hover());
            let painter = ui.painter().with_clip_rect(rect);

            // Outer dialog background
            painter.rect_filled(rect, CornerRadius::ZERO, palette.bg_surface);

            // Compact 28pt seamless title bar (pinned top, flush with `rect.left()..=rect.right()`)
            let title_rect =
                Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + title_h));
            painter.rect_filled(title_rect, CornerRadius::ZERO, palette.bg_elevated);
            painter.hline(
                title_rect.x_range(),
                title_rect.bottom() - 0.5,
                Stroke::new(1.0, palette.border),
            );
            painter.text(
                Pos2::new(title_rect.left() + 10.0, title_rect.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(12.5),
                palette.text_primary,
            );

            // Close button flush on the right of the title bar (inside the 1px outer border)
            let close_rect = Rect::from_min_max(
                Pos2::new(title_rect.right() - title_h, title_rect.top() + 1.0),
                Pos2::new(title_rect.right() - 1.0, title_rect.bottom() - 1.0),
            );
            let close_resp = ui.interact(
                close_rect,
                Id::unique(("photon_sharp_dialog_close", id_salt)),
                Sense::click(),
            );
            let drag_rect = Rect::from_min_max(
                title_rect.min,
                Pos2::new(close_rect.left(), title_rect.bottom()),
            );
            let title_resp = ui.interact(
                drag_rect,
                Id::unique(("photon_sharp_dialog_drag", id_salt)),
                Sense::drag(),
            );
            if close_resp.hovered() {
                painter.rect_filled(
                    close_rect,
                    CornerRadius::ZERO,
                    palette.danger.gamma_multiply(0.85),
                );
            }
            paint_icon(
                &painter,
                close_rect.shrink(7.0),
                Icon::Close,
                if close_resp.hovered() {
                    Color32::WHITE
                } else {
                    palette.text_secondary
                },
            );
            if close_resp.clicked() {
                close_clicked = true;
            } else if title_resp.dragged() {
                drag_delta = title_resp.drag_delta();
            }

            // Middle scrollable body (flexes when resized; Title Bar & Footer stay pinned)
            let inner_w = (dlg_w - pad * 2.0).max(120.0);
            let body_top = title_rect.bottom() + pad;
            let body_bottom = (rect.bottom() - pad - footer_h).max(body_top + 32.0);
            let body_rect = Rect::from_min_max(
                Pos2::new(rect.left() + pad, body_top),
                Pos2::new(rect.right() - pad, body_bottom),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                ui.set_clip_rect(body_rect);
                ui.spacing_mut().item_spacing.y = 6.0;
                let scroll_out = ScrollArea::vertical()
                    .id_salt(("photon_sharp_dialog_scroll", id_salt))
                    .auto_shrink([false, false])
                    .max_height(body_rect.height())
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        add_body(ui)
                    });
                measured_content = scroll_out.content_size;
                body_view_size = Vec2::new(inner_w, body_rect.height());
                body_out = Some(scroll_out.inner);
            });

            // Pinned bottom footer
            if !footer.is_empty() {
                let footer_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + pad, rect.bottom() - pad - footer_h),
                    Pos2::new(rect.right() - pad, rect.bottom() - pad),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
                    ui.set_clip_rect(footer_rect);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    footer_action = show_sharp_footer(ui, inner_w, footer);
                });
            }

            // Bottom-right corner resize grip
            let grip_rect = Rect::from_min_max(rect.max - Vec2::splat(14.0), rect.max);
            let grip_resp = ui.interact(
                grip_rect,
                Id::unique(("photon_sharp_dialog_resize", id_salt)),
                Sense::drag(),
            );
            if grip_resp.hovered() || grip_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
            }
            if grip_resp.dragged() {
                resize_delta = grip_resp.drag_delta();
            }
            let grip_col = if grip_resp.hovered() || grip_resp.dragged() {
                palette.text_primary
            } else {
                palette.text_muted.gamma_multiply(0.8)
            };
            painter.line_segment(
                [
                    rect.max + Vec2::new(-10.0, -2.0),
                    rect.max + Vec2::new(-2.0, -10.0),
                ],
                Stroke::new(1.2, grip_col),
            );
            painter.line_segment(
                [
                    rect.max + Vec2::new(-6.0, -2.0),
                    rect.max + Vec2::new(-2.0, -6.0),
                ],
                Stroke::new(1.2, grip_col),
            );

            // Paint crisp 1px outer border LAST so it encloses title bar, body, and footer with 0px gap.
            painter.rect_stroke(
                rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, palette.border_strong),
                StrokeKind::Inside,
            );
        });

    if drag_delta != Vec2::ZERO {
        dstate.norm = update_proportional_dialog_norm(
            viewport,
            dlg_size,
            margin,
            pos + drag_delta,
            dstate.norm,
        );
    }

    if resize_delta != Vec2::ZERO {
        let next_w = (dlg_w + resize_delta.x).clamp(min_w, max_vp_w);
        let next_h = (dlg_h + resize_delta.y).clamp(min_h, max_vp_h);
        let next_size = Vec2::new(next_w, next_h);
        dstate.size = next_size;
        dstate.size_locked = true;
        // Recompute proportional anchor so top-left stays pinned while dragging the bottom-right grip.
        dstate.norm =
            update_proportional_dialog_norm(viewport, next_size, margin, pos, dstate.norm);
    } else if !dstate.size_locked {
        // Single 1-shot vertical auto-fit on open (never grows width; locks immediately so
        // dialogs never animate/creep frame-by-frame).
        let overflow_y = (measured_content.y - body_view_size.y).max(0.0);
        if overflow_y > 1.0 {
            let next_h = (dlg_h + overflow_y + 2.0).clamp(min_h, max_vp_h);
            if next_h > dstate.size.y + 0.5 {
                dstate.size.y = next_h;
                ctx.request_repaint();
            }
        }
        dstate.size_locked = true;
    }

    ctx.data_mut(|d| d.insert_temp(state_id, dstate));

    if close_clicked {
        *open = false;
        ctx.data_mut(|d| d.remove::<SharpDialogState>(state_id));
        return None;
    }

    body_out.map(|body| SharpDialogOutcome {
        body,
        action: footer_action,
    })
}

/// Ready-to-use sharp-corner confirmation modal returning `Some(true)` on confirm,
/// `Some(false)` on cancel/close, or `None` while awaiting decision.
pub fn sharp_confirm_dialog(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    message: &str,
    confirm_label: &str,
    cancel_label: &str,
    open: &mut bool,
) -> Option<bool> {
    let footer = DialogFooterSpec::ok_cancel(confirm_label, cancel_label);
    let out = sharp_modal_dialog(ctx, id_salt, title, 380.0, 152.0, open, &footer, |ui| {
        ui.label(message);
    })?;
    let choice = match out.action {
        Some(DialogAction::Ok) => Some(true),
        Some(DialogAction::Cancel) => Some(false),
        _ if !*open => Some(false),
        _ => None,
    };
    if choice.is_some() {
        *open = false;
    }
    choice
}

fn show_sharp_footer(ui: &mut Ui, width: f32, spec: &DialogFooterSpec<'_>) -> Option<DialogAction> {
    let palette = active_palette(ui.ctx());
    let mut clicked = None;
    let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(sep_rect, 0, palette.border);
    ui.add_space(10.0);

    ui.allocate_ui_with_layout(
        Vec2::new(width, 32.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            for btn in &spec.left_buttons {
                if render_footer_btn(ui, btn).clicked() {
                    clicked = Some(btn.action);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for btn in spec.right_buttons.iter().rev() {
                    if render_footer_btn(ui, btn).clicked() {
                        clicked = Some(btn.action);
                    }
                }
            });
        },
    );
    clicked
}

fn render_footer_btn(ui: &mut Ui, btn: &DialogFooterButton<'_>) -> Response {
    let variant = if btn.selected {
        ButtonVariant::Toggle { active: true }
    } else {
        btn.variant
    };
    sharp_button(ui, btn.label, variant, btn.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_sharp_visuals_zeroes_all_corner_radii() {
        let ctx = Context::default();
        apply_sharp_visuals(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let visuals = ctx.style_of(theme).visuals.clone();
            assert_eq!(visuals.window_corner_radius, CornerRadius::ZERO);
            assert_eq!(visuals.menu_corner_radius, CornerRadius::ZERO);
            assert_eq!(visuals.widgets.inactive.corner_radius, CornerRadius::ZERO);
            assert_eq!(visuals.widgets.hovered.corner_radius, CornerRadius::ZERO);
            assert_eq!(visuals.widgets.active.corner_radius, CornerRadius::ZERO);
        }
    }

    #[test]
    fn proportional_anchor_scales_position_across_window_resizes() {
        let dlg = Vec2::new(400.0, 300.0);
        let margin = 12.0;
        let vp_small = Rect::from_min_size(Pos2::ZERO, Vec2::new(824.0, 624.0));
        let vp_large = Rect::from_min_size(Pos2::ZERO, Vec2::new(1624.0, 1124.0));

        // Centered dialog (0.5, 0.5) stays centered on resize
        let c_small = resolve_proportional_dialog_pos(vp_small, dlg, margin, Vec2::splat(0.5));
        assert!((c_small.x - 212.0).abs() < 1e-3);
        assert!((c_small.y - 162.0).abs() < 1e-3);

        let c_large = resolve_proportional_dialog_pos(vp_large, dlg, margin, Vec2::splat(0.5));
        assert!((c_large.x - 612.0).abs() < 1e-3);
        assert!((c_large.y - 412.0).abs() < 1e-3);

        // User drags to 25% X, 75% Y on small viewport -> preserves 25% / 75% on large viewport
        let dragged_pos = Pos2::new(12.0 + 0.25 * 400.0, 12.0 + 0.75 * 300.0);
        let norm =
            update_proportional_dialog_norm(vp_small, dlg, margin, dragged_pos, Vec2::splat(0.5));
        assert!((norm.x - 0.25).abs() < 1e-3);
        assert!((norm.y - 0.75).abs() < 1e-3);

        let resized_pos = resolve_proportional_dialog_pos(vp_large, dlg, margin, norm);
        assert!((resized_pos.x - (12.0 + 0.25 * 1200.0)).abs() < 1e-3);
        assert!((resized_pos.y - (12.0 + 0.75 * 800.0)).abs() < 1e-3);
    }

    #[test]
    fn sharp_modal_dialog_auto_fits_tall_body_without_scrollbar() {
        let ctx = Context::default();
        let mut open = true;
        let footer = DialogFooterSpec::ok_cancel("Apply", "Cancel");
        let state_id = Id::unique(("photon_sharp_dialog_state", "test-autofit"));
        for _ in 0..10 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))),
                    ..Default::default()
                },
                |ui| {
                    let _ = sharp_modal_dialog(
                        ui.ctx(),
                        "test-autofit",
                        "Auto Fit",
                        380.0,
                        200.0,
                        &mut open,
                        &footer,
                        |ui| {
                            ui.allocate_exact_size(Vec2::new(420.0, 360.0), Sense::hover());
                        },
                    );
                },
            );
            out.textures_delta.clear();
        }
        let dstate = ctx
            .data_mut(|d| d.get_temp::<SharpDialogState>(state_id))
            .expect("dialog state");
        assert!(
            (dstate.size.x - 380.0).abs() < 1.0,
            "expected explicit width 380 preserved without creeping, got {}",
            dstate.size.x
        );
        assert!(
            (450.0..=480.0).contains(&dstate.size.y),
            "expected 1-shot auto-fit height ~458, got {}",
            dstate.size.y
        );
        assert!(
            dstate.size_locked,
            "size should lock after initial auto-fit"
        );
        let locked_size = dstate.size;
        // Resizing the OS window larger must keep the locked dialog size unchanged.
        let mut out_resized = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1200.0))),
                ..Default::default()
            },
            |ui| {
                let _ = sharp_modal_dialog(
                    ui.ctx(),
                    "test-autofit",
                    "Auto Fit",
                    380.0,
                    200.0,
                    &mut open,
                    &footer,
                    |ui| {
                        ui.allocate_exact_size(Vec2::new(420.0, 360.0), Sense::hover());
                    },
                );
            },
        );
        out_resized.textures_delta.clear();
        let after = ctx
            .data_mut(|d| d.get_temp::<SharpDialogState>(state_id))
            .expect("dialog state");
        assert_eq!(after.size, locked_size);
    }

    #[test]
    fn sharp_modal_dialog_renders_and_closes_on_escape() {
        let ctx = Context::default();
        let mut open = true;
        let footer = DialogFooterSpec::ok_cancel("OK", "Cancel");
        let mut out1 = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                let out = sharp_modal_dialog(
                    ui.ctx(),
                    "test-sharp",
                    "Test",
                    400.0,
                    240.0,
                    &mut open,
                    &footer,
                    |ui| ui.label("Hello"),
                );
                assert!(out.is_some());
            },
        );
        out1.textures_delta.clear();
        assert!(open);

        let mut out2 = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                let out = sharp_modal_dialog(
                    ui.ctx(),
                    "test-sharp",
                    "Test",
                    400.0,
                    240.0,
                    &mut open,
                    &footer,
                    |ui| ui.label("Hello"),
                );
                assert!(out.is_none());
            },
        );
        out2.textures_delta.clear();
        assert!(!open);
    }

    #[test]
    fn sharp_modal_dialog_can_drag_over_panels_across_full_window() {
        let ctx = Context::default();
        let mut open = true;
        let footer = DialogFooterSpec::ok_cancel("OK", "Cancel");
        let full_window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let mut seen_content_rect = Rect::NOTHING;
        let mut seen_viewport_rect = Rect::NOTHING;

        let run_frame = |ctx: &Context,
                         open: &mut bool,
                         events: Vec<egui::Event>,
                         seen_content: &mut Rect,
                         seen_vp: &mut Rect| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(full_window),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::top("menu").exact_size(30.0).show(ui, |_| {});
                    egui::Panel::top("opts").exact_size(34.0).show(ui, |_| {});
                    egui::Panel::bottom("status")
                        .exact_size(30.0)
                        .show(ui, |_| {});
                    egui::Panel::left("tools").exact_size(43.0).show(ui, |_| {});
                    egui::Panel::right("dock")
                        .exact_size(280.0)
                        .show(ui, |_| {});
                    egui::CentralPanel::default().show(ui, |_| {});

                    *seen_content = ui.ctx().content_rect();
                    *seen_vp = ui.ctx().viewport_rect();
                    let _ = sharp_modal_dialog_opts(
                        ui.ctx(),
                        "test-drag-panels",
                        "Canvas Size",
                        500.0,
                        320.0,
                        true,
                        open,
                        &footer,
                        |ui| {
                            // Even if a child overflows horizontally, dragging must reach the full window right edge.
                            ui.allocate_exact_size(Vec2::new(900.0, 40.0), Sense::hover());
                        },
                    );
                },
            );
            out.textures_delta.clear();
        };

        run_frame(
            &ctx,
            &mut open,
            vec![],
            &mut seen_content_rect,
            &mut seen_viewport_rect,
        );
        run_frame(
            &ctx,
            &mut open,
            vec![],
            &mut seen_content_rect,
            &mut seen_viewport_rect,
        );
        let state_id = Id::unique(("photon_sharp_dialog_state", "test-drag-panels"));
        let dstate = ctx
            .data_mut(|d| d.get_temp::<SharpDialogState>(state_id))
            .expect("dstate");
        let start_pos =
            resolve_proportional_dialog_pos(seen_content_rect, dstate.size, 12.0, dstate.norm);
        let title_grab = start_pos + Vec2::new(60.0, 14.0);

        // Hover title bar, then press and drag far right + up (over right dock and top menu bar)
        run_frame(
            &ctx,
            &mut open,
            vec![egui::Event::PointerMoved(title_grab)],
            &mut seen_content_rect,
            &mut seen_viewport_rect,
        );
        run_frame(
            &ctx,
            &mut open,
            vec![egui::Event::PointerButton {
                pos: title_grab,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut seen_content_rect,
            &mut seen_viewport_rect,
        );
        let drag_to = Pos2::new(1200.0, 20.0);
        run_frame(
            &ctx,
            &mut open,
            vec![egui::Event::PointerMoved(drag_to)],
            &mut seen_content_rect,
            &mut seen_viewport_rect,
        );
        run_frame(
            &ctx,
            &mut open,
            vec![],
            &mut seen_content_rect,
            &mut seen_viewport_rect,
        );
        let dstate_after = ctx
            .data_mut(|d| d.get_temp::<SharpDialogState>(state_id))
            .expect("dstate_after");
        assert!(
            (dstate_after.norm.x - 1.0).abs() < 1e-3 && dstate_after.norm.y.abs() < 1e-3,
            "expected norm ~(1.0, 0.0), got {:?}",
            dstate_after.norm
        );
        let area_rect = ctx
            .memory(|m| {
                m.area_rect(Id::unique((
                    "photon_sharp_dialog_window",
                    "test-drag-panels",
                )))
            })
            .expect("area rect");
        assert!(
            area_rect.top() < 30.0,
            "dialog should move over top menu bar (y < 30), got {:?}",
            area_rect
        );
        assert!(
            area_rect.left() > 700.0,
            "dialog should move over right dock (left > 700), got {:?}",
            area_rect
        );
    }
}
