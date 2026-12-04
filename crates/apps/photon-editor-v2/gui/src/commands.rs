use editor_protocol::{AdjustmentSpec, DocumentSummary, EditorTool, FilterSpec};
use egui::{Key, Modifiers};

use crate::session::ActiveGesture;

/// All filter kinds exposed in `Filter` menu (grouped like Patchy: Blur, Sharpen, Noise, Pixelate, Other).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilterMenuKind {
    GaussianBlur,
    BoxBlur,
    MotionBlur,
    UnsharpMask,
    Sharpen,
    HighPass,
    AddNoise,
    Median,
    Mosaic,
    Vignette,
}

impl FilterMenuKind {
    pub fn default_spec(self) -> FilterSpec {
        match self {
            Self::GaussianBlur => FilterSpec::GaussianBlur { radius: 4.0 },
            Self::BoxBlur => FilterSpec::BoxBlur { radius: 4 },
            Self::MotionBlur => FilterSpec::MotionBlur {
                angle_deg: 0.0,
                distance: 12.0,
            },
            Self::UnsharpMask => FilterSpec::UnsharpMask {
                amount: 100.0,
                radius: 2.0,
                threshold: 0,
            },
            Self::Sharpen => FilterSpec::Sharpen { strength: 1.0 },
            Self::HighPass => FilterSpec::HighPass { radius: 3.0 },
            Self::AddNoise => FilterSpec::AddNoise {
                amount: 15.0,
                gaussian: true,
                monochromatic: false,
                seed: 42,
            },
            Self::Median => FilterSpec::Median { radius: 2 },
            Self::Mosaic => FilterSpec::Mosaic { cell_size: 12 },
            Self::Vignette => FilterSpec::Vignette {
                amount: -45.0,
                midpoint: 50.0,
                feather: 50.0,
            },
        }
    }
}

/// All adjustment kinds exposed in `Image > Adjustments` and `Layer > New Adjustment Layer`
/// (matching Patchy's full menu + Photon's Desaturate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdjustmentMenuKind {
    BrightnessContrast,
    Levels,
    Curves,
    Exposure,
    Vibrance,
    HueSaturation,
    ColorBalance,
    BlackAndWhite,
    PhotoFilter,
    ChannelMixer,
    ColorLookup,
    Invert,
    Posterize,
    Threshold,
    GradientMap,
    SelectiveColor,
    Desaturate,
}

impl AdjustmentMenuKind {
    pub fn default_spec(self) -> AdjustmentSpec {
        match self {
            Self::BrightnessContrast => AdjustmentSpec::default_brightness_contrast(),
            Self::Levels => AdjustmentSpec::default_levels(),
            Self::Curves => AdjustmentSpec::default_curves(),
            Self::Exposure => AdjustmentSpec::default_exposure(),
            Self::Vibrance => AdjustmentSpec::default_vibrance(),
            Self::HueSaturation => AdjustmentSpec::default_hue_saturation(),
            Self::ColorBalance => AdjustmentSpec::default_color_balance(),
            Self::BlackAndWhite => AdjustmentSpec::default_black_and_white(),
            Self::PhotoFilter => AdjustmentSpec::default_photo_filter(),
            Self::ChannelMixer => AdjustmentSpec::default_channel_mixer(),
            Self::ColorLookup => AdjustmentSpec::default_color_lookup(),
            Self::Invert => AdjustmentSpec::Invert,
            Self::Posterize => AdjustmentSpec::Posterize { levels: 4 },
            Self::Threshold => AdjustmentSpec::Threshold { level: 128 },
            Self::GradientMap => AdjustmentSpec::default_gradient_map(),
            Self::SelectiveColor => AdjustmentSpec::default_selective_color(),
            Self::Desaturate => AdjustmentSpec::Desaturate,
        }
    }
}

