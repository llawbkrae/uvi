//! `WH_KEYBOARD_LL` + `WH_MOUSE_LL` — cài/gỡ, `catch_unwind`, bỏ qua sự kiện tự inject, đo thời gian.
//! Hook chuột chỉ tăng bộ đếm khi nhấn nút để vô hiệu hoá lịch sử từ đã chốt.
//!
//! **Luật của file này: callback không được I/O.** Ghi console/file trong hook có thể chặn
//! quá `LowLevelHooksTimeout` (300 ms) — Windows khi đó **bỏ im lặng** hook, và triệu chứng
//! là "cài được, `/hook` sống, nhưng không nhận phím nào nữa". Thread hook chỉ ghi atomics/ring
//! bằng `try_lock` rồi gửi tín hiệu; thread main/tray ghi log, nhịp tim và crash log (B6/B7).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use uvi_session::{Effect, Key, KeyEvent};
use windows::Win32::Foundation as fnd;
use windows::Win32::System::LibraryLoader as libl;
use windows::Win32::UI::WindowsAndMessaging as wm;

use crate::WinError;

/// Message riêng để thread A báo đổi V/E sang thread B (`WM_APP + 1`).
pub const WM_MODE: u32 = wm::WM_APP + 1;

/// Message "co hieu ung cho xu ly" — hook chi xep hang, khong tu go phim (R12).
pub const WM_OUTPUT: u32 = wm::WM_APP + 2;

/// EN: Private message asking the hook thread to clear the modifier-only chord state.
/// VI: Message riêng yêu cầu thread hook xoá trạng thái tổ hợp chỉ modifier.
const WM_CHORD_RESET: u32 = wm::WM_APP + 3;

static SELF_TID: AtomicU32 = AtomicU32::new(0);
static MOUSE_HOOK: AtomicUsize = AtomicUsize::new(0);
/// EN: Monotonic counter bumped when the caret may have moved outside uvi's tracked region.
/// VI: Bộ đếm đơn điệu tăng khi con trỏ có thể đã rời vùng văn bản uvi đang theo dõi.
static HISTORY_EPOCH: AtomicU64 = AtomicU64::new(0);
static LAST_FOREGROUND: AtomicUsize = AtomicUsize::new(0);

/// EN: Decision from the policy callback for one hook event.
/// VI: Quyết định của policy cho một sự kiện hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// EN: Let the original event through (`CallNextHookEx`).
    /// VI: Cho sự kiện gốc đi tiếp (`CallNextHookEx`).
    Pass,
    /// EN: Eat the original event; policy/output queue handles it.
    /// VI: Nuốt sự kiện gốc; policy/hàng đợi output đã xử lý.
    Swallow,
    /// EN: Eat now and replay the same raw event after queued outputs are sent.
    /// VI: Nuốt bây giờ và phát lại đúng sự kiện gốc sau khi gửi xong output đang chờ.
    Defer,
}

/// EN: Raw fields of one `WH_KEYBOARD_LL` event plus callback-time modifier/layout context.
/// VI: Các trường thô của một sự kiện `WH_KEYBOARD_LL` kèm ngữ cảnh modifier/layout lúc callback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyEventInfo {
    pub vk: u32,
    pub scan: u32,
    pub flags: u32,
    pub time: u32,
    pub extra: usize,
    pub mods: u8,
    pub layout: usize,
    /// EN: True only when debug logging is on and the callback-time focus is proven Safe (A1/H6).
    /// VI: Chỉ đúng khi debug log bật và focus lúc callback được chứng minh Safe (A1/H6).
    pub key_log_safe: bool,
}

/// EN: Policy callback for one key; receives raw diagnostics for logging and deferred replay.
/// VI: Callback policy cho một phím; nhận dữ liệu chẩn đoán thô để ghi log và hoãn phát lại.
pub type Callback = fn(KeyEvent, KeyEventInfo) -> KeyAction;

/// EN: One ordered output action: an effect or a raw Pass key replayed later (FIFO order).
/// VI: Một hành động output có thứ tự: một effect hoặc một phím Pass gốc phát lại sau (thứ tự FIFO).
// EN: Effects stay inline in the callback-safe outbox; boxing would allocate on the hook path.
// VI: Effect nằm trực tiếp trong outbox an toàn cho callback; boxing sẽ cấp phát trên đường hook.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy)]
pub enum OutAction {
    /// EN: An effect carrying the key-log sequence that produced it (0 when debug logging is off).
    /// VI: Một effect kèm số thứ tự log phím đã sinh ra nó (0 khi tắt debug log).
    Effect {
        seq: u64,
        effect: Effect,
    },
    RawKey {
        vk: u32,
        scan: u32,
        flags: u32,
    },
}

/// EN: Capacity of the single ordered outbox shared by effects and deferred Pass keys.
/// VI: Sức chứa outbox có thứ tự dùng chung cho effect và phím Pass đã hoãn.
pub const OUTBOX_CAP: usize = 128;

const EMPTY_OUT: OutAction = OutAction::Effect {
    seq: 0,
    effect: Effect::Pass,
};

// EN: Thread-B ordered outbox filled in the hook callback, drained by the message loop.
// VI: Outbox có thứ tự của thread B do callback hook ghi, message loop drain ra ngoài.
thread_local! {
    static OUTBOX: RefCell<([OutAction; OUTBOX_CAP], usize)> =
        const { RefCell::new(([EMPTY_OUT; OUTBOX_CAP], 0)) };
    /// EN: True while this thread is inside the `WH_KEYBOARD_LL` callback (B6, R12).
    /// VI: Đúng khi thread này đang trong callback `WH_KEYBOARD_LL` (B6, R12).
    static IN_CALLBACK: Cell<bool> = const { Cell::new(false) };
}

