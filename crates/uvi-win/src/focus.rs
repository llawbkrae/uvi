//! H6 — phân loại privacy của control đang focus để quyết định có được ghi phím vào log không
//! (R13, A1).
//!
//! EN: Privacy is decided per event with three states: `Safe`, `Password`, `Unknown`. Only a
//! EN: classic Win32 text control (`Edit` / `RichEdit*`) whose class and style were read
//! EN: successfully and whose style lacks `ES_PASSWORD` is `Safe`. Every other case — missing
//! EN: foreground/focus, `GetGUIThreadInfo` failure, class or style read failure, unknown classes
//! EN: such as UWP/WinUI/browser/terminal/custom controls — is `Unknown` (or `Password` when a
//! EN: valid text-control class also has `ES_PASSWORD`). This is default-deny: key content is
//! EN: never logged unless safety was proven at callback time.
//! VI: Privacy được quyết định theo từng sự kiện với ba trạng thái: `Safe`, `Password`, `Unknown`.
//! VI: Chỉ control văn bản Win32 cổ điển (`Edit` / `RichEdit*`) đọc được class và style thành công,
//! VI: style không có `ES_PASSWORD` mới là `Safe`. Mọi trường hợp khác — thiếu foreground/focus,
//! VI: `GetGUIThreadInfo` lỗi, đọc class/style lỗi, class lạ như UWP/WinUI/browser/terminal/custom —
//! VI: đều là `Unknown` (hoặc `Password` nếu class control hợp lệ kèm `ES_PASSWORD`). Đây là
//! VI: default-deny: không bao giờ ghi nội dung phím khi chưa chứng minh an toàn lúc callback.
//!
//! EN: Behavior change/limit: H6 no longer only skips password fields; debug key-log now records
//! EN: only inside proven-safe classic Win32 text controls (typing in browsers, terminals,
//! EN: UWP/WinUI or custom controls is not logged even when not a password field).
//! VI: Thay đổi hành vi/giới hạn: H6 không còn chỉ che ô mật khẩu; debug key-log chỉ ghi trong
//! VI: control văn bản Win32 cổ điển đã chứng minh an toàn (gõ ở browser, terminal, UWP/WinUI
//! VI: hay control custom không được ghi dù không phải ô mật khẩu).
//!
//! EN: We do not use `EM_GETPASSWORDCHAR`: that is a cross-process `SendMessage` which can block,
//! EN: and this read-only check also runs in the hook callback while debug logging is on (R12).
//! VI: Không dùng `EM_GETPASSWORDCHAR` vì đó là `SendMessage` xuyên process có thể chặn, và phép
//! VI: kiểm tra chỉ-đọc này còn chạy trong callback hook khi debug log bật (R12).

use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{CloseHandle, GetLastError, HWND, SetLastError, WIN32_ERROR};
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

/// EN: Three-way privacy classification of the focused control for key logging (A1/H6).
/// VI: Phân loại privacy ba nhánh của control đang focus cho việc ghi log phím (A1/H6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privacy {
    /// EN: Classic Win32 text control, class/style read succeeded, and no `ES_PASSWORD`.
    /// VI: Control văn bản Win32 cổ điển, đọc class/style thành công và không có `ES_PASSWORD`.
    Safe,
    /// EN: Valid classic text-control class whose style has `ES_PASSWORD`.
    /// VI: Class control văn bản cổ điển hợp lệ nhưng style có `ES_PASSWORD`.
    Password,
    /// EN: Anything not proven safe (default-deny): missing handle, read error, unknown class.
    /// VI: Mọi thứ chưa chứng minh an toàn (default-deny): thiếu handle, lỗi đọc, class lạ.
    Unknown,
}

impl Privacy {
    /// EN: True only for `Safe`; callers may log key content only in this state.
    /// VI: Chỉ đúng với `Safe`; bên gọi chỉ được ghi nội dung phím ở trạng thái này.
    pub const fn is_safe(self) -> bool {
        matches!(self, Self::Safe)
    }

