use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use comp_egui_kit::active_palette;
use egui::{
    Color32, ColorImage, Id, Painter, Pos2, Rect, Response, Sense, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2,
};

/// Theme-aware Patchy 32×32 SVG icon set embedded at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PatchyIcon {
    ToolMove,
    ToolMarquee,
    ToolLasso,
    ToolWand,
    ToolCrop,
    ToolBrush,
    ToolEraser,
    ToolGradient,
    ToolPen,
    ToolPathSelect,
    ToolRect,
    ToolText,
    ToolEyedropper,
    ToolPan,
    ToolZoom,
    SwapColors,
    SwapDimensions,
    DefaultColors,
    QuickMask,
    QuickMaskOn,
    NewLayer,
    NewGroup,
    Mask,
    Duplicate,
    Trash,
    Fit,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ChevronDown,
    ChevronRight,
    SelectionNew,
    SelectionAdd,
    SelectionSubtract,
    SelectionIntersect,
}

impl PatchyIcon {
    pub const fn svg_source(self) -> &'static str {
        match self {
            Self::ToolMove => include_str!("../assets/icons/tool-move.svg"),
            Self::ToolMarquee => include_str!("../assets/icons/tool-marquee.svg"),
            Self::ToolLasso => include_str!("../assets/icons/tool-lasso.svg"),
            Self::ToolWand => include_str!("../assets/icons/tool-wand.svg"),
            Self::ToolCrop => include_str!("../assets/icons/tool-crop.svg"),
            Self::ToolBrush => include_str!("../assets/icons/tool-brush.svg"),
            Self::ToolEraser => include_str!("../assets/icons/tool-eraser.svg"),
            Self::ToolGradient => include_str!("../assets/icons/tool-gradient.svg"),
            Self::ToolPen => include_str!("../assets/icons/tool-pen.svg"),
            Self::ToolPathSelect => include_str!("../assets/icons/tool-path-select.svg"),
            Self::ToolRect => include_str!("../assets/icons/tool-rect.svg"),
            Self::ToolText => include_str!("../assets/icons/tool-text.svg"),
            Self::ToolEyedropper => include_str!("../assets/icons/tool-eyedropper.svg"),
            Self::ToolPan => include_str!("../assets/icons/tool-pan.svg"),
            Self::ToolZoom => include_str!("../assets/icons/tool-zoom.svg"),
            Self::SwapColors => include_str!("../assets/icons/swap-colors.svg"),
            Self::SwapDimensions => include_str!("../assets/icons/swap-dimensions.svg"),
            Self::DefaultColors => include_str!("../assets/icons/default-colors.svg"),
            Self::QuickMask => include_str!("../assets/icons/quick-mask.svg"),
            Self::QuickMaskOn => include_str!("../assets/icons/quick-mask-on.svg"),
            Self::NewLayer => include_str!("../assets/icons/new.svg"),
            Self::NewGroup => include_str!("../assets/icons/dir.svg"),
            Self::Mask => include_str!("../assets/icons/mask.svg"),
            Self::Duplicate => include_str!("../assets/icons/dup.svg"),
            Self::Trash => include_str!("../assets/icons/trash.svg"),
            Self::Fit => include_str!("../assets/icons/fit.svg"),
            Self::ZoomIn => include_str!("../assets/icons/zoom-in.svg"),
            Self::ZoomOut => include_str!("../assets/icons/zoom-out.svg"),
            Self::ZoomReset => include_str!("../assets/icons/zoom-reset.svg"),
            Self::ChevronDown => include_str!("../assets/icons/chevron-down.svg"),
            Self::ChevronRight => include_str!("../assets/icons/chevron-right.svg"),
            Self::SelectionNew => include_str!("../assets/icons/selection-new.svg"),
            Self::SelectionAdd => include_str!("../assets/icons/selection-add.svg"),
            Self::SelectionSubtract => include_str!("../assets/icons/selection-subtract.svg"),
            Self::SelectionIntersect => include_str!("../assets/icons/selection-intersect.svg"),
        }
    }
}

