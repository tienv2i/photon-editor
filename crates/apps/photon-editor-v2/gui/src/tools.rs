use comp_egui_viewport::ViewportTransform;
use editor_core::{SharedDocumentStore, sample_document_color};
use editor_protocol::{
    BrushKind, BrushStrokeParams, DocumentId, DocumentSummary, EditorCommand, EditorResample,
    EditorState, EditorTool, GradientParams, GradientRepeat, GradientStop, LayerId, TextLayerSpec,
    TransformSpec, TransformTargetKind, VectorGeometry, VectorItem, VectorPathCommand,
    VectorStrokeStyle,
};
use egui::{Color32, Painter, PointerButton, Pos2, Rect, Response, Stroke, StrokeKind, Ui, Vec2};

use crate::session::{ActiveGesture, DocumentSession, StatusFeedback};
use crate::tool_options::{ShapeToolKind, ToolOptions};

#[derive(Debug, Clone)]
pub struct PendingFreeTransform {
    pub orig_rect: [f32; 4],
    pub tx: f32,
    pub ty: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub angle_deg: f32,
}

impl PendingFreeTransform {
    pub fn from_doc(doc: &DocumentSummary) -> Self {
        let orig_rect = [0.0, 0.0, doc.width.max(1) as f32, doc.height.max(1) as f32];
        Self {
            orig_rect,
            tx: 0.0,
            ty: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            angle_deg: 0.0,
        }
    }

    pub fn center(&self) -> Pos2 {
        Pos2::new(
            (self.orig_rect[0] + self.orig_rect[2]) * 0.5 + self.tx,
            (self.orig_rect[1] + self.orig_rect[3]) * 0.5 + self.ty,
        )
    }

    pub fn transform_point(&self, p: Pos2) -> Pos2 {
        let cx = (self.orig_rect[0] + self.orig_rect[2]) * 0.5;
        let cy = (self.orig_rect[1] + self.orig_rect[3]) * 0.5;
        let sx = (p.x - cx) * self.scale_x;
        let sy = (p.y - cy) * self.scale_y;
        let rad = self.angle_deg.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        Pos2::new(
            cx + self.tx + sx * cos_a - sy * sin_a,
            cy + self.ty + sx * sin_a + sy * cos_a,
        )
    }

    pub fn corners_doc(&self) -> [Pos2; 4] {
        let [x0, y0, x1, y1] = self.orig_rect;
        [
            self.transform_point(Pos2::new(x0, y0)),
            self.transform_point(Pos2::new(x1, y0)),
            self.transform_point(Pos2::new(x1, y1)),
            self.transform_point(Pos2::new(x0, y1)),
        ]
    }

    pub fn affine_matrix(&self) -> [f64; 6] {
        let cx = f64::from((self.orig_rect[0] + self.orig_rect[2]) * 0.5);
        let cy = f64::from((self.orig_rect[1] + self.orig_rect[3]) * 0.5);
        let sx = f64::from(self.scale_x);
        let sy = f64::from(self.scale_y);
        let rad = f64::from(self.angle_deg).to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        let a = sx * cos_a;
        let b = sx * sin_a;
        let c = -sy * sin_a;
        let d = sy * cos_a;
        let tx = cx + f64::from(self.tx) - (a * cx + c * cy);
        let ty = cy + f64::from(self.ty) - (b * cx + d * cy);
        [a, b, c, d, tx, ty]
    }
}

#[derive(Debug, Clone, Copy)]
enum FreeTransformHandle {
    Move,
    ScaleCorner,
    Rotate,
}

#[derive(Default)]
pub struct ToolStepOutcome {
    pub commands: Vec<EditorCommand>,
    pub feedback: Option<StatusFeedback>,
    pub gesture: ActiveGesture,
}

enum DragState {
    MoveLayer {
        layer_id: LayerId,
        start_doc: Pos2,
        origin_offset: [i32; 2],
        gesture_id: String,
    },
    Brush {
        is_eraser: bool,
        points: Vec<[f32; 2]>,
    },
    Marquee {
        start_doc: Pos2,
        current_doc: Pos2,
    },
    Lasso {
        points: Vec<[f32; 2]>,
    },
    Gradient {
        start_doc: Pos2,
        end_doc: Pos2,
    },
    CropDrag {
        start_doc: Pos2,
        current_doc: Pos2,
    },
    ShapeDrag {
        start_doc: Pos2,
        current_doc: Pos2,
    },
    FreeTransformDrag {
        handle: FreeTransformHandle,
        start_doc: Pos2,
        origin_tx: f32,
        origin_ty: f32,
        origin_sx: f32,
        origin_sy: f32,
        origin_angle: f32,
        start_angle_rad: f32,
        start_dist: f32,
    },
    Eyedropper {
        set_bg: bool,
    },
}

/// Self-contained canvas tool state machine & overlay renderer (Patchy single-gesture rule).
#[derive(Default)]
pub struct ToolController {
    drag: Option<DragState>,
    pending_crop: Option<[i32; 4]>,
    pending_pen: Vec<[f32; 2]>,
    pending_transform: Option<PendingFreeTransform>,
    gesture_seq: u64,
    last_tool: Option<EditorTool>,
    last_doc: Option<DocumentId>,
}

impl ToolController {
    pub fn pending_crop(&self) -> Option<[i32; 4]> {
        self.pending_crop
    }

    pub fn pending_pen_len(&self) -> usize {
        self.pending_pen.len()
    }

