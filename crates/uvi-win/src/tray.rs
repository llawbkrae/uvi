//! EN: Tray icon, two-item context menu, and thread A's Win32 message loop.
//! VI: Icon khay, menu ngữ cảnh hai mục và vòng message Win32 của thread A.
//! EN: Open (Settings) / Quit follows the UI language; autostart is toggled in Settings.
//! VI: Mở (Settings) / Thoát theo ngôn ngữ giao diện; autostart được bật/tắt trong Settings.
//! EN: Thread A owns the hidden window; `RegisterHotKey` and tray callbacks return here.
//! VI: Thread A sở hữu cửa sổ ẩn; `RegisterHotKey` và callback tray đều về đây.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, w};

use crate::WinError;
use crate::hotkey::{self, Modifiers};
use crate::theme::MenuTheme;

/// Message callback của icon (giá trị `lParam` thấp là sự kiện chuột).
pub const TRAY_CALLBACK: u32 = wm::WM_APP + 10;
/// EN: Window message from thread C asking the tray thread to re-register its hotkey.
/// VI: Tin nhắn cửa sổ từ thread C yêu cầu thread tray đăng ký lại phím tắt.
const CONFIG_CHANGED: u32 = wm::WM_APP + 11;
/// EN: Window message from the hook thread asking the tray thread to toggle V/E (D15, vk=0).
/// VI: Tin nhắn cửa sổ từ thread hook yêu cầu thread tray đổi V/E (D15, vk=0).
const TOGGLE_MODE_MSG: u32 = wm::WM_APP + 12;
/// EN: Private message asking the main/tray thread to drain deferred diagnostics (B7).
/// VI: Message riêng nhờ thread main/tray drain chẩn đoán đã hoãn (B7).
const DIAG_MSG: u32 = wm::WM_APP + 13;
const TRAY_ID: u32 = 1;
const CMD_SETTINGS: usize = 1001;
const CMD_QUIT: usize = 1002;

/// EN: Kind of diagnostics work posted from the hook thread to the main/tray thread (B7).
/// VI: Loại việc chẩn đoán được gửi từ thread hook sang thread main/tray (B7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagKind {
    /// EN: Drain queued logs (crash, send outcome, key log, deferred lifecycle lines).
    /// VI: Drain các log đã xếp hàng (crash, kết quả gửi, log phím, dòng vòng đời đã hoãn).
    Drain,
    /// EN: Drain queued logs and write the 2-second heartbeat.
    /// VI: Drain các log đã xếp hàng và ghi nhịp tim 2 giây.
    Heartbeat,
}

fn diag_marker(kind: DiagKind) -> usize {
    match kind {
        DiagKind::Drain => 0,
        DiagKind::Heartbeat => 1,
    }
}

fn diag_kind_from(wp: WPARAM) -> DiagKind {
    if wp.0 == diag_marker(DiagKind::Heartbeat) {
        DiagKind::Heartbeat
    } else {
        DiagKind::Drain
    }
}

/// Lệnh người dùng chọn trên tray/hotkey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Hotkey hoặc double-click icon — đổi V/E.
    ToggleMode,
    /// EN: I1 — open (or focus) the CPUI Settings window.
    /// VI: I1 — mở (hoặc đưa lên trước) cửa sổ Settings CPUI.
    OpenSettings,
    /// Thoát; giữ nguyên trạng thái autostart.
    Quit,
}

/// EN: Result of the Phase 1 Win32 tray loop when it hands control back to main.
/// VI: Kết quả vòng lặp tray Win32 Phase 1 khi trả quyền điều khiển về main.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraySignal {
    /// EN: Open Settings by handing off to CPUI on the main thread.
    /// VI: Mở Settings bằng cách chuyển sang CPUI trên main thread.
    OpenSettings,
    /// EN: Quit the process (tray menu "Thoát").
    /// VI: Thoát process (menu tray "Thoát").
    Quit,
}

/// EN: Language used by the two-item tray context menu (follows `ui.language`).
/// VI: Ngôn ngữ của menu tray hai mục (theo `ui.language`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuLanguage {
    Vietnamese,
    English,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopMode {
    Phase1,
    Embedded,
    Fallback,
}

