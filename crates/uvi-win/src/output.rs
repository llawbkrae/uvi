//! `Effect` → `SendInput`.

use std::array::from_fn;
use std::mem::size_of;
use std::sync::atomic::{AtomicUsize, Ordering};

use uvi_session::Effect;
use windows::Win32::Foundation::GetLastError;
use windows::Win32::UI::Input::KeyboardAndMouse as kbd;
use windows::Win32::UI::WindowsAndMessaging as wm;

const KEYUP: u32 = kbd::KEYEVENTF_KEYUP.0;

/// Dấu nhận dạng sự kiện do CHÍNH uvi gửi. Chỉ bỏ qua sự kiện có dấu này;
/// sự kiện inject từ nguồn khác (macro, remote, ứng dụng khác) vẫn phải được xử lý.
pub const MAGIC: usize = 0x7576_6900;

/// Số lần `SendInput` gửi đủ (thành công) và số lần bị chặn — để chẩn đoán.
static SENT: AtomicUsize = AtomicUsize::new(0);
static FAILS: AtomicUsize = AtomicUsize::new(0);
const UNICODE: u32 = kbd::KEYEVENTF_UNICODE.0;

/// EN: Result of one `SendInput` call: requested events, accepted events, and Win32 error.
/// VI: Kết quả một lần gọi `SendInput`: số event yêu cầu, số event được nhận, lỗi Win32.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SendOutcome {
    pub expected: usize,
    pub sent: usize,
    pub error: u32,
}

/// EN: Results of the two possible `SendInput` calls made by a `Replace` effect.
/// VI: Kết quả hai lời gọi `SendInput` có thể có của một effect `Replace`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub backspaces: SendOutcome,
    pub text: SendOutcome,
}

