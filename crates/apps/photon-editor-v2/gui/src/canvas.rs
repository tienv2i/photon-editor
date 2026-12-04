use comp_egui_kit::{active_palette, paint_alpha_checkerboard};
use comp_egui_viewport::{compute_scroll_zoom_factor, compute_viewport_transform_dpi};
use editor_canvas::{TiledCanvas, paint_tiled_canvas};
use editor_core::SharedDocumentStore;
use editor_protocol::{
    DocumentId, DocumentSummary, EditorCommand, EditorConfig, EditorState, EditorTool,
    GuideOrientation,
};
use egui::{
    Align2, Color32, CornerRadius, Event, FontId, MouseWheelSource, MouseWheelUnit, PointerButton,
    Pos2, Rect, Sense, Stroke, TouchPhase, Ui, Vec2,
};

use crate::session::{ActiveGesture, DocumentSession, StatusFeedback};
use crate::tool_options::ToolOptions;
use crate::tools::ToolController;

#[derive(Default)]
pub struct CanvasStepOutcome {
    pub gesture: ActiveGesture,
    pub commands: Vec<EditorCommand>,
    pub feedback: Option<StatusFeedback>,
}

const SCROLLBAR: f32 = 12.0;
const RULER_SIZE: f32 = 20.0;
pub const MIN_ZOOM: f32 = 0.005;
pub const MAX_ZOOM: f32 = 64.0;
const PIXEL_GRID_MIN_ZOOM: f32 = 6.0;

/// Status-bar dropdown presets (Patchy: 12.5% to 800%).
pub const ZOOM_PRESETS: &[f32] = &[0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0];

/// Photoshop/Patchy zoom ladder for Ctrl++ / Ctrl+- and Zoom tool clicks.
const ZOOM_LADDER: &[f32] = &[
    0.01, 0.02, 0.03, 0.04, 0.05, 0.0625, 0.0833, 0.125, 0.1667, 0.25, 0.3333, 0.5, 0.6667, 1.0,
    2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0,
];

pub fn next_zoom_step(current: f32, zoom_in: bool) -> f32 {
    if zoom_in {
        for &rung in ZOOM_LADDER {
            if rung > current * 1.01 {
                return rung;
            }
        }
        MAX_ZOOM
    } else {
        for &rung in ZOOM_LADDER.iter().rev() {
            if rung < current * 0.99 {
                return rung;
            }
        }
        MIN_ZOOM
    }
}

pub struct Canvas {
    tiles: TiledCanvas,
    store: SharedDocumentStore,
    dragging_new_guide: Option<(GuideOrientation, f32)>,
}

impl Canvas {
    pub fn new(store: SharedDocumentStore, config: &EditorConfig) -> Self {
        Self {
            tiles: TiledCanvas::new(store.clone(), config),
            store,
            dragging_new_guide: None,
        }
    }

    pub fn sync_documents(&mut self, documents: &[DocumentSummary]) {
        if let Some(cached) = self.tiles.last_doc_id
            && !documents.iter().any(|doc| doc.id == cached)
        {
            self.tiles.worker.evict_document(cached);
            self.tiles.clear_document();
        }
    }

    pub fn evict_document(&mut self, doc_id: DocumentId) {
        self.tiles.worker.evict_document(doc_id);
        if self.tiles.last_doc_id == Some(doc_id) {
            self.tiles.clear_document();
        }
    }

