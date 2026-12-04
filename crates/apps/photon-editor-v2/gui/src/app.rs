use std::path::PathBuf;
use std::sync::Arc;

use comp_egui_kit::{
    DpiController, FileFilterSpec, PendingDialog, ThemeController, ThemeMode, active_palette,
    apply_sharp_visuals, color_picker_dialog, paint_drop_overlay, poll_file_drop,
    sharp_confirm_dialog,
};
use editor_core::{
    SharedClipboardSlot, SharedDocumentStore, copy_active_layer_to_clipboard,
    copy_merged_document_to_clipboard,
};
use editor_protocol::{
    AutoAdjustmentKind, DocumentId, DocumentSummary, EditorCommand, EditorConfig, EditorState,
    FilterSpec, LayerMaskMode, QuickTransformKind, TransformTargetKind,
};
use egui::Frame;

use crate::canvas::{self, MAX_ZOOM, MIN_ZOOM, next_zoom_step};
use crate::commands::{self, AdjustmentMenuKind, CommandId};
use crate::dialogs::{
    adjustments::{AdjustmentDialog, AdjustmentDialogAction, AdjustmentTargetMode},
    canvas_size::CanvasSizeDialog,
    command_search::CommandSearchPalette,
    filters::FilterDialog,
    image_size::ImageSizeDialog,
};
use crate::doc_tabs;
use crate::menus;
use crate::new_document::NewDocumentDialog;
use crate::options_bar;
use crate::panels::{self, color::ColorPanelState, layers::LayersPanelState};
use crate::session::{
    ActiveGesture, BottomDockTab, SessionStore, StatusFeedback, ThemeChoice, WorkspaceUiState,
};
use crate::start_panel;
use crate::status_bar;
use crate::tool_rail;
use crate::tools::ToolController;

pub struct EditorApp {
    state: tokio::sync::watch::Receiver<Arc<EditorState>>,
    quit: tokio::sync::watch::Receiver<bool>,
    commands: tokio::sync::mpsc::UnboundedSender<EditorCommand>,
    first_frame: Option<Box<dyn FnOnce()>>,
    doc_store: SharedDocumentStore,
    clipboard_slot: SharedClipboardSlot,
    canvas: canvas::Canvas,
    tools: ToolController,
    sessions: SessionStore,
    ui_state: WorkspaceUiState,
    ui_state_path: PathBuf,
    dpi_controller: DpiController,
    ui_scale_pct: u16,
    font_scale_pct: u16,
    theme_controller: ThemeController,
    new_document: NewDocumentDialog,
    image_size_dialog: ImageSizeDialog,
    canvas_size_dialog: CanvasSizeDialog,
    adjustment_dialog: AdjustmentDialog,
    filter_dialog: FilterDialog,
    command_search: CommandSearchPalette,
    last_filter: Option<FilterSpec>,
    open_file: PendingDialog<Vec<PathBuf>>,
    save_as_file: PendingDialog<Option<PathBuf>>,
    export_file: PendingDialog<Option<PathBuf>>,
    pending_close_doc: Option<DocumentId>,
    fg_picker_open: bool,
    bg_picker_open: bool,
    picker_rgb: [u8; 3],
    color_panel: ColorPanelState,
    layers_panel: LayersPanelState,
    recent_filter: String,
    active_gesture: ActiveGesture,
    feedback: Option<StatusFeedback>,
}