    pub fn pending_transform_mut(&mut self) -> Option<&mut PendingFreeTransform> {
        self.pending_transform.as_mut()
    }

    pub fn begin_free_transform(&mut self, doc: &DocumentSummary) {
        self.drag = None;
        self.pending_crop = None;
        self.pending_pen.clear();
        self.pending_transform = Some(PendingFreeTransform::from_doc(doc));
    }

    pub fn commit_free_transform(&mut self) -> Option<EditorCommand> {
        let tf = self.pending_transform.take()?;
        self.drag = None;
        Some(EditorCommand::CommitTransform {
            spec: TransformSpec::Affine {
                matrix: tf.affine_matrix(),
            },
            resample: EditorResample::Bicubic,
            target: TransformTargetKind::default(),
        })
    }

    pub fn commit_pen(
        &mut self,
        fg_color: [u8; 4],
        bg_color: [u8; 4],
        options: &ToolOptions,
        force_closed: bool,
    ) -> Option<EditorCommand> {
        if self.pending_pen.len() < 2 {
            self.pending_pen.clear();
            return None;
        }
        let pts = std::mem::take(&mut self.pending_pen);
        let closed = force_closed || options.pen_closed;
        let mut commands = Vec::with_capacity(pts.len() + 1);
        commands.push(VectorPathCommand::MoveTo {
            x: pts[0][0],
            y: pts[0][1],
        });
        for p in &pts[1..] {
            commands.push(VectorPathCommand::LineTo { x: p[0], y: p[1] });
        }
        if closed {
            commands.push(VectorPathCommand::Close);
        }
        let item = VectorItem {
            geometry: VectorGeometry::Path { commands, closed },
            fill_rgba: options.pen_fill_enabled.then_some(fg_color),
            stroke: Some(VectorStrokeStyle {
                rgba: if options.pen_fill_enabled {
                    bg_color
                } else {
                    fg_color
                },
                width_px: options.pen_stroke_width.clamp(0.5, 100.0),
                ..VectorStrokeStyle::default()
            }),
            ..VectorItem::default()
        };
        Some(EditorCommand::AddVectorItem {
            layer_id: None,
            item,
            force_new_layer: false,
        })
    }

    pub fn cancel_all(&mut self) {
        self.drag = None;
        self.pending_crop = None;
        self.pending_pen.clear();
        self.pending_transform = None;
    }

    pub fn commit_crop(&mut self) -> Option<EditorCommand> {
        let rect = self.pending_crop.take()?;
        if rect[2] > rect[0] && rect[3] > rect[1] {
            Some(EditorCommand::CropCanvas { rect })
        } else {
            None
        }
    }

