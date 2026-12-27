//! J1/H8 — autostart bằng `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//!
//! Chọn `Run` thay vì Task Scheduler / Startup folder ([docs/13 §2.10 dòng 11](../../../docs/13-quyet-dinh-kien-truc.md)):
//! một key, gỡ dễ, truyền được `--startup`. Giá phải trả: không delay được tới khi shell sẵn
//! sàng, nên `--startup` tự ngủ 3 giây (docs/08 §3.4).

use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

use crate::WinError;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("uvi");

/// Giá trị ghi vào `Run`: `"<đường dẫn exe>" --startup`.
///
/// Có ngoặc kép vì đường dẫn thật có thể có dấu cách (`C:\Program Files\...`).
pub fn command_line(exe: &Path) -> String {
    format!("\"{}\" --startup", exe.display())
}

/// Bật/tắt autostart. Idempotent: bật khi đã bật vẫn thành công.
pub fn set_autostart(enabled: bool) -> Result<(), WinError> {
    let exe = std::env::current_exe().map_err(|_| WinError::NoAutostart)?;
    // SAFETY: mở khoá của chính người dùng, quyền ghi tối thiểu; mọi nhánh đều đóng key.
    unsafe {
        let mut key = HKEY_CURRENT_USER;
        let open = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            None,
            KEY_SET_VALUE,
            std::ptr::from_mut(&mut key),
        );
        if open != ERROR_SUCCESS {
            return Err(WinError::NoAutostart);
        }

        let status = if enabled {
            let value = command_line(&exe);
            if read_value().is_some_and(|current| current == value) {
                let _ = RegCloseKey(key);
                return Ok(());
            }
            // EN: `REG_SZ` must be NUL-terminated, so append a trailing 0 unit.
            // VI: `REG_SZ` phải kết thúc bằng NUL, nên nối thêm một unit 0.
            let utf16: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(
                utf16.as_ptr().cast::<u8>(),
                utf16.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(key, VALUE_NAME, None, REG_SZ, Some(bytes))
        } else {
            RegDeleteValueW(key, VALUE_NAME)
        };
        let _ = RegCloseKey(key);
        if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(WinError::NoAutostart)
        }
    }
}

/// Đang có autostart trỏ tới **đúng exe này** không.
pub fn is_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    read_value().is_some_and(|v| v == command_line(&exe))
}

/// Đọc giá trị hiện tại; `None` = chưa có hoặc không đọc được.
pub fn read_value() -> Option<String> {
    // SAFETY: mở khoá đọc; buffer được cấp phát theo kích thước Windows báo về.
    unsafe {
        let mut key = HKEY_CURRENT_USER;
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            None,
            KEY_QUERY_VALUE,
            std::ptr::from_mut(&mut key),
        ) != ERROR_SUCCESS
        {
            return None;
        }

        let mut size = 0u32;
        let mut kind = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
        let probe = RegQueryValueExW(
            key,
            VALUE_NAME,
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        );
        if probe != ERROR_SUCCESS || size == 0 {
            let _ = RegCloseKey(key);
            return None;
        }

        let mut buf = vec![0u8; usize::try_from(size).ok()?];
        let read = RegQueryValueExW(
            key,
            VALUE_NAME,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        if read != ERROR_SUCCESS {
            return None;
        }

        let units: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn j1_command_line_co_ngoac_kep_va_co_startup() {
        let line = command_line(Path::new(r"C:\Program Files\uvi\uvi.exe"));
        assert_eq!(line, r#""C:\Program Files\uvi\uvi.exe" --startup"#);
        assert!(line.contains("--startup"), "phai truyen co --startup");
        assert!(line.starts_with('"') && line.ends_with("--startup"));
    }
}