impl EditorApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: tokio::sync::watch::Receiver<Arc<EditorState>>,
        quit: tokio::sync::watch::Receiver<bool>,
        commands: tokio::sync::mpsc::UnboundedSender<EditorCommand>,
        first_frame: Box<dyn FnOnce()>,
        doc_store: SharedDocumentStore,
        clipboard_slot: SharedClipboardSlot,
        config: &EditorConfig,
        config_dir: PathBuf,
    ) -> Self {
        let preset_path = config_dir.join("new_document_presets.json");
        let ui_state_path = WorkspaceUiState::ui_state_path(&config_dir);
        let ui_state = WorkspaceUiState::load(&ui_state_path);
        Self {
            state,
            quit,
            commands,
            first_frame: Some(first_frame),
            canvas: canvas::Canvas::new(doc_store.clone(), config),
            doc_store,
            clipboard_slot,
            tools: ToolController::default(),
            sessions: SessionStore::default(),
            ui_state,
            ui_state_path,
            dpi_controller: DpiController::detect_host(),
            ui_scale_pct: config.appearance.ui_scale_pct,
            font_scale_pct: config.appearance.font_scale_pct,
            theme_controller: ThemeController::default(),
            new_document: NewDocumentDialog::new(
                config.workspace.default_doc_width,
                config.workspace.default_doc_height,
                preset_path,
            ),
            image_size_dialog: ImageSizeDialog::default(),
            canvas_size_dialog: CanvasSizeDialog::default(),
            adjustment_dialog: AdjustmentDialog::default(),
            filter_dialog: FilterDialog::default(),
            command_search: CommandSearchPalette::default(),
            last_filter: None,
            open_file: PendingDialog::new(),
            save_as_file: PendingDialog::new(),
            export_file: PendingDialog::new(),
            pending_close_doc: None,
            fg_picker_open: false,
            bg_picker_open: false,
            picker_rgb: [0, 0, 0],
            color_panel: ColorPanelState::default(),
            layers_panel: LayersPanelState::default(),
            recent_filter: String::new(),
            active_gesture: ActiveGesture::None,
            feedback: None,
        }
    }

    fn dispatch(&self, command: EditorCommand) {
        let _ = self.commands.send(command);
    }

    fn set_feedback(&mut self, message: impl Into<String>, is_error: bool) {
        self.feedback = Some(StatusFeedback {
            message: message.into(),
            is_error,
        });
    }

    fn persist_ui_state(&self) {
        self.ui_state.save(&self.ui_state_path);
    }

    fn choose_open_file(&self, ctx: &egui::Context) {
        self.open_file.open_files(
            ctx,
            "Open Image",
            None,
            vec![FileFilterSpec::new(
                "Images and documents",
                &[
                    "ora", "psd", "png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp", "gif", "svg",
                ],
            )],
        );
    }

    fn choose_save_as(&self, ctx: &egui::Context, doc: &DocumentSummary) {
        let suggested = format!("{}.ora", doc.title.trim_end_matches(".ora"));
        self.save_as_file.save_file(
            ctx,
            "Save Document As",
            None,
            Some(suggested),
            vec![FileFilterSpec::new("OpenRaster Document", &["ora"])],
        );
    }

    fn choose_export(&self, ctx: &egui::Context, doc: &DocumentSummary) {
        let suggested = format!("{}.png", doc.title.trim_end_matches(".ora"));
        self.export_file.save_file(
            ctx,
            "Export Image",
            None,
            Some(suggested),
            vec![
                FileFilterSpec::new("PNG Image", &["png"]),
                FileFilterSpec::new("JPEG Image", &["jpg", "jpeg"]),
                FileFilterSpec::new("WebP Image", &["webp"]),
                FileFilterSpec::new("OpenRaster", &["ora"]),
            ],
        );
    }

    fn request_close_document(&mut self, doc: &DocumentSummary) {
        if doc.dirty {
            self.pending_close_doc = Some(doc.id);
        } else {
            self.canvas.evict_document(doc.id);
            self.dispatch(EditorCommand::CloseDocument { doc_id: doc.id });
        }
    }

    fn execute_command(
        &mut self,
        ctx: &egui::Context,
        id: CommandId,
        state: &EditorState,
        doc: Option<&DocumentSummary>,
    ) {
        match id {
            CommandId::NewDocument => self.new_document.open(),
            CommandId::OpenFile => self.choose_open_file(ctx),
            CommandId::SaveDocument => {
                if let Some(doc) = doc {
                    if doc.save_path.is_some() {
                        self.dispatch(EditorCommand::SaveDocument { path: None });
                        self.set_feedback("Saved document", false);
                    } else {
                        self.choose_save_as(ctx, doc);
                    }
                }
            }
            CommandId::SaveDocumentAs => {
                if let Some(doc) = doc {
                    self.choose_save_as(ctx, doc);
                }
            }
            CommandId::ExportDocument => {
                if let Some(doc) = doc {
                    self.choose_export(ctx, doc);
                }
            }
            CommandId::CloseDocument => {
                if let Some(doc) = doc {
                    self.request_close_document(doc);
                }
            }
            CommandId::Quit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            CommandId::Undo => self.dispatch(EditorCommand::Undo),
            CommandId::Redo => self.dispatch(EditorCommand::Redo),
            CommandId::Cut => {
                if let Some(doc) = doc {
                    match copy_active_layer_to_clipboard(
                        &self.doc_store,
                        &self.clipboard_slot,
                        doc.id,
                    ) {
                        Ok((copied, _)) => {
                            if doc.selection.is_some() {
                                self.dispatch(EditorCommand::ClearSelectionPixels);
                            } else if let Some(lid) = doc.active_layer_id {
                                self.dispatch(EditorCommand::DeleteLayer { layer_id: lid });
                            }
                            self.set_feedback(
                                format!("Cut {} × {} px to clipboard", copied.width, copied.height),
                                false,
                            );
                        }
                        Err(err) => self.set_feedback(format!("Cut failed: {err}"), true),
                    }
                }
            }
            CommandId::Copy => {
                if let Some(doc) = doc {
                    match copy_active_layer_to_clipboard(
                        &self.doc_store,
                        &self.clipboard_slot,
                        doc.id,
                    ) {
                        Ok((copied, _)) => self.set_feedback(
                            format!("Copied {} × {} px", copied.width, copied.height),
                            false,
                        ),
                        Err(err) => self.set_feedback(format!("Copy failed: {err}"), true),
                    }
                }
            }
            CommandId::CopyMerged => {
                if let Some(doc) = doc {
                    match copy_merged_document_to_clipboard(
                        &self.doc_store,
                        &self.clipboard_slot,
                        doc.id,
                    ) {
                        Ok(copied) => self.set_feedback(
                            format!("Copied merged {} × {} px", copied.width, copied.height),
                            false,
                        ),
                        Err(err) => self.set_feedback(format!("Copy Merged failed: {err}"), true),
                    }
                }
            }
            CommandId::Paste => {
                self.dispatch(EditorCommand::PasteClipboardLayer {
                    name: None,
                    offset_x: 0,
                    offset_y: 0,
                    center_in_canvas: true,
                });
            }
            CommandId::PasteIntoSelection => {
                self.dispatch(EditorCommand::PasteIntoSelection { name: None });
            }
            CommandId::FreeTransform => {
                if let Some(doc) = doc {
                    self.tools.begin_free_transform(doc);
                    self.set_feedback(
                        "Free Transform: drag handles or edit W/H/Angle (Enter to apply, Esc to cancel)",
                        false,
                    );
                }
            }
            CommandId::SwapColors => self.dispatch(EditorCommand::SwapColors),
            CommandId::ResetColors => self.dispatch(EditorCommand::ResetColors),
            // Image menu
            CommandId::AutoTone => self.dispatch(EditorCommand::ApplyAutoAdjustment {
                kind: AutoAdjustmentKind::AutoTone,
            }),
            CommandId::AutoContrast => self.dispatch(EditorCommand::ApplyAutoAdjustment {
                kind: AutoAdjustmentKind::AutoContrast,
            }),
            CommandId::AutoColor => self.dispatch(EditorCommand::ApplyAutoAdjustment {
                kind: AutoAdjustmentKind::AutoColor,
            }),
            CommandId::Adjust(kind) => {
                let spec = kind.default_spec();
                match kind {
                    AdjustmentMenuKind::Invert | AdjustmentMenuKind::Desaturate => {
                        self.dispatch(EditorCommand::ApplyColorAdjustment { spec });
                    }
                    _ => {
                        self.adjustment_dialog
                            .open(spec, AdjustmentTargetMode::Destructive);
                    }
                }
            }
            CommandId::NewAdjustmentLayer(kind) => {
                let spec = kind.default_spec();
                match kind {
                    AdjustmentMenuKind::Invert | AdjustmentMenuKind::Desaturate => {
                        self.dispatch(EditorCommand::AddAdjustmentLayer {
                            name: Some(spec.label().to_owned()),
                            spec,
                        });
                    }
                    _ => {
                        self.adjustment_dialog
                            .open(spec, AdjustmentTargetMode::NewLayer);
                    }
                }
            }
            CommandId::ImageSize => {
                if let Some(doc) = doc {
                    self.image_size_dialog.open(doc.width, doc.height);
                }
            }
            CommandId::CanvasSize => {
                if let Some(doc) = doc {
                    self.canvas_size_dialog.open(doc.width, doc.height);
                }
            }
            CommandId::ImageRotate90Cw => self.dispatch(EditorCommand::RotateImageDocument {
                kind: QuickTransformKind::Rotate90Cw,
            }),
            CommandId::ImageRotate90Ccw => self.dispatch(EditorCommand::RotateImageDocument {
                kind: QuickTransformKind::Rotate90Ccw,
            }),
            CommandId::ImageRotate180 => self.dispatch(EditorCommand::RotateImageDocument {
                kind: QuickTransformKind::Rotate180,
            }),
            CommandId::ImageFlipHorizontal => self.dispatch(EditorCommand::RotateImageDocument {
                kind: QuickTransformKind::FlipHorizontal,
            }),
            CommandId::ImageFlipVertical => self.dispatch(EditorCommand::RotateImageDocument {
                kind: QuickTransformKind::FlipVertical,
            }),
            CommandId::CropToSelection => self.dispatch(EditorCommand::CropToSelection),
            CommandId::DuplicateDocument => self.dispatch(EditorCommand::DuplicateDocument {
                doc_id: None,
                title: None,
            }),
            // Layer menu
            CommandId::NewLayer => self.dispatch(EditorCommand::AddEmptyLayer { name: None }),
            CommandId::NewLayerGroup => self.dispatch(EditorCommand::AddLayerGroup {
                name: None,
                member_ids: Vec::new(),
            }),
            CommandId::LayerViaCopy => self.dispatch(EditorCommand::LayerViaCopy),
            CommandId::LayerViaCut => self.dispatch(EditorCommand::LayerViaCut),
            CommandId::DuplicateLayer => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::DuplicateLayer { layer_id });
                } else {
                    self.set_feedback("Duplicate Layer: select a layer first", true);
                }
            }
            CommandId::DeleteLayer => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::DeleteLayer { layer_id });
                } else {
                    self.set_feedback("Delete Layer: select a layer first", true);
                }
            }
            CommandId::AddLayerMask => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::AddLayerMask {
                        layer_id,
                        mode: LayerMaskMode::RevealAll,
                    });
                } else {
                    self.set_feedback("Add Layer Mask: select a layer first", true);
                }
            }
            CommandId::AddLayerMaskHideAll => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::AddLayerMask {
                        layer_id,
                        mode: LayerMaskMode::HideAll,
                    });
                }
            }
            CommandId::AddLayerMaskFromSelection => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::AddMaskFromSelection { layer_id });
                }
            }
            CommandId::ApplyLayerMask => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::ApplyLayerMask { layer_id });
                }
            }
            CommandId::DeleteLayerMask => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::RemoveLayerMask { layer_id });
                }
            }
            CommandId::InvertLayerMask => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::InvertLayerMask { layer_id });
                }
            }
            CommandId::LayerRotate90Cw => self.dispatch(EditorCommand::QuickTransformLayer {
                kind: QuickTransformKind::Rotate90Cw,
                target: TransformTargetKind::ActiveLayerOrSelection,
            }),
            CommandId::LayerRotate90Ccw => self.dispatch(EditorCommand::QuickTransformLayer {
                kind: QuickTransformKind::Rotate90Ccw,
                target: TransformTargetKind::ActiveLayerOrSelection,
            }),
            CommandId::LayerRotate180 => self.dispatch(EditorCommand::QuickTransformLayer {
                kind: QuickTransformKind::Rotate180,
                target: TransformTargetKind::ActiveLayerOrSelection,
            }),
            CommandId::LayerFlipHorizontal => self.dispatch(EditorCommand::QuickTransformLayer {
                kind: QuickTransformKind::FlipHorizontal,
                target: TransformTargetKind::ActiveLayerOrSelection,
            }),
            CommandId::LayerFlipVertical => self.dispatch(EditorCommand::QuickTransformLayer {
                kind: QuickTransformKind::FlipVertical,
                target: TransformTargetKind::ActiveLayerOrSelection,
            }),
            CommandId::FitLayerToCanvas => {
                if let Some(layer_id) = doc.and_then(|d| d.active_layer_id) {
                    self.dispatch(EditorCommand::FitLayerToCanvas { layer_id });
                }
            }
            // Select menu
            CommandId::SelectAll => self.dispatch(EditorCommand::SelectAll),
            CommandId::Deselect => self.dispatch(EditorCommand::Deselect),
            CommandId::Reselect => self.dispatch(EditorCommand::Reselect),
            CommandId::InvertSelection => self.dispatch(EditorCommand::InvertSelection),
            CommandId::FillSelectionForeground => self.dispatch(EditorCommand::FillSelection {
                rgba: state.fg_color,
            }),
            CommandId::ClearSelectionPixels => self.dispatch(EditorCommand::ClearSelectionPixels),
            CommandId::ToggleQuickMask => self.dispatch(EditorCommand::ToggleQuickMask),
            CommandId::RepeatLastFilter => {
                if let Some(spec) = self.last_filter.clone() {
                    let label = spec.label();
                    self.dispatch(EditorCommand::ApplyFilter { spec });
                    self.set_feedback(format!("Applied {label}"), false);
                } else {
                    self.set_feedback("No previous filter to repeat", true);
                }
            }
            CommandId::Filter(kind) => {
                self.filter_dialog.open(kind.default_spec());
            }
            CommandId::ClearGuides => {
                self.dispatch(EditorCommand::ClearGuides);
                self.set_feedback("Cleared all guides", false);
            }
            CommandId::ZoomIn => {
                if let Some(doc) = doc
                    && let Some(session) = self.sessions.get_mut(doc.id)
                {
                    let next = next_zoom_step(session.display_zoom, true);
                    session.set_zoom(next, MIN_ZOOM, MAX_ZOOM);
                }
            }
            CommandId::ZoomOut => {
                if let Some(doc) = doc
                    && let Some(session) = self.sessions.get_mut(doc.id)
                {
                    let next = next_zoom_step(session.display_zoom, false);
                    session.set_zoom(next, MIN_ZOOM, MAX_ZOOM);
                }
            }
            CommandId::FitOnScreen => {
                if let Some(doc) = doc
                    && let Some(session) = self.sessions.get_mut(doc.id)
                {
                    session.fit();
                }
            }
            CommandId::ActualPixels => {
                if let Some(doc) = doc
                    && let Some(session) = self.sessions.get_mut(doc.id)
                {
                    session.set_zoom_centered(1.0, MIN_ZOOM, MAX_ZOOM);
                }
            }
            CommandId::ToggleExtras => {
                if let Some(doc) = doc
                    && let Some(session) = self.sessions.get_mut(doc.id)
                {
                    session.extras_visible = !session.extras_visible;
                    let visible = session.extras_visible;
                    self.set_feedback(
                        if visible {
                            "Extras shown"
                        } else {
                            "Extras hidden"
                        },
                        false,
                    );
                }
            }
            CommandId::ToggleRulers => self.dispatch(EditorCommand::ToggleRulers),
            CommandId::ToggleGuides => self.dispatch(EditorCommand::ToggleGuides),
            CommandId::ToggleGrid => self.dispatch(EditorCommand::ToggleGrid),
            CommandId::ToggleSnap => self.dispatch(EditorCommand::ToggleSnap),
            CommandId::TogglePixelGrid => {
                if let Some(doc) = doc
                    && let Some(session) = self.sessions.get_mut(doc.id)
                {
                    session.pixel_grid_visible = !session.pixel_grid_visible;
                }
            }
            CommandId::ToggleColorPanel => {
                self.ui_state.color_visible = !self.ui_state.color_visible;
                if self.ui_state.color_visible {
                    self.ui_state.color_expanded = true;
                }
                self.persist_ui_state();
            }
            CommandId::ToggleLayersPanel => {
                self.ui_state.layers_visible = !self.ui_state.layers_visible;
                if self.ui_state.layers_visible {
                    self.ui_state.layers_expanded = true;
                }
                self.persist_ui_state();
            }
            CommandId::TogglePropertiesPanel => {
                toggle_bottom_panel(&mut self.ui_state, BottomDockTab::Properties);
                self.persist_ui_state();
            }
            CommandId::ToggleHistoryPanel => {
                toggle_bottom_panel(&mut self.ui_state, BottomDockTab::History);
                self.persist_ui_state();
            }
            CommandId::ToggleInfoPanel => {
                toggle_bottom_panel(&mut self.ui_state, BottomDockTab::Info);
                self.persist_ui_state();
            }
            CommandId::ToggleToolPalette => {
                self.ui_state.tool_palette_visible = !self.ui_state.tool_palette_visible;
                self.persist_ui_state();
            }
            CommandId::ToggleOptionsBar => {
                self.ui_state.options_bar_visible = !self.ui_state.options_bar_visible;
                self.persist_ui_state();
            }
            CommandId::TogglePanelTitles => {
                self.ui_state.show_panel_titles = !self.ui_state.show_panel_titles;
                self.persist_ui_state();
            }
            CommandId::ResetPanels => {
                self.ui_state.reset_panels();
                self.persist_ui_state();
                self.set_feedback("Panels reset to default layout", false);
            }
            CommandId::CommandSearch => {
                self.command_search.open();
            }
            CommandId::SelectTool(tool) => {
                if state.active_tool != tool {
                    self.dispatch(EditorCommand::SetActiveTool { tool });
                }
            }
        }
    }
}

