use crate::models::{ItemKind, PeggedItem, SharedState};
use crate::ocr;
use image::{DynamicImage, ImageBuffer, Rgba};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_BITFIELDS, BI_RGB};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::DROPFILES;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    TranslateMessage, HWND_MESSAGE, MSG, WM_CLIPBOARDUPDATE, WNDCLASSW,
};

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;

static mut APP_CTX: Option<(AppHandle, Arc<SharedState>)> = None;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn random_tilt() -> f64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let norm = (nanos % 1000) as f64 / 1000.0;
    (norm * 5.0) - 2.5
}

fn image_fingerprint(img: &DynamicImage) -> u64 {
    let thumb = img.thumbnail(128, 128).to_rgba8();
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in &img.width().to_le_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    for &b in &img.height().to_le_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    for &b in thumb.as_raw() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub fn make_thumbnail(src: &Path, thumbs_dir: &Path, id: &str) -> Option<(String, u32, u32)> {
    let img = image::open(src).ok()?;
    let w = img.width();
    let h = img.height();
    let thumb = img.thumbnail(480, 360);
    let thumb_path = thumbs_dir.join(format!("{}.png", id));
    thumb.save(&thumb_path).ok()?;
    Some((thumb_path.to_string_lossy().to_string(), w, h))
}

pub fn hang_new_item(app: &AppHandle, state: &Arc<SharedState>, mut item: PeggedItem) {
    if item.kind == ItemKind::Image {
        if let Ok(img) = image::open(&item.path) {
            let fp = image_fingerprint(&img);
            let now = std::time::Instant::now();
            if let Ok(mut recent) = state.recent_image_hashes.lock() {
                recent.retain(|(_, t)| now.duration_since(*t).as_secs() < 10);
                if recent.iter().any(|(h, _)| *h == fp) {
                    // Duplicate image (e.g. Win+Shift+S copied to clipboard AND saved to Screenshots)
                    if item.from_inbox {
                        let _ = std::fs::remove_file(&item.path);
                    }
                    if let Some(ref tp) = item.thumb_path {
                        let _ = std::fs::remove_file(tp);
                    }
                    return;
                }
                recent.push((fp, now));
            }
        }
    }

    let max_loose = state
        .settings
        .lock()
        .map(|s| s.max_loose_items)
        .unwrap_or(8);

    {
        let Ok(mut items) = state.items.lock() else {
            return;
        };
        // Avoid duplicate path
        if items.iter().any(|existing| existing.path == item.path) {
            return;
        }
        // Insert newest at the end of the line (or keep pinned on the left)
        if item.tilt == 0.0 {
            item.tilt = random_tilt();
        }
        items.push(item.clone());

        // Trim oldest loose items beyond max_loose
        loop {
            let loose_count = items.iter().filter(|i| !i.pinned && !i.held).count();
            if loose_count <= max_loose {
                break;
            }
            if let Some(pos) = items.iter().position(|i| !i.pinned && !i.held) {
                items.remove(pos);
            } else {
                break;
            }
        }
    }

    state.save_items();
    let _ = app.emit("items-updated", ());

    // Kick off background OCR for images
    if item.kind == ItemKind::Image {
        ocr::index_item_async(app.clone(), state.clone(), item.path);
    }
}

pub fn start_clipboard_watcher(app: AppHandle, state: Arc<SharedState>) {
    std::thread::spawn(move || unsafe {
        APP_CTX = Some((app, state));
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("SnapHangerClipboardListener");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("SnapHangerClipboard"),
            Default::default(),
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            hinstance,
            None,
        )
        .unwrap_or(HWND::default());

        if !hwnd.0.is_null() {
            let _ = AddClipboardFormatListener(hwnd);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        std::thread::sleep(std::time::Duration::from_millis(35));
        if let Some((ref app, ref state)) = APP_CTX {
            handle_clipboard_update(hwnd, app, state);
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn handle_clipboard_update(hwnd: HWND, app: &AppHandle, state: &Arc<SharedState>) {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    if !settings.active
        || (!settings.hang_copied_images && !settings.hang_copied_text && !settings.hang_copied_links)
    {
        return;
    }

    let self_fmt = RegisterClipboardFormatW(w!("SnapHangerSelfCopy"));
    let excl_fmt = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
    let hist_fmt = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
    let png_fmt = RegisterClipboardFormatW(w!("PNG"));

    if OpenClipboard(hwnd).is_err() {
        return;
    }

    // Ignore self-copies and password-manager concealed entries
    let is_self = self_fmt != 0 && IsClipboardFormatAvailable(self_fmt).is_ok();
    let is_excluded = excl_fmt != 0 && IsClipboardFormatAvailable(excl_fmt).is_ok();
    let mut allow_history = true;
    if hist_fmt != 0 && IsClipboardFormatAvailable(hist_fmt).is_ok() {
        if let Ok(h) = GetClipboardData(hist_fmt) {
            let ptr = GlobalLock(HGLOBAL(h.0));
            if !ptr.is_null() {
                let val = *(ptr as *const u32);
                if val == 0 {
                    allow_history = false;
                }
                let _ = GlobalUnlock(HGLOBAL(h.0));
            }
        }
    }

    if is_self || is_excluded || !allow_history {
        let _ = CloseClipboard();
        return;
    }

    let has_text = IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok();
    let has_hdrop = IsClipboardFormatAvailable(CF_HDROP).is_ok();
    let has_png = png_fmt != 0 && IsClipboardFormatAvailable(png_fmt).is_ok();
    let has_dib = IsClipboardFormatAvailable(CF_DIB).is_ok();

    // 1) Image capture (when not a file drop or plain text copy)
    if settings.hang_copied_images && !has_hdrop && !has_text && (has_png || has_dib) {
        let mut saved_path: Option<String> = None;
        let id = Uuid::new_v4().to_string();
        let dest = state.captures_dir.join(format!("clip-{}.png", id));

        if has_png {
            if let Ok(h) = GetClipboardData(png_fmt) {
                let hg = HGLOBAL(h.0);
                let size = GlobalSize(hg);
                let ptr = GlobalLock(hg);
                if !ptr.is_null() && size > 0 && size < 64 * 1024 * 1024 {
                    let bytes = std::slice::from_raw_parts(ptr as *const u8, size);
                    if std::fs::write(&dest, bytes).is_ok() {
                        saved_path = Some(dest.to_string_lossy().to_string());
                    }
                    let _ = GlobalUnlock(hg);
                }
            }
        } else if has_dib {
            if let Ok(h) = GetClipboardData(CF_DIB) {
                let hg = HGLOBAL(h.0);
                let size = GlobalSize(hg);
                let ptr = GlobalLock(hg);
                if !ptr.is_null() && size > std::mem::size_of::<BITMAPINFOHEADER>() {
                    let bytes = std::slice::from_raw_parts(ptr as *const u8, size);
                    if let Some(img) = dib_to_image(bytes) {
                        if img.save(&dest).is_ok() {
                            saved_path = Some(dest.to_string_lossy().to_string());
                        }
                    }
                    let _ = GlobalUnlock(hg);
                }
            }
        }

        let _ = CloseClipboard();

        if let Some(path) = saved_path {
            if let Some((thumb_path, w, h)) = make_thumbnail(Path::new(&path), &state.thumbs_dir, &id)
            {
                hang_new_item(
                    app,
                    state,
                    PeggedItem {
                        id,
                        kind: ItemKind::Image,
                        path,
                        thumb_path: Some(thumb_path),
                        title: "Clipboard Image".into(),
                        preview_text: None,
                        url: None,
                        tilt: random_tilt(),
                        pinned: false,
                        held: false,
                        from_inbox: true,
                        width: w,
                        height: h,
                        created_at: now_secs(),
                    },
                );
            }
        }
        return;
    }

    // 2) Text / Link capture
    if (settings.hang_copied_text || settings.hang_copied_links) && has_text && !has_hdrop {
        let mut text_val: Option<String> = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let hg = HGLOBAL(h.0);
            let ptr = GlobalLock(hg);
            if !ptr.is_null() {
                let wide = ptr as *const u16;
                let mut len = 0usize;
                while *wide.add(len) != 0 && len < 200_000 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(wide, len);
                text_val = Some(String::from_utf16_lossy(slice));
                let _ = GlobalUnlock(hg);
            }
        }
        let _ = CloseClipboard();

        if let Some(raw) = text_val {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return;
            }
            let is_single_url = !trimmed.contains(char::is_whitespace)
                && (trimmed.starts_with("http://") || trimmed.starts_with("https://"));

            if is_single_url && settings.hang_copied_links {
                let id = Uuid::new_v4().to_string();
                let dest = state.captures_dir.join(format!("link-{}.txt", id));
                if std::fs::write(&dest, trimmed).is_ok() {
                    let host = trimmed
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .split('/')
                        .next()
                        .unwrap_or(trimmed)
                        .to_string();
                    hang_new_item(
                        app,
                        state,
                        PeggedItem {
                            id,
                            kind: ItemKind::Link,
                            path: dest.to_string_lossy().to_string(),
                            thumb_path: None,
                            title: host,
                            preview_text: Some(trimmed.to_string()),
                            url: Some(trimmed.to_string()),
                            tilt: random_tilt(),
                            pinned: false,
                            held: false,
                            from_inbox: true,
                            width: 180,
                            height: 150,
                            created_at: now_secs(),
                        },
                    );
                }
            } else if !is_single_url && settings.hang_copied_text {
                let id = Uuid::new_v4().to_string();
                let dest = state.captures_dir.join(format!("note-{}.txt", id));
                if std::fs::write(&dest, &raw).is_ok() {
                    let first_line = trimmed.lines().next().unwrap_or("Note").chars().take(60).collect();
                    let preview: String = trimmed.chars().take(1200).collect();
                    hang_new_item(
                        app,
                        state,
                        PeggedItem {
                            id,
                            kind: ItemKind::Note,
                            path: dest.to_string_lossy().to_string(),
                            thumb_path: None,
                            title: first_line,
                            preview_text: Some(preview),
                            url: None,
                            tilt: random_tilt(),
                            pinned: false,
                            held: false,
                            from_inbox: true,
                            width: 180,
                            height: 180,
                            created_at: now_secs(),
                        },
                    );
                }
            }
        }
        return;
    }

    let _ = CloseClipboard();
}

fn dib_to_image(bytes: &[u8]) -> Option<DynamicImage> {
    if bytes.len() < std::mem::size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let header: BITMAPINFOHEADER =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const BITMAPINFOHEADER) };
    let w = header.biWidth.unsigned_abs();
    let h = header.biHeight.unsigned_abs();
    let top_down = header.biHeight < 0;
    let bpp = header.biBitCount;
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return None;
    }

    let mut offset = header.biSize as usize;
    if header.biCompression == BI_BITFIELDS.0 && header.biSize == 40 {
        offset += 12;
    }
    if bytes.len() <= offset {
        return None;
    }
    let pixels = &bytes[offset..];

    if (bpp == 32 || bpp == 24) && (header.biCompression == BI_RGB.0 || header.biCompression == BI_BITFIELDS.0) {
        let bytes_per_pixel = (bpp / 8) as usize;
        let stride = ((w as usize * bpp as usize + 31) / 32) * 4;
        if pixels.len() < stride * (h as usize) {
            return None;
        }
        let mut buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(w, h);
        for y in 0..h {
            let src_y = if top_down { y } else { h - 1 - y };
            let row = &pixels[(src_y as usize) * stride..];
            for x in 0..w {
                let idx = (x as usize) * bytes_per_pixel;
                let b = row[idx];
                let g = row[idx + 1];
                let r = row[idx + 2];
                let a = if bytes_per_pixel == 4 { row[idx + 3] } else { 255 };
                buf.put_pixel(x, y, Rgba([r, g, b, if a == 0 && bytes_per_pixel == 4 { 255 } else { a }]));
            }
        }
        return Some(DynamicImage::ImageRgba8(buf));
    }
    None
}