/// Handler do `uvi-app` cài; trả `bool` = trạng thái V/E **sau** lệnh.
type Handler = Box<dyn FnMut(Command) -> bool>;
/// EN: Tray-thread callback returning the effective hotkey from the current shared config.
/// VI: Callback trên thread tray trả phím tắt hiệu lực từ config dùng chung hiện tại.
type HotkeyRefresh = Box<dyn FnMut() -> (Modifiers, u32)>;
/// EN: Reads the configured menu theme for the current tray/config snapshot.
/// VI: Đọc giao diện menu đã cấu hình cho snapshot tray/config hiện tại.
type ThemeRefresh = Box<dyn FnMut() -> MenuTheme>;
/// EN: Reads the current UI language when the tray menu is opened.
/// VI: Đọc ngôn ngữ giao diện hiện tại khi mở menu tray.
type LanguageRefresh = Box<dyn FnMut() -> MenuLanguage>;
/// EN: Drains diagnostics on the main/tray thread, never on the hook thread (B7).
/// VI: Drain chẩn đoán trên thread main/tray, không bao giờ trên thread hook (B7).
type DiagHandler = Box<dyn FnMut(DiagKind)>;

/// EN: Hidden tray window handle while alive (0 before create/after shutdown); thread C posts to it.
/// VI: Handle cửa sổ tray ẩn khi còn sống (0 trước khi tạo/sau khi dọn); thread C gửi message tới đó.
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    static HOTKEY_REFRESH: RefCell<Option<HotkeyRefresh>> = const { RefCell::new(None) };
    static THEME_REFRESH: RefCell<Option<ThemeRefresh>> = const { RefCell::new(None) };
    static LANGUAGE_REFRESH: RefCell<Option<LanguageRefresh>> = const { RefCell::new(None) };
    /// EN: Registered by `run_phase1` on the main thread and cleared by `shutdown` (B7).
    /// VI: Đăng ký bởi `run_phase1` trên main thread và xoá bởi `shutdown` (B7).
    static DIAG_HANDLER: RefCell<Option<DiagHandler>> = const { RefCell::new(None) };
    /// Trạng thái V/E hiện tại — để dựng nhãn menu mà không phải gọi handler.
    static VN: Cell<bool> = const { Cell::new(true) };
    /// EN: Owned HICON currently installed on the tray (destroyed when replaced/exit).
    /// VI: HICON đang gắn trên khay (được hủy khi thay hoặc khi thoát).
    static CURRENT_ICON: Cell<Option<wm::HICON>> = const { Cell::new(None) };
    /// EN: Which message loop currently pumps this tray window.
    /// VI: Vòng lặp message nào đang bơm cửa sổ tray này.
    static LOOP_MODE: Cell<LoopMode> = const { Cell::new(LoopMode::Phase1) };
    /// EN: Pending loop exit signal (Phase 1 / fallback only; embedded CPUI uses Waker).
    /// VI: Tín hiệu thoát vòng lặp đang chờ (chỉ Phase 1 / dự phòng; CPUI nhúng dùng Waker).
    static SIGNAL: Cell<Option<TraySignal>> = const { Cell::new(None) };
}

/// EN: Asks the tray window to re-read its hotkey from config and re-register it.
/// VI: Yêu cầu cửa sổ tray đọc lại phím tắt từ config và đăng ký lại.
pub fn notify_config_changed() {
    let raw = TRAY_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    // SAFETY: EN — HWND belongs to the live tray window; a window message is safe from any thread.
    // SAFETY: VI — HWND thuộc cửa sổ tray còn sống; gửi message cửa sổ an toàn từ mọi thread.
    unsafe {
        let hwnd = HWND(raw as *mut c_void);
        let _ = wm::PostMessageW(Some(hwnd), CONFIG_CHANGED, WPARAM(0), LPARAM(0));
    }
}

