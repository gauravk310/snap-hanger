use crate::clipboard::{hang_new_item, make_thumbnail};
use crate::models::{ItemKind, PeggedItem, SharedState};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;
use uuid::Uuid;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif"];
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov"];

pub fn default_screenshot_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(pics) = dirs::picture_dir() {
        let ss = pics.join("Screenshots");
        if ss.exists() {
            folders.push(ss);
        }
    }
    if let Some(vids) = dirs::video_dir() {
        let cap = vids.join("Captures");
        if cap.exists() {
            folders.push(cap);
        }
    }
    folders
}

pub fn start_screenshot_watcher(app: AppHandle, state: Arc<SharedState>) {
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let Ok(mut watcher) = RecommendedWatcher::new(tx, Config::default()) else {
            return;
        };

        let mut folders = default_screenshot_folders();
        if let Ok(settings) = state.settings.lock() {
            for custom in &settings.custom_watch_folders {
                let p = PathBuf::from(custom);
                if p.exists() && !folders.contains(&p) {
                    folders.push(p);
                }
            }
        }

        for folder in &folders {
            let _ = watcher.watch(folder, RecursiveMode::NonRecursive);
        }

        while let Ok(res) = rx.recv() {
            let Ok(event) = res else { continue };
            handle_fs_event(&app, &state, event);
        }
    });
}

fn handle_fs_event(app: &AppHandle, state: &Arc<SharedState>, event: Event) {
    let watch_on = state
        .settings
        .lock()
        .map(|s| s.active && s.watch_screenshots)
        .unwrap_or(true);
    if !watch_on {
        return;
    }

    match event.kind {
        EventKind::Create(_) | EventKind::Modify(_) => {}
        _ => return,
    }

    for path in event.paths {
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) else {
            continue;
        };
        let is_img = IMAGE_EXTS.contains(&ext.as_str());
        let is_vid = VIDEO_EXTS.contains(&ext.as_str());
        if !is_img && !is_vid {
            continue;
        }

        // Skip if already tracked
        let path_str = path.to_string_lossy().to_string();
        if state
            .items
            .lock()
            .map(|items| items.iter().any(|i| i.path == path_str))
            .unwrap_or(false)
        {
            continue;
        }

        let app_c = app.clone();
        let state_c = state.clone();
        std::thread::spawn(move || {
            if !wait_until_stable(&path) {
                return;
            }
            let id = Uuid::new_v4().to_string();
            let title = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Capture")
                .to_string();
            let created_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);

            if is_img {
                let Some((thumb_path, w, h)) = make_thumbnail(&path, &state_c.thumbs_dir, &id)
                else {
                    return;
                };
                hang_new_item(
                    &app_c,
                    &state_c,
                    PeggedItem {
                        id,
                        kind: ItemKind::Image,
                        path: path.to_string_lossy().to_string(),
                        thumb_path: Some(thumb_path),
                        title,
                        preview_text: None,
                        url: None,
                        tilt: 0.0,
                        pinned: false,
                        held: false,
                        from_inbox: false,
                        width: w,
                        height: h,
                        created_at,
                    },
                );
            } else if is_vid {
                hang_new_item(
                    &app_c,
                    &state_c,
                    PeggedItem {
                        id,
                        kind: ItemKind::Video,
                        path: path.to_string_lossy().to_string(),
                        thumb_path: None,
                        title,
                        preview_text: None,
                        url: None,
                        tilt: 0.0,
                        pinned: false,
                        held: false,
                        from_inbox: false,
                        width: 240,
                        height: 150,
                        created_at,
                    },
                );
            }
        });
    }
}

fn wait_until_stable(path: &Path) -> bool {
    let mut prev_len = 0u64;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(120));
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        let len = meta.len();
        if len > 0 && len == prev_len {
            return true;
        }
        prev_len = len;
    }
    prev_len > 0
}
