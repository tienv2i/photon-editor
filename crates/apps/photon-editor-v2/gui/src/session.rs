use std::collections::HashMap;
use std::path::{Path, PathBuf};

use editor_protocol::{DocumentId, DocumentSummary};
use egui::Vec2;
use serde::{Deserialize, Serialize};

use crate::tool_options::ToolOptions;

/// Per-document view and overlay state, preserved across tab switches (Patchy `DocumentSession` pattern).
#[derive(Debug, Clone)]
pub struct DocumentSession {
    pub pan: Vec2,
    pub zoom: Option<f32>,
    pub needs_initial_view: bool,
    pub display_zoom: f32,
    pub last_viewport_size: Option<Vec2>,
    pub extras_visible: bool,
    pub pixel_grid_visible: bool,
}

impl Default for DocumentSession {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: None,
            needs_initial_view: true,
            display_zoom: 1.0,
            last_viewport_size: None,
            extras_visible: true,
            pixel_grid_visible: true,
        }
    }
}

impl DocumentSession {
    pub fn fit(&mut self) {
        self.zoom = None;
        self.pan = Vec2::ZERO;
        self.needs_initial_view = false;
    }

    pub fn is_fit(&self) -> bool {
        self.zoom.is_none()
    }

    pub fn set_zoom(&mut self, zoom: f32, min_zoom: f32, max_zoom: f32) {
        if zoom.is_finite() {
            self.zoom = Some(zoom.clamp(min_zoom, max_zoom));
            self.needs_initial_view = false;
        }
    }

    pub fn set_zoom_centered(&mut self, zoom: f32, min_zoom: f32, max_zoom: f32) {
        self.set_zoom(zoom, min_zoom, max_zoom);
        self.pan = Vec2::ZERO;
    }
}

/// Owns all open `DocumentSession`s keyed by `DocumentId`.
#[derive(Debug, Default)]
pub struct SessionStore {
    sessions: HashMap<DocumentId, DocumentSession>,
}

impl SessionStore {
    pub fn sync_documents(&mut self, documents: &[DocumentSummary]) {
        for doc in documents {
            self.sessions.entry(doc.id).or_default();
        }
        self.sessions
            .retain(|id, _| documents.iter().any(|doc| doc.id == *id));
    }

    pub fn get(&self, id: DocumentId) -> Option<&DocumentSession> {
        self.sessions.get(&id)
    }

    pub fn get_mut(&mut self, id: DocumentId) -> Option<&mut DocumentSession> {
        self.sessions.get_mut(&id)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }
}

/// Active canvas pointer gesture lock (Patchy single-gesture rule).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActiveGesture {
    #[default]
    None,
    CanvasPan,
    ToolDrag,
}

impl ActiveGesture {
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Transient status-bar feedback (info confirmation or refusal/error).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusFeedback {
    pub message: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BottomDockTab {
    #[default]
    Properties,
    History,
    Info,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
}

/// Persisted workspace layout state (`ui_state.json`) mirroring Patchy's panel column defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceUiState {
    pub right_dock_width: f32,
    pub color_visible: bool,
    pub color_expanded: bool,
    pub layers_visible: bool,
    pub layers_expanded: bool,
    pub properties_visible: bool,
    pub history_visible: bool,
    pub info_visible: bool,
    pub bottom_group_expanded: bool,
    pub bottom_group_tab: BottomDockTab,
    pub show_panel_titles: bool,
    pub tool_palette_visible: bool,
    pub options_bar_visible: bool,
    pub theme: ThemeChoice,
    pub recent_files: Vec<String>,
    pub tool_options: ToolOptions,
}

impl Default for WorkspaceUiState {
    fn default() -> Self {
        Self {
            right_dock_width: 292.0,
            color_visible: true,
            color_expanded: true,
            layers_visible: true,
            layers_expanded: true,
            properties_visible: true,
            history_visible: true,
            info_visible: true,
            // Patchy default: Color & Layers expanded; Properties/History/Info collapsed at bottom.
            bottom_group_expanded: false,
            bottom_group_tab: BottomDockTab::Properties,
            show_panel_titles: true,
            tool_palette_visible: true,
            options_bar_visible: true,
            theme: ThemeChoice::Dark,
            recent_files: Vec::new(),
            tool_options: ToolOptions::default(),
        }
    }
}

impl WorkspaceUiState {
    pub const MAX_RECENT_FILES: usize = 24;

    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .map(|mut state| {
                state.right_dock_width = state.right_dock_width.clamp(220.0, 460.0);
                state.recent_files.truncate(Self::MAX_RECENT_FILES);
                state
            })
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        let _ = fw_storage::write_json_atomically(self, path);
    }

