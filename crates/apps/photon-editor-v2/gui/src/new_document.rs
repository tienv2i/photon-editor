use std::path::PathBuf;

use comp_egui_kit::{
    ButtonVariant, ColorPresetOption, DesignTokens, DialogAction, DialogFooterButton,
    DialogFooterSpec, active_palette, color_picker_dialog, preset_color_dropdown, setting_row,
    sharp_modal_dialog,
};
use editor_protocol::EditorCommand;

use crate::icons::{PatchyIcon, patchy_icon_button};
use egui::{
    Align, Align2, ComboBox, DragValue, FontId, Rect, Sense, StrokeKind, TextEdit, Ui, Vec2,
};
use serde::{Deserialize, Serialize};

const MAX_SIDE: u32 = 16_384;
const MAX_RECENT: usize = 6;
const MAX_SAVED: usize = 64;
const BACKGROUNDS: [ColorPresetOption<'static>; 4] = [
    ColorPresetOption {
        label: "Transparent",
        swatch_rgb: None,
        is_checkerboard: true,
        is_custom: false,
    },
    ColorPresetOption {
        label: "White",
        swatch_rgb: Some([255; 3]),
        is_checkerboard: false,
        is_custom: false,
    },
    ColorPresetOption {
        label: "Black",
        swatch_rgb: Some([0; 3]),
        is_checkerboard: false,
        is_custom: false,
    },
    ColorPresetOption {
        label: "Custom…",
        swatch_rgb: None,
        is_checkerboard: false,
        is_custom: true,
    },
];