/// EN: Called from the hook thread when a modifier-only chord (vk=0) completes (D15, R12).
/// VI: Gọi từ thread hook khi tổ hợp chỉ modifier (vk=0) khớp (D15, R12).
pub fn request_toggle_mode() {
    let raw = TRAY_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    // SAFETY: EN — posts a message to the live tray window; safe from the hook thread and heap-free.
    // SAFETY: VI — gửi message tới cửa sổ tray còn sống; an toàn từ thread hook, không cấp phát.
    unsafe {
        let hwnd = HWND(raw as *mut c_void);
        let _ = wm::PostMessageW(Some(hwnd), TOGGLE_MODE_MSG, WPARAM(0), LPARAM(0));
    }
}

/// EN: Posts a diagnostics signal to the live tray window; safe from the hook thread (nonblocking,
/// EN: no heap, no file I/O). Data stays queued until the main/tray thread drains it (B7).
/// VI: Gửi tín hiệu chẩn đoán tới cửa sổ tray còn sống; an toàn từ thread hook (không chặn,
/// VI: không heap, không I/O file). Dữ liệu nằm chờ tới khi thread main/tray drain (B7).
pub fn notify_diagnostics(kind: DiagKind) {
    let raw = TRAY_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    // SAFETY: EN — posts to the live tray window from any thread; a gone window just fails the call.
    // SAFETY: VI — gửi tới cửa sổ tray còn sống từ mọi thread; cửa sổ đã đóng thì lời gọi thất bại.
    unsafe {
        let hwnd = HWND(raw as *mut c_void);
        let _ = wm::PostMessageW(Some(hwnd), DIAG_MSG, WPARAM(diag_marker(kind)), LPARAM(0));
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: u32::try_from(std::mem::size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    }
}

fn set_tip(hwnd: HWND, vn: bool) {
    let text = if vn {
        "uvi - V (Tiếng Việt)"
    } else {
        "uvi - E (English)"
    };
    let units = wide(text);
    let mut nid = icon_data(hwnd);
    nid.uFlags = NIF_TIP;
    let n = units.len().min(nid.szTip.len());
    nid.szTip[..n].copy_from_slice(&units[..n]);
    // SAFETY: `nid` có hWnd/uID của icon đã thêm bằng `NIM_ADD`.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

/// EN: I8/D27 — rebuilds the Sage Field icon for the current V/E mode and replaces it on the tray.
/// VI: I8/D27 — dựng lại icon Sage Field theo chế độ V/E hiện tại rồi thay trên khay.
fn refresh_icon(hwnd: HWND, vn: bool) {
    let Some(icon) = crate::tray_icon::load(vn) else {
        crate::log_line!("icon: cannot create icon (vn={vn})");
        return;
    };
    let mut nid = icon_data(hwnd);
    nid.uFlags = NIF_ICON;
    nid.hIcon = icon;
    // SAFETY: EN — `nid` identifies the tray icon added by NIM_ADD; icon is a fresh HICON.
    // SAFETY: VI — `nid` định danh icon khay đã thêm bằng NIM_ADD; icon là HICON mới tạo.
    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool();
    if ok {
        let old = CURRENT_ICON.with(|cell| cell.replace(Some(icon)));
        if let Some(old) = old {
            crate::tray_icon::destroy(old);
        }
    } else {
        crate::tray_icon::destroy(icon);
    }
    crate::log_debug!("icon: updated (vn={vn} ok={ok})");
}

/// EN: Updates both tooltip and icon after a V/E change.
/// VI: Cập nhật cả tooltip lẫn icon sau khi đổi V/E.
fn apply_mode_ui(hwnd: HWND, vn: bool) {
    set_tip(hwnd, vn);
    refresh_icon(hwnd, vn);
}

/// Gọi handler rồi ghi nhớ trạng thái V/E mới.
fn dispatch(cmd: Command) -> bool {
    let vn = HANDLER.with(|h| match h.borrow_mut().as_mut() {
        Some(handler) => handler(cmd),
        None => VN.with(Cell::get),
    });
    VN.with(|v| v.set(vn));
    vn
}

/// EN: Phase 1 on the main thread: creates the hidden window, registers hotkeys, shows the icon,
/// EN: and loops Win32 messages until Settings is requested or the user quits.
/// VI: Phase 1 trên main thread: tạo cửa sổ ẩn, đăng ký phím tắt, hiện icon, rồi lặp message Win32
/// VI: cho tới khi người dùng mở Settings hoặc thoát.
///
/// EN: Does not delete the tray on return; `shutdown` does after the CPUI loop (or quit) ends.
/// VI: Không xoá tray khi trả về; `shutdown` làm việc đó sau khi vòng CPUI (hoặc thoát) kết thúc.
// EN: The explicit callbacks keep the one uvi-app caller easy to wire without a trait object.
// VI: Các callback tường minh giữ nơi gọi duy nhất trong uvi-app dễ nối, không cần trait object.
#[allow(clippy::too_many_arguments)]
pub fn run_phase1(
    mods: Modifiers,
    vk: u32,
    initial_vn: bool,
    auto_open: bool,
    on_command: impl FnMut(Command) -> bool + 'static,
    on_config_changed: impl FnMut() -> (Modifiers, u32) + 'static,
    on_theme: impl FnMut() -> MenuTheme + 'static,
    on_language: impl FnMut() -> MenuLanguage + 'static,
    on_diagnostics: impl FnMut(DiagKind) + 'static,
) -> Result<TraySignal, WinError> {
    HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(on_command)));
    HOTKEY_REFRESH.with(|h| *h.borrow_mut() = Some(Box::new(on_config_changed)));
    THEME_REFRESH.with(|h| *h.borrow_mut() = Some(Box::new(on_theme)));
    LANGUAGE_REFRESH.with(|h| *h.borrow_mut() = Some(Box::new(on_language)));
    DIAG_HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(on_diagnostics)));
    VN.with(|v| v.set(initial_vn));
    LOOP_MODE.with(|m| m.set(LoopMode::Phase1));
    SIGNAL.with(|s| s.set(None));

    // SAFETY: EN — creates the hidden window for this thread; all handles come from Windows.
    // SAFETY: VI — tạo cửa sổ ẩn của chính thread này; mọi handle đều do Windows trả.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("uvi.tray");
        let wc = wm::WNDCLASSEXW {
            cbSize: u32::try_from(std::mem::size_of::<wm::WNDCLASSEXW>()).unwrap_or(0),
            lpfnWndProc: Some(wnd_proc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: class,
            ..Default::default()
        };
        wm::RegisterClassExW(&wc);

        // EN: Window creation failure is returned as an error instead of panicking.
        // VI: Tạo cửa sổ thất bại thì trả lỗi thay vì panic.
        let hwnd = wm::CreateWindowExW(
            wm::WINDOW_EX_STYLE(0),
            class,
            w!("uvi"),
            wm::WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        )
        .map_err(WinError::Win)?;
        TRAY_HWND.store(hwnd.0 as isize, Ordering::Release);
        // EN: Drain diagnostics queued before the tray existed (e.g. hook install lines/fatal) (B7).
        // VI: Drain chẩn đoán đã xếp hàng trước khi tray tồn tại (vd dòng cài hook/lỗi chí mạng) (B7).
        notify_diagnostics(DiagKind::Drain);

        // EN: Session notifications tell us when lock/unlock hid key-ups on another desktop.
        // VI: Thông báo phiên cho biết khi khoá/mở khoá đã giấu sự kiện nhả phím ở desktop khác.
        // SAFETY: EN — `hwnd` is our live top-level tray window; the call only registers notifications.
        // SAFETY: VI — `hwnd` là cửa sổ tray cấp cao nhất còn sống của ta; lời gọi chỉ đăng ký thông báo.
        let session_notify = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        match session_notify {
            Ok(()) => crate::log_debug!("session: registered for session notifications"),
            Err(e) => crate::log_line!("session: cannot register for session notifications: {e}"),
        }

        if let Err(e) = hotkey::register_for(hwnd, mods, vk) {
            crate::log_line!("hotkey: cannot register hotkey: {e}");
        } else if hotkey::is_modifier_only(vk) {
            crate::log_line!("hotkey: modifier-only chord (vk=0) - detected in hook");
        }
        if let Err(e) = hotkey::register_replay(hwnd) {
            crate::log_line!("hotkey: cannot register replay hotkey: {e}");
        }

        let mut nid = icon_data(hwnd);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = TRAY_CALLBACK;
        let initial_icon = crate::tray_icon::load(initial_vn);
        if let Some(icon) = initial_icon {
            nid.hIcon = icon;
        } else {
            nid.hIcon = wm::LoadIconW(None, wm::IDI_APPLICATION).unwrap_or_default();
        }
        let units = wide(if initial_vn {
            "uvi - V (Tiếng Việt)"
        } else {
            "uvi - E (English)"
        });
        let n = units.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&units[..n]);
        let added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        if let Some(icon) = initial_icon {
            if added {
                let _ = CURRENT_ICON.with(|cell| cell.replace(Some(icon)));
            } else {
                crate::tray_icon::destroy(icon);
            }
        }
        crate::log_debug!("icon: initialized (vn={initial_vn} added={added})");

        // EN: J4 (D15) — every launch opens Settings through the same Phase 2 handoff.
        // VI: J4 (D15) — mọi lần khởi động đều mở Settings qua cùng handoff Phase 2.
        if auto_open {
            crate::log_line!("startup: auto-opening Settings (J4)");
            return Ok(TraySignal::OpenSettings);
        }

        loop {
            let mut msg = wm::MSG::default();
            let r = wm::GetMessageW(std::ptr::from_mut(&mut msg), None, 0, 0);
            if r.0 <= 0 {
                break;
            }
            let _ = wm::TranslateMessage(std::ptr::from_ref(&msg));
            wm::DispatchMessageW(std::ptr::from_ref(&msg));
            if SIGNAL.with(Cell::get).is_some() {
                break;
            }
        }
    }
    Ok(SIGNAL.with(Cell::get).unwrap_or(TraySignal::Quit))
}

