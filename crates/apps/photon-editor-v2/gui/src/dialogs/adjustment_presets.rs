use editor_protocol::{AdjustmentSpec, CurvePoint, GradientMapStop, LevelsChannelSpec};

pub struct NamedAdjustmentPreset {
    pub name: &'static str,
    pub build: fn() -> AdjustmentSpec,
}

pub struct PhotoFilterPreset {
    pub name: &'static str,
    pub color: [u8; 3],
}

pub struct GradientMapPreset {
    pub name: &'static str,
    pub stops: &'static [(f32, [u8; 3])],
}

pub struct ColorLookupPreset {
    pub id: &'static str,
    pub name: &'static str,
}

pub const PHOTO_FILTER_PRESETS: &[PhotoFilterPreset] = &[
    PhotoFilterPreset {
        name: "Warming Filter (85)",
        color: [236, 138, 0],
    },
    PhotoFilterPreset {
        name: "Warming Filter (LBA)",
        color: [250, 150, 0],
    },
    PhotoFilterPreset {
        name: "Warming Filter (81)",
        color: [235, 177, 19],
    },
    PhotoFilterPreset {
        name: "Cooling Filter (80)",
        color: [0, 109, 255],
    },
    PhotoFilterPreset {
        name: "Cooling Filter (LBB)",
        color: [0, 93, 255],
    },
    PhotoFilterPreset {
        name: "Cooling Filter (82)",
        color: [0, 181, 255],
    },
    PhotoFilterPreset {
        name: "Red",
        color: [234, 26, 26],
    },
    PhotoFilterPreset {
        name: "Orange",
        color: [243, 132, 23],
    },
    PhotoFilterPreset {
        name: "Yellow",
        color: [249, 227, 28],
    },
    PhotoFilterPreset {
        name: "Green",
        color: [25, 201, 25],
    },
    PhotoFilterPreset {
        name: "Cyan",
        color: [29, 203, 234],
    },
    PhotoFilterPreset {
        name: "Blue",
        color: [29, 53, 234],
    },
    PhotoFilterPreset {
        name: "Violet",
        color: [155, 29, 234],
    },
    PhotoFilterPreset {
        name: "Magenta",
        color: [227, 24, 227],
    },
    PhotoFilterPreset {
        name: "Sepia",
        color: [172, 122, 51],
    },
    PhotoFilterPreset {
        name: "Deep Emerald",
        color: [0, 141, 0],
    },
    PhotoFilterPreset {
        name: "Underwater",
        color: [0, 194, 177],
    },
];

pub const GRADIENT_MAP_PRESETS: &[GradientMapPreset] = &[
    GradientMapPreset {
        name: "Black to White",
        stops: &[(0.0, [0, 0, 0]), (1.0, [255, 255, 255])],
    },
    GradientMapPreset {
        name: "Violet to Orange",
        stops: &[(0.0, [41, 10, 89]), (1.0, [255, 124, 0])],
    },
    GradientMapPreset {
        name: "Blue to Yellow",
        stops: &[
            (0.0, [14, 34, 96]),
            (0.5, [60, 130, 190]),
            (1.0, [252, 232, 118]),
        ],
    },
    GradientMapPreset {
        name: "Cyanotype",
        stops: &[
            (0.0, [9, 25, 58]),
            (0.55, [48, 108, 158]),
            (1.0, [238, 244, 248]),
        ],
    },
    GradientMapPreset {
        name: "Gold & Shadow",
        stops: &[
            (0.0, [18, 12, 8]),
            (0.45, [138, 92, 34]),
            (0.82, [234, 194, 102]),
            (1.0, [255, 248, 224]),
        ],
    },
    GradientMapPreset {
        name: "Thermal Heat",
        stops: &[
            (0.0, [16, 8, 64]),
            (0.35, [168, 24, 92]),
            (0.7, [246, 132, 20]),
            (1.0, [255, 252, 190]),
        ],
    },
    GradientMapPreset {
        name: "Sunset Duotone",
        stops: &[
            (0.0, [34, 18, 68]),
            (0.5, [206, 68, 98]),
            (1.0, [255, 212, 136]),
        ],
    },
    GradientMapPreset {
        name: "Cyberpunk Neon",
        stops: &[
            (0.0, [10, 12, 36]),
            (0.45, [0, 186, 214]),
            (0.8, [238, 52, 168]),
            (1.0, [255, 240, 252]),
        ],
    },
];

