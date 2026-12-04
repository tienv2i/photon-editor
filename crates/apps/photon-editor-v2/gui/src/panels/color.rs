use comp_egui_kit::active_palette;
use editor_protocol::{EditorCommand, EditorState};
use egui::{
    Color32, Mesh, Pos2, Rect, RichText, Sense, Shape, Slider, Stroke, StrokeKind, TextEdit, Ui,
    Vec2, epaint::Vertex,
};

use crate::icons::{PatchyIcon, patchy_icon_button};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColorPanelMode {
    #[default]
    Hsv,
    Rgb,
}

/// Persistent UI state for the Patchy-style Color panel (preserves Hue across grayscale edits).
pub struct ColorPanelState {
    pub hex_buf: String,
    pub editing_bg: bool,
    pub mode: ColorPanelMode,
    hue: f32,
    sat: f32,
    val: f32,
    last_synced_rgb: [u8; 3],
}

impl Default for ColorPanelState {
    fn default() -> Self {
        Self {
            hex_buf: "#000000".to_owned(),
            editing_bg: false,
            mode: ColorPanelMode::Hsv,
            hue: 0.0,
            sat: 0.0,
            val: 0.0,
            last_synced_rgb: [0, 0, 0],
        }
    }
}

impl ColorPanelState {
    fn sync_from_rgb(&mut self, rgb: [u8; 3]) {
        if self.last_synced_rgb != rgb {
            let (h, s, v) = rgb_to_hsv(rgb);
            // Keep existing hue when picking black/white/gray (Patchy/Photoshop rule).
            if s > 0.001 && v > 0.001 {
                self.hue = h;
            }
            self.sat = s;
            self.val = v;
            self.last_synced_rgb = rgb;
        }
    }
}

