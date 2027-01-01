//! 应用 logo：`assets/app.ico.b64` 解码出的 ICO（各尺寸 PNG 压缩条目）。
//!
//! - 窗口图标：取最大条目 PNG → `cpui::Bitmap::from_png` → `Options::icon`（标题栏 + 任务栏）
//! - 托盘图标：把 ICO 原样落盘，用 `LoadImageW(LR_LOADFROMFILE)` 加载（Windows 原生支持 PNG 压缩 ICO）

use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::UI::WindowsAndMessaging::{
    LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE,
};

use crate::sys::to_wide;

// 由 build.rs 写入 OUT_DIR（来源 assets/app.ico.b64 解码或 tools/make_icon.py 生成）
pub const ICO_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.ico"));

/// 返回 (ICONIMAGE 字节, 宽度)：取尺寸最大的条目
fn best_entry(ico: &[u8]) -> Option<(&[u8], u32)> {
    if ico.len() < 6 {
        return None;
    }
    let kind = u16::from_le_bytes([ico[2], ico[3]]);
    if kind != 1 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut best: Option<(usize, usize, u32)> = None;
    for i in 0..count {
        let e = 6 + i * 16;
        if e + 16 > ico.len() {
            break;
        }
        let w = if ico[e] == 0 { 256 } else { ico[e] as u32 };
        let size = u32::from_le_bytes([ico[e + 8], ico[e + 9], ico[e + 10], ico[e + 11]]) as usize;
        let off = u32::from_le_bytes([ico[e + 12], ico[e + 13], ico[e + 14], ico[e + 15]]) as usize;
        if off.checked_add(size).is_none_or(|end| end > ico.len()) {
            continue;
        }
        if best.is_none_or(|(_, _, bw)| w > bw) {
            best = Some((off, size, w));
        }
    }
    let (off, size, w) = best?;
    Some((&ico[off..off + size], w))
}

/// 标题栏 / 任务栏用的窗口图标
pub fn load_logo_bitmap() -> Option<cpui::Bitmap> {
    let (png, _) = best_entry(ICO_BYTES)?;
    cpui::Bitmap::from_png(png).ok()
}

/// 托盘图标：从落盘的 app.ico 加载
pub fn load_tray_icon(ico_path: &Path) -> Option<HICON> {
    let w = to_wide(&ico_path.to_string_lossy());
    let h = unsafe {
        LoadImageW(
            HINSTANCE::default(),
            PCWSTR(w.as_ptr()),
            IMAGE_ICON,
            0,
            0,
            LR_LOADFROMFILE | LR_DEFAULTSIZE,
        )
    }
    .ok()?;
    Some(HICON(h.0))
}