fn toggle_bottom_panel(ui_state: &mut WorkspaceUiState, tab: BottomDockTab) {
    let slot = match tab {
        BottomDockTab::Properties => &mut ui_state.properties_visible,
        BottomDockTab::History => &mut ui_state.history_visible,
        BottomDockTab::Info => &mut ui_state.info_visible,
    };
    if *slot && ui_state.bottom_group_tab == tab {
        *slot = false;
    } else {
        *slot = true;
        ui_state.bottom_group_tab = tab;
        ui_state.bottom_group_expanded = true;
    }
    ui_state.ensure_valid_bottom_tab();
}

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if *self.quit.borrow() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Sync OS DPI / HiDPI scaling (GNOME/KDE Wayland/X11, Windows) + theme + sharp visuals
        let scale_state =
            self.dpi_controller
                .sync(ui.ctx(), self.ui_scale_pct, self.font_scale_pct);
        let theme_mode = match self.ui_state.theme {
            ThemeChoice::Dark => ThemeMode::Dark,
            ThemeChoice::Light => ThemeMode::Light,
        };
        self.theme_controller.sync(
            ui.ctx(),
            theme_mode,
            scale_state.effective_font_scale,
            &egui::FontFamily::Proportional,
        );
        apply_sharp_visuals(ui.ctx());

        let state = self.state.borrow().clone();
        self.sessions.sync_documents(&state.documents);
        self.canvas.sync_documents(&state.documents);

        // Record any newly opened document paths in recent files
        let mut recent_changed = false;
        for doc in &state.documents {
            if let Some(path) = doc.path.as_deref().or(doc.save_path.as_deref()) {
                recent_changed |= self.ui_state.record_recent_file(path);
            }
        }
        if recent_changed {
            self.persist_ui_state();
        }

        let active_doc = state
            .documents
            .iter()
            .find(|doc| Some(doc.id) == state.active_doc_id);

        // Poll native async file dialogs
        if let Some(paths) = self.open_file.poll() {
            for path in paths {
                if let Ok(path_str) = path.into_os_string().into_string() {
                    self.ui_state.record_recent_file(&path_str);
                    self.persist_ui_state();
                    self.dispatch(EditorCommand::OpenFile { path: path_str });
                }
            }
        }
        if let Some(Some(path)) = self.save_as_file.poll()
            && let Ok(path_str) = path.into_os_string().into_string()
        {
            self.ui_state.record_recent_file(&path_str);
            self.persist_ui_state();
            self.dispatch(EditorCommand::SaveDocument {
                path: Some(path_str),
            });
            self.set_feedback("Saved document", false);
        }
        if let Some(Some(path)) = self.export_file.poll()
            && let Ok(path_str) = path.into_os_string().into_string()
        {
            self.dispatch(EditorCommand::ExportDocument {
                path: path_str,
                confirm_flatten: true,
                quality: Some(92),
            });
            self.set_feedback("Exported image", false);
        }

        // Poll OS file drag-and-drop
        let drop_poll = poll_file_drop(ui.ctx());
        for path in drop_poll.dropped_paths {
            if let Ok(path_str) = path.into_os_string().into_string() {
                self.ui_state.record_recent_file(&path_str);
                self.persist_ui_state();
                self.dispatch(EditorCommand::OpenFile { path: path_str });
            }
        }

        let modal_open = self.new_document.is_open()
            || self.image_size_dialog.is_open()
            || self.canvas_size_dialog.is_open()
            || self.adjustment_dialog.is_open()
            || self.filter_dialog.is_open()
            || self.command_search.is_open()
            || self.open_file.is_open()
            || self.save_as_file.is_open()
            || self.export_file.is_open()
            || self.pending_close_doc.is_some()
            || self.fg_picker_open
            || self.bg_picker_open;

        // Global shortcut dispatch (Patchy rule: yields when typing, modal open, or dragging)
        let mut pending_cmd =
            commands::poll_shortcut(ui.ctx(), active_doc, self.active_gesture, modal_open);

        let space_panning = !modal_open
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.key_down(egui::Key::Space));

        // 1. Top Menu Bar
        let menu_frame = menus::menu_bar_frame(ui);
        let active_session_snapshot = active_doc.and_then(|d| self.sessions.get(d.id)).cloned();
        let menu_out = menus::show_menu_bar(
            ui,
            menu_frame,
            &state,
            active_doc,
            active_session_snapshot.as_ref(),
            &self.ui_state,
            self.active_gesture,
        );
        if pending_cmd.is_none() {
            pending_cmd = menu_out.command;
        }
        if let Some(path) = menu_out.open_recent {
            self.dispatch(EditorCommand::OpenFile { path });
        }
        if menu_out.clear_recent {
            self.ui_state.recent_files.clear();
            self.persist_ui_state();
        }
        if let Some(theme) = menu_out.set_theme {
            self.ui_state.theme = theme;
            self.persist_ui_state();
        }

        // Brush/Eraser `[` and `]` size stepping shortcuts (Patchy/Photoshop convention)
        if !modal_open
            && !self.active_gesture.is_active()
            && !ui.ctx().egui_wants_keyboard_input()
            && matches!(
                state.active_tool,
                editor_protocol::EditorTool::Brush | editor_protocol::EditorTool::Eraser
            )
        {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::OpenBracket)) {
                self.ui_state.tool_options.step_brush_size(false);
                self.persist_ui_state();
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::CloseBracket)) {
                self.ui_state.tool_options.step_brush_size(true);
                self.persist_ui_state();
            }
        }

        let has_documents = !state.documents.is_empty();

        // When no document is open (blank Home Screen, matching Patchy), hide Options Bar,
        // Status Bar, Left Tool Rail, Right Dock, and Document Tabs — leaving only Menu Bar + Start Panel.
        if has_documents {
            // 2. Top Options Bar (Patchy 1-row 34pt)
            if self.ui_state.options_bar_visible {
                let pending_crop = self.tools.pending_crop();
                let pending_pen_len = self.tools.pending_pen_len();
                let opt_out = options_bar::show_options_bar(
                    ui,
                    &state,
                    active_doc,
                    &mut self.ui_state.tool_options,
                    pending_crop,
                    pending_pen_len,
                    self.tools.pending_transform_mut(),
                    space_panning,
                );
                if pending_cmd.is_none() {
                    pending_cmd = opt_out.command;
                }
                if opt_out.options_changed {
                    self.persist_ui_state();
                }
                if opt_out.apply_crop
                    && let Some(cmd) = self.tools.commit_crop()
                {
                    self.dispatch(cmd);
                    self.set_feedback("Cropped canvas", false);
                }
                if opt_out.cancel_crop {
                    self.tools.cancel_all();
                    self.set_feedback("Crop cancelled", false);
                }
                if opt_out.commit_pen
                    && let Some(cmd) = self.tools.commit_pen(
                        state.fg_color,
                        state.bg_color,
                        &self.ui_state.tool_options,
                        false,
                    )
                {
                    self.dispatch(cmd);
                    self.set_feedback("Created vector path", false);
                }
                if opt_out.cancel_pen {
                    self.tools.cancel_all();
                    self.set_feedback("Path cancelled", false);
                }
                if opt_out.apply_transform
                    && let Some(cmd) = self.tools.commit_free_transform()
                {
                    self.dispatch(cmd);
                    self.set_feedback("Applied Free Transform", false);
                }
                if opt_out.cancel_transform {
                    self.tools.cancel_all();
                    self.set_feedback("Free Transform cancelled", false);
                }
            }

            // 3. Bottom Status Bar (Patchy zoom + doc info + selection + feedback)
            let status_out = status_bar::show_status_bar(
                ui,
                &state,
                active_doc,
                active_session_snapshot.as_ref(),
                self.feedback.as_ref(),
            );
            if pending_cmd.is_none() {
                pending_cmd = status_out.command;
            }
            if let Some(zoom) = status_out.set_zoom
                && let Some(doc) = active_doc
                && let Some(session) = self.sessions.get_mut(doc.id)
            {
                session.set_zoom(zoom, MIN_ZOOM, MAX_ZOOM);
            }

            // 4. Left Tool Palette (Patchy clusters + footer)
            if self.ui_state.tool_palette_visible {
                let rail_out = tool_rail::show_tool_rail(
                    ui,
                    &state,
                    active_doc.is_some(),
                    space_panning,
                    self.active_gesture,
                );
                if pending_cmd.is_none() {
                    pending_cmd = rail_out.command;
                }
                if rail_out.pick_fg_color {
                    self.picker_rgb = [state.fg_color[0], state.fg_color[1], state.fg_color[2]];
                    self.fg_picker_open = true;
                }
                if rail_out.pick_bg_color {
                    self.picker_rgb = [state.bg_color[0], state.bg_color[1], state.bg_color[2]];
                    self.bg_picker_open = true;
                }
            }

            // 5. Right Panel Column (Patchy layout: Color | Layers fill | Properties/History/Info)
            let dock_out = panels::show_right_dock(
                ui,
                &self.doc_store,
                &state,
                active_doc,
                active_session_snapshot.as_ref(),
                &mut self.ui_state,
                &mut self.color_panel,
                &mut self.layers_panel,
                self.active_gesture,
            );
            for cmd in dock_out.commands {
                self.dispatch(cmd);
            }
            if pending_cmd.is_none() {
                pending_cmd = dock_out.ui_command;
            }
            if let Some((layer_id, spec)) = dock_out.edit_adjustment {
                self.adjustment_dialog
                    .open(spec, AdjustmentTargetMode::EditLayer(layer_id));
            }
            if dock_out.ui_state_changed {
                self.persist_ui_state();
            }

            // 6. Document Tabs
            let tabs_out = doc_tabs::show_doc_tabs(
                ui,
                &state.documents,
                state.active_doc_id,
                self.active_gesture,
            );
            if let Some(doc_id) = tabs_out.select_doc {
                self.dispatch(EditorCommand::SelectDocument { doc_id });
            }
            if let Some(doc_id) = tabs_out.close_doc
                && let Some(target) = state.documents.iter().find(|d| d.id == doc_id)
            {
                self.request_close_document(target);
            }
            if let Some(keep_id) = tabs_out.close_others {
                for doc in &state.documents {
                    if doc.id != keep_id && !doc.dirty {
                        self.canvas.evict_document(doc.id);
                        self.dispatch(EditorCommand::CloseDocument { doc_id: doc.id });
                    }
                }
            }
        }

        // 7. Central Panel: Tiled Canvas or Patchy Home / Start Screen
        let palette = active_palette(ui.ctx());
        let canvas_frame = Frame::new().fill(palette.bg_canvas);
        egui::CentralPanel::default()
            .frame(canvas_frame)
            .show(ui, |ui| {
                if let Some(doc) = active_doc {
                    if let Some(session) = self.sessions.get_mut(doc.id) {
                        let preview_rect = self.canvas_size_dialog.live_preview_rect();
                        let live_preview_tex = self
                            .adjustment_dialog
                            .sync_live_preview(ui.ctx(), Some(doc), &self.doc_store)
                            .or_else(|| {
                                self.filter_dialog.sync_live_preview(
                                    ui.ctx(),
                                    Some(doc),
                                    &self.doc_store,
                                )
                            });
                        let canvas_out = self.canvas.show(
                            ui,
                            &state,
                            doc,
                            session,
                            &mut self.tools,
                            &self.ui_state.tool_options,
                            preview_rect,
                            live_preview_tex,
                            space_panning,
                        );
                        self.active_gesture = canvas_out.gesture;
                        for cmd in canvas_out.commands {
                            self.dispatch(cmd);
                        }
                        if let Some(fb) = canvas_out.feedback {
                            self.feedback = Some(fb);
                        }
                    }
                } else {
                    self.active_gesture = ActiveGesture::None;
                    self.tools.cancel_all();
                    let start_out = start_panel::show_start_panel(
                        ui,
                        &self.ui_state.recent_files,
                        &mut self.recent_filter,
                    );
                    if pending_cmd.is_none() {
                        pending_cmd = start_out.command;
                    }
                    if let Some(path) = start_out.open_recent {
                        self.dispatch(EditorCommand::OpenFile { path });
                    }
                    if let Some(path) = start_out.remove_recent
                        && self.ui_state.remove_recent_file(&path)
                    {
                        self.persist_ui_state();
                    }
                    if start_out.clear_recent {
                        self.ui_state.recent_files.clear();
                        self.persist_ui_state();
                    }
                }
            });

        // Execute routed command
        if let Some(cmd_id) = pending_cmd {
            self.execute_command(ui.ctx(), cmd_id, &state, active_doc);
        }

        // Modals: New Document, Image Size, Canvas Size, Color Pickers, Dirty Close Confirm
        if let Some(command) = self.new_document.show(ui.ctx()) {
            self.dispatch(command);
        }
        if let Some(command) = self.image_size_dialog.show(ui.ctx()) {
            self.dispatch(command);
        }
        if let Some(command) = self.canvas_size_dialog.show(ui.ctx()) {
            self.dispatch(command);
        }
        match self.adjustment_dialog.show(ui.ctx(), active_doc) {
            AdjustmentDialogAction::None => {}
            AdjustmentDialogAction::ApplyDestructive(spec) => {
                self.dispatch(EditorCommand::ApplyColorAdjustment { spec });
            }
            AdjustmentDialogAction::AddLayer { name, spec } => {
                self.dispatch(EditorCommand::AddAdjustmentLayer {
                    name: Some(name),
                    spec,
                });
            }
            AdjustmentDialogAction::UpdateLayer { layer_id, spec } => {
                self.dispatch(EditorCommand::UpdateAdjustmentLayer {
                    layer_id,
                    spec,
                    gesture_id: None,
                });
            }
        }
        if let Some((cmd, spec)) = self.filter_dialog.show(ui.ctx(), active_doc) {
            self.last_filter = Some(spec);
            self.dispatch(cmd);
        }
        if let Some(cmd_id) = self
            .command_search
            .show(ui.ctx(), active_doc, self.active_gesture)
        {
            self.execute_command(ui.ctx(), cmd_id, &state, active_doc);
        }
        if color_picker_dialog(
            ui.ctx(),
            "v2-fg-color-picker",
            &mut self.fg_picker_open,
            &mut self.picker_rgb,
        )
        .applied
        {
            self.dispatch(EditorCommand::SetForegroundColor {
                rgba: [
                    self.picker_rgb[0],
                    self.picker_rgb[1],
                    self.picker_rgb[2],
                    255,
                ],
            });
        }
        if color_picker_dialog(
            ui.ctx(),
            "v2-bg-color-picker",
            &mut self.bg_picker_open,
            &mut self.picker_rgb,
        )
        .applied
        {
            self.dispatch(EditorCommand::SetBackgroundColor {
                rgba: [
                    self.picker_rgb[0],
                    self.picker_rgb[1],
                    self.picker_rgb[2],
                    255,
                ],
            });
        }

        if let Some(close_id) = self.pending_close_doc {
            let title = state
                .documents
                .iter()
                .find(|d| d.id == close_id)
                .map_or("Untitled", |d| d.title.as_str());
            let mut open = true;
            match sharp_confirm_dialog(
                ui.ctx(),
                "v2-unsaved-close",
                "Unsaved Changes",
                &format!("Close \"{title}\" without saving your changes?"),
                "Discard & Close",
                "Cancel",
                &mut open,
            ) {
                Some(true) => {
                    self.pending_close_doc = None;
                    self.canvas.evict_document(close_id);
                    self.dispatch(EditorCommand::CloseDocument { doc_id: close_id });
                }
                Some(false) => {
                    self.pending_close_doc = None;
                }
                None if !open => {
                    self.pending_close_doc = None;
                }
                None => {}
            }
        }

        if drop_poll.hovering_count > 0 {
            paint_drop_overlay(
                ui,
                ui.ctx().content_rect(),
                "Drop images to open in Photon Editor v2",
            );
        }

        if let Some(first_frame) = self.first_frame.take() {
            first_frame();
        }
    }
}
