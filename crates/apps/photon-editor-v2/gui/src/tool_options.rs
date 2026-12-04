use editor_protocol::{BlendMode, GradientKind, SelectionMode, TextAlign};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeToolKind {
    #[default]
    Rectangle,
    RoundedRect,
    Ellipse,
    Polygon,
    Star,
    Line,
}

impl ShapeToolKind {
    pub const ALL: [Self; 6] = [
        Self::Rectangle,
        Self::RoundedRect,
        Self::Ellipse,
        Self::Polygon,
        Self::Star,
        Self::Line,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::RoundedRect => "Rounded Rect",
            Self::Ellipse => "Ellipse",
            Self::Polygon => "Polygon",
            Self::Star => "Star",
            Self::Line => "Line",
        }
    }
}

/// Persisted per-tool options (Patchy `docs/tool-options.md` pattern: survives restarts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolOptions {
    // Brush & Eraser
    pub brush_size_px: f32,
    pub brush_hardness: f32,
    pub brush_opacity: f32,
    pub brush_flow: f32,
    pub brush_blend_mode: BlendMode,
    // Selection tools (Marquee, Lasso, Magic Wand)
    pub selection_mode: SelectionMode,
    pub selection_feather_px: f32,
    pub selection_anti_alias: bool,
    pub wand_tolerance: u8,
    pub wand_contiguous: bool,
    pub wand_sample_all: bool,
    // Gradient
    pub gradient_kind: GradientKind,
    pub gradient_opacity: f32,
    pub gradient_reverse: bool,
    pub gradient_dither: bool,
    // Eyedropper
    pub eyedropper_sample_all: bool,
    // Shape
    pub shape_kind: ShapeToolKind,
    pub shape_corner_radius: f32,
    pub shape_sides: u32,
    pub shape_fill_enabled: bool,
    pub shape_stroke_enabled: bool,
    pub shape_stroke_width: f32,
    // Text
    pub text_content: String,
    pub text_font_size: f32,
    pub text_bold: bool,
    pub text_italic: bool,
    pub text_align: TextAlign,
    // Pen
    pub pen_closed: bool,
    pub pen_fill_enabled: bool,
    pub pen_stroke_width: f32,
}

impl Default for ToolOptions {
    fn default() -> Self {
        Self {
            brush_size_px: 24.0,
            brush_hardness: 0.8,
            brush_opacity: 1.0,
            brush_flow: 1.0,
            brush_blend_mode: BlendMode::Normal,
            selection_mode: SelectionMode::Replace,
            selection_feather_px: 0.0,
            selection_anti_alias: true,
            wand_tolerance: 32,
            wand_contiguous: true,
            wand_sample_all: false,
            gradient_kind: GradientKind::Linear,
            gradient_opacity: 1.0,
            gradient_reverse: false,
            gradient_dither: true,
            eyedropper_sample_all: true,
            shape_kind: ShapeToolKind::Rectangle,
            shape_corner_radius: 16.0,
            shape_sides: 5,
            shape_fill_enabled: true,
            shape_stroke_enabled: false,
            shape_stroke_width: 2.0,
            text_content: "Photon".to_owned(),
            text_font_size: 48.0,
            text_bold: false,
            text_italic: false,
            text_align: TextAlign::Left,
            pen_closed: false,
            pen_fill_enabled: false,
            pen_stroke_width: 2.0,
        }
    }
}

impl ToolOptions {
    pub fn step_brush_size(&mut self, larger: bool) {
        let step = if self.brush_size_px < 10.0 {
            1.0
        } else if self.brush_size_px < 50.0 {
            5.0
        } else if self.brush_size_px < 200.0 {
            10.0
        } else {
            25.0
        };
        let next = if larger {
            self.brush_size_px + step
        } else {
            self.brush_size_px - step
        };
        self.brush_size_px = next.clamp(1.0, 1000.0);
    }
}
