use std::io::Write;
use std::path::Path;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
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

pub fn pick_save_path(owner_hwnd: isize, default_name: &str, ext: &str) -> Option<String> {
    let ext_lower = ext.to_ascii_lowercase();
    let label = match ext_lower.as_str() {
        "png" => "PNG Image (*.png)",
        "jpg" => "JPG Image (*.jpg)",
        "jpeg" => "JPEG Image (*.jpeg)",
        "webp" => "WebP Image (*.webp)",
        "pdf" => "PDF Document (*.pdf)",
        _ => "Image File (*.*)",
    };
    let pattern = format!("*.{}", ext_lower);
    let mut filter_w: Vec<u16> = Vec::new();
    filter_w.extend(label.encode_utf16());
    filter_w.push(0);
    filter_w.extend(pattern.encode_utf16());
    filter_w.push(0);
    filter_w.push(0);

    let sanitized: String = default_name
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .take(64)
        .collect();
    let base = if sanitized.trim().is_empty() { "image" } else { sanitized.trim() };
    let initial = format!("{}.{}", base, ext_lower);

    let mut file_buf = vec![0u16; 1024];
    for (i, u) in initial.encode_utf16().take(1020).enumerate() {
        file_buf[i] = u;
    }

    let mut def_ext_w: Vec<u16> = ext_lower.encode_utf16().collect();
    def_ext_w.push(0);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner_hwnd as *mut _),
        lpstrFilter: PCWSTR(filter_w.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrDefExt: PCWSTR(def_ext_w.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let ok = unsafe { GetSaveFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    Some(String::from_utf16_lossy(&file_buf[..end]))
}

pub fn write_image_as(img: &image::DynamicImage, out_path: &Path, ext: &str) -> Result<(), String> {
    match ext.to_ascii_lowercase().as_str() {
        "png" => img
            .save_with_format(out_path, image::ImageFormat::Png)
            .map_err(|e| e.to_string()),
        "jpg" | "jpeg" => img
            .to_rgb8()
            .save_with_format(out_path, image::ImageFormat::Jpeg)
            .map_err(|e| e.to_string()),
        "webp" => img
            .save_with_format(out_path, image::ImageFormat::WebP)
            .map_err(|e| e.to_string()),
        "pdf" => write_image_as_pdf(img, out_path),
        other => Err(format!("Unsupported format: {}", other)),
    }
}

fn write_image_as_pdf(img: &image::DynamicImage, out_path: &Path) -> Result<(), String> {
    let rgb = img.to_rgb8();
    let w = rgb.width();
    let h = rgb.height();

    let mut jpeg_buf: Vec<u8> = Vec::new();
    {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, 92);
        enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    }

    let content = format!("q {} 0 0 {} 0 0 cm /Im0 Do Q\n", w, h);
    let mut pdf: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();

    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let push_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, num: usize, body: &[u8]| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", num).as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };

    push_obj(&mut pdf, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(&mut pdf, &mut offsets, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        3,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>",
            w, h
        )
        .as_bytes(),
    );

    // Object 4: Image XObject
    offsets.push(pdf.len());
    pdf.extend_from_slice(
        format!(
            "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            w,
            h,
            jpeg_buf.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(&jpeg_buf);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    push_obj(
        &mut pdf,
        &mut offsets,
        5,
        format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content).as_bytes(),
    );

    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for off in &offsets {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            offsets.len() + 1,
            xref_offset
        )
        .as_bytes(),
    );

    let mut file = std::fs::File::create(out_path).map_err(|e| e.to_string())?;
    file.write_all(&pdf).map_err(|e| e.to_string())
}