type Template = (&'static str, u32, u32);
const GROUPS: [(&str, &[Template]); 7] = [
    (
        "Screen",
        &[
            ("Default", 1024, 768),
            ("HD 720p", 1280, 720),
            ("Full HD 1080p", 1920, 1080),
            ("QHD 1440p", 2560, 1440),
            ("4K UHD", 3840, 2160),
            ("8K UHD", 7680, 4320),
            ("Ultrawide", 3440, 1440),
            ("Cinema 4K", 4096, 2160),
            ("Laptop", 1366, 768),
            ("Square", 2048, 2048),
        ],
    ),
    (
        "Mobile",
        &[
            ("iPhone 16", 1179, 2556),
            ("iPhone 16 Pro", 1206, 2622),
            ("iPhone 16 Pro Max", 1320, 2868),
            ("iPhone SE", 750, 1334),
            ("Android HD", 720, 1280),
            ("Android FHD", 1080, 1920),
            ("Android Phone", 1080, 2400),
            ("Android WQHD", 1440, 2560),
            ("Android QHD+", 1440, 3120),
            ("iPad 11-inch", 1640, 2360),
            ("iPad Pro 13-inch", 2064, 2752),
            ("Android Tablet", 1600, 2560),
        ],
    ),
    (
        "Social",
        &[
            ("Social Post", 1080, 1080),
            ("Portrait Post", 1080, 1350),
            ("Social Story", 1080, 1920),
            ("YouTube Thumbnail", 1280, 720),
            ("YouTube Banner", 2560, 1440),
            ("Facebook Cover", 851, 315),
            ("X Header", 1500, 500),
            ("X Post", 1600, 900),
            ("LinkedIn Banner", 1584, 396),
            ("Pinterest Pin", 1000, 1500),
            ("Profile Picture", 400, 400),
        ],
    ),
    (
        "Web",
        &[
            ("Web Page", 1440, 900),
            ("Link Preview", 1200, 630),
            ("Email Header", 600, 200),
            ("Medium Rectangle", 300, 250),
            ("Large Rectangle", 336, 280),
            ("Leaderboard", 728, 90),
            ("Billboard", 970, 250),
            ("Half Page", 300, 600),
            ("Skyscraper", 160, 600),
            ("Mobile Banner", 320, 50),
        ],
    ),
    (
        "Print",
        &[
            ("A6", 1240, 1748),
            ("A5", 1748, 2480),
            ("A4", 2480, 3508),
            ("A3", 3508, 4961),
            ("A3+", 3886, 5705),
            ("A2", 4961, 7016),
            ("US Letter", 2550, 3300),
            ("US Legal", 2550, 4200),
            ("Tabloid", 3300, 5100),
            ("US Business Card", 1050, 600),
            ("EU Business Card", 1004, 650),
            ("Poster 18×24", 5400, 7200),
        ],
    ),
    (
        "Photo",
        &[
            ("4×6 in", 1200, 1800),
            ("5×7 in", 1500, 2100),
            ("8×10 in", 2400, 3000),
            ("11×14 in", 3300, 4200),
            ("8×8 in", 2400, 2400),
            ("10×15 cm", 1181, 1772),
            ("13×18 cm", 1535, 2126),
            ("Photo 3:2", 3000, 2000),
        ],
    ),
    (
        "Icons",
        &[
            ("App Icon", 1024, 1024),
            ("Store Icon", 512, 512),
            ("Desktop Icon", 256, 256),
            ("Favicon", 32, 32),
            ("Pixel Art 16", 16, 16),
            ("Pixel Art 32", 32, 32),
            ("Pixel Art 64", 64, 64),
            ("Texture 1K", 1024, 1024),
            ("Texture 2K", 2048, 2048),
            ("Texture 4K", 4096, 4096),
            ("Game Store Header", 920, 430),
        ],
    ),
];

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Unit {
    #[default]
    Pixels,
    Inches,
    Centimeters,
    Millimeters,
}

impl Unit {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Pixels, "Pixels"),
        (Self::Inches, "Inches"),
        (Self::Centimeters, "Centimeters"),
        (Self::Millimeters, "Millimeters"),
    ];

    fn pixels_per_unit(self, ppi: u32) -> f64 {
        match self {
            Self::Pixels => 1.0,
            Self::Inches => f64::from(ppi),
            Self::Centimeters => f64::from(ppi) / 2.54,
            Self::Millimeters => f64::from(ppi) / 25.4,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Preset {
    name: String,
    dimensions: [u32; 2],
    unit: Unit,
    ppi: u32,
    background: Option<[u8; 3]>,
}

impl Preset {
    fn matches(&self, query: &str, category: &str) -> bool {
        let [w, h] = self.dimensions;
        let text = format!("{} {category} {w}x{h} {w} {h}", self.name).to_lowercase();
        query.split_whitespace().all(|term| text.contains(term))
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct PresetLibrary {
    recent: Vec<Preset>,
    saved: Vec<Preset>,
}

pub struct NewDocumentDialog {
    open: bool,
    draft: Preset,
    accepted: Preset,
    picker: bool,
    custom: [u8; 3],
    category: usize,
    search: String,
    library_path: PathBuf,
    library: PresetLibrary,
    error: Option<String>,
}

impl NewDocumentDialog {
    pub fn new(width: u32, height: u32, library_path: PathBuf) -> Self {
        let fallback = Preset {
            name: String::new(),
            dimensions: [width, height],
            unit: Unit::Pixels,
            ppi: 96,
            background: None,
        };
        let mut library: PresetLibrary = std::fs::read(&library_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        for entries in [&mut library.recent, &mut library.saved] {
            entries.retain(|preset| {
                preset.dimensions.iter().all(|d| (1..=MAX_SIDE).contains(d))
                    && (1..=2400).contains(&preset.ppi)
            });
        }
        library.recent.truncate(MAX_RECENT);
        library.saved.truncate(MAX_SAVED);
        let mut draft = library.recent.first().cloned().unwrap_or(fallback);
        draft.name.clear();
        Self {
            open: false,
            accepted: draft.clone(),
            draft,
            picker: false,
            custom: [255; 3],
            category: 0,
            search: String::new(),
            library_path,
            library,
            error: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        if !self.open {
            self.draft = self.accepted.clone();
            self.draft.name.clear();
            self.search.clear();
            self.error = None;
            self.open = true;
        }
    }

    fn save_library(&mut self, next: PresetLibrary) {
        match fw_storage::write_json_atomically(&next, &self.library_path) {
            Ok(()) => {
                self.library = next;
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Could not save presets: {error}")),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<EditorCommand> {
        if !self.open {
            return None;
        }
        let picker_was_open = self.picker;
        if color_picker_dialog(ctx, "v2-new-background", &mut self.picker, &mut self.custom).applied
        {
            self.draft.background = Some(self.custom);
        }
        let footer = self.footer_spec(picker_was_open);
        let mut open = self.open;
        let outcome = sharp_modal_dialog(
            ctx,
            "v2-new-document",
            "New Document",
            720.0,
            516.0,
            &mut open,
            &footer,
            |ui| self.render_body(ui, ctx, picker_was_open),
        );
        self.open = open;
        let outcome = outcome?;
        self.handle_outcome(ctx, picker_was_open, outcome.body, outcome.action)
    }

    fn footer_spec(&self, picker_was_open: bool) -> DialogFooterSpec<'static> {
        DialogFooterSpec::custom(
            vec![
                DialogFooterButton::new(
                    DialogAction::Extra(0),
                    "Save Preset",
                    ButtonVariant::Secondary,
                )
                .with_enabled(!picker_was_open && self.library.saved.len() < MAX_SAVED),
            ],
            vec![
                DialogFooterButton::new(DialogAction::Ok, "Create", ButtonVariant::Primary)
                    .with_enabled(!picker_was_open),
                DialogFooterButton::new(DialogAction::Cancel, "Cancel", ButtonVariant::Secondary)
                    .with_enabled(!picker_was_open),
            ],
        )
    }

    fn render_body(&mut self, ui: &mut Ui, ctx: &egui::Context, picker_was_open: bool) -> bool {
        let mut create_from_card = false;
        ui.add_enabled_ui(!picker_was_open, |ui| {
            let search = ui.add_sized(
                [ui.available_width(), DesignTokens::CONTROL_HEIGHT],
                TextEdit::singleline(&mut self.search).hint_text("Search all templates"),
            );
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
                search.request_focus();
            }
            let choose_search_result = (search.has_focus() || search.lost_focus())
                && !self.search.trim().is_empty()
                && ctx
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            ui.horizontal_wrapped(|ui| {
                for (index, label) in GROUPS
                    .iter()
                    .map(|(name, _)| *name)
                    .chain(["Saved"])
                    .enumerate()
                {
                    if ui
                        .selectable_label(index == self.category && self.search.is_empty(), label)
                        .clicked()
                    {
                        self.category = index;
                        self.search.clear();
                    }
                }
            });
            ui.separator();
            ui.columns(2, |columns| {
                create_from_card = self.templates(&mut columns[0], choose_search_result);
                self.details(&mut columns[1]);
            });
        });
        create_from_card
    }

    fn handle_outcome(
        &mut self,
        ctx: &egui::Context,
        picker_was_open: bool,
        create_from_card: bool,
        action: Option<DialogAction>,
    ) -> Option<EditorCommand> {
        if action == Some(DialogAction::Extra(0)) {
            let mut next = self.library.clone();
            let mut saved = self.draft.clone();
            if saved.name.trim().is_empty() {
                saved.name = format!("{} × {}", saved.dimensions[0], saved.dimensions[1]);
            }
            if !next.saved.contains(&saved) {
                next.saved.insert(0, saved);
                self.save_library(next);
            }
            self.category = GROUPS.len();
            self.search.clear();
        }
        let submit = !picker_was_open
            && !self.picker
            && self.open
            && (create_from_card
                || action == Some(DialogAction::Ok)
                || ctx
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)));
        if action == Some(DialogAction::Cancel) || submit {
            self.open = false;
        }
        submit.then(|| {
            let mut next = self.library.clone();
            let mut recent = self.draft.clone();
            recent.name = format!("{} × {}", recent.dimensions[0], recent.dimensions[1]);
            next.recent.retain(|preset| preset != &recent);
            next.recent.insert(0, recent);
            next.recent.truncate(MAX_RECENT);
            self.save_library(next);
            self.accepted = self.draft.clone();
            let title =
                (!self.draft.name.trim().is_empty()).then(|| self.draft.name.trim().to_owned());
            let [width, height] = self.draft.dimensions;
            match self.draft.background {
                Some(background) => EditorCommand::NewDocumentWithBackground {
                    title,
                    width,
                    height,
                    background,
                },
                None => EditorCommand::NewDocument {
                    title,
                    width,
                    height,
                },
            }
        })
    }

    fn templates(&mut self, ui: &mut Ui, choose_search_result: bool) -> bool {
        let query = self.search.trim().to_lowercase().replace('×', "x");
        let mut create = false;
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("new-presets")
            .max_height(300.0)
            .show(ui, |ui| {
                if query.is_empty() && !self.library.recent.is_empty() {
                    ui.strong("Recent");
                    let recent = self.library.recent.clone();
                    ui.horizontal(|ui| {
                        for (index, preset) in recent.iter().take(3).enumerate() {
                            let label = if index == 0 {
                                "Last Used"
                            } else {
                                &preset.name
                            };
                            let response =
                                card(ui, preset, label, self.selected(preset), 1.0 / 3.0);
                            if response.clicked() {
                                self.apply(preset);
                            }
                            create |= response.double_clicked();
                        }
                    });
                    ui.separator();
                }
                ui.strong(if !query.is_empty() {
                    "Search Results"
                } else if self.category == GROUPS.len() {
                    "Saved"
                } else {
                    GROUPS[self.category].0
                });
                let mut entries = Vec::new();
                for (index, (category, choices)) in GROUPS.iter().enumerate() {
                    if query.is_empty() && self.category != index {
                        continue;
                    }
                    let (unit, ppi) = if matches!(*category, "Print" | "Photo") {
                        (Unit::Inches, 300)
                    } else {
                        (Unit::Pixels, 96)
                    };
                    entries.extend(choices.iter().filter_map(|&(name, width, height)| {
                        let preset = Preset {
                            name: name.to_owned(),
                            dimensions: [width, height],
                            unit,
                            ppi,
                            background: None,
                        };
                        preset.matches(&query, category).then_some((preset, None))
                    }));
                }
                if !query.is_empty() || self.category == GROUPS.len() {
                    entries.extend(
                        self.library
                            .saved
                            .iter()
                            .enumerate()
                            .filter(|(_, preset)| preset.matches(&query, "Saved"))
                            .map(|(index, preset)| (preset.clone(), Some(index))),
                    );
                }
                if entries.is_empty() {
                    ui.label(if query.is_empty() {
                        "No saved presets"
                    } else {
                        "No matching templates"
                    });
                }
                if choose_search_result && let Some((preset, _)) = entries.first() {
                    self.apply(preset);
                }
                for row in entries.chunks(3) {
                    ui.horizontal(|ui| {
                        for (preset, saved) in row {
                            let response =
                                card(ui, preset, &preset.name, self.selected(preset), 1.0 / 3.0);
                            if response.clicked() {
                                self.apply(preset);
                            }
                            create |= response.double_clicked();
                            if let Some(index) = saved {
                                response.context_menu(|ui| {
                                    crate::menus::apply_menu_popup_style(ui);
                                    if ui.button("Delete Preset").clicked() {
                                        remove = Some(*index);
                                        ui.close();
                                    }
                                });
                            }
                        }
                    });
                }
            });
        if let Some(index) = remove {
            let mut next = self.library.clone();
            next.saved.remove(index);
            self.save_library(next);
        }
        create
    }

    fn apply(&mut self, preset: &Preset) {
        let name = std::mem::take(&mut self.draft.name);
        self.draft = preset.clone();
        self.draft.name = name;
    }

    fn selected(&self, preset: &Preset) -> bool {
        self.draft.dimensions == preset.dimensions
            && self.draft.background == preset.background
            && self.draft.ppi == preset.ppi
            && self.draft.unit == preset.unit
    }

    fn details(&mut self, ui: &mut Ui) {
        setting_row(ui, "Name", |ui, width| {
            ui.add_sized(
                [width, DesignTokens::CONTROL_HEIGHT],
                TextEdit::singleline(&mut self.draft.name).hint_text("Untitled"),
            );
        });
        let scale = self.draft.unit.pixels_per_unit(self.draft.ppi);
        for (index, label) in ["Width", "Height"].into_iter().enumerate() {
            setting_row(ui, label, |ui, width| {
                ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                    let mut value = f64::from(self.draft.dimensions[index]) / scale;
                    let field = DragValue::new(&mut value)
                        .range(1.0 / scale..=f64::from(MAX_SIDE) / scale)
                        .speed(1.0 / scale)
                        .max_decimals(if self.draft.unit == Unit::Pixels {
                            0
                        } else {
                            3
                        });
                    if ui
                        .add_sized([width - 32.0, DesignTokens::CONTROL_HEIGHT], field)
                        .changed()
                    {
                        self.draft.dimensions[index] = (value * scale).round() as u32;
                    }
                    if index == 1
                        && patchy_icon_button(
                            ui,
                            PatchyIcon::SwapDimensions,
                            false,
                            true,
                            "Swap width and height",
                            26.0,
                        )
                        .clicked()
                    {
                        self.draft.dimensions.swap(0, 1);
                    }
                });
            });
        }
        setting_row(ui, "Units", |ui, width| {
            let label = Unit::ALL
                .iter()
                .find(|(unit, _)| *unit == self.draft.unit)
                .map_or("Pixels", |(_, label)| *label);
            ComboBox::from_id_salt("new-units")
                .width(width)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (unit, label) in Unit::ALL {
                        ui.selectable_value(&mut self.draft.unit, unit, label);
                    }
                });
        });
        setting_row(ui, "Size conversion", |ui, width| {
            let old_ppi = self.draft.ppi;
            let updated = ui
                .add_sized(
                    [width, DesignTokens::CONTROL_HEIGHT],
                    DragValue::new(&mut self.draft.ppi)
                        .range(1..=2400)
                        .suffix(" px/in"),
                )
                .on_hover_text("Converts physical dimensions to pixels for this document");
            if updated.changed() && self.draft.unit != Unit::Pixels {
                let ratio = f64::from(self.draft.ppi) / f64::from(old_ppi);
                for dimension in &mut self.draft.dimensions {
                    *dimension = (f64::from(*dimension) * ratio)
                        .round()
                        .clamp(1.0, f64::from(MAX_SIDE)) as u32;
                }
            }
        });
        setting_row(ui, "Background", |ui, width| {
            let selection = match self.draft.background {
                None => 0,
                Some([255, 255, 255]) => 1,
                Some([0, 0, 0]) => 2,
                Some(_) => 3,
            };
            if selection == 3 && !self.picker {
                self.custom = self.draft.background.unwrap_or([255; 3]);
            }
            let outcome = preset_color_dropdown(
                ui,
                "v2-new-color",
                &BACKGROUNDS,
                selection,
                self.custom,
                width,
            );
            if let Some(index) = outcome.selected_index {
                self.draft.background = BACKGROUNDS[index].swatch_rgb;
            }
            self.picker |= outcome.open_custom_picker;
        });
        setting_row(ui, "Color format", |ui, _| {
            ui.label("RGB · 8 bits/channel");
        });
        let [width, height] = self.draft.dimensions;
        ui.separator();
        ui.label(format!(
            "{width} × {height} px  ·  {:.2} MP",
            f64::from(width) * f64::from(height) / 1_000_000.0
        ));
        if let Some(error) = &self.error {
            ui.colored_label(active_palette(ui.ctx()).danger, error);
        }
    }
}

