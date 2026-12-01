use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    SHFileOperationW, ShellExecuteW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    FO_DELETE, SHFILEOPSTRUCTW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn move_to_recycle_bin(path: &str) -> bool {
    if !Path::new(path).exists() {
        return true;
    }
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    wide.push(0); // double null-terminated

    let mut op = SHFILEOPSTRUCTW {
        hwnd: HWND::default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        fAnyOperationsAborted: false.into(),
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: PCWSTR::null(),
    };

    unsafe { SHFileOperationW(&mut op) == 0 }
}

pub fn open_with_default(target: &str) {
    let mut wide_target: Vec<u16> = target.encode_utf16().collect();
    wide_target.push(0);
    let mut wide_verb: Vec<u16> = "open".encode_utf16().collect();
    wide_verb.push(0);

    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(wide_verb.as_ptr()),
            PCWSTR(wide_target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn reveal_in_explorer(path: &str) {
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path))
        .spawn();
}

pub fn open_in_paint(path: &str) {
    let _ = std::process::Command::new("mspaint.exe").arg(path).spawn();
}