pub fn show_color_panel(
    ui: &mut Ui,
    state: &EditorState,
    panel: &mut ColorPanelState,
    commands: &mut Vec<EditorCommand>,
) {
    let palette = active_palette(ui.ctx());
    let active_rgba = if panel.editing_bg {
        state.bg_color
    } else {
        state.fg_color
    };
    let active_rgb = [active_rgba[0], active_rgba[1], active_rgba[2]];
    panel.sync_from_rgb(active_rgb);

    // Top row: FG/BG swatches + Swap + HSV/RGB mode + Hex field
    ui.horizontal(|ui| {
        for (is_bg, rgba, tip) in [
            (false, state.fg_color, "Foreground Color"),
            (true, state.bg_color, "Background Color"),
        ] {
            let selected = panel.editing_bg == is_bg;
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            let resp = resp.on_hover_text(tip);
            ui.painter().rect_filled(
                rect,
                0,
                Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]),
            );
            ui.painter().rect_stroke(
                rect,
                0,
                (
                    if selected { 2.0 } else { 1.0 },
                    if selected {
                        palette.accent
                    } else {
                        palette.border_strong
                    },
                ),
                StrokeKind::Inside,
            );
            if resp.clicked() {
                panel.editing_bg = is_bg;
                panel.hex_buf = format_hex(rgba);
            }
        }

        if patchy_icon_button(
            ui,
            PatchyIcon::SwapColors,
            false,
            true,
            "Swap Colors (X)",
            22.0,
        )
        .clicked()
        {
            commands.push(EditorCommand::SwapColors);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let expected_hex = format_hex(active_rgba);
            let hex_id = ui.scope_id().with("v2_color_hex");
            if !ui.ctx().memory(|m| m.has_focus(hex_id)) && panel.hex_buf != expected_hex {
                panel.hex_buf = expected_hex;
            }
            let resp = ui.add_sized(
                [72.0, 22.0],
                TextEdit::singleline(&mut panel.hex_buf)
                    .id(hex_id)
                    .hint_text("#RRGGBB"),
            );
            let commit = (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || (resp.changed() && panel.hex_buf.trim().len() == 7);
            if commit && let Some(rgb) = parse_hex(&panel.hex_buf) {
                emit_color(panel, rgb, commands);
            }

            if ui
                .selectable_label(
                    panel.mode == ColorPanelMode::Rgb,
                    RichText::new("RGB").size(10.5),
                )
                .clicked()
            {
                panel.mode = ColorPanelMode::Rgb;
            }
            if ui
                .selectable_label(
                    panel.mode == ColorPanelMode::Hsv,
                    RichText::new("HSV").size(10.5),
                )
                .clicked()
            {
                panel.mode = ColorPanelMode::Hsv;
            }
        });
    });

    ui.add_space(6.0);

    match panel.mode {
        ColorPanelMode::Hsv => {
            let total_w = ui.available_width().max(120.0);
            let hue_w = 16.0;
            let gap = 8.0;
            let sv_w = (total_w - hue_w - gap).max(80.0);
            let picker_h = 116.0;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;

                // 2D Saturation / Value square
                let (sv_rect, sv_resp) =
                    ui.allocate_exact_size(Vec2::new(sv_w, picker_h), Sense::click_and_drag());
                paint_sv_square(ui.painter(), sv_rect, panel.hue, palette.border_strong);

                if (sv_resp.dragged() || sv_resp.clicked())
                    && let Some(pos) = sv_resp.interact_pointer_pos()
                {
                    panel.sat = ((pos.x - sv_rect.left()) / sv_rect.width()).clamp(0.0, 1.0);
                    panel.val = (1.0 - (pos.y - sv_rect.top()) / sv_rect.height()).clamp(0.0, 1.0);
                    let rgb = hsv_to_rgb(panel.hue, panel.sat, panel.val);
                    emit_color(panel, rgb, commands);
                }

                let marker = Pos2::new(
                    sv_rect.left() + panel.sat * sv_rect.width(),
                    sv_rect.top() + (1.0 - panel.val) * sv_rect.height(),
                );
                ui.painter()
                    .circle_stroke(marker, 5.5, Stroke::new(2.0, Color32::BLACK));
                ui.painter()
                    .circle_stroke(marker, 4.5, Stroke::new(1.2, Color32::WHITE));

                // Vertical Hue rainbow bar
                let (hue_rect, hue_resp) =
                    ui.allocate_exact_size(Vec2::new(hue_w, picker_h), Sense::click_and_drag());
                paint_hue_bar(ui.painter(), hue_rect, palette.border_strong);

                if (hue_resp.dragged() || hue_resp.clicked())
                    && let Some(pos) = hue_resp.interact_pointer_pos()
                {
                    panel.hue =
                        (((pos.y - hue_rect.top()) / hue_rect.height()).clamp(0.0, 1.0)) * 360.0;
                    let rgb = hsv_to_rgb(panel.hue, panel.sat, panel.val);
                    emit_color(panel, rgb, commands);
                }

                let hy = hue_rect.top() + (panel.hue / 360.0).clamp(0.0, 1.0) * hue_rect.height();
                let h_bar = Rect::from_min_max(
                    Pos2::new(hue_rect.left() - 1.0, hy - 2.0),
                    Pos2::new(hue_rect.right() + 1.0, hy + 2.0),
                );
                ui.painter().rect_stroke(
                    h_bar,
                    0,
                    Stroke::new(1.5, Color32::BLACK),
                    StrokeKind::Outside,
                );
                ui.painter().rect_stroke(
                    h_bar,
                    0,
                    Stroke::new(1.0, Color32::WHITE),
                    StrokeKind::Inside,
                );
            });
        }
        ColorPanelMode::Rgb => {
            let mut rgb = active_rgb;
            let mut changed = false;
            for (idx, label) in [(0, "R"), (1, "G"), (2, "B")] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [14.0, 18.0],
                        egui::Label::new(
                            RichText::new(label)
                                .size(11.0)
                                .color(palette.text_secondary),
                        ),
                    );
                    let slider_w = (ui.available_width() - 4.0).max(60.0);
                    ui.spacing_mut().slider_width = (slider_w - 46.0).max(40.0);
                    if ui.add(Slider::new(&mut rgb[idx], 0..=255)).changed() {
                        changed = true;
                    }
                });
            }
            if changed {
                emit_color(panel, rgb, commands);
            }
        }
    }
}