    /// EN: True only for a valid text-control class with `ES_PASSWORD`.
    /// VI: Chỉ đúng với class control văn bản hợp lệ có `ES_PASSWORD`.
    pub const fn is_password(self) -> bool {
        matches!(self, Self::Password)
    }
}

/// Style này có phải ô mật khẩu không. Tách khỏi phần Win32 để test được.
pub fn is_password_style(style: isize) -> bool {
    // `GetWindowLongPtrW` trả isize; ES_PASSWORD nằm trong 32 bit thấp nên AND trực tiếp được,
    // không cắt kiểu (cắt sẽ mất bit khi giá trị bị sign-extend).
    style & ES_PASSWORD != 0
}

/// EN: Case-insensitive ASCII equality on a UTF-16 class name without heap allocation.
/// VI: So khớp ASCII không phân biệt hoa thường trên tên class UTF-16, không cấp phát heap.
fn ascii_eq_ignore_case(class: &[u16], expected: &[u8]) -> bool {
    class.len() == expected.len()
        && class
            .iter()
            .zip(expected)
            .all(|(&unit, &want)| u8::try_from(unit).is_ok_and(|b| b.eq_ignore_ascii_case(&want)))
}

/// EN: AF1 — Firefox top-level window class; its URL bar puts inline autofill in the text field.
/// VI: AF1 — class cửa sổ cấp cao Firefox; thanh địa chỉ đưa gợi ý autofill thẳng vào ô văn bản.
fn is_firefox_class(class: &[u16]) -> bool {
    ascii_eq_ignore_case(class, b"MozillaWindowClass")
}

/// EN: AF1 — executable basename is `firefox.exe` (excludes Thunderbird and other Mozilla apps).
/// VI: AF1 — tên file thực thi là `firefox.exe` (loại Thunderbird và ứng dụng Mozilla khác).
fn is_firefox_exe_name(path: &[u16]) -> bool {
    let start = path
        .iter()
        .rposition(|&unit| unit == u16::from(b'\\') || unit == u16::from(b'/'))
        .map_or(0, |index| index + 1);
    ascii_eq_ignore_case(&path[start..], b"firefox.exe")
}

/// EN: True only for classic Win32 text control classes: `Edit` and the common `RichEdit*`
/// EN: variants (case-insensitive). Other/custom classes stay Unknown (default-deny).
/// VI: Chỉ đúng với class control văn bản Win32 cổ điển: `Edit` và các biến thể `RichEdit*` phổ
/// VI: biến (không phân biệt hoa thường). Class khác/custom vẫn là Unknown (default-deny).
fn is_text_control_class(class: &[u16]) -> bool {
    const CLASSES: [&[u8]; 11] = [
        b"edit",
        b"richedit",
        b"richedit20a",
        b"richedit20w",
        b"richedit30w",
        b"richedit40w",
        b"richedit41w",
        b"richedit50w",
        b"richedit60w",
        b"richeditd2dpt",
        b"richeditd2dptu",
    ];
    CLASSES
        .iter()
        .any(|expected| ascii_eq_ignore_case(class, expected))
}

/// EN: Pure privacy decision from a UTF-16 class name and an already-read style (`None` = read
/// EN: failed). Unknown class or unreadable style is always `Unknown` (default-deny).
/// VI: Quyết định privacy thuần từ tên class UTF-16 và style đã đọc (`None` = đọc lỗi). Class lạ
/// VI: hoặc style không đọc được luôn là `Unknown` (default-deny).
pub fn classify_privacy(class: Option<&[u16]>, style: Option<isize>) -> Privacy {
    let (Some(class), Some(style)) = (class, style) else {
        return Privacy::Unknown;
    };
    if !is_text_control_class(class) {
        return Privacy::Unknown;
    }
    if is_password_style(style) {
        Privacy::Password
    } else {
        Privacy::Safe
    }
}