fn card(
    ui: &mut Ui,
    preset: &Preset,
    label: &str,
    selected: bool,
    fraction: f32,
) -> egui::Response {
    let palette = active_palette(ui.ctx());
    let width = (ui.max_rect().width() * fraction - ui.spacing().item_spacing.x).max(60.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 74.0), Sense::click());
    let fill = if selected {
        palette.bg_selected
    } else if response.hovered() {
        palette.bg_hover
    } else {
        palette.bg_elevated
    };
    let border = if selected {
        palette.accent
    } else {
        palette.border
    };
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0, fill);
    painter.rect_stroke(rect, 0, (1.0, border), StrokeKind::Inside);
    let [w, h] = preset.dimensions;
    let ratio = Vec2::new(w as f32, h as f32);
    let shape = (ratio * (24.0 / ratio.max_elem())).max(Vec2::splat(3.0));
    painter.rect_stroke(
        Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 19.0), shape),
        0,
        (1.0, palette.text_secondary),
        StrokeKind::Inside,
    );
    for (offset, text, size, color) in [
        (36.0, label.to_owned(), 11.0, palette.text_primary),
        (53.0, format!("{w} × {h}"), 10.0, palette.text_secondary),
    ] {
        let galley = painter.layout(text, FontId::proportional(size), color, f32::INFINITY);
        let anchor = egui::pos2(rect.center().x, rect.top() + offset);
        if galley.size().x <= rect.width() - 6.0 {
            painter.galley(
                Align2::CENTER_TOP.anchor_size(anchor, galley.size()).min,
                galley,
                color,
            );
        } else {
            painter.galley(egui::pos2(rect.left() + 4.0, anchor.y), galley, color);
        }
    }
    response.on_hover_text(format!("{label} · {w} × {h} px"))
}
