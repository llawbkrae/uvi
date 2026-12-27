//! EN: Log to a **file** — `%LOCALAPPDATA%\uvi\logs\uvi-YYYY-MM-DD.log` (H4, L1).
//! VI: Ghi log ra **file** — `%LOCALAPPDATA%\uvi\logs\uvi-YYYY-MM-DD.log` (H4, L1).
//!
//! EN: File, not `println!`: `uvi.exe` is a background GUI app and console writes can block the hook.
//! VI: Ghi file chứ không `println!`: `uvi.exe` là app nền và ghi console có thể chặn hook.
//!
//! EN: The module rules: never panic, never run on the hook callback path, and gate key/debug lines by `debug_log`.
//! VI: Luật của module: không bao giờ panic, không chạy trên đường callback hook, và lọc dòng phím/debug bằng `debug_log`.

use std::fmt::Arguments;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Console::GetConsoleWindow;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// EN: Warning written once at the top of every newly created log file.
/// VI: Dòng cảnh báo ghi một lần ở đầu mỗi file log mới.
const HEADER: &str = "# WARNING: This uvi log contains keystrokes and may contain passwords. Review and redact before sharing.\n";

/// EN: Per-file cap; reaching it rotates the active file to `<name>.1` (one backup kept per day).
/// VI: Trần mỗi file; đạt ngưỡng thì xoay file đang ghi thành `<tên>.1` (giữ một bản sao lưu mỗi ngày).
pub const MAX_LOG_BYTES: u64 = 8 * 1024 * 1024;

/// Đích ghi. `None` = chưa gọi `init` (hoặc mở file thất bại) → mọi lời gọi log là no-op.
static SINK: Mutex<Option<Sink>> = Mutex::new(None);

/// `debug_log` bật/tắt. Tách khỏi `SINK` để `debug!` không phải mở file khi đang tắt.
static DEBUG: AtomicBool = AtomicBool::new(false);

/// EN: Maximum bytes of one deferred diagnostic line (formatted on the caller, written later).
/// VI: Số byte tối đa của một dòng chẩn đoán hoãn (định dạng ở bên gọi, ghi sau).
const DEFERRED_LINE_MAX: usize = 384;

/// EN: Capacity of the lock-free-writer deferred ring drained by the main/tray thread (B7).
/// VI: Sức chứa ring hoãn do thread main/tray drain (B7); bên ghi không chờ khóa.
const DEFERRED_CAP: usize = 32;

/// EN: One fixed-size formatted line waiting to be written after a hook-thread signal.
/// VI: Một dòng đã định dạng, kích thước cố định, chờ được ghi sau tín hiệu từ thread hook.
#[derive(Clone, Copy)]
struct DeferredLine {
    len: u16,
    bytes: [u8; DEFERRED_LINE_MAX],
}

impl DeferredLine {
    const EMPTY: Self = Self {
        len: 0,
        bytes: [0; DEFERRED_LINE_MAX],
    };

    fn as_str(&self) -> &str {
        let n = usize::from(self.len).min(DEFERRED_LINE_MAX);
        std::str::from_utf8(&self.bytes[..n]).unwrap_or("")
    }
}

/// EN: Stack-only `fmt::Write` that truncates on a UTF-8 boundary; no heap on the hook thread.
/// VI: Ghi `fmt::Write` chỉ trên stack, cắt đúng biên UTF-8; không cấp phát heap trên thread hook.
struct DeferredWriter {
    line: DeferredLine,
}

impl DeferredWriter {
    const fn new() -> Self {
        Self {
            line: DeferredLine::EMPTY,
        }
    }

    fn into_line(self) -> DeferredLine {
        self.line
    }
}