/// EN: Reads class name and style of one focused HWND without sending messages or allocating.
/// EN: `SetLastError(0)` + `GetLastError` distinguishes a failed style read from a real zero style.
/// VI: Đọc tên class và style của một HWND đang focus, không gửi message hay cấp phát.
/// VI: `SetLastError(0)` + `GetLastError` phân biệt đọc style lỗi với style thật sự bằng 0.
fn focus_privacy(focus: HWND) -> Privacy {
    let mut class_buf = [0u16; 256];
    // SAFETY: EN — reads only the class name into a bounded stack buffer and the window style;
    // SAFETY: EN — sends no messages, opens no handles, and `focus` comes from a live GUI snapshot.
    // SAFETY: VI — chỉ đọc tên class vào bộ đệm stack có biên và style cửa sổ; không gửi message,
    // SAFETY: VI — không mở handle, `focus` lấy từ ảnh chụp GUI thread còn sống.
    unsafe {
        let class_len = GetClassNameW(focus, &mut class_buf);
        if class_len <= 0 {
            return Privacy::Unknown;
        }
        SetLastError(WIN32_ERROR(0));
        let style = GetWindowLongPtrW(focus, GWL_STYLE);
        // EN: Zero style is a success only when the API reported no error after SetLastError(0).
        // VI: Style 0 chỉ là thành công khi API không báo lỗi sau SetLastError(0).
        if style == 0 && GetLastError().0 != 0 {
            return Privacy::Unknown;
        }
        let n = usize::try_from(class_len).unwrap_or(0).min(class_buf.len());
        classify_privacy(Some(&class_buf[..n]), Some(style))
    }
}

/// EN: Callback-time privacy classification: read-only Win32 calls, no I/O, no allocation, no
/// EN: blocking lock; never sends a message. Only call it while debug logging is on (A1).
/// VI: Phân loại privacy lúc callback: chỉ gọi Win32 chỉ-đọc, không I/O, không cấp phát, không
/// VI: lock chặn; không gửi message. Chỉ gọi khi debug log bật (A1).
pub fn foreground_privacy() -> Privacy {
    // SAFETY: EN — only reads the foreground window handle, thread id and GUI thread info, then
    // SAFETY: EN — returns the focused HWND for read-only class/style inspection.
    // SAFETY: VI — chỉ đọc handle cửa sổ foreground, thread id và GUI thread info, rồi trả HWND
    // SAFETY: VI — đang focus để đọc class/style chỉ-đọc.
    let focus = unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return Privacy::Unknown;
        }
        let tid = GetWindowThreadProcessId(fg, None);
        if tid == 0 {
            return Privacy::Unknown;
        }
        let mut info = GUITHREADINFO {
            cbSize: u32::try_from(std::mem::size_of::<GUITHREADINFO>()).unwrap_or(0),
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, std::ptr::from_mut(&mut info)).is_err() {
            return Privacy::Unknown;
        }
        if info.hwndFocus.0.is_null() {
            return Privacy::Unknown;
        }
        info.hwndFocus
    };
    focus_privacy(focus)
}

/// EN: Legacy password-only query; H6/A1 gates must use `foreground_privacy().is_safe()` so
/// EN: `Unknown` is refused too. Call only outside the hook callback (message thread/heartbeat).
/// VI: Truy vấn chỉ-mật-khẩu kiểu cũ; gate H6/A1 phải dùng `foreground_privacy().is_safe()` để
/// VI: `Unknown` cũng bị từ chối. Chỉ gọi ngoài callback hook (message thread/heartbeat).
pub fn foreground_is_password() -> bool {
    foreground_privacy().is_password()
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
    /// EN: True only when focus is proven Safe for key logging (A1/H6).
    /// VI: Chỉ đúng khi focus được chứng minh Safe cho việc ghi log phím (A1/H6).
    pub key_log_safe: bool,
    pub fg_high_integrity: Option<bool>,
    pub self_high_integrity: Option<bool>,
}

