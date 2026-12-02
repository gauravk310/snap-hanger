mod clipboard;
mod models;
mod ocr;
mod shell_ops;
mod watcher;
mod win_overlay;

use models::{AppSettings, HitRect, ItemKind, PeggedItem, SharedState, UndoAction};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[tauri::command]
fn get_items(state: State<'_, Arc<SharedState>>) -> Vec<PeggedItem> {
    state.items.lock().map(|i| i.clone()).unwrap_or_default()
}

#[tauri::command]
fn get_settings(state: State<'_, Arc<SharedState>>) -> AppSettings {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

fn parse_key_code(token: &str) -> Option<Code> {
    match token.trim().to_ascii_uppercase().as_str() {
        "A" => Some(Code::KeyA),
        "B" => Some(Code::KeyB),
        "C" => Some(Code::KeyC),
        "D" => Some(Code::KeyD),
        "E" => Some(Code::KeyE),
        "F" => Some(Code::KeyF),
        "G" => Some(Code::KeyG),
        "H" => Some(Code::KeyH),
        "I" => Some(Code::KeyI),
        "J" => Some(Code::KeyJ),
        "K" => Some(Code::KeyK),
        "L" => Some(Code::KeyL),
        "M" => Some(Code::KeyM),
        "N" => Some(Code::KeyN),
        "O" => Some(Code::KeyO),
        "P" => Some(Code::KeyP),
        "Q" => Some(Code::KeyQ),
        "R" => Some(Code::KeyR),
        "S" => Some(Code::KeyS),
        "T" => Some(Code::KeyT),
        "U" => Some(Code::KeyU),
        "V" => Some(Code::KeyV),
        "W" => Some(Code::KeyW),
        "X" => Some(Code::KeyX),
        "Y" => Some(Code::KeyY),
        "Z" => Some(Code::KeyZ),
        "0" => Some(Code::Digit0),
        "1" => Some(Code::Digit1),
        "2" => Some(Code::Digit2),
        "3" => Some(Code::Digit3),
        "4" => Some(Code::Digit4),
        "5" => Some(Code::Digit5),
        "6" => Some(Code::Digit6),
        "7" => Some(Code::Digit7),
        "8" => Some(Code::Digit8),
        "9" => Some(Code::Digit9),
        "F1" => Some(Code::F1),
        "F2" => Some(Code::F2),
        "F3" => Some(Code::F3),
        "F4" => Some(Code::F4),
        "F5" => Some(Code::F5),
        "F6" => Some(Code::F6),
        "F7" => Some(Code::F7),
        "F8" => Some(Code::F8),
        "F9" => Some(Code::F9),
        "F10" => Some(Code::F10),
        "F11" => Some(Code::F11),
        "F12" => Some(Code::F12),
        "SPACE" => Some(Code::Space),
        "TAB" => Some(Code::Tab),
        "BACKQUOTE" | "`" => Some(Code::Backquote),
        "MINUS" | "-" => Some(Code::Minus),
        "EQUAL" | "=" => Some(Code::Equal),
        "UP" | "ARROWUP" => Some(Code::ArrowUp),
        "DOWN" | "ARROWDOWN" => Some(Code::ArrowDown),
        "LEFT" | "ARROWLEFT" => Some(Code::ArrowLeft),
        "RIGHT" | "ARROWRIGHT" => Some(Code::ArrowRight),
        _ => None,
    }
}

fn parse_shortcut(spec: &str) -> Option<Shortcut> {
    let mut mods = Modifiers::empty();
    let mut key: Option<Code> = None;
    for part in spec.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
        match part.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => mods |= Modifiers::CONTROL,
            "SHIFT" => mods |= Modifiers::SHIFT,
            "ALT" => mods |= Modifiers::ALT,
            "WIN" | "SUPER" | "META" => mods |= Modifiers::SUPER,
            other => {
                key = parse_key_code(other);
            }
        }
    }
    key.map(|code| Shortcut::new(if mods.is_empty() { None } else { Some(mods) }, code))
}

