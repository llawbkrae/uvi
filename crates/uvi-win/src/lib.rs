//! `uvi-win` — lớp Win32 **duy nhất** của `uvi` (R5). Không chứa policy.
//!
//! Chia việc:
//! - [`input`] — Win32 → `uvi_session::KeyEvent` (dịch phím, bỏ qua sự kiện tự inject)
//! - [`output`] — `Effect` → `SendInput`
//! - [`raw_input`] — EN: releases winit's raw keyboard/mouse registration so the hook sees own-window keys.
//! - [`raw_input`] — VI: gỡ đăng ký raw bàn phím/chuột của winit để hook thấy phím ở cửa sổ mình.
//! - [`hook`] — cài/gỡ `WH_KEYBOARD_LL`, `catch_unwind`, đo thời gian
//! - [`hotkey`] — `RegisterHotKey` (G1)
//! - [`tray_icon`] — I8 Sage Field V/E tray icons with dark ink and an orange accent
//! - [`tray_icon`] — I8 icon khay Sage Field V/E với mực đậm và nét cam
//! - [`log`] — ghi ra `%LOCALAPPDATA%\uvi\logs` (H4/L1), không bao giờ trên đường hook
//! - [`crash`] — J13 crash log (panic hook + unhandled exception filter)
//! - [`crash`] — J13 crash log (panic hook + bộ lọc unhandled exception)
//! - [`clipboard`] — `CF_UNICODETEXT` helpers (selftest + replay dump)
//! - [`clipboard`] — helper `CF_UNICODETEXT` (selftest + dump replay)
//! - [`replay`] — P3.5 replay ring (256 keys + Effect) and dump
//! - [`replay`] — P3.5 ring replay (256 phím + Effect) và dump
//! - [`integrity`] — EN: token integrity and the executable's High mandatory label.
//! - [`integrity`] — VI: mức toàn vẹn của token và nhãn bắt buộc High của file thực thi.
//! - [`install_security`] — EN: A2 install-location/owner/DACL policy for elevated autostart.
//! - [`install_security`] — VI: chính sách vị trí cài đặt/owner/DACL cho elevated autostart (A2).
//!
//! Crate này **không** biết gì về Telex, V/E hay config. Nó chỉ vận chuyển.

#![allow(unsafe_code)]
// R5: `uvi-win` là crate DUY NHẤT được dùng unsafe.
// windows crate nhận con trỏ thô (WIN32_ERROR + `*mut`); viết `&raw mut` ở mọi chỗ chỉ làm nhiễu.
#![allow(clippy::borrow_as_ptr)]
#![allow(clippy::missing_safety_doc)]

pub mod autostart;
pub mod clipboard;
mod com;
pub mod crash;
pub mod elevate;
pub mod focus;
pub mod hook;
pub mod hotkey;
pub mod input;
pub mod install_security;
pub mod integrity;
pub mod log;
pub mod output;
pub mod raw_input;
pub mod registry;
pub mod replay;
pub mod selftest;
pub mod single;
pub mod theme;
pub mod tray;
pub mod tray_icon;
pub mod watch;

use thiserror::Error;

pub use install_security::{elevated_startup_allowed, elevated_startup_block_reason};