impl std::fmt::Write for DeferredWriter {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let used = usize::from(self.line.len).min(DEFERRED_LINE_MAX);
        let remaining = DEFERRED_LINE_MAX.saturating_sub(used);
        let mut take = text.len().min(remaining);
        while take > 0 && !text.is_char_boundary(take) {
            take -= 1;
        }
        self.line.bytes[used..used + take].copy_from_slice(&text.as_bytes()[..take]);
        self.line.len = u16::try_from(used + take).unwrap_or(u16::MAX);
        Ok(())
    }

    fn write_char(&mut self, c: char) -> std::fmt::Result {
        let mut buf = [0u8; 4];
        self.write_str(c.encode_utf8(&mut buf))
    }
}

/// EN: Fixed FIFO ring of deferred lines; overwriting the oldest returns true (one drop).
/// VI: Ring FIFO cố định của dòng hoãn; ghi đè dòng cũ nhất trả true (một lần bỏ).
struct DeferredRing {
    items: [DeferredLine; DEFERRED_CAP],
    head: usize,
    len: usize,
}

impl DeferredRing {
    const fn new() -> Self {
        Self {
            items: [DeferredLine::EMPTY; DEFERRED_CAP],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, line: &DeferredLine) -> bool {
        if self.len == DEFERRED_CAP {
            self.items[self.head] = *line;
            self.head = (self.head + 1) % DEFERRED_CAP;
            return true;
        }
        let idx = (self.head + self.len) % DEFERRED_CAP;
        self.items[idx] = *line;
        self.len += 1;
        false
    }

    fn take_into(&mut self, out: &mut [DeferredLine; DEFERRED_CAP]) -> usize {
        let n = self.len;
        for (i, slot) in out.iter_mut().enumerate().take(n) {
            *slot = self.items[(self.head + i) % DEFERRED_CAP];
        }
        self.head = 0;
        self.len = 0;
        n
    }
}

/// EN: Lines deferred from the hook thread (B7); the hook thread only `try_lock`s and posts.
/// VI: Các dòng hoãn từ thread hook (B7); thread hook chỉ `try_lock` rồi gửi tín hiệu.
static DEFERRED: Mutex<DeferredRing> = Mutex::new(DeferredRing::new());

/// EN: Count of deferred lines dropped because the ring was full or its lock was busy.
/// VI: Số dòng hoãn bị bỏ vì ring đầy hoặc khóa đang bận.
static DEFERRED_DROPS: AtomicUsize = AtomicUsize::new(0);

struct Sink {
    file: File,
    path: PathBuf,
    bytes: u64,
    max_bytes: u64,
    /// Có console thì in thêm ra đó — tiện cho bản debug, không ảnh hưởng bản chạy nền.
    echo_console: bool,
}

/// Thư mục log: `%LOCALAPPDATA%\uvi\logs` (H4).
///
/// Không có `LOCALAPPDATA` (chạy dưới service lạ) thì trả thư mục rỗng — `init` sẽ thất bại
/// và log thành no-op, đúng luật "log hỏng không được làm chết app".
pub fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map_or_default(PathBuf::from)
        .join("uvi")
        .join("logs")
}

/// Mở file log cho phiên này. Trả đường dẫn đã mở để ghi vào log dòng đầu.
///
/// Gọi **một lần** trên thread chính, trước khi cài hook.
pub fn init(debug: bool) -> io::Result<PathBuf> {
    init_in(&dir(), debug)
}

/// Như [`init`] nhưng chỉ định thư mục — dùng cho test.
pub fn init_in(dir: &Path, debug: bool) -> io::Result<PathBuf> {
    init_in_limited(dir, debug, MAX_LOG_BYTES)
}