pub const COLOR_LOOKUP_PRESETS: &[ColorLookupPreset] = &[
    ColorLookupPreset {
        id: "none",
        name: "None (Identity)",
    },
    ColorLookupPreset {
        id: "warm_cinema",
        name: "Warm Cinema",
    },
    ColorLookupPreset {
        id: "teal_orange",
        name: "Teal & Orange",
    },
    ColorLookupPreset {
        id: "crisp_winter",
        name: "Crisp Winter",
    },
    ColorLookupPreset {
        id: "fuji_velvia",
        name: "Fuji Velvia (Vivid)",
    },
    ColorLookupPreset {
        id: "kodak_portra",
        name: "Kodak Portra (Soft)",
    },
    ColorLookupPreset {
        id: "bleach_bypass",
        name: "Bleach Bypass",
    },
    ColorLookupPreset {
        id: "moonlight",
        name: "Moonlight Night",
    },
    ColorLookupPreset {
        id: "vintage_sepia",
        name: "Vintage Sepia",
    },
    ColorLookupPreset {
        id: "cyber_neon",
        name: "Cyber Neon",
    },
];

pub const LEVELS_PRESETS: &[NamedAdjustmentPreset] = &[
    NamedAdjustmentPreset {
        name: "Default",
        build: AdjustmentSpec::default_levels,
    },
    NamedAdjustmentPreset {
        name: "Darker",
        build: || levels_rgb(15, 0.85, 255, 0, 255),
    },
    NamedAdjustmentPreset {
        name: "Increase Contrast 1",
        build: || levels_rgb(10, 1.0, 245, 0, 255),
    },
    NamedAdjustmentPreset {
        name: "Increase Contrast 2",
        build: || levels_rgb(20, 1.0, 235, 0, 255),
    },
    NamedAdjustmentPreset {
        name: "Increase Contrast 3",
        build: || levels_rgb(30, 1.0, 225, 0, 255),
    },
    NamedAdjustmentPreset {
        name: "Lighten Shadows",
        build: || levels_rgb(0, 1.25, 255, 12, 255),
    },
    NamedAdjustmentPreset {
        name: "Lighter",
        build: || levels_rgb(0, 1.2, 240, 0, 255),
    },
    NamedAdjustmentPreset {
        name: "Midtones Brighter",
        build: || levels_rgb(0, 1.35, 255, 0, 255),
    },
    NamedAdjustmentPreset {
        name: "Midtones Darker",
        build: || levels_rgb(0, 0.72, 255, 0, 255),
    },
];

pub const CURVES_PRESETS: &[NamedAdjustmentPreset] = &[
    NamedAdjustmentPreset {
        name: "Default",
        build: AdjustmentSpec::default_curves,
    },
    NamedAdjustmentPreset {
        name: "Linear Contrast",
        build: || {
            curves_rgb(&[
                (0.0, 0.0),
                (0.25, 0.21),
                (0.5, 0.5),
                (0.75, 0.79),
                (1.0, 1.0),
            ])
        },
    },
    NamedAdjustmentPreset {
        name: "Medium Contrast",
        build: || curves_rgb(&[(0.0, 0.0), (0.25, 0.18), (0.75, 0.82), (1.0, 1.0)]),
    },
    NamedAdjustmentPreset {
        name: "Strong Contrast",
        build: || curves_rgb(&[(0.0, 0.0), (0.25, 0.13), (0.75, 0.87), (1.0, 1.0)]),
    },
    NamedAdjustmentPreset {
        name: "Lighter",
        build: || curves_rgb(&[(0.0, 0.0), (0.5, 0.62), (1.0, 1.0)]),
    },
    NamedAdjustmentPreset {
        name: "Darker",
        build: || curves_rgb(&[(0.0, 0.0), (0.5, 0.38), (1.0, 1.0)]),
    },
    NamedAdjustmentPreset {
        name: "Vintage Fade",
        build: || curves_rgb(&[(0.0, 0.08), (0.28, 0.24), (0.75, 0.78), (1.0, 0.94)]),
    },
    NamedAdjustmentPreset {
        name: "Color Negative",
        build: || curves_rgb(&[(0.0, 1.0), (1.0, 0.0)]),
    },
    NamedAdjustmentPreset {
        name: "Cross Process",
        build: || AdjustmentSpec::Curves {
            rgb: pts(&[(0.0, 0.0), (0.25, 0.22), (0.75, 0.78), (1.0, 1.0)]),
            red: pts(&[(0.0, 0.0), (0.25, 0.16), (0.75, 0.86), (1.0, 1.0)]),
            green: pts(&[(0.0, 0.0), (0.25, 0.28), (0.75, 0.76), (1.0, 1.0)]),
            blue: pts(&[(0.0, 0.08), (0.5, 0.48), (1.0, 0.88)]),
        },
    },
];