pub fn copy_item_to_clipboard(item: &PeggedItem) -> bool {
    match item.kind {
        ItemKind::Note | ItemKind::Link => {
            let text = std::fs::read_to_string(&item.path)
                .ok()
                .or_else(|| item.url.clone())
                .or_else(|| item.preview_text.clone())
                .unwrap_or_default();
            set_clipboard_text(&text)
        }
        ItemKind::Image => set_clipboard_image_and_file(Path::new(&item.path)),
        ItemKind::Video => set_clipboard_files(&[item.path.clone()]),
    }
}

pub fn copy_multiple_to_clipboard(items: &[PeggedItem]) -> bool {
    if items.len() == 1 {
        return copy_item_to_clipboard(&items[0]);
    }
    if items.iter().all(|i| matches!(i.kind, ItemKind::Note | ItemKind::Link)) {
        let joined: Vec<String> = items
            .iter()
            .filter_map(|i| std::fs::read_to_string(&i.path).ok())
            .collect();
        return set_clipboard_text(&joined.join("\n\n"));
    }
    let paths: Vec<String> = items.iter().map(|i| i.path.clone()).collect();
    set_clipboard_files(&paths)
}

unsafe fn mark_self_copy() {
    let self_fmt = RegisterClipboardFormatW(w!("SnapHangerSelfCopy"));
    if self_fmt != 0 {
        if let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, 1) {
            let ptr = GlobalLock(hg);
            if !ptr.is_null() {
                *(ptr as *mut u8) = 1;
                let _ = GlobalUnlock(hg);
                let _ = SetClipboardData(self_fmt, HANDLE(hg.0));
            }
        }
    }
}

