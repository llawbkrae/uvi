//! EN: P3.5 — in-process transport harness: five representative controls, four transports, read-back.
//! VI: P3.5 — harness transport trong process: năm control đại diện, bốn transport, đọc lại text.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::time::{Duration, Instant};

use uvi_session::Effect;
use windows::Win32::Foundation::{FreeLibrary, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse as kbd;
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{PCWSTR, w};

use crate::WinError;

const WM_SELFTEST_CLEAR: u32 = wm::WM_APP + 1;
const MAX_BACKSPACES: u16 = 64;

/// EN: Transport strategy applied to each `Effect::Replace` during the scenario.
/// VI: Chiến lược transport áp cho từng `Effect::Replace` trong kịch bản.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// EN: One `SendInput` batch per key (backspaces + Unicode together).
    /// VI: Một batch `SendInput` cho mỗi phím (backspace + Unicode cùng lượt).
    Unicode,
    /// EN: Backspaces batch, settle delay, text batch (console/Electron behaviour).
    /// VI: Batch backspace, chờ settle, batch text (hành vi console/Electron).
    Split { settle_ms: u16 },
    /// EN: Synchronous `EM_SETSEL` + `EM_REPLACESEL` (Edit/RichEdit).
    /// VI: `EM_SETSEL` + `EM_REPLACESEL` đồng bộ (Edit/RichEdit).
    EditMessage,
    /// EN: Backspaces via `SendInput`, text via clipboard + Ctrl+V.
    /// VI: Backspace bằng `SendInput`, text qua clipboard + Ctrl+V.
    Clipboard,
}

impl Transport {
    fn label(self) -> &'static str {
        match self {
            Self::Unicode => "Unicode",
            Self::Split { .. } => "Split(8ms)",
            Self::EditMessage => "EditMessage",
            Self::Clipboard => "Clipboard+CtrlV",
        }
    }
}

/// EN: One scenario key: its policy effects plus the raw character when policy returns Pass.
/// VI: Một phím kịch bản: các Effect của policy và ký tự gốc khi policy trả Pass.
#[derive(Clone, Debug)]
pub struct Step {
    pub effects: Vec<Effect>,
    pub pass: Option<char>,
}

/// EN: Result of one control × transport cell.
/// VI: Kết quả một ô control × transport.
#[derive(Clone, Debug)]
pub struct Row {
    pub control: &'static str,
    pub class: String,
    pub transport: &'static str,
    pub pass: bool,
    pub got: String,
    pub note: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Edit,
    RichEdit,
    Console,
    Scintilla,
    Custom,
}

struct Control {
    kind: Kind,
    hwnd: HWND,
    label: &'static str,
    class: String,
}

