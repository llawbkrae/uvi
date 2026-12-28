//! Win32 → `KeyEvent`. Không có policy ở đây: chỉ dịch phím.

use uvi_session::{Key, KeyEvent};
use windows::Win32::UI::Input::KeyboardAndMouse as kbd;
use windows::Win32::UI::WindowsAndMessaging as wm;

/// EN: Modifier snapshot bits stored in one diagnostic byte.
/// VI: Các bit ảnh chụp modifier được lưu trong một byte chẩn đoán.
pub const MOD_CTRL: u8 = 1 << 0;
pub const MOD_SHIFT: u8 = 1 << 1;
pub const MOD_ALT: u8 = 1 << 2;
pub const MOD_WIN: u8 = 1 << 3;
pub const MOD_CAPS: u8 = 1 << 4;
pub const MOD_NUM: u8 = 1 << 5;

/// EN: One translated key plus the callback-time context captured with it.
/// VI: Một phím đã dịch kèm ngữ cảnh được chụp cùng lúc trong callback.
#[derive(Clone, Copy)]
pub(crate) struct Translated {
    pub event: KeyEvent,
    pub layout: usize,
    pub mods: u8,
}

/// Dịch một phím từ hook.
///
/// `None` = bỏ qua **sự kiện do chính `uvi` gửi** (đánh dấu bằng [`crate::output::MAGIC`]).
/// Nhờ vậy `SendInput` của mình không quay lại hook thành vòng lặp, mà sự kiện inject từ
/// nguồn khác (macro, remote, ứng dụng khác) vẫn được xử lý.
pub(crate) fn translate(vk: u32, scan: u32, flags: u32, extra: usize) -> Option<Translated> {
    if flags & wm::LLKHF_INJECTED.0 != 0 && extra == crate::output::MAGIC {
        return None;
    }
    let is_down = flags & wm::LLKHF_UP.0 == 0;
    let (key, layout, _converted) = classify(vk, scan);
    let event = if is_down {
        KeyEvent::down(key)
    } else {
        KeyEvent::up(key)
    };
    Some(Translated {
        event,
        layout: usize::try_from(layout).unwrap_or(0),
        // EN: Modifier probes cost several Win32 calls; only pay for them while diagnostics are on.
        // VI: Đọc modifier tốn vài lời gọi Win32; chỉ trả chi phí khi bật chẩn đoán.
        mods: if crate::log::is_debug() {
            modifier_bits()
        } else {
            0
        },
    })
}

/// Phím đang được giữ (dùng `GetAsyncKeyState`: trạng thái vật lý, không phụ thuộc queue).
fn held(vk: i32) -> bool {
    // SAFETY: chỉ đọc trạng thái bàn phím, không có tham số con trỏ.
    unsafe { kbd::GetAsyncKeyState(vk) < 0 }
}

/// EN: Toggle state (low bit) of a key such as CapsLock/NumLock; read-only snapshot.
/// VI: Trạng thái bật/tắt (bit thấp) của phím như CapsLock/NumLock; chỉ đọc ảnh chụp.
fn toggled(vk: i32) -> bool {
    // SAFETY: `GetKeyState` chỉ đọc trạng thái bàn phím của thread hiện tại.
    unsafe { kbd::GetKeyState(vk) & 1 != 0 }
}

/// EN: Callback-time snapshot of held modifiers and lock toggles (no allocation).
/// VI: Ảnh chụp modifier đang giữ và khoá bật/tắt tại callback (không cấp phát).
fn modifier_bits() -> u8 {
    let mut bits = 0u8;
    if held(0x11) {
        bits |= MOD_CTRL;
    }
    if held(0x10) {
        bits |= MOD_SHIFT;
    }
    if held(0x12) {
        bits |= MOD_ALT;
    }
    if held(0x5B) || held(0x5C) {
        bits |= MOD_WIN;
    }
    if toggled(0x14) {
        bits |= MOD_CAPS;
    }
    if toggled(0x90) {
        bits |= MOD_NUM;
    }
    bits
}

/// EN: Human-readable view of KBDLLHOOKSTRUCT flags for the debug log (outside the callback).
/// VI: Dạng dễ đọc của cờ KBDLLHOOKSTRUCT cho log debug (gọi ngoài callback).
pub fn describe_hook_flags(flags: u32) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if flags & wm::LLKHF_EXTENDED.0 != 0 {
        parts.push("extended");
    }
    if flags & wm::LLKHF_INJECTED.0 != 0 {
        parts.push("injected");
    }
    if flags & wm::LLKHF_LOWER_IL_INJECTED.0 != 0 {
        parts.push("lower_il_injected");
    }
    if flags & wm::LLKHF_ALTDOWN.0 != 0 {
        parts.push("alt_down");
    }
    if flags & wm::LLKHF_UP.0 != 0 {
        parts.push("up");
    }
    if parts.is_empty() {
        "none".to_owned()
    } else {
        parts.join("+")
    }
}

/// EN: Classify navigation keys; Shift+Left/Right selects text, so the session must treat it as Other.
/// VI: Phân loại phím điều hướng; Shift+Trái/Phải chọn vùng, nên phiên gõ phải coi là Other.
fn special_key(vk: u32, shift: bool) -> Option<Key> {
    Some(match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x24 => Key::Home,
        0x23 => Key::End,
        0x25 | 0x27 if shift => Key::Other,
        0x25 => Key::ArrowLeft,
        0x26 => Key::ArrowUp,
        0x27 => Key::ArrowRight,
        0x28 => Key::ArrowDown,
        _ => return None,
    })
}