    pub fn sync_context(&mut self, active_tool: EditorTool, active_doc: Option<DocumentId>) {
        if self.last_tool != Some(active_tool) || self.last_doc != active_doc {
            self.drag = None;
            if self.last_tool == Some(EditorTool::Crop) && active_tool != EditorTool::Crop {
                self.pending_crop = None;
            }
            if self.last_tool == Some(EditorTool::Pen) && active_tool != EditorTool::Pen {
                self.pending_pen.clear();
            }
            if self.last_doc != active_doc {
                self.pending_crop = None;
                self.pending_pen.clear();
                self.pending_transform = None;
            }
            self.last_tool = Some(active_tool);
            self.last_doc = active_doc;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_and_paint(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        response: &Response,
        transform: ViewportTransform,
        store: &SharedDocumentStore,
        state: &EditorState,
        doc: &DocumentSummary,
        session: &DocumentSession,
        options: &ToolOptions,
        space_panning: bool,
    ) -> ToolStepOutcome {
        let mut out = ToolStepOutcome::default();
        self.sync_context(state.active_tool, Some(doc.id));

        // Esc cancels any in-progress gesture, pending crop, pen path, or free transform.
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            && (self.drag.is_some()
                || self.pending_crop.is_some()
                || !self.pending_pen.is_empty()
                || self.pending_transform.is_some())
        {
            self.cancel_all();
            out.feedback = Some(StatusFeedback {
                message: "Cancelled".to_owned(),
                is_error: false,
            });
        }

        // Enter commits pending free transform, crop, or pen path.
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if self.pending_transform.is_some() {
                if let Some(cmd) = self.commit_free_transform() {
                    out.commands.push(cmd);
                    out.feedback = Some(StatusFeedback {
                        message: "Applied Free Transform".to_owned(),
                        is_error: false,
                    });
                }
            } else if self.pending_crop.is_some() {
                if let Some(cmd) = self.commit_crop() {
                    out.commands.push(cmd);
                    out.feedback = Some(StatusFeedback {
                        message: "Cropped canvas".to_owned(),
                        is_error: false,
                    });
                }
            } else if self.pending_pen.len() >= 2
                && let Some(cmd) = self.commit_pen(state.fg_color, state.bg_color, options, false)
            {
                out.commands.push(cmd);
                out.feedback = Some(StatusFeedback {
                    message: "Created vector path".to_owned(),
                    is_error: false,
                });
            }
        }

        // Paint persistent selection outline when Extras are visible.
        if session.extras_visible
            && let Some(sel) = &doc.selection
        {
            let rect = doc_rect_to_screen(transform, sel.bounds_px);
            paint_dual_dashed_rect(painter, rect);
        }

        if space_panning || matches!(state.active_tool, EditorTool::Hand | EditorTool::Zoom) {
            self.drag = None;
            return out;
        }

        let pointer_screen = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        let pointer_doc = pointer_screen.map(|p| screen_to_doc(transform, p));

        // Update hover cursor & brush circle preview
        if response.hovered() {
            match state.active_tool {
                EditorTool::Brush | EditorTool::Eraser => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    if let Some(pos) = pointer_screen {
                        let radius =
                            (options.brush_size_px * 0.5 * transform.effective_scale).max(2.0);
                        paint_dual_circle(painter, pos, radius);
                    }
                }
                EditorTool::SelectRect
                | EditorTool::SelectEllipse
                | EditorTool::SelectLasso
                | EditorTool::SelectMagicWand
                | EditorTool::Crop
                | EditorTool::Gradient
                | EditorTool::Eyedropper
                | EditorTool::Shape
                | EditorTool::Pen => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
                EditorTool::Text => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                }
                EditorTool::ObjectSelect | EditorTool::Move | EditorTool::PathSelect => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                }
                _ => {}
            }
        }

        // Begin drag / click
        if response.drag_started_by(PointerButton::Primary)
            && let Some(start_doc) = pointer_doc
        {
            if let Some(tf) = &self.pending_transform {
                let start_screen = doc_to_screen(transform, start_doc);
                let corners = tf.corners_doc();
                let center_doc = tf.center();
                let top_mid = Pos2::new(
                    (corners[0].x + corners[1].x) * 0.5,
                    (corners[0].y + corners[1].y) * 0.5,
                );
                let rot_knob_screen = doc_to_screen(transform, top_mid) - Vec2::new(0.0, 22.0);
                let handle = if rot_knob_screen.distance(start_screen) <= 12.0 {
                    FreeTransformHandle::Rotate
                } else if corners
                    .iter()
                    .any(|c| doc_to_screen(transform, *c).distance(start_screen) <= 12.0)
                {
                    FreeTransformHandle::ScaleCorner
                } else {
                    FreeTransformHandle::Move
                };
                let delta = start_doc - center_doc;
                self.drag = Some(DragState::FreeTransformDrag {
                    handle,
                    start_doc,
                    origin_tx: tf.tx,
                    origin_ty: tf.ty,
                    origin_sx: tf.scale_x,
                    origin_sy: tf.scale_y,
                    origin_angle: tf.angle_deg,
                    start_angle_rad: delta.y.atan2(delta.x),
                    start_dist: delta.length().max(1.0),
                });
            } else {
                self.begin_drag(
                    ui,
                    state.active_tool,
                    doc,
                    store,
                    options,
                    start_doc,
                    &mut out,
                );
            }
        } else if response.clicked_by(PointerButton::Primary)
            && self.drag.is_none()
            && self.pending_transform.is_none()
            && let Some(click_doc) = pointer_doc
        {
            self.handle_click(
                ui,
                state.active_tool,
                doc,
                store,
                options,
                state.fg_color,
                state.bg_color,
                transform,
                click_doc,
                &mut out,
            );
        }

        // Continue active drag
        if response.dragged_by(PointerButton::Primary)
            && let Some(cur_doc) = pointer_doc
        {
            self.update_drag(ui, doc, store, options, cur_doc, &mut out);
        }

        // Finish drag on release
        if response.drag_stopped_by(PointerButton::Primary) {
            self.finish_drag(ui, doc, state, options, &mut out);
        }

        // Paint live overlays for active drag, pending crop, pen path, or free transform
        self.paint_overlays(painter, transform, doc, state, options, pointer_doc);

        if self.drag.is_some() {
            out.gesture = ActiveGesture::ToolDrag;
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_drag(
        &mut self,
        ui: &Ui,
        tool: EditorTool,
        doc: &DocumentSummary,
        store: &SharedDocumentStore,
        options: &ToolOptions,
        start_doc: Pos2,
        out: &mut ToolStepOutcome,
    ) {
        match tool {
            EditorTool::ObjectSelect | EditorTool::Move | EditorTool::PathSelect => {
                let Some(layer) = active_layer(doc) else {
                    out.feedback = Some(StatusFeedback {
                        message: "Move: select a layer first".to_owned(),
                        is_error: true,
                    });
                    return;
                };
                if layer.locked {
                    out.feedback = Some(StatusFeedback {
                        message: format!("Layer \"{}\" is locked", layer.name),
                        is_error: true,
                    });
                    return;
                }
                self.gesture_seq += 1;
                self.drag = Some(DragState::MoveLayer {
                    layer_id: layer.id,
                    start_doc,
                    origin_offset: [layer.offset_x, layer.offset_y],
                    gesture_id: format!("v2-move-{}", self.gesture_seq),
                });
            }
            EditorTool::Brush | EditorTool::Eraser => {
                let Some(layer) = active_layer(doc) else {
                    out.feedback = Some(StatusFeedback {
                        message: "Brush: select a layer first".to_owned(),
                        is_error: true,
                    });
                    return;
                };
                if layer.locked {
                    out.feedback = Some(StatusFeedback {
                        message: format!("Layer \"{}\" is locked", layer.name),
                        is_error: true,
                    });
                    return;
                }
                self.drag = Some(DragState::Brush {
                    is_eraser: tool == EditorTool::Eraser,
                    points: vec![[start_doc.x, start_doc.y]],
                });
            }
            EditorTool::SelectRect | EditorTool::SelectEllipse => {
                self.drag = Some(DragState::Marquee {
                    start_doc,
                    current_doc: start_doc,
                });
            }
            EditorTool::SelectLasso => {
                self.drag = Some(DragState::Lasso {
                    points: vec![[start_doc.x, start_doc.y]],
                });
            }
            EditorTool::Gradient => {
                if let Some(layer) = active_layer(doc)
                    && layer.locked
                {
                    out.feedback = Some(StatusFeedback {
                        message: format!("Layer \"{}\" is locked", layer.name),
                        is_error: true,
                    });
                    return;
                }
                self.drag = Some(DragState::Gradient {
                    start_doc,
                    end_doc: start_doc,
                });
            }
            EditorTool::Crop => {
                self.drag = Some(DragState::CropDrag {
                    start_doc,
                    current_doc: start_doc,
                });
            }
            EditorTool::Shape => {
                self.drag = Some(DragState::ShapeDrag {
                    start_doc,
                    current_doc: start_doc,
                });
            }
            EditorTool::Eyedropper => {
                let set_bg = ui.input(|i| i.modifiers.alt);
                self.drag = Some(DragState::Eyedropper { set_bg });
                pick_color(
                    store,
                    doc.id,
                    start_doc,
                    options.eyedropper_sample_all,
                    set_bg,
                    out,
                );
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_click(
        &mut self,
        ui: &Ui,
        tool: EditorTool,
        doc: &DocumentSummary,
        store: &SharedDocumentStore,
        options: &ToolOptions,
        fg_color: [u8; 4],
        bg_color: [u8; 4],
        transform: ViewportTransform,
        click_doc: Pos2,
        out: &mut ToolStepOutcome,
    ) {
        match tool {
            EditorTool::Brush | EditorTool::Eraser => {
                if let Some(layer) = active_layer(doc) {
                    if layer.locked {
                        out.feedback = Some(StatusFeedback {
                            message: format!("Layer \"{}\" is locked", layer.name),
                            is_error: true,
                        });
                        return;
                    }
                    let params = build_brush_params(tool == EditorTool::Eraser, fg_color, options);
                    out.commands.push(EditorCommand::ApplyBrushStroke {
                        params,
                        points: vec![[click_doc.x, click_doc.y]],
                    });
                } else {
                    out.feedback = Some(StatusFeedback {
                        message: "Brush: select a layer first".to_owned(),
                        is_error: true,
                    });
                }
            }
            EditorTool::PaintBucket => {
                out.commands.push(EditorCommand::FloodFill {
                    x: click_doc.x.floor() as i32,
                    y: click_doc.y.floor() as i32,
                    rgba: fg_color,
                    opacity: options.brush_opacity,
                    tolerance: options.wand_tolerance,
                    contiguous: options.wand_contiguous,
                    sample_all_layers: options.wand_sample_all,
                    blend_mode: options.brush_blend_mode,
                });
            }
            EditorTool::SelectMagicWand => {
                out.commands.push(EditorCommand::SelectMagicWand {
                    seed_px: [click_doc.x.floor() as i32, click_doc.y.floor() as i32],
                    tolerance: options.wand_tolerance,
                    contiguous: options.wand_contiguous,
                    sample_all_layers: options.wand_sample_all,
                    anti_alias: options.selection_anti_alias,
                    mode: options.selection_mode,
                    feather_px: options.selection_feather_px,
                });
            }
            EditorTool::Text => {
                let text = if options.text_content.trim().is_empty() {
                    "Photon".to_owned()
                } else {
                    options.text_content.clone()
                };
                out.commands.push(EditorCommand::AddTextLayer {
                    name: None,
                    spec: TextLayerSpec {
                        text,
                        x: click_doc.x.round(),
                        y: click_doc.y.round(),
                        font_size: options.text_font_size.clamp(6.0, 512.0),
                        color: fg_color,
                        align: options.text_align,
                        bold: options.text_bold,
                        italic: options.text_italic,
                        ..TextLayerSpec::default()
                    },
                });
                out.feedback = Some(StatusFeedback {
                    message: "Added text layer".to_owned(),
                    is_error: false,
                });
            }
            EditorTool::Pen => {
                if self.pending_pen.len() >= 3 {
                    let first = doc_to_screen(
                        transform,
                        Pos2::new(self.pending_pen[0][0], self.pending_pen[0][1]),
                    );
                    let cur = doc_to_screen(transform, click_doc);
                    if first.distance(cur) <= 10.0 {
                        if let Some(cmd) = self.commit_pen(fg_color, bg_color, options, true) {
                            out.commands.push(cmd);
                            out.feedback = Some(StatusFeedback {
                                message: "Closed vector path".to_owned(),
                                is_error: false,
                            });
                        }
                        return;
                    }
                }
                self.pending_pen.push([click_doc.x, click_doc.y]);
            }
            EditorTool::Eyedropper => {
                let set_bg = ui.input(|i| i.modifiers.alt);
                pick_color(
                    store,
                    doc.id,
                    click_doc,
                    options.eyedropper_sample_all,
                    set_bg,
                    out,
                );
            }
            _ => {}
        }
    }

    fn update_drag(
        &mut self,
        ui: &Ui,
        doc: &DocumentSummary,
        store: &SharedDocumentStore,
        options: &ToolOptions,
        cur_doc: Pos2,
        out: &mut ToolStepOutcome,
    ) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        match drag {
            DragState::MoveLayer {
                layer_id,
                start_doc,
                origin_offset,
                gesture_id,
            } => {
                let dx = (cur_doc.x - start_doc.x).round() as i32;
                let dy = (cur_doc.y - start_doc.y).round() as i32;
                out.commands.push(EditorCommand::MoveLayer {
                    layer_id: *layer_id,
                    offset_x: origin_offset[0] + dx,
                    offset_y: origin_offset[1] + dy,
                    gesture_id: Some(gesture_id.clone()),
                });
            }
            DragState::Brush { points, .. } => {
                if let Some(&last) = points.last() {
                    let dist_sq = (cur_doc.x - last[0]).powi(2) + (cur_doc.y - last[1]).powi(2);
                    if dist_sq >= 1.0 {
                        points.push([cur_doc.x, cur_doc.y]);
                    }
                }
            }
            DragState::Marquee { current_doc, .. } => {
                *current_doc = cur_doc;
            }
            DragState::Lasso { points } => {
                if let Some(&last) = points.last() {
                    let dist_sq = (cur_doc.x - last[0]).powi(2) + (cur_doc.y - last[1]).powi(2);
                    if dist_sq >= 4.0 {
                        points.push([cur_doc.x, cur_doc.y]);
                    }
                }
            }
            DragState::Gradient { end_doc, .. } => {
                *end_doc = cur_doc;
            }
            DragState::CropDrag { current_doc, .. } | DragState::ShapeDrag { current_doc, .. } => {
                *current_doc = cur_doc;
            }
            DragState::FreeTransformDrag {
                handle,
                start_doc,
                origin_tx,
                origin_ty,
                origin_sx,
                origin_sy,
                origin_angle,
                start_angle_rad,
                start_dist,
            } => {
                if let Some(tf) = &mut self.pending_transform {
                    let shift = ui.input(|i| i.modifiers.shift);
                    match handle {
                        FreeTransformHandle::Move => {
                            tf.tx = *origin_tx + (cur_doc.x - start_doc.x);
                            tf.ty = *origin_ty + (cur_doc.y - start_doc.y);
                        }
                        FreeTransformHandle::ScaleCorner => {
                            let center = tf.center();
                            let dist = (cur_doc - center).length().max(1.0);
                            let ratio = (dist / *start_dist).clamp(0.05, 16.0);
                            tf.scale_x = (*origin_sx * ratio).clamp(0.05, 16.0);
                            tf.scale_y = (*origin_sy * ratio).clamp(0.05, 16.0);
                        }
                        FreeTransformHandle::Rotate => {
                            let center = tf.center();
                            let delta = cur_doc - center;
                            let cur_rad = delta.y.atan2(delta.x);
                            let mut next =
                                *origin_angle + (cur_rad - *start_angle_rad).to_degrees();
                            if shift {
                                next = (next / 15.0).round() * 15.0;
                            }
                            tf.angle_deg = next;
                        }
                    }
                }
            }
            DragState::Eyedropper { set_bg } => {
                pick_color(
                    store,
                    doc.id,
                    cur_doc,
                    options.eyedropper_sample_all,
                    *set_bg,
                    out,
                );
            }
        }
    }

    fn finish_drag(
        &mut self,
        ui: &Ui,
        doc: &DocumentSummary,
        state: &EditorState,
        options: &ToolOptions,
        out: &mut ToolStepOutcome,
    ) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag {
            DragState::MoveLayer { .. } | DragState::Eyedropper { .. } => {}
            DragState::Brush { is_eraser, points } => {
                if !points.is_empty() {
                    let params = build_brush_params(is_eraser, state.fg_color, options);
                    out.commands
                        .push(EditorCommand::ApplyBrushStroke { params, points });
                }
            }
            DragState::Marquee {
                start_doc,
                current_doc,
            } => {
                let shift = ui.input(|i| i.modifiers.shift);
                let alt = ui.input(|i| i.modifiers.alt);
                let rect = compute_marquee_rect(start_doc, current_doc, shift, alt);
                if rect[2] > rect[0] && rect[3] > rect[1] {
                    if state.active_tool == EditorTool::SelectEllipse {
                        out.commands.push(EditorCommand::SelectEllipse {
                            rect,
                            mode: options.selection_mode,
                            feather_px: options.selection_feather_px,
                            anti_alias: options.selection_anti_alias,
                        });
                    } else {
                        out.commands.push(EditorCommand::SelectRect {
                            rect,
                            mode: options.selection_mode,
                            feather_px: options.selection_feather_px,
                        });
                    }
                }
            }
            DragState::Lasso { points } => {
                if points.len() >= 3 {
                    out.commands.push(EditorCommand::SelectPolygon {
                        points,
                        mode: options.selection_mode,
                        feather_px: options.selection_feather_px,
                        anti_alias: options.selection_anti_alias,
                    });
                }
            }
            DragState::Gradient { start_doc, end_doc } => {
                if (start_doc - end_doc).length() >= 1.0 {
                    out.commands.push(EditorCommand::DrawGradient {
                        params: GradientParams {
                            start: [f64::from(start_doc.x), f64::from(start_doc.y)],
                            end: [f64::from(end_doc.x), f64::from(end_doc.y)],
                            stops: vec![
                                GradientStop {
                                    pos: 0.0,
                                    color: [
                                        state.fg_color[0],
                                        state.fg_color[1],
                                        state.fg_color[2],
                                    ],
                                    alpha: f64::from(state.fg_color[3]) / 255.0,
                                },
                                GradientStop {
                                    pos: 1.0,
                                    color: [
                                        state.bg_color[0],
                                        state.bg_color[1],
                                        state.bg_color[2],
                                    ],
                                    alpha: f64::from(state.bg_color[3]) / 255.0,
                                },
                            ],
                            kind: options.gradient_kind,
                            repeat: GradientRepeat::None,
                            blend_mode: editor_protocol::BlendMode::Normal,
                            opacity: options.gradient_opacity,
                            reverse: options.gradient_reverse,
                            dither: options.gradient_dither,
                        },
                    });
                }
            }
            DragState::CropDrag {
                start_doc,
                current_doc,
            } => {
                let raw = compute_marquee_rect(start_doc, current_doc, false, false);
                let clamped = [
                    raw[0].clamp(0, doc.width as i32),
                    raw[1].clamp(0, doc.height as i32),
                    raw[2].clamp(0, doc.width as i32),
                    raw[3].clamp(0, doc.height as i32),
                ];
                if clamped[2] > clamped[0] && clamped[3] > clamped[1] {
                    self.pending_crop = Some(clamped);
                }
            }
            DragState::ShapeDrag {
                start_doc,
                current_doc,
            } => {
                let shift = ui.input(|i| i.modifiers.shift);
                let alt = ui.input(|i| i.modifiers.alt);
                let rect = compute_marquee_rect(start_doc, current_doc, shift, alt);
                let w = (rect[2] - rect[0]) as f32;
                let h = (rect[3] - rect[1]) as f32;
                if w >= 2.0 || h >= 2.0 {
                    let geometry = match options.shape_kind {
                        ShapeToolKind::Rectangle => VectorGeometry::Rect {
                            x: rect[0] as f32,
                            y: rect[1] as f32,
                            width: w.max(1.0),
                            height: h.max(1.0),
                            corner_radius: 0.0,
                        },
                        ShapeToolKind::RoundedRect => VectorGeometry::Rect {
                            x: rect[0] as f32,
                            y: rect[1] as f32,
                            width: w.max(1.0),
                            height: h.max(1.0),
                            corner_radius: options.shape_corner_radius.min(w.min(h) * 0.5),
                        },
                        ShapeToolKind::Ellipse => VectorGeometry::Ellipse {
                            cx: rect[0] as f32 + w * 0.5,
                            cy: rect[1] as f32 + h * 0.5,
                            rx: (w * 0.5).max(1.0),
                            ry: (h * 0.5).max(1.0),
                        },
                        ShapeToolKind::Polygon | ShapeToolKind::Star => VectorGeometry::Polygon {
                            cx: rect[0] as f32 + w * 0.5,
                            cy: rect[1] as f32 + h * 0.5,
                            radius: (w.max(h) * 0.5).max(2.0),
                            sides: options.shape_sides.clamp(3, 32),
                            star: options.shape_kind == ShapeToolKind::Star,
                            inner_radius_ratio: 0.5,
                            rotation_deg: 0.0,
                        },
                        ShapeToolKind::Line => VectorGeometry::Line {
                            x0: start_doc.x,
                            y0: start_doc.y,
                            x1: current_doc.x,
                            y1: current_doc.y,
                            arrow_start: false,
                            arrow_end: false,
                        },
                    };
                    let fill_rgba = if options.shape_kind == ShapeToolKind::Line {
                        None
                    } else {
                        options.shape_fill_enabled.then_some(state.fg_color)
                    };
                    let stroke = if options.shape_stroke_enabled
                        || options.shape_kind == ShapeToolKind::Line
                        || !options.shape_fill_enabled
                    {
                        Some(VectorStrokeStyle {
                            rgba: if options.shape_kind == ShapeToolKind::Line
                                || !options.shape_fill_enabled
                            {
                                state.fg_color
                            } else {
                                state.bg_color
                            },
                            width_px: options.shape_stroke_width.clamp(0.5, 100.0),
                            ..VectorStrokeStyle::default()
                        })
                    } else {
                        None
                    };
                    out.commands.push(EditorCommand::AddVectorItem {
                        layer_id: None,
                        item: VectorItem {
                            geometry,
                            fill_rgba,
                            stroke,
                            ..VectorItem::default()
                        },
                        force_new_layer: false,
                    });
                    out.feedback = Some(StatusFeedback {
                        message: format!("Created {}", options.shape_kind.label()),
                        is_error: false,
                    });
                }
            }
            DragState::FreeTransformDrag { .. } => {}
        }
    }

    fn paint_overlays(
        &self,
        painter: &Painter,
        transform: ViewportTransform,
        doc: &DocumentSummary,
        state: &EditorState,
        options: &ToolOptions,
        pointer_doc: Option<Pos2>,
    ) {
        if let Some(drag) = &self.drag {
            match drag {
                DragState::Brush { is_eraser, points } => {
                    if points.len() >= 2 {
                        let color = if *is_eraser {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 140)
                        } else {
                            Color32::from_rgba_unmultiplied(
                                state.fg_color[0],
                                state.fg_color[1],
                                state.fg_color[2],
                                (options.brush_opacity * 200.0) as u8,
                            )
                        };
                        let width = (options.brush_size_px * transform.effective_scale).max(1.5);
                        let screen_pts: Vec<Pos2> = points
                            .iter()
                            .map(|p| doc_to_screen(transform, Pos2::new(p[0], p[1])))
                            .collect();
                        painter.add(egui::Shape::line(screen_pts, Stroke::new(width, color)));
                    }
                }
                DragState::Marquee {
                    start_doc,
                    current_doc,
                } => {
                    let rect = doc_rect_to_screen(
                        transform,
                        compute_marquee_rect(*start_doc, *current_doc, false, false),
                    );
                    paint_dual_dashed_rect(painter, rect);
                }
                DragState::Lasso { points } => {
                    if points.len() >= 2 {
                        let screen_pts: Vec<Pos2> = points
                            .iter()
                            .map(|p| doc_to_screen(transform, Pos2::new(p[0], p[1])))
                            .collect();
                        painter.add(egui::Shape::line(
                            screen_pts.clone(),
                            Stroke::new(2.0, Color32::BLACK),
                        ));
                        painter.add(egui::Shape::line(
                            screen_pts,
                            Stroke::new(1.0, Color32::WHITE),
                        ));
                    }
                }
                DragState::Gradient { start_doc, end_doc } => {
                    let a = doc_to_screen(transform, *start_doc);
                    let b = doc_to_screen(transform, *end_doc);
                    painter.line_segment([a, b], Stroke::new(2.5, Color32::BLACK));
                    painter.line_segment([a, b], Stroke::new(1.2, Color32::WHITE));
                    paint_dual_circle(painter, a, 5.0);
                    paint_dual_circle(painter, b, 5.0);
                }
                DragState::CropDrag {
                    start_doc,
                    current_doc,
                } => {
                    let rect = compute_marquee_rect(*start_doc, *current_doc, false, false);
                    paint_crop_overlay(painter, transform, doc, rect);
                }
                DragState::ShapeDrag {
                    start_doc,
                    current_doc,
                } => {
                    if options.shape_kind == ShapeToolKind::Line {
                        let a = doc_to_screen(transform, *start_doc);
                        let b = doc_to_screen(transform, *current_doc);
                        painter.line_segment([a, b], Stroke::new(2.0, Color32::BLACK));
                        painter.line_segment([a, b], Stroke::new(1.2, Color32::WHITE));
                    } else {
                        let rect = doc_rect_to_screen(
                            transform,
                            compute_marquee_rect(*start_doc, *current_doc, false, false),
                        );
                        paint_dual_dashed_rect(painter, rect);
                    }
                }
                DragState::MoveLayer { .. }
                | DragState::Eyedropper { .. }
                | DragState::FreeTransformDrag { .. } => {}
            }
        } else if let Some(crop_rect) = self.pending_crop {
            paint_crop_overlay(painter, transform, doc, crop_rect);
        }

        // Pending Pen path preview + rubber-band segment to pointer
        if !self.pending_pen.is_empty() {
            let mut pts: Vec<Pos2> = self
                .pending_pen
                .iter()
                .map(|p| doc_to_screen(transform, Pos2::new(p[0], p[1])))
                .collect();
            if let Some(ptr) = pointer_doc {
                pts.push(doc_to_screen(transform, ptr));
            }
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(
                    pts.clone(),
                    Stroke::new(2.0, Color32::BLACK),
                ));
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new(1.2, Color32::from_rgb(70, 170, 255)),
                ));
            }
            for p in &self.pending_pen {
                let s = doc_to_screen(transform, Pos2::new(p[0], p[1]));
                let r = Rect::from_center_size(s, Vec2::splat(7.0));
                painter.rect_filled(r, 0, Color32::WHITE);
                painter.rect_stroke(
                    r,
                    0,
                    Stroke::new(1.2, Color32::from_rgb(40, 120, 220)),
                    StrokeKind::Outside,
                );
            }
        }

        // Pending Free Transform interactive wireframe + handles + rotation knob
        if let Some(tf) = &self.pending_transform {
            let corners: Vec<Pos2> = tf
                .corners_doc()
                .iter()
                .map(|&p| doc_to_screen(transform, p))
                .collect();
            let mut closed = corners.clone();
            closed.push(corners[0]);
            painter.add(egui::Shape::line(
                closed.clone(),
                Stroke::new(2.5, Color32::BLACK),
            ));
            painter.add(egui::Shape::line(
                closed,
                Stroke::new(1.4, Color32::from_rgb(70, 170, 255)),
            ));
            for &c in &corners {
                let h = Rect::from_center_size(c, Vec2::splat(8.0));
                painter.rect_filled(h, 0, Color32::WHITE);
                painter.rect_stroke(
                    h,
                    0,
                    Stroke::new(1.25, Color32::from_rgb(40, 120, 220)),
                    StrokeKind::Outside,
                );
            }
            let top_mid = Pos2::new(
                (corners[0].x + corners[1].x) * 0.5,
                (corners[0].y + corners[1].y) * 0.5,
            );
            let rot_knob = top_mid - Vec2::new(0.0, 22.0);
            painter.line_segment(
                [top_mid, rot_knob],
                Stroke::new(1.2, Color32::from_rgb(70, 170, 255)),
            );
            painter.circle_filled(rot_knob, 5.0, Color32::WHITE);
            painter.circle_stroke(
                rot_knob,
                5.0,
                Stroke::new(1.25, Color32::from_rgb(40, 120, 220)),
            );
        }
    }
}

