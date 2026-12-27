//! EN: P3.5 replay log — fixed 256-key ring (key + `Effect` + live text), dumped by Ctrl+Shift+F12.
//! VI: P3.5 replay log — ring cố định 256 phím (phím + `Effect` + text đang gõ), dump bằng Ctrl+Shift+F12.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use uvi_session::{Effect, Key};

use crate::WinError;

const CAP: usize = 256;
const TEXT_MAX: usize = 128;

#[derive(Clone, Copy)]
struct Record {
    seq: u64,
    vk: u32,
    key: Key,
    is_down: bool,
    effect: Effect,
    live: [u8; TEXT_MAX],
    live_len: u16,
}

const EMPTY: Record = Record {
    seq: 0,
    vk: 0,
    key: Key::Other,
    is_down: false,
    effect: Effect::Pass,
    live: [0; TEXT_MAX],
    live_len: 0,
};

struct Ring {
    items: [Record; CAP],
    head: usize,
    len: usize,
}

impl Ring {
    #[allow(clippy::large_stack_arrays)]
    const fn new() -> Self {
        Self {
            items: [EMPTY; CAP],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, record: &Record) {
        if self.len == CAP {
            self.items[self.head] = *record;
            self.head = (self.head + 1) % CAP;
            return;
        }
        let index = (self.head + self.len) % CAP;
        self.items[index] = *record;
        self.len += 1;
    }

    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

static RING: Mutex<Ring> = Mutex::new(Ring::new());
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);

/// EN: Result of one replay dump.
/// VI: Kết quả một lần dump replay.
#[derive(Clone, Debug)]
pub struct DumpResult {
    pub path: PathBuf,
    pub lines: usize,
    pub copied: bool,
    /// EN: True when focus is not proven Safe (Password or Unknown), so nothing was dumped (A1/H6).
    /// VI: Đúng khi focus chưa chứng minh Safe (Password hoặc Unknown), nên không dump gì (A1/H6).
    pub skipped_password: bool,
    pub skipped_disabled: bool,
}

/// EN: Copies `text` into the fixed ring buffer, truncating on a UTF-8 boundary.
/// VI: Chép `text` vào bộ đệm ring cố định, cắt đúng biên UTF-8.
fn pack_text(text: &str) -> ([u8; TEXT_MAX], u16) {
    let mut buf = [0u8; TEXT_MAX];
    let mut n = text.len().min(TEXT_MAX);
    while n > 0 && !text.is_char_boundary(n) {
        n -= 1;
    }
    buf[..n].copy_from_slice(&text.as_bytes()[..n]);
    (buf, u16::try_from(n).unwrap_or(0))
}

/// EN: Records one key + Effect + live text; non-blocking (`try_lock`) and no I/O (R12).
/// EN: Call it only for a debug-on key-down whose `KeyEventInfo::key_log_safe` is true (A1/H6).
/// VI: Ghi một phím + Effect + text đang gõ; không chờ lock (`try_lock`), không I/O (R12).
/// VI: Chỉ gọi cho phím-down lúc debug bật có `KeyEventInfo::key_log_safe` đúng (A1/H6).
pub fn record(vk: u32, key: Key, is_down: bool, effect: Effect, live_text: &str) {
    let Ok(mut ring) = RING.try_lock() else {
        return;
    };
    let (live, live_len) = pack_text(live_text);
    ring.push(&Record {
        seq: NEXT_SEQ.fetch_add(1, Ordering::Relaxed),
        vk,
        key,
        is_down,
        effect,
        live,
        live_len,
    });
}

/// EN: Clears the ring from the message thread (H6 — foreground is Password/Unknown).
/// VI: Xoá ring từ message thread (H6 — foreground là Password/Unknown).
pub fn clear() {
    if let Ok(mut ring) = RING.lock() {
        ring.clear();
    }
}

/// EN: Clears the ring from the hook callback with `try_lock` only; never waits on a busy lock
/// EN: (A1/H6, R12). A concurrent dump already checks focus safety itself.
/// VI: Xoá ring từ callback hook chỉ bằng `try_lock`; không bao giờ chờ lock bận (A1/H6, R12).
/// VI: Một lần dump chạy song song tự kiểm tra an toàn focus.
pub fn clear_nonblocking() {
    if let Ok(mut ring) = RING.try_lock() {
        ring.clear();
    }
}

fn write_effect(out: &mut String, effect: &Effect) {
    match effect {
        Effect::Pass => out.push_str("Pass"),
        Effect::Eat => out.push_str("Eat"),
        Effect::Replace { backspaces, text } => {
            let _ = write!(out, "Replace{{bs={backspaces}, text={:?}}}", text.as_str());
        }
        Effect::ModeChanged { vn } => {
            let _ = write!(out, "ModeChanged{{vn={vn}}}");
        }
    }
}

fn render(ring: &Ring) -> (usize, String) {
    let mut out = String::from("# uvi replay.log — keys + Effect (ring 256)\n");
    for index in 0..ring.len {
        let record = &ring.items[(ring.head + index) % CAP];
        let _ = write!(
            out,
            "[{}] vk=0x{:02X} key={:?} down={} effect=",
            record.seq,
            record.vk,
            record.key,
            u8::from(record.is_down)
        );
        write_effect(&mut out, &record.effect);
        let live = std::str::from_utf8(&record.live[..usize::from(record.live_len)])
            .unwrap_or("<invalid>");
        let _ = writeln!(out, " live_text={live:?}");
    }
    (ring.len, out)
}

/// EN: Writes `%LOCALAPPDATA%\uvi\logs\replay.log` and copies it to clipboard; refuses unless the
/// EN: current focus is proven Safe (Password and Unknown both refuse, A1/H6).
/// VI: Ghi `%LOCALAPPDATA%\uvi\logs\replay.log` và chép vào clipboard; từ chối trừ khi focus hiện
/// VI: tại được chứng minh Safe (cả Password lẫn Unknown đều từ chối, A1/H6).
pub fn dump() -> Result<DumpResult, WinError> {
    let path = crate::log::dir().join("replay.log");
    if !crate::focus::foreground_privacy().is_safe() {
        return Ok(DumpResult {
            path,
            lines: 0,
            copied: false,
            skipped_password: true,
            skipped_disabled: false,
        });
    }
    if !crate::log::is_debug() {
        return Ok(DumpResult {
            path,
            lines: 0,
            copied: false,
            skipped_password: false,
            skipped_disabled: true,
        });
    }
    let (lines, text) = {
        let ring = RING.lock().map_err(|_| WinError::NoReplay)?;
        render(&ring)
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, &text).map_err(|_| WinError::NoReplay)?;
    let copied = crate::clipboard::set_text(&text);
    Ok(DumpResult {
        path,
        lines,
        copied,
        skipped_password: false,
        skipped_disabled: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    /// EN: Ring keeps only the newest 256 records and formats effects + live text.
    /// VI: Ring chỉ giữ 256 bản ghi mới nhất và định dạng Effect + text đang gõ.
    #[test]
    fn p35_replay_ring_keeps_last_256_and_formats_records() {
        let _guard = TEST_LOCK.lock().expect("khoa test");
        clear();
        let replace = Effect::Replace {
            backspaces: 1,
            text: "".parse().expect("empty ArrayString"),
        };
        let base = NEXT_SEQ.load(Ordering::Relaxed);
        for index in 0..300u32 {
            record(index, Key::Char('n'), true, replace, "ng");
        }
        let ring = RING.lock().expect("khoa ring");
        let (lines, text) = render(&ring);
        assert_eq!(lines, 256);
        assert_eq!(text.lines().count(), 257);
        let first = base + 44;
        let last = base + 299;
        assert!(
            text.contains(&format!("[{first}] vk=0x2C key=Char('n') down=1")),
            "{text}"
        );
        assert!(text.contains("effect=Replace{bs=1, text=\"\"}"), "{text}");
        assert!(text.contains("live_text=\"ng\""), "{text}");
        assert!(!text.contains(&format!("[{}] ", first - 1)), "{text}");
        assert!(!text.contains(&format!("[{}] ", last + 1)), "{text}");
        drop(ring);
        clear();
    }

    /// EN: Text is truncated at a UTF-8 boundary (never inside a multibyte char).
    /// VI: Text bị cắt đúng biên UTF-8 (không bao giờ cắt giữa ký tự nhiều byte).
    #[test]
    fn p35_replay_pack_text_truncates_on_utf8_boundary() {
        let (buf, n) = pack_text("người");
        assert_eq!(&buf[..usize::from(n)], "người".as_bytes());

        let long = format!("{}ư", "a".repeat(127));
        let (buf, n) = pack_text(&long);
        assert_eq!(usize::from(n), 127);
        assert!(std::str::from_utf8(&buf[..usize::from(n)]).is_ok());
    }

    /// EN: Renderer covers `Pass`, `Eat`, `Replace` and `ModeChanged` records.
    /// VI: Hàm render phủ cả `Pass`, `Eat`, `Replace` và `ModeChanged`.
    #[test]
    fn p35_replay_render_formats_all_effect_kinds() {
        let _guard = TEST_LOCK.lock().expect("khoa test");
        clear();
        record(0x08, Key::Backspace, true, Effect::Eat, "");
        record(0x20, Key::Char(' '), true, Effect::Pass, "");
        record(
            0x14,
            Key::Other,
            true,
            Effect::ModeChanged { vn: false },
            "",
        );
        record(
            0x41,
            Key::Char('a'),
            true,
            Effect::Replace {
                backspaces: 2,
                text: "â".parse().expect("ArrayString"),
            },
            "â",
        );
        let ring = RING.lock().expect("khoa ring");
        let (lines, text) = render(&ring);
        assert_eq!(lines, 4);
        assert!(text.contains("effect=Eat"), "{text}");
        assert!(text.contains("effect=Pass"), "{text}");
        assert!(text.contains("effect=ModeChanged{vn=false}"), "{text}");
        assert!(
            text.contains("effect=Replace{bs=2, text=\"â\"} live_text=\"â\""),
            "{text}"
        );
        drop(ring);
        clear();
    }

    /// EN: A1/H6 — `clear_nonblocking` removes old safe entries, and after a password/unknown
    /// EN: event only the next safe key is present (simulated password -> normal transition).
    /// VI: A1/H6 — `clear_nonblocking` xoá mục an toàn cũ, và sau sự kiện mật khẩu/không rõ chỉ
    /// VI: còn phím an toàn kế tiếp (mô phỏng chuyển mật khẩu -> thường).
    #[test]
    fn a1_h6_replay_clear_nonblocking_drops_old_and_password_keys() {
        let _guard = TEST_LOCK.lock().expect("khoa test");
        clear();
        record(0x41, Key::Char('a'), true, Effect::Pass, "a");
        // EN: Event in a password/unknown focus is never recorded; the gate calls clear instead.
        // VI: Sự kiện ở focus mật khẩu/không rõ không bao giờ được ghi; gate gọi clear thay vào đó.
        clear_nonblocking();
        record(0x4E, Key::Char('n'), true, Effect::Pass, "n");
        let ring = RING.lock().expect("khoa ring");
        let (lines, text) = render(&ring);
        assert_eq!(lines, 1, "{text}");
        assert!(text.contains("Char('n')"), "{text}");
        assert!(!text.contains("Char('a')"), "{text}");
        assert!(!text.contains("Char('p')"), "{text}");
        drop(ring);
        clear();
    }
}
