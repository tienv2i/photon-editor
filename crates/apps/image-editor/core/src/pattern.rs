//! Pure-Rust deterministic Pattern Library, Procedural Built-In Patterns,
//! Pattern Fill, Flood Fill Pattern, and Define Pattern (`capture_pattern_from_document`)
//! for sparse `256×256` CoW [`TiledSurface`] and [`TiledMask`].
//!
//! Architecture & invariants:
//! - `0%` GUI dependency, deterministic across live GUI and headless replay.
//! - 12 seamlessly tileable built-in patterns cached in a `OnceLock` registry.
//! - Lightweight pure-Rust Base64 encode/decode for self-contained `PatternSource::InlineRgba`.
//! - Fast-path pixel-exact wrap when `scale == 1.0 && angle_deg == 0.0`, bilinear wrap otherwise.

use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};

use editor_protocol::{LayerEditTarget, PatternFillParams, PatternSource};

use crate::EditorDocument;
use crate::blend;
use crate::history::{HistoryOp, HistoryRecord};
use crate::selection::SelectionReader;
use crate::tile::{CPU_TILE_SIZE_I64, TileCoord, TiledMask, TiledSurface};

/// Maximum side length (in pixels) for custom patterns created via `Define Pattern` or import.
pub const MAX_CUSTOM_PATTERN_SIDE: u32 = 512;

/// Raw RGBA8 tileable pattern buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternTile {
    pub width: u32,
    pub height: u32,
    /// Straight RGBA8 bytes (`width * height * 4`).
    pub rgba: Vec<u8>,
}

/// Static descriptor for a built-in procedural pattern.
#[derive(Debug, Clone)]
pub struct BuiltInPattern {
    pub id: &'static str,
    pub name: &'static str,
    pub tile: Arc<PatternTile>,
}