fn active_layer(doc: &DocumentSummary) -> Option<&editor_protocol::LayerSummary> {
    doc.active_layer_id
        .and_then(|id| doc.layers.iter().find(|l| l.id == id))
}

fn build_brush_params(
    is_eraser: bool,
    fg_color: [u8; 4],
    options: &ToolOptions,
) -> BrushStrokeParams {
    BrushStrokeParams {
        kind: if is_eraser {
            BrushKind::Eraser
        } else {
            BrushKind::Brush
        },
        size_px: options.brush_size_px,
        hardness: options.brush_hardness,
        opacity: options.brush_opacity,
        flow: options.brush_flow,
        rgba: fg_color,
        blend_mode: options.brush_blend_mode,
        ..BrushStrokeParams::default()
    }
}

fn pick_color(
    store: &SharedDocumentStore,
    doc_id: DocumentId,
    pos_doc: Pos2,
    sample_all: bool,
    set_bg: bool,
    out: &mut ToolStepOutcome,
) {
    let cx = pos_doc.x.floor() as i32;
    let cy = pos_doc.y.floor() as i32;
    if let Some(rgba) = sample_document_color(store, doc_id, cx, cy, sample_all) {
        let opaque = [rgba[0], rgba[1], rgba[2], 255];
        out.commands.push(if set_bg {
            EditorCommand::SetBackgroundColor { rgba: opaque }
        } else {
            EditorCommand::SetForegroundColor { rgba: opaque }
        });
        out.feedback = Some(StatusFeedback {
            message: format!(
                "{} #{:02X}{:02X}{:02X} ({}, {}, {})",
                if set_bg { "BG" } else { "FG" },
                rgba[0],
                rgba[1],
                rgba[2],
                rgba[0],
                rgba[1],
                rgba[2]
            ),
            is_error: false,
        });
    }
}