    pub fn reset_panels(&mut self) {
        let theme = self.theme;
        let recent_files = std::mem::take(&mut self.recent_files);
        let tool_options = self.tool_options.clone();
        *self = Self {
            theme,
            recent_files,
            tool_options,
            ..Self::default()
        };
    }

    pub fn record_recent_file(&mut self, path: &str) -> bool {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return false;
        }
        if self.recent_files.first().map(String::as_str) == Some(trimmed) {
            return false;
        }
        self.recent_files.retain(|entry| entry != trimmed);
        self.recent_files.insert(0, trimmed.to_owned());
        self.recent_files.truncate(Self::MAX_RECENT_FILES);
        true
    }

    pub fn remove_recent_file(&mut self, path: &str) -> bool {
        let before = self.recent_files.len();
        self.recent_files.retain(|entry| entry != path);
        self.recent_files.len() != before
    }

    pub fn has_any_right_panel(&self) -> bool {
        self.color_visible
            || self.layers_visible
            || self.properties_visible
            || self.history_visible
            || self.info_visible
    }

    pub fn ensure_valid_bottom_tab(&mut self) {
        let current_visible = match self.bottom_group_tab {
            BottomDockTab::Properties => self.properties_visible,
            BottomDockTab::History => self.history_visible,
            BottomDockTab::Info => self.info_visible,
        };
        if !current_visible {
            if self.properties_visible {
                self.bottom_group_tab = BottomDockTab::Properties;
            } else if self.history_visible {
                self.bottom_group_tab = BottomDockTab::History;
            } else if self.info_visible {
                self.bottom_group_tab = BottomDockTab::Info;
            }
        }
    }

    pub fn ui_state_path(config_dir: &Path) -> PathBuf {
        config_dir.join("ui_state.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_store_preserves_zoom_and_prunes_closed_docs() {
        let mut store = SessionStore::default();
        let doc1 = DocumentSummary {
            id: DocumentId(1),
            title: "One".to_owned(),
            path: None,
            save_path: None,
            width: 800,
            height: 600,
            canvas_background: None,
            canvas_background_visible: true,
            dirty: false,
            active_layer_id: None,
            active_edit_target: editor_protocol::LayerEditTarget::Pixels,
            selected_layer_ids: Vec::new(),
            layers: Vec::new(),
            history: Vec::new(),
            history_cursor: 0,
            can_undo: false,
            can_redo: false,
            guides: Vec::new(),
            doc_revision: 1,
            selection: None,
            can_reselect: false,
            saved_selections: Vec::new(),
        };
        let mut doc2 = doc1.clone();
        doc2.id = DocumentId(2);
        doc2.title = "Two".to_owned();

        store.sync_documents(&[doc1.clone(), doc2.clone()]);
        assert_eq!(store.len(), 2);

        store
            .get_mut(DocumentId(1))
            .expect("doc1 session")
            .set_zoom(2.0, 0.005, 64.0);
        store.sync_documents(&[doc1]);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get(DocumentId(1)).and_then(|s| s.zoom), Some(2.0));
        assert!(store.get(DocumentId(2)).is_none());
    }

    #[test]
    fn recent_files_deduplicate_and_move_to_front() {
        let mut ui = WorkspaceUiState::default();
        assert!(ui.record_recent_file("/tmp/a.png"));
        assert!(ui.record_recent_file("/tmp/b.png"));
        assert!(ui.record_recent_file("/tmp/a.png"));
        assert_eq!(ui.recent_files, vec!["/tmp/a.png", "/tmp/b.png"]);
        assert!(!ui.record_recent_file("/tmp/a.png"));
    }
}
