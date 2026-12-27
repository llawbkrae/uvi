//! H6 — nhận biết ô mật khẩu để **không ghi phím** vào log (R13).
//!
//! Cách làm: lấy cửa sổ đang có focus của thread foreground (`GetGUIThreadInfo`), rồi xem
//! style của control đó có `ES_PASSWORD` không. Không dùng `EM_GETPASSWORDCHAR` vì đó là
//! `SendMessage` **xuyên process** — có thể chặn, mà đây là đường heartbeat (R12).
//!
//! Giới hạn đã biết: app UWP/WinUI có thể không lộ `hwndFocus` (trả 0) ⇒ `false`, và khi đó
//! log vẫn ghi như bình thường. Vì vậy **luật dùng log**: bật `debug_log` thì đừng gõ mật khẩu
//! ở app hiện đại; H6 chỉ bảo vệ các control Win32 cổ điển (Edit/RichEdit, hộp thoại đăng nhập
//! của Windows).

use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
};
use windows::core::PWSTR;

/// `ES_PASSWORD` — bit 0x0020 trong style của `EDIT`/`RichEdit`.
const ES_PASSWORD: isize = 0x0020;

/// Style này có phải ô mật khẩu không. Tách khỏi phần Win32 để test được.
pub fn is_password_style(style: isize) -> bool {
    // `GetWindowLongPtrW` trả isize; ES_PASSWORD nằm trong 32 bit thấp nên AND trực tiếp được,
    // không cắt kiểu (cắt sẽ mất bit khi giá trị bị sign-extend).
    style & ES_PASSWORD != 0
}

/// Cửa sổ đang nhận phím có phải ô mật khẩu không.
///
/// Chỉ gọi từ **message thread / heartbeat**, không gọi trong hook callback (R12).
pub fn foreground_is_password() -> bool {
    // SAFETY: chỉ đọc handle và style của cửa sổ; mọi nhánh đều không giữ tài nguyên.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let tid = GetWindowThreadProcessId(fg, None);
        if tid == 0 {
            return false;
        }
        let mut info = GUITHREADINFO {
            cbSize: u32::try_from(std::mem::size_of::<GUITHREADINFO>()).unwrap_or(0),
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, std::ptr::from_mut(&mut info)).is_err() {
            return false;
        }
        if info.hwndFocus.0.is_null() {
            return false;
        }
        is_password_style(GetWindowLongPtrW(info.hwndFocus, GWL_STYLE))
    }
}

/// EN: Diagnostic snapshot of the foreground window and its focused control.
/// VI: Ảnh chụp chẩn đoán cửa sổ foreground và control đang focus của nó.
#[derive(Clone, Debug, Default)]
pub struct ForegroundInfo {
    pub hwnd: usize,
    pub pid: u32,
    pub exe: String,
    pub class: String,
    pub title: String,
    pub focus_hwnd: usize,
    pub focus_class: String,
    pub password: bool,
    pub fg_high_integrity: Option<bool>,
    pub self_high_integrity: Option<bool>,
}

impl ForegroundInfo {
    /// EN: Formats every diagnostic field; strings are escaped by `Debug` so titles cannot break a log line.
    /// VI: Định dạng mọi trường chẩn đoán; chuỗi được `Debug` thoát ký tự nên tiêu đề không phá dòng log.
    pub fn fields(&self) -> String {
        format!(
            "hwnd=0x{:X} pid={} exe={:?} class={:?} focus_hwnd=0x{:X} focus_class={:?} title={:?} password={} fg_high={:?} self_high={:?}",
            self.hwnd,
            self.pid,
            self.exe,
            self.class,
            self.focus_hwnd,
            self.focus_class,
            self.title,
            self.password,
            self.fg_high_integrity,
            self.self_high_integrity
        )
    }
}