fn set_clipboard_text(text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        mark_self_copy();
        let ok = if let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hg);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
                let _ = GlobalUnlock(hg);
                SetClipboardData(CF_UNICODETEXT, HANDLE(hg.0)).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

fn set_clipboard_image_and_file(path: &Path) -> bool {
    let Ok(img) = image::open(path) else {
        return set_clipboard_files(&[path.to_string_lossy().to_string()]);
    };
    set_clipboard_image_rgba(&img.to_rgba8(), Some(path))
}

pub fn copy_png_bytes_to_clipboard(bytes: &[u8]) -> bool {
    let Ok(img) = image::load_from_memory(bytes) else {
        return false;
    };
    set_clipboard_image_rgba(&img.to_rgba8(), None)
}

fn set_clipboard_image_rgba(rgba: &image::RgbaImage, file_path: Option<&Path>) -> bool {
    let w = rgba.width();
    let h = rgba.height();
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let pixel_size = (w as usize) * (h as usize) * 4;
    let total = header_size + pixel_size;

    let header = BITMAPINFOHEADER {
        biSize: header_size as u32,
        biWidth: w as i32,
        biHeight: -(h as i32), // top-down
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: pixel_size as u32,
        ..Default::default()
    };

    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        mark_self_copy();

        let mut ok = false;
        if let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, total) {
            let ptr = GlobalLock(hg) as *mut u8;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(&header as *const _ as *const u8, ptr, header_size);
                let dst = std::slice::from_raw_parts_mut(ptr.add(header_size), pixel_size);
                for (i, px) in rgba.pixels().enumerate() {
                    let o = i * 4;
                    dst[o] = px[2];     // B
                    dst[o + 1] = px[1]; // G
                    dst[o + 2] = px[0]; // R
                    dst[o + 3] = px[3]; // A
                }
                let _ = GlobalUnlock(hg);
                ok = SetClipboardData(CF_DIB, HANDLE(hg.0)).is_ok();
            }
        }
        // Also attach CF_HDROP so Explorer / apps accepting files work
        if let Some(p) = file_path {
            if let Some(hdrop_handle) = alloc_hdrop(&[p.to_string_lossy().to_string()]) {
                let _ = SetClipboardData(CF_HDROP, hdrop_handle);
            }
        }
        let _ = CloseClipboard();
        ok
    }
}