/// Stable command identifiers shared across Menus, Tool Rail, Context Menus, and Hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandId {
    // File
    NewDocument,
    OpenFile,
    SaveDocument,
    SaveDocumentAs,
    ExportDocument,
    CloseDocument,
    Quit,
    // Edit
    Undo,
    Redo,
    Cut,
    Copy,
    CopyMerged,
    Paste,
    PasteIntoSelection,
    FreeTransform,
    SwapColors,
    ResetColors,
    // Image (Patchy Image menu)
    Adjust(AdjustmentMenuKind),
    AutoTone,
    AutoContrast,
    AutoColor,
    ImageSize,
    CanvasSize,
    ImageRotate90Cw,
    ImageRotate90Ccw,
    ImageRotate180,
    ImageFlipHorizontal,
    ImageFlipVertical,
    CropToSelection,
    DuplicateDocument,
    // Layer (Patchy Layer menu)
    NewLayer,
    NewLayerGroup,
    NewAdjustmentLayer(AdjustmentMenuKind),
    LayerViaCopy,
    LayerViaCut,
    DuplicateLayer,
    DeleteLayer,
    AddLayerMask,
    AddLayerMaskHideAll,
    AddLayerMaskFromSelection,
    ApplyLayerMask,
    DeleteLayerMask,
    InvertLayerMask,
    LayerRotate90Cw,
    LayerRotate90Ccw,
    LayerRotate180,
    LayerFlipHorizontal,
    LayerFlipVertical,
    FitLayerToCanvas,
    // Select (Patchy Select menu)
    SelectAll,
    Deselect,
    Reselect,
    InvertSelection,
    FillSelectionForeground,
    ClearSelectionPixels,
    ToggleQuickMask,
    // Filter
    RepeatLastFilter,
    Filter(FilterMenuKind),
    // View
    ZoomIn,
    ZoomOut,
    FitOnScreen,
    ActualPixels,
    ToggleExtras,
    ToggleRulers,
    ToggleGuides,
    ClearGuides,
    ToggleGrid,
    ToggleSnap,
    TogglePixelGrid,
    // Window
    ToggleColorPanel,
    ToggleLayersPanel,
    TogglePropertiesPanel,
    ToggleHistoryPanel,
    ToggleInfoPanel,
    ToggleToolPalette,
    ToggleOptionsBar,
    TogglePanelTitles,
    ResetPanels,
    CommandSearch,
    // Tools
    SelectTool(EditorTool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
    pub display: &'static str,
}