/// EN: RAII scope marking "inside hook callback"; restores the previous flag even on unwind (B6).
/// VI: Phạm vi RAII đánh dấu "đang trong callback hook"; khôi phục cờ trước đó kể cả khi unwind (B6).
struct CallbackScope {
    previous: bool,
}

impl CallbackScope {
    fn enter() -> Self {
        let previous = IN_CALLBACK.with(|flag| {
            let previous = flag.get();
            flag.set(true);
            previous
        });
        Self { previous }
    }
}

impl Drop for CallbackScope {
    fn drop(&mut self) {
        IN_CALLBACK.with(|flag| flag.set(self.previous));
    }
}

/// EN: True while the current thread runs the low-level hook callback; the global panic hook must
/// EN: not allocate, format, capture a backtrace, do file I/O or call the previous hook (B6).
/// VI: Đúng khi thread hiện tại chạy callback hook mức thấp; panic hook toàn cục không được
/// VI: cấp phát, định dạng, lấy backtrace, I/O file hay gọi hook trước (B6).
pub fn in_callback() -> bool {
    IN_CALLBACK.with(Cell::get)
}

/// EN: Number of `Defer` requests that fell back to `Pass` because the outbox was full (B8).
/// VI: Số lần yêu cầu `Defer` không vào được outbox và đã cho phím đi xuyên (`Pass`), B8.
static DEFER_FALLBACKS: AtomicUsize = AtomicUsize::new(0);

/// EN: Append one action to the outbox; ring/atomic only, safe inside the hook callback (R12).
/// VI: Thêm một hành động vào outbox; chỉ ring/atomic, an toàn trong callback hook (R12).
fn enqueue(action: &OutAction) -> bool {
    OUTBOX.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return false;
        };
        let (items, len) = &mut *slot;
        if *len == OUTBOX_CAP {
            return false;
        }
        items[*len] = *action;
        *len += 1;
        true
    })
}

/// EN: Queue a `Replace` effect in callback order; returns false if the outbox is full.
/// VI: Xếp một effect `Replace` đúng thứ tự callback; trả false nếu outbox đầy.
pub fn enqueue_effect(seq: u64, effect: &Effect) -> bool {
    enqueue(&OutAction::Effect {
        seq,
        effect: *effect,
    })
}

/// EN: Whether the thread-local outbox has at least one free slot (B8 pre-check before policy).
/// VI: Outbox thread-local có ít nhất một slot trống không (B8 kiểm tra trước policy).
pub fn outbox_has_room() -> bool {
    OUTBOX.with(|cell| match cell.try_borrow() {
        Ok(slot) => {
            let (_, len) = &*slot;
            *len < OUTBOX_CAP
        }
        Err(_) => false,
    })
}

/// EN: Queue one raw Pass key at its original position; false when the outbox is full/borrowed
/// EN: (the caller must let the key pass instead of swallowing it, B8).
/// VI: Xếp một phím Pass gốc đúng vị trí ban đầu; false khi outbox đầy/đang borrow
/// VI: (bên gọi phải cho phím đi xuyên thay vì nuốt, B8).
fn enqueue_raw(vk: u32, scan: u32, flags: u32) -> bool {
    if !enqueue(&OutAction::RawKey { vk, scan, flags }) {
        DEFER_FALLBACKS.fetch_add(1, Ordering::Relaxed);
        return false;
    }
    true
}

/// EN: Handles `KeyAction::Defer`: swallow only when the raw key is queued; on outbox failure
/// EN: the key must pass through (B8).
/// VI: Xử lý `KeyAction::Defer`: chỉ nuốt khi phím gốc vào được outbox; outbox lỗi thì phím
/// VI: phải đi xuyên (B8).
fn defer_raw_key(vk: u32, scan: u32, flags: u32) -> bool {
    enqueue_raw(vk, scan, flags)
}

/// EN: Copy all queued actions out in FIFO order and clear the outbox (stack copy only).
/// VI: Chép toàn bộ hành động đang chờ ra theo thứ tự FIFO rồi xoá outbox (chỉ chép stack).
pub fn take_outbox(out: &mut [OutAction; OUTBOX_CAP]) -> usize {
    let mut n = 0usize;
    OUTBOX.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return;
        };
        let (items, len) = &mut *slot;
        n = *len;
        out[..n].copy_from_slice(&items[..n]);
        *len = 0;
    });
    n
}

/// Loại quyết định của phím gần nhất.
pub const KIND_NONE: u8 = 0;
pub const KIND_INJECTED: u8 = 1;
pub const KIND_PASS: u8 = 2;
pub const KIND_SWALLOW: u8 = 3;

static CALLBACK: OnceLock<Callback> = OnceLock::new();
static HOOK: AtomicUsize = AtomicUsize::new(0);
static LAST_US: AtomicU32 = AtomicU32::new(0);
static MAX_US: AtomicU32 = AtomicU32::new(0);
static CALLS: AtomicUsize = AtomicUsize::new(0);
static SWALLOWED: AtomicUsize = AtomicUsize::new(0);
static SKIPPED: AtomicUsize = AtomicUsize::new(0);
/// Số lần policy sinh `Replace` (app báo vào, hook chỉ đếm).
static OUTPUTS: AtomicUsize = AtomicUsize::new(0);
/// EN: Key-log records dropped because the shared ring was full or its lock was busy.
/// VI: Số bản ghi log phím bị bỏ vì ring dùng chung đã đầy hoặc khóa đang bận.
static KEY_LOG_DROPS: AtomicUsize = AtomicUsize::new(0);
/// EN: Number of V-mode keys passed through because the outbox was full (B8 fallback).
/// VI: Số phím V mode được cho đi xuyên vì outbox đầy (fallback B8).
static OUTBOX_FALLBACKS: AtomicUsize = AtomicUsize::new(0);
/// Sự kiện bị bỏ gần nhất: `(vk, flags)` — để biết phím của người dùng có bị đánh dấu inject không.
static LAST_SKIP: AtomicU64 = AtomicU64::new(0);

