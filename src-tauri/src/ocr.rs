use crate::models::{ItemKind, OcrEntry, PeggedItem, SharedState};
use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter};
use windows::core::HSTRING;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::{FileAccessMode, StorageFile};

fn file_mtime(path: &str) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn fold_text(s: &str) -> String {
    s.to_lowercase()
}

pub fn index_item_async(app: AppHandle, state: Arc<SharedState>, path: String) {
    std::thread::spawn(move || {
        let mtime = file_mtime(&path);
        if let Ok(idx) = state.ocr_index.lock() {
            if let Some(existing) = idx.get(&path) {
                if existing.modified == mtime {
                    return;
                }
            }
        }

        let text = recognize_image_text(&path).unwrap_or_default();
        let folded = fold_text(&text);

        if let Ok(mut idx) = state.ocr_index.lock() {
            idx.insert(
                path,
                OcrEntry {
                    modified: mtime,
                    text: folded,
                },
            );
        }
        state.save_ocr_index();
        let _ = app.emit("ocr-updated", ());
    });
}

pub fn reindex_all_missing(app: AppHandle, state: Arc<SharedState>) {
    let paths: Vec<String> = state
        .items
        .lock()
        .map(|items| {
            items
                .iter()
                .filter(|i| i.kind == ItemKind::Image)
                .map(|i| i.path.clone())
                .collect()
        })
        .unwrap_or_default();

    for p in paths {
        index_item_async(app.clone(), state.clone(), p);
    }
}

pub fn matches_query(state: &Arc<SharedState>, item: &PeggedItem, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    match item.kind {
        ItemKind::Note | ItemKind::Link => {
            let mut combined = String::new();
            combined.push_str(&item.title);
            combined.push('\n');
            if let Some(ref p) = item.preview_text {
                combined.push_str(p);
                combined.push('\n');
            }
            if let Some(ref u) = item.url {
                combined.push_str(u);
            }
            let folded = fold_text(&combined);
            words.iter().all(|w| folded.contains(w))
        }
        ItemKind::Image | ItemKind::Video => {
            let title_folded = fold_text(&item.title);
            let ocr_text = state
                .ocr_index
                .lock()
                .ok()
                .and_then(|idx| idx.get(&item.path).map(|e| e.text.clone()))
                .unwrap_or_default();
            words
                .iter()
                .all(|w| ocr_text.contains(w) || title_folded.contains(w))
        }
    }
}

fn recognize_image_text(path: &str) -> Option<String> {
    if !Path::new(path).exists() {
        return None;
    }
    let abs = std::fs::canonicalize(path).ok()?;
    let abs_str = abs.to_string_lossy();
    let clean_path = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);

    let hpath = HSTRING::from(clean_path);
    let file = StorageFile::GetFileFromPathAsync(&hpath).ok()?.get().ok()?;
    let stream = file.OpenAsync(FileAccessMode::Read).ok()?.get().ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
    let bitmap = decoder.GetSoftwareBitmapAsync().ok()?.get().ok()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
    let result = engine.RecognizeAsync(&bitmap).ok()?.get().ok()?;
    let text = result.Text().ok()?.to_string_lossy();
    Some(text)
}
