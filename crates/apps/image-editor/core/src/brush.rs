//! Photoshop/Krita-grade Single-Source Live Rasterization Brush & Eraser engine,
//! plus composite/layer Eyedropper color sampling.
//!
//! Architecture & invariants:
//! - Pure Rust, `0%` GUI dependency, deterministic across live GUI painting and headless replay.
//! - Precomputed 257-entry 1D falloff LUT (`[u8; 257]`) indexed by `r_sq_norm = (dx² + dy²) / r²`:
//!   **ZERO `sqrt()` or `powf()` calls** in the inner pixel loop.
//! - 3-way exact clipping (`dab_bbox ∩ canvas_bounds ∩ selection_bounds`): zero bleed outside
//!   canvas or active selection, zero tiles allocated when clipped away.
//! - Blotch-free Opacity/Flow: per-stroke sparse `TiledMask` (`stroke_alpha`) accumulates flow
//!   alpha in `[0..=255]`, and each touched pixel is recomputed from its immutable `before` tile
//!   snapshot (`before_rgba` / `before_mask`) — guaranteeing smooth strokes at any Opacity/Flow
//!   with zero color jump on release.
//! - `begin_live_stroke` + `append_live_stroke_points` + `commit_live_stroke` is **bit-for-bit
//!   identical** to `EditorCommand::ApplyBrushStroke`.

use std::collections::HashMap;
use std::sync::OnceLock;

use editor_protocol::{
    BlendMode, BrushCategory, BrushKind, BrushStrokeParams, BrushTextureKind, BrushTipShape,
    DocumentId, LayerEditTarget, LayerId,
};

use crate::blend::{blend_normal_straight_fast, composite_pixel_straight};
use crate::document::{EditorDocument, SharedDocumentStore};
use crate::history::{HistoryOp, HistoryRecord};
use crate::selection::{SelectionMask, SelectionReader};
use crate::tile::{
    CPU_TILE_SIZE, CPU_TILE_SIZE_I64, MaskTileEntry, TileCoord, TileEntry, TiledMask, TiledSurface,
    pixel_to_tile,
};

const INV_255: f32 = 1.0 / 255.0;
const TSU: usize = CPU_TILE_SIZE as usize;

/// Resolved target for an active or atomic brush stroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeTarget {
    QuickMask,
    LayerMask { layer_id: LayerId },
    LayerPixels { layer_id: LayerId },
}

/// Built-in brush preset descriptor (`Basic Brush` or `Art Brush`).
#[derive(Debug, Clone)]
pub struct BrushPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: BrushCategory,
    pub params: BrushStrokeParams,
}

fn build_builtin_brush_presets() -> Vec<BrushPreset> {
    let base = BrushStrokeParams::default();
    vec![
        // ── Basic Brushes (6) ────────────────────────────────────────────────
        BrushPreset {
            id: "basic_round_hard",
            name: "Hard Round",
            category: BrushCategory::Basic,
            params: BrushStrokeParams {
                size_px: 24.0,
                hardness: 0.95,
                opacity: 1.0,
                flow: 1.0,
                spacing: 0.12,
                tip_shape: BrushTipShape::Round,
                ..base
            },
        },
        BrushPreset {
            id: "basic_round_soft",
            name: "Soft Round",
            category: BrushCategory::Basic,
            params: BrushStrokeParams {
                size_px: 32.0,
                hardness: 0.15,
                opacity: 1.0,
                flow: 1.0,
                spacing: 0.12,
                tip_shape: BrushTipShape::Round,
                ..base
            },
        },
        BrushPreset {
            id: "basic_airbrush",
            name: "Airbrush",
            category: BrushCategory::Basic,
            params: BrushStrokeParams {
                size_px: 44.0,
                hardness: 0.0,
                opacity: 0.85,
                flow: 0.25,
                spacing: 0.08,
                tip_shape: BrushTipShape::Round,
                ..base
            },
        },
        BrushPreset {
            id: "basic_pixel",
            name: "Hard Pixel",
            category: BrushCategory::Basic,
            params: BrushStrokeParams {
                size_px: 4.0,
                hardness: 1.0,
                opacity: 1.0,
                flow: 1.0,
                spacing: 0.10,
                tip_shape: BrushTipShape::Square,
                ..base
            },
        },
        BrushPreset {
            id: "basic_flat_chisel",
            name: "Flat Chisel",
            category: BrushCategory::Basic,
            params: BrushStrokeParams {
                size_px: 26.0,
                hardness: 0.92,
                opacity: 1.0,
                flow: 1.0,
                spacing: 0.08,
                tip_shape: BrushTipShape::Flat,
                roundness: 0.30,
                angle_deg: 30.0,
                ..base
            },
        },
        BrushPreset {
            id: "basic_calligraphy",
            name: "Calligraphy Pen",
            category: BrushCategory::Basic,
            params: BrushStrokeParams {
                size_px: 20.0,
                hardness: 0.98,
                opacity: 1.0,
                flow: 1.0,
                spacing: 0.06,
                tip_shape: BrushTipShape::Flat,
                roundness: 0.20,
                angle_deg: 45.0,
                ..base
            },
        },
        // ── Art Brushes (8) ──────────────────────────────────────────────────
        BrushPreset {
            id: "art_pencil",
            name: "Graphite Pencil",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 9.0,
                hardness: 0.72,
                opacity: 0.9,
                flow: 0.85,
                spacing: 0.12,
                tip_shape: BrushTipShape::Chalk,
                roundness: 0.85,
                angle_jitter: 0.25,
                texture: BrushTextureKind::PaperGrain,
                texture_scale: 1.0,
                texture_strength: 0.55,
                ..base
            },
        },
        BrushPreset {
            id: "art_charcoal",
            name: "Charcoal Stick",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 28.0,
                hardness: 0.55,
                opacity: 0.95,
                flow: 0.78,
                spacing: 0.14,
                tip_shape: BrushTipShape::Chalk,
                roundness: 0.55,
                angle_deg: 35.0,
                size_jitter: 0.15,
                angle_jitter: 0.12,
                texture: BrushTextureKind::CharcoalNoise,
                texture_scale: 1.15,
                texture_strength: 0.75,
                ..base
            },
        },
        BrushPreset {
            id: "art_pastel_chalk",
            name: "Soft Chalk",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 36.0,
                hardness: 0.35,
                opacity: 0.9,
                flow: 0.68,
                spacing: 0.15,
                tip_shape: BrushTipShape::Chalk,
                roundness: 0.75,
                texture: BrushTextureKind::CanvasWeave,
                texture_scale: 1.0,
                texture_strength: 0.65,
                ..base
            },
        },
        BrushPreset {
            id: "art_oil_bristle",
            name: "Oil Bristle",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 32.0,
                hardness: 0.8,
                opacity: 0.95,
                flow: 0.85,
                spacing: 0.08,
                tip_shape: BrushTipShape::Bristle,
                roundness: 0.62,
                follow_direction: true,
                texture: BrushTextureKind::CanvasWeave,
                texture_scale: 0.9,
                texture_strength: 0.35,
                ..base
            },
        },
        BrushPreset {
            id: "art_dry_ink",
            name: "Dry Ink Brush",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 24.0,
                hardness: 0.88,
                opacity: 1.0,
                flow: 0.9,
                spacing: 0.09,
                tip_shape: BrushTipShape::Bristle,
                roundness: 0.45,
                follow_direction: true,
                size_jitter: 0.12,
                texture: BrushTextureKind::PaperGrain,
                texture_scale: 1.2,
                texture_strength: 0.55,
                ..base
            },
        },
        BrushPreset {
            id: "art_watercolor",
            name: "Watercolor Wash",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 48.0,
                hardness: 0.25,
                opacity: 0.65,
                flow: 0.45,
                spacing: 0.14,
                tip_shape: BrushTipShape::Watercolor,
                roundness: 0.88,
                angle_jitter: 0.5,
                texture: BrushTextureKind::WatercolorCloud,
                texture_scale: 1.4,
                texture_strength: 0.60,
                ..base
            },
        },
        BrushPreset {
            id: "art_splatter",
            name: "Ink Splatter",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 44.0,
                hardness: 0.92,
                opacity: 0.95,
                flow: 0.9,
                spacing: 0.42,
                tip_shape: BrushTipShape::Splatter,
                scatter: 0.60,
                scatter_count: 3,
                size_jitter: 0.55,
                angle_jitter: 1.0,
                opacity_jitter: 0.25,
                ..base
            },
        },
        BrushPreset {
            id: "art_stipple",
            name: "Stipple Grain",
            category: BrushCategory::Art,
            params: BrushStrokeParams {
                size_px: 30.0,
                hardness: 0.85,
                opacity: 0.9,
                flow: 0.75,
                spacing: 0.28,
                tip_shape: BrushTipShape::Stipple,
                scatter: 0.30,
                scatter_count: 2,
                angle_jitter: 1.0,
                opacity_jitter: 0.35,
                texture: BrushTextureKind::PaperGrain,
                texture_scale: 1.0,
                texture_strength: 0.40,
                ..base
            },
        },
    ]
}