/// EN: Hands the live tray window to the CPUI event loop on the same main thread.
/// VI: Giao cửa sổ tray đang sống cho vòng sự kiện CPUI trên cùng main thread.
pub fn enter_embedded() {
    LOOP_MODE.with(|m| m.set(LoopMode::Embedded));
    SIGNAL.with(|s| s.set(None));
}

/// EN: Phase 3 fallback Win32 loop after CPUI died; Settings is refused, tray/hotkey stay alive.
/// VI: Vòng Win32 dự phòng Phase 3 sau khi CPUI chết; từ chối Settings, tray/hotkey vẫn sống.
pub fn run_fallback_until_quit() -> Result<(), WinError> {
    LOOP_MODE.with(|m| m.set(LoopMode::Fallback));
    SIGNAL.with(|s| s.set(None));
    loop {
        let mut msg = wm::MSG::default();
        // SAFETY: EN — standard Win32 message loop on the main thread for the live tray window.
        // SAFETY: VI — vòng message Win32 chuẩn trên main thread cho cửa sổ tray đang sống.
        let r = unsafe { wm::GetMessageW(std::ptr::from_mut(&mut msg), None, 0, 0) };
        if r.0 <= 0 {
            break;
        }
        // SAFETY: EN — translate/dispatch the message filled by GetMessageW.
        // SAFETY: VI — translate/dispatch message do GetMessageW điền.
        unsafe {
            let _ = wm::TranslateMessage(std::ptr::from_ref(&msg));
            wm::DispatchMessageW(std::ptr::from_ref(&msg));
        }
        if SIGNAL.with(Cell::get) == Some(TraySignal::Quit) {
            break;
        }
    }
    Ok(())
}