/// Ảnh chụp phím gần nhất — callback chỉ ghi, thread main/tray mới đọc và in.
static LAST_KEY: AtomicU64 = AtomicU64::new(0);
static LAST_KIND: AtomicU8 = AtomicU8::new(KIND_NONE);

/// Thời gian (micro giây) của lần callback gần nhất — số đo thật cho R12.
pub fn last_call_micros() -> u32 {
    LAST_US.load(Ordering::Relaxed)
}

/// App gọi khi đã gửi `SendInput` — chỉ tăng biến đếm, không I/O.
pub fn note_output() {
    OUTPUTS.fetch_add(1, Ordering::Relaxed);
}

/// EN: Count one dropped key-log record (ring full or borrow failed); atomic only (R12).
/// VI: Đếm một bản ghi log phím bị bỏ (ring đầy hoặc borrow lỗi); chỉ atomic (R12).
pub fn note_log_drop() {
    KEY_LOG_DROPS.fetch_add(1, Ordering::Relaxed);
}

/// EN: Count one V-mode key passed through after an outbox-full fallback; atomic only (R12).
/// VI: Đếm một phím V mode đi xuyên sau fallback outbox đầy; chỉ atomic (R12).
pub fn note_outbox_full_fallback() {
    OUTBOX_FALLBACKS.fetch_add(1, Ordering::Relaxed);
}

/// EN: Read the history invalidation epoch; the app compares it before applying a key.
/// VI: Đọc epoch vô hiệu hoá lịch sử; app so sánh trước khi áp dụng một phím.
pub fn history_epoch() -> u64 {
    HISTORY_EPOCH.load(Ordering::Relaxed)
}

/// EN: Bump the history epoch when focus changes; called only on the hook thread (R12).
/// VI: Tăng epoch lịch sử khi focus đổi; chỉ gọi trên thread hook (R12).
fn note_foreground_change() {
    // SAFETY: read-only handle query; no pointer parameters.
    let foreground = unsafe { wm::GetForegroundWindow() };
    let raw = foreground.0 as usize;
    let previous = LAST_FOREGROUND.swap(raw, Ordering::Relaxed);
    if previous != 0 && previous != raw {
        HISTORY_EPOCH.fetch_add(1, Ordering::Relaxed);
    }
}