static BUILTIN_BRUSH_PRESETS: OnceLock<Vec<BrushPreset>> = OnceLock::new();

/// Returns the 14 built-in brush presets (6 Basic + 8 Art).
pub fn builtin_brush_presets() -> &'static [BrushPreset] {
    BUILTIN_BRUSH_PRESETS.get_or_init(build_builtin_brush_presets)
}

/// Looks up a built-in brush preset by ID.
pub fn find_brush_preset(id: &str) -> Option<&'static BrushPreset> {
    builtin_brush_presets().iter().find(|p| p.id == id)
}

/// Active in-progress live stroke session held on [`EditorDocument`].
#[derive(Debug, Clone)]
pub struct ActiveStrokeSession {
    pub(crate) target: StrokeTarget,
    pub(crate) params: BrushStrokeParams,
    pub(crate) lut: [u8; 257],
    pub(crate) last_pos: [f32; 2],
    pub(crate) carry_dist: f32,
    pub(crate) dab_counter: u32,
    pub(crate) stroke_angle_rad: f32,
    pub(crate) recorded_points: Vec<[f32; 2]>,
    pub(crate) dirty_union: Option<[i32; 4]>,
    pub(crate) stroke_alpha: TiledMask,
    pub(crate) before_rgba: HashMap<TileCoord, Option<TileEntry>>,
    pub(crate) before_mask: HashMap<TileCoord, Option<MaskTileEntry>>,
    pub(crate) before_selection: Option<SelectionMask>,
    pub(crate) quick_mask_live: Option<TiledMask>,
}