/// EN: Removes the tray icon, unregisters hotkeys and destroys the hidden window at process exit.
/// VI: Gỡ icon khay, huỷ đăng ký phím tắt và huỷ cửa sổ ẩn khi process thoát.
pub fn shutdown() {
    let raw = TRAY_HWND.swap(0, Ordering::AcqRel);
    if raw != 0 {
        let hwnd = HWND(raw as *mut c_void);
        // SAFETY: EN — hwnd is the live hidden tray window owned by this thread; NIM_DELETE uses
        // SAFETY: EN — the same hwnd/uID as NIM_ADD and all HICONs are ours.
        // SAFETY: VI — hwnd là cửa sổ tray ẩn còn sống của thread này; NIM_DELETE dùng đúng
        // SAFETY: VI — hwnd/uID như NIM_ADD và mọi HICON đều thuộc về ta.
        unsafe {
            // SAFETY: EN — `hwnd` is the live tray window; this removes only its notifications.
            // SAFETY: VI — `hwnd` là cửa sổ tray còn sống; lời gọi chỉ gỡ thông báo của chính nó.
            let _ = WTSUnRegisterSessionNotification(hwnd);
            hotkey::unregister_for(hwnd);
            hotkey::unregister_replay(hwnd);
            let nid = icon_data(hwnd);
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            if let Some(icon) = CURRENT_ICON.with(|cell| cell.replace(None)) {
                crate::tray_icon::destroy(icon);
            }
            let _ = wm::DestroyWindow(hwnd);
        }
    }
    HANDLER.with(|h| *h.borrow_mut() = None);
    HOTKEY_REFRESH.with(|h| *h.borrow_mut() = None);
    THEME_REFRESH.with(|h| *h.borrow_mut() = None);
    LANGUAGE_REFRESH.with(|h| *h.borrow_mut() = None);
    DIAG_HANDLER.with(|h| *h.borrow_mut() = None);
    SIGNAL.with(|s| s.set(None));
    LOOP_MODE.with(|m| m.set(LoopMode::Phase1));
}

