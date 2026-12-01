use crate::models::SharedState;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone, Copy)]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
}

pub fn active_monitor_rect(window: &tauri::WebviewWindow) -> MonitorRect {
    let scale = window.scale_factor().unwrap_or(1.0);
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r: RECT = info.rcMonitor;
            return MonitorRect {
                left: r.left,
                top: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
                scale,
            };
        }
    }
    MonitorRect {
        left: 0,
        top: 0,
        width: (1920.0 * scale) as i32,
        height: (1080.0 * scale) as i32,
        scale,
    }
}

/// Apply WS_EX_NOACTIVATE and WS_EX_TOOLWINDOW so the overlay never steals focus
/// and never appears in Alt+Tab.
pub fn configure_non_activating(window: &tauri::WebviewWindow) {
    if let Ok(hwnd_raw) = window.hwnd() {
        let hwnd = HWND(hwnd_raw.0);
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let new_ex = ex | (WS_EX_NOACTIVATE.0 as i32) | (WS_EX_TOOLWINDOW.0 as i32);
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

pub fn place_on_active_monitor(window: &tauri::WebviewWindow) -> MonitorRect {
    let m = active_monitor_rect(window);
    let _ = window.set_position(PhysicalPosition::new(m.left, m.top));
    let _ = window.set_size(PhysicalSize::new(m.width, m.height));
    m
}

#[allow(dead_code)]
pub fn is_fullscreen_active() -> bool {
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => state != QUNS_ACCEPTS_NOTIFICATIONS,
            Err(_) => false,
        }
    }
}

pub fn reveal_line(app: &AppHandle, state: &Arc<SharedState>, focus_search: bool) {
    if let Some(win) = app.get_webview_window("line") {
        place_on_active_monitor(&win);
        configure_non_activating(&win);
        let _ = win.show();
        let _ = win.set_focus();
    }
    if let Ok(mut rev) = state.revealed.lock() {
        *rev = true;
    }
    let esc_sc = Shortcut::new(None, Code::Escape);
    let _ = app.global_shortcut().register(esc_sc);
    let _ = app.emit("line-revealed", focus_search);
}

pub fn hide_line(app: &AppHandle, state: &Arc<SharedState>) {
    if let Ok(mut rev) = state.revealed.lock() {
        if !*rev {
            return;
        }
        *rev = false;
    }
    let esc_sc = Shortcut::new(None, Code::Escape);
    let _ = app.global_shortcut().unregister(esc_sc);
    if let Ok(mut s) = state.search_active.lock() {
        *s = false;
    }
    if let Some(win) = app.get_webview_window("line") {
        let _ = win.set_ignore_cursor_events(true);
    }
    let _ = app.emit("line-hidden", ());
}

/// Polls cursor position at ~30fps to dynamically toggle click-through
/// (`set_ignore_cursor_events`) based on `hit_rects` while the line is revealed.
pub fn start_hover_watcher(app: AppHandle, state: Arc<SharedState>) {
    std::thread::spawn(move || {
        let mut last_ignore = true;

        loop {
            std::thread::sleep(Duration::from_millis(32));

            let Some(win) = app.get_webview_window("line") else {
                continue;
            };

            let is_revealed = state.revealed.lock().map(|r| *r).unwrap_or(false);
            if !is_revealed {
                if !last_ignore {
                    let _ = win.set_ignore_cursor_events(true);
                    last_ignore = true;
                }
                continue;
            }

            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }

            let m = active_monitor_rect(&win);
            let is_locked = state.overlay_locked.lock().map(|l| *l).unwrap_or(false);

            // Convert physical cursor coords to logical coords relative to window top-left
            let lx = (pt.x - m.left) as f64 / m.scale;
            let ly = (pt.y - m.top) as f64 / m.scale;

            let over_hit = state
                .hit_rects
                .lock()
                .map(|rects| {
                    rects.iter().any(|r| {
                        lx >= r.x && lx <= r.x + r.width && ly >= r.y && ly <= r.y + r.height
                    })
                })
                .unwrap_or(false);

            let should_ignore = !over_hit && !is_locked;
            if should_ignore != last_ignore {
                let _ = win.set_ignore_cursor_events(should_ignore);
                last_ignore = should_ignore;
            }
        }
    });
}