pub const HUE_SAT_PRESETS: &[NamedAdjustmentPreset] = &[
    NamedAdjustmentPreset {
        name: "Default",
        build: AdjustmentSpec::default_hue_saturation,
    },
    NamedAdjustmentPreset {
        name: "Increase Saturation",
        build: || AdjustmentSpec::HueSaturation {
            hue: 0.0,
            saturation: 25.0,
            lightness: 0.0,
            colorize: false,
        },
    },
    NamedAdjustmentPreset {
        name: "Increase Saturation More",
        build: || AdjustmentSpec::HueSaturation {
            hue: 0.0,
            saturation: 50.0,
            lightness: 0.0,
            colorize: false,
        },
    },
    NamedAdjustmentPreset {
        name: "Old Style",
        build: || AdjustmentSpec::HueSaturation {
            hue: 0.0,
            saturation: -40.0,
            lightness: 6.0,
            colorize: false,
        },
    },
    NamedAdjustmentPreset {
        name: "Sepia (Colorize)",
        build: || AdjustmentSpec::HueSaturation {
            hue: 34.0,
            saturation: 28.0,
            lightness: 0.0,
            colorize: true,
        },
    },
    NamedAdjustmentPreset {
        name: "Cyanotype (Colorize)",
        build: || AdjustmentSpec::HueSaturation {
            hue: 210.0,
            saturation: 35.0,
            lightness: -4.0,
            colorize: true,
        },
    },
];

pub const BLACK_AND_WHITE_PRESETS: &[NamedAdjustmentPreset] = &[
    NamedAdjustmentPreset {
        name: "Default",
        build: AdjustmentSpec::default_black_and_white,
    },
    NamedAdjustmentPreset {
        name: "Blue Filter",
        build: || bw([0.0, 0.0, 0.0, 110.0, 110.0, 110.0], None),
    },
    NamedAdjustmentPreset {
        name: "Darker",
        build: || bw([30.0, 50.0, 30.0, 50.0, 10.0, 70.0], None),
    },
    NamedAdjustmentPreset {
        name: "Green Filter",
        build: || bw([0.0, 100.0, 100.0, 100.0, 0.0, 0.0], None),
    },
    NamedAdjustmentPreset {
        name: "High Contrast Blue Filter",
        build: || bw([-50.0, -50.0, -50.0, 150.0, 150.0, 150.0], None),
    },
    NamedAdjustmentPreset {
        name: "High Contrast Red Filter",
        build: || bw([120.0, 120.0, -10.0, -50.0, -50.0, 120.0], None),
    },
    NamedAdjustmentPreset {
        name: "Infrared",
        build: || bw([-70.0, 200.0, 70.0, -35.0, -15.0, 150.0], None),
    },
    NamedAdjustmentPreset {
        name: "Lighter",
        build: || bw([50.0, 70.0, 50.0, 70.0, 30.0, 90.0], None),
    },
    NamedAdjustmentPreset {
        name: "Red Filter",
        build: || bw([100.0, 100.0, 0.0, 0.0, 0.0, 100.0], None),
    },
    NamedAdjustmentPreset {
        name: "Yellow Filter",
        build: || bw([120.0, 110.0, 40.0, -30.0, 0.0, 70.0], None),
    },
    NamedAdjustmentPreset {
        name: "Warm Sepia (Tinted)",
        build: || bw([40.0, 60.0, 40.0, 60.0, 20.0, 80.0], Some([225, 205, 170])),
    },
    NamedAdjustmentPreset {
        name: "Cyanotype (Tinted)",
        build: || bw([40.0, 60.0, 40.0, 60.0, 20.0, 80.0], Some([168, 204, 232])),
    },
];