// ───────────────────── Lightweight Base64 (0 extra crate deps) ─────────────────────

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes raw bytes to standard Base64.
pub fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ENC[((n >> 18) & 63) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ENC[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ENC[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Decodes standard Base64 bytes (ignoring ASCII whitespace).
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(format!("invalid base64 byte: {b}")),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

impl PatternTile {
    /// Converts this tile into a self-contained [`PatternSource::InlineRgba`].
    pub fn to_inline_source(&self) -> PatternSource {
        PatternSource::InlineRgba {
            width: self.width,
            height: self.height,
            rgba_base64: encode_base64(&self.rgba),
        }
    }
}

// ───────────────────── 12 Built-in Procedural Seamless Patterns ─────────────────────

#[inline]
fn hash2d_u32(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(374_761_393)
        ^ y.wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let f = t.clamp(0.0, 1.0);
    (f32::from(a) * (1.0 - f) + f32::from(b) * f)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[inline]
fn lerp_rgba(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    [
        lerp_u8(a[0], b[0], t),
        lerp_u8(a[1], b[1], t),
        lerp_u8(a[2], b[2], t),
        lerp_u8(a[3], b[3], t),
    ]
}

fn gen_pattern(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Arc<PatternTile> {
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let c = f(x, y);
            let off = ((y * w + x) * 4) as usize;
            rgba[off..off + 4].copy_from_slice(&c);
        }
    }
    Arc::new(PatternTile {
        width: w,
        height: h,
        rgba,
    })
}

fn build_builtin_patterns() -> Vec<BuiltInPattern> {
    vec![
        // 1. Checkerboard (32x32)
        BuiltInPattern {
            id: "checkerboard",
            name: "Checkerboard",
            tile: gen_pattern(32, 32, |x, y| {
                let dark = ((x / 16) + (y / 16)) % 2 == 1;
                if dark {
                    [58, 62, 72, 255]
                } else {
                    [236, 238, 242, 255]
                }
            }),
        },
        // 2. Polka Dots (32x32, staggered)
        BuiltInPattern {
            id: "polka_dots",
            name: "Polka Dots",
            tile: gen_pattern(32, 32, |x, y| {
                let bg = [245, 246, 249, 255];
                let dot = [56, 114, 214, 255];
                let fx = x as f32 + 0.5;
                let fy = y as f32 + 0.5;
                let centers = [(8.0_f32, 8.0_f32), (24.0, 24.0)];
                let mut min_d = 999.0_f32;
                for (cx, cy) in centers {
                    let dx = (fx - cx).abs().min(32.0 - (fx - cx).abs());
                    let dy = (fy - cy).abs().min(32.0 - (fy - cy).abs());
                    min_d = min_d.min(dx.hypot(dy));
                }
                let t = (5.4 - min_d).clamp(0.0, 1.0);
                lerp_rgba(bg, dot, t)
            }),
        },
        // 3. Diagonal Stripes (32x32)
        BuiltInPattern {
            id: "diagonal_stripes",
            name: "Diagonal Stripes",
            tile: gen_pattern(32, 32, |x, y| {
                let v = ((x + y) % 16) as f32;
                let a = [240, 242, 246, 255];
                let b = [64, 72, 88, 255];
                let t = if v < 7.0 {
                    1.0
                } else if v < 8.0 {
                    8.0 - v
                } else if v >= 15.0 {
                    v - 15.0
                } else {
                    0.0
                };
                lerp_rgba(a, b, t)
            }),
        },
        // 4. Horizontal Stripes (16x16)
        BuiltInPattern {
            id: "horizontal_stripes",
            name: "Horizontal Stripes",
            tile: gen_pattern(16, 16, |_x, y| {
                if y < 8 {
                    [72, 80, 96, 255]
                } else {
                    [240, 242, 246, 255]
                }
            }),
        },
        // 5. Vertical Stripes (16x16)
        BuiltInPattern {
            id: "vertical_stripes",
            name: "Vertical Stripes",
            tile: gen_pattern(16, 16, |x, _y| {
                if x < 8 {
                    [72, 80, 96, 255]
                } else {
                    [240, 242, 246, 255]
                }
            }),
        },
        // 6. Graph Grid (32x32)
        BuiltInPattern {
            id: "grid",
            name: "Graph Grid",
            tile: gen_pattern(32, 32, |x, y| {
                if x == 0 || y == 0 {
                    [110, 138, 178, 255]
                } else if x % 8 == 0 || y % 8 == 0 {
                    [205, 218, 234, 255]
                } else {
                    [248, 250, 253, 255]
                }
            }),
        },
        // 7. Crosshatch (32x32)
        BuiltInPattern {
            id: "crosshatch",
            name: "Crosshatch",
            tile: gen_pattern(32, 32, |x, y| {
                let d1 = (x + y) % 8 == 0;
                let d2 = (x + 32 - y) % 8 == 0;
                if d1 && d2 {
                    [52, 56, 64, 255]
                } else if d1 || d2 {
                    [108, 114, 126, 255]
                } else {
                    [244, 242, 236, 255]
                }
            }),
        },
        // 8. Bricks (64x32)
        BuiltInPattern {
            id: "bricks",
            name: "Bricks",
            tile: gen_pattern(64, 32, |x, y| {
                let row = y / 16;
                let ly = y % 16;
                let sx = (x + if row == 1 { 32 } else { 0 }) % 64;
                let lx = sx % 32;
                let mortar = ly < 2 || lx < 2;
                if mortar {
                    [216, 212, 206, 255]
                } else {
                    let brick_id = row * 2 + (sx / 32);
                    let jitter = (hash2d_u32(brick_id, x / 4, 17) & 15) as i32 - 7;
                    let r = (176 + jitter).clamp(0, 255) as u8;
                    let g = (84 + jitter / 2).clamp(0, 255) as u8;
                    let b = (68 + jitter / 2).clamp(0, 255) as u8;
                    [r, g, b, 255]
                }
            }),
        },
        // 9. Herringbone (32x32)
        BuiltInPattern {
            id: "herringbone",
            name: "Herringbone",
            tile: gen_pattern(32, 32, |x, y| {
                let xi = x as i32;
                let yi = y as i32;
                let band = (xi / 8) % 2;
                let lx = xi % 8;
                let v = if band == 0 {
                    (yi + lx).rem_euclid(16)
                } else {
                    (yi + (7 - lx)).rem_euclid(16)
                };
                if lx == 0 || v == 0 {
                    [175, 165, 150, 255]
                } else if v < 8 {
                    [228, 220, 206, 255]
                } else {
                    [204, 194, 178, 255]
                }
            }),
        },
        // 10. Honeycomb (48x42)
        BuiltInPattern {
            id: "honeycomb",
            name: "Honeycomb",
            tile: gen_pattern(48, 42, |x, y| {
                let w = 48.0_f32;
                let h = 42.0_f32;
                let fx = x as f32 + 0.5;
                let fy = y as f32 + 0.5;
                let centers = [(12.0_f32, 10.5_f32), (36.0, 31.5)];
                let mut best = 999.0_f32;
                for (cx, cy) in centers {
                    let dx = (fx - cx).abs().min(w - (fx - cx).abs());
                    let dy = (fy - cy).abs().min(h - (fy - cy).abs());
                    // Regular hex metric
                    let hex_d = (dx * 0.866_025_4 + dy * 0.5).max(dy);
                    best = best.min(hex_d);
                }
                let wall = [214, 152, 36, 255];
                let cell = [250, 232, 176, 255];
                let t = ((best - 9.2) / 1.4).clamp(0.0, 1.0);
                lerp_rgba(cell, wall, t)
            }),
        },
        // 11. Canvas Weave (32x32)
        BuiltInPattern {
            id: "canvas_weave",
            name: "Canvas Weave",
            tile: gen_pattern(32, 32, |x, y| {
                let cx = x % 8;
                let cy = y % 8;
                let over = ((x / 8) + (y / 8)) % 2 == 0;
                let shade = if over {
                    // Horizontal thread
                    let edge = (cy as f32 - 3.5).abs() / 3.5;
                    1.0 - edge * 0.22
                } else {
                    // Vertical thread
                    let edge = (cx as f32 - 3.5).abs() / 3.5;
                    0.92 - edge * 0.22
                };
                let n = ((hash2d_u32(x, y, 91) & 15) as f32 - 7.5) * 0.6;
                let r = (228.0 * shade + n).round().clamp(0.0, 255.0) as u8;
                let g = (220.0 * shade + n).round().clamp(0.0, 255.0) as u8;
                let b = (204.0 * shade + n).round().clamp(0.0, 255.0) as u8;
                [r, g, b, 255]
            }),
        },
        // 12. Paper Grain (64x64)
        BuiltInPattern {
            id: "paper_grain",
            name: "Paper Grain",
            tile: gen_pattern(64, 64, |x, y| {
                let n1 = (hash2d_u32(x, y, 7) & 255) as f32 / 255.0;
                let n2 = (hash2d_u32(x / 2, y / 2, 31) & 255) as f32 / 255.0;
                let n3 = (hash2d_u32(x / 4, y / 4, 67) & 255) as f32 / 255.0;
                let v = n1 * 0.45 + n2 * 0.35 + n3 * 0.20;
                let base = 220.0 + (v - 0.5) * 34.0;
                let r = (base + 4.0).round().clamp(0.0, 255.0) as u8;
                let g = (base + 1.0).round().clamp(0.0, 255.0) as u8;
                let b = (base - 6.0).round().clamp(0.0, 255.0) as u8;
                [r, g, b, 255]
            }),
        },
    ]
}

static BUILTIN_PATTERNS: OnceLock<Vec<BuiltInPattern>> = OnceLock::new();

/// Returns all 12 built-in procedural patterns.
pub fn builtin_patterns() -> &'static [BuiltInPattern] {
    BUILTIN_PATTERNS.get_or_init(build_builtin_patterns)
}

/// Looks up a built-in pattern by ID (e.g. `"checkerboard"`, `"bricks"`).
pub fn find_builtin_pattern(id: &str) -> Option<&'static BuiltInPattern> {
    builtin_patterns().iter().find(|p| p.id == id)
}

/// Resolves a [`PatternSource`] into a concrete [`PatternTile`].
pub fn resolve_pattern_source(
    source: &PatternSource,
) -> Result<Arc<PatternTile>, (&'static str, String)> {
    match source {
        PatternSource::BuiltIn { id } => find_builtin_pattern(id)
            .map(|p| Arc::clone(&p.tile))
            .ok_or_else(|| {
                (
                    "pattern_not_found",
                    format!("built-in pattern '{id}' not found"),
                )
            }),
        PatternSource::InlineRgba {
            width,
            height,
            rgba_base64,
        } => {
            if *width == 0 || *height == 0 || *width > 2048 || *height > 2048 {
                return Err((
                    "invalid_pattern_size",
                    format!("invalid pattern dimensions {width}x{height}"),
                ));
            }
            let expected = (*width as usize)
                .checked_mul(*height as usize)
                .and_then(|n| n.checked_mul(4))
                .ok_or(("invalid_pattern_size", "pattern size overflow".to_owned()))?;
            let rgba = decode_base64(rgba_base64)
                .map_err(|e| ("invalid_pattern_data", format!("base64 decode failed: {e}")))?;
            if rgba.len() != expected {
                return Err((
                    "invalid_pattern_data",
                    format!(
                        "pattern RGBA byte length mismatch: expected {expected}, got {}",
                        rgba.len()
                    ),
                ));
            }
            Ok(Arc::new(PatternTile {
                width: *width,
                height: *height,
                rgba,
            }))
        }
    }
}

// ───────────────────── Tiled Pattern Sampling ─────────────────────

/// Precomputed transform for fast per-pixel tiled pattern sampling.
#[derive(Debug, Clone, Copy)]
pub struct PatternSampler {
    inv_scale: f64,
    cos_a: f64,
    sin_a: f64,
    offset_x: f64,
    offset_y: f64,
    pixel_exact: bool,
    exact_ox: i32,
    exact_oy: i32,
}

impl PatternSampler {
    pub fn new(params: &PatternFillParams) -> Self {
        let scale = if params.scale.is_finite() {
            params.scale.clamp(0.05, 20.0)
        } else {
            1.0
        };
        let angle_deg = if params.angle_deg.is_finite() {
            params.angle_deg
        } else {
            0.0
        };
        let ox = if params.offset_x.is_finite() {
            params.offset_x
        } else {
            0.0
        };
        let oy = if params.offset_y.is_finite() {
            params.offset_y
        } else {
            0.0
        };
        let rad = (-f64::from(angle_deg)).to_radians();
        let pixel_exact = (scale - 1.0).abs() < 1e-4
            && angle_deg.abs() < 1e-4
            && (ox - ox.round()).abs() < 1e-4
            && (oy - oy.round()).abs() < 1e-4;
        Self {
            inv_scale: 1.0 / f64::from(scale),
            cos_a: rad.cos(),
            sin_a: rad.sin(),
            offset_x: f64::from(ox),
            offset_y: f64::from(oy),
            pixel_exact,
            exact_ox: ox.round() as i32,
            exact_oy: oy.round() as i32,
        }
    }

    /// Samples `tile` at canvas pixel `(px, py)` with seamless wrapping.
    #[inline]
    pub fn sample(&self, tile: &PatternTile, px: i32, py: i32) -> [u8; 4] {
        let tw = tile.width as i32;
        let th = tile.height as i32;
        if tw <= 0 || th <= 0 {
            return [0, 0, 0, 0];
        }
        if self.pixel_exact {
            let ux = (px - self.exact_ox).rem_euclid(tw) as usize;
            let uy = (py - self.exact_oy).rem_euclid(th) as usize;
            let off = (uy * tile.width as usize + ux) * 4;
            return [
                tile.rgba[off],
                tile.rgba[off + 1],
                tile.rgba[off + 2],
                tile.rgba[off + 3],
            ];
        }

        let vx = f64::from(px) + 0.5 - self.offset_x;
        let vy = f64::from(py) + 0.5 - self.offset_y;
        let rx = (vx * self.cos_a - vy * self.sin_a) * self.inv_scale - 0.5;
        let ry = (vx * self.sin_a + vy * self.cos_a) * self.inv_scale - 0.5;

        let x0 = rx.floor() as i32;
        let y0 = ry.floor() as i32;
        let fx = (rx - f64::from(x0)) as f32;
        let fy = (ry - f64::from(y0)) as f32;

        let ux0 = x0.rem_euclid(tw) as usize;
        let uy0 = y0.rem_euclid(th) as usize;
        let ux1 = (x0 + 1).rem_euclid(tw) as usize;
        let uy1 = (y0 + 1).rem_euclid(th) as usize;
        let w = tile.width as usize;

        let p00 = &tile.rgba[(uy0 * w + ux0) * 4..][..4];
        let p10 = &tile.rgba[(uy0 * w + ux1) * 4..][..4];
        let p01 = &tile.rgba[(uy1 * w + ux0) * 4..][..4];
        let p11 = &tile.rgba[(uy1 * w + ux1) * 4..][..4];

        let w00 = (1.0 - fx) * (1.0 - fy);
        let w10 = fx * (1.0 - fy);
        let w01 = (1.0 - fx) * fy;
        let w11 = fx * fy;

        let a00 = f32::from(p00[3]);
        let a10 = f32::from(p10[3]);
        let a01 = f32::from(p01[3]);
        let a11 = f32::from(p11[3]);
        let a = a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11;
        if a <= 1e-4 {
            return [0, 0, 0, 0];
        }
        let inv_a = 1.0 / a;
        let r = (f32::from(p00[0]) * a00 * w00
            + f32::from(p10[0]) * a10 * w10
            + f32::from(p01[0]) * a01 * w01
            + f32::from(p11[0]) * a11 * w11)
            * inv_a;
        let g = (f32::from(p00[1]) * a00 * w00
            + f32::from(p10[1]) * a10 * w10
            + f32::from(p01[1]) * a01 * w01
            + f32::from(p11[1]) * a11 * w11)
            * inv_a;
        let b = (f32::from(p00[2]) * a00 * w00
            + f32::from(p10[2]) * a10 * w10
            + f32::from(p01[2]) * a01 * w01
            + f32::from(p11[2]) * a11 * w11)
            * inv_a;
        [
            r.round().clamp(0.0, 255.0) as u8,
            g.round().clamp(0.0, 255.0) as u8,
            b.round().clamp(0.0, 255.0) as u8,
            a.round().clamp(0.0, 255.0) as u8,
        ]
    }
}

#[inline]
fn rgba_luma(c: [u8; 4]) -> u8 {
    ((f32::from(c[0]) * 0.299 + f32::from(c[1]) * 0.587 + f32::from(c[2]) * 0.114)
        .round()
        .clamp(0.0, 255.0)) as u8
}

#[inline]
fn color_within_tolerance(a: [u8; 4], b: [u8; 4], tol: u8) -> bool {
    let t = i32::from(tol);
    (i32::from(a[0]) - i32::from(b[0])).abs() <= t
        && (i32::from(a[1]) - i32::from(b[1])).abs() <= t
        && (i32::from(a[2]) - i32::from(b[2])).abs() <= t
        && (i32::from(a[3]) - i32::from(b[3])).abs() <= t
}

// ───────────────────── FillPattern & FloodFillPattern ─────────────────────

/// Fills the active selection (or entire canvas) with a tiled pattern on the active raster layer or mask.
pub fn fill_pattern_doc(
    doc: &mut EditorDocument,
    source: &PatternSource,
    params: PatternFillParams,
) -> Result<(), (&'static str, String)> {
    let tile = resolve_pattern_source(source)?;
    let w = doc.canvas_width as i32;
    let h = doc.canvas_height as i32;
    if w <= 0 || h <= 0 {
        return Ok(());
    }
    let op = if params.opacity.is_finite() {
        params.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if op <= 0.0 {
        return Ok(());
    }

    let Some(aid) = doc.active_layer_id else {
        return Err(("no_active_layer", "no active layer".to_owned()));
    };
    let Some(pos) = doc.layers.iter().position(|l| l.meta.id == aid) else {
        return Err(("layer_not_found", "active layer not found".to_owned()));
    };
    if doc.layers[pos].meta.locked {
        return Err(("layer_locked", "cannot fill a locked layer".to_owned()));
    }

    let sel_opt = doc.selection().cloned();
    let [bx0, by0, bx1, by1] = sel_opt
        .as_ref()
        .and_then(|s| s.bounds_px())
        .map(|[sx0, sy0, sx1, sy1]| [sx0.max(0), sy0.max(0), sx1.min(w), sy1.min(h)])
        .unwrap_or([0, 0, w, h]);
    if bx1 <= bx0 || by1 <= by0 {
        return Ok(());
    }

    let sampler = PatternSampler::new(&params);

    if doc.active_edit_target == LayerEditTarget::Mask {
        let Some(mask) = doc.layers[pos].mask.clone() else {
            return Err(("no_mask", "active layer has no mask".to_owned()));
        };
        let mox = doc.layers[pos].meta.mask_offset_x;
        let moy = doc.layers[pos].meta.mask_offset_y;
        let mut new_mask = mask.clone();
        let mut sel_reader = sel_opt.as_ref().map(SelectionReader::new);

        for py in by0..by1 {
            for px in bx0..bx1 {
                let sa = sel_reader.as_mut().map(|r| r.get(px, py)).unwrap_or(255);
                if sa == 0 {
                    continue;
                }
                let src = sampler.sample(&tile, px, py);
                let eff_a =
                    (op * (f32::from(src[3]) / 255.0) * (f32::from(sa) / 255.0)).clamp(0.0, 1.0);
                if eff_a <= 0.0 {
                    continue;
                }
                let fill_v = rgba_luma(src);
                let lx = i64::from(px - mox);
                let ly = i64::from(py - moy);
                let old_v = new_mask.get_alpha(lx, ly);
                let out_v = (f32::from(old_v) * (1.0 - eff_a) + f32::from(fill_v) * eff_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                new_mask.set_alpha(lx, ly, out_v);
            }
        }

        let op_hist = HistoryOp::ReplaceLayerMask {
            layer_id: aid,
            old_mask: Some(mask),
            new_mask: Some(new_mask),
            old_offset_x: mox,
            old_offset_y: moy,
            new_offset_x: mox,
            new_offset_y: moy,
        };
        doc.apply_history_op(&op_hist, true);
        doc.push_history(HistoryRecord::new("Fill Pattern Mask", op_hist, None));
        return Ok(());
    }

    let Some(src_surf) = doc.layers[pos].raster_surface().cloned() else {
        return Err((
            "not_raster_layer",
            "active layer is not a raster layer (rasterize first)".to_owned(),
        ));
    };
    let off_x = doc.layers[pos].meta.offset_x;
    let off_y = doc.layers[pos].meta.offset_y;
    let alpha_lock = doc.layers[pos].meta.alpha_lock;

    let mut new_surf = src_surf.clone();
    let mut sel_reader = sel_opt.as_ref().map(SelectionReader::new);

    for py in by0..by1 {
        for px in bx0..bx1 {
            let sa = sel_reader.as_mut().map(|r| r.get(px, py)).unwrap_or(255);
            if sa == 0 {
                continue;
            }
            let lx = i64::from(px - off_x);
            let ly = i64::from(py - off_y);
            let dst = new_surf.get_pixel(lx, ly);
            if alpha_lock && dst[3] == 0 {
                continue;
            }
            let src = sampler.sample(&tile, px, py);
            if src[3] == 0 {
                continue;
            }
            let mut out = blend::composite_pixel_straight(dst, src, op, sa, 255, params.blend_mode);
            if alpha_lock {
                out[3] = dst[3];
            }
            new_surf.set_pixel(lx, ly, out);
        }
    }

    commit_surface_delta(
        doc,
        aid,
        &src_surf,
        new_surf,
        bx0,
        by0,
        bx1,
        by1,
        off_x,
        off_y,
        "Fill Pattern",
    );
    Ok(())
}

/// Flood-fills matching pixels from `(x, y)` with a tiled pattern (Paint Bucket Pattern mode).
#[allow(clippy::too_many_arguments)]
pub fn flood_fill_pattern_doc(
    doc: &mut EditorDocument,
    x: i32,
    y: i32,
    source: &PatternSource,
    params: PatternFillParams,
    tolerance: u8,
    contiguous: bool,
    sample_all_layers: bool,
) -> Result<(), (&'static str, String)> {
    let tile = resolve_pattern_source(source)?;
    let w = doc.canvas_width as i32;
    let h = doc.canvas_height as i32;
    if w <= 0 || h <= 0 || x < 0 || y < 0 || x >= w || y >= h {
        return Err((
            "out_of_bounds",
            "flood fill seed is outside canvas".to_owned(),
        ));
    }
    let op = if params.opacity.is_finite() {
        params.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if op <= 0.0 {
        return Ok(());
    }

    let Some(aid) = doc.active_layer_id else {
        return Err(("no_active_layer", "no active layer".to_owned()));
    };
    let Some(pos) = doc.layers.iter().position(|l| l.meta.id == aid) else {
        return Err(("layer_not_found", "active layer not found".to_owned()));
    };
    if doc.layers[pos].meta.locked {
        return Err(("layer_locked", "cannot fill a locked layer".to_owned()));
    }

    let sel_opt = doc.selection().cloned();
    if let Some(sel) = &sel_opt
        && sel.alpha_at(x, y) == 0
    {
        return Ok(());
    }
    let [bx0, by0, bx1, by1] = sel_opt
        .as_ref()
        .and_then(|s| s.bounds_px())
        .map(|[sx0, sy0, sx1, sy1]| [sx0.max(0), sy0.max(0), sx1.min(w), sy1.min(h)])
        .unwrap_or([0, 0, w, h]);
    if bx1 <= bx0 || by1 <= by0 {
        return Ok(());
    }
    let rw = (bx1 - bx0) as usize;
    let rh = (by1 - by0) as usize;
    let sampler = PatternSampler::new(&params);

    if doc.active_edit_target == LayerEditTarget::Mask {
        let Some(mask) = doc.layers[pos].mask.clone() else {
            return Err(("no_mask", "active layer has no mask".to_owned()));
        };
        let mox = doc.layers[pos].meta.mask_offset_x;
        let moy = doc.layers[pos].meta.mask_offset_y;
        let seed_v = mask.get_alpha(i64::from(x - mox), i64::from(y - moy));
        let mut new_mask = mask.clone();
        let mut sel_reader = sel_opt.as_ref().map(SelectionReader::new);

        let apply_mask_px = |m: &mut TiledMask, px: i32, py: i32, sel_a: u8| {
            let src = sampler.sample(&tile, px, py);
            let eff_a =
                (op * (f32::from(src[3]) / 255.0) * (f32::from(sel_a) / 255.0)).clamp(0.0, 1.0);
            if eff_a <= 0.0 {
                return;
            }
            let fill_v = rgba_luma(src);
            let lx = i64::from(px - mox);
            let ly = i64::from(py - moy);
            let old_v = m.get_alpha(lx, ly);
            let out_v = (f32::from(old_v) * (1.0 - eff_a) + f32::from(fill_v) * eff_a)
                .round()
                .clamp(0.0, 255.0) as u8;
            m.set_alpha(lx, ly, out_v);
        };

        if !contiguous {
            for py in by0..by1 {
                for px in bx0..bx1 {
                    let sa = sel_reader.as_mut().map(|r| r.get(px, py)).unwrap_or(255);
                    if sa == 0 {
                        continue;
                    }
                    let v = mask.get_alpha(i64::from(px - mox), i64::from(py - moy));
                    if (i32::from(v) - i32::from(seed_v)).abs() <= i32::from(tolerance) {
                        apply_mask_px(&mut new_mask, px, py, sa);
                    }
                }
            }
        } else {
            let mut visited = vec![false; rw * rh];
            let mut q = VecDeque::with_capacity(512);
            visited[((y - by0) as usize) * rw + ((x - bx0) as usize)] = true;
            q.push_back((x, y));
            while let Some((cx, cy)) = q.pop_front() {
                let sa = sel_reader.as_mut().map(|r| r.get(cx, cy)).unwrap_or(255);
                apply_mask_px(&mut new_mask, cx, cy, sa);
                for (nx, ny) in [(cx - 1, cy), (cx + 1, cy), (cx, cy - 1), (cx, cy + 1)] {
                    if nx < bx0 || nx >= bx1 || ny < by0 || ny >= by1 {
                        continue;
                    }
                    let idx = ((ny - by0) as usize) * rw + ((nx - bx0) as usize);
                    if visited[idx] {
                        continue;
                    }
                    let nsa = sel_reader.as_mut().map(|r| r.get(nx, ny)).unwrap_or(255);
                    if nsa == 0 {
                        continue;
                    }
                    let v = mask.get_alpha(i64::from(nx - mox), i64::from(ny - moy));
                    if (i32::from(v) - i32::from(seed_v)).abs() <= i32::from(tolerance) {
                        visited[idx] = true;
                        q.push_back((nx, ny));
                    }
                }
            }
        }

        let op_hist = HistoryOp::ReplaceLayerMask {
            layer_id: aid,
            old_mask: Some(mask),
            new_mask: Some(new_mask),
            old_offset_x: mox,
            old_offset_y: moy,
            new_offset_x: mox,
            new_offset_y: moy,
        };
        doc.apply_history_op(&op_hist, true);
        doc.push_history(HistoryRecord::new("Flood Fill Pattern Mask", op_hist, None));
        return Ok(());
    }

    let Some(src_surf) = doc.layers[pos].raster_surface().cloned() else {
        return Err((
            "not_raster_layer",
            "active layer is not a raster layer (rasterize first)".to_owned(),
        ));
    };
    let off_x = doc.layers[pos].meta.offset_x;
    let off_y = doc.layers[pos].meta.offset_y;
    let alpha_lock = doc.layers[pos].meta.alpha_lock;

    let comp_buf: Option<Vec<u8>> = if sample_all_layers {
        let mut buf = vec![0u8; rw * rh * 4];
        doc.composite_rect(bx0, by0, rw as u32, rh as u32, &mut buf);
        Some(buf)
    } else {
        None
    };

    let sample_src = |px: i32, py: i32| -> [u8; 4] {
        if let Some(buf) = &comp_buf {
            let off = (((py - by0) as usize) * rw + ((px - bx0) as usize)) * 4;
            [buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]
        } else {
            src_surf.get_pixel(i64::from(px - off_x), i64::from(py - off_y))
        }
    };

    let seed = sample_src(x, y);
    let mut new_surf = src_surf.clone();
    let mut sel_reader = sel_opt.as_ref().map(SelectionReader::new);

    let apply_px = |surf: &mut TiledSurface, px: i32, py: i32, sel_a: u8| {
        let lx = i64::from(px - off_x);
        let ly = i64::from(py - off_y);
        let dst = surf.get_pixel(lx, ly);
        if alpha_lock && dst[3] == 0 {
            return;
        }
        let src = sampler.sample(&tile, px, py);
        if src[3] == 0 {
            return;
        }
        let mut out = blend::composite_pixel_straight(dst, src, op, sel_a, 255, params.blend_mode);
        if alpha_lock {
            out[3] = dst[3];
        }
        surf.set_pixel(lx, ly, out);
    };

    if !contiguous {
        for py in by0..by1 {
            for px in bx0..bx1 {
                let sa = sel_reader.as_mut().map(|r| r.get(px, py)).unwrap_or(255);
                if sa == 0 {
                    continue;
                }
                if color_within_tolerance(sample_src(px, py), seed, tolerance) {
                    apply_px(&mut new_surf, px, py, sa);
                }
            }
        }
    } else {
        let mut visited = vec![false; rw * rh];
        let mut q = VecDeque::with_capacity(512);
        visited[((y - by0) as usize) * rw + ((x - bx0) as usize)] = true;
        q.push_back((x, y));
        while let Some((cx, cy)) = q.pop_front() {
            let sa = sel_reader.as_mut().map(|r| r.get(cx, cy)).unwrap_or(255);
            apply_px(&mut new_surf, cx, cy, sa);
            for (nx, ny) in [(cx - 1, cy), (cx + 1, cy), (cx, cy - 1), (cx, cy + 1)] {
                if nx < bx0 || nx >= bx1 || ny < by0 || ny >= by1 {
                    continue;
                }
                let idx = ((ny - by0) as usize) * rw + ((nx - bx0) as usize);
                if visited[idx] {
                    continue;
                }
                let nsa = sel_reader.as_mut().map(|r| r.get(nx, ny)).unwrap_or(255);
                if nsa == 0 {
                    continue;
                }
                if color_within_tolerance(sample_src(nx, ny), seed, tolerance) {
                    visited[idx] = true;
                    q.push_back((nx, ny));
                }
            }
        }
    }

    commit_surface_delta(
        doc,
        aid,
        &src_surf,
        new_surf,
        bx0,
        by0,
        bx1,
        by1,
        off_x,
        off_y,
        "Flood Fill Pattern",
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn commit_surface_delta(
    doc: &mut EditorDocument,
    layer_id: editor_protocol::LayerId,
    src_surf: &TiledSurface,
    mut new_surf: TiledSurface,
    bx0: i32,
    by0: i32,
    bx1: i32,
    by1: i32,
    off_x: i32,
    off_y: i32,
    label: &str,
) {
    let lx0 = i64::from(bx0 - off_x);
    let ly0 = i64::from(by0 - off_y);
    let lx1 = i64::from(bx1 - off_x);
    let ly1 = i64::from(by1 - off_y);
    let tx0 = lx0.div_euclid(CPU_TILE_SIZE_I64) as i32;
    let ty0 = ly0.div_euclid(CPU_TILE_SIZE_I64) as i32;
    let tx1 = (lx1 - 1).div_euclid(CPU_TILE_SIZE_I64) as i32;
    let ty1 = (ly1 - 1).div_euclid(CPU_TILE_SIZE_I64) as i32;

    let mut coords = Vec::new();
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            coords.push(TileCoord::new(tx, ty));
        }
    }
    new_surf.trim_transparent_tiles(coords.iter().copied());
    let mut tiles = Vec::new();
    for coord in coords {
        let before = src_surf.get_tile(coord).cloned();
        let after = new_surf.get_tile(coord).cloned();
        let changed = match (&before, &after) {
            (None, None) => false,
            (Some(a), Some(b)) => a.data != b.data,
            _ => true,
        };
        if changed {
            tiles.push((coord, before, after));
        }
    }
    if !tiles.is_empty() {
        let op_hist = HistoryOp::TilePixelDelta { layer_id, tiles };
        doc.apply_history_op(&op_hist, true);
        doc.push_history(HistoryRecord::new(label, op_hist, None));
    }
}

// ───────────────────── Define Pattern (Capture from Document) ─────────────────────

/// Captures a [`PatternTile`] from the document's active selection (or entire canvas if none).
/// Automatically scales down proportionally if either side exceeds `max_side` (e.g. `512`).
pub fn capture_pattern_from_document(
    doc: &EditorDocument,
    sample_all_layers: bool,
    max_side: u32,
) -> Result<PatternTile, (&'static str, String)> {
    let cw = doc.canvas_width as i32;
    let ch = doc.canvas_height as i32;
    if cw <= 0 || ch <= 0 {
        return Err(("empty_canvas", "document canvas is empty".to_owned()));
    }
    let sel_opt = doc.selection().cloned();
    let [bx0, by0, bx1, by1] = sel_opt
        .as_ref()
        .and_then(|s| s.bounds_px())
        .map(|[sx0, sy0, sx1, sy1]| [sx0.max(0), sy0.max(0), sx1.min(cw), sy1.min(ch)])
        .unwrap_or([0, 0, cw, ch]);
    let rw = (bx1 - bx0).max(0) as u32;
    let rh = (by1 - by0).max(0) as u32;
    if rw == 0 || rh == 0 {
        return Err(("empty_region", "pattern capture region is empty".to_owned()));
    }

    let mut raw = vec![0u8; (rw * rh * 4) as usize];
    if sample_all_layers {
        doc.composite_rect(bx0, by0, rw, rh, &mut raw);
    } else {
        let Some(aid) = doc.active_layer_id else {
            return Err(("no_active_layer", "no active layer selected".to_owned()));
        };
        let Some(layer) = doc.layers.iter().find(|l| l.meta.id == aid) else {
            return Err(("layer_not_found", "active layer not found".to_owned()));
        };
        let Some(surf) = layer.raster_surface() else {
            // Fallback to merged composite if active layer is Vector/Text/Group
            doc.composite_rect(bx0, by0, rw, rh, &mut raw);
            return Ok(fit_pattern_tile(
                PatternTile {
                    width: rw,
                    height: rh,
                    rgba: raw,
                },
                max_side,
            ));
        };
        let ox = layer.meta.offset_x;
        let oy = layer.meta.offset_y;
        for dy in 0..rh as i32 {
            let py = by0 + dy;
            for dx in 0..rw as i32 {
                let px = bx0 + dx;
                let c = surf.get_pixel(i64::from(px - ox), i64::from(py - oy));
                let off = ((dy as u32 * rw + dx as u32) * 4) as usize;
                raw[off..off + 4].copy_from_slice(&c);
            }
        }
    }

    // Apply selection mask alpha when a non-rectangular / feathered selection is active
    if let Some(sel) = &sel_opt {
        let mut reader = SelectionReader::new(sel);
        for dy in 0..rh as i32 {
            let py = by0 + dy;
            for dx in 0..rw as i32 {
                let px = bx0 + dx;
                let sa = reader.get(px, py);
                if sa < 255 {
                    let off = ((dy as u32 * rw + dx as u32) * 4) as usize;
                    let a = (u16::from(raw[off + 3]) * u16::from(sa) + 127) / 255;
                    raw[off + 3] = a as u8;
                    if a == 0 {
                        raw[off] = 0;
                        raw[off + 1] = 0;
                        raw[off + 2] = 0;
                    }
                }
            }
        }
    }

    Ok(fit_pattern_tile(
        PatternTile {
            width: rw,
            height: rh,
            rgba: raw,
        },
        max_side,
    ))
}

/// Scales a [`PatternTile`] down proportionally with bilinear filtering if it exceeds `max_side`.
pub fn fit_pattern_tile(tile: PatternTile, max_side: u32) -> PatternTile {
    let cap = max_side.max(16);
    if tile.width <= cap && tile.height <= cap {
        return tile;
    }
    let scale = (f64::from(cap) / f64::from(tile.width.max(tile.height))).min(1.0);
    let nw = ((f64::from(tile.width) * scale).round() as u32).clamp(1, cap);
    let nh = ((f64::from(tile.height) * scale).round() as u32).clamp(1, cap);
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    let sx_ratio = f64::from(tile.width) / f64::from(nw);
    let sy_ratio = f64::from(tile.height) / f64::from(nh);
    let sw = tile.width as usize;
    let sh = tile.height as usize;

    for y in 0..nh {
        let sy = (f64::from(y) + 0.5) * sy_ratio - 0.5;
        let y0 = (sy.floor() as isize).clamp(0, sh as isize - 1) as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = (sy - y0 as f64).clamp(0.0, 1.0) as f32;
        for x in 0..nw {
            let sx = (f64::from(x) + 0.5) * sx_ratio - 0.5;
            let x0 = (sx.floor() as isize).clamp(0, sw as isize - 1) as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = (sx - x0 as f64).clamp(0.0, 1.0) as f32;

            let p00 = &tile.rgba[(y0 * sw + x0) * 4..][..4];
            let p10 = &tile.rgba[(y0 * sw + x1) * 4..][..4];
            let p01 = &tile.rgba[(y1 * sw + x0) * 4..][..4];
            let p11 = &tile.rgba[(y1 * sw + x1) * 4..][..4];
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let off = ((y * nw + x) * 4) as usize;
            for c in 0..4 {
                let v = f32::from(p00[c]) * w00
                    + f32::from(p10[c]) * w10
                    + f32::from(p01[c]) * w01
                    + f32::from(p11[c]) * w11;
                out[off + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    PatternTile {
        width: nw,
        height: nh,
        rgba: out,
    }
}

/// Renders a live preview RGBA buffer of `FillPattern` over the document's active region
/// (capped to `max_preview_side` for smooth interactive slider scrubbing).
pub fn render_fill_pattern_preview(
    doc: &EditorDocument,
    source: &PatternSource,
    params: PatternFillParams,
    max_preview_side: u32,
) -> Result<(u32, u32, Vec<u8>), (&'static str, String)> {
    let tile = resolve_pattern_source(source)?;
    let cw = doc.canvas_width.max(1);
    let ch = doc.canvas_height.max(1);
    let cap = max_preview_side.max(64);
    let scale = if cw.max(ch) > cap {
        f64::from(cap) / f64::from(cw.max(ch))
    } else {
        1.0
    };
    let pw = ((f64::from(cw) * scale).round() as u32).clamp(1, cap);
    let ph = ((f64::from(ch) * scale).round() as u32).clamp(1, cap);

    let mut base = vec![0u8; (pw * ph * 4) as usize];
    if pw == cw && ph == ch {
        doc.composite_rect(0, 0, cw, ch, &mut base);
    } else {
        let mut full = vec![0u8; (cw * ch * 4) as usize];
        doc.composite_rect(0, 0, cw, ch, &mut full);
        let fitted = fit_pattern_tile(
            PatternTile {
                width: cw,
                height: ch,
                rgba: full,
            },
            cap,
        );
        base = fitted.rgba;
    }

    let op = params.opacity.clamp(0.0, 1.0);
    let sampler = PatternSampler::new(&params);
    let sel_opt = doc.selection();
    let mut sel_reader = sel_opt.map(SelectionReader::new);
    let inv_s = 1.0 / scale;

    for y in 0..ph {
        let doc_y = ((f64::from(y) + 0.5) * inv_s).floor() as i32;
        for x in 0..pw {
            let doc_x = ((f64::from(x) + 0.5) * inv_s).floor() as i32;
            let sa = sel_reader
                .as_mut()
                .map(|r| r.get(doc_x, doc_y))
                .unwrap_or(255);
            if sa == 0 {
                continue;
            }
            let src = sampler.sample(&tile, doc_x, doc_y);
            if src[3] == 0 {
                continue;
            }
            let off = ((y * pw + x) * 4) as usize;
            let dst = [base[off], base[off + 1], base[off + 2], base[off + 3]];
            let out = blend::composite_pixel_straight(dst, src, op, sa, 255, params.blend_mode);
            base[off..off + 4].copy_from_slice(&out);
        }
    }

    Ok((pw, ph, base))
}
