//! EN: J13 crash log — panic hook + unhandled exception filter write `%LOCALAPPDATA%\uvi\logs\crash-YYYY-MM-DD.log`.
//! VI: J13 crash log — panic hook + bộ lọc unhandled exception ghi `%LOCALAPPDATA%\uvi\logs\crash-YYYY-MM-DD.log`.
//!
//! EN: Best effort only: logging must never panic or change how Windows terminates the process.
//! VI: Chỉ là best effort: ghi log không bao giờ được panic hay đổi cách Windows kết thúc process.

use std::any::Any;
use std::fmt::Write as _;
use std::os::windows::ffi::OsStrExt;
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use windows::Win32::Foundation::{CloseHandle, HANDLE, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_MODE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_ALWAYS, WriteFile,
};
use windows::Win32::System::Diagnostics::Debug::{
    EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, EXCEPTION_RECORD, LPTOP_LEVEL_EXCEPTION_FILTER,
    SetUnhandledExceptionFilter,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::PCWSTR;

/// EN: UTF-16, NUL-terminated crash log path, precomputed so the exception filter allocates nothing.
/// VI: Đường dẫn log crash UTF-16 kết thúc NUL, tính sẵn để bộ lọc exception không cấp phát gì.
static CRASH_PATH: OnceLock<Vec<u16>> = OnceLock::new();

/// EN: Previous unhandled exception filter returned by Windows; chained after our record is written.
/// VI: Bộ lọc unhandled exception trước do Windows trả về; được chuyển tiếp sau khi ghi bản ghi.
static PREV_FILTER: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();

/// EN: Previous Rust panic hook, kept so console builds still print the default panic output.
/// VI: Panic hook cũ của Rust, giữ lại để bản có console vẫn in thông báo panic mặc định.
type PreviousHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>;
static PREV_HOOK: OnceLock<PreviousHook> = OnceLock::new();

/// EN: Guards one-time installation of the global hook and exception filter.
/// VI: Bảo đảm cài panic hook và bộ lọc exception toàn cục đúng một lần.
static INSTALL: Once = Once::new();

/// EN: Maximum bytes copied from a panic message inside the hook callback (no allocation).
/// VI: Số byte tối đa chép từ thông điệp panic trong callback hook (không cấp phát).
const CALLBACK_MESSAGE_MAX: usize = 192;

/// EN: Maximum bytes copied from the panic source location inside the hook callback.
/// VI: Số byte tối đa chép từ vị trí nguồn panic trong callback hook.
const CALLBACK_LOCATION_MAX: usize = 192;

/// EN: Fixed number of callback panic slots; excess/failed records become marker lines (B6).
/// VI: Số slot panic trong callback cố định; bản ghi dư hoặc lỗi thành dòng marker (B6).
const CALLBACK_PANIC_CAP: usize = 8;

/// EN: Minimal panic data copied in the hook callback: plain bytes plus tid, no heap strings.
/// VI: Dữ liệu panic tối giản chép trong callback hook: byte thô kèm tid, không chuỗi heap.
#[derive(Clone, Copy)]
struct CallbackPanicRecord {
    tid: u32,
    has_message: bool,
    has_location: bool,
    message_len: u16,
    location_len: u16,
    line: u32,
    column: u32,
    message: [u8; CALLBACK_MESSAGE_MAX],
    location: [u8; CALLBACK_LOCATION_MAX],
}

impl CallbackPanicRecord {
    const EMPTY: Self = Self {
        tid: 0,
        has_message: false,
        has_location: false,
        message_len: 0,
        location_len: 0,
        line: 0,
        column: 0,
        message: [0; CALLBACK_MESSAGE_MAX],
        location: [0; CALLBACK_LOCATION_MAX],
    };
}

/// EN: Fixed FIFO queue of callback panic records; the hook thread only `try_lock`s (B6).
/// VI: Hàng đợi FIFO cố định các bản ghi panic callback; thread hook chỉ `try_lock` (B6).
struct CallbackPanicQueue {
    items: [CallbackPanicRecord; CALLBACK_PANIC_CAP],
    head: usize,
    len: usize,
}

impl CallbackPanicQueue {
    const fn new() -> Self {
        Self {
            items: [CallbackPanicRecord::EMPTY; CALLBACK_PANIC_CAP],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, record: &CallbackPanicRecord) -> bool {
        if self.len == CALLBACK_PANIC_CAP {
            return false;
        }
        let idx = (self.head + self.len) % CALLBACK_PANIC_CAP;
        self.items[idx] = *record;
        self.len += 1;
        true
    }

    fn take_into(&mut self, out: &mut [CallbackPanicRecord; CALLBACK_PANIC_CAP]) -> usize {
        let n = self.len;
        for (i, slot) in out.iter_mut().enumerate().take(n) {
            *slot = self.items[(self.head + i) % CALLBACK_PANIC_CAP];
        }
        self.head = 0;
        self.len = 0;
        n
    }
}

/// EN: Panic data written from the hook callback without I/O; drained by the main/tray thread.
/// VI: Dữ liệu panic được ghi từ callback hook không I/O; thread main/tray drain sau.
static CALLBACK_PANICS: Mutex<CallbackPanicQueue> = Mutex::new(CallbackPanicQueue::new());

/// EN: Count of callback panics whose details could not be queued (lock busy or queue full).
/// VI: Số panic callback không xếp được chi tiết (khóa bận hoặc hàng đợi đầy).
static CALLBACK_PANIC_FAILURES: AtomicUsize = AtomicUsize::new(0);

/// EN: Installs the panic hook and unhandled exception filter; returns the crash log path for today.
/// VI: Cài panic hook và bộ lọc unhandled exception; trả đường dẫn log crash của hôm nay.
///
/// EN: Call once early on the main thread, before creating threads or loading config.
/// VI: Gọi một lần sớm trên main thread, trước khi tạo thread hay đọc config.
pub fn install() -> PathBuf {
    let dir = crate::log::dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = crash_path_in(&dir);

    INSTALL.call_once(|| {
        let _ = CRASH_PATH.set(to_wide_null(&path));
        let previous = std::panic::take_hook();
        let _ = PREV_HOOK.set(previous);
        std::panic::set_hook(Box::new(panic_hook));
        // SAFETY: EN — registers one process-wide filter; the callback only logs then chains the previous filter.
        // SAFETY: VI — đăng ký một bộ lọc toàn process; callback chỉ ghi log rồi chuyển tiếp bộ lọc trước.
        let previous = unsafe { SetUnhandledExceptionFilter(Some(unhandled_filter)) };
        let _ = PREV_FILTER.set(previous);
    });

    path
}

/// EN: Crash log path inside `dir` for the current local date (`crash-YYYY-MM-DD.log`).
/// VI: Đường dẫn log crash trong `dir` theo ngày địa phương hiện tại (`crash-YYYY-MM-DD.log`).
fn crash_path_in(dir: &Path) -> PathBuf {
    let now = local_now();
    dir.join(format!(
        "crash-{:04}-{:02}-{:02}.log",
        now.wYear, now.wMonth, now.wDay
    ))
}

/// EN: Converts a path to NUL-terminated UTF-16 for Win32 file APIs.
/// VI: Đổi đường dẫn thành UTF-16 kết thúc NUL cho API file của Win32.
fn to_wide_null(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// EN: Local time via Win32, avoiding an extra dependency for date formatting.
/// VI: Giờ địa phương qua Win32, khỏi kéo thêm dependency để định dạng ngày.
fn local_now() -> SYSTEMTIME {
    // SAFETY: EN — `GetLocalTime` takes no parameters and returns SYSTEMTIME by value.
    // SAFETY: VI — `GetLocalTime` không có tham số và trả SYSTEMTIME theo giá trị.
    unsafe { GetLocalTime() }
}

/// EN: Global panic hook: records panic to the crash log, then runs the previous hook.
/// VI: Panic hook toàn cục: ghi panic vào log crash rồi gọi hook trước đó.
fn panic_hook(info: &std::panic::PanicHookInfo<'_>) {
    // EN: Inside the LL hook callback: no allocation, formatting, backtrace, file I/O or previous
    // EN: hook call (R12, B6); copy minimal bytes into the fixed queue for the main/tray thread.
    // VI: Trong callback hook LL: không cấp phát, định dạng, backtrace, I/O file hay gọi hook
    // VI: trước (R12, B6); chỉ chép byte tối giản vào hàng đợi cố định cho thread main/tray.
    if crate::hook::in_callback() {
        record_callback_panic(info);
        return;
    }

    let message = panic_message(info);
    let location = info.location().map(ToString::to_string);
    let thread = std::thread::current()
        .name()
        .unwrap_or("<unnamed>")
        .to_owned();
    let tid = crate::current_thread_id();
    let backtrace = std::backtrace::Backtrace::force_capture().to_string();
    let line = format_panic_record(&message, location.as_deref(), &thread, tid, &backtrace);
    append_crash_text(&line);

    if let Some(previous) = PREV_HOOK.get() {
        previous(info);
    }
}

/// EN: Copies a panic message and location into fixed byte arrays without allocating (B6).
/// VI: Chép thông điệp và vị trí panic vào mảng byte cố định, không cấp phát (B6).
fn copy_utf8_prefix(src: &str, dest: &mut [u8]) -> u16 {
    let mut n = src.len().min(dest.len());
    while n > 0 && !src.is_char_boundary(n) {
        n -= 1;
    }
    dest[..n].copy_from_slice(&src.as_bytes()[..n]);
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// EN: Captures minimal panic data from a payload/location pair; no heap, no formatting.
/// VI: Lấy dữ liệu panic tối giản từ payload/vị trí; không heap, không định dạng.
fn capture_callback_panic(
    payload: &(dyn Any + Send),
    location: Option<&Location<'_>>,
    tid: u32,
) -> CallbackPanicRecord {
    let mut record = CallbackPanicRecord::EMPTY;
    record.tid = tid;
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    if let Some(message) = message {
        record.has_message = true;
        record.message_len = copy_utf8_prefix(message, &mut record.message);
    }
    if let Some(location) = location {
        record.has_location = true;
        record.location_len = copy_utf8_prefix(location.file(), &mut record.location);
        record.line = location.line();
        record.column = location.column();
    }
    record
}

/// EN: Stores one callback panic record with `try_lock` only; failure counts a marker (B6).
/// VI: Lưu một bản ghi panic callback chỉ bằng `try_lock`; thất bại thì đếm một marker (B6).
fn record_callback_panic(info: &std::panic::PanicHookInfo<'_>) {
    let tid = crate::current_thread_id();
    let record = capture_callback_panic(info.payload(), info.location(), tid);
    let stored = match CALLBACK_PANICS.try_lock() {
        Ok(mut queue) => queue.push(&record),
        Err(_) => false,
    };
    if !stored {
        CALLBACK_PANIC_FAILURES.fetch_add(1, Ordering::Relaxed);
    }
}

/// EN: Called after `catch_unwind` caught a panic on the hook thread; asks the main/tray thread to
/// EN: write the crash log outside the callback (B6/B7). Nonblocking; no I/O in the callback.
/// VI: Gọi sau khi `catch_unwind` bắt panic trên thread hook; nhờ thread main/tray ghi crash log
/// VI: ngoài callback (B6/B7). Không chặn; không I/O trong callback.
pub fn note_callback_panic_caught() {
    crate::tray::notify_diagnostics(crate::tray::DiagKind::Drain);
}

/// EN: Writes queued callback panics and failure markers to the crash log; main/tray thread only.
/// VI: Ghi các panic callback đã xếp hàng và marker thất bại vào crash log; chỉ thread main/tray.
pub fn drain_callback_panics() {
    let mut batch = [CallbackPanicRecord::EMPTY; CALLBACK_PANIC_CAP];
    let n = {
        let mut queue = CALLBACK_PANICS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        queue.take_into(&mut batch)
    };
    let failures = CALLBACK_PANIC_FAILURES.swap(0, Ordering::Relaxed);
    for record in &batch[..n] {
        append_crash_text(&format_callback_panic_record(record));
    }
    if failures > 0 {
        let marker = format_callback_panic_marker();
        for _ in 0..failures {
            append_crash_text(&marker);
        }
    }
}

fn decode_callback_text(bytes: &[u8], len: u16) -> Option<&str> {
    let n = usize::from(len).min(bytes.len());
    std::str::from_utf8(&bytes[..n]).ok()
}

/// EN: Formats one callback panic record (message/location/tid; no backtrace captured in R12).
/// VI: Định dạng một bản ghi panic callback (thông điệp/vị trí/tid; không lấy backtrace trong R12).
fn format_callback_panic_record(record: &CallbackPanicRecord) -> String {
    let message = if record.has_message {
        decode_callback_text(&record.message, record.message_len)
            .unwrap_or("<invalid panic message>")
    } else {
        "<non-string panic payload>"
    };
    let location = if record.has_location {
        let file = decode_callback_text(&record.location, record.location_len)
            .unwrap_or("<invalid location>");
        format!("{file}:{}:{}", record.line, record.column)
    } else {
        "<unknown>".to_owned()
    };
    format_panic_record(
        message,
        Some(location.as_str()),
        "<hook-callback>",
        record.tid,
        "<skipped: panic inside hook callback (R12)>",
    )
}

/// EN: Marker line used when callback panic details could not be stored safely (B6).
/// VI: Dòng marker dùng khi không lưu được an toàn chi tiết panic callback (B6).
fn format_callback_panic_marker() -> String {
    let now = local_now();
    format!(
        "[{:02}:{:02}:{:02}.{:03}] CRASH panic-in-callback marker details=<unavailable: hook callback panic slot busy or full; R12> version={}",
        now.wHour,
        now.wMinute,
        now.wSecond,
        now.wMilliseconds,
        env!("CARGO_PKG_VERSION")
    )
}

/// EN: Extracts the panic payload as text without assuming `&str` vs `String`.
/// VI: Lấy nội dung panic dạng text, không giả định là `&str` hay `String`.
fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "<non-string panic payload>".to_owned()
    }
}

/// EN: Formats one panic record (ends with a trailing newline because the backtrace has lines).
/// VI: Định dạng một bản ghi panic (kết thúc bằng newline vì backtrace có nhiều dòng).
fn format_panic_record(
    message: &str,
    location: Option<&str>,
    thread: &str,
    tid: u32,
    backtrace: &str,
) -> String {
    let now = local_now();
    let mut out = String::new();
    let _ = write!(
        out,
        "[{:02}:{:02}:{:02}.{:03}] CRASH panic thread={thread} tid={tid} version={} message={message:?} location={}\n{backtrace}",
        now.wHour,
        now.wMinute,
        now.wSecond,
        now.wMilliseconds,
        env!("CARGO_PKG_VERSION"),
        location.unwrap_or("<unknown>")
    );
    out
}

/// EN: Unhandled exception filter: logs code/address/parameters, then defers to the previous filter.
/// VI: Bộ lọc exception chưa được xử lý: ghi mã/địa chỉ/tham số rồi chuyển cho bộ lọc trước.
unsafe extern "system" fn unhandled_filter(pointers: *const EXCEPTION_POINTERS) -> i32 {
    write_exception(pointers);

    if let Some(previous) = PREV_FILTER.get().copied().flatten() {
        // SAFETY: EN — previous is the filter returned by SetUnhandledExceptionFilter for the same exception.
        // SAFETY: VI — previous là bộ lọc do SetUnhandledExceptionFilter trả về cho cùng exception.
        return unsafe { previous(pointers) };
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// EN: Writes the exception record to the crash log; no allocation, best effort only.
/// VI: Ghi bản ghi exception vào log crash; không cấp phát, chỉ best effort.
fn write_exception(pointers: *const EXCEPTION_POINTERS) {
    if pointers.is_null() {
        append_crash_text("[crash] CRASH unhandled-exception record=<null>");
        return;
    }
    // SAFETY: EN — non-null exception pointers stay valid for the duration of the filter callback.
    // SAFETY: VI — con trỏ exception khác null còn hợp lệ trong suốt callback bộ lọc.
    let pointers = unsafe { &*pointers };
    if pointers.ExceptionRecord.is_null() {
        append_crash_text("[crash] CRASH unhandled-exception record=<null>");
        return;
    }
    // SAFETY: EN — ExceptionRecord is non-null and points to a valid EXCEPTION_RECORD during dispatch.
    // SAFETY: VI — ExceptionRecord khác null và trỏ tới EXCEPTION_RECORD hợp lệ trong lúc dispatch.
    let record = unsafe { &*pointers.ExceptionRecord };
    let line = format_exception_record(record);
    append_crash_text(line.as_str());
}

/// EN: Formats an `EXCEPTION_RECORD` into a fixed stack buffer (no heap in the exception path).
/// VI: Định dạng `EXCEPTION_RECORD` vào bộ đệm stack cố định (không heap trên đường exception).
fn format_exception_record(record: &EXCEPTION_RECORD) -> StackBuf<768> {
    let count = usize::try_from(record.NumberParameters)
        .unwrap_or(usize::MAX)
        .min(record.ExceptionInformation.len());
    format_exception_parts(
        u32::from_ne_bytes(record.ExceptionCode.0.to_ne_bytes()),
        record.ExceptionAddress.addr(),
        record.ExceptionFlags,
        &record.ExceptionInformation[..count],
    )
}

/// EN: Formats exception code, address, flags and info words without heap allocation.
/// VI: Định dạng mã exception, địa chỉ, cờ và các word thông tin không cấp phát heap.
fn format_exception_parts(code: u32, address: usize, flags: u32, info: &[usize]) -> StackBuf<768> {
    let now = local_now();
    let mut buf = StackBuf::<768>::new();
    let _ = write!(
        buf,
        "[{:02}:{:02}:{:02}.{:03}] CRASH unhandled-exception code=0x{code:08X} address=0x{address:016X} flags=0x{flags:08X} version={} params={}",
        now.wHour,
        now.wMinute,
        now.wSecond,
        now.wMilliseconds,
        env!("CARGO_PKG_VERSION"),
        info.len()
    );
    if !info.is_empty() {
        buf.push_str(" info=[");
        for (index, value) in info.iter().enumerate() {
            if index > 0 {
                buf.push_str(", ");
            }
            let _ = write!(buf, "0x{value:X}");
        }
        buf.push_str("]");
    }
    buf
}

/// EN: Appends one record to the crash log via CreateFileW/WriteFile, allocating nothing.
/// VI: Nối một bản ghi vào log crash qua CreateFileW/WriteFile, không cấp phát gì.
fn append_crash_text(text: &str) {
    let Some(path) = CRASH_PATH.get() else {
        return;
    };
    let share = FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
    // SAFETY: EN — path is a live NUL-terminated UTF-16 string; no template handle; handle is closed below.
    // SAFETY: VI — path là chuỗi UTF-16 kết thúc NUL còn sống; không có template handle; handle đóng bên dưới.
    let Ok(handle) = (unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            FILE_APPEND_DATA.0,
            share,
            None,
            OPEN_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }) else {
        return;
    };
    write_handle(handle, text.as_bytes());
    write_handle(handle, b"\n");
    // SAFETY: EN — handle was opened by CreateFileW above and is closed exactly once here.
    // SAFETY: VI — handle do CreateFileW ở trên mở và được đóng đúng một lần tại đây.
    let _ = unsafe { CloseHandle(handle) };
}

/// EN: Writes bytes to an open file handle with `WriteFile`; ignores errors (best effort).
/// VI: Ghi byte vào handle file đang mở bằng `WriteFile`; bỏ qua lỗi (best effort).
fn write_handle(handle: HANDLE, bytes: &[u8]) {
    let mut written = 0u32;
    // SAFETY: EN — handle is valid for WriteFile, bytes lives for the call, written is a local out-param.
    // SAFETY: VI — handle hợp lệ cho WriteFile, bytes sống trong lời gọi, written là tham số ra cục bộ.
    let _ = unsafe {
        WriteFile(
            handle,
            Some(bytes),
            Some(std::ptr::from_mut(&mut written)),
            None,
        )
    };
}

/// EN: Fixed stack buffer that truncates instead of allocating; only used in the exception path.
/// VI: Bộ đệm stack cố định, cắt bớt thay vì cấp phát; chỉ dùng trên đường exception.
struct StackBuf<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> StackBuf<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    fn push_str(&mut self, text: &str) {
        let _ = self.write_str(text);
    }

    fn as_str(&self) -> &str {
        match std::str::from_utf8(&self.bytes[..self.len]) {
            Ok(text) => text,
            Err(error) => std::str::from_utf8(&self.bytes[..error.valid_up_to()]).unwrap_or(""),
        }
    }
}

impl<const N: usize> std::fmt::Write for StackBuf<N> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let remaining = N.saturating_sub(self.len);
        let mut take = text.len().min(remaining);
        while take > 0 && !text.is_char_boundary(take) {
            take -= 1;
        }
        self.bytes[self.len..self.len + take].copy_from_slice(&text.as_bytes()[..take]);
        self.len += take;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;

    /// EN: Panic records carry time prefix, message, optional location, thread name/id and backtrace.
    /// VI: Bản ghi panic có tiền tố giờ, thông điệp, vị trí (nếu có), tên/id thread và backtrace.
    #[test]
    fn j13_panic_record_has_message_location_thread_and_backtrace() {
        let line = format_panic_record(
            "j13 boom\nline hai",
            Some("crates\\uvi-app\\src\\main.rs:12:3"),
            "hook",
            42,
            "   0: probe::frame",
        );
        assert!(line.starts_with('['), "{line}");
        assert!(line.contains("] CRASH panic "), "{line}");
        assert!(line.contains("thread=hook"), "{line}");
        assert!(line.contains("tid=42"), "{line}");
        assert!(line.contains(r#"message="j13 boom\nline hai""#), "{line}");
        assert!(
            line.contains("location=crates\\uvi-app\\src\\main.rs:12:3"),
            "{line}"
        );
        assert!(line.contains("0: probe::frame"), "{line}");

        let no_location = format_panic_record("no loc", None, "main", 1, "");
        assert!(no_location.contains("location=<unknown>"), "{no_location}");
    }

    /// EN: Unhandled exception records include the NTSTATUS code, fault address, flags and info words.
    /// VI: Bản ghi unhandled exception có mã NTSTATUS, địa chỉ lỗi, cờ và các word thông tin.
    #[test]
    fn j13_exception_record_has_code_address_flags_and_params() {
        let line = format_exception_parts(0xC000_0005, 0x1234, 0, &[0, 0xDEAD]);
        let line = line.as_str();
        assert!(line.starts_with('['), "{line}");
        assert!(line.contains("] CRASH unhandled-exception "), "{line}");
        assert!(line.contains("code=0xC0000005"), "{line}");
        assert!(line.contains("address=0x0000000000001234"), "{line}");
        assert!(line.contains("flags=0x00000000"), "{line}");
        assert!(line.contains("params=2"), "{line}");
        assert!(line.contains("info=[0x0, 0xDEAD]"), "{line}");

        let no_params = format_exception_parts(0x8000_0003, 0, 1, &[]);
        let no_params = no_params.as_str();
        assert!(no_params.contains("params=0"), "{no_params}");
        assert!(!no_params.contains("info="), "{no_params}");
    }

    /// EN: Raw append helper writes full UTF-8 lines to a real handle without touching the global path.
    /// VI: Hàm nối thô ghi trọn dòng UTF-8 vào handle thật mà không đụng đường dẫn toàn cục.
    #[test]
    fn j13_write_handle_appends_utf8_lines() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("j13-crash-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .expect("mo duoc file tam");
        let handle = HANDLE(file.as_raw_handle());
        write_handle(handle, "dong 1 tieng Viet\n".as_bytes());
        write_handle(handle, b"line 2\n");
        drop(file);

        let text = std::fs::read_to_string(&path).expect("doc lai duoc");
        assert_eq!(text, "dong 1 tieng Viet\nline 2\n");
        let _ = std::fs::remove_file(&path);
    }

    /// EN: Crash path uses the H4 log directory naming with a date and `.log` extension.
    /// VI: Đường dẫn crash dùng quy ước thư mục log H4, có ngày và đuôi `.log`.
    #[test]
    fn j13_crash_path_is_in_log_dir_with_date() {
        let dir = Path::new("C:\\tmp\\uvi-logs");
        let path = crash_path_in(dir);
        assert_eq!(path.parent(), Some(dir));
        let name = path.file_name().and_then(|n| n.to_str()).expect("co ten");
        assert!(name.starts_with("crash-"), "{name}");
        assert!(
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("log")),
            "{name}"
        );
        assert_eq!(name.len(), "crash-2026-12-19.log".len(), "{name}");
    }

    /// EN: B6 — callback panic capture accepts borrowed/owned text and falls back to a marker for
    /// EN: non-string payloads; formatting never includes a captured backtrace.
    /// VI: B6 — ghi panic callback nhận chuỗi mượn/sở hữu và dùng marker cho payload không phải
    /// VI: chuỗi; định dạng không kèm backtrace vì callback không được lấy.
    #[test]
    fn b6_callback_panic_capture_handles_text_and_marker() {
        let location = Location::caller();
        let borrowed = "boom\nline hai";
        let payload: &(dyn Any + Send) = &borrowed;
        let record = capture_callback_panic(payload, Some(location), 42);
        assert!(record.has_message);
        assert!(record.has_location);
        assert_eq!(record.tid, 42);
        let text = format_callback_panic_record(&record);
        assert!(
            text.contains("CRASH panic thread=<hook-callback>"),
            "{text}"
        );
        assert!(text.contains("tid=42"), "{text}");
        assert!(text.contains(r#"message="boom\nline hai""#), "{text}");
        let expected_location = format!(
            "location={}:{}:{}",
            location.file(),
            location.line(),
            location.column()
        );
        assert!(text.contains(&expected_location), "{text}");
        assert!(
            text.contains("<skipped: panic inside hook callback (R12)>"),
            "{text}"
        );
        assert!(!text.contains("   0: "), "{text}");

        let owned = String::from("owned payload");
        let payload: &(dyn Any + Send) = &owned;
        let record = capture_callback_panic(payload, None, 9);
        let text = format_callback_panic_record(&record);
        assert!(text.contains(r#"message="owned payload""#), "{text}");
        assert!(text.contains("location=<unknown>"), "{text}");
        assert!(!record.has_location);

        let number = 42u32;
        let payload: &(dyn Any + Send) = &number;
        let record = capture_callback_panic(payload, None, 10);
        let text = format_callback_panic_record(&record);
        assert!(
            text.contains(r#"message="<non-string panic payload>""#),
            "{text}"
        );
        assert!(!record.has_message);
    }

    /// EN: B6 — fixed capture buffers truncate on a UTF-8 boundary and avoid heap formatting.
    /// VI: B6 — bộ đệm chép cố định cắt đúng biên UTF-8 và không định dạng bằng heap.
    #[test]
    fn b6_callback_panic_capture_truncates_on_utf8_boundary() {
        let long = "đ".repeat(300);
        let payload: &(dyn Any + Send) = &long;
        let record = capture_callback_panic(payload, None, 1);
        assert!(usize::from(record.message_len) <= CALLBACK_MESSAGE_MAX);
        let decoded =
            decode_callback_text(&record.message, record.message_len).expect("cat dung bien");
        assert!(long.starts_with(decoded));
        assert!(decoded.chars().all(|ch| ch == 'đ'));
        assert!(usize::from(record.message_len) + 3 > CALLBACK_MESSAGE_MAX);

        let location = Location::caller();
        let record = capture_callback_panic(&long, Some(location), 2);
        assert!(usize::from(record.location_len) <= CALLBACK_LOCATION_MAX);
        assert!(
            decode_callback_text(&record.location, record.location_len).is_some(),
            "location phai la utf-8 hop le"
        );
    }

    /// EN: B6 — the callback panic queue keeps FIFO order, rejects overflow, and has a marker line.
    /// VI: B6 — hàng đợi panic callback giữ FIFO, từ chối tràn và có dòng marker dự phòng.
    #[test]
    fn b6_callback_panic_queue_is_fifo_and_overflow_is_rejected() {
        let mut queue = CallbackPanicQueue::new();
        for i in 0..CALLBACK_PANIC_CAP {
            let record = CallbackPanicRecord {
                tid: u32::try_from(i).expect("vua u32"),
                ..CallbackPanicRecord::EMPTY
            };
            assert!(queue.push(&record));
        }
        assert!(!queue.push(&CallbackPanicRecord::EMPTY));
        let mut out = [CallbackPanicRecord::EMPTY; CALLBACK_PANIC_CAP];
        assert_eq!(queue.take_into(&mut out), CALLBACK_PANIC_CAP);
        assert_eq!(out[0].tid, 0);
        assert_eq!(out[CALLBACK_PANIC_CAP - 1].tid, 7);
        assert_eq!(queue.take_into(&mut out), 0);

        let marker = format_callback_panic_marker();
        assert!(
            marker.contains("CRASH panic-in-callback marker"),
            "{marker}"
        );
        assert!(marker.contains("R12"), "{marker}");
        assert!(marker.contains(env!("CARGO_PKG_VERSION")), "{marker}");
    }
}