type IconCacheKey = (PatchyIcon, u32, [u8; 3], [u8; 3]);
type IconAtlas = Arc<Mutex<HashMap<IconCacheKey, TextureHandle>>>;

fn atlas_id() -> Id {
    Id::unique("photon_v2_patchy_svg_atlas")
}

/// Paints a Patchy 32×32 SVG icon with theme-resolved ink (`#dce2eb`) and accent (`#74c0ff`).
pub fn paint_patchy_icon(painter: &Painter, rect: Rect, icon: PatchyIcon, enabled: bool) {
    let ctx = painter.ctx();
    let palette = active_palette(ctx);
    let ink = if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };
    let accent = if enabled {
        palette.accent
    } else {
        palette.text_muted
    };

    let side = rect.width().min(rect.height()).max(8.0);
    let dst = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let px = ((side * ctx.pixels_per_point()).round() as u32).clamp(16, 96);
    let ink_rgb = [ink.r(), ink.g(), ink.b()];
    let accent_rgb = [accent.r(), accent.g(), accent.b()];

    let atlas: IconAtlas = ctx.data_mut(|d| {
        if let Some(existing) = d.get_temp::<IconAtlas>(atlas_id()) {
            existing
        } else {
            let map = Arc::new(Mutex::new(HashMap::new()));
            d.insert_temp(atlas_id(), map.clone());
            map
        }
    });

    if let Ok(mut map) = atlas.lock() {
        let key = (icon, px, ink_rgb, accent_rgb);
        if let std::collections::hash_map::Entry::Vacant(entry) = map.entry(key) {
            let ink_hex = format!("#{:02x}{:02x}{:02x}", ink_rgb[0], ink_rgb[1], ink_rgb[2]);
            let accent_hex = format!(
                "#{:02x}{:02x}{:02x}",
                accent_rgb[0], accent_rgb[1], accent_rgb[2]
            );
            let themed_svg = icon
                .svg_source()
                .replace("#dce2eb", &ink_hex)
                .replace("#DCE2EB", &ink_hex)
                .replace("#74c0ff", &accent_hex)
                .replace("#74C0FF", &accent_hex);

            let opts = usvg::Options::default();
            if let Ok(tree) = usvg::Tree::from_str(&themed_svg, &opts)
                && let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(px, px)
            {
                let tree_sz = tree.size();
                let sx = (px as f32) / tree_sz.width().max(1.0);
                let sy = (px as f32) / tree_sz.height().max(1.0);
                resvg::render(
                    &tree,
                    resvg::tiny_skia::Transform::from_scale(sx, sy),
                    &mut pixmap.as_mut(),
                );
                let img =
                    ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data());
                let tex = ctx.load_texture(
                    format!(
                        "patchy-svg-{icon:?}-{px}-{:02x}{:02x}{:02x}",
                        ink_rgb[0], ink_rgb[1], ink_rgb[2]
                    ),
                    img,
                    TextureOptions::LINEAR,
                );
                entry.insert(tex);
            }
        }
        if let Some(tex) = map.get(&key) {
            painter.image(
                tex.id(),
                dst,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
}

/// Flat Patchy-style icon button (transparent at rest, outlined/filled on hover or selection).
pub fn patchy_icon_button(
    ui: &mut Ui,
    icon: PatchyIcon,
    selected: bool,
    enabled: bool,
    tooltip: &str,
    size: f32,
) -> Response {
    let palette = active_palette(ui.ctx());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    if selected {
        ui.painter().rect_filled(rect, 0, palette.bg_selected);
        ui.painter()
            .rect_stroke(rect, 0, (1.0, palette.accent), StrokeKind::Inside);
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 0, palette.bg_hover);
        ui.painter()
            .rect_stroke(rect, 0, (1.0, palette.border_strong), StrokeKind::Inside);
    }
    let inset = (size * 0.18).clamp(2.5, 5.0);
    paint_patchy_icon(ui.painter(), rect.shrink(inset), icon, enabled);
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}