impl ForegroundInfo {
    /// EN: Formats every diagnostic field; strings are escaped by `Debug` so titles cannot break a log line.
    /// VI: Định dạng mọi trường chẩn đoán; chuỗi được `Debug` thoát ký tự nên tiêu đề không phá dòng log.
    pub fn fields(&self) -> String {
        format!(
            "hwnd=0x{:X} pid={} exe={:?} class={:?} focus_hwnd=0x{:X} focus_class={:?} title={:?} password={} key_log_safe={} fg_high={:?} self_high={:?}",
            self.hwnd,
            self.pid,
            self.exe,
            self.class,
            self.focus_hwnd,
            self.focus_class,
            self.title,
            self.password,
            self.key_log_safe,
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
    // SAFETY: EN — only reads window/control handles and copies bounded buffers; handles are closed below.
    // SAFETY: VI — chỉ đọc handle cửa sổ/control và chép bộ đệm có biên; handle được đóng bên dưới.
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
                let privacy = focus_privacy(gui.hwndFocus);
                info.password = privacy.is_password();
                info.key_log_safe = privacy.is_safe();
            }
        }
    }
    info
}

/// EN: AF1 — true when the foreground window is Firefox (`MozillaWindowClass`).
/// VI: AF1 — đúng khi cửa sổ foreground là Firefox (`MozillaWindowClass`).
pub fn foreground_is_firefox() -> bool {
    // SAFETY: EN — read-only query of the foreground window; no handles are opened or kept.
    // SAFETY: VI — chỉ đọc cửa sổ foreground; không mở hay giữ handle nào.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return false;
    }
    let mut class = [0u16; 64];
    // SAFETY: EN — `class` is a valid writable buffer; the API copies at most its length.
    // SAFETY: VI — `class` là bộ đệm ghi hợp lệ; API chỉ chép tối đa độ dài bộ đệm.
    let len = unsafe { GetClassNameW(hwnd, &mut class) };
    let Ok(len) = usize::try_from(len) else {
        return false;
    };
    if !is_firefox_class(&class[..len.min(class.len())]) {
        return false;
    }
    let mut pid = 0u32;
    // SAFETY: EN — read-only query writing the process id into a local variable.
    // SAFETY: VI — truy vấn chỉ đọc, ghi process id vào biến cục bộ.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(std::ptr::from_mut(&mut pid))) };
    tid != 0 && process_is_firefox(pid)
}