/// EN: Full diagnostic snapshot; call only on the message thread, never inside the hook callback.
/// VI: Ảnh chụp chẩn đoán đầy đủ; chỉ gọi trên message thread, không bao giờ trong callback hook.
pub fn foreground_info() -> ForegroundInfo {
    let mut info = ForegroundInfo {
        self_high_integrity: crate::self_high_integrity(),
        ..ForegroundInfo::default()
    };
    // SAFETY: only reads window/control handles and copies bounded buffers; handles are closed below.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return info;
        }
        info.hwnd = hwnd.0 as usize;
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(std::ptr::from_mut(&mut pid)));
        info.pid = pid;
        info.exe = process_exe_name(pid);
        info.fg_high_integrity = crate::integrity::process_is_high(pid);

        let mut buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, &mut buf);
        info.class = wide_prefix(&buf, class_len);
        let title_len = GetWindowTextW(hwnd, &mut buf);
        info.title = wide_prefix(&buf, title_len);

        if tid != 0 {
            let mut gui = GUITHREADINFO {
                cbSize: u32::try_from(std::mem::size_of::<GUITHREADINFO>()).unwrap_or(0),
                ..Default::default()
            };
            if GetGUIThreadInfo(tid, std::ptr::from_mut(&mut gui)).is_ok()
                && !gui.hwndFocus.0.is_null()
            {
                info.focus_hwnd = gui.hwndFocus.0 as usize;
                let mut focus_buf = [0u16; 256];
                let focus_len = GetClassNameW(gui.hwndFocus, &mut focus_buf);
                info.focus_class = wide_prefix(&focus_buf, focus_len);
                info.password = is_password_style(GetWindowLongPtrW(gui.hwndFocus, GWL_STYLE));
            }
        }
    }
    info
}

/// EN: Last foreground window/focus observed by `observe_foreground` (message thread only).
/// VI: Cửa sổ foreground/focus gần nhất được `observe_foreground` thấy (chỉ message thread).
static LAST_HWND: AtomicUsize = AtomicUsize::new(usize::MAX);
static LAST_FOCUS: AtomicUsize = AtomicUsize::new(usize::MAX);

/// EN: Samples foreground context and reports whether the window or focused control changed.
/// VI: Lấy mẫu ngữ cảnh foreground và cho biết cửa sổ hay control đang focus có đổi không.
pub fn observe_foreground() -> (ForegroundInfo, bool) {
    let info = foreground_info();
    let prev_hwnd = LAST_HWND.swap(info.hwnd, Ordering::Relaxed);
    let prev_focus = LAST_FOCUS.swap(info.focus_hwnd, Ordering::Relaxed);
    let changed = prev_hwnd != info.hwnd || prev_focus != info.focus_hwnd;
    (info, changed)
}

fn wide_prefix(buf: &[u16], len: i32) -> String {
    let n = usize::try_from(len).unwrap_or(0).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn process_exe_name(pid: u32) -> String {
    if pid == 0 {
        return "?".to_owned();
    }
    // SAFETY: opens a read-only process handle, copies a bounded UTF-16 buffer, then closes the handle.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return "?".to_owned();
        };
        let mut buf = [0u16; 512];
        let mut len = u32::try_from(buf.len()).unwrap_or(0);
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            std::ptr::from_mut(&mut len),
        )
        .is_ok();
        let _ = CloseHandle(process);
        if !ok {
            return "?".to_owned();
        }
        let n = usize::try_from(len).unwrap_or(0).min(buf.len());
        let full = String::from_utf16_lossy(&buf[..n]);
        full.rsplit(['\\', '/']).next().unwrap_or("?").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h6_chi_nhan_dung_bit_es_password() {
        // Ô thường: WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL.
        assert!(!is_password_style(0x5080_0080));
        // Ô mật khẩu: thêm 0x20.
        assert!(is_password_style(0x5080_00A0));
        // Bit khác không được làm nhận nhầm.
        assert!(!is_password_style(0x0000_0040));
        // Style âm (do lấy isize từ API) vẫn so đúng 32 bit thấp.
        assert!(is_password_style(-0x7FFF_FF60));
    }

    #[test]
    fn wide_prefix_clamps_and_decodes_utf16() {
        let buf = [u16::from(b'W'), u16::from(b'i'), u16::from(b'n'), 0];
        assert_eq!(wide_prefix(&buf, 3), "Win");
        assert_eq!(wide_prefix(&buf, -1), "");
        assert_eq!(wide_prefix(&buf, 99), "Win\0");
    }
}