pub fn screen_to_doc(transform: ViewportTransform, screen: Pos2) -> Pos2 {
    let scale = transform.effective_scale.max(1e-6);
    Pos2::new(
        (screen.x - transform.image_rect.left()) / scale,
        (screen.y - transform.image_rect.top()) / scale,
    )
}

pub fn doc_to_screen(transform: ViewportTransform, doc_pos: Pos2) -> Pos2 {
    Pos2::new(
        transform.image_rect.left() + doc_pos.x * transform.effective_scale,
        transform.image_rect.top() + doc_pos.y * transform.effective_scale,
    )
}

fn doc_rect_to_screen(transform: ViewportTransform, rect: [i32; 4]) -> Rect {
    let min = doc_to_screen(transform, Pos2::new(rect[0] as f32, rect[1] as f32));
    let max = doc_to_screen(transform, Pos2::new(rect[2] as f32, rect[3] as f32));
    Rect::from_two_pos(min, max)
}

fn compute_marquee_rect(start: Pos2, mut end: Pos2, square: bool, from_center: bool) -> [i32; 4] {
    if square {
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let side = dx.abs().max(dy.abs());
        end.x = start.x + side * if dx >= 0.0 { 1.0 } else { -1.0 };
        end.y = start.y + side * if dy >= 0.0 { 1.0 } else { -1.0 };
    }
    let (a, b) = if from_center {
        let delta = end - start;
        (start - delta, start + delta)
    } else {
        (start, end)
    };
    let x0 = a.x.min(b.x).floor() as i32;
    let y0 = a.y.min(b.y).floor() as i32;
    let x1 = a.x.max(b.x).ceil() as i32;
    let y1 = a.y.max(b.y).ceil() as i32;
    [x0, y0, x1, y1]
}