/// EN: Returns the two tray menu entries for the configured UI language.
/// VI: Trả hai mục menu tray cho ngôn ngữ giao diện đã cấu hình.
fn menu_entries(language: MenuLanguage) -> [(&'static str, usize); 2] {
    let (open, quit) = match language {
        MenuLanguage::Vietnamese => ("Mở", "Thoát"),
        MenuLanguage::English => ("Open", "Quit"),
    };
    [(open, CMD_SETTINGS), (quit, CMD_QUIT)]
}

/// EN: Maps a tray menu command id; unknown ids do nothing.
/// VI: Ánh xạ id lệnh menu tray; id lạ không làm gì.
fn menu_command(id: usize) -> Option<Command> {
    match id {
        CMD_SETTINGS => Some(Command::OpenSettings),
        CMD_QUIT => Some(Command::Quit),
        _ => None,
    }
}

/// EN: Shows the two-item popup menu at the cursor and returns its command id (0 = none).
/// VI: Hiện menu popup hai mục tại con trỏ và trả id lệnh (0 = không chọn).
fn popup_menu(hwnd: HWND) -> usize {
    // SAFETY: EN — we create/destroy this menu here; cursor coordinates come from GetCursorPos.
    // SAFETY: VI — menu do ta tạo và huỷ trong cùng hàm; toạ độ lấy từ GetCursorPos.
    unsafe {
        let Ok(menu) = wm::CreatePopupMenu() else {
            return 0;
        };
        let language = LANGUAGE_REFRESH.with(|refresh| {
            refresh
                .borrow_mut()
                .as_mut()
                .map_or(MenuLanguage::Vietnamese, |read| read())
        });
        for (label, command_id) in menu_entries(language) {
            let label_w = wide(label);
            let _ = wm::AppendMenuW(menu, wm::MF_STRING, command_id, PCWSTR(label_w.as_ptr()));
        }

        let mut pt = windows::Win32::Foundation::POINT::default();
        let _ = wm::GetCursorPos(std::ptr::from_mut(&mut pt));
        // TrackPopupMenu chỉ tự đóng khi cửa sổ của nó là foreground.
        let _ = wm::SetForegroundWindow(hwnd);
        let chosen = wm::TrackPopupMenu(
            menu,
            wm::TPM_RETURNCMD | wm::TPM_RIGHTBUTTON | wm::TPM_NONOTIFY,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        let _ = wm::PostMessageW(Some(hwnd), wm::WM_NULL, WPARAM(0), LPARAM(0));
        let _ = wm::DestroyMenu(menu);
        usize::try_from(chosen.0).unwrap_or(0)
    }
}

/// Mở một đường dẫn bằng shell (`ShellExecute`) — L2.
pub fn open_path(path: &std::path::Path) -> Result<(), WinError> {
    let target = wide(&path.display().to_string());
    // SAFETY: chuỗi có NUL cuối; các tham số còn lại để trống theo hợp đồng của API.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            wm::SW_SHOWNORMAL,
        )
    };
    // `ShellExecuteW` trả > 32 khi thành công.
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(WinError::NoShell)
    }
}