impl Shortcut {
    pub const fn new(modifiers: Modifiers, key: Key, display: &'static str) -> Self {
        Self {
            modifiers,
            key,
            display,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CommandDef {
    pub id: CommandId,
    pub label: &'static str,
    pub shortcut: Option<Shortcut>,
    pub requires_document: bool,
    pub requires_layer: bool,
}

const NONE: Modifiers = Modifiers::NONE;
const CMD: Modifiers = Modifiers::COMMAND;
const CMD_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const CMD_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
const CMD_ALT_SHIFT: Modifiers = Modifiers::COMMAND
    .plus(Modifiers::ALT)
    .plus(Modifiers::SHIFT);

pub const COMMANDS: &[CommandDef] = &[
    // File
    CommandDef {
        id: CommandId::NewDocument,
        label: "New…",
        shortcut: Some(Shortcut::new(CMD, Key::N, "Ctrl+N")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::OpenFile,
        label: "Open…",
        shortcut: Some(Shortcut::new(CMD, Key::O, "Ctrl+O")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SaveDocument,
        label: "Save",
        shortcut: Some(Shortcut::new(CMD, Key::S, "Ctrl+S")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SaveDocumentAs,
        label: "Save As…",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::S, "Ctrl+Shift+S")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ExportDocument,
        label: "Export…",
        shortcut: Some(Shortcut::new(CMD_ALT, Key::E, "Ctrl+Alt+E")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::CloseDocument,
        label: "Close",
        shortcut: Some(Shortcut::new(CMD, Key::W, "Ctrl+W")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::Quit,
        label: "Quit",
        shortcut: Some(Shortcut::new(CMD, Key::Q, "Ctrl+Q")),
        requires_document: false,
        requires_layer: false,
    },
    // Edit
    CommandDef {
        id: CommandId::Undo,
        label: "Undo",
        shortcut: Some(Shortcut::new(CMD, Key::Z, "Ctrl+Z")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::Redo,
        label: "Redo",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::Z, "Ctrl+Shift+Z")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::Cut,
        label: "Cut",
        shortcut: Some(Shortcut::new(CMD, Key::X, "Ctrl+X")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Copy,
        label: "Copy",
        shortcut: Some(Shortcut::new(CMD, Key::C, "Ctrl+C")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::CopyMerged,
        label: "Copy Merged",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::C, "Ctrl+Shift+C")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::Paste,
        label: "Paste",
        shortcut: Some(Shortcut::new(CMD, Key::V, "Ctrl+V")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::PasteIntoSelection,
        label: "Paste Into Selection",
        shortcut: Some(Shortcut::new(CMD_ALT_SHIFT, Key::V, "Ctrl+Alt+Shift+V")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::FreeTransform,
        label: "Free Transform",
        shortcut: Some(Shortcut::new(CMD, Key::T, "Ctrl+T")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::SwapColors,
        label: "Swap Foreground/Background",
        shortcut: Some(Shortcut::new(NONE, Key::X, "X")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ResetColors,
        label: "Default Foreground/Background",
        shortcut: Some(Shortcut::new(NONE, Key::D, "D")),
        requires_document: false,
        requires_layer: false,
    },
    // Image > Adjustments (exact Patchy ordering & shortcuts)
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::BrightnessContrast),
        label: "Brightness/Contrast…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Levels),
        label: "Levels…",
        shortcut: Some(Shortcut::new(CMD, Key::L, "Ctrl+L")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Curves),
        label: "Curves…",
        shortcut: Some(Shortcut::new(CMD, Key::M, "Ctrl+M")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Exposure),
        label: "Exposure…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Vibrance),
        label: "Vibrance…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::HueSaturation),
        label: "Hue/Saturation…",
        shortcut: Some(Shortcut::new(CMD, Key::U, "Ctrl+U")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::ColorBalance),
        label: "Color Balance…",
        shortcut: Some(Shortcut::new(CMD, Key::B, "Ctrl+B")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::BlackAndWhite),
        label: "Black & White…",
        shortcut: Some(Shortcut::new(CMD_ALT_SHIFT, Key::B, "Ctrl+Alt+Shift+B")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::PhotoFilter),
        label: "Photo Filter…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::ChannelMixer),
        label: "Channel Mixer…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::ColorLookup),
        label: "Color Lookup…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Invert),
        label: "Invert",
        shortcut: Some(Shortcut::new(CMD, Key::I, "Ctrl+I")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Posterize),
        label: "Posterize…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Threshold),
        label: "Threshold…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::GradientMap),
        label: "Gradient Map…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::SelectiveColor),
        label: "Selective Color…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Adjust(AdjustmentMenuKind::Desaturate),
        label: "Desaturate",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::U, "Ctrl+Shift+U")),
        requires_document: true,
        requires_layer: true,
    },
    // Layer > New Adjustment Layer
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::BrightnessContrast),
        label: "Brightness/Contrast…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Levels),
        label: "Levels…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Curves),
        label: "Curves…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Exposure),
        label: "Exposure…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Vibrance),
        label: "Vibrance…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::HueSaturation),
        label: "Hue/Saturation…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::ColorBalance),
        label: "Color Balance…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::BlackAndWhite),
        label: "Black & White…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::PhotoFilter),
        label: "Photo Filter…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::ChannelMixer),
        label: "Channel Mixer…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::ColorLookup),
        label: "Color Lookup…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Invert),
        label: "Invert",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Posterize),
        label: "Posterize…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Threshold),
        label: "Threshold…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::GradientMap),
        label: "Gradient Map…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::SelectiveColor),
        label: "Selective Color…",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewAdjustmentLayer(AdjustmentMenuKind::Desaturate),
        label: "Desaturate",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    // Image
    CommandDef {
        id: CommandId::AutoTone,
        label: "Auto Tone",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::L, "Ctrl+Shift+L")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::AutoContrast,
        label: "Auto Contrast",
        shortcut: Some(Shortcut::new(CMD_ALT_SHIFT, Key::L, "Ctrl+Alt+Shift+L")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::AutoColor,
        label: "Auto Color",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::B, "Ctrl+Shift+B")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::ImageSize,
        label: "Image Size…",
        shortcut: Some(Shortcut::new(CMD_ALT, Key::I, "Ctrl+Alt+I")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::CanvasSize,
        label: "Canvas Size…",
        shortcut: Some(Shortcut::new(CMD_ALT, Key::C, "Ctrl+Alt+C")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ImageRotate90Cw,
        label: "Rotate 90° Clockwise",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ImageRotate90Ccw,
        label: "Rotate 90° Counter-Clockwise",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ImageRotate180,
        label: "Rotate 180°",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ImageFlipHorizontal,
        label: "Flip Canvas Horizontal",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ImageFlipVertical,
        label: "Flip Canvas Vertical",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::CropToSelection,
        label: "Crop to Selection",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::DuplicateDocument,
        label: "Duplicate Document",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    // Layer
    CommandDef {
        id: CommandId::NewLayer,
        label: "Layer",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::N, "Ctrl+Shift+N")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::NewLayerGroup,
        label: "Group",
        shortcut: Some(Shortcut::new(CMD, Key::G, "Ctrl+G")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::LayerViaCopy,
        label: "Layer via Copy",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::LayerViaCut,
        label: "Layer via Cut",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::J, "Ctrl+Shift+J")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::DuplicateLayer,
        label: "Duplicate Layer",
        shortcut: Some(Shortcut::new(CMD, Key::J, "Ctrl+J")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::DeleteLayer,
        label: "Delete Layer",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::AddLayerMask,
        label: "Reveal All",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::AddLayerMaskHideAll,
        label: "Hide All",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::AddLayerMaskFromSelection,
        label: "Reveal Selection",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::ApplyLayerMask,
        label: "Apply Layer Mask",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::DeleteLayerMask,
        label: "Delete Layer Mask",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::InvertLayerMask,
        label: "Invert Mask",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::LayerRotate90Cw,
        label: "Rotate 90° Clockwise",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::LayerRotate90Ccw,
        label: "Rotate 90° Counter-Clockwise",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::LayerRotate180,
        label: "Rotate 180°",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::LayerFlipHorizontal,
        label: "Flip Horizontal",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::LayerFlipVertical,
        label: "Flip Vertical",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::FitLayerToCanvas,
        label: "Fit Layer to Canvas",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    // Select
    CommandDef {
        id: CommandId::SelectAll,
        label: "All",
        shortcut: Some(Shortcut::new(CMD, Key::A, "Ctrl+A")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::Deselect,
        label: "Deselect",
        shortcut: Some(Shortcut::new(CMD, Key::D, "Ctrl+D")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::Reselect,
        label: "Reselect",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::D, "Ctrl+Shift+D")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::InvertSelection,
        label: "Inverse",
        shortcut: Some(Shortcut::new(CMD_SHIFT, Key::I, "Ctrl+Shift+I")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::FillSelectionForeground,
        label: "Fill with Foreground",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::ClearSelectionPixels,
        label: "Clear Selection",
        shortcut: Some(Shortcut::new(NONE, Key::Delete, "Del")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::ToggleQuickMask,
        label: "Edit in Quick Mask Mode",
        shortcut: Some(Shortcut::new(NONE, Key::Q, "Q")),
        requires_document: true,
        requires_layer: false,
    },
    // Filter
    CommandDef {
        id: CommandId::RepeatLastFilter,
        label: "Last Filter",
        shortcut: Some(Shortcut::new(CMD, Key::F, "Ctrl+F")),
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::GaussianBlur),
        label: "Gaussian Blur…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::BoxBlur),
        label: "Box Blur…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::MotionBlur),
        label: "Motion Blur…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::UnsharpMask),
        label: "Unsharp Mask…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::Sharpen),
        label: "Sharpen…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::AddNoise),
        label: "Add Noise…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::Median),
        label: "Median…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::Mosaic),
        label: "Mosaic…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::HighPass),
        label: "High Pass…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    CommandDef {
        id: CommandId::Filter(FilterMenuKind::Vignette),
        label: "Vignette…",
        shortcut: None,
        requires_document: true,
        requires_layer: true,
    },
    // View
    CommandDef {
        id: CommandId::ZoomIn,
        label: "Zoom In",
        shortcut: Some(Shortcut::new(CMD, Key::Equals, "Ctrl++")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ZoomOut,
        label: "Zoom Out",
        shortcut: Some(Shortcut::new(CMD, Key::Minus, "Ctrl+-")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::FitOnScreen,
        label: "Fit on Screen",
        shortcut: Some(Shortcut::new(CMD, Key::Num0, "Ctrl+0")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ActualPixels,
        label: "100%",
        shortcut: Some(Shortcut::new(CMD, Key::Num1, "Ctrl+1")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleExtras,
        label: "Extras",
        shortcut: Some(Shortcut::new(CMD, Key::H, "Ctrl+H")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleRulers,
        label: "Rulers",
        shortcut: Some(Shortcut::new(CMD, Key::R, "Ctrl+R")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleGuides,
        label: "Guides",
        shortcut: Some(Shortcut::new(CMD, Key::Semicolon, "Ctrl+;")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ClearGuides,
        label: "Clear Guides",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleGrid,
        label: "Grid",
        shortcut: Some(Shortcut::new(CMD, Key::Quote, "Ctrl+'")),
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleSnap,
        label: "Snap",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::TogglePixelGrid,
        label: "Pixel Grid",
        shortcut: None,
        requires_document: true,
        requires_layer: false,
    },
    // Window (Patchy panel hotkeys: F6 Color, F7 Layers, F8 Info)
    CommandDef {
        id: CommandId::ToggleColorPanel,
        label: "Color",
        shortcut: Some(Shortcut::new(NONE, Key::F6, "F6")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleLayersPanel,
        label: "Layers",
        shortcut: Some(Shortcut::new(NONE, Key::F7, "F7")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::TogglePropertiesPanel,
        label: "Properties",
        shortcut: None,
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleHistoryPanel,
        label: "History",
        shortcut: None,
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleInfoPanel,
        label: "Info",
        shortcut: Some(Shortcut::new(NONE, Key::F8, "F8")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleToolPalette,
        label: "Tools",
        shortcut: None,
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ToggleOptionsBar,
        label: "Options",
        shortcut: None,
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::TogglePanelTitles,
        label: "Show Panel Titles",
        shortcut: None,
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::ResetPanels,
        label: "Reset Panels",
        shortcut: None,
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::CommandSearch,
        label: "Command Search…",
        shortcut: Some(Shortcut::new(CMD, Key::K, "Ctrl+K")),
        requires_document: false,
        requires_layer: false,
    },
    // Tools (Patchy/Photoshop single-letter tool keys)
    CommandDef {
        id: CommandId::SelectTool(EditorTool::ObjectSelect),
        label: "Move / Select",
        shortcut: Some(Shortcut::new(NONE, Key::V, "V")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::SelectRect),
        label: "Marquee",
        shortcut: Some(Shortcut::new(NONE, Key::M, "M")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::SelectLasso),
        label: "Lasso",
        shortcut: Some(Shortcut::new(NONE, Key::L, "L")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::SelectMagicWand),
        label: "Magic Wand",
        shortcut: Some(Shortcut::new(NONE, Key::W, "W")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Crop),
        label: "Crop",
        shortcut: Some(Shortcut::new(NONE, Key::C, "C")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Brush),
        label: "Brush",
        shortcut: Some(Shortcut::new(NONE, Key::B, "B")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Eraser),
        label: "Eraser",
        shortcut: Some(Shortcut::new(NONE, Key::E, "E")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Gradient),
        label: "Gradient",
        shortcut: Some(Shortcut::new(NONE, Key::G, "G")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Pen),
        label: "Pen",
        shortcut: Some(Shortcut::new(NONE, Key::P, "P")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::PathSelect),
        label: "Path Select",
        shortcut: Some(Shortcut::new(NONE, Key::A, "A")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Shape),
        label: "Shape",
        shortcut: Some(Shortcut::new(NONE, Key::U, "U")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Text),
        label: "Type",
        shortcut: Some(Shortcut::new(NONE, Key::T, "T")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Eyedropper),
        label: "Eyedropper",
        shortcut: Some(Shortcut::new(NONE, Key::I, "I")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Hand),
        label: "Hand",
        shortcut: Some(Shortcut::new(NONE, Key::H, "H")),
        requires_document: false,
        requires_layer: false,
    },
    CommandDef {
        id: CommandId::SelectTool(EditorTool::Zoom),
        label: "Zoom",
        shortcut: Some(Shortcut::new(NONE, Key::Z, "Z")),
        requires_document: false,
        requires_layer: false,
    },
];

pub fn command_def(id: CommandId) -> Option<&'static CommandDef> {
    COMMANDS.iter().find(|def| def.id == id)
}

pub fn shortcut_text(id: CommandId) -> &'static str {
    command_def(id)
        .and_then(|def| def.shortcut.map(|s| s.display))
        .unwrap_or("")
}

pub fn is_command_enabled(
    id: CommandId,
    doc: Option<&DocumentSummary>,
    gesture: ActiveGesture,
) -> bool {
    if gesture.is_active() {
        return false;
    }
    let Some(def) = command_def(id) else {
        return false;
    };
    if def.requires_document && doc.is_none() {
        return false;
    }
    if def.requires_layer && doc.and_then(|d| d.active_layer_id).is_none() {
        return false;
    }
    match id {
        CommandId::Undo => doc.is_some_and(|d| d.can_undo),
        CommandId::Redo => doc.is_some_and(|d| d.can_redo),
        CommandId::Reselect => doc.is_some_and(|d| d.can_reselect),
        CommandId::Deselect
        | CommandId::InvertSelection
        | CommandId::CropToSelection
        | CommandId::AddLayerMaskFromSelection
        | CommandId::FillSelectionForeground
        | CommandId::ClearSelectionPixels
        | CommandId::PasteIntoSelection => doc.is_some_and(|d| d.selection.is_some()),
        CommandId::ClearGuides => doc.is_some_and(|d| !d.guides.is_empty()),
        CommandId::ApplyLayerMask | CommandId::DeleteLayerMask | CommandId::InvertLayerMask => doc
            .and_then(|d| {
                d.active_layer_id
                    .and_then(|lid| d.layers.iter().find(|l| l.id == lid))
            })
            .is_some_and(|l| l.has_mask),
        _ => true,
    }
}

/// Polls global shortcuts once per frame. Automatically yields when a text field,
/// modal dialog, or live canvas gesture owns input (Patchy hotkey rule).
pub fn poll_shortcut(
    ctx: &egui::Context,
    doc: Option<&DocumentSummary>,
    gesture: ActiveGesture,
    modal_open: bool,
) -> Option<CommandId> {
    if modal_open || gesture.is_active() || ctx.egui_wants_keyboard_input() {
        return None;
    }
    // Check modifier-bearing shortcuts first so Ctrl+Z wins over bare Z.
    for pass in [true, false] {
        for def in COMMANDS {
            let Some(shortcut) = def.shortcut else {
                continue;
            };
            let has_mod = shortcut.modifiers.any();
            if has_mod != pass {
                continue;
            }
            if !is_command_enabled(def.id, doc, gesture) {
                continue;
            }
            let pressed =
                ctx.input_mut(|input| input.consume_key(shortcut.modifiers, shortcut.key));
            if pressed {
                return Some(def.id);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn no_duplicate_default_shortcuts() {
        let mut seen = HashSet::new();
        for def in COMMANDS {
            if let Some(shortcut) = def.shortcut {
                let key = (
                    shortcut.modifiers.ctrl,
                    shortcut.modifiers.command,
                    shortcut.modifiers.shift,
                    shortcut.modifiers.alt,
                    shortcut.key,
                );
                assert!(
                    seen.insert(key),
                    "Duplicate default shortcut {} on command {:?}",
                    shortcut.display,
                    def.id
                );
            }
        }
    }
}
