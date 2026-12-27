//! EN: I3 (D15) — applies the 3-state appearance (`system` / `light` / `dark`) to Win32 tray menus.
//! VI: I3 (D15) — áp dụng giao diện 3 trạng thái (`system` / `light` / `dark`) cho menu tray Win32.

use std::sync::atomic::{AtomicU8, Ordering};

use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, w};

/// EN: The appearance chosen for Win32 menus (mirrors `ui.theme` in config).
/// VI: Giao diện đã chọn cho menu Win32 (khớp `ui.theme` trong config).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuTheme {
    /// EN: Follow the Windows app theme.
    /// VI: Theo giao diện ứng dụng của Windows.
    #[default]
    System,
    /// EN: Always light.
    /// VI: Luôn sáng.
    Light,
    /// EN: Always dark.
    /// VI: Luôn tối.
    Dark,
}

/// EN: Stored as an atomic byte because the tray callback and config reload both touch it.
/// VI: Lưu dạng byte atomic vì callback tray và reload config đều chạm tới.
const THEME_SYSTEM: u8 = 0;
const THEME_LIGHT: u8 = 1;
const THEME_DARK: u8 = 2;
static CURRENT: AtomicU8 = AtomicU8::new(THEME_SYSTEM);

fn code(theme: MenuTheme) -> u8 {
    match theme {
        MenuTheme::System => THEME_SYSTEM,
        MenuTheme::Light => THEME_LIGHT,
        MenuTheme::Dark => THEME_DARK,
    }
}

fn from_code(value: u8) -> MenuTheme {
    match value {
        THEME_LIGHT => MenuTheme::Light,
        THEME_DARK => MenuTheme::Dark,
        _ => MenuTheme::System,
    }
}

/// EN: uxtheme `SetPreferredAppMode`: `AllowDark` follows the system, Force* overrides.
/// VI: uxtheme `SetPreferredAppMode`: `AllowDark` theo hệ thống, Force* ép buộc.
const ALLOW_DARK: i32 = 1;
const FORCE_DARK: i32 = 2;
const FORCE_LIGHT: i32 = 3;

/// EN: Maps our 3-state appearance to the uxtheme `SetPreferredAppMode` value.
/// VI: Ánh xạ giao diện 3 trạng thái sang giá trị `SetPreferredAppMode` của uxtheme.
fn preferred_mode(theme: MenuTheme) -> i32 {
    match theme {
        MenuTheme::System => ALLOW_DARK,
        MenuTheme::Dark => FORCE_DARK,
        MenuTheme::Light => FORCE_LIGHT,
    }
}

/// EN: Calls uxtheme's `SetPreferredAppMode` + `FlushMenuThemes` for `theme`; returns true if loaded.
/// VI: Gọi `SetPreferredAppMode` + `FlushMenuThemes` của uxtheme cho `theme`; trả true nếu nạp được.
fn apply(theme: MenuTheme) -> bool {
    // SAFETY: EN — uxtheme.dll is a system DLL; ordinals 135/136 take a plain i32/no arguments
    // SAFETY: EN — and are called with the documented signatures while the module stays loaded.
    // SAFETY: VI — uxtheme.dll là DLL hệ thống; ordinal 135/136 nhận i32/không tham số và được
    // SAFETY: VI — gọi đúng chữ ký tài liệu trong khi module vẫn được nạp.
    unsafe {
        let Ok(module) = LoadLibraryW(w!("uxtheme.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(module, PCSTR(135 as *const u8)) else {
            return false;
        };
        let set_preferred: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(proc);
        let _ = set_preferred(preferred_mode(theme));
        if let Some(flush) = GetProcAddress(module, PCSTR(136 as *const u8)) {
            let flush_themes: unsafe extern "system" fn() = std::mem::transmute(flush);
            flush_themes();
        }
        true
    }
}

/// EN: Stores `theme` as the current menu appearance and applies it immediately.
/// VI: Lưu `theme` làm giao diện menu hiện tại và áp dụng ngay.
pub fn set_menu_theme(theme: MenuTheme) -> bool {
    CURRENT.store(code(theme), Ordering::Relaxed);
    apply(theme)
}

/// EN: Re-applies the stored appearance (System follows a changed Windows theme; Light/Dark stay).
/// VI: Áp dụng lại giao diện đã lưu (System theo Windows vừa đổi; Light/Dark giữ nguyên).
pub fn refresh_menu_theme() -> bool {
    apply(from_code(CURRENT.load(Ordering::Relaxed)))
}

/// EN: Returns the currently stored menu appearance.
/// VI: Trả giao diện menu hiện đang lưu.
pub fn current_menu_theme() -> MenuTheme {
    from_code(CURRENT.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: All three appearance values map to valid uxtheme calls and restore System afterwards.
    /// VI: Cả ba trạng thái giao diện gọi uxtheme hợp lệ và khôi phục System sau đó.
    #[test]
    fn i3_three_state_menu_theme_uxtheme_available() {
        assert!(set_menu_theme(MenuTheme::Light));
        assert!(set_menu_theme(MenuTheme::Dark));
        assert!(set_menu_theme(MenuTheme::System));
        assert_eq!(current_menu_theme(), MenuTheme::System);
        assert_eq!(preferred_mode(MenuTheme::System), 1);
        assert_eq!(preferred_mode(MenuTheme::Dark), 2);
        assert_eq!(preferred_mode(MenuTheme::Light), 3);
    }
}