thread_local! {
    /// EN: Text buffers for the representative stub controls (keyed by HWND).
    /// VI: Bộ đệm text cho các control stub đại diện (khoá theo HWND).
    static STUB_TEXT: RefCell<HashMap<isize, Vec<u16>>> = RefCell::new(HashMap::new());
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn key_input(vk: u16, scan: u16, flags: kbd::KEYBD_EVENT_FLAGS) -> kbd::INPUT {
    kbd::INPUT {
        r#type: kbd::INPUT_KEYBOARD,
        Anonymous: kbd::INPUT_0 {
            ki: kbd::KEYBDINPUT {
                wVk: kbd::VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_inputs(inputs: &[kbd::INPUT]) {
    if inputs.is_empty() {
        return;
    }
    let Ok(size) = i32::try_from(size_of::<kbd::INPUT>()) else {
        return;
    };
    // SAFETY: EN — inputs is a valid slice; size is the exact INPUT struct size.
    // SAFETY: VI — inputs là slice hợp lệ; size đúng kích thước struct INPUT.
    unsafe {
        let _ = kbd::SendInput(inputs, size);
    }
}

fn push_backspaces(out: &mut Vec<kbd::INPUT>, n: u16) {
    for _ in 0..n.min(MAX_BACKSPACES) {
        out.push(key_input(kbd::VK_BACK.0, 0, kbd::KEYBD_EVENT_FLAGS(0)));
        out.push(key_input(kbd::VK_BACK.0, 0, kbd::KEYEVENTF_KEYUP));
    }
}

fn push_unicode(out: &mut Vec<kbd::INPUT>, text: &str) {
    let mut buf = [0u16; 2];
    for ch in text.chars() {
        for unit in ch.encode_utf16(&mut buf) {
            out.push(key_input(0, *unit, kbd::KEYEVENTF_UNICODE));
            out.push(key_input(
                0,
                *unit,
                kbd::KEYBD_EVENT_FLAGS(kbd::KEYEVENTF_UNICODE.0 | kbd::KEYEVENTF_KEYUP.0),
            ));
        }
    }
}

fn send_ctrl_v() {
    let ctrl = kbd::VK_CONTROL.0;
    let v = kbd::VK_V.0;
    let inputs = [
        key_input(ctrl, 0, kbd::KEYBD_EVENT_FLAGS(0)),
        key_input(v, 0, kbd::KEYBD_EVENT_FLAGS(0)),
        key_input(v, 0, kbd::KEYEVENTF_KEYUP),
        key_input(ctrl, 0, kbd::KEYEVENTF_KEYUP),
    ];
    send_inputs(&inputs);
}

fn pump_for(ms: u64) {
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        let mut msg = wm::MSG::default();
        // SAFETY: EN — PeekMessageW writes into a local MSG; only this thread's messages are pumped.
        // SAFETY: VI — PeekMessageW ghi vào MSG cục bộ; chỉ pump message của thread này.
        unsafe {
            while wm::PeekMessageW(ptr::from_mut(&mut msg), None, 0, 0, wm::PM_REMOVE).as_bool() {
                let _ = wm::TranslateMessage(ptr::from_ref(&msg));
                wm::DispatchMessageW(ptr::from_ref(&msg));
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn read_control(hwnd: HWND) -> String {
    let mut buf = [0u16; 2048];
    let n = usize::try_from(
        // SAFETY: EN — WM_GETTEXT copies into buf with explicit capacity in wParam.
        // SAFETY: VI — WM_GETTEXT chép vào buf với sức chứa chỉ định trong wParam.
        unsafe {
            wm::SendMessageW(
                hwnd,
                wm::WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr().cast::<c_void>() as isize)),
            )
        }
        .0,
    )
    .unwrap_or(0)
    .min(buf.len().saturating_sub(1));
    String::from_utf16_lossy(&buf[..n])
}

fn paste_into_stub(hwnd: HWND) {
    if let Some(text) = crate::clipboard::get_text() {
        STUB_TEXT.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                let buf = map.entry(hwnd.0 as isize).or_default();
                buf.extend(text.encode_utf16());
            }
        });
    }
}

unsafe extern "system" fn stub_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        wm::WM_CHAR => {
            let unit = u16::try_from(wp.0 & 0xFFFF).unwrap_or(0);
            STUB_TEXT.with(|cell| {
                if let Ok(mut map) = cell.try_borrow_mut() {
                    let buf = map.entry(hwnd.0 as isize).or_default();
                    if unit == 0x08 {
                        buf.pop();
                    } else if unit >= 0x20 {
                        buf.push(unit);
                    }
                }
            });
            LRESULT(0)
        }
        wm::WM_KEYDOWN => {
            let vk = u16::try_from(wp.0 & 0xFFFF).unwrap_or(0);
            // SAFETY: EN — GetKeyState takes only a virtual-key index.
            // SAFETY: VI — GetKeyState chỉ nhận chỉ số phím ảo.
            let ctrl_down = unsafe { kbd::GetKeyState(i32::from(kbd::VK_CONTROL.0)) } < 0;
            if vk == kbd::VK_V.0 && ctrl_down {
                paste_into_stub(hwnd);
            }
            LRESULT(0)
        }
        wm::WM_PASTE => {
            paste_into_stub(hwnd);
            LRESULT(0)
        }
        wm::WM_GETTEXT => {
            let cap = wp.0;
            let dst = lp.0 as *mut u16;
            if dst.is_null() || cap == 0 {
                return LRESULT(0);
            }
            STUB_TEXT.with(|cell| {
                let map = cell.borrow();
                let empty = Vec::new();
                let text = map.get(&(hwnd.0 as isize)).unwrap_or(&empty);
                let n = text.len().min(cap.saturating_sub(1));
                // SAFETY: EN — caller provided a writable buffer of `cap` units via WM_GETTEXT.
                // SAFETY: VI — bên gọi cung cấp bộ đệm ghi được `cap` unit qua WM_GETTEXT.
                unsafe {
                    ptr::copy_nonoverlapping(text.as_ptr(), dst, n);
                    *dst.add(n) = 0;
                }
                LRESULT(isize::try_from(n).unwrap_or(0))
            })
        }
        wm::WM_GETTEXTLENGTH => STUB_TEXT.with(|cell| {
            let map = cell.borrow();
            let len = map.get(&(hwnd.0 as isize)).map_or(0, Vec::len);
            LRESULT(isize::try_from(len).unwrap_or(0))
        }),
        WM_SELFTEST_CLEAR => {
            STUB_TEXT.with(|cell| {
                if let Ok(mut map) = cell.try_borrow_mut() {
                    map.insert(hwnd.0 as isize, Vec::new());
                }
            });
            LRESULT(0)
        }
        wm::WM_NCDESTROY => {
            STUB_TEXT.with(|cell| {
                if let Ok(mut map) = cell.try_borrow_mut() {
                    map.remove(&(hwnd.0 as isize));
                }
            });
            // SAFETY: EN — forward WM_NCDESTROY to default window procedure.
            // SAFETY: VI — chuyển WM_NCDESTROY cho thủ tục cửa sổ mặc định.
            unsafe { wm::DefWindowProcW(hwnd, msg, wp, lp) }
        }
        // SAFETY: EN — default handling for all other messages.
        // SAFETY: VI — xử lý mặc định cho mọi message khác.
        _ => unsafe { wm::DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        wm::WM_DESTROY => {
            // SAFETY: EN — ends the harness message loop.
            // SAFETY: VI — kết thúc vòng lặp message của harness.
            unsafe { wm::PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: EN — default handling for all other messages.
        // SAFETY: VI — xử lý mặc định cho mọi message khác.
        _ => unsafe { wm::DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

struct SelftestWindow {
    hwnd: HWND,
    controls: Vec<Control>,
    rich_edit_lib: Option<windows::Win32::Foundation::HMODULE>,
}

impl Drop for SelftestWindow {
    fn drop(&mut self) {
        // SAFETY: EN — destroys this harness window (and its children); handle came from CreateWindowExW.
        // SAFETY: VI — huỷ cửa sổ harness (và các control con); handle do CreateWindowExW tạo.
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = wm::DestroyWindow(self.hwnd);
            }
            if let Some(lib) = self.rich_edit_lib.take() {
                let _ = FreeLibrary(lib);
            }
        }
    }
}

impl SelftestWindow {
    #[allow(clippy::too_many_lines)]
    fn open() -> Result<Self, WinError> {
        let hinst = {
            // SAFETY: EN — GetModuleHandleW(None) returns this module's handle.
            // SAFETY: VI — GetModuleHandleW(None) trả handle của module này.
            let module = unsafe { GetModuleHandleW(None) }.map_err(WinError::Win)?;
            HINSTANCE(module.0)
        };
        register_class(hinst, w!("uvi.selftest"), Some(main_proc))?;
        register_class(hinst, w!("UviSelftestConsole"), Some(stub_proc))?;
        register_class(hinst, w!("UviSelftestScintilla"), Some(stub_proc))?;
        register_class(hinst, w!("UviSelftestCustom"), Some(stub_proc))?;
        // SAFETY: EN — creates the visible harness window on this thread; returns a live HWND.
        // SAFETY: VI — tạo cửa sổ harness hiển thị trên thread này; trả HWND đang sống.
        let hwnd = unsafe {
            wm::CreateWindowExW(
                wm::WS_EX_APPWINDOW,
                w!("uvi.selftest"),
                w!("uvi-selftest"),
                wm::WS_OVERLAPPEDWINDOW | wm::WS_VISIBLE,
                80,
                80,
                760,
                430,
                None,
                None,
                Some(hinst),
                None,
            )
        }
        .map_err(WinError::Win)?;

        // SAFETY: EN — show and paint the harness window before creating focused child controls.
        // SAFETY: VI — hiện và vẽ cửa sổ harness trước khi tạo các control con nhận focus.
        unsafe {
            let _ = wm::ShowWindow(hwnd, wm::SW_SHOW);
            let _ = UpdateWindow(hwnd);
        }
        pump_for(30);

        let mut controls = Vec::new();
        let edit_style = child_style(
            wm::WS_CHILD.0
                | wm::WS_VISIBLE.0
                | wm::WS_BORDER.0
                | wm::WS_VSCROLL.0
                | u32::try_from(wm::ES_MULTILINE).unwrap_or(0)
                | u32::try_from(wm::ES_AUTOHSCROLL).unwrap_or(0)
                | u32::try_from(wm::ES_NOHIDESEL).unwrap_or(0),
        );
        // SAFETY: EN — creates the standard EDIT child; class is a system class.
        // SAFETY: VI — tạo control EDIT chuẩn; lớp là lớp hệ thống.
        let edit = unsafe {
            wm::CreateWindowExW(
                wm::WS_EX_CLIENTEDGE,
                w!("EDIT"),
                w!(""),
                edit_style,
                16,
                16,
                716,
                54,
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
        }
        .map_err(WinError::Win)?;
        controls.push(Control {
            kind: Kind::Edit,
            hwnd: edit,
            label: "Edit (plain)",
            class: "EDIT".to_owned(),
        });

        // SAFETY: EN — loads Msftedit.dll so RICHEDIT50W is registered in this process.
        // SAFETY: VI — nạp Msftedit.dll để RICHEDIT50W được đăng ký trong process này.
        let rich_lib = unsafe { LoadLibraryW(w!("Msftedit.dll")) }.map_err(WinError::Win)?;
        let mut rich = None;
        let mut rich_class = "RICHEDIT50W";
        for (class, name) in [
            (w!("RichEditD2DPT"), "RichEditD2DPT"),
            (w!("RICHEDIT50W"), "RICHEDIT50W"),
        ] {
            // SAFETY: EN — attempts to create the RichEdit child; falls back to the next class name.
            // SAFETY: VI — thử tạo control RichEdit con; nếu lỗi thì thử tên lớp kế tiếp.
            if let Ok(handle) = unsafe {
                wm::CreateWindowExW(
                    wm::WS_EX_CLIENTEDGE,
                    class,
                    w!(""),
                    edit_style,
                    16,
                    78,
                    716,
                    54,
                    Some(hwnd),
                    None,
                    Some(hinst),
                    None,
                )
            } {
                rich = Some(handle);
                rich_class = name;
                break;
            }
        }
        let Some(rich) = rich else {
            // SAFETY: EN — release the library before returning the creation error.
            // SAFETY: VI — nhả thư viện trước khi trả lỗi tạo control.
            unsafe {
                let _ = FreeLibrary(rich_lib);
            }
            return Err(WinError::Selftest);
        };
        controls.push(Control {
            kind: Kind::RichEdit,
            hwnd: rich,
            label: "RichEdit",
            class: rich_class.to_owned(),
        });

        for (kind, class, label, y) in [
            (
                Kind::Console,
                w!("UviSelftestConsole"),
                "Console host (stub)",
                140,
            ),
            (
                Kind::Scintilla,
                w!("UviSelftestScintilla"),
                "Scintilla (stub)",
                202,
            ),
            (Kind::Custom, w!("UviSelftestCustom"), "Custom (stub)", 264),
        ] {
            // SAFETY: EN — creates a representative child window using our registered stub class.
            // SAFETY: VI — tạo cửa sổ con đại diện với lớp stub đã đăng ký.
            let handle = unsafe {
                wm::CreateWindowExW(
                    wm::WS_EX_CLIENTEDGE,
                    class,
                    w!(""),
                    edit_style,
                    16,
                    y,
                    716,
                    54,
                    Some(hwnd),
                    None,
                    Some(hinst),
                    None,
                )
            }
            .map_err(WinError::Win)?;
            let class_name = match kind {
                Kind::Console => "UviSelftestConsole (stub)",
                Kind::Scintilla => "UviSelftestScintilla (stub)",
                _ => "UviSelftestCustom (stub)",
            };
            controls.push(Control {
                kind,
                hwnd: handle,
                label,
                class: class_name.to_owned(),
            });
        }

        pump_for(40);
        Ok(Self {
            hwnd,
            controls,
            rich_edit_lib: Some(rich_lib),
        })
    }

    fn clear_control(control: &Control) {
        if matches!(control.kind, Kind::Edit | Kind::RichEdit) {
            let empty = wide_null("");
            // SAFETY: EN — WM_SETTEXT copies the NUL-terminated UTF-16 empty string.
            // SAFETY: VI — WM_SETTEXT chép chuỗi UTF-16 rỗng kết thúc NUL.
            unsafe {
                wm::SendMessageW(
                    control.hwnd,
                    wm::WM_SETTEXT,
                    None,
                    Some(LPARAM(empty.as_ptr().cast::<c_void>() as isize)),
                );
            }
        } else {
            // SAFETY: EN — custom clear message handled by the stub window procedure.
            // SAFETY: VI — message clear tuỳ biến do thủ tục cửa sổ stub xử lý.
            unsafe {
                wm::SendMessageW(control.hwnd, WM_SELFTEST_CLEAR, None, None);
            }
        }
    }

    fn focus_control(&self, control: &Control) -> bool {
        // SAFETY: EN — brings the harness window to foreground and focuses its child control.
        // SAFETY: VI — đưa cửa sổ harness lên foreground và focus control con của nó.
        unsafe {
            let _ = wm::ShowWindow(self.hwnd, wm::SW_SHOW);
            let _ = wm::SetWindowPos(
                self.hwnd,
                Some(wm::HWND_TOPMOST),
                0,
                0,
                0,
                0,
                wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_SHOWWINDOW,
            );
            let fg = wm::GetForegroundWindow();
            let fg_tid = if fg.0.is_null() {
                0
            } else {
                wm::GetWindowThreadProcessId(fg, None)
            };
            let cur_tid = windows::Win32::System::Threading::GetCurrentThreadId();
            let attached = fg_tid != 0
                && fg_tid != cur_tid
                && windows::Win32::System::Threading::AttachThreadInput(cur_tid, fg_tid, true)
                    .as_bool();
            let _ = wm::BringWindowToTop(self.hwnd);
            let _ = wm::SetForegroundWindow(self.hwnd);
            let _ = kbd::SetActiveWindow(self.hwnd);
            let _ = kbd::SetFocus(Some(control.hwnd));
            if attached {
                let _ =
                    windows::Win32::System::Threading::AttachThreadInput(cur_tid, fg_tid, false);
            }
        }
        pump_for(25);
        // SAFETY: EN — read back foreground and focus handles for this GUI thread.
        // SAFETY: VI — đọc lại handle foreground và focus của thread GUI này.
        let focused =
            unsafe { wm::GetForegroundWindow() == self.hwnd && kbd::GetFocus() == control.hwnd };
        if focused {
            return true;
        }
        // EN: Fallback: a real click on our own topmost control activates it (foreground lock).
        // VI: Dự phòng: click thật vào control topmost của chính mình để kích hoạt (foreground lock).
        let mut rect = windows::Win32::Foundation::RECT::default();
        // SAFETY: EN — read the control rect and click only if that point hit-tests to our control.
        // SAFETY: VI — đọc rect control và chỉ click nếu điểm đó hit-test đúng control của mình.
        unsafe {
            if wm::GetWindowRect(control.hwnd, &raw mut rect).is_err() {
                return false;
            }
        }
        let center = windows::Win32::Foundation::POINT {
            x: rect.left + (rect.right - rect.left) / 2,
            y: rect.top + (rect.bottom - rect.top) / 2,
        };
        // SAFETY: EN — WindowFromPoint/SetCursorPos only inspect/move the pointer.
        // SAFETY: VI — WindowFromPoint/SetCursorPos chỉ kiểm tra/di chuyển con trỏ.
        let hit = unsafe {
            let hit = wm::WindowFromPoint(center);
            if hit != control.hwnd && hit != self.hwnd {
                return false;
            }
            let _ = wm::SetCursorPos(center.x, center.y);
            hit
        };
        let _ = hit;
        pump_for(10);
        let mouse_down = kbd::INPUT {
            r#type: kbd::INPUT_MOUSE,
            Anonymous: kbd::INPUT_0 {
                mi: kbd::MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: kbd::MOUSEEVENTF_LEFTDOWN,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let mouse_up = kbd::INPUT {
            r#type: kbd::INPUT_MOUSE,
            Anonymous: kbd::INPUT_0 {
                mi: kbd::MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: kbd::MOUSEEVENTF_LEFTUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[mouse_down, mouse_up]);
        pump_for(60);
        // SAFETY: EN — read back foreground and focus handles after the click.
        // SAFETY: VI — đọc lại handle foreground và focus sau cú click.
        unsafe { wm::GetForegroundWindow() == self.hwnd && kbd::GetFocus() == control.hwnd }
    }

    fn run_transport(
        &self,
        control: &Control,
        transport: Transport,
        steps: &[Step],
        expected: &str,
    ) -> Row {
        Self::clear_control(control);
        pump_for(10);
        if !matches!(transport, Transport::EditMessage) && !self.focus_control(control) {
            return Row {
                control: control.label,
                class: control.class.clone(),
                transport: transport.label(),
                pass: false,
                got: "<no focus>".to_owned(),
                note: "khong lay duoc focus/foreground",
            };
        }
        let note = match transport {
            Transport::Unicode => run_unicode(steps),
            Transport::Split { settle_ms } => run_split(steps, settle_ms),
            Transport::EditMessage => run_edit_message(control.hwnd, steps),
            Transport::Clipboard => run_clipboard(steps),
        };
        pump_for(60);
        let got = read_control(control.hwnd);
        Row {
            control: control.label,
            class: control.class.clone(),
            transport: transport.label(),
            pass: got == expected,
            got,
            note,
        }
    }

    fn run_all(&self, steps: &[Step], expected: &str) -> Vec<Row> {
        let transports = [
            Transport::Unicode,
            Transport::Split { settle_ms: 8 },
            Transport::EditMessage,
            Transport::Clipboard,
        ];
        let mut rows = Vec::new();
        for control in &self.controls {
            for transport in transports {
                rows.push(self.run_transport(control, transport, steps, expected));
            }
        }
        rows
    }
}

fn register_class(hinst: HINSTANCE, name: PCWSTR, proc_: wm::WNDPROC) -> Result<(), WinError> {
    let wc = wm::WNDCLASSEXW {
        cbSize: u32::try_from(size_of::<wm::WNDCLASSEXW>()).unwrap_or(0),
        lpfnWndProc: proc_,
        hInstance: hinst,
        lpszClassName: name,
        ..Default::default()
    };
    // SAFETY: EN — registers a window class with a static class name and valid procedure.
    // SAFETY: VI — đăng ký lớp cửa sổ với tên lớp tĩnh và thủ tục hợp lệ.
    let atom = unsafe { wm::RegisterClassExW(&raw const wc) };
    if atom == 0 {
        return Err(WinError::Selftest);
    }
    Ok(())
}

fn child_style(bits: u32) -> wm::WINDOW_STYLE {
    wm::WINDOW_STYLE(bits)
}

fn run_unicode(steps: &[Step]) -> &'static str {
    for step in steps {
        let mut inputs = Vec::new();
        for effect in &step.effects {
            if let Effect::Replace { backspaces, text } = effect {
                push_backspaces(&mut inputs, *backspaces);
                push_unicode(&mut inputs, text.as_str());
            }
        }
        if let Some(ch) = step.pass {
            let mut one = String::new();
            one.push(ch);
            push_unicode(&mut inputs, &one);
        }
        send_inputs(&inputs);
        pump_for(15);
    }
    "SendInput Unicode (1 batch/phim)"
}

fn run_split(steps: &[Step], settle_ms: u16) -> &'static str {
    for step in steps {
        for effect in &step.effects {
            if let Effect::Replace { backspaces, text } = effect {
                let mut bs = Vec::new();
                push_backspaces(&mut bs, *backspaces);
                send_inputs(&bs);
                pump_for(u64::from(settle_ms.max(1)));
                let mut txt = Vec::new();
                push_unicode(&mut txt, text.as_str());
                send_inputs(&txt);
                pump_for(u64::from(settle_ms.max(1)));
            }
        }
        if let Some(ch) = step.pass {
            let mut one = String::new();
            one.push(ch);
            let mut txt = Vec::new();
            push_unicode(&mut txt, &one);
            send_inputs(&txt);
            pump_for(u64::from(settle_ms.max(1)));
        }
    }
    "SendInput tach batch + settle"
}

fn run_edit_message(hwnd: HWND, steps: &[Step]) -> &'static str {
    let mut model = String::new();
    for step in steps {
        for effect in &step.effects {
            if let Effect::Replace { backspaces, text } = effect {
                let n = model
                    .chars()
                    .count()
                    .saturating_sub(usize::from(*backspaces));
                model = model.chars().take(n).collect();
                model.push_str(text.as_str());
            }
        }
        if let Some(ch) = step.pass {
            model.push(ch);
        }
        let wide = wide_null(&model);
        // SAFETY: EN — EM_SETSEL(-1) selects all; EM_REPLACESEL replaces selection with NUL-terminated text.
        // SAFETY: VI — EM_SETSEL(-1) chọn toàn bộ; EM_REPLACESEL thay vùng chọn bằng text kết thúc NUL.
        unsafe {
            wm::SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            wm::SendMessageW(
                hwnd,
                EM_REPLACESEL,
                Some(WPARAM(1)),
                Some(LPARAM(wide.as_ptr().cast::<c_void>() as isize)),
            );
        }
        pump_for(5);
    }
    "EM_SETSEL(0,-1) + EM_REPLACESEL"
}

fn run_clipboard(steps: &[Step]) -> &'static str {
    for step in steps {
        for effect in &step.effects {
            if let Effect::Replace { backspaces, text } = effect {
                let mut bs = Vec::new();
                push_backspaces(&mut bs, *backspaces);
                send_inputs(&bs);
                pump_for(10);
                if !text.is_empty() && crate::clipboard::set_text(text.as_str()) {
                    send_ctrl_v();
                    pump_for(120);
                }
            }
        }
        if let Some(ch) = step.pass {
            let mut one = String::new();
            one.push(ch);
            let mut txt = Vec::new();
            push_unicode(&mut txt, &one);
            send_inputs(&txt);
            pump_for(10);
        }
    }
    "backspaces SendInput + clipboard Ctrl+V"
}

/// EN: Runs the 5-control × 4-transport matrix and returns one row per cell.
/// VI: Chạy ma trận 5 control × 4 transport và trả một dòng cho mỗi ô.
pub fn run(steps: &[Step], expected: &str) -> Result<Vec<Row>, WinError> {
    let window = SelftestWindow::open()?;
    Ok(window.run_all(steps, expected))
}

impl Row {
    pub fn report_line(&self) -> String {
        let status = if self.pass { "PASS" } else { "FAIL" };
        format!(
            "{:<20} {:<28} {:<19} {}  got={:?}  ({})",
            self.control, self.class, self.transport, status, self.got, self.note
        )
    }
}
