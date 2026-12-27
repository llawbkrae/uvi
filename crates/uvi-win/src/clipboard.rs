//! EN: Minimal clipboard helpers (`CF_UNICODETEXT` only) used by selftest and replay dump.
//! VI: Helper clipboard tối thiểu (chỉ `CF_UNICODETEXT`) dùng cho selftest và dump replay.

use std::mem::size_of;
use std::ptr;
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

const CF_UNICODETEXT: u32 = 13;

/// EN: Reads clipboard Unicode text; returns None when clipboard is busy or has no text.
/// VI: Đọc text Unicode từ clipboard; trả None khi clipboard bận hoặc không có text.
pub fn get_text() -> Option<String> {
    // SAFETY: EN — opens clipboard, reads CF_UNICODETEXT, unlocks and closes on all paths.
    // SAFETY: VI — mở clipboard, đọc CF_UNICODETEXT, mở khoá và đóng ở mọi nhánh.
    unsafe {
        OpenClipboard(None).ok()?;
        let Ok(raw_handle) = GetClipboardData(CF_UNICODETEXT) else {
            let _ = CloseClipboard();
            return None;
        };
        let handle = HGLOBAL(raw_handle.0);
        let ptr = GlobalLock(handle);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return None;
        }
        let mut units = Vec::new();
        let raw = ptr.cast::<u16>();
        let mut index = 0usize;
        while index < 4096 {
            let unit = *raw.add(index);
            if unit == 0 {
                break;
            }
            units.push(unit);
            index += 1;
        }
        let _ = GlobalUnlock(handle);
        let _ = CloseClipboard();
        Some(String::from_utf16_lossy(&units))
    }
}

/// EN: Replaces clipboard Unicode text with `text`; returns true when the system accepted it.
/// VI: Thay text Unicode trong clipboard bằng `text`; trả true khi hệ thống nhận.
pub fn set_text(text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = units.len().saturating_mul(size_of::<u16>());
    // SAFETY: EN — allocates moveable global memory, copies UTF-16, transfers ownership to clipboard.
    // SAFETY: VI — cấp bộ nhớ global moveable, chép UTF-16, chuyển quyền sở hữu cho clipboard.
    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            let _ = CloseClipboard();
            return false;
        };
        let target = GlobalLock(mem);
        if target.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(units.as_ptr(), target.cast::<u16>(), units.len());
        let _ = GlobalUnlock(mem);
        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