/// Trả `(Key, hkl dùng để dịch, kết quả ToUnicodeEx)`.
fn classify(vk: u32, scan: u32) -> (Key, isize, i32) {
    // Ctrl / Alt / Win: không phải văn bản. AltGr (ctrl+alt) cũng để app xử lý.
    if held(0x11) || held(0x12) || held(0x5B) || held(0x5C) {
        return (Key::Other, 0, 0);
    }
    if let Some(k) = special_key(vk, held(0x10)) {
        return (k, 0, 0);
    }

    // Ưu tiên layout của app foreground; nếu Windows không cho thì layout của chính
    // thread mình; cuối cùng là bảng ASCII (chỉ chữ/số) để bộ gõ vẫn dùng được.
    let (layout, raw) = layout_of_foreground();
    let hkl = raw;
    let n = if let Some(layout) = layout {
        to_unicode(vk, scan, layout)
    } else {
        0
    };
    if n == 1
        && let Some(c) = last_char()
    {
        return (Key::Char(c), hkl, n);
    }
    if let Some(c) = ascii_fallback(vk) {
        return (Key::Char(c), hkl, n);
    }
    (Key::Other, hkl, n)
}

/// Bộ đệm cho `ToUnicodeEx` — hàm chỉ dùng trong callback nên một buffer là đủ.
fn to_unicode(vk: u32, scan: u32, layout: kbd::HKL) -> i32 {
    let mut state = [0u8; 256];
    if held(0x10) {
        state[0x10] = 0x80; // VK_SHIFT đang giữ
    }
    // SAFETY: chỉ đọc trạng thái phím.
    if unsafe { kbd::GetKeyState(0x14) } & 1 != 0 {
        state[0x14] = 0x01; // CapsLock bật
    }

    let mut buf = [0u16; 8];
    // SAFETY: `state` có đúng 256 byte, `buf` là mảng cục bộ đủ chỗ cho API.
    let n = unsafe { kbd::ToUnicodeEx(vk, scan, &state, &mut buf, 0, Some(layout)) };
    if n < 0 {
        // Dead key: gọi lần nữa để xoá trạng thái chờ, rồi để app xử lý như bình thường.
        // SAFETY: như trên.
        unsafe { kbd::ToUnicodeEx(vk, scan, &state, &mut buf, 0, Some(layout)) };
        return -1;
    }
    LAST_CHAR.with(|c| c.set(buf[0]));
    n
}

thread_local! {
    static LAST_CHAR: std::cell::Cell<u16> = const { std::cell::Cell::new(0) };
}

fn last_char() -> Option<char> {
    LAST_CHAR.with(|c| {
        let unit = c.get();
        char::from_u32(u32::from(unit)).filter(|ch| !ch.is_control())
    })
}

/// Bảng ASCII dự phòng cho chữ/số khi `ToUnicodeEx` không trả gì.
///
/// Chỉ dùng khi Windows không cho biết layout — thà gõ được tiếng Việt trên bảng US
/// còn hơn mọi phím thành `Other`.
fn ascii_fallback(vk: u32) -> Option<char> {
    let shift = held(0x10);
    // SAFETY: chỉ đọc trạng thái phím.
    let caps = unsafe { kbd::GetKeyState(0x14) } & 1 != 0;
    let ch = match vk {
        0x41..=0x5A => {
            let lower = u8::try_from(vk - 0x41).ok().map(|i| i + b'a')?;
            let up = shift ^ caps;
            if up {
                (lower as char).to_ascii_uppercase()
            } else {
                lower as char
            }
        }
        0x30..=0x39 => char::from(u8::try_from(vk - 0x30).ok().map_or(b'0', |i| i + b'0')),
        0x20 => ' ',
        _ => return None,
    };
    Some(ch)
}

/// Layout ưu tiên foreground, dự phòng layout của thread hiện tại.
fn layout_of_foreground() -> (Option<kbd::HKL>, isize) {
    // SAFETY: các hàm chỉ đọc handle/thread id.
    unsafe {
        let hwnd = wm::GetForegroundWindow();
        let tid = wm::GetWindowThreadProcessId(hwnd, None);
        if tid != 0 {
            let hkl = kbd::GetKeyboardLayout(tid);
            if !hkl.0.is_null() {
                return (Some(hkl), hkl.0 as isize);
            }
        }
        let hkl = kbd::GetKeyboardLayout(0);
        if hkl.0.is_null() {
            (None, 0)
        } else {
            (Some(hkl), hkl.0 as isize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_hook_flags_lists_each_known_bit() {
        assert_eq!(describe_hook_flags(0), "none");
        assert_eq!(
            describe_hook_flags(wm::LLKHF_INJECTED.0 | wm::LLKHF_UP.0),
            "injected+up"
        );
        assert_eq!(
            describe_hook_flags(
                wm::LLKHF_EXTENDED.0 | wm::LLKHF_LOWER_IL_INJECTED.0 | wm::LLKHF_ALTDOWN.0
            ),
            "extended+lower_il_injected+alt_down"
        );
    }

    #[test]
    fn shift_arrows_are_other_for_session_history() {
        // EN: Shift+arrows select text and must not drive ArrowLeft/Right word navigation.
        // VI: Shift+mũi tên chọn vùng và không được điều hướng từ bằng ArrowLeft/Right.
        assert_eq!(special_key(0x25, true), Some(Key::Other));
        assert_eq!(special_key(0x27, true), Some(Key::Other));
        assert_eq!(special_key(0x25, false), Some(Key::ArrowLeft));
        assert_eq!(special_key(0x27, false), Some(Key::ArrowRight));
    }
}