/// EN: AF1 — checks the process basename without heap allocation; any error means not Firefox.
/// VI: AF1 — kiểm tra tên tiến trình không cấp phát heap; lỗi bất kỳ nghĩa là không phải Firefox.
fn process_is_firefox(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: EN — opens a read-only limited handle, copies into a bounded buffer, closes it.
    // SAFETY: VI — mở handle chỉ đọc có giới hạn quyền, chép vào bộ đệm có biên rồi đóng handle.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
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
            return false;
        }
        let n = usize::try_from(len).unwrap_or(0).min(buf.len());
        is_firefox_exe_name(&buf[..n])
    }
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

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// EN: A1/H6 — only classic Edit/RichEdit* without `ES_PASSWORD` is Safe for key logging.
    /// VI: A1/H6 — chỉ Edit/RichEdit* cổ điển không có `ES_PASSWORD` mới là Safe cho ghi log phím.
    #[test]
    fn a1_h6_plain_edit_and_richedit_variants_are_safe() {
        let plain = 0x5080_0080isize;
        for class in [
            "Edit",
            "edit",
            "EDIT",
            "RichEdit",
            "richedit20a",
            "RICHEDIT20W",
            "RichEdit30W",
            "RichEdit41W",
            "RichEdit50W",
            "RichEdit60W",
            "RicheditD2DPT",
        ] {
            let class = wide(class);
            assert_eq!(
                classify_privacy(Some(&class), Some(plain)),
                Privacy::Safe,
                "{class:?}"
            );
            assert!(classify_privacy(Some(&class), Some(plain)).is_safe());
        }
    }

    /// EN: A1/H6 — Edit/RichEdit* with `ES_PASSWORD` is Password, never Safe.
    /// VI: A1/H6 — Edit/RichEdit* có `ES_PASSWORD` là Password, không bao giờ Safe.
    #[test]
    fn a1_h6_password_style_on_text_control_is_password() {
        let password = 0x5080_00A0isize;
        for class in ["Edit", "edit", "RichEdit", "RichEdit20W", "RICHEDIT50W"] {
            let class = wide(class);
            let privacy = classify_privacy(Some(&class), Some(password));
            assert_eq!(privacy, Privacy::Password, "{class:?}");
            assert!(privacy.is_password());
            assert!(!privacy.is_safe());
        }
    }

    /// EN: A1/H6 — default-deny: missing/unreadable class or style, or any other class, is Unknown.
    /// VI: A1/H6 — default-deny: thiếu/không đọc được class hoặc style, hay class khác, đều Unknown.
    #[test]
    fn a1_h6_unknown_focus_or_unreadable_inputs_are_unknown() {
        let plain = 0x5080_0080isize;
        let password = 0x5080_00A0isize;
        assert_eq!(classify_privacy(None, Some(plain)), Privacy::Unknown);
        assert_eq!(classify_privacy(None, Some(password)), Privacy::Unknown);
        let edit = wide("Edit");
        assert_eq!(classify_privacy(Some(&edit), None), Privacy::Unknown);
        let empty = wide("");
        assert_eq!(
            classify_privacy(Some(&empty), Some(plain)),
            Privacy::Unknown
        );
        for class in [
            "Chrome_WidgetWin_1",
            "Windows.UI.Core.CoreWindow",
            "ApplicationFrameWindow",
            "ConsoleWindowClass",
            "CASCADIA_HOSTING_WINDOW_CLASS",
            "Editable",
            "Edit2",
            "MyEdit",
            "RichEditable",
            "Édit",
        ] {
            let class = wide(class);
            assert_eq!(
                classify_privacy(Some(&class), Some(plain)),
                Privacy::Unknown,
                "{class:?}"
            );
            // EN: Even a stray ES_PASSWORD bit cannot turn an unknown class into Password/Safe.
            // VI: Bit ES_PASSWORD lạc cũng không biến class lạ thành Password/Safe.
            assert_eq!(
                classify_privacy(Some(&class), Some(password)),
                Privacy::Unknown,
                "{class:?}"
            );
        }
    }

    #[test]
    fn wide_prefix_clamps_and_decodes_utf16() {
        let buf = [u16::from(b'W'), u16::from(b'i'), u16::from(b'n'), 0];
        assert_eq!(wide_prefix(&buf, 3), "Win");
        assert_eq!(wide_prefix(&buf, -1), "");
        assert_eq!(wide_prefix(&buf, 99), "Win\0");
    }

    /// EN: AF1 — only the Firefox/Mozilla window class matches, ignoring ASCII case.
    /// VI: AF1 — chỉ class cửa sổ Firefox/Mozilla khớp, không phân biệt hoa thường ASCII.
    #[test]
    fn af1_firefox_window_class_matches_ignore_case() {
        for name in [
            "MozillaWindowClass",
            "mozillawindowclass",
            "MOZILLAWINDOWCLASS",
        ] {
            assert!(is_firefox_class(&wide(name)), "{name}");
        }
        for name in [
            "",
            "Chrome_WidgetWin_1",
            "MozillaWindowClas",
            "MozillaWindowClassX",
            "MozillaWindowClass\0",
        ] {
            assert!(!is_firefox_class(&wide(name)), "{name}");
        }
    }

    /// EN: AF1 — only the `firefox.exe` basename matches, with either slash style.
    /// VI: AF1 — chỉ tên file `firefox.exe` khớp, với cả hai kiểu dấu gạch chéo.
    #[test]
    fn af1_firefox_exe_name_matches_only_firefox() {
        for path in [
            r"C:\Example App\firefox.exe",
            r"D:/Example Dir/FIREFOX.EXE",
            "firefox.exe",
        ] {
            assert!(is_firefox_exe_name(&wide(path)), "{path}");
        }
        for path in [
            "",
            r"C:\Example App\thunderbird.exe",
            r"C:\Example App\firefox.exe.bak",
            r"C:\Example App\notfirefox.exe",
            r"C:\Example App\waterfox.exe",
        ] {
            assert!(!is_firefox_exe_name(&wide(path)), "{path}");
        }
    }
}