/// EN: P3.5 — dumps the replay ring to logs/replay.log and copies it to clipboard.
/// VI: P3.5 — dump ring replay ra logs/replay.log và chép vào clipboard.
fn dump_replay() {
    match crate::replay::dump() {
        Ok(result) if result.skipped_password => {
            crate::log_line!("replay: focus not proven safe - dump refused");
        }
        Ok(result) if result.skipped_disabled => {
            crate::log_line!("replay: debug_log is off - dump refused");
        }
        Ok(result) => {
            crate::log_line!(
                "replay: {} lines -> {} (clipboard={})",
                result.lines,
                result.path.display(),
                result.copied
            );
        }
        Err(e) => crate::log_line!("replay: error: {e}"),
    }
}

/// EN: Re-reads the effective hotkey from config and re-registers it on the tray window.
/// VI: Đọc lại phím tắt hiệu lực từ config và đăng ký lại trên cửa sổ tray.
fn refresh_hotkey(hwnd: HWND) {
    let spec = HOTKEY_REFRESH.with(|h| h.borrow_mut().as_mut().map(|refresh| refresh()));
    if let Some((mods, vk)) = spec {
        hotkey::unregister_for(hwnd);
        match hotkey::register_for(hwnd, mods, vk) {
            Ok(()) if hotkey::is_modifier_only(vk) => {
                crate::log_line!("config: modifier-only hotkey (vk=0) - detected in hook");
            }
            Ok(()) => crate::log_line!("config: hotkey re-registered (vk={vk})"),
            Err(e) => crate::log_line!("config: cannot re-register hotkey: {e}"),
        }
    }
}

/// EN: Re-reads the configured 3-state menu theme and applies it to Win32 menus (D15).
/// VI: Đọc lại giao diện menu 3 trạng thái đã cấu hình và áp dụng cho menu Win32 (D15).
fn refresh_menu_theme() {
    let theme = THEME_REFRESH.with(|h| h.borrow_mut().as_mut().map(|refresh| refresh()));
    if let Some(theme) = theme {
        let ok = crate::theme::set_menu_theme(theme);
        crate::log_line!("theme: menu {theme:?} ok={ok}");
    }
}

/// EN: Switches V/E through the tray handler, updating tooltip and icon together.
/// VI: Đổi V/E qua handler của tray, cập nhật cả tooltip lẫn icon.
fn toggle_mode(hwnd: HWND) -> bool {
    let vn = dispatch(Command::ToggleMode);
    apply_mode_ui(hwnd, vn);
    vn
}

/// EN: Runs the mode toggle on the main thread for Settings' on-screen V/E slider.
/// VI: Chạy đổi chế độ trên main thread cho thanh trượt V/E trên màn hình của Settings.
pub fn toggle_mode_now() -> bool {
    let raw = TRAY_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return VN.with(Cell::get);
    }
    let hwnd = HWND(raw as *mut c_void);
    toggle_mode(hwnd)
}

