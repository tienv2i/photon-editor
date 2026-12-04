use comp_egui_kit::{ButtonVariant, active_palette, sharp_button};
use editor_protocol::{
    BlendMode, DocumentSummary, EditorState, EditorTool, GradientKind, SelectionMode, TextAlign,
};
use egui::{Button, ComboBox, DragValue, Frame, Margin, RichText, Sense, TextEdit, Ui, Vec2};

use crate::commands::CommandId;
use crate::icons::{PatchyIcon, paint_patchy_icon, patchy_icon_button};
use crate::tool_options::{ShapeToolKind, ToolOptions};
use crate::tool_rail::tool_icon;
use crate::tools::PendingFreeTransform;

#[derive(Default)]
pub struct OptionsBarOutcome {
    pub command: Option<CommandId>,
    pub options_changed: bool,
    pub apply_crop: bool,
    pub cancel_crop: bool,
    pub commit_pen: bool,
    pub cancel_pen: bool,
    pub apply_transform: bool,
    pub cancel_transform: bool,
}

/// Fixed 1-row Patchy-style Options Bar (34 pt) grouped by active tool:
/// `Modes/Presets | Size | Blend/Opacity/Feather | Tool-specific | Checkboxes | Actions`
#[allow(clippy::too_many_arguments)]
pub fn show_options_bar(
    ui: &mut Ui,
    state: &EditorState,
    doc: Option<&DocumentSummary>,
    options: &mut ToolOptions,
    pending_crop: Option<[i32; 4]>,
    pending_pen_len: usize,
    pending_transform: Option<&mut PendingFreeTransform>,
    space_panning: bool,
) -> OptionsBarOutcome {
    let palette = active_palette(ui.ctx());
    let mut out = OptionsBarOutcome::default();
    let frame = Frame::new()
        .fill(palette.bg_surface)
        .inner_margin(Margin::symmetric(8, 4));

    let resp = egui::Panel::top("options_bar")
        .exact_size(34.0)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let active_tool = if space_panning {
                    EditorTool::Hand
                } else {
                    state.active_tool
                };
                if let Some(tf) = pending_transform {
                    ui.strong("Free Transform");
                    ui.separator();
                    ui.label("X");
                    ui.add(DragValue::new(&mut tf.tx).suffix(" px").max_decimals(0).speed(1.0));
                    ui.label("Y");
                    ui.add(DragValue::new(&mut tf.ty).suffix(" px").max_decimals(0).speed(1.0));
                    ui.separator();
                    let mut sx_pct = tf.scale_x * 100.0;
                    let mut sy_pct = tf.scale_y * 100.0;
                    ui.label("W");
                    if ui.add(DragValue::new(&mut sx_pct).range(5.0..=1600.0).suffix("%").max_decimals(0)).changed() {
                        tf.scale_x = (sx_pct / 100.0).clamp(0.05, 16.0);
                    }
                    ui.label("H");
                    if ui.add(DragValue::new(&mut sy_pct).range(5.0..=1600.0).suffix("%").max_decimals(0)).changed() {
                        tf.scale_y = (sy_pct / 100.0).clamp(0.05, 16.0);
                    }
                    ui.separator();
                    ui.label("Angle");
                    ui.add(DragValue::new(&mut tf.angle_deg).range(-360.0..=360.0).suffix(" deg").max_decimals(1).speed(0.5));
                    ui.separator();
                    if sharp_button(ui, "Apply", ButtonVariant::Primary, false).clicked() {
                        out.apply_transform = true;
                    }
                    if sharp_button(ui, "Cancel", ButtonVariant::Secondary, false).clicked() {
                        out.cancel_transform = true;
                    }
                    return;
                }
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                paint_patchy_icon(ui.painter(), rect, tool_icon(active_tool), true);
                ui.strong(active_tool.short_name());
                ui.separator();

                match active_tool {
                    EditorTool::Hand | EditorTool::Zoom => {
                        if ui
                            .add_enabled(doc.is_some(), Button::new("Fit Screen"))
                            .clicked()
                        {
                            out.command = Some(CommandId::FitOnScreen);
                        }
                        if ui
                            .add_enabled(doc.is_some(), Button::new("100%"))
                            .clicked()
                        {
                            out.command = Some(CommandId::ActualPixels);
                        }
                        ui.separator();
                        if patchy_icon_button(
                            ui,
                            PatchyIcon::ZoomOut,
                            false,
                            doc.is_some(),
                            "Zoom Out (Ctrl+-)",
                            24.0,
                        )
                        .clicked()
                        {
                            out.command = Some(CommandId::ZoomOut);
                        }
                        if patchy_icon_button(
                            ui,
                            PatchyIcon::ZoomIn,
                            false,
                            doc.is_some(),
                            "Zoom In (Ctrl++)",
                            24.0,
                        )
                        .clicked()
                        {
                            out.command = Some(CommandId::ZoomIn);
                        }
                    }
                    EditorTool::Brush | EditorTool::Eraser => {
                        ui.label("Size");
                        if ui
                            .add(
                                DragValue::new(&mut options.brush_size_px)
                                    .range(1.0..=1000.0)
                                    .suffix(" px")
                                    .max_decimals(0)
                                    .speed(1.0),
                            )
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        ui.separator();

                        if active_tool == EditorTool::Brush {
                            ui.label("Mode");
                            ComboBox::from_id_salt("v2_opt_brush_blend")
                                .width(92.0)
                                .selected_text(options.brush_blend_mode.label())
                                .show_ui(ui, |ui| {
                                    for mode in BlendMode::ALL {
                                        if ui
                                            .selectable_value(
                                                &mut options.brush_blend_mode,
                                                mode,
                                                mode.label(),
                                            )
                                            .changed()
                                        {
                                            out.options_changed = true;
                                        }
                                    }
                                });
                        }

                        ui.label("Opacity");
                        let mut op = (options.brush_opacity * 100.0).round();
                        if ui
                            .add(
                                DragValue::new(&mut op)
                                    .range(1.0..=100.0)
                                    .suffix("%")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            options.brush_opacity = (op / 100.0).clamp(0.01, 1.0);
                            out.options_changed = true;
                        }
                        ui.separator();

                        ui.label("Hardness");
                        let mut hard = (options.brush_hardness * 100.0).round();
                        if ui
                            .add(
                                DragValue::new(&mut hard)
                                    .range(0.0..=100.0)
                                    .suffix("%")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            options.brush_hardness = (hard / 100.0).clamp(0.0, 1.0);
                            out.options_changed = true;
                        }

                        ui.label("Flow");
                        let mut flow = (options.brush_flow * 100.0).round();
                        if ui
                            .add(
                                DragValue::new(&mut flow)
                                    .range(1.0..=100.0)
                                    .suffix("%")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            options.brush_flow = (flow / 100.0).clamp(0.01, 1.0);
                            out.options_changed = true;
                        }
                    }
                    EditorTool::SelectRect
                    | EditorTool::SelectEllipse
                    | EditorTool::SelectLasso => {
                        out.options_changed |= selection_mode_controls(ui, &mut options.selection_mode);
                        ui.separator();
                        ui.label("Feather");
                        if ui
                            .add(
                                DragValue::new(&mut options.selection_feather_px)
                                    .range(0.0..=250.0)
                                    .suffix(" px")
                                    .max_decimals(1)
                                    .speed(0.5),
                            )
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        if ui
                            .checkbox(&mut options.selection_anti_alias, "Anti-alias")
                            .changed()
                        {
                            out.options_changed = true;
                        }
                    }
                    EditorTool::SelectMagicWand | EditorTool::PaintBucket => {
                        out.options_changed |= selection_mode_controls(ui, &mut options.selection_mode);
                        ui.separator();
                        ui.label("Tolerance");
                        if ui
                            .add(DragValue::new(&mut options.wand_tolerance).range(0..=255))
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut options.wand_contiguous, "Contiguous")
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        if ui
                            .checkbox(&mut options.wand_sample_all, "Sample All Layers")
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        if ui
                            .checkbox(&mut options.selection_anti_alias, "Anti-alias")
                            .changed()
                        {
                            out.options_changed = true;
                        }
                    }
                    EditorTool::Gradient => {
                        ui.label("Style");
                        ComboBox::from_id_salt("v2_opt_gradient_kind")
                            .width(88.0)
                            .selected_text(gradient_kind_label(options.gradient_kind))
                            .show_ui(ui, |ui| {
                                for kind in [
                                    GradientKind::Linear,
                                    GradientKind::Bilinear,
                                    GradientKind::Radial,
                                    GradientKind::Square,
                                    GradientKind::Conical,
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut options.gradient_kind,
                                            kind,
                                            gradient_kind_label(kind),
                                        )
                                        .changed()
                                    {
                                        out.options_changed = true;
                                    }
                                }
                            });
                        ui.separator();
                        ui.label("Opacity");
                        let mut op = (options.gradient_opacity * 100.0).round();
                        if ui
                            .add(
                                DragValue::new(&mut op)
                                    .range(1.0..=100.0)
                                    .suffix("%")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            options.gradient_opacity = (op / 100.0).clamp(0.01, 1.0);
                            out.options_changed = true;
                        }
                        ui.separator();
                        if ui.checkbox(&mut options.gradient_reverse, "Reverse").changed() {
                            out.options_changed = true;
                        }
                        if ui.checkbox(&mut options.gradient_dither, "Dither").changed() {
                            out.options_changed = true;
                        }
                    }
                    EditorTool::Eyedropper => {
                        if ui
                            .checkbox(&mut options.eyedropper_sample_all, "Sample All Layers")
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        ui.separator();
                        ui.label(
                            RichText::new("Click sets FG · Alt+Click sets BG")
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                    }
                    EditorTool::Crop => {
                        if let Some([x0, y0, x1, y1]) = pending_crop {
                            let w = (x1 - x0).max(0);
                            let h = (y1 - y0).max(0);
                            ui.label(format!("{w} × {h} px"));
                            ui.separator();
                            if sharp_button(ui, "Apply", ButtonVariant::Primary, true).clicked() {
                                out.apply_crop = true;
                            }
                            if sharp_button(ui, "Cancel", ButtonVariant::Secondary, true).clicked()
                            {
                                out.cancel_crop = true;
                            }
                        } else {
                            ui.label(
                                RichText::new("Drag on canvas to define crop area (Enter to apply, Esc to cancel)")
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            );
                        }
                    }
                    EditorTool::ObjectSelect | EditorTool::Move | EditorTool::PathSelect => {
                        if let Some(layer) = doc.and_then(|d| {
                            d.active_layer_id
                                .and_then(|id| d.layers.iter().find(|l| l.id == id))
                        }) {
                            ui.label(
                                RichText::new(format!(
                                    "{} · X: {}  Y: {} px",
                                    layer.name, layer.offset_x, layer.offset_y
                                ))
                                .size(11.5)
                                .color(palette.text_secondary),
                            );
                        } else {
                            ui.label(
                                RichText::new("Select a layer to move")
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            );
                        }
                        ui.separator();
                        if ui
                            .add_enabled(doc.is_some(), Button::new("Free Transform (Ctrl+T)"))
                            .clicked()
                        {
                            out.command = Some(CommandId::FreeTransform);
                        }
                    }
                    EditorTool::Shape => {
                        ui.label("Shape");
                        ComboBox::from_id_salt("v2_opt_shape_kind")
                            .width(108.0)
                            .selected_text(options.shape_kind.label())
                            .show_ui(ui, |ui| {
                                for kind in ShapeToolKind::ALL {
                                    if ui
                                        .selectable_value(&mut options.shape_kind, kind, kind.label())
                                        .changed()
                                    {
                                        out.options_changed = true;
                                    }
                                }
                            });
                        if options.shape_kind == ShapeToolKind::RoundedRect {
                            ui.label("Radius");
                            if ui
                                .add(
                                    DragValue::new(&mut options.shape_corner_radius)
                                        .range(0.0..=256.0)
                                        .suffix(" px")
                                        .max_decimals(0),
                                )
                                .changed()
                            {
                                out.options_changed = true;
                            }
                        } else if matches!(
                            options.shape_kind,
                            ShapeToolKind::Polygon | ShapeToolKind::Star
                        ) {
                            ui.label("Sides");
                            if ui
                                .add(DragValue::new(&mut options.shape_sides).range(3..=32))
                                .changed()
                            {
                                out.options_changed = true;
                            }
                        }
                        if options.shape_kind != ShapeToolKind::Line {
                            out.options_changed |=
                                ui.checkbox(&mut options.shape_fill_enabled, "Fill").changed();
                        }
                        out.options_changed |=
                            ui.checkbox(&mut options.shape_stroke_enabled, "Stroke").changed();
                        if (options.shape_stroke_enabled
                            || options.shape_kind == ShapeToolKind::Line
                            || !options.shape_fill_enabled)
                            && ui
                                .add(
                                    DragValue::new(&mut options.shape_stroke_width)
                                        .range(0.5..=100.0)
                                        .suffix(" px")
                                        .max_decimals(1)
                                        .speed(0.5),
                                )
                                .changed()
                        {
                            out.options_changed = true;
                        }
                    }
                    EditorTool::Text => {
                        ui.label("Text");
                        if ui
                            .add_sized(
                                [160.0, 22.0],
                                TextEdit::singleline(&mut options.text_content).hint_text("Enter text…"),
                            )
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        ui.label("Size");
                        if ui
                            .add(
                                DragValue::new(&mut options.text_font_size)
                                    .range(6.0..=512.0)
                                    .suffix(" px")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        if ui.selectable_label(options.text_bold, "B").clicked() {
                            options.text_bold = !options.text_bold;
                            out.options_changed = true;
                        }
                        if ui.selectable_label(options.text_italic, "I").clicked() {
                            options.text_italic = !options.text_italic;
                            out.options_changed = true;
                        }
                        let align_lbl = match options.text_align {
                            TextAlign::Left => "Left",
                            TextAlign::Center => "Center",
                            TextAlign::Right => "Right",
                        };
                        ComboBox::from_id_salt("v2_opt_text_align")
                            .width(72.0)
                            .selected_text(align_lbl)
                            .show_ui(ui, |ui| {
                                for (a, lbl) in [
                                    (TextAlign::Left, "Left"),
                                    (TextAlign::Center, "Center"),
                                    (TextAlign::Right, "Right"),
                                ] {
                                    if ui.selectable_value(&mut options.text_align, a, lbl).changed() {
                                        out.options_changed = true;
                                    }
                                }
                            });
                    }
                    EditorTool::Pen => {
                        out.options_changed |=
                            ui.checkbox(&mut options.pen_closed, "Closed").changed();
                        out.options_changed |=
                            ui.checkbox(&mut options.pen_fill_enabled, "Fill").changed();
                        ui.label("Stroke");
                        if ui
                            .add(
                                DragValue::new(&mut options.pen_stroke_width)
                                    .range(0.5..=100.0)
                                    .suffix(" px")
                                    .max_decimals(1)
                                    .speed(0.5),
                            )
                            .changed()
                        {
                            out.options_changed = true;
                        }
                        if pending_pen_len >= 2 {
                            ui.separator();
                            if sharp_button(ui, "Commit Path", ButtonVariant::Primary, false)
                                .clicked()
                            {
                                out.commit_pen = true;
                            }
                            if sharp_button(ui, "Cancel", ButtonVariant::Secondary, false).clicked()
                            {
                                out.cancel_pen = true;
                            }
                        } else {
                            ui.label(
                                RichText::new("Click to place anchors (Enter to commit, Esc to cancel)")
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            );
                        }
                    }
                    _ => {
                        ui.label(
                            RichText::new(active_tool.label())
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                    }
                }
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

fn selection_mode_controls(ui: &mut Ui, mode: &mut SelectionMode) -> bool {
    let mut changed = false;
    for (variant, icon, tip) in [
        (
            SelectionMode::Replace,
            PatchyIcon::SelectionNew,
            "New Selection",
        ),
        (
            SelectionMode::Add,
            PatchyIcon::SelectionAdd,
            "Add to Selection",
        ),
        (
            SelectionMode::Subtract,
            PatchyIcon::SelectionSubtract,
            "Subtract from Selection",
        ),
        (
            SelectionMode::Intersect,
            PatchyIcon::SelectionIntersect,
            "Intersect with Selection",
        ),
    ] {
        if patchy_icon_button(ui, icon, *mode == variant, true, tip, 24.0).clicked()
            && *mode != variant
        {
            *mode = variant;
            changed = true;
        }
    }
    changed
}

fn gradient_kind_label(kind: GradientKind) -> &'static str {
    match kind {
        GradientKind::Linear => "Linear",
        GradientKind::Bilinear => "Bilinear",
        GradientKind::Radial => "Radial",
        GradientKind::Square => "Square",
        GradientKind::Conical => "Conical",
        GradientKind::Spiral => "Spiral",
    }
}