    /// Renders the tiled document canvas using the document's own `DocumentSession`
    /// and delegates tool interaction & overlays to `ToolController`.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        state: &EditorState,
        doc: &DocumentSummary,
        session: &mut DocumentSession,
        tools: &mut ToolController,
        options: &ToolOptions,
        preview_canvas_rect: Option<[f32; 4]>,
        live_preview_tex: Option<&egui::TextureHandle>,
        space_panning: bool,
    ) -> CanvasStepOutcome {
        let active_tool = state.active_tool;
        self.tiles.worker.bind_egui_context(ui.ctx());
        let area = ui.available_rect_before_wrap();
        let ruler_inset = if state.show_rulers { RULER_SIZE } else { 0.0 };
        let canvas = Rect::from_min_max(
            area.min + Vec2::splat(ruler_inset),
            area.max - Vec2::splat(SCROLLBAR),
        );
        let response = ui.allocate_rect(canvas, Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point().clamp(0.5, 4.0);
        let size = Vec2::new(doc.width as f32, doc.height as f32);

        // Fit margin: 12 px per side (24 px total), matching Patchy's view_content_rect rule.
        let fit_area = (canvas.size() - Vec2::splat(24.0)).max(Vec2::splat(1.0));
        let raw_fit_zoom = (fit_area.x / size.x).min(fit_area.y / size.y) * ppp;
        let fit_zoom = raw_fit_zoom.clamp(MIN_ZOOM, MAX_ZOOM);

        // Patchy opening view rule: open small documents at 100%, fit large ones without enlarging.
        if session.needs_initial_view && canvas.width() > 32.0 && canvas.height() > 32.0 {
            if raw_fit_zoom >= 1.0 {
                session.zoom = Some(1.0);
            } else {
                session.zoom = None;
            }
            session.pan = Vec2::ZERO;
            session.needs_initial_view = false;
        }

        // Keep view centered across viewport resizes when document fits the viewport.
        if let Some(prev_size) = session.last_viewport_size
            && (prev_size - canvas.size()).length_sq() > 0.25
        {
            let cur_zoom = session.zoom.unwrap_or(fit_zoom);
            let img_sz = size * (cur_zoom / ppp);
            if img_sz.x <= canvas.width() {
                session.pan.x = 0.0;
            }
            if img_sz.y <= canvas.height() {
                session.pan.y = 0.0;
            }
        }
        session.last_viewport_size = Some(canvas.size());

        let mut zoom = session.zoom.unwrap_or(fit_zoom);
        let hand_mode = space_panning || active_tool == EditorTool::Hand;
        let dragging = response.dragged_by(PointerButton::Middle)
            || (hand_mode && response.dragged_by(PointerButton::Primary));
        if dragging {
            session.pan += response.drag_delta();
        }

        // Zoom tool click: step along Patchy's zoom ladder anchored at pointer.
        if !dragging
            && !space_panning
            && active_tool == EditorTool::Zoom
            && response.clicked_by(PointerButton::Primary)
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let zoom_out = ui.input(|i| i.modifiers.alt);
            let next = next_zoom_step(zoom, !zoom_out);
            session.pan += (pointer - (canvas.center() + session.pan)) * (1.0 - next / zoom);
            session.zoom = Some(next);
            zoom = next;
        }

        if dragging || (response.hovered() && hand_mode) {
            ui.ctx().set_cursor_icon(if dragging {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        } else if response.hovered() && active_tool == EditorTool::Zoom {
            let zoom_out = ui.input(|i| i.modifiers.alt);
            ui.ctx().set_cursor_icon(if zoom_out {
                egui::CursorIcon::ZoomOut
            } else {
                egui::CursorIcon::ZoomIn
            });
        }

        // Wheel / trackpad pan & anchored zoom (blocked during pointer gestures per Patchy rule).
        if !dragging && let Some(pointer) = response.hover_pos() {
            let (pan, wheel, pinch) = ui.input(|input| {
                let mut pan = Vec2::ZERO;
                let mut wheel = 0.0;
                for event in &input.events {
                    if let Event::MouseWheel {
                        unit,
                        delta,
                        phase,
                        modifiers,
                        source,
                    } = event
                        && !matches!(phase, TouchPhase::End | TouchPhase::Cancel)
                        && delta.is_finite()
                    {
                        let points = match unit {
                            MouseWheelUnit::Point => *delta,
                            MouseWheelUnit::Line => *delta * 50.0,
                            MouseWheelUnit::Page => *delta * 200.0,
                        };
                        let continuous = matches!(
                            source,
                            MouseWheelSource::Trackpad | MouseWheelSource::Momentum
                        ) || (*source == MouseWheelSource::Unknown
                            && *unit == MouseWheelUnit::Point);
                        if !modifiers.alt && !modifiers.ctrl && (continuous || points.y == 0.0) {
                            pan += points;
                        } else {
                            wheel += points.y;
                        }
                    }
                }
                (pan, wheel, input.zoom_delta())
            });
            session.pan += pan;
            if let Some(factor) = compute_scroll_zoom_factor(wheel, pinch) {
                let next = (zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                session.pan += (pointer - (canvas.center() + session.pan)) * (1.0 - next / zoom);
                session.zoom = Some(next);
                zoom = next;
            }
        }

        if (session.display_zoom - zoom).abs() > 1e-6 {
            session.display_zoom = zoom;
            ui.ctx().request_repaint();
        }

        let image_size = size * (zoom / ppp);
        let visible_minimum = Vec2::splat(32.0)
            .min(image_size * 0.5)
            .min(canvas.size() * 0.5);
        let limit = ((canvas.size() + image_size) * 0.5 - visible_minimum).max(Vec2::ZERO);
        session.pan = session.pan.clamp(-limit, limit);

        let horizontal = Rect::from_min_max(
            Pos2::new(canvas.left(), canvas.bottom()),
            Pos2::new(canvas.right(), area.bottom()),
        );
        let vertical = Rect::from_min_max(
            Pos2::new(canvas.right(), canvas.top()),
            Pos2::new(area.right(), canvas.bottom()),
        );
        scrollbar(
            ui,
            horizontal,
            &mut session.pan.x,
            limit.x,
            canvas.width(),
            true,
        );
        scrollbar(
            ui,
            vertical,
            &mut session.pan.y,
            limit.y,
            canvas.height(),
            false,
        );

        let mut transform = compute_viewport_transform_dpi(
            canvas,
            [doc.width, doc.height],
            zoom,
            [session.pan.x, session.pan.y],
            false,
            ppp,
        );
        // The shared transform applies a 5% floor. Large documents can fit below it.
        if zoom < 0.05 {
            transform.effective_scale = zoom / ppp;
            transform.image_rect =
                Rect::from_center_size(canvas.center() + session.pan, image_size);
        }

        let painter = ui.painter_at(canvas);
        let visible = canvas.intersect(transform.image_rect);
        if visible.is_positive() {
            paint_alpha_checkerboard(&painter, visible, 10.0);
        }
        paint_tiled_canvas(
            ui.ctx(),
            &painter,
            canvas,
            doc,
            &self.store,
            &mut self.tiles,
            transform,
            session.pan,
            zoom,
            dragging,
        );
        if let Some(tex) = live_preview_tex {
            painter.image(
                tex.id(),
                transform.image_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        // Deep-zoom Pixel Grid (Patchy rule: visible at >= 600% when Extras & Pixel Grid are on).
        if session.extras_visible
            && session.pixel_grid_visible
            && zoom >= PIXEL_GRID_MIN_ZOOM
            && visible.is_positive()
        {
            paint_pixel_grid(
                &painter,
                transform.image_rect,
                visible,
                doc.width,
                doc.height,
            );
        }

        painter.rect_stroke(
            transform.image_rect,
            0,
            (1.0, active_palette(ui.ctx()).border_strong),
            egui::StrokeKind::Outside,
        );

        // Document Guides (View > Show > Guides, Ctrl+;)
        if session.extras_visible && state.show_guides && !doc.guides.is_empty() {
            let guide_stroke = Stroke::new(1.0, Color32::from_rgb(0, 200, 255));
            for guide in &doc.guides {
                match guide.orientation {
                    GuideOrientation::Horizontal => {
                        let y = transform.image_rect.top()
                            + guide.position_px * transform.effective_scale;
                        if y >= canvas.top() && y <= canvas.bottom() {
                            painter.hline(canvas.x_range(), y, guide_stroke);
                        }
                    }
                    GuideOrientation::Vertical => {
                        let x = transform.image_rect.left()
                            + guide.position_px * transform.effective_scale;
                        if x >= canvas.left() && x <= canvas.right() {
                            painter.vline(x, canvas.y_range(), guide_stroke);
                        }
                    }
                }
            }
        }

        // Preview guide being dragged from a ruler
        if let Some((orientation, pos_px)) = self.dragging_new_guide {
            let preview_stroke = Stroke::new(1.25, Color32::from_rgb(90, 225, 255));
            match orientation {
                GuideOrientation::Horizontal => {
                    let y = transform.image_rect.top() + pos_px * transform.effective_scale;
                    painter.hline(canvas.x_range(), y, preview_stroke);
                }
                GuideOrientation::Vertical => {
                    let x = transform.image_rect.left() + pos_px * transform.effective_scale;
                    painter.vline(x, canvas.y_range(), preview_stroke);
                }
            }
        }

        // Patchy-style Pixel Rulers (Ctrl+R) + drag-to-create Guides
        let mut extra_commands = Vec::new();
        if state.show_rulers {
            let corner_rect = Rect::from_min_size(area.min, Vec2::splat(RULER_SIZE));
            let top_ruler = Rect::from_min_max(
                Pos2::new(canvas.left(), area.top()),
                Pos2::new(canvas.right(), canvas.top()),
            );
            let left_ruler = Rect::from_min_max(
                Pos2::new(area.left(), canvas.top()),
                Pos2::new(canvas.left(), canvas.bottom()),
            );
            let top_resp = ui.allocate_rect(top_ruler, Sense::drag());
            let left_resp = ui.allocate_rect(left_ruler, Sense::drag());

            if top_resp.drag_started_by(PointerButton::Primary) {
                self.dragging_new_guide = Some((GuideOrientation::Horizontal, 0.0));
            } else if left_resp.drag_started_by(PointerButton::Primary) {
                self.dragging_new_guide = Some((GuideOrientation::Vertical, 0.0));
            }

            if let Some((orientation, ref mut pos_px)) = self.dragging_new_guide {
                if let Some(pointer) = ui.ctx().pointer_latest_pos() {
                    let scale = transform.effective_scale.max(1e-4);
                    *pos_px = match orientation {
                        GuideOrientation::Horizontal => {
                            ((pointer.y - transform.image_rect.top()) / scale).round()
                        }
                        GuideOrientation::Vertical => {
                            ((pointer.x - transform.image_rect.left()) / scale).round()
                        }
                    };
                }
                if ui.input(|i| i.pointer.any_released()) {
                    let committed = self.dragging_new_guide.take();
                    if let Some((ori, px)) = committed
                        && ui
                            .ctx()
                            .pointer_latest_pos()
                            .is_some_and(|p| canvas.contains(p))
                    {
                        extra_commands.push(EditorCommand::AddGuide {
                            orientation: ori,
                            position_px: px,
                        });
                    }
                }
            }

            paint_rulers(
                ui,
                corner_rect,
                top_ruler,
                left_ruler,
                transform.image_rect,
                transform.effective_scale,
                ui.ctx().pointer_hover_pos(),
            );
        } else {
            self.dragging_new_guide = None;
        }

        // Live Preview overlay for Canvas Size dialog (Rule #16: un-dimmed canvas)
        if let Some(preview_doc) = preview_canvas_rect {
            let p_min =
                crate::tools::doc_to_screen(transform, Pos2::new(preview_doc[0], preview_doc[1]));
            let p_max =
                crate::tools::doc_to_screen(transform, Pos2::new(preview_doc[2], preview_doc[3]));
            let p_rect = Rect::from_two_pos(p_min, p_max);
            let accent = active_palette(ui.ctx()).accent;
            painter.rect_stroke(
                p_rect,
                0,
                Stroke::new(2.0, Color32::BLACK),
                egui::StrokeKind::Outside,
            );
            painter.rect_stroke(
                p_rect,
                0,
                Stroke::new(1.5, accent),
                egui::StrokeKind::Outside,
            );
        }

        let tool_out = tools.handle_and_paint(
            ui,
            &painter,
            &response,
            transform,
            &self.store,
            state,
            doc,
            session,
            options,
            space_panning || dragging,
        );

        let mut commands = tool_out.commands;
        commands.extend(extra_commands);
        CanvasStepOutcome {
            gesture: if dragging {
                ActiveGesture::CanvasPan
            } else if self.dragging_new_guide.is_some() {
                ActiveGesture::ToolDrag
            } else {
                tool_out.gesture
            },
            commands,
            feedback: tool_out.feedback,
        }
    }
}

fn ruler_major_step_px(scale: f32) -> f32 {
    let min_px_per_major = 72.0 / scale.max(1e-4);
    let pow10 = 10.0f32.powf(min_px_per_major.log10().floor());
    for mult in [1.0, 2.0, 5.0, 10.0] {
        let candidate = pow10 * mult;
        if candidate >= min_px_per_major {
            return candidate.max(1.0);
        }
    }
    (pow10 * 10.0).max(1.0)
}

fn paint_rulers(
    ui: &Ui,
    corner: Rect,
    top_rect: Rect,
    left_rect: Rect,
    image_rect: Rect,
    scale: f32,
    pointer: Option<Pos2>,
) {
    let pal = active_palette(ui.ctx());
    let p = ui.painter();
    let tick_stroke = Stroke::new(1.0, pal.border_strong);
    let minor_stroke = Stroke::new(1.0, pal.border);
    let font = FontId::proportional(9.5);
    let step = ruler_major_step_px(scale);
    let sub = step / 5.0;

    // Corner box ("px")
    p.rect_filled(corner, CornerRadius::ZERO, pal.bg_surface);
    p.text(
        corner.center(),
        Align2::CENTER_CENTER,
        "px",
        font.clone(),
        pal.text_muted,
    );
    p.hline(corner.x_range(), corner.bottom() - 0.5, tick_stroke);
    p.vline(corner.right() - 0.5, corner.y_range(), tick_stroke);

    // Top ruler
    let tp = ui.painter_at(top_rect);
    tp.rect_filled(top_rect, CornerRadius::ZERO, pal.bg_surface);
    let start_x = (((top_rect.left() - image_rect.left()) / scale.max(1e-4)) / step).floor() * step;
    let end_x = (((top_rect.right() - image_rect.left()) / scale.max(1e-4)) / step).ceil() * step;
    let mut x_px = start_x;
    let mut guard = 0;
    while x_px <= end_x && guard < 200 {
        guard += 1;
        let sx = image_rect.left() + x_px * scale;
        tp.vline(
            sx,
            (top_rect.bottom() - 9.0)..=top_rect.bottom(),
            tick_stroke,
        );
        tp.text(
            Pos2::new(sx + 3.0, top_rect.top() + 2.0),
            Align2::LEFT_TOP,
            format!("{}", x_px.round() as i64),
            font.clone(),
            pal.text_muted,
        );
        for k in 1..5 {
            let sub_x = image_rect.left() + (x_px + sub * k as f32) * scale;
            tp.vline(
                sub_x,
                (top_rect.bottom() - 4.0)..=top_rect.bottom(),
                minor_stroke,
            );
        }
        x_px += step;
    }
    if let Some(pos) = pointer
        && pos.x >= top_rect.left()
        && pos.x <= top_rect.right()
    {
        tp.vline(pos.x, top_rect.y_range(), Stroke::new(1.0, pal.accent));
    }
    tp.hline(top_rect.x_range(), top_rect.bottom() - 0.5, tick_stroke);

    // Left ruler
    let lp = ui.painter_at(left_rect);
    lp.rect_filled(left_rect, CornerRadius::ZERO, pal.bg_surface);
    let start_y = (((left_rect.top() - image_rect.top()) / scale.max(1e-4)) / step).floor() * step;
    let end_y = (((left_rect.bottom() - image_rect.top()) / scale.max(1e-4)) / step).ceil() * step;
    let mut y_px = start_y;
    let mut guard_y = 0;
    while y_px <= end_y && guard_y < 200 {
        guard_y += 1;
        let sy = image_rect.top() + y_px * scale;
        lp.hline(
            (left_rect.right() - 9.0)..=left_rect.right(),
            sy,
            tick_stroke,
        );
        lp.text(
            Pos2::new(left_rect.left() + 2.0, sy + 2.0),
            Align2::LEFT_TOP,
            format!("{}", y_px.round() as i64),
            font.clone(),
            pal.text_muted,
        );
        for k in 1..5 {
            let sub_y = image_rect.top() + (y_px + sub * k as f32) * scale;
            lp.hline(
                (left_rect.right() - 4.0)..=left_rect.right(),
                sub_y,
                minor_stroke,
            );
        }
        y_px += step;
    }
    if let Some(pos) = pointer
        && pos.y >= left_rect.top()
        && pos.y <= left_rect.bottom()
    {
        lp.hline(left_rect.x_range(), pos.y, Stroke::new(1.0, pal.accent));
    }
    lp.vline(left_rect.right() - 0.5, left_rect.y_range(), tick_stroke);
}

fn paint_pixel_grid(
    painter: &egui::Painter,
    image_rect: Rect,
    visible: Rect,
    doc_w: u32,
    doc_h: u32,
) {
    let step_x = image_rect.width() / doc_w.max(1) as f32;
    let step_y = image_rect.height() / doc_h.max(1) as f32;
    if step_x < 4.0 || step_y < 4.0 {
        return;
    }
    let stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(128, 128, 128, 90));
    let start_x = (((visible.left() - image_rect.left()) / step_x)
        .ceil()
        .max(1.0)) as u32;
    let end_x = (((visible.right() - image_rect.left()) / step_x).floor() as u32).min(doc_w);
    for x in start_x..end_x {
        let px = image_rect.left() + x as f32 * step_x;
        painter.line_segment(
            [
                Pos2::new(px, visible.top()),
                Pos2::new(px, visible.bottom()),
            ],
            stroke,
        );
    }
    let start_y = (((visible.top() - image_rect.top()) / step_y)
        .ceil()
        .max(1.0)) as u32;
    let end_y = (((visible.bottom() - image_rect.top()) / step_y).floor() as u32).min(doc_h);
    for y in start_y..end_y {
        let py = image_rect.top() + y as f32 * step_y;
        painter.line_segment(
            [
                Pos2::new(visible.left(), py),
                Pos2::new(visible.right(), py),
            ],
            stroke,
        );
    }
}

fn scrollbar(ui: &mut Ui, track: Rect, pan: &mut f32, limit: f32, page: f32, horizontal: bool) {
    let palette = active_palette(ui.ctx());
    let response = ui.allocate_rect(track, Sense::click_and_drag());
    let length = if horizontal {
        track.width()
    } else {
        track.height()
    };
    let thumb = (length * page / (page + limit * 2.0).max(1.0))
        .max(20.0)
        .min(length);
    let travel = length - thumb;
    let coordinate = |position: Pos2| {
        if horizontal {
            position.x - track.left()
        } else {
            position.y - track.top()
        }
    };
    let offset = |pan: f32| {
        if limit > 0.0 {
            (1.0 - pan / limit) * 0.5 * travel
        } else {
            0.0
        }
    };
    let grab_id = response.id.with("thumb_grab");
    if travel > 0.0
        && (response.is_pointer_button_down_on() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let point = coordinate(pointer);
        let previous = offset(*pan);
        let grab = ui.ctx().data_mut(|data| {
            let grab = data.get_temp::<f32>(grab_id).unwrap_or_else(|| {
                if (previous..=previous + thumb).contains(&point) {
                    point - previous
                } else {
                    thumb * 0.5
                }
            });
            data.insert_temp(grab_id, grab);
            grab
        });
        *pan = (1.0 - 2.0 * ((point - grab) / travel).clamp(0.0, 1.0)) * limit;
    } else {
        ui.ctx().data_mut(|data| data.remove::<f32>(grab_id));
    }
    let start = offset(*pan);
    let handle = if horizontal {
        Rect::from_min_size(
            track.min + Vec2::new(start, 2.0),
            Vec2::new(thumb, track.height() - 4.0),
        )
    } else {
        Rect::from_min_size(
            track.min + Vec2::new(2.0, start),
            Vec2::new(track.width() - 4.0, thumb),
        )
    };
    ui.painter().rect_filled(track, 0, palette.bg_surface);
    ui.painter().rect_filled(
        handle,
        2,
        if response.hovered() || response.dragged() {
            palette.text_muted
        } else {
            palette.border_strong
        },
    );
}