/// EN: Shows the tray popup menu at the cursor and returns the chosen command id (0 = none).
/// VI: Hiện menu popup tray tại con trỏ và trả id lệnh được chọn (0 = không chọn).
fn handle_tray_command(hwnd: HWND, cmd: Command) {
    let vn = match cmd {
        Command::ToggleMode => toggle_mode(hwnd),
        _ => dispatch(cmd),
    };
    match cmd {
        Command::ToggleMode => {}
        Command::OpenSettings => {
            if LOOP_MODE.with(Cell::get) == LoopMode::Phase1 {
                SIGNAL.with(|s| s.set(Some(TraySignal::OpenSettings)));
            }
        }
        Command::Quit => {
            if LOOP_MODE.with(Cell::get) != LoopMode::Embedded {
                SIGNAL.with(|s| s.set(Some(TraySignal::Quit)));
            }
            set_tip(hwnd, vn);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        wm::WM_WTSSESSION_CHANGE => {
            // EN: Lock/unlock switches desktops; key-ups on the other desktop never reach our hook.
            // EN: Ask the hook thread to discard held-key state so stale modifiers cannot block a chord.
            // VI: Khoá/mở khoá đổi desktop; sự kiện nhả phím ở desktop kia không đến hook của ta.
            // VI: Nhờ thread hook xoá trạng thái phím đang giữ để modifier cũ không chặn tổ hợp.
            match crate::hook::post_chord_reset() {
                Ok(()) => crate::log_debug!("session: hotkey chord tracker reset (wp={})", wp.0),
                Err(e) => crate::log_line!("session: cannot reset hotkey chord tracker: {e}"),
            }
            LRESULT(0)
        }
        CONFIG_CHANGED => {
            refresh_hotkey(hwnd);
            refresh_menu_theme();
            LRESULT(0)
        }
        TOGGLE_MODE_MSG => {
            toggle_mode(hwnd);
            LRESULT(0)
        }
        DIAG_MSG => {
            // EN: Runs on the main/tray thread; the hook thread only posted the signal (B7).
            // VI: Chạy trên thread main/tray; thread hook chỉ gửi tín hiệu (B7).
            let kind = diag_kind_from(wp);
            DIAG_HANDLER.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut()
                    && let Some(handler) = slot.as_mut()
                {
                    handler(kind);
                }
            });
            LRESULT(0)
        }
        wm::WM_HOTKEY => {
            let id = i32::try_from(wp.0).unwrap_or(0);
            if id == hotkey::REPLAY_ID {
                dump_replay();
                return LRESULT(0);
            }
            toggle_mode(hwnd);
            LRESULT(0)
        }
        TRAY_CALLBACK => {
            let event = u32::try_from(lp.0 & 0xFFFF).unwrap_or(0);
            if event == wm::WM_RBUTTONUP || event == wm::WM_CONTEXTMENU {
                if let Some(cmd) = menu_command(popup_menu(hwnd)) {
                    handle_tray_command(hwnd, cmd);
                }
            } else if event == wm::WM_LBUTTONDBLCLK {
                toggle_mode(hwnd);
            }
            LRESULT(0)
        }
        wm::WM_SETTINGCHANGE | wm::WM_THEMECHANGED => {
            crate::theme::refresh_menu_theme();
            // SAFETY: EN — let Windows finish default handling of the broadcast message.
            // SAFETY: VI — để Windows xử lý mặc định tiếp message broadcast.
            unsafe { wm::DefWindowProcW(hwnd, msg, wp, lp) }
        }
        wm::WM_DESTROY => {
            // SAFETY: kết thúc vòng lặp message.
            unsafe { wm::PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: chuyển các message khác cho Windows xử lý.
        _ => unsafe { wm::DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: The tray menu has exactly Open/Quit in the two languages; no old extra commands remain.
    /// VI: Menu tray có đúng Mở/Thoát ở hai ngôn ngữ; không còn lệnh phụ cũ.
    #[test]
    fn d23_tray_menu_has_only_open_and_quit_in_ui_language() {
        assert_eq!(
            menu_entries(MenuLanguage::Vietnamese),
            [("Mở", CMD_SETTINGS), ("Thoát", CMD_QUIT)]
        );
        assert_eq!(
            menu_entries(MenuLanguage::English),
            [("Open", CMD_SETTINGS), ("Quit", CMD_QUIT)]
        );
        assert_eq!(menu_command(CMD_SETTINGS), Some(Command::OpenSettings));
        assert_eq!(menu_command(CMD_QUIT), Some(Command::Quit));
        assert_eq!(menu_command(0), None);
        assert_eq!(menu_command(usize::MAX), None);
    }

    /// EN: B7 — the diagnostics message wParam encodes Drain/Heartbeat round-trip without collisions.
    /// VI: B7 — wParam của message chẩn đoán mã hoá Drain/Heartbeat khứ hồi không nhầm lẫn.
    #[test]
    fn b7_diag_kind_roundtrips_through_wparam() {
        for kind in [DiagKind::Drain, DiagKind::Heartbeat] {
            let encoded = diag_marker(kind);
            assert_eq!(diag_kind_from(WPARAM(encoded)), kind);
        }
        assert_ne!(
            diag_marker(DiagKind::Drain),
            diag_marker(DiagKind::Heartbeat)
        );
    }
}