fn sanitize_params(mut p: BrushStrokeParams) -> BrushStrokeParams {
    p.size_px = if p.size_px.is_finite() {
        p.size_px.clamp(1.0, 2000.0)
    } else {
        24.0
    };
    p.hardness = if p.hardness.is_finite() {
        p.hardness.clamp(0.0, 1.0)
    } else {
        0.8
    };
    p.opacity = if p.opacity.is_finite() {
        p.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    p.flow = if p.flow.is_finite() {
        p.flow.clamp(0.0, 1.0)
    } else {
        1.0
    };
    p.spacing = if p.spacing.is_finite() {
        p.spacing.clamp(0.01, 5.0)
    } else {
        0.15
    };
    p.roundness = if p.roundness.is_finite() {
        p.roundness.clamp(0.05, 1.0)
    } else {
        1.0
    };
    p.angle_deg = if p.angle_deg.is_finite() {
        p.angle_deg.clamp(-180.0, 180.0)
    } else {
        0.0
    };
    p.scatter = if p.scatter.is_finite() {
        p.scatter.clamp(0.0, 3.0)
    } else {
        0.0
    };
    p.scatter_count = p.scatter_count.clamp(1, 8);
    p.size_jitter = if p.size_jitter.is_finite() {
        p.size_jitter.clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.angle_jitter = if p.angle_jitter.is_finite() {
        p.angle_jitter.clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.opacity_jitter = if p.opacity_jitter.is_finite() {
        p.opacity_jitter.clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.texture_scale = if p.texture_scale.is_finite() {
        p.texture_scale.clamp(0.25, 4.0)
    } else {
        1.0
    };
    p.texture_strength = if p.texture_strength.is_finite() {
        p.texture_strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    p
}

#[inline]
fn is_simple_round_brush(p: &BrushStrokeParams) -> bool {
    p.tip_shape == BrushTipShape::Round
        && p.roundness >= 0.99
        && p.scatter <= 1e-4
        && p.scatter_count <= 1
        && p.size_jitter <= 1e-4
        && p.opacity_jitter <= 1e-4
        && (p.texture == BrushTextureKind::None || p.texture_strength <= 1e-4)
        && p.blend_mode == BlendMode::Normal
}

#[inline]
fn xorshift32(mut state: u32) -> u32 {
    if state == 0 {
        state = 0x6D2B_79F5;
    }
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    state
}

#[inline]
fn hash_u32(a: u32, b: u32, c: u32) -> u32 {
    let mut h =
        a.wrapping_mul(374_761_393) ^ b.wrapping_mul(668_265_263) ^ c.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn rand_01(state: &mut u32) -> f32 {
    *state = xorshift32(*state);
    (*state & 0x00FF_FFFF) as f32 / 16_777_216.0
}

#[derive(Debug, Clone, Copy)]
struct DabInstance {
    cx: f32,
    cy: f32,
    size_px: f32,
    cos_a: f32,
    sin_a: f32,
    inv_rx: f32,
    inv_ry: f32,
    opacity_scale: f32,
    dab_seed: u32,
}

#[inline]
fn eval_canvas_texture(kind: BrushTextureKind, px: i32, py: i32, scale: f32, strength: f32) -> f32 {
    if kind == BrushTextureKind::None || strength <= 1e-4 {
        return 1.0;
    }
    let sx = ((px as f32 / scale).floor() as i32).rem_euclid(64) as u32;
    let sy = ((py as f32 / scale).floor() as i32).rem_euclid(64) as u32;
    let raw = match kind {
        BrushTextureKind::None => 1.0,
        BrushTextureKind::PaperGrain => {
            let n1 = (hash_u32(sx, sy, 11) & 255) as f32 * INV_255;
            let n2 = (hash_u32(sx / 2, sy / 2, 37) & 255) as f32 * INV_255;
            n1 * 0.6 + n2 * 0.4
        }
        BrushTextureKind::CanvasWeave => {
            let cx = sx % 8;
            let cy = sy % 8;
            let over = ((sx / 8) + (sy / 8)).is_multiple_of(2);
            let weave = if over {
                1.0 - ((cy as f32 - 3.5).abs() / 3.5) * 0.65
            } else {
                0.85 - ((cx as f32 - 3.5).abs() / 3.5) * 0.65
            };
            let n = (hash_u32(sx, sy, 91) & 63) as f32 / 255.0;
            (weave + n - 0.12).clamp(0.0, 1.0)
        }
        BrushTextureKind::CharcoalNoise => {
            let n1 = (hash_u32(sx, sy, 53) & 255) as f32 * INV_255;
            let n2 = (hash_u32(sx / 3, sy / 3, 101) & 255) as f32 * INV_255;
            let v = n1 * 0.55 + n2 * 0.45;
            ((v - 0.25) * 1.6).clamp(0.0, 1.0)
        }
        BrushTextureKind::WatercolorCloud => {
            let gx = sx / 4;
            let gy = sy / 4;
            let n1 = (hash_u32(gx, gy, 73) & 255) as f32 * INV_255;
            let n2 = (hash_u32(gx / 2, gy / 2, 131) & 255) as f32 * INV_255;
            0.35 + (n1 * 0.5 + n2 * 0.5) * 0.65
        }
    };
    (1.0 - strength) + strength * raw
}

/// Evaluates procedural dab alpha in `[0..=255]` for any Basic or Art [`BrushTipShape`].
#[inline]
fn eval_procedural_dab_alpha(
    dx: f32,
    dy: f32,
    dab: &DabInstance,
    params: &BrushStrokeParams,
    lut: &[u8; 257],
) -> u8 {
    // Rotate into tip-local normalized space `[-1, 1] x [-1, 1]`
    let rx = dx * dab.cos_a + dy * dab.sin_a;
    let ry = -dx * dab.sin_a + dy * dab.cos_a;
    let ux = rx * dab.inv_rx;
    let uy = ry * dab.inv_ry;

    let alpha_f = match params.tip_shape {
        BrushTipShape::Round | BrushTipShape::Flat => {
            let d2 = ux * ux + uy * uy;
            if d2 >= 1.0 {
                return 0;
            }
            let idx = ((d2 * 256.0) as usize).min(256);
            f32::from(lut[idx]) * INV_255
        }
        BrushTipShape::Square => {
            let m = ux.abs().max(uy.abs());
            if m >= 1.0 {
                return 0;
            }
            let h = params.hardness.clamp(0.0, 1.0);
            if h >= 0.99 || m <= h {
                1.0
            } else {
                let u = (m - h) / (1.0 - h);
                0.5 * (1.0 + (std::f32::consts::PI * u).cos())
            }
        }
        BrushTipShape::Bristle => {
            let d2 = ux * ux + uy * uy;
            if d2 >= 1.0 {
                return 0;
            }
            let env = f32::from(lut[((d2 * 256.0) as usize).min(256)]) * INV_255;
            // Longitudinal bristle strands across `uy` (perpendicular to stroke direction `ux`)
            let strand_f = (uy + 1.0) * 9.5;
            let strand_i = strand_f.floor() as u32;
            let strand_frac = strand_f - strand_f.floor();
            let strand_h = (hash_u32(strand_i, params.seed, 19) & 255) as f32 * INV_255;
            let ridge = (std::f32::consts::PI * strand_frac).sin().powf(0.65);
            let bristle = if strand_h < 0.16 {
                0.08
            } else {
                (ridge * (0.55 + 0.45 * strand_h)).clamp(0.0, 1.0)
            };
            env * bristle
        }
        BrushTipShape::Chalk => {
            let d2 = ux * ux + uy * uy;
            if d2 >= 1.0 {
                return 0;
            }
            let env = f32::from(lut[((d2 * 256.0) as usize).min(256)]) * INV_255;
            let gx = ((ux + 1.0) * 14.0) as u32;
            let gy = ((uy + 1.0) * 14.0) as u32;
            let grain = (hash_u32(gx, gy, dab.dab_seed) & 255) as f32 * INV_255;
            let tooth = ((grain - 0.18) * 1.35).clamp(0.0, 1.0);
            env * tooth
        }
        BrushTipShape::Watercolor => {
            let d2 = ux * ux + uy * uy;
            if d2 >= 1.0 {
                return 0;
            }
            let d = d2.sqrt();
            let base = f32::from(lut[((d2 * 256.0) as usize).min(256)]) * INV_255;
            // Subtle edge pigment pooling near outer rim
            let rim = (-((d - 0.80) / 0.14).powi(2)).exp() * 0.35;
            (base * (0.78 + rim)).clamp(0.0, 1.0)
        }
        BrushTipShape::Splatter => {
            let d2 = ux * ux + uy * uy;
            if d2 >= 1.0 {
                return 0;
            }
            // 9 deterministic sub-droplets per dab
            let mut max_a = 0.0_f32;
            let mut st = dab.dab_seed ^ 0xA5A5_1357;
            for i in 0..9u32 {
                let ang = rand_01(&mut st) * std::f32::consts::TAU;
                let dist = if i == 0 {
                    rand_01(&mut st) * 0.22
                } else {
                    0.18 + rand_01(&mut st) * 0.68
                };
                let rad = if i < 2 {
                    0.22 + rand_01(&mut st) * 0.16
                } else {
                    0.07 + rand_01(&mut st) * 0.14
                };
                let ddx = ux - ang.cos() * dist;
                let ddy = uy - ang.sin() * dist;
                let dd = (ddx * ddx + ddy * ddy).sqrt();
                if dd < rad {
                    let a = ((rad - dd) / (rad * 0.25).max(0.02)).clamp(0.0, 1.0);
                    max_a = max_a.max(a);
                }
            }
            max_a
        }
        BrushTipShape::Stipple => {
            let d2 = ux * ux + uy * uy;
            if d2 >= 1.0 {
                return 0;
            }
            let env = f32::from(lut[((d2 * 256.0) as usize).min(256)]) * INV_255;
            let gx = ((ux + 1.0) * 20.0) as u32;
            let gy = ((uy + 1.0) * 20.0) as u32;
            let r = (hash_u32(gx, gy, dab.dab_seed) & 255) as f32 * INV_255;
            if r < env * 0.72 { 1.0 } else { 0.0 }
        }
    };

    (alpha_f * dab.opacity_scale * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

/// Precomputes a 257-entry 1D falloff LUT indexed by `round((dx² + dy²) / r² * 256)`.
pub fn build_falloff_lut(size_px: f32, hardness: f32) -> [u8; 257] {
    let r = (size_px * 0.5).max(0.5);
    let h = hardness.clamp(0.0, 1.0);
    let mut lut = [0u8; 257];
    for (i, slot) in lut.iter_mut().enumerate() {
        let d = (i as f32 / 256.0).sqrt();
        let alpha = if h >= 0.999 {
            if r <= 1.0 {
                if d < 1.0 { 1.0 } else { 0.0 }
            } else {
                ((1.0 - d) * r).clamp(0.0, 1.0)
            }
        } else if d <= h {
            1.0
        } else if d >= 1.0 {
            0.0
        } else {
            let u = (d - h) / (1.0 - h);
            0.5 * (1.0 + (std::f32::consts::PI * u).cos())
        };
        *slot = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    lut[256] = 0;
    lut
}

#[inline]
fn rgba_to_luma(rgba: [u8; 4]) -> u8 {
    (0.2126 * f32::from(rgba[0]) + 0.7152 * f32::from(rgba[1]) + 0.0722 * f32::from(rgba[2]))
        .round()
        .clamp(0.0, 255.0) as u8
}

#[inline]
fn rect_isect(a: [i32; 4], b: [i32; 4]) -> Option<[i32; 4]> {
    let r = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

#[inline]
fn union_rect(a: Option<[i32; 4]>, b: [i32; 4]) -> Option<[i32; 4]> {
    Some(match a {
        Some(a) => [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ],
        None => b,
    })
}

fn resolve_stroke_target(
    doc: &EditorDocument,
    quick_mask_mode: bool,
) -> Result<StrokeTarget, (&'static str, String)> {
    if quick_mask_mode {
        return Ok(StrokeTarget::QuickMask);
    }
    let layer_id = doc
        .active_layer_id
        .ok_or(("no_active_layer", "no active layer selected".to_owned()))?;
    let layer = doc
        .layers
        .iter()
        .find(|l| l.meta.id == layer_id)
        .ok_or(("layer_not_found", "active layer not found".to_owned()))?;
    if layer.meta.locked {
        return Err((
            "layer_locked",
            format!("layer '{}' is locked", layer.meta.name),
        ));
    }
    if !layer.meta.visible {
        return Err((
            "layer_hidden",
            format!("layer '{}' is hidden", layer.meta.name),
        ));
    }
    if doc.active_edit_target == LayerEditTarget::Mask && layer.mask.is_some() {
        return Ok(StrokeTarget::LayerMask { layer_id });
    }
    if layer.raster_surface().is_none() {
        return Err((
            "unsupported_layer_kind",
            format!("layer '{}' is not a raster layer", layer.meta.name),
        ));
    }
    Ok(StrokeTarget::LayerPixels { layer_id })
}

/// Computes `dab_bbox ∩ canvas_bounds ∩ selection_bounds`.
fn compute_effective_dab_bbox(
    cx: f32,
    cy: f32,
    size_px: f32,
    canvas_w: u32,
    canvas_h: u32,
    selection: Option<&SelectionMask>,
    target: StrokeTarget,
) -> Option<[i32; 4]> {
    if canvas_w == 0 || canvas_h == 0 {
        return None;
    }
    let dab_bbox = if size_px <= 1.25 {
        let px = cx.floor() as i32;
        let py = cy.floor() as i32;
        [px, py, px.saturating_add(1), py.saturating_add(1)]
    } else {
        let r = (size_px * 0.5).max(0.75);
        [
            (cx - r).floor() as i32,
            (cy - r).floor() as i32,
            (cx + r).ceil() as i32 + 1,
            (cy + r).ceil() as i32 + 1,
        ]
    };
    let canvas_bbox = [
        0,
        0,
        canvas_w.min(i32::MAX as u32) as i32,
        canvas_h.min(i32::MAX as u32) as i32,
    ];
    let mut eff = rect_isect(dab_bbox, canvas_bbox)?;
    if target != StrokeTarget::QuickMask
        && let Some(sel) = selection
    {
        let sb = sel.bounds_px()?;
        eff = rect_isect(eff, sb)?;
    }
    Some(eff)
}

#[inline]
fn accumulate_stroke_alpha(
    stroke_alpha: &mut TiledMask,
    px: i32,
    py: i32,
    dab_a: u8,
    flow: f32,
) -> Option<u8> {
    let old_u8 = stroke_alpha.get_alpha(i64::from(px), i64::from(py));
    if old_u8 == 255 {
        return None;
    }
    let old_f = f32::from(old_u8) * INV_255;
    let dab_f = f32::from(dab_a) * INV_255 * flow;
    let new_f = (old_f + (1.0 - old_f) * dab_f).clamp(0.0, 1.0);
    let new_u8 = (new_f * 255.0).round().clamp(0.0, 255.0) as u8;
    if new_u8 == old_u8 {
        return None;
    }
    let (c, lx, ly) = pixel_to_tile(i64::from(px), i64::from(py));
    let buf = stroke_alpha.get_or_create_tile_mut(c);
    buf[ly * TSU + lx] = new_u8;
    Some(new_u8)
}

/// Stamps one dab onto `LayerPixels` with 3-way exact clipping and blotch-free Opacity/Flow.
#[allow(clippy::too_many_arguments)]
fn stamp_dab_pixels(
    surface: &mut TiledSurface,
    offset_x: i32,
    offset_y: i32,
    alpha_lock: bool,
    selection: Option<&SelectionMask>,
    session: &mut ActiveStrokeSession,
    dab: &DabInstance,
    eff: [i32; 4],
) -> bool {
    let params = session.params;
    if params.opacity <= 1e-5 || params.flow <= 1e-5 {
        return false;
    }
    if params.kind == BrushKind::Eraser && alpha_lock {
        return false;
    }
    if params.kind == BrushKind::Brush && params.rgba[3] == 0 {
        return false;
    }

    let simple_round = is_simple_round_brush(&params);
    let single_pixel = dab.size_px <= 1.25;
    let r = (dab.size_px * 0.5).max(0.75);
    let r_sq = r * r;
    let inv_r_sq_256 = 256.0 / r_sq;
    let src_alpha_scale = f32::from(params.rgba[3]) * INV_255;
    let has_texture = params.texture != BrushTextureKind::None && params.texture_strength > 1e-4;

    let lx0 = i64::from(eff[0]) - i64::from(offset_x);
    let ly0 = i64::from(eff[1]) - i64::from(offset_y);
    let lx1 = i64::from(eff[2]) - i64::from(offset_x);
    let ly1 = i64::from(eff[3]) - i64::from(offset_y);

    let tx0 = lx0.div_euclid(CPU_TILE_SIZE_I64) as i32;
    let ty0 = ly0.div_euclid(CPU_TILE_SIZE_I64) as i32;
    let tx1 = (lx1 - 1).div_euclid(CPU_TILE_SIZE_I64) as i32;
    let ty1 = (ly1 - 1).div_euclid(CPU_TILE_SIZE_I64) as i32;

    let mut sel_reader = selection.map(SelectionReader::new);
    let mut any_written = false;

    for ty in ty0..=ty1 {
        let tile_ly0 = i64::from(ty) * CPU_TILE_SIZE_I64;
        let row_ly0 = ly0.max(tile_ly0);
        let row_ly1 = ly1.min(tile_ly0 + CPU_TILE_SIZE_I64);
        for tx in tx0..=tx1 {
            let coord = TileCoord::new(tx, ty);
            let before_tile: Option<TileEntry> = match session.before_rgba.get(&coord) {
                Some(entry) => entry.clone(),
                None => surface.get_tile(coord).cloned(),
            };
            // Fast O(1) tile skip when empty tile cannot be modified
            if before_tile.is_none() && (params.kind == BrushKind::Eraser || alpha_lock) {
                continue;
            }
            let before_slice: Option<&[u8]> = before_tile.as_ref().map(|e| e.data.as_slice());

            let tile_lx0 = i64::from(tx) * CPU_TILE_SIZE_I64;
            let col_lx0 = lx0.max(tile_lx0);
            let col_lx1 = lx1.min(tile_lx0 + CPU_TILE_SIZE_I64);

            let mut tile_dirty = false;
            let mut dst_buf: Option<&mut Vec<u8>> = None;

            for ly in row_ly0..row_ly1 {
                let py = (ly + i64::from(offset_y)) as i32;
                let dy = (py as f32 + 0.5) - dab.cy;
                let dy_sq = dy * dy;
                if simple_round && !single_pixel && dy_sq >= r_sq {
                    continue;
                }
                let local_y = (ly - tile_ly0) as usize;
                let row_off = local_y * TSU * 4;

                for lx in col_lx0..col_lx1 {
                    let px = (lx + i64::from(offset_x)) as i32;
                    let mut dab_a = if single_pixel {
                        (255.0 * dab.opacity_scale).round().clamp(0.0, 255.0) as u8
                    } else if simple_round {
                        let dx = (px as f32 + 0.5) - dab.cx;
                        let dist_sq = dx * dx + dy_sq;
                        if dist_sq >= r_sq {
                            continue;
                        }
                        let idx = ((dist_sq * inv_r_sq_256) as usize).min(256);
                        session.lut[idx]
                    } else {
                        let dx = (px as f32 + 0.5) - dab.cx;
                        eval_procedural_dab_alpha(dx, dy, dab, &params, &session.lut)
                    };
                    if dab_a == 0 {
                        continue;
                    }
                    if has_texture {
                        let tex = eval_canvas_texture(
                            params.texture,
                            px,
                            py,
                            params.texture_scale,
                            params.texture_strength,
                        );
                        dab_a = (f32::from(dab_a) * tex).round().clamp(0.0, 255.0) as u8;
                        if dab_a == 0 {
                            continue;
                        }
                    }

                    let sel_a = match sel_reader.as_mut() {
                        Some(sr) => {
                            let v = sr.get(px, py);
                            if v == 0 {
                                continue;
                            }
                            v
                        }
                        None => 255,
                    };

                    let local_x = (lx - tile_lx0) as usize;
                    let off = row_off + local_x * 4;

                    let before_px = match before_slice {
                        Some(d) => [d[off], d[off + 1], d[off + 2], d[off + 3]],
                        None => [0, 0, 0, 0],
                    };

                    if (params.kind == BrushKind::Eraser || alpha_lock) && before_px[3] == 0 {
                        continue;
                    }

                    let Some(new_acc) = accumulate_stroke_alpha(
                        &mut session.stroke_alpha,
                        px,
                        py,
                        dab_a,
                        params.flow,
                    ) else {
                        continue;
                    };

                    let eff_op = (f32::from(new_acc) * INV_255)
                        * params.opacity
                        * (f32::from(sel_a) * INV_255);
                    if eff_op <= 1e-5 {
                        continue;
                    }

                    let out = match params.kind {
                        BrushKind::Brush => {
                            let sa = eff_op * src_alpha_scale;
                            if sa <= 1e-5 {
                                continue;
                            }
                            if alpha_lock {
                                let inv = 1.0 - sa;
                                [
                                    (f32::from(params.rgba[0]) * sa + f32::from(before_px[0]) * inv)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8,
                                    (f32::from(params.rgba[1]) * sa + f32::from(before_px[1]) * inv)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8,
                                    (f32::from(params.rgba[2]) * sa + f32::from(before_px[2]) * inv)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8,
                                    before_px[3],
                                ]
                            } else if params.blend_mode != BlendMode::Normal {
                                composite_pixel_straight(
                                    before_px,
                                    params.rgba,
                                    eff_op,
                                    255,
                                    255,
                                    params.blend_mode,
                                )
                            } else if before_px[3] == 0 {
                                [
                                    params.rgba[0],
                                    params.rgba[1],
                                    params.rgba[2],
                                    (sa * 255.0).round().clamp(0.0, 255.0) as u8,
                                ]
                            } else {
                                let mut px_out = before_px;
                                blend_normal_straight_fast(&mut px_out, params.rgba, sa);
                                px_out
                            }
                        }
                        BrushKind::Eraser => {
                            let out_a = (f32::from(before_px[3]) * (1.0 - eff_op))
                                .round()
                                .clamp(0.0, 255.0) as u8;
                            if out_a == 0 {
                                [0, 0, 0, 0]
                            } else {
                                [before_px[0], before_px[1], before_px[2], out_a]
                            }
                        }
                    };

                    // Snapshot tile before first write
                    let buf = match dst_buf.as_mut() {
                        Some(b) => b,
                        None => {
                            session
                                .before_rgba
                                .entry(coord)
                                .or_insert_with(|| before_tile.clone());
                            dst_buf = Some(surface.get_or_create_tile_mut(coord));
                            dst_buf.as_mut().unwrap()
                        }
                    };
                    buf[off..off + 4].copy_from_slice(&out);
                    tile_dirty = true;
                }
            }
            if tile_dirty {
                any_written = true;
            }
        }
    }

    if any_written {
        let expand = if params.kind == BrushKind::Brush {
            Some([
                eff[0].saturating_sub(offset_x),
                eff[1].saturating_sub(offset_y),
                eff[2].saturating_sub(offset_x),
                eff[3].saturating_sub(offset_y),
            ])
        } else {
            None
        };
        surface.expand_bounds_and_bump(expand);
    }
    any_written
}

/// Stamps one dab onto a `TiledMask` (`LayerMask` or `QuickMask`).
#[allow(clippy::too_many_arguments)]
fn stamp_dab_mask(
    mask: &mut TiledMask,
    offset_x: i32,
    offset_y: i32,
    selection: Option<&SelectionMask>,
    session: &mut ActiveStrokeSession,
    dab: &DabInstance,
    eff: [i32; 4],
) -> bool {
    let params = session.params;
    if params.opacity <= 1e-5 || params.flow <= 1e-5 {
        return false;
    }
    if params.kind == BrushKind::Brush && params.rgba[3] == 0 {
        return false;
    }

    let target_val: u8 = match params.kind {
        BrushKind::Brush => rgba_to_luma(params.rgba),
        BrushKind::Eraser => 0,
    };
    let src_alpha_scale = match params.kind {
        BrushKind::Brush => f32::from(params.rgba[3]) * INV_255,
        BrushKind::Eraser => 1.0,
    };
    let default_v = mask.default_value();

    let simple_round = is_simple_round_brush(&params);
    let single_pixel = dab.size_px <= 1.25;
    let r = (dab.size_px * 0.5).max(0.75);
    let r_sq = r * r;
    let inv_r_sq_256 = 256.0 / r_sq;
    let has_texture = params.texture != BrushTextureKind::None && params.texture_strength > 1e-4;

    let lx0 = i64::from(eff[0]) - i64::from(offset_x);
    let ly0 = i64::from(eff[1]) - i64::from(offset_y);
    let lx1 = i64::from(eff[2]) - i64::from(offset_x);
    let ly1 = i64::from(eff[3]) - i64::from(offset_y);

    let tx0 = lx0.div_euclid(CPU_TILE_SIZE_I64) as i32;
    let ty0 = ly0.div_euclid(CPU_TILE_SIZE_I64) as i32;
    let tx1 = (lx1 - 1).div_euclid(CPU_TILE_SIZE_I64) as i32;
    let ty1 = (ly1 - 1).div_euclid(CPU_TILE_SIZE_I64) as i32;

    let mut sel_reader = selection.map(SelectionReader::new);
    let mut any_written = false;

    for ty in ty0..=ty1 {
        let tile_ly0 = i64::from(ty) * CPU_TILE_SIZE_I64;
        let row_ly0 = ly0.max(tile_ly0);
        let row_ly1 = ly1.min(tile_ly0 + CPU_TILE_SIZE_I64);
        for tx in tx0..=tx1 {
            let coord = TileCoord::new(tx, ty);
            let before_tile: Option<MaskTileEntry> = match session.before_mask.get(&coord) {
                Some(entry) => entry.clone(),
                None => mask.get_tile(coord).cloned(),
            };
            // Skip unallocated tile if target_val == default_value
            if before_tile.is_none() && target_val == default_v {
                continue;
            }
            let before_slice: Option<&[u8]> = before_tile.as_ref().map(|e| e.data.as_slice());

            let tile_lx0 = i64::from(tx) * CPU_TILE_SIZE_I64;
            let col_lx0 = lx0.max(tile_lx0);
            let col_lx1 = lx1.min(tile_lx0 + CPU_TILE_SIZE_I64);

            let mut tile_dirty = false;
            let mut dst_buf: Option<&mut Vec<u8>> = None;

            for ly in row_ly0..row_ly1 {
                let py = (ly + i64::from(offset_y)) as i32;
                let dy = (py as f32 + 0.5) - dab.cy;
                let dy_sq = dy * dy;
                if simple_round && !single_pixel && dy_sq >= r_sq {
                    continue;
                }
                let local_y = (ly - tile_ly0) as usize;
                let row_off = local_y * TSU;

                for lx in col_lx0..col_lx1 {
                    let px = (lx + i64::from(offset_x)) as i32;
                    let mut dab_a = if single_pixel {
                        (255.0 * dab.opacity_scale).round().clamp(0.0, 255.0) as u8
                    } else if simple_round {
                        let dx = (px as f32 + 0.5) - dab.cx;
                        let dist_sq = dx * dx + dy_sq;
                        if dist_sq >= r_sq {
                            continue;
                        }
                        let idx = ((dist_sq * inv_r_sq_256) as usize).min(256);
                        session.lut[idx]
                    } else {
                        let dx = (px as f32 + 0.5) - dab.cx;
                        eval_procedural_dab_alpha(dx, dy, dab, &params, &session.lut)
                    };
                    if dab_a == 0 {
                        continue;
                    }
                    if has_texture {
                        let tex = eval_canvas_texture(
                            params.texture,
                            px,
                            py,
                            params.texture_scale,
                            params.texture_strength,
                        );
                        dab_a = (f32::from(dab_a) * tex).round().clamp(0.0, 255.0) as u8;
                        if dab_a == 0 {
                            continue;
                        }
                    }

                    let sel_a = match sel_reader.as_mut() {
                        Some(sr) => {
                            let v = sr.get(px, py);
                            if v == 0 {
                                continue;
                            }
                            v
                        }
                        None => 255,
                    };

                    let local_x = (lx - tile_lx0) as usize;
                    let off = row_off + local_x;

                    let before_v = match before_slice {
                        Some(d) => d[off],
                        None => default_v,
                    };

                    if before_v == target_val {
                        continue;
                    }

                    let Some(new_acc) = accumulate_stroke_alpha(
                        &mut session.stroke_alpha,
                        px,
                        py,
                        dab_a,
                        params.flow,
                    ) else {
                        continue;
                    };

                    let eff_op = (f32::from(new_acc) * INV_255)
                        * params.opacity
                        * src_alpha_scale
                        * (f32::from(sel_a) * INV_255);
                    if eff_op <= 1e-5 {
                        continue;
                    }

                    let out_v = (f32::from(before_v) * (1.0 - eff_op)
                        + f32::from(target_val) * eff_op)
                        .round()
                        .clamp(0.0, 255.0) as u8;

                    let buf = match dst_buf.as_mut() {
                        Some(b) => b,
                        None => {
                            session
                                .before_mask
                                .entry(coord)
                                .or_insert_with(|| before_tile.clone());
                            dst_buf = Some(mask.get_or_create_tile_mut(coord));
                            dst_buf.as_mut().unwrap()
                        }
                    };
                    buf[off] = out_v;
                    tile_dirty = true;
                }
            }
            if tile_dirty {
                any_written = true;
            }
        }
    }

    if any_written {
        mask.bump_content_revision();
    }
    any_written
}

impl EditorDocument {
    fn stamp_single_dab(
        &mut self,
        session: &mut ActiveStrokeSession,
        dab: &DabInstance,
    ) -> Option<[i32; 4]> {
        // For Square tips, rotated corner radius is sqrt(2) * r
        let bbox_size = if session.params.tip_shape == BrushTipShape::Square {
            dab.size_px * std::f32::consts::SQRT_2
        } else {
            dab.size_px
        };
        let eff = compute_effective_dab_bbox(
            dab.cx,
            dab.cy,
            bbox_size,
            self.canvas_width,
            self.canvas_height,
            self.selection.as_ref(),
            session.target,
        )?;
        let written = match session.target {
            StrokeTarget::LayerPixels { layer_id } => {
                let pos = self.layers.iter().position(|l| l.meta.id == layer_id)?;
                let ox = self.layers[pos].meta.offset_x;
                let oy = self.layers[pos].meta.offset_y;
                let alpha_lock = self.layers[pos].meta.alpha_lock;
                let sel = self.selection.as_ref();
                let surf = self.layers[pos].raster_surface_mut()?;
                stamp_dab_pixels(surf, ox, oy, alpha_lock, sel, session, dab, eff)
            }
            StrokeTarget::LayerMask { layer_id } => {
                let pos = self.layers.iter().position(|l| l.meta.id == layer_id)?;
                let mox = self.layers[pos].meta.mask_offset_x;
                let moy = self.layers[pos].meta.mask_offset_y;
                let sel = self.selection.as_ref();
                let mask = self.layers[pos].mask.as_mut()?;
                stamp_dab_mask(mask, mox, moy, sel, session, dab, eff)
            }
            StrokeTarget::QuickMask => {
                let mut live = session.quick_mask_live.take()?;
                let written = stamp_dab_mask(&mut live, 0, 0, None, session, dab, eff);
                session.quick_mask_live = Some(live);
                written
            }
        };
        if written {
            session.dirty_union = union_rect(session.dirty_union, eff);
            Some(eff)
        } else {
            None
        }
    }

    fn stamp_dab_into_session(
        &mut self,
        session: &mut ActiveStrokeSession,
        cx: f32,
        cy: f32,
    ) -> Option<[i32; 4]> {
        let p = session.params;
        let count = p.scatter_count.max(1);
        let base_angle = p.angle_deg.to_radians()
            + if p.follow_direction {
                session.stroke_angle_rad
            } else {
                0.0
            };
        let mut union_bbox: Option<[i32; 4]> = None;

        for _ in 0..count {
            let idx = session.dab_counter;
            session.dab_counter = session.dab_counter.wrapping_add(1);
            let mut rng = p.seed ^ idx.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;

            let (sc_x, sc_y) = if p.scatter > 1e-4 {
                let r1 = (rand_01(&mut rng) * 2.0 - 1.0) * p.scatter * p.size_px;
                let r2 = (rand_01(&mut rng) * 2.0 - 1.0) * p.scatter * p.size_px;
                (r1, r2)
            } else {
                (0.0, 0.0)
            };

            let size_scale = if p.size_jitter > 1e-4 {
                let r = rand_01(&mut rng);
                (1.0 - p.size_jitter * r).clamp(0.15, 1.0)
            } else {
                1.0
            };
            let dab_size = (p.size_px * size_scale).max(1.0);

            let angle_rad = if p.angle_jitter > 1e-4 {
                let r = rand_01(&mut rng) * 2.0 - 1.0;
                base_angle + r * p.angle_jitter * std::f32::consts::PI
            } else {
                base_angle
            };

            let opacity_scale = if p.opacity_jitter > 1e-4 {
                let r = rand_01(&mut rng);
                (1.0 - p.opacity_jitter * r).clamp(0.1, 1.0)
            } else {
                1.0
            };

            let rx = (dab_size * 0.5).max(0.5);
            let ry = (rx * p.roundness).max(0.5);
            let dab = DabInstance {
                cx: cx + sc_x,
                cy: cy + sc_y,
                size_px: dab_size,
                cos_a: angle_rad.cos(),
                sin_a: angle_rad.sin(),
                inv_rx: 1.0 / rx,
                inv_ry: 1.0 / ry,
                opacity_scale,
                dab_seed: rng,
            };
            if let Some(b) = self.stamp_single_dab(session, &dab) {
                union_bbox = union_rect(union_bbox, b);
            }
        }
        union_bbox
    }

    /// Begins a live interactive brush/eraser stroke at `start_px` (canvas coordinates).
    /// Stamps the initial dab immediately and marks touched tiles dirty.
    pub fn begin_live_stroke(
        &mut self,
        params: BrushStrokeParams,
        start_px: [f32; 2],
        quick_mask_mode: bool,
    ) -> Result<Option<[i32; 4]>, (&'static str, String)> {
        // If a previous live stroke was somehow left open, cancel it cleanly first.
        if self.active_stroke.is_some() {
            self.cancel_live_stroke();
        }
        let params = sanitize_params(params);
        let target = resolve_stroke_target(self, quick_mask_mode)?;
        let lut = build_falloff_lut(params.size_px, params.hardness);
        let (before_selection, quick_mask_live) = if target == StrokeTarget::QuickMask {
            let live = self
                .selection
                .as_ref()
                .map(|s| s.mask().clone())
                .unwrap_or_else(TiledMask::hide_all);
            (self.selection.clone(), Some(live))
        } else {
            (None, None)
        };

        let mut session = ActiveStrokeSession {
            target,
            params,
            lut,
            last_pos: start_px,
            carry_dist: 0.0,
            dab_counter: 0,
            stroke_angle_rad: 0.0,
            recorded_points: vec![start_px],
            dirty_union: None,
            stroke_alpha: TiledMask::hide_all(),
            before_rgba: HashMap::new(),
            before_mask: HashMap::new(),
            before_selection,
            quick_mask_live,
        };

        let touched = self.stamp_dab_into_session(&mut session, start_px[0], start_px[1]);
        if let Some(bbox) = touched {
            if target == StrokeTarget::QuickMask {
                if let Some(live) = session.quick_mask_live.as_ref() {
                    let sel = SelectionMask::from_tiled_mask(
                        live.clone(),
                        self.canvas_width,
                        self.canvas_height,
                    );
                    self.install_selection(sel);
                }
            } else {
                self.dirty_tiles.mark_canvas_rect_dirty(
                    bbox,
                    self.canvas_width,
                    self.canvas_height,
                );
                self.doc_revision += 1;
            }
        }
        self.active_stroke = Some(session);
        Ok(touched)
    }

    /// Appends pointer samples to the active live stroke, interpolating dabs with `spacing` and
    /// `carry_dist`. Returns the canvas-space bounding box touched by this batch.
    pub fn append_live_stroke_points(&mut self, points: &[[f32; 2]]) -> Option<[i32; 4]> {
        let mut session = self.active_stroke.take()?;
        let step = (session.params.size_px * session.params.spacing).max(0.5);
        let mut batch_dirty: Option<[i32; 4]> = None;

        for &pt in points {
            session.recorded_points.push(pt);
            let dx = pt[0] - session.last_pos[0];
            let dy = pt[1] - session.last_pos[1];
            let seg_len = (dx * dx + dy * dy).sqrt();
            if seg_len <= 1e-5 {
                continue;
            }
            let inv_len = 1.0 / seg_len;
            let ux = dx * inv_len;
            let uy = dy * inv_len;
            session.stroke_angle_rad = uy.atan2(ux);
            let mut dist = step - session.carry_dist;
            while dist <= seg_len {
                let dab_x = session.last_pos[0] + ux * dist;
                let dab_y = session.last_pos[1] + uy * dist;
                if let Some(b) = self.stamp_dab_into_session(&mut session, dab_x, dab_y) {
                    batch_dirty = union_rect(batch_dirty, b);
                }
                dist += step;
            }
            session.carry_dist = (seg_len - (dist - step)).max(0.0);
            session.last_pos = pt;
        }

        if let Some(bbox) = batch_dirty {
            if session.target == StrokeTarget::QuickMask {
                if let Some(live) = session.quick_mask_live.as_ref() {
                    let sel = SelectionMask::from_tiled_mask(
                        live.clone(),
                        self.canvas_width,
                        self.canvas_height,
                    );
                    self.install_selection(sel);
                }
            } else {
                self.dirty_tiles.mark_canvas_rect_dirty(
                    bbox,
                    self.canvas_width,
                    self.canvas_height,
                );
                self.doc_revision += 1;
            }
        }
        self.active_stroke = Some(session);
        batch_dirty
    }

    /// Cancels the active live stroke, restoring all touched tiles / selection cleanly with
    /// **0 Undo entries**.
    pub fn cancel_live_stroke(&mut self) -> Option<[i32; 4]> {
        let session = self.active_stroke.take()?;
        match session.target {
            StrokeTarget::LayerPixels { layer_id } => {
                if let Some(pos) = self.layers.iter().position(|l| l.meta.id == layer_id) {
                    if let Some(surf) = self.layers[pos].raster_surface_mut() {
                        for (coord, before) in session.before_rgba {
                            surf.set_tile(coord, before);
                        }
                    }
                    if let Some(bbox) = session.dirty_union {
                        self.dirty_tiles.mark_canvas_rect_dirty(
                            bbox,
                            self.canvas_width,
                            self.canvas_height,
                        );
                    }
                    self.doc_revision += 1;
                }
            }
            StrokeTarget::LayerMask { layer_id } => {
                if let Some(pos) = self.layers.iter().position(|l| l.meta.id == layer_id) {
                    if let Some(mask) = self.layers[pos].mask.as_mut() {
                        for (coord, before) in session.before_mask {
                            mask.set_tile(coord, before);
                        }
                    }
                    if let Some(bbox) = session.dirty_union {
                        self.dirty_tiles.mark_canvas_rect_dirty(
                            bbox,
                            self.canvas_width,
                            self.canvas_height,
                        );
                    }
                    self.doc_revision += 1;
                }
            }
            StrokeTarget::QuickMask => {
                self.install_selection(session.before_selection);
            }
        }
        session.dirty_union
    }

    /// Commits the active live stroke as a single sparse tile-delta Undo entry and returns the
    /// recorded `(params, points)` for optional Journal logging.
    pub fn commit_live_stroke(&mut self) -> Option<(BrushStrokeParams, Vec<[f32; 2]>)> {
        let session = self.active_stroke.take()?;
        let label = match (session.target, session.params.kind) {
            (StrokeTarget::QuickMask, BrushKind::Brush) => "Quick Mask Brush",
            (StrokeTarget::QuickMask, BrushKind::Eraser) => "Quick Mask Eraser",
            (StrokeTarget::LayerMask { .. }, BrushKind::Brush) => "Mask Brush",
            (StrokeTarget::LayerMask { .. }, BrushKind::Eraser) => "Mask Eraser",
            (StrokeTarget::LayerPixels { .. }, BrushKind::Brush) => "Brush Stroke",
            (StrokeTarget::LayerPixels { .. }, BrushKind::Eraser) => "Eraser Stroke",
        };

        match session.target {
            StrokeTarget::LayerPixels { layer_id } => {
                if !session.before_rgba.is_empty()
                    && let Some(pos) = self.layers.iter().position(|l| l.meta.id == layer_id)
                {
                    let mut coords: Vec<TileCoord> = session.before_rgba.keys().copied().collect();
                    coords.sort_unstable();
                    let mut tiles = Vec::with_capacity(coords.len());
                    if let Some(surf) = self.layers[pos].raster_surface_mut() {
                        surf.trim_transparent_tiles(coords.iter().copied());
                        for coord in coords {
                            let before = session.before_rgba.get(&coord).cloned().flatten();
                            let after = surf.get_tile(coord).cloned();
                            tiles.push((coord, before, after));
                        }
                    }
                    if !tiles.is_empty() {
                        self.layers[pos].thumb_revision += 1;
                        self.doc_revision += 1;
                        self.push_history(HistoryRecord::new(
                            label,
                            HistoryOp::TilePixelDelta { layer_id, tiles },
                            None,
                        ));
                    }
                }
            }
            StrokeTarget::LayerMask { layer_id } => {
                if !session.before_mask.is_empty()
                    && let Some(pos) = self.layers.iter().position(|l| l.meta.id == layer_id)
                {
                    let mut coords: Vec<TileCoord> = session.before_mask.keys().copied().collect();
                    coords.sort_unstable();
                    let mut tiles = Vec::with_capacity(coords.len());
                    if let Some(mask) = self.layers[pos].mask.as_mut() {
                        mask.trim_default_tiles(coords.iter().copied());
                        for coord in coords {
                            let before = session.before_mask.get(&coord).cloned().flatten();
                            let after = mask.get_tile(coord).cloned();
                            tiles.push((coord, before, after));
                        }
                    }
                    if !tiles.is_empty() {
                        self.layers[pos].mask_thumb_revision += 1;
                        self.doc_revision += 1;
                        self.push_history(HistoryRecord::new(
                            label,
                            HistoryOp::TileMaskDelta { layer_id, tiles },
                            None,
                        ));
                    }
                }
            }
            StrokeTarget::QuickMask => {
                if let Some(mut live_mask) = session.quick_mask_live {
                    let coords: Vec<TileCoord> = session.before_mask.keys().copied().collect();
                    live_mask.trim_default_tiles(coords);
                    let new_sel = SelectionMask::from_tiled_mask(
                        live_mask,
                        self.canvas_width,
                        self.canvas_height,
                    );
                    if !session.before_mask.is_empty()
                        && (session.before_selection.is_some() || new_sel.is_some())
                    {
                        self.install_selection(new_sel.clone());
                        if let Some(prev) = &session.before_selection {
                            self.last_selection = Some(prev.clone());
                        }
                        self.push_history(HistoryRecord::new(
                            label,
                            HistoryOp::SetSelection {
                                old: session.before_selection,
                                new: new_sel,
                            },
                            None,
                        ));
                    }
                }
            }
        }

        Some((session.params, session.recorded_points))
    }

    /// Applies a complete brush/eraser stroke atomically (used by `EditorCommand::ApplyBrushStroke`
    /// and deterministic headless replay). Bit-for-bit identical to the live stroke path.
    pub fn apply_brush_stroke_atomic(
        &mut self,
        params: BrushStrokeParams,
        points: &[[f32; 2]],
        quick_mask_mode: bool,
    ) -> Result<(), (&'static str, String)> {
        if points.is_empty() {
            return Ok(());
        }
        self.begin_live_stroke(params, points[0], quick_mask_mode)?;
        if points.len() > 1 {
            self.append_live_stroke_points(&points[1..]);
        }
        self.commit_live_stroke();
        Ok(())
    }
}

// ───────────────────── SharedDocumentStore convenience helpers ─────────────────────

/// Begins a live brush/eraser stroke on `doc_id` with a single write lock.
pub fn begin_live_brush_stroke(
    store: &SharedDocumentStore,
    doc_id: DocumentId,
    params: BrushStrokeParams,
    start_px: [f32; 2],
    quick_mask_mode: bool,
) -> Result<Option<[i32; 4]>, (&'static str, String)> {
    let mut guard = store
        .write()
        .map_err(|_| ("internal_lock_error", "document store poisoned".to_owned()))?;
    let doc = guard
        .get_mut(doc_id)
        .ok_or(("no_active_document", "document not found".to_owned()))?;
    doc.begin_live_stroke(params, start_px, quick_mask_mode)
}

/// Appends pointer samples to the live brush/eraser stroke on `doc_id` with a single write lock.
pub fn append_live_brush_points(
    store: &SharedDocumentStore,
    doc_id: DocumentId,
    points: &[[f32; 2]],
) -> Option<[i32; 4]> {
    let mut guard = store.write().ok()?;
    let doc = guard.get_mut(doc_id)?;
    doc.append_live_stroke_points(points)
}

/// Commits the live brush/eraser stroke on `doc_id` into 1 Undo entry with a single write lock.
pub fn commit_live_brush_stroke(
    store: &SharedDocumentStore,
    doc_id: DocumentId,
) -> Option<(BrushStrokeParams, Vec<[f32; 2]>)> {
    let mut guard = store.write().ok()?;
    let doc = guard.get_mut(doc_id)?;
    doc.commit_live_stroke()
}

/// Cancels the live brush/eraser stroke on `doc_id` with a single write lock (0 Undo entries).
pub fn cancel_live_brush_stroke(
    store: &SharedDocumentStore,
    doc_id: DocumentId,
) -> Option<[i32; 4]> {
    let mut guard = store.write().ok()?;
    let doc = guard.get_mut(doc_id)?;
    doc.cancel_live_stroke()
}

/// Samples a single straight RGBA8 color at canvas pixel `(cx, cy)` for Eyedropper (`I` / `Alt+Click`).
///
/// - `sample_all_layers == true`: composites the 1×1 pixel across all visible layers + canvas background.
/// - `sample_all_layers == false`: reads directly from the active raster layer.
/// - Returns `None` if `(cx, cy)` is outside `[0..canvas_width, 0..canvas_height]` or the document
///   (or active raster layer when `sample_all_layers == false`) is missing.
pub fn sample_document_color(
    store: &SharedDocumentStore,
    doc_id: DocumentId,
    cx: i32,
    cy: i32,
    sample_all_layers: bool,
) -> Option<[u8; 4]> {
    let guard = store.read().ok()?;
    let doc = guard.get(doc_id)?;
    if cx < 0
        || cy < 0
        || cx >= doc.canvas_width.min(i32::MAX as u32) as i32
        || cy >= doc.canvas_height.min(i32::MAX as u32) as i32
    {
        return None;
    }
    if sample_all_layers {
        let mut px = [0u8; 4];
        doc.composite_rect(cx, cy, 1, 1, &mut px);
        Some(px)
    } else {
        let layer_id = doc.active_layer_id?;
        let layer = doc.layers.iter().find(|l| l.meta.id == layer_id)?;
        let surf = layer.raster_surface()?;
        Some(surf.get_pixel(
            i64::from(cx) - i64::from(layer.meta.offset_x),
            i64::from(cy) - i64::from(layer.meta.offset_y),
        ))
    }
}

/// Renders a faithful S-curve stroke preview of `params` onto a transparent `width × height`
/// RGBA8 buffer using the exact same brush rasterizer used on the main canvas.
///
/// The preview automatically scales oversized brush diameters to fit comfortably inside the
/// preview height while preserving tip shape, hardness, roundness, angle, scatter, jitter, and texture.
pub fn render_brush_stroke_preview_rgba(
    params: &BrushStrokeParams,
    width: u32,
    height: u32,
    fg_rgba: [u8; 4],
) -> Vec<u8> {
    let w = width.clamp(16, 1024);
    let h = height.clamp(12, 256);
    let mut doc = EditorDocument::new(
        DocumentId(0),
        "brush_preview".to_owned(),
        None,
        w,
        h,
        vec![crate::document::Layer::new_empty_raster(
            LayerId(1),
            "Preview".to_owned(),
        )],
        "Preview",
        8,
        16 * 1024 * 1024,
    );

    // Clamp preview stroke size so huge 500px brushes still display their shape & texture nicely
    let max_preview_diam = (h as f32 * 0.56).clamp(4.0, 36.0);
    let preview_size = params.size_px.clamp(2.0, max_preview_diam);
    let mut p = *params;
    p.kind = BrushKind::Brush;
    p.size_px = preview_size;
    p.rgba = [fg_rgba[0], fg_rgba[1], fg_rgba[2], 255];
    p.blend_mode = BlendMode::Normal;
    p.seed = 42;

    let pad_x = (preview_size * 0.75 + 6.0).min(w as f32 * 0.22);
    let x0 = pad_x;
    let x1 = (w as f32 - pad_x).max(x0 + 4.0);
    let mid_y = h as f32 * 0.5;
    let amp_y = (h as f32 * 0.24).max(2.0);
    let steps = 40usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + (x1 - x0) * t;
        let y = mid_y - (t * std::f32::consts::TAU).sin() * amp_y;
        pts.push([x, y]);
    }
    let _ = doc.apply_brush_stroke_atomic(p, &pts, false);

    let mut out = vec![0u8; (w * h * 4) as usize];
    doc.composite_rect(0, 0, w, h, &mut out);
    out
}
