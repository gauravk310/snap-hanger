use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Image,
    Video,
    Note,
    Link,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeggedItem {
    pub id: String,
    pub kind: ItemKind,
    pub path: String,
    pub thumb_path: Option<String>,
    pub title: String,
    pub preview_text: Option<String>,
    pub url: Option<String>,
    pub tilt: f64,
    pub pinned: bool,
    pub held: bool,
    pub from_inbox: bool,
    pub width: u32,
    pub height: u32,
    pub created_at: u64,
}

fn default_true() -> bool {
    true
}

fn default_toggle_shortcut() -> String {
    "Ctrl+Shift+H".to_string()
}

fn default_search_shortcut() -> String {
    "Ctrl+Alt+F".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default = "default_toggle_shortcut")]
    pub toggle_shortcut: String,
    #[serde(default = "default_search_shortcut")]
    pub search_shortcut: String,
    pub hang_copied_images: bool,
    pub hang_copied_text: bool,
    pub hang_copied_links: bool,
    pub max_loose_items: usize,
    pub zoom_on_hover: bool,
    pub sound_on: bool,
    pub hide_in_fullscreen: bool,
    pub watch_screenshots: bool,
    pub custom_watch_folders: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active: true,
            toggle_shortcut: default_toggle_shortcut(),
            search_shortcut: default_search_shortcut(),
            hang_copied_images: true,
            hang_copied_text: false,
            hang_copied_links: false,
            max_loose_items: 8,
            zoom_on_hover: true,
            sound_on: true,
            hide_in_fullscreen: true,
            watch_screenshots: true,
            custom_watch_folders: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct UndoAction {
    pub item: PeggedItem,
    pub index: usize,
}

pub struct SharedState {
    pub items: Mutex<Vec<PeggedItem>>,
    pub settings: Mutex<AppSettings>,
    pub undo_stack: Mutex<Vec<UndoAction>>,
    pub hit_rects: Mutex<Vec<HitRect>>,
    pub revealed: Mutex<bool>,
    pub overlay_locked: Mutex<bool>,
    pub search_active: Mutex<bool>,
    pub ocr_index: Mutex<HashMap<String, OcrEntry>>,
    pub recent_image_hashes: Mutex<Vec<(u64, Instant)>>,
    pub data_dir: PathBuf,
    pub captures_dir: PathBuf,
    pub thumbs_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrEntry {
    pub modified: u64,
    pub text: String,
}

impl SharedState {
    pub fn new() -> Arc<Self> {
        let base = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("SnapHanger");
        let captures_dir = base.join("Captures");
        let thumbs_dir = base.join("Thumbs");
        let _ = std::fs::create_dir_all(&captures_dir);
        let _ = std::fs::create_dir_all(&thumbs_dir);

        let settings = Self::load_json::<AppSettings>(&base.join("settings.json")).unwrap_or_default();
        let mut items = Self::load_json::<Vec<PeggedItem>>(&base.join("items.json")).unwrap_or_default();
        // Keep only items whose underlying file still exists
        items.retain(|it| std::path::Path::new(&it.path).exists());
        let ocr_index =
            Self::load_json::<HashMap<String, OcrEntry>>(&base.join("SearchIndex.json"))
                .unwrap_or_default();

        Arc::new(Self {
            items: Mutex::new(items),
            settings: Mutex::new(settings),
            undo_stack: Mutex::new(Vec::new()),
            hit_rects: Mutex::new(Vec::new()),
            revealed: Mutex::new(false),
            overlay_locked: Mutex::new(false),
            search_active: Mutex::new(false),
            ocr_index: Mutex::new(ocr_index),
            recent_image_hashes: Mutex::new(Vec::new()),
            data_dir: base,
            captures_dir,
            thumbs_dir,
        })
    }

    fn load_json<T: for<'de> Deserialize<'de>>(path: &PathBuf) -> Option<T> {
        let data = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&data).ok()
    }

    pub fn save_items(&self) {
        if let Ok(items) = self.items.lock() {
            if let Ok(json) = serde_json::to_string_pretty(&*items) {
                let _ = std::fs::write(self.data_dir.join("items.json"), json);
            }
        }
    }

    pub fn save_settings(&self) {
        if let Ok(settings) = self.settings.lock() {
            if let Ok(json) = serde_json::to_string_pretty(&*settings) {
                let _ = std::fs::write(self.data_dir.join("settings.json"), json);
            }
        }
    }

    pub fn save_ocr_index(&self) {
        if let Ok(idx) = self.ocr_index.lock() {
            if let Ok(json) = serde_json::to_string(&*idx) {
                let _ = std::fs::write(self.data_dir.join("SearchIndex.json"), json);
            }
        }
    }
}