fn emit_color(panel: &mut ColorPanelState, rgb: [u8; 3], commands: &mut Vec<EditorCommand>) {
    let next = [rgb[0], rgb[1], rgb[2], 255];
    panel.last_synced_rgb = rgb;
    panel.hex_buf = format_hex(next);
    commands.push(if panel.editing_bg {
        EditorCommand::SetBackgroundColor { rgba: next }
    } else {
        EditorCommand::SetForegroundColor { rgba: next }
    });
}

fn paint_sv_square(painter: &egui::Painter, rect: Rect, hue: f32, border: Color32) {
    let pure = hsv_to_rgb(hue, 1.0, 1.0);
    let pure_col = Color32::from_rgb(pure[0], pure[1], pure[2]);

    // Horizontal white -> pure hue mesh
    let mut mesh = Mesh::default();
    let cols = 16;
    let rows = 16;
    for r in 0..=rows {
        let v = 1.0 - (r as f32 / rows as f32);
        let y = rect.top() + (r as f32 / rows as f32) * rect.height();
        for c in 0..=cols {
            let s = c as f32 / cols as f32;
            let x = rect.left() + s * rect.width();
            let red = ((1.0 - s) * 255.0 + s * f32::from(pure_col.r())) * v;
            let green = ((1.0 - s) * 255.0 + s * f32::from(pure_col.g())) * v;
            let blue = ((1.0 - s) * 255.0 + s * f32::from(pure_col.b())) * v;
            mesh.vertices.push(Vertex {
                pos: Pos2::new(x, y),
                uv: Pos2::ZERO,
                color: Color32::from_rgb(
                    red.round() as u8,
                    green.round() as u8,
                    blue.round() as u8,
                ),
            });
        }
    }
    let stride = (cols + 1) as u32;
    for r in 0..rows as u32 {
        for c in 0..cols as u32 {
            let tl = r * stride + c;
            let tr = tl + 1;
            let bl = tl + stride;
            let br = bl + 1;
            mesh.indices.extend_from_slice(&[tl, tr, bl, tr, br, bl]);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(rect, 0, (1.0, border), StrokeKind::Inside);
}

fn paint_hue_bar(painter: &egui::Painter, rect: Rect, border: Color32) {
    let stops = [
        Color32::from_rgb(255, 0, 0),
        Color32::from_rgb(255, 255, 0),
        Color32::from_rgb(0, 255, 0),
        Color32::from_rgb(0, 255, 255),
        Color32::from_rgb(0, 0, 255),
        Color32::from_rgb(255, 0, 255),
        Color32::from_rgb(255, 0, 0),
    ];
    let mut mesh = Mesh::default();
    let segs = stops.len() - 1;
    for (i, &col) in stops.iter().enumerate() {
        let y = rect.top() + (i as f32 / segs as f32) * rect.height();
        mesh.vertices.push(Vertex {
            pos: Pos2::new(rect.left(), y),
            uv: Pos2::ZERO,
            color: col,
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(rect.right(), y),
            uv: Pos2::ZERO,
            color: col,
        });
    }
    for i in 0..segs as u32 {
        let tl = i * 2;
        let tr = tl + 1;
        let bl = tl + 2;
        let br = tl + 3;
        mesh.indices.extend_from_slice(&[tl, tr, bl, tr, br, bl]);
    }
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(rect, 0, (1.0, border), StrokeKind::Inside);
}

fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() < 1e-6 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    let s = if max < 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h as u32 {
        0..60 => (c, x, 0.0),
        60..120 => (x, c, 0.0),
        120..180 => (0.0, c, x),
        180..240 => (0.0, x, c),
        240..300 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn format_hex(rgba: [u8; 4]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2])
}

fn parse_hex(input: &str) -> Option<[u8; 3]> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}