/// Lỗi Win32 ở biên — không lỗi nào là "bình thường", người gọi phải in ra.
#[derive(Debug, Error)]
pub enum WinError {
    #[error("Win32: {0}")]
    Win(#[from] windows::core::Error),
    #[error("khong cai duoc hook")]
    NoHook,
    #[error("khong dang ky duoc phim tat")]
    NoHotkey,
    #[error("khong gui duoc message cho thread hook")]
    NoPost,
    #[error("khong ghi duoc autostart")]
    NoAutostart,
    #[error("khong mo duoc duong dan bang shell")]
    NoShell,
    #[error("dang co instance khac chay")]
    AlreadyRunning,
    #[error("khong theo doi duoc file")]
    NoWatch,
    #[error("khong chay duoc selftest")]
    Selftest,
    #[error("khong ghi duoc replay.log")]
    NoReplay,
    #[error("khong dat duoc nhan High cho tep thuc thi (Win32 {0})")]
    NoHighIntegrity(u32),
    #[error("khong the bat tu khoi dong quyen Quan tri vien an toan: {0}")]
    UnsafeElevatedStartup(&'static str),
}

/// EN: Build date (UTC, YYYY-MM-DD) stamped by `build.rs`; shared with I16 / Settings About.
/// VI: Ngày build (UTC, YYYY-MM-DD) do `build.rs` đóng dấu; dùng chung cho I16 / About Settings.
pub const BUILD_DATE: &str = env!("UVI_BUILD_DATE");

/// EN: Windows major.minor.build from the version API (the manifest declares Windows 10/11 support).
/// VI: Windows major.minor.build từ API phiên bản (manifest đã khai báo hỗ trợ Windows 10/11).
pub fn windows_version() -> String {
    use windows::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOEXW};

    let mut info = OSVERSIONINFOEXW {
        dwOSVersionInfoSize: u32::try_from(std::mem::size_of::<OSVERSIONINFOEXW>())
            .unwrap_or_default(),
        ..Default::default()
    };
    // SAFETY: the buffer size is set and the pointer is valid for the duration of the call.
    let ok = unsafe { GetVersionExW(std::ptr::from_mut(&mut info).cast()) }.is_ok();
    if ok {
        format!(
            "{}.{}.{}",
            info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
        )
    } else {
        "unknown".to_owned()
    }
}

/// EN: Plays the standard notification beep (A12) on the calling thread; returns true when accepted.
/// VI: Phát tiếng bíp thông báo chuẩn (A12) trên thread gọi; trả true khi hệ thống nhận.
pub fn beep() -> bool {
    // SAFETY: EN — `MessageBeep` takes no pointers and can be called from any thread.
    // SAFETY: VI — `MessageBeep` không nhận con trỏ và gọi được từ mọi thread.
    unsafe {
        windows::Win32::System::Diagnostics::Debug::MessageBeep(
            windows::Win32::UI::WindowsAndMessaging::MB_OK,
        )
    }
    .is_ok()
}

/// EN: Shows a blocking warning dialog with no owner window (used only for a failed D25 startup).
/// VI: Hiện hộp thoại cảnh báo modal không có cửa sổ cha (chỉ dùng khi khởi động D25 thất bại).
pub fn warning_box(title: &str, text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let text: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: EN — both UTF-16 buffers are NUL-terminated and stay alive for the whole call.
    // SAFETY: VI — cả hai bộ đệm UTF-16 đều kết thúc bằng NUL và còn sống trong suốt lời gọi.
    unsafe {
        let _ = MessageBoxW(
            None,
            windows::core::PCWSTR(text.as_ptr()),
            windows::core::PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

/// Id của thread hiện tại — thread A cần nó để gửi lệnh sang thread B.
pub fn current_thread_id() -> u32 {
    // SAFETY: `GetCurrentThreadId` không có tham số, luôn thành công.
    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }
}

/// Process này có nằm trong một job object không.
///
/// **Không phải nguyên nhân "hook cài được nhưng không chạy"** — đo ngày 2026-12-06 trên
/// máy thật: process nằm trong job mà hook vẫn nhận phím. Coi đây là thông tin, không phải
/// kết luận ([docs/12 §9](../../docs/12-chua-xong.md)).
pub fn in_job() -> bool {
    use windows::Win32::System::JobObjects::IsProcessInJob;
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut inside = windows::core::BOOL::default();
    // SAFETY: pseudo-handle của process hiện tại; `inside` là biến cục bộ.
    unsafe {
        let _ = IsProcessInJob(GetCurrentProcess(), None, std::ptr::from_mut(&mut inside));
    }
    inside.as_bool()
}

/// EN: Whether the foreground process is at High integrity (`None` = cannot read its token).
/// VI: Tiến trình foreground có ở High integrity không (`None` = không đọc được token).
pub fn foreground_high_integrity() -> Option<bool> {
    let mut pid = 0u32;
    // SAFETY: chỉ đọc HWND và pid của cửa sổ foreground.
    unsafe {
        let hwnd = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            hwnd,
            Some(std::ptr::from_mut(&mut pid)),
        );
    }
    integrity::process_is_high(pid)
}

/// EN: Whether this process is at High integrity — the level required to handle elevated windows.
/// VI: Tiến trình này có ở High integrity không — mức cần để xử lý cửa sổ quyền cao.
pub fn self_high_integrity() -> Option<bool> {
    // SAFETY: `GetCurrentProcessId` không có tham số.
    integrity::process_is_high(unsafe { windows::Win32::System::Threading::GetCurrentProcessId() })
}

/// EN: The token's UAC elevation flag; for admin-mode teardown only — **not** a UIPI test.
/// VI: Cờ nâng quyền UAC của token; chỉ dùng khi gỡ chế độ admin — **không** phải phép thử UIPI.
///
/// EN: A Full token can still be Medium integrity; use [`self_high_integrity`] for UIPI decisions.
/// VI: Token Full vẫn có thể ở Medium integrity; dùng [`self_high_integrity`] khi quyết định theo UIPI.
pub fn self_elevated() -> Option<bool> {
    // SAFETY: `GetCurrentProcessId` không có tham số.
    token_elevation_of(unsafe { windows::Win32::System::Threading::GetCurrentProcessId() })
}

fn token_elevation_of(pid: u32) -> Option<bool> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: chỉ mở handle đọc thông tin process; mọi nhánh đều đóng handle.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut token = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(process, TOKEN_QUERY, std::ptr::from_mut(&mut token)).is_err() {
            let _ = CloseHandle(process);
            return None;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut written = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            u32::try_from(std::mem::size_of::<TOKEN_ELEVATION>()).unwrap_or(0),
            std::ptr::from_mut(&mut written),
        );
        let _ = CloseHandle(token);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(elevation.TokenIsElevated != 0)
    }
}