fn init_in_limited(dir: &Path, debug: bool, max_bytes: u64) -> io::Result<PathBuf> {
    DEBUG.store(debug, Ordering::Relaxed);
    std::fs::create_dir_all(dir)
        .map_err(|e| io::Error::other(format!("mkdir {}: {e}", dir.display())))?;

    let now = local_now();
    let path = dir.join(format!(
        "uvi-{:04}-{:02}-{:02}.log",
        now.wYear, now.wMonth, now.wDay
    ));
    let mut file = open_append(&path, max_bytes)?;
    let mut bytes = file.metadata().map_or(0, |m| m.len());
    if bytes == 0 {
        file.write_all(HEADER.as_bytes())
            .map_err(|e| io::Error::other(format!("write header {}: {e}", path.display())))?;
        bytes = HEADER.len() as u64;
    }

    // SAFETY: `GetConsoleWindow` không có tham số, chỉ trả HWND của console gắn với process.
    let echo_console = !unsafe { GetConsoleWindow() }.0.is_null();

    if let Ok(mut slot) = SINK.lock() {
        *slot = Some(Sink {
            file,
            path: path.clone(),
            bytes,
            max_bytes,
            echo_console,
        });
    }
    Ok(path)
}

/// EN: Deletes uvi-owned log files and closes the active writer; logging stays off until the next `init`.
/// VI: Xoá các file log do uvi sở hữu và đóng writer đang mở; logger tắt tới lần `init` kế tiếp.
pub fn clear() -> io::Result<usize> {
    let dir = dir();
    {
        let mut slot = SINK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        slot.take();
    }
    clear_in(&dir)
}

/// EN: Deletes only files named like uvi logs in `dir`; other files and subdirectories stay.
/// VI: Chỉ xoá file có tên dạng log của uvi trong `dir`; file khác và thư mục con được giữ lại.
fn clear_in(dir: &Path) -> io::Result<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(io::Error::other(format!("read {}: {error}", dir.display()))),
    };
    let mut deleted = 0usize;
    let mut first_error: Option<String> = None;
    for entry in entries {
        let Ok(entry) = entry else {
            if first_error.is_none() {
                first_error = Some("directory entry could not be read".to_owned());
            }
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_own_log_name(name) {
            continue;
        }
        match std::fs::remove_file(entry.path()) {
            Ok(()) => deleted += 1,
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(format!("{name}: {error}"));
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(io::Error::other(format!(
            "deleted {deleted} file(s); failed: {error}"
        )));
    }
    Ok(deleted)
}

/// EN: Matches only uvi-produced names: `uvi-YYYY-MM-DD.log[.1]`, `crash-YYYY-MM-DD.log[.1]`, `replay.log`.
/// VI: Chỉ khớp tên do uvi tạo: `uvi-YYYY-MM-DD.log[.1]`, `crash-YYYY-MM-DD.log[.1]`, `replay.log`.
fn is_own_log_name(name: &str) -> bool {
    if name == "replay.log" {
        return true;
    }
    let Some(rest) = name
        .strip_prefix("uvi-")
        .or_else(|| name.strip_prefix("crash-"))
    else {
        return false;
    };
    let Some((date, extension)) = rest.split_once(".log") else {
        return false;
    };
    if !(extension.is_empty() || extension == ".1") || date.len() != 10 {
        return false;
    }
    date.as_bytes().iter().enumerate().all(|(index, byte)| {
        if index == 4 || index == 7 {
            *byte == b'-'
        } else {
            byte.is_ascii_digit()
        }
    })
}

/// EN: Opens `path` in append mode, rotating an over-limit file to `<name>.1` first.
/// VI: Mở `path` ở chế độ nối thêm, xoay file quá ngưỡng thành `<tên>.1` trước.
fn open_append(path: &Path, max_bytes: u64) -> io::Result<File> {
    let over_limit = std::fs::metadata(path).is_ok_and(|m| m.len() >= max_bytes);
    if over_limit {
        let backup = path.with_extension("log.1");
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::rename(path, &backup);
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| io::Error::other(format!("open {}: {e}", path.display())))
}

/// EN: Rotates the active log after the size cap; best effort, never panics.
/// VI: Xoay log đang ghi sau khi chạm trần kích thước; chỉ best effort, không bao giờ panic.
fn rotate(sink: &mut Sink) {
    let _ = sink.file.flush();
    let backup = sink.path.with_extension("log.1");
    let _ = std::fs::remove_file(&backup);
    if std::fs::rename(&sink.path, &backup).is_err() {
        sink.bytes = sink.max_bytes;
        return;
    }
    match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&sink.path)
    {
        Ok(mut file) => {
            let _ = file.write_all(HEADER.as_bytes());
            sink.file = file;
            sink.bytes = HEADER.len() as u64;
        }
        Err(_) => sink.bytes = sink.max_bytes,
    }
}