fn set_clipboard_files(paths: &[String]) -> bool {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        mark_self_copy();
        let ok = if let Some(h) = alloc_hdrop(paths) {
            SetClipboardData(CF_HDROP, h).is_ok()
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

unsafe fn alloc_hdrop(paths: &[String]) -> Option<HANDLE> {
    let mut wide_list: Vec<u16> = Vec::new();
    for p in paths {
        wide_list.extend(p.encode_utf16());
        wide_list.push(0);
    }
    wide_list.push(0); // double null terminator

    let df_size = std::mem::size_of::<DROPFILES>();
    let total = df_size + wide_list.len() * 2;
    let hg = GlobalAlloc(GMEM_MOVEABLE, total).ok()?;
    let ptr = GlobalLock(hg) as *mut u8;
    if ptr.is_null() {
        return None;
    }
    let df = DROPFILES {
        pFiles: df_size as u32,
        fWide: true.into(),
        ..Default::default()
    };
    std::ptr::copy_nonoverlapping(&df as *const _ as *const u8, ptr, df_size);
    std::ptr::copy_nonoverlapping(
        wide_list.as_ptr() as *const u8,
        ptr.add(df_size),
        wide_list.len() * 2,
    );
    let _ = GlobalUnlock(hg);
    Some(HANDLE(hg.0))
}

#[allow(dead_code)]
fn _unused_pcwstr(_: PCWSTR) {}