fn sync_global_shortcuts(app: &AppHandle, state: &SharedState) -> Result<(), String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let _ = app.global_shortcut().unregister_all();

    let is_revealed = state.revealed.lock().map(|r| *r).unwrap_or(false);
    if is_revealed && settings.active {
        let _ = app
            .global_shortcut()
            .register(Shortcut::new(None, Code::Escape));
    }

    if !settings.active {
        return Ok(());
    }

    let toggle_sc = parse_shortcut(&settings.toggle_shortcut)
        .ok_or_else(|| format!("Invalid Show/Hide shortcut: {}", settings.toggle_shortcut))?;
    let search_sc = parse_shortcut(&settings.search_shortcut)
        .ok_or_else(|| format!("Invalid Search shortcut: {}", settings.search_shortcut))?;

    app.global_shortcut()
        .register(toggle_sc)
        .map_err(|e| format!("Could not register '{}': {}", settings.toggle_shortcut, e))?;
    if search_sc != toggle_sc {
        app.global_shortcut()
            .register(search_sc)
            .map_err(|e| format!("Could not register '{}': {}", settings.search_shortcut, e))?;
    }
    Ok(())
}

#[tauri::command]
fn open_settings_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html?settings=1".into()))
        .title("Snap Hanger — Shortcuts & Settings")
        .inner_size(430.0, 470.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .center()
        .build();
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let prev = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    if let Ok(mut s) = state.settings.lock() {
        *s = settings.clone();
    }

    if let Err(err) = sync_global_shortcuts(&app, &state) {
        if let Ok(mut s) = state.settings.lock() {
            *s = prev;
        }
        let _ = sync_global_shortcuts(&app, &state);
        return Err(err);
    }

    if !settings.active {
        win_overlay::hide_line(&app, &state);
    }

    state.save_settings();
    let _ = app.emit("settings-updated", settings.clone());
    Ok(settings)
}

#[tauri::command]
fn copy_item(state: State<'_, Arc<SharedState>>, id: String) -> bool {
    let item = state
        .items
        .lock()
        .ok()
        .and_then(|items| items.iter().find(|i| i.id == id).cloned());
    if let Some(it) = item {
        clipboard::copy_item_to_clipboard(&it)
    } else {
        false
    }
}