fn paint_dual_circle(painter: &Painter, center: Pos2, radius: f32) {
    painter.circle_stroke(center, radius, Stroke::new(2.0, Color32::BLACK));
    painter.circle_stroke(center, radius, Stroke::new(1.0, Color32::WHITE));
}

fn paint_dual_dashed_rect(painter: &Painter, rect: Rect) {
    if !rect.is_positive() {
        return;
    }
    painter.rect_stroke(
        rect,
        0,
        Stroke::new(2.0, Color32::BLACK),
        StrokeKind::Outside,
    );
    painter.rect_stroke(
        rect,
        0,
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Outside,
    );
}

fn paint_crop_overlay(
    painter: &Painter,
    transform: ViewportTransform,
    doc: &DocumentSummary,
    crop: [i32; 4],
) {
    let full = doc_rect_to_screen(transform, [0, 0, doc.width as i32, doc.height as i32]);
    let inner = doc_rect_to_screen(transform, crop).intersect(full);
    if !inner.is_positive() {
        return;
    }
    let scrim = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
    // 4 outer scrim bands around crop area
    painter.rect_filled(
        Rect::from_min_max(full.min, Pos2::new(full.right(), inner.top())),
        0,
        scrim,
    );
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(full.left(), inner.bottom()), full.max),
        0,
        scrim,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(full.left(), inner.top()),
            Pos2::new(inner.left(), inner.bottom()),
        ),
        0,
        scrim,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(inner.right(), inner.top()),
            Pos2::new(full.right(), inner.bottom()),
        ),
        0,
        scrim,
    );

    // Rule-of-thirds guides inside crop rect
    let third_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
    for frac in [1.0 / 3.0, 2.0 / 3.0] {
        let x = inner.left() + inner.width() * frac;
        let y = inner.top() + inner.height() * frac;
        painter.line_segment(
            [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
            third_stroke,
        );
        painter.line_segment(
            [Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)],
            third_stroke,
        );
    }

    // Crisp outer border + corner brackets
    paint_dual_dashed_rect(painter, inner);
    for corner in [
        inner.left_top(),
        inner.right_top(),
        inner.left_bottom(),
        inner.right_bottom(),
    ] {
        let handle = Rect::from_center_size(corner, Vec2::splat(7.0));
        painter.rect_filled(handle, 0, Color32::WHITE);
        painter.rect_stroke(
            handle,
            0,
            Stroke::new(1.0, Color32::BLACK),
            StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marquee_square_and_center_modifiers() {
        let sq = compute_marquee_rect(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0), true, false);
        assert_eq!(sq, [10, 10, 30, 30]);

        let centered =
            compute_marquee_rect(Pos2::new(50.0, 50.0), Pos2::new(60.0, 70.0), false, true);
        assert_eq!(centered, [40, 30, 60, 70]);
    }
}