/// EN: Low-level mouse hook: only bump the history epoch on button-down, never log or block.
/// VI: Hook chuột mức thấp: chỉ tăng epoch lịch sử khi nhấn nút, không log hay chặn sự kiện.
unsafe extern "system" fn mouse_proc(code: i32, wp: fnd::WPARAM, lp: fnd::LPARAM) -> fnd::LRESULT {
    // EN: The callback must never unwind through FFI (R12).
    // VI: Callback không được unwind xuyên FFI (R12).
    let _ = std::panic::catch_unwind(|| {
        if code >= 0 {
            let message = u32::try_from(wp.0).unwrap_or(0);
            if matches!(
                message,
                wm::WM_LBUTTONDOWN | wm::WM_RBUTTONDOWN | wm::WM_MBUTTONDOWN | wm::WM_XBUTTONDOWN
            ) {
                HISTORY_EPOCH.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
    // SAFETY: forward the untouched event to the next hook in the chain.
    unsafe { wm::CallNextHookEx(None, code, wp, lp) }
}

/// EN: Read the outbox-full fallback counter for the heartbeat and diagnostics.
/// VI: Đọc bộ đếm fallback outbox đầy cho nhịp tim và chẩn đoán.
pub fn outbox_full_fallbacks() -> usize {
    OUTBOX_FALLBACKS.load(Ordering::Relaxed)
}

/// Ghi `(vk, char)` của phím vào một atomic 64 bit: vk ở 32 bit cao, char ở 32 bit thấp.
fn store_last(vk: u32, ch: u32) {
    LAST_KEY.store((u64::from(vk) << 32) | u64::from(ch), Ordering::Relaxed);
}

/// EN: Clear `LAST_KEY`, `LAST_KIND` and `LAST_SKIP` so no old/unsafe key content can leak later
/// EN: (A1/H6). Used for unsafe events, debug-off keys and self-injected events.
/// VI: Xoá `LAST_KEY`, `LAST_KIND` và `LAST_SKIP` để không rò nội dung phím cũ/không an toàn về sau
/// VI: (A1/H6). Dùng cho sự kiện không an toàn, phím lúc debug tắt và sự kiện tự inject.
fn clear_last_key() {
    // EN: Clear the packed key first: a concurrent heartbeat can never pair new content with
    // EN: an old kind after the key is zeroed.
    // VI: Xoá phím đóng gói trước: heartbeat chạy song song không thể ghép nội dung mới với
    // VI: kind cũ sau khi phím đã về 0.
    LAST_KEY.store(0, Ordering::Relaxed);
    LAST_KIND.store(KIND_NONE, Ordering::Relaxed);
    LAST_SKIP.store(0, Ordering::Relaxed);
}

/// EN: Publish `LAST_KEY/LAST_KIND` only for a debug-on event proven Safe at callback time;
/// EN: any other event clears the snapshot (H6/A1).
/// VI: Chỉ công bố `LAST_KEY/LAST_KIND` cho sự kiện debug bật đã được chứng minh Safe lúc callback;
/// VI: mọi sự kiện khác xoá ảnh chụp (H6/A1).
fn publish_last_key(debug: bool, key_log_safe: bool, vk: u32, ch: u32, swallowed: bool) {
    if debug && key_log_safe {
        store_last(vk, ch);
        LAST_KIND.store(
            if swallowed { KIND_SWALLOW } else { KIND_PASS },
            Ordering::Relaxed,
        );
    } else {
        clear_last_key();
    }
}

/// EN: Handle an event injected by uvi itself: count the skip and refresh `LAST_SKIP` only after a
/// EN: previously stored safe user event. It never writes `LAST_KEY/LAST_KIND`, so a self-injected
/// EN: key cannot overwrite the last user key with generated content. With debug off it clears
/// EN: the snapshot instead (A1/H6).
/// VI: Xử lý sự kiện do chính uvi inject: đếm skip và chỉ cập nhật `LAST_SKIP` sau một sự kiện
/// VI: người dùng an toàn đã được lưu trước đó. Không bao giờ ghi `LAST_KEY/LAST_KIND` nên phím tự
/// VI: inject không thể ghi đè phím người dùng cuối bằng nội dung do mình sinh. Khi debug tắt thì
/// VI: xoá ảnh chụp (A1/H6).
fn note_injected_skip(debug: bool, vk: u32, flags: u32) {
    SKIPPED.fetch_add(1, Ordering::Relaxed);
    if !debug {
        clear_last_key();
        return;
    }
    if LAST_KIND.load(Ordering::Relaxed) == KIND_NONE {
        // EN: No stored safe user key: drop any injected-output vk so a password output cannot
        // EN: reappear in a later safe heartbeat.
        // VI: Chưa có phím người dùng an toàn nào được lưu: bỏ vk output đã inject để output mật
        // VI: khẩu không thể xuất hiện lại ở nhịp tim an toàn sau này.
        LAST_SKIP.store(0, Ordering::Relaxed);
    } else {
        LAST_SKIP.store((u64::from(vk) << 32) | u64::from(flags), Ordering::Relaxed);
    }
}

/// Phím gần nhất: `(vk, char, kind)`.
pub fn last_key() -> (u32, u32, u8) {
    let packed = LAST_KEY.load(Ordering::Relaxed);
    (
        u32::try_from(packed >> 32).unwrap_or(0),
        u32::try_from(packed & 0xFFFF_FFFF).unwrap_or(0),
        LAST_KIND.load(Ordering::Relaxed),
    )
}

/// Cài hook. Phải gọi trên thread **có message queue** (xem P0 §9.1).
pub fn install(cb: Callback) -> Result<(), WinError> {
    let _ = CALLBACK.set(cb);

    // Message queue phải tồn tại TRƯỚC khi cài hook, nếu không hook có thể "cài được"
    // nhưng không bao giờ được gọi.
    let mut warm = wm::MSG::default();
    // SAFETY: `PeekMessageW` với `PM_NOREMOVE` chỉ khởi tạo queue.
    unsafe {
        let _ = wm::PeekMessageW(std::ptr::from_mut(&mut warm), None, 0, 0, wm::PM_NOREMOVE);
    }

    // SAFETY: `GetModuleHandleW(None)` lấy module của chính exe.
    let hinst = unsafe { libl::GetModuleHandleW(None) }
        .ok()
        .map(|h| fnd::HINSTANCE(h.0));
    // SAFETY: `kb_proc` là `extern "system"` đúng chữ ký `HOOKPROC`; `hinst` hợp lệ.
    let hook = unsafe { wm::SetWindowsHookExW(wm::WH_KEYBOARD_LL, Some(kb_proc), hinst, 0) }
        .map_err(|_| WinError::NoHook)?;
    // EN: A failed mouse hook must not leave a half-installed keyboard hook and unsafe history.
    // VI: Hook chuột lỗi không được để lại hook bàn phím cài dở và lịch sử thiếu an toàn.
    let Ok(mouse) = (unsafe { wm::SetWindowsHookExW(wm::WH_MOUSE_LL, Some(mouse_proc), hinst, 0) })
    else {
        // SAFETY: `hook` was just installed above and is not shared yet.
        unsafe {
            let _ = wm::UnhookWindowsHookEx(hook);
        }
        return Err(WinError::NoHook);
    };
    HOOK.store(hook.0 as usize, Ordering::Relaxed);
    MOUSE_HOOK.store(mouse.0 as usize, Ordering::Relaxed);
    Ok(())
}

/// Gỡ hook. Gọi được nhiều lần.
pub fn uninstall() -> Result<(), WinError> {
    let raw_mouse = MOUSE_HOOK.swap(0, Ordering::Relaxed);
    let raw_keyboard = HOOK.swap(0, Ordering::Relaxed);
    let mut result = Ok(());
    if raw_mouse != 0 {
        // SAFETY: `raw_mouse` is the HHOOK installed by this process, removed once here.
        if let Err(error) = unsafe { wm::UnhookWindowsHookEx(wm::HHOOK(raw_mouse as *mut c_void)) }
        {
            result = Err(WinError::from(error));
        }
    }
    if raw_keyboard != 0 {
        // SAFETY: `raw_keyboard` is the HHOOK installed by this process, removed once here.
        if let Err(error) =
            unsafe { wm::UnhookWindowsHookEx(wm::HHOOK(raw_keyboard as *mut c_void)) }
        {
            result = Err(WinError::from(error));
        }
    }
    result
}

/// EN: Hook thread loop: install the hook, then pump messages. Never injects probe keys.
/// VI: Vòng lặp thread hook: cài hook rồi pump message. Không bao giờ tự inject phím thử.
///
/// EN: `on_mode` gets V/E changes; `on_output` and `on_chord_reset` run outside the callback.
/// EN: `SendInput` never runs in the callback; this thread writes no log file and only signals
/// EN: the main/tray thread for heartbeat, send-outcome and key-log output (B7, R12).
/// VI: `on_mode` nhận đổi V/E; `on_output` và `on_chord_reset` chạy ngoài callback.
/// VI: `SendInput` không bao giờ chạy trong callback; thread này không ghi file log, chỉ gửi tín
/// VI: hiệu cho main/tray để ghi nhịp tim, kết quả gửi và key-log (B7, R12).
pub fn run(
    cb: Callback,
    mut on_mode: impl FnMut(bool),
    mut on_output: impl FnMut(),
    mut on_chord_reset: impl FnMut(),
) -> Result<(), WinError> {
    // EN: Return the error without file I/O on the hook thread; the caller reports/exits (B7).
    // VI: Trả lỗi, không I/O file trên thread hook; bên gọi báo lỗi/thoát (B7).
    install(cb)?;
    SELF_TID.store(crate::current_thread_id(), Ordering::Relaxed);
    crate::log::defer_line(format_args!("hook: installed (HHOOK nonzero)"));
    crate::tray::notify_diagnostics(crate::tray::DiagKind::Drain);

    // EN: Share the message queue with the hook; the timer drives the heartbeat.
    // VI: Message loop dùng chung queue với hook; timer báo nhịp.
    // SAFETY: EN — `SetTimer` with `hwnd` None schedules a timer on this thread.
    // SAFETY: VI — `SetTimer` với hwnd None hẹn giờ cho chính thread này.
    unsafe {
        let _ = wm::SetTimer(None, 1, 2000, None);
    }
    loop {
        let mut msg = wm::MSG::default();
        // SAFETY: EN — standard Win32 message loop.
        // SAFETY: VI — vòng lặp message chuẩn của Win32.
        let r = unsafe { wm::GetMessageW(std::ptr::from_mut(&mut msg), None, 0, 0) };
        if r.0 <= 0 {
            break;
        }
        if msg.message == WM_MODE {
            // EN: Flush queued outputs before switching V/E so no old Replace lands after an E key.
            // VI: Gửi xong output đang chờ trước khi đổi V/E để Replace cũ không rơi sau phím E.
            on_output();
            on_mode(msg.wParam.0 != 0);
            continue;
        }
        if msg.message == WM_OUTPUT {
            on_output();
            continue;
        }
        if msg.message == WM_CHORD_RESET {
            on_chord_reset();
            continue;
        }
        if msg.message == wm::WM_TIMER {
            // EN: Signal the main/tray thread; heartbeat logging/observe_foreground runs there (B7).
            // VI: Gửi tín hiệu cho thread main/tray; log nhịp tim/observe_foreground chạy ở đó (B7).
            crate::tray::notify_diagnostics(crate::tray::DiagKind::Heartbeat);
            continue;
        }
        // SAFETY: EN — `msg` was filled by `GetMessageW`.
        // SAFETY: VI — `msg` đã được `GetMessageW` điền.
        unsafe {
            let _ = wm::TranslateMessage(std::ptr::from_ref(&msg));
            wm::DispatchMessageW(std::ptr::from_ref(&msg));
        }
    }
    Ok(())
}

/// EN: Write heartbeat metrics on the main/tray thread, outside the hook callback (B7).
/// VI: Ghi số đo nhịp tim trên thread main/tray, ngoài callback hook (B7).
pub fn log_heartbeat() {
    // EN: Heartbeat output is debug-only; skip foreground inspection when logging is off (B7).
    // VI: Nhịp tim chỉ để chẩn đoán; bỏ qua kiểm tra foreground khi tắt log (B7).
    if !crate::log::is_debug() {
        // EN: Never keep a key snapshot that was captured while debug logging was on.
        // VI: Không giữ ảnh chụp phím đã bắt khi debug log còn bật.
        clear_last_key();
        return;
    }
    let stats = stats();

    let (sent, blocked) = crate::output::stats();
    let log_drops = KEY_LOG_DROPS.load(Ordering::Relaxed);
    let outbox_fallbacks = outbox_full_fallbacks();
    let defer_fallbacks = DEFER_FALLBACKS.load(Ordering::Relaxed);

    // EN: H6 (R13/A1): never log key details unless the current focus is proven Safe; Password
    // EN: and Unknown both take the masked branch. Checked on the message thread (R12).
    // VI: H6 (R13/A1): không bao giờ ghi chi tiết phím trừ khi focus hiện tại được chứng minh Safe;
    // VI: cả Password lẫn Unknown đều đi nhánh che. Kiểm tra ở message thread (R12).
    let (fg, focus_changed) = crate::focus::observe_foreground();
    if !fg.key_log_safe {
        crate::log_debug!(
            "heartbeat: calls={} swallow={} skipped={} outputs={} log_drops={log_drops} \
             outbox_fallbacks={outbox_fallbacks} defer_fallbacks={defer_fallbacks} · \
             send ok={sent} blocked={blocked} · callback us={} max={} · win={:?} · \
             focus_safe=false key_details=hidden",
            stats.calls,
            stats.swallowed,
            stats.skipped,
            OUTPUTS.load(Ordering::Relaxed),
            stats.last_us,
            stats.max_us,
            fg.title
        );
        return;
    }
    if focus_changed {
        crate::log_debug!("app: {}", fg.fields());
    }

    let (vk, ch, kind) = last_key();
    let skip = LAST_SKIP.load(Ordering::Relaxed);
    let (skip_vk, skip_flags) = ((skip >> 32) as u32, (skip & 0xFFFF_FFFF) as u32);
    let ch = char::from_u32(ch).filter(|c| !c.is_control());
    crate::log_debug!(
        "heartbeat: calls={} swallow={} skipped={} outputs={} log_drops={log_drops} \
         outbox_fallbacks={outbox_fallbacks} defer_fallbacks={defer_fallbacks} · \
         last vk={vk} ch={ch:?} kind={kind} · skip vk={skip_vk} flags=0x{skip_flags:08X} · \
         send ok={sent} blocked={blocked} · callback us={} max={} · win={:?} · \
         fg_high={:?} self_high={:?} · app={:?} pid={} class={:?} focus_class={:?}",
        stats.calls,
        stats.swallowed,
        stats.skipped,
        OUTPUTS.load(Ordering::Relaxed),
        stats.last_us,
        stats.max_us,
        fg.title,
        fg.fg_high_integrity,
        fg.self_high_integrity,
        fg.exe,
        fg.pid,
        fg.class,
        fg.focus_class
    );
}

/// Gửi yêu cầu đổi V/E sang thread hook.
pub fn post_mode(thread: u32, vn: bool) -> Result<(), WinError> {
    if thread == 0 {
        return Err(WinError::NoPost);
    }
    // SAFETY: chỉ đưa message vào queue của thread đích.
    unsafe {
        wm::PostThreadMessageW(
            thread,
            WM_MODE,
            fnd::WPARAM(usize::from(vn)),
            fnd::LPARAM(0),
        )
    }
    .map_err(|_| WinError::NoPost)
}

/// EN: Asks the hook thread to forget held-key state after a session change (lock/unlock,
/// EN: disconnect/reconnect). Key-ups on the other desktop never reach our hook callback.
/// VI: Yêu cầu thread hook quên trạng thái phím đang giữ sau khi phiên đổi (khoá/mở khoá,
/// VI: ngắt/kết nối lại). Sự kiện nhả phím ở desktop kia không bao giờ đến callback hook của ta.
pub fn post_chord_reset() -> Result<(), WinError> {
    let tid = SELF_TID.load(Ordering::Relaxed);
    if tid == 0 {
        return Err(WinError::NoPost);
    }
    // SAFETY: EN — posts a private message to the hook thread whose message queue is alive.
    // SAFETY: VI — chỉ đưa message riêng vào queue còn sống của thread hook.
    unsafe { wm::PostThreadMessageW(tid, WM_CHORD_RESET, fnd::WPARAM(0), fnd::LPARAM(0)) }
        .map_err(|_| WinError::NoPost)
}

unsafe extern "system" fn kb_proc(code: i32, wp: fnd::WPARAM, lp: fnd::LPARAM) -> fnd::LRESULT {
    // EN: Marks "inside the hook callback" for the panic hook; drops (clears) on every return/unwind.
    // VI: Đánh dấu "đang trong callback hook" cho panic hook; Drop xoá cờ ở mọi lối ra/unwind.
    let _callback_scope = CallbackScope::enter();
    if code < 0 {
        // SAFETY: EN — forward to the next hook as required by the `WH_KEYBOARD_LL` contract.
        // SAFETY: VI — chuyển tiếp cho hook kế tiếp theo hợp đồng của `WH_KEYBOARD_LL`.
        return unsafe { wm::CallNextHookEx(None, code, wp, lp) };
    }

    // SAFETY: EN — for `code >= 0`, `lp` points to a system-allocated `KBDLLHOOKSTRUCT`.
    // SAFETY: VI — với `code >= 0`, `lp` trỏ tới `KBDLLHOOKSTRUCT` do hệ thống cấp.
    let kb = unsafe { &*(lp.0 as *const wm::KBDLLHOOKSTRUCT) };
    let (vk, scan, flags) = (kb.vkCode, kb.scanCode, kb.flags.0);
    let extra = kb.dwExtraInfo;

    // EN: Do NOT log here: console/file I/O can block past 300 ms -> Windows drops the hook (R12).
    // VI: KHÔNG in gì ở đây: ghi console/file có thể chặn quá 300 ms -> Windows bỏ hook (R12).
    let started = Instant::now();
    let swallow = if let Ok(swallowed) = std::panic::catch_unwind(|| {
        note_foreground_change();
        let Some(translated) = crate::input::translate(vk, scan, flags, extra) else {
            // EN: uvi's own injected event: never publish its generated key as LAST_KEY and never
            // EN: run the focus check for it. Debug-off events clear the snapshot (A1/H6).
            // VI: Sự kiện do chính uvi inject: không bao giờ công bố phím sinh ra vào LAST_KEY và
            // VI: không kiểm tra focus cho nó. Sự kiện lúc debug tắt xoá ảnh chụp (A1/H6).
            note_injected_skip(crate::log::is_debug(), vk, flags);
            return false;
        };
        let ev = translated.event;
        let debug = crate::log::is_debug();
        // EN: A1: only read Win32 focus while debug logging is on, once per event, and pass the
        // EN: proof of safety to the app. Debug off short-circuits the Win32 check.
        // VI: A1: chỉ đọc focus Win32 khi debug log bật, một lần cho mỗi sự kiện, và truyền bằng
        // VI: chứng an toàn sang app. Debug tắt thì bỏ qua hẳn phép kiểm tra Win32.
        let key_log_safe = debug && crate::focus::foreground_privacy().is_safe();
        let key_info = KeyEventInfo {
            vk,
            scan,
            flags,
            time: kb.time,
            extra,
            mods: translated.mods,
            layout: translated.layout,
            key_log_safe,
        };
        CALLS.fetch_add(1, Ordering::Relaxed);
        let ch = match ev.key {
            Key::Char(c) => c as u32,
            _ => 0,
        };
        let swallowed = CALLBACK.get().is_some_and(|cb| match cb(ev, key_info) {
            KeyAction::Pass => false,
            KeyAction::Swallow => true,
            // EN: Swallow only if the raw key entered the outbox; else pass it through (B8).
            // VI: Chỉ nuốt nếu phím gốc vào được outbox; không thì cho đi xuyên (B8).
            KeyAction::Defer => defer_raw_key(vk, scan, flags),
        });
        // EN: H6/A1: only a debug-on event proven Safe may publish key content; Password,
        // EN: Unknown and debug-off events clear LAST_KEY/LAST_KIND (no vk/ch kept).
        // VI: H6/A1: chỉ sự kiện debug bật đã chứng minh Safe mới được công bố nội dung phím;
        // VI: sự kiện Password, Unknown và lúc debug tắt xoá LAST_KEY/LAST_KIND (không giữ vk/ch).
        publish_last_key(debug, key_log_safe, vk, ch, swallowed);
        if swallowed {
            SWALLOWED.fetch_add(1, Ordering::Relaxed);
        }
        swallowed
    }) {
        swallowed
    } else {
        // EN: Panic is contained; ask main/tray to write the crash log outside the callback (B6).
        // VI: Panic đã bị chặn; nhờ main/tray ghi crash log ngoài callback (B6).
        crate::crash::note_callback_panic_caught();
        clear_last_key();
        false
    };
    let us = u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX);
    LAST_US.store(us, Ordering::Relaxed);
    MAX_US.fetch_max(us, Ordering::Relaxed);

    if swallow {
        fnd::LRESULT(1)
    } else {
        // SAFETY: EN — same as above: valid hook chain and event pointers.
        // SAFETY: VI — như trên: chuỗi hook và con trỏ sự kiện hợp lệ.
        unsafe { wm::CallNextHookEx(None, code, wp, lp) }
    }
}

/// Số liệu để biết hook có thật sự được gọi không, và nó chậm bao nhiêu.
///
/// `calls` = số phím thật đi qua policy · `swallowed` = số phím bị nuốt ·
/// `skipped` = số sự kiện bị bỏ vì do chính uvi inject · `max_us` = callback chậm nhất.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub calls: usize,
    pub swallowed: usize,
    pub skipped: usize,
    pub last_us: u32,
    pub max_us: u32,
}

/// Xin thread hook xu ly hang doi hieu ung (khong lam gi neu chua san sang).
pub fn request_output_flush() {
    let tid = SELF_TID.load(Ordering::Relaxed);
    if tid == 0 {
        return;
    }
    // SAFETY: chi dua mot message rong vao queue cua chinh thread nay.
    unsafe {
        let _ = wm::PostThreadMessageW(tid, WM_OUTPUT, fnd::WPARAM(0), fnd::LPARAM(0));
    }
}

pub fn stats() -> Stats {
    Stats {
        calls: CALLS.load(Ordering::Relaxed),
        swallowed: SWALLOWED.load(Ordering::Relaxed),
        skipped: SKIPPED.load(Ordering::Relaxed),
        last_us: LAST_US.load(Ordering::Relaxed),
        max_us: MAX_US.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::large_stack_arrays)]

    use super::*;
    use std::sync::Mutex;

    /// EN: Serializes tests that touch the process-wide `LAST_KEY/LAST_KIND/LAST_SKIP` atomics.
    /// VI: Tuần tự hoá các test chạm atomic `LAST_KEY/LAST_KIND/LAST_SKIP` dùng chung cả process.
    static LAST_KEY_TEST_LOCK: Mutex<()> = Mutex::new(());

    /// EN: Effects and deferred raw keys must share one FIFO so their order is preserved.
    /// VI: Effect và phím gốc đã hoãn phải chung một FIFO để giữ đúng thứ tự.
    #[test]
    fn l1_outbox_keeps_effect_and_raw_fifo_order() {
        let mut buf = [EMPTY_OUT; OUTBOX_CAP];
        let _ = take_outbox(&mut buf);
        assert!(enqueue_effect(7, &Effect::Eat));
        assert!(enqueue_raw(0x20, 0x39, 0));
        assert!(enqueue_effect(8, &Effect::Pass));
        assert_eq!(take_outbox(&mut buf), 3);
        assert!(matches!(
            buf[0],
            OutAction::Effect {
                seq: 7,
                effect: Effect::Eat
            }
        ));
        assert!(matches!(
            buf[1],
            OutAction::RawKey {
                vk: 0x20,
                scan: 0x39,
                ..
            }
        ));
        assert!(matches!(
            buf[2],
            OutAction::Effect {
                seq: 8,
                effect: Effect::Pass
            }
        ));
        assert_eq!(take_outbox(&mut buf), 0);
    }

    /// EN: The heartbeat only logs; it must not inject synthetic keys such as Shift.
    /// VI: Nhịp tim chỉ ghi log; không được tự inject phím như Shift.
    #[test]
    fn l1_heartbeat_does_not_inject_keys() {
        let _guard = LAST_KEY_TEST_LOCK.lock().expect("khoa test");
        let before = crate::output::stats();
        log_heartbeat();
        assert_eq!(crate::output::stats(), before);
    }

    /// EN: A1/H6 — debug-off events never store key content, and an unsafe (Password/Unknown)
    /// EN: event clears `LAST_KEY/LAST_KIND`; only a debug-on Safe event publishes them.
    /// VI: A1/H6 — sự kiện lúc debug tắt không bao giờ lưu nội dung phím, và sự kiện không an toàn
    /// VI: (Password/Unknown) xoá `LAST_KEY/LAST_KIND`; chỉ sự kiện Safe lúc debug bật mới công bố.
    #[test]
    fn a1_h6_last_key_is_cleared_when_debug_off_or_event_unsafe() {
        let _guard = LAST_KEY_TEST_LOCK.lock().expect("khoa test");
        clear_last_key();
        publish_last_key(true, true, 0x41, u32::from('a'), false);
        assert_eq!(last_key(), (0x41, u32::from('a'), KIND_PASS));
        publish_last_key(true, false, 0x50, u32::from('p'), true);
        assert_eq!(last_key(), (0, 0, KIND_NONE));
        publish_last_key(true, true, 0x42, u32::from('b'), false);
        publish_last_key(false, true, 0x43, u32::from('c'), false);
        assert_eq!(last_key(), (0, 0, KIND_NONE));
        publish_last_key(true, true, 0x44, u32::from('d'), true);
        assert_eq!(last_key(), (0x44, u32::from('d'), KIND_SWALLOW));
        clear_last_key();
    }

    /// EN: A1/H6 — password -> normal transition: the password key is dropped, the new safe key is
    /// EN: the only visible content, and no stale password vk/char remains.
    /// VI: A1/H6 — chuyển mật khẩu -> thường: phím mật khẩu bị bỏ, phím an toàn mới là nội dung
    /// VI: duy nhất được thấy, không còn vk/ch của phím mật khẩu cũ.
    #[test]
    fn a1_h6_password_then_normal_has_no_stale_key_leak() {
        let _guard = LAST_KEY_TEST_LOCK.lock().expect("khoa test");
        clear_last_key();
        // EN: A key typed while debug was off is never kept for later logging.
        // VI: Phím gõ lúc debug tắt không bao giờ được giữ để ghi log sau.
        publish_last_key(false, false, 0x31, u32::from('1'), false);
        assert_eq!(last_key(), (0, 0, KIND_NONE));
        publish_last_key(true, false, 0x32, u32::from('2'), false);
        assert_eq!(last_key(), (0, 0, KIND_NONE));
        publish_last_key(true, true, 0x4E, u32::from('n'), false);
        assert_eq!(
            last_key(),
            (0x4E, u32::from('n'), KIND_PASS),
            "phim an toan moi phai hien thi"
        );
        clear_last_key();
    }

    /// EN: A1/H6 — uvi's own injected events never replace `LAST_KEY/LAST_KIND`; their vk is dropped
    /// EN: after an unsafe event, and debug-off skips clear any previously recorded key.
    /// VI: A1/H6 — sự kiện do chính uvi inject không bao giờ thay `LAST_KEY/LAST_KIND`; vk của chúng
    /// VI: bị bỏ sau sự kiện không an toàn, và skip lúc debug tắt xoá phím đã lưu trước đó.
    #[test]
    fn a1_h6_injected_events_do_not_replace_last_key() {
        let _guard = LAST_KEY_TEST_LOCK.lock().expect("khoa test");
        clear_last_key();
        publish_last_key(true, true, 0x41, u32::from('a'), false);
        note_injected_skip(true, 0x08, 0x10);
        assert_eq!(last_key(), (0x41, u32::from('a'), KIND_PASS));
        publish_last_key(true, false, 0x50, u32::from('p'), false);
        note_injected_skip(true, 0x50, 0x10);
        assert_eq!(last_key(), (0, 0, KIND_NONE));
        assert_eq!(LAST_SKIP.load(Ordering::Relaxed), 0);
        publish_last_key(true, true, 0x42, u32::from('b'), false);
        note_injected_skip(false, 0x42, 0x10);
        assert_eq!(last_key(), (0, 0, KIND_NONE));
        clear_last_key();
    }

    /// EN: B6 — the thread-local callback flag is set inside the guard and cleared after a panic.
    /// VI: B6 — cờ callback thread-local bật trong guard và được xoá sau panic.
    #[test]
    fn b6_callback_scope_clears_after_panic() {
        assert!(!in_callback());
        let caught = std::panic::catch_unwind(|| {
            let _scope = CallbackScope::enter();
            assert!(in_callback());
            panic!("b6 expected panic inside CallbackScope");
        });
        assert!(caught.is_err());
        assert!(!in_callback());
        let scope = CallbackScope::enter();
        assert!(in_callback());
        let nested = CallbackScope::enter();
        drop(nested);
        assert!(in_callback());
        drop(scope);
        assert!(!in_callback());
    }

    /// EN: B8 — when the outbox is full a `Defer` must not swallow: the raw key is not queued and
    /// EN: the fallback returns false so `kb_proc` calls `CallNextHookEx`. FIFO is preserved.
    /// VI: B8 — outbox đầy thì `Defer` không được nuốt: phím gốc không xếp được và fallback trả
    /// VI: false để `kb_proc` gọi `CallNextHookEx`. Thứ tự FIFO được giữ.
    #[test]
    fn b8_full_outbox_rejects_raw_defer_and_falls_back_to_pass() {
        let mut buf = [EMPTY_OUT; OUTBOX_CAP];
        let _ = take_outbox(&mut buf);
        assert!(outbox_has_room());
        for seq in 0..OUTBOX_CAP as u64 {
            assert!(enqueue_effect(seq, &Effect::Eat));
        }
        assert!(!outbox_has_room());
        assert!(!enqueue_effect(999, &Effect::Pass));

        let before = DEFER_FALLBACKS.load(Ordering::Relaxed);
        assert!(!enqueue_raw(0x20, 0x39, 0));
        assert_eq!(DEFER_FALLBACKS.load(Ordering::Relaxed), before + 1);
        assert!(!defer_raw_key(0x20, 0x39, 0));
        assert_eq!(DEFER_FALLBACKS.load(Ordering::Relaxed), before + 2);

        assert_eq!(take_outbox(&mut buf), OUTBOX_CAP);
        assert!(matches!(
            buf[0],
            OutAction::Effect {
                seq: 0,
                effect: Effect::Eat
            }
        ));
        assert!(matches!(
            buf[OUTBOX_CAP - 1],
            OutAction::Effect {
                seq: 127,
                effect: Effect::Eat
            }
        ));
        assert!(!matches!(buf[0], OutAction::RawKey { .. }));
        assert!(outbox_has_room());
        assert!(defer_raw_key(0x20, 0x39, 0));
        assert!(enqueue_effect(500, &Effect::Pass));
        assert_eq!(take_outbox(&mut buf), 2);
        assert!(matches!(
            buf[0],
            OutAction::RawKey {
                vk: 0x20,
                scan: 0x39,
                flags: 0
            }
        ));
        assert!(matches!(
            buf[1],
            OutAction::Effect {
                seq: 500,
                effect: Effect::Pass
            }
        ));
        assert!(outbox_has_room());
    }
}