#[tauri::command]
fn copy_items(state: State<'_, Arc<SharedState>>, ids: Vec<String>) -> bool {
    let items: Vec<PeggedItem> = state
        .items
        .lock()
        .ok()
        .map(|all| {
            all.iter()
                .filter(|i| ids.contains(&i.id))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if items.is_empty() {
        false
    } else {
        clipboard::copy_multiple_to_clipboard(&items)
    }
}

#[tauri::command]
fn toggle_pin(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    if let Ok(mut items) = state.items.lock() {
        if let Some(it) = items.iter_mut().find(|i| i.id == id) {
            it.pinned = !it.pinned;
        }
    }
    state.save_items();
    let _ = app.emit("items-updated", ());
}

#[tauri::command]
fn delete_items(app: AppHandle, state: State<'_, Arc<SharedState>>, ids: Vec<String>) {
    let mut removed: Vec<UndoAction> = Vec::new();
    if let Ok(mut items) = state.items.lock() {
        for id in &ids {
            if let Some(pos) = items.iter().position(|i| &i.id == id) {
                let item = items.remove(pos);
                if item.from_inbox {
                    let _ = shell_ops::move_to_recycle_bin(&item.path);
                }
                removed.push(UndoAction { item, index: pos });
            }
        }
    }
    if !removed.is_empty() {
        if let Ok(mut stack) = state.undo_stack.lock() {
            stack.extend(removed);
        }
        state.save_items();
        let _ = app.emit("items-updated", ());
    }
}

#[tauri::command]
fn undo_delete(app: AppHandle, state: State<'_, Arc<SharedState>>) -> bool {
    let action = state.undo_stack.lock().ok().and_then(|mut s| s.pop());
    if let Some(act) = action {
        if let Ok(mut items) = state.items.lock() {
            let idx = act.index.min(items.len());
            items.insert(idx, act.item);
        }
        state.save_items();
        let _ = app.emit("items-updated", ());
        true
    } else {
        false
    }
}

#[tauri::command]
fn open_item(state: State<'_, Arc<SharedState>>, id: String) {
    let item = state
        .items
        .lock()
        .ok()
        .and_then(|items| items.iter().find(|i| i.id == id).cloned());
    if let Some(it) = item {
        if it.kind == ItemKind::Link {
            if let Some(url) = it.url {
                shell_ops::open_with_default(&url);
                return;
            }
        }
        shell_ops::open_with_default(&it.path);
    }
}

#[tauri::command]
fn reveal_item(state: State<'_, Arc<SharedState>>, id: String) {
    let item = state
        .items
        .lock()
        .ok()
        .and_then(|items| items.iter().find(|i| i.id == id).cloned());
    if let Some(it) = item {
        shell_ops::reveal_in_explorer(&it.path);
    }
}

#[tauri::command]
fn markup_item(state: State<'_, Arc<SharedState>>, id: String) {
    let item = state
        .items
        .lock()
        .ok()
        .and_then(|items| items.iter().find(|i| i.id == id).cloned());
    if let Some(it) = item {
        if it.kind == ItemKind::Image {
            shell_ops::open_in_paint(&it.path);
        } else {
            shell_ops::open_with_default(&it.path);
        }
    }
}

#[tauri::command]
fn update_note_text(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: String,
    new_text: String,
) -> bool {
    let mut updated = false;
    if let Ok(mut items) = state.items.lock() {
        if let Some(it) = items.iter_mut().find(|i| i.id == id) {
            if std::fs::write(&it.path, &new_text).is_ok() {
                let trimmed = new_text.trim();
                it.title = trimmed
                    .lines()
                    .next()
                    .unwrap_or("Note")
                    .chars()
                    .take(60)
                    .collect();
                it.preview_text = Some(trimmed.chars().take(1200).collect());
                updated = true;
            }
        }
    }
    if updated {
        state.save_items();
        let _ = app.emit("items-updated", ());
    }
    updated
}

#[tauri::command]
fn get_item_image_bytes(state: State<'_, Arc<SharedState>>, id: String) -> Result<tauri::ipc::Response, String> {
    let path = state
        .items
        .lock()
        .map_err(|_| "lock failed".to_string())?
        .iter()
        .find(|i| i.id == id && i.kind == ItemKind::Image)
        .map(|i| i.path.clone())
        .ok_or_else(|| "image not found".to_string())?;
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn copy_image_bytes(png_bytes: Vec<u8>) -> bool {
    clipboard::copy_png_bytes_to_clipboard(&png_bytes)
}

#[tauri::command]
fn save_edited_image(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: String,
    png_bytes: Vec<u8>,
) -> bool {
    let Ok(img) = image::load_from_memory(&png_bytes) else {
        return false;
    };
    let mut updated = false;
    if let Ok(mut items) = state.items.lock() {
        if let Some(it) = items.iter_mut().find(|i| i.id == id && i.kind == ItemKind::Image) {
            let path = std::path::Path::new(&it.path);
            let is_jpeg = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg"))
                .unwrap_or(false);
            let saved = if is_jpeg {
                img.to_rgb8().save(path).is_ok()
            } else {
                img.save(path).is_ok()
            };
            if saved {
                if let Some((thumb_path, w, h)) =
                    clipboard::make_thumbnail(path, &state.thumbs_dir, &it.id)
                {
                    it.thumb_path = Some(thumb_path);
                    it.width = w;
                    it.height = h;
                } else {
                    it.width = img.width();
                    it.height = img.height();
                }
                updated = true;
            }
        }
    }
    if updated {
        state.save_items();
        let _ = app.emit("items-updated", ());
    }
    updated
}

#[tauri::command]
async fn save_image_as(
    app: AppHandle,
    state: State<'_, Arc<SharedState>>,
    id: String,
    png_bytes: Vec<u8>,
    format: String,
) -> Result<bool, String> {
    let img = image::load_from_memory(&png_bytes).map_err(|e| e.to_string())?;
    let default_name = state
        .items
        .lock()
        .ok()
        .and_then(|items| items.iter().find(|i| i.id == id).map(|i| i.title.clone()))
        .unwrap_or_else(|| "image".to_string());

    let owner_hwnd = app
        .get_webview_window("line")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);

    tauri::async_runtime::spawn_blocking(move || {
        let Some(chosen) = shell_ops::pick_save_path(owner_hwnd, &default_name, &format) else {
            return Ok(false);
        };
        shell_ops::write_image_as(&img, std::path::Path::new(&chosen), &format)?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn search_items(state: State<'_, Arc<SharedState>>, query: String) -> Vec<String> {
    let words: Vec<String> = ocr::fold_text(&query)
        .split_whitespace()
        .map(String::from)
        .collect();
    let items = state.items.lock().map(|i| i.clone()).unwrap_or_default();
    items
        .iter()
        .filter(|it| ocr::matches_query(&state, it, &words))
        .map(|it| it.id.clone())
        .collect()
}

#[tauri::command]
fn set_hit_rects(state: State<'_, Arc<SharedState>>, rects: Vec<HitRect>) {
    if let Ok(mut r) = state.hit_rects.lock() {
        *r = rects;
    }
}

#[tauri::command]
fn set_overlay_lock(state: State<'_, Arc<SharedState>>, locked: bool) {
    if let Ok(mut l) = state.overlay_locked.lock() {
        *l = locked;
    }
}

#[tauri::command]
fn set_search_active(app: AppHandle, state: State<'_, Arc<SharedState>>, active: bool) {
    if let Ok(mut s) = state.search_active.lock() {
        *s = active;
    }
    if active {
        if let Some(win) = app.get_webview_window("line") {
            let _ = win.set_ignore_cursor_events(false);
            let _ = win.set_focus();
        }
    }
}

#[tauri::command]
fn hide_line_cmd(app: AppHandle, state: State<'_, Arc<SharedState>>) {
    win_overlay::hide_line(&app, &state);
}

#[tauri::command]
fn detach_held_window(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    let item = {
        let Ok(mut items) = state.items.lock() else {
            return;
        };
        if let Some(it) = items.iter_mut().find(|i| i.id == id) {
            it.held = true;
            Some(it.clone())
        } else {
            None
        }
    };
    let Some(it) = item else { return };
    state.save_items();
    let _ = app.emit("items-updated", ());

    let label = format!("held-{}", it.id);
    if app.get_webview_window(&label).is_some() {
        return;
    }
    let url = format!("index.html?held={}", it.id);
    let _ = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
        .title(&it.title)
        .inner_size(320.0, 260.0)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        .skip_taskbar(true)
        .build();
}

#[tauri::command]
fn release_held_window(app: AppHandle, state: State<'_, Arc<SharedState>>, id: String) {
    if let Ok(mut items) = state.items.lock() {
        if let Some(it) = items.iter_mut().find(|i| i.id == id) {
            it.held = false;
        }
    }
    state.save_items();
    let _ = app.emit("items-updated", ());
    let label = format!("held-{}", id);
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.close();
    }
}

fn setup_tray(app: &AppHandle, state: Arc<SharedState>) -> tauri::Result<()> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let toggle_line = MenuItem::with_id(app, "toggle_line", "Show / Hide Line", true, None::<&str>)?;
    let search_line = MenuItem::with_id(app, "search_line", "Search Line", true, None::<&str>)?;
    let open_settings = MenuItem::with_id(app, "open_settings", "Shortcuts & Settings...", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;

    let chk_img = CheckMenuItem::with_id(app, "chk_images", "Hang Copied Images", true, settings.hang_copied_images, None::<&str>)?;
    let chk_txt = CheckMenuItem::with_id(app, "chk_text", "Hang Copied Text", true, settings.hang_copied_text, None::<&str>)?;
    let chk_lnk = CheckMenuItem::with_id(app, "chk_links", "Hang Copied Links", true, settings.hang_copied_links, None::<&str>)?;
    let copy_sub = Submenu::with_items(app, "Hang What You Copy", true, &[&chk_img, &chk_txt, &chk_lnk])?;

    let chk_zoom = CheckMenuItem::with_id(app, "chk_zoom", "Zoom on Hover", true, settings.zoom_on_hover, None::<&str>)?;
    let chk_fs = CheckMenuItem::with_id(app, "chk_fullscreen", "Hide in Fullscreen", true, settings.hide_in_fullscreen, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Snap Hanger", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_line,
            &search_line,
            &open_settings,
            &sep1,
            &copy_sub,
            &chk_zoom,
            &chk_fs,
            &sep2,
            &quit,
        ],
    )?;

    let st = state.clone();
    let _tray = TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Snap Hanger")
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "toggle_line" => {
                let rev = st.revealed.lock().map(|r| *r).unwrap_or(false);
                if rev {
                    win_overlay::hide_line(app, &st);
                } else {
                    win_overlay::reveal_line(app, &st, false);
                }
            }
            "search_line" => {
                win_overlay::reveal_line(app, &st, true);
            }
            "open_settings" => {
                open_settings_window(app.clone());
            }
            "chk_images" => {
                if let Ok(mut s) = st.settings.lock() {
                    s.hang_copied_images = !s.hang_copied_images;
                }
                st.save_settings();
                let _ = app.emit("settings-updated", st.settings.lock().unwrap().clone());
            }
            "chk_text" => {
                if let Ok(mut s) = st.settings.lock() {
                    s.hang_copied_text = !s.hang_copied_text;
                }
                st.save_settings();
                let _ = app.emit("settings-updated", st.settings.lock().unwrap().clone());
            }
            "chk_links" => {
                if let Ok(mut s) = st.settings.lock() {
                    s.hang_copied_links = !s.hang_copied_links;
                }
                st.save_settings();
                let _ = app.emit("settings-updated", st.settings.lock().unwrap().clone());
            }
            "chk_zoom" => {
                if let Ok(mut s) = st.settings.lock() {
                    s.zoom_on_hover = !s.zoom_on_hover;
                }
                st.save_settings();
                let _ = app.emit("settings-updated", st.settings.lock().unwrap().clone());
            }
            "chk_fullscreen" => {
                if let Ok(mut s) = st.settings.lock() {
                    s.hide_in_fullscreen = !s.hide_in_fullscreen;
                }
                st.save_settings();
                let _ = app.emit("settings-updated", st.settings.lock().unwrap().clone());
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = SharedState::new();

    tauri::Builder::default()
        .manage(state.clone())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler({
                    let st = state.clone();
                    move |app, shortcut, event| {
                        if event.state() != ShortcutState::Pressed {
                            return;
                        }
                        if shortcut.key == Code::Escape && shortcut.mods.is_empty() {
                            win_overlay::hide_line(app, &st);
                            return;
                        }
                        let settings = st
                            .settings
                            .lock()
                            .map(|s| s.clone())
                            .unwrap_or_default();
                        if !settings.active {
                            return;
                        }
                        if parse_shortcut(&settings.toggle_shortcut).is_some_and(|s| s == *shortcut) {
                            let rev = st.revealed.lock().map(|r| *r).unwrap_or(false);
                            if rev {
                                win_overlay::hide_line(app, &st);
                            } else {
                                win_overlay::reveal_line(app, &st, false);
                            }
                        } else if parse_shortcut(&settings.search_shortcut).is_some_and(|s| s == *shortcut) {
                            win_overlay::reveal_line(app, &st, true);
                        }
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let handle = app.handle().clone();

            if let Some(win) = app.get_webview_window("line") {
                win_overlay::place_on_active_monitor(&win);
                win_overlay::configure_non_activating(&win);
                let _ = win.set_ignore_cursor_events(true);
            }

            let _ = setup_tray(&handle, state.clone());
            let _ = sync_global_shortcuts(&handle, &state);

            win_overlay::start_hover_watcher(handle.clone(), state.clone());
            clipboard::start_clipboard_watcher(handle.clone(), state.clone());
            watcher::start_screenshot_watcher(handle.clone(), state.clone());
            ocr::reindex_all_missing(handle, state.clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_items,
            get_settings,
            update_settings,
            open_settings_window,
            copy_item,
            copy_items,
            toggle_pin,
            delete_items,
            undo_delete,
            open_item,
            reveal_item,
            markup_item,
            update_note_text,
            get_item_image_bytes,
            copy_image_bytes,
            save_edited_image,
            save_image_as,
            search_items,
            set_hit_rects,
            set_overlay_lock,
            set_search_active,
            hide_line_cmd,
            detach_held_window,
            release_held_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Snap Hanger");
}