fn key_event(vk: u16, scan: u16, flags: u32) -> kbd::INPUT {
    kbd::INPUT {
        r#type: kbd::INPUT_KEYBOARD,
        Anonymous: kbd::INPUT_0 {
            ki: kbd::KEYBDINPUT {
                wVk: kbd::VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: kbd::KEYBD_EVENT_FLAGS(flags),
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn send(inputs: &[kbd::INPUT]) -> SendOutcome {
    let expected = inputs.len();
    if inputs.is_empty() {
        return SendOutcome::default();
    }
    // Kích thước struct là hằng số nhỏ; `try_from` để không có `as` làm tròn.
    let Ok(size) = i32::try_from(size_of::<kbd::INPUT>()) else {
        return SendOutcome {
            expected,
            sent: 0,
            error: 0,
        };
    };
    // SAFETY: `inputs` là mảng hợp lệ, `size` là kích thước đúng của struct.
    let sent = unsafe { kbd::SendInput(inputs, size) };
    let sent = usize::try_from(sent).unwrap_or(usize::MAX);
    let error = if sent == expected {
        0
    } else {
        // SAFETY: `GetLastError` only reads the calling thread's last-error value.
        unsafe { GetLastError() }.0
    };
    if sent == expected {
        SENT.fetch_add(1, Ordering::Relaxed);
    } else {
        FAILS.fetch_add(1, Ordering::Relaxed);
    }
    SendOutcome {
        expected,
        sent,
        error,
    }
}

/// (số lần gửi đủ, số lần bị chặn) — nếu `blocked > 0` thì lỗi ở `SendInput`, không phải engine.
pub fn stats() -> (usize, usize) {
    (SENT.load(Ordering::Relaxed), FAILS.load(Ordering::Relaxed))
}

/// Gõ `text` bằng đường Unicode.
///
/// Mỗi ký tự đi ở dạng code unit UTF-16 (ký tự ngoài BMP thành cặp surrogate). Đây là
/// "mode Split" mà `PROGRESS.md` §12.4 nhắc tới: gửi từng ký tự, không gửi cả
/// chuỗi — app không nhận `WM_CHAR` ghép vẫn hiển thị đúng.
pub fn send_text(text: &str) -> SendOutcome {
    send_text_with(text, send)
}

/// EN: Sends Unicode text in fixed-size stack batches so a long Compound word is never truncated.
/// VI: Gửi chữ Unicode theo từng lô cố định trên stack để từ Compound dài không bị cắt.
fn send_text_with(
    text: &str,
    mut send_batch: impl FnMut(&[kbd::INPUT]) -> SendOutcome,
) -> SendOutcome {
    let mut inputs: [kbd::INPUT; 128] = from_fn(|_| kbd::INPUT::default());
    let mut n = 0usize;
    let mut total = SendOutcome::default();
    for ch in text.chars() {
        // EN: Flush before a character so a surrogate pair is always kept in the same batch.
        // VI: Gửi lô trước khi thêm ký tự để cặp surrogate luôn nằm cùng một lô.
        if n + ch.len_utf16() * 2 > inputs.len() {
            let part = send_batch(&inputs[..n]);
            add_outcome(&mut total, part);
            n = 0;
            if part.sent != part.expected {
                return total;
            }
        }
        let mut buf = [0u16; 2];
        for unit in ch.encode_utf16(&mut buf) {
            inputs[n] = key_event(0, *unit, UNICODE);
            inputs[n + 1] = key_event(0, *unit, UNICODE | KEYUP);
            n += 2;
        }
    }
    if n > 0 {
        let part = send_batch(&inputs[..n]);
        add_outcome(&mut total, part);
    }
    total
}

/// EN: Replay one raw key event (vk/scan/flags) with MAGIC, after queued outputs are sent.
/// VI: Phát lại một sự kiện phím gốc (vk/scan/flags) kèm MAGIC, sau khi đã gửi xong output đang chờ.
pub fn send_raw(vk: u32, scan: u32, flags: u32) -> SendOutcome {
    let (Ok(vk), Ok(scan)) = (u16::try_from(vk), u16::try_from(scan)) else {
        return SendOutcome::default();
    };
    let keyup = if flags & wm::LLKHF_UP.0 != 0 {
        KEYUP
    } else {
        0
    };
    let inputs = [key_event(vk, scan, keyup)];
    send(&inputs)
}

/// Bấm `n` lần Backspace, gửi trong **một** `SendInput` để không tốn thời gian hook.
pub fn send_backspaces(n: u16) -> SendOutcome {
    send_backspaces_with(n, send)
}

/// EN: Sends Backspaces in stack batches instead of silently stopping at 48.
/// VI: Gửi Backspace theo từng lô trên stack thay vì âm thầm dừng ở 48.
fn send_backspaces_with(
    n: u16,
    mut send_batch: impl FnMut(&[kbd::INPUT]) -> SendOutcome,
) -> SendOutcome {
    let mut inputs: [kbd::INPUT; 96] = from_fn(|_| kbd::INPUT::default());
    let mut total = SendOutcome::default();
    let mut remaining = usize::from(n);
    while remaining > 0 {
        let count = remaining.min(48);
        let mut k = 0usize;
        for _ in 0..count {
            inputs[k] = key_event(0x08, 0, 0);
            inputs[k + 1] = key_event(0x08, 0, KEYUP);
            k += 2;
        }
        let part = send_batch(&inputs[..k]);
        add_outcome(&mut total, part);
        remaining -= count;
        if part.sent != part.expected {
            break;
        }
    }
    total
}

/// EN: Adds one `SendInput` batch result to the accumulated result for an `Effect`.
/// VI: Cộng kết quả một lô `SendInput` vào kết quả tích luỹ của một `Effect`.
fn add_outcome(total: &mut SendOutcome, part: SendOutcome) {
    total.expected = total.expected.saturating_add(part.expected);
    total.sent = total.sent.saturating_add(part.sent);
    if part.error != 0 {
        total.error = part.error;
    }
}

/// Áp một `Effect`. `Eat` / `Pass` / `ModeChanged` không gửi gì.
pub fn apply(effect: &Effect) -> ApplyOutcome {
    let mut outcome = ApplyOutcome::default();
    if let Effect::Replace { backspaces, text } = effect {
        outcome.backspaces = send_backspaces(*backspaces);
        outcome.text = send_text(text.as_str());
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recording_batch(batch: &[kbd::INPUT]) -> SendOutcome {
        SendOutcome {
            expected: batch.len(),
            sent: batch.len(),
            error: 0,
        }
    }

    /// EN: B5 — 32 Compound `ệ` characters (96 UTF-16 units) are sent in full, never cut at 64.
    /// VI: B5 — 32 ký tự `ệ` Compound (96 code unit UTF-16) được gửi đủ, không bị cắt ở 64.
    #[test]
    fn b5_send_text_chunks_without_truncating_32_compound_chars() {
        let text = "e\u{0323}\u{0302}".repeat(32);
        let mut batches = 0usize;
        let mut events = 0usize;
        let outcome = send_text_with(&text, |batch| {
            batches += 1;
            events += batch.len();
            recording_batch(batch)
        });
        assert_eq!(events, 32 * 3 * 2);
        assert_eq!(outcome.expected, events);
        assert_eq!(outcome.sent, events);
        assert!(batches >= 2, "text phai duoc chia thanh nhieu lo");
    }

    /// EN: B5 — 32 supplementary-plane chars keep their surrogate pairs intact across batches.
    /// VI: B5 — 32 ký tự ngoài BMP giữ nguyên cặp surrogate qua các lô.
    #[test]
    fn b5_send_text_keeps_surrogate_pairs_in_one_batch() {
        let text = "\u{10428}".repeat(32);
        let mut events = 0usize;
        let outcome = send_text_with(&text, |batch| {
            events += batch.len();
            // EN: Each supplementary char is 2 UTF-16 units = 4 INPUT events; boundaries keep it whole.
            // VI: Mỗi ký tự ngoài BMP là 2 code unit UTF-16 = 4 event INPUT; ranh giới lô giữ nguyên cặp.
            assert_eq!(batch.len() % 4, 0, "surrogate pair bi tach giua hai lo");
            recording_batch(batch)
        });
        assert_eq!(events, 32 * 2 * 2);
        assert_eq!(outcome.expected, events);
        assert_eq!(outcome.sent, events);
    }

    /// EN: B5/C17 — more than 48 Backspaces are sent in multiple batches, not silently clipped.
    /// VI: B5/C17 — hơn 48 Backspace được gửi thành nhiều lô, không bị cắt âm thầm.
    #[test]
    fn b5_send_backspaces_does_not_stop_at_48() {
        let mut batches = 0usize;
        let mut events = 0usize;
        let outcome = send_backspaces_with(100, |batch| {
            batches += 1;
            events += batch.len();
            recording_batch(batch)
        });
        assert_eq!(events, 200);
        assert_eq!(outcome.expected, 200);
        assert_eq!(outcome.sent, 200);
        assert_eq!(batches, 3);
    }
}