pub const CHANNEL_MIXER_PRESETS: &[NamedAdjustmentPreset] = &[
    NamedAdjustmentPreset {
        name: "Default",
        build: AdjustmentSpec::default_channel_mixer,
    },
    NamedAdjustmentPreset {
        name: "B&W with Red Filter",
        build: || cm_mono([100.0, 0.0, 0.0, 0.0]),
    },
    NamedAdjustmentPreset {
        name: "B&W with Green Filter",
        build: || cm_mono([0.0, 100.0, 0.0, 0.0]),
    },
    NamedAdjustmentPreset {
        name: "B&W with Blue Filter",
        build: || cm_mono([0.0, 0.0, 100.0, 0.0]),
    },
    NamedAdjustmentPreset {
        name: "B&W with Orange Filter",
        build: || cm_mono([50.0, 50.0, 0.0, 0.0]),
    },
    NamedAdjustmentPreset {
        name: "B&W with Yellow Filter",
        build: || cm_mono([34.0, 66.0, 0.0, 0.0]),
    },
    NamedAdjustmentPreset {
        name: "B&W Infrared",
        build: || cm_mono([-70.0, 200.0, -30.0, 0.0]),
    },
    NamedAdjustmentPreset {
        name: "Swap Red & Blue",
        build: || AdjustmentSpec::ChannelMixer {
            red: [0.0, 0.0, 100.0, 0.0],
            green: [0.0, 100.0, 0.0, 0.0],
            blue: [100.0, 0.0, 0.0, 0.0],
            gray: [40.0, 40.0, 20.0, 0.0],
            monochrome: false,
        },
    },
];

pub fn gradient_map_stops_from_preset(preset: &GradientMapPreset) -> Vec<GradientMapStop> {
    preset
        .stops
        .iter()
        .map(|&(pos, color)| GradientMapStop { pos, color })
        .collect()
}

fn levels_rgb(ib: u8, gamma: f32, iw: u8, ob: u8, ow: u8) -> AdjustmentSpec {
    AdjustmentSpec::Levels {
        rgb: LevelsChannelSpec {
            input_black: ib,
            gamma,
            input_white: iw,
            output_black: ob,
            output_white: ow,
        },
        red: LevelsChannelSpec::default(),
        green: LevelsChannelSpec::default(),
        blue: LevelsChannelSpec::default(),
    }
}

fn pts(raw: &[(f32, f32)]) -> Vec<CurvePoint> {
    raw.iter().map(|&(x, y)| CurvePoint { x, y }).collect()
}

fn curves_rgb(raw: &[(f32, f32)]) -> AdjustmentSpec {
    let id = pts(&[(0.0, 0.0), (1.0, 1.0)]);
    AdjustmentSpec::Curves {
        rgb: pts(raw),
        red: id.clone(),
        green: id.clone(),
        blue: id,
    }
}

fn bw(w: [f32; 6], tint: Option<[u8; 3]>) -> AdjustmentSpec {
    AdjustmentSpec::BlackAndWhite {
        reds: w[0],
        yellows: w[1],
        greens: w[2],
        cyans: w[3],
        blues: w[4],
        magentas: w[5],
        tint,
    }
}

fn cm_mono(gray: [f32; 4]) -> AdjustmentSpec {
    AdjustmentSpec::ChannelMixer {
        red: [100.0, 0.0, 0.0, 0.0],
        green: [0.0, 100.0, 0.0, 0.0],
        blue: [0.0, 0.0, 100.0, 0.0],
        gray,
        monochrome: true,
    }
}