/// `debug_log` có đang bật không.
pub fn is_debug() -> bool {
    DEBUG.load(Ordering::Relaxed)
}

/// Bật/tắt dòng debug sau khi đã đọc config (config đọc sau khi mở log để không mất dòng đầu).
pub fn set_debug(on: bool) {
    DEBUG.store(on, Ordering::Relaxed);
}

/// EN: Formats one lifecycle line into the fixed deferred ring without file I/O or blocking locks
/// EN: (B7); the main/tray thread writes it during `flush_deferred`. Never panics on overflow.
/// VI: Định dạng một dòng vòng đời vào ring hoãn cố định, không I/O file hay khóa chặn (B7);
/// VI: thread main/tray ghi lúc `flush_deferred`. Tràn thì cắt bớt, không panic.
pub fn defer_line(args: Arguments<'_>) {
    let mut writer = DeferredWriter::new();
    let _ = std::fmt::write(&mut writer, args);
    let line = writer.into_line();
    match DEFERRED.try_lock() {
        Ok(mut ring) => {
            if ring.push(&line) {
                DEFERRED_DROPS.fetch_add(1, Ordering::Relaxed);
            }
        }
        Err(_) => {
            DEFERRED_DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// EN: Writes every deferred line on the main/tray thread; copies under the lock, then does all
/// EN: file I/O after dropping it (B7). Called from the tray diagnostics handler.
/// VI: Ghi mọi dòng hoãn trên thread main/tray; chép khi giữ khóa rồi thả khóa trước khi I/O
/// VI: file (B7). Gọi từ bộ xử lý chẩn đoán của tray.
pub fn flush_deferred() {
    let mut batch = [DeferredLine::EMPTY; DEFERRED_CAP];
    let n = {
        let mut ring = DEFERRED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ring.take_into(&mut batch)
    };
    for line in &batch[..n] {
        write(format_args!("{}", line.as_str()));
    }
}

/// EN: Number of deferred lifecycle lines dropped (diagnostics).
/// VI: Số dòng vòng đời bị hoãn và bị bỏ (chẩn đoán).
pub fn deferred_drops() -> usize {
    DEFERRED_DROPS.load(Ordering::Relaxed)
}

/// Một dòng log **luôn ghi** — dùng cho vòng đời (khởi động, cài hook, lỗi).
pub fn line(args: Arguments<'_>) {
    write(args);
}

/// Một dòng log **chỉ khi `debug_log` bật** — dùng cho heartbeat và chẩn đoán nặng.
pub fn debug(args: Arguments<'_>) {
    if is_debug() {
        write(args);
    }
}

fn write(args: Arguments<'_>) {
    let Ok(mut slot) = SINK.lock() else {
        return;
    };
    let Some(sink) = slot.as_mut() else {
        return;
    };

    let now = local_now();
    let mut text = format!(
        "[{:02}:{:02}:{:02}.{:03}] ",
        now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    );
    // `fmt::write` không panic khi String đủ chỗ; lỗi fmt thì bỏ, không lan ra ngoài.
    let _ = std::fmt::write(&mut text, args);
    text.push('\n');

    if sink.bytes.saturating_add(text.len() as u64) > sink.max_bytes {
        rotate(sink);
    }
    if sink.bytes.saturating_add(text.len() as u64) > sink.max_bytes {
        return;
    }
    let _ = sink.file.write_all(text.as_bytes());
    sink.bytes = sink.bytes.saturating_add(text.len() as u64);
    // Flush từng dòng: log là thứ để đọc khi app chết, không được kẹt trong buffer.
    let _ = sink.file.flush();

    if sink.echo_console {
        // Console có thể chặn (QuickEdit) nhưng đây không phải đường hook — chấp nhận.
        let _ = io::stdout().write_all(text.as_bytes());
    }
}

/// Giờ địa phương. Dùng Win32 thay vì tự tính ngày để khỏi kéo thêm dependency (R14).
fn local_now() -> SYSTEMTIME {
    // SAFETY: `GetLocalTime` không có tham số, trả struct theo giá trị.
    unsafe { GetLocalTime() }
}

/// Ghi một dòng **luôn luôn** (vòng đời). Cú pháp như `println!`.
#[macro_export]
macro_rules! log_line {
    ($($arg:tt)*) => {
        $crate::log::line(format_args!($($arg)*))
    };
}

/// Ghi một dòng **chỉ khi `debug_log` bật** (heartbeat, chẩn đoán). Cú pháp như `println!`.
#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        $crate::log::debug(format_args!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: Serializes tests that replace the process-wide SINK/log file (B7 test shares it).
    /// VI: Tuần tự hoá test thay SINK/file log toàn process (test B7 dùng chung).
    static SINK_TEST_LOCK: Mutex<()> = Mutex::new(());

    /// Một test duy nhất: `SINK` là trạng thái toàn cục, chạy song song hai test sẽ đè nhau.
    #[test]
    fn ghi_ra_file_va_loc_theo_debug_log() {
        let _guard = SINK_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/log-test");
        let _ = std::fs::remove_dir_all(&dir);

        // debug OFF: dòng vòng đời vẫn ghi, dòng debug thì không.
        let path = init_in(&dir, false).expect("mo duoc file log");
        line(format_args!("startup {}", 1));
        debug(format_args!("heartbeat filtered when off"));
        let text = std::fs::read_to_string(&path).expect("doc lai duoc");
        assert!(text.contains("startup 1"), "thieu dong vong doi: {text}");
        assert!(!text.contains("heartbeat"), "debug phai bi loc: {text}");
        assert!(text.starts_with(HEADER), "thieu canh bao dau file: {text}");

        // debug ON: dòng debug được ghi, và mọi dòng có mốc thời gian dạng [HH:MM:SS.mmm].
        let path = init_in(&dir, true).expect("mo lai duoc file log");
        debug(format_args!("heartbeat calls={}", 7));
        let text = std::fs::read_to_string(&path).expect("doc lai duoc");
        assert!(
            text.contains("heartbeat calls=7"),
            "thieu dong debug: {text}"
        );
        assert!(
            text.lines()
                .filter(|l| !l.starts_with('#'))
                .all(|l| l.starts_with('[') && l.contains(']')),
            "moi dong du lieu phai co moc gio: {text}"
        );

        // EN: The size cap rotates to `.log.1` and writes the warning header again.
        // VI: Trần kích thước xoay sang `.log.1` và ghi lại dòng cảnh báo đầu file.
        let rotated = init_in_limited(&dir, true, 300).expect("mo file gioi han");
        for i in 0..20 {
            line(format_args!("rotation test line {i}"));
        }
        let backup = rotated.with_extension("log.1");
        assert!(backup.exists(), "khong co file xoay {backup:?}");
        let current = std::fs::read_to_string(&rotated).expect("doc file hien tai");
        assert!(
            current.starts_with(HEADER),
            "file xoay thieu canh bao: {current}"
        );
        assert!(
            current.len() < 600,
            "file hien tai vuot tran qua xa: {current}"
        );
        assert!(
            std::fs::read_to_string(&backup)
                .expect("doc file xoay")
                .starts_with(HEADER),
            "file .1 thieu canh bao"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B7 — deferred lines stay in the fixed ring until the main/tray thread flushes them;
    /// EN: formatting never allocates or writes the log file on the signaling thread.
    /// VI: B7 — dòng hoãn nằm trong ring cố định tới khi thread main/tray flush; định dạng
    /// VI: không cấp phát và không ghi file log trên thread gửi tín hiệu.
    #[test]
    fn b7_deferred_log_flushes_only_when_main_drains() {
        let _guard = SINK_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("log-defer-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        flush_deferred();
        let path = init_in(&dir, false).expect("mo duoc file log tam");

        defer_line(format_args!("deferred line {}", 7));
        let before = std::fs::read_to_string(&path).expect("doc file truoc flush");
        assert!(
            !before.contains("deferred line 7"),
            "defer_line khong duoc ghi file ngay: {before}"
        );

        flush_deferred();
        let after = std::fs::read_to_string(&path).expect("doc file sau flush");
        assert!(
            after.contains("deferred line 7"),
            "thieu dong da flush: {after}"
        );
        assert!(
            after.starts_with(HEADER),
            "thieu canh bao dau file: {after}"
        );
        flush_deferred();
        assert_eq!(std::fs::read_to_string(&path).expect("doc lai"), after);

        {
            let mut slot = SINK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            slot.take();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B7 — the fixed deferred buffer truncates on a UTF-8 boundary and the ring keeps FIFO.
    /// VI: B7 — bộ đệm hoãn cố định cắt đúng biên UTF-8 và ring giữ thứ tự FIFO.
    #[test]
    fn b7_deferred_format_truncates_on_boundary_and_ring_is_fifo() {
        let mut writer = DeferredWriter::new();
        let long = "đ".repeat(400);
        std::fmt::Write::write_fmt(&mut writer, format_args!("{long}")).expect("fmt khong loi");
        let line = writer.into_line();
        let text = line.as_str();
        assert!(text.is_char_boundary(text.len()));
        assert!(text.len() <= DEFERRED_LINE_MAX);
        assert!(long.starts_with(text));

        let mut ring = DeferredRing::new();
        let make_line = |text: &str| {
            let mut writer = DeferredWriter::new();
            std::fmt::Write::write_fmt(&mut writer, format_args!("{text}")).expect("fmt khong loi");
            writer.into_line()
        };
        assert!(!ring.push(&make_line("a")));
        assert!(!ring.push(&make_line("b")));
        let mut out = [DeferredLine::EMPTY; DEFERRED_CAP];
        assert_eq!(ring.take_into(&mut out), 2);
        assert_eq!(out[0].as_str(), "a");
        assert_eq!(out[1].as_str(), "b");
        assert_eq!(ring.take_into(&mut out), 0);
        for i in 0..=DEFERRED_CAP {
            let overwritten = ring.push(&make_line(&i.to_string()));
            assert_eq!(overwritten, i == DEFERRED_CAP);
        }
        assert_eq!(ring.take_into(&mut out), DEFERRED_CAP);
        assert_eq!(out[0].as_str(), "1");
        assert_eq!(out[DEFERRED_CAP - 1].as_str(), DEFERRED_CAP.to_string());
    }

    #[test]
    fn clear_in_deletes_only_uvi_owned_log_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("log-clear-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let owned = [
            "uvi-2026-12-26.log",
            "uvi-2026-12-26.log.1",
            "crash-2026-12-26.log",
            "replay.log",
        ];
        let kept = ["notes.txt", "uvi-notes.log", "uvi-2026-12-26.txt"];
        for name in owned.iter().chain(kept.iter()) {
            std::fs::write(dir.join(name), "test").expect("ghi file tam");
        }
        std::fs::create_dir_all(dir.join("uvi-2026-12-20.log")).expect("tao thu muc con");

        assert_eq!(clear_in(&dir).expect("xoá duoc log"), owned.len());
        for name in owned {
            assert!(!dir.join(name).exists(), "phai xoa {name}");
        }
        for name in kept {
            assert!(dir.join(name).exists(), "khong duoc xoa {name}");
        }
        assert!(dir.join("uvi-2026-12-20.log").is_dir());
        assert_eq!(clear_in(&dir).expect("goi lai duoc"), 0);
        assert_eq!(
            clear_in(&dir.join("missing")).expect("thu muc khong ton tai"),
            0
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
