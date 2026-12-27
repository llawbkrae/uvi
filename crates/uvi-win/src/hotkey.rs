//! EN: G1 — `RegisterHotKey` for key chords (`vk != 0`) with `MOD_NOREPEAT`; `vk == 0` is a
//! EN: modifier-only chord (default `Ctrl+Shift`, blank key) detected in the hook by [`ChordTracker`] (D15).
//! VI: G1 — `RegisterHotKey` cho tổ hợp có phím (`vk != 0`) kèm `MOD_NOREPEAT`; `vk == 0` là tổ hợp
//! VI: chỉ modifier (mặc định `Ctrl+Shift`, phím trống) được [`ChordTracker`] dò trong hook (D15).
//!
//! EN: Registration is tied to the thread-A tray window so `WM_HOTKEY` reaches its message loop.
//! VI: Đăng ký gắn vào cửa sổ tray của thread A để `WM_HOTKEY` về đúng vòng lặp message.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse as kbd;

use crate::WinError;

const ID: i32 = 1;
/// EN: Second global hotkey id for Ctrl+Shift+F12 (P3.5 replay dump).
/// VI: Id hotkey toàn cục thứ hai cho Ctrl+Shift+F12 (P3.5 replay dump).
pub const REPLAY_ID: i32 = 2;

/// EN: Hotkey chord — exactly the 5 config fields.
/// VI: Tổ hợp phím tắt — đúng 5 field trong config.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
// EN: Four independent bools match the config schema (docs/08 §5), not redundant state.
// VI: Bốn bool độc lập đúng schema config (docs/08 §5), không phải cờ lặp trạng thái.
#[allow(clippy::struct_excessive_bools)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

impl Modifiers {
    fn to_flags(self) -> kbd::HOT_KEY_MODIFIERS {
        let mut f = kbd::MOD_NOREPEAT;
        if self.ctrl {
            f |= kbd::MOD_CONTROL;
        }
        if self.shift {
            f |= kbd::MOD_SHIFT;
        }
        if self.alt {
            f |= kbd::MOD_ALT;
        }
        if self.win {
            f |= kbd::MOD_WIN;
        }
        f
    }

    /// EN: True when at least one modifier is required (an empty chord never fires).
    /// VI: Đúng khi có ít nhất một modifier được yêu cầu (tổ hợp rỗng không bao giờ bắn).
    pub fn any(self) -> bool {
        self.ctrl || self.shift || self.alt || self.win
    }

    /// EN: True when `held` matches the required set exactly (no missing, no extra modifier).
    /// VI: Đúng khi `held` khớp chính xác tập yêu cầu (không thiếu, không thừa modifier).
    pub fn exact_match(self, held: Modifiers) -> bool {
        self.ctrl == held.ctrl
            && self.shift == held.shift
            && self.alt == held.alt
            && self.win == held.win
    }
}

/// EN: `vk == 0` means a modifier-only chord; OS `RegisterHotKey` cannot register it.
/// VI: `vk == 0` nghĩa là tổ hợp chỉ modifier; `RegisterHotKey` của OS không đăng ký được.
pub fn is_modifier_only(vk: u32) -> bool {
    vk == 0
}

/// EN: Registers the key hotkey on `target` (thread A); `vk == 0` is a no-op handled by the hook.
/// VI: Đăng ký phím tắt trên `target` (thread A); `vk == 0` là no-op do hook tự dò.
pub fn register_for(target: HWND, m: Modifiers, vk: u32) -> Result<(), WinError> {
    if is_modifier_only(vk) {
        return Ok(());
    }
    // SAFETY: EN — registers an OS hotkey with a fixed id for this process window.
    // SAFETY: VI — đăng ký phím tắt hệ thống với id cố định cho cửa sổ của process này.
    unsafe { kbd::RegisterHotKey(Some(target), ID, m.to_flags(), vk) }
        .map_err(|_| WinError::NoHotkey)
}

/// EN: True for the VK codes of Ctrl/Shift/Alt/Win (generic and left/right variants).
/// VI: Đúng cho các mã VK của Ctrl/Shift/Alt/Win (dạng chung và trái/phải).
pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// EN: Bit position for a modifier VK inside `ChordTracker::mods` (0..11).
/// VI: Vị trí bit cho một VK modifier trong `ChordTracker::mods` (0..11).
fn modifier_bit(vk: u32) -> Option<u16> {
    match vk {
        0x10 => Some(0),
        0x11 => Some(1),
        0x12 => Some(2),
        0x5B => Some(3),
        0x5C => Some(4),
        0xA0 => Some(5),
        0xA1 => Some(6),
        0xA2 => Some(7),
        0xA3 => Some(8),
        0xA4 => Some(9),
        0xA5 => Some(10),
        _ => None,
    }
}

/// EN: Callback-safe state machine for modifier-only hotkey detection inside the hook (R12).
/// VI: Máy trạng thái an toàn trong callback để dò hotkey chỉ modifier trong hook (R12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChordTracker {
    /// EN: Bitset of non-modifier VK codes currently held (4 × 64 bits, heap-free).
    /// VI: Bitset mã VK không phải modifier đang giữ (4 × 64 bit, không cấp phát heap).
    non_mod: [u64; 4],
    /// EN: Bits of modifier keys currently held; updated from hook events, no OS query (R12).
    /// VI: Bit phím modifier đang giữ; cập nhật từ sự kiện hook, không hỏi OS (R12).
    mods: u16,
    latched: bool,
}

impl ChordTracker {
    /// EN: Creates a fresh tracker (no keys held, not latched).
    /// VI: Tạo bộ theo dõi mới (không giữ phím, chưa chốt).
    pub const fn new() -> Self {
        Self {
            non_mod: [0; 4],
            mods: 0,
            latched: false,
        }
    }

    /// EN: Updates one key's held bit from a physical hook event; returns modifiers held now.
    /// VI: Cập nhật bit đang giữ của một phím từ sự kiện hook; trả các modifier đang giữ.
    fn note(&mut self, vk: u32, is_down: bool) {
        if let Some(bit) = modifier_bit(vk) {
            if is_down {
                self.mods |= 1 << bit;
            } else {
                self.mods &= !(1 << bit);
            }
            return;
        }
        let idx = (vk as usize) / 64;
        let bit = 1u64 << ((vk as usize) % 64);
        if idx < self.non_mod.len() {
            if is_down {
                self.non_mod[idx] |= bit;
            } else {
                self.non_mod[idx] &= !bit;
            }
        }
    }

    /// EN: Computes the currently held modifier set from tracked hook events.
    /// VI: Tính tập modifier đang giữ từ các sự kiện hook đã theo dõi.
    fn held(&self) -> Modifiers {
        let any = |mask: u16| self.mods & mask != 0;
        Modifiers {
            // EN: Ctrl: generic 0x11 (bit1), left 0xA2 (bit7), right 0xA3 (bit8).
            // VI: Ctrl: chung 0x11 (bit1), trái 0xA2 (bit7), phải 0xA3 (bit8).
            ctrl: any((1 << 1) | (1 << 7) | (1 << 8)),
            // EN: Shift: generic 0x10 (bit0), left 0xA0 (bit5), right 0xA1 (bit6).
            // VI: Shift: chung 0x10 (bit0), trái 0xA0 (bit5), phải 0xA1 (bit6).
            shift: any((1 << 0) | (1 << 5) | (1 << 6)),
            // EN: Alt: generic 0x12 (bit2), left 0xA4 (bit9), right 0xA5 (bit10).
            // VI: Alt: chung 0x12 (bit2), trái 0xA4 (bit9), phải 0xA5 (bit10).
            alt: any((1 << 2) | (1 << 9) | (1 << 10)),
            // EN: Win: left 0x5B (bit3), right 0x5C (bit4).
            // VI: Win: trái 0x5B (bit3), phải 0x5C (bit4).
            win: any((1 << 3) | (1 << 4)),
        }
    }

    /// EN: True when a non-modifier key is held (blocks the chord until released).
    /// VI: Đúng khi có phím không phải modifier đang giữ (chặn tổ hợp tới khi nhả).
    pub fn any_non_modifier(&self) -> bool {
        self.non_mod.iter().any(|&word| word != 0)
    }

    /// EN: Observes one hook event; returns true once when the exact chord completes while enabled.
    /// VI: Quan sát một sự kiện hook; trả true một lần khi tổ hợp khớp vừa đủ lúc được bật.
    pub fn observe(&mut self, vk: u32, is_down: bool, required: Modifiers, enabled: bool) -> bool {
        self.note(vk, is_down);
        if !enabled || !is_modifier_vk(vk) {
            return false;
        }
        if !required.any() {
            self.latched = false;
            return false;
        }
        if !required.exact_match(self.held()) {
            self.latched = false;
            return false;
        }
        if self.any_non_modifier() || self.latched {
            return false;
        }
        if is_down {
            self.latched = true;
            return true;
        }
        // EN: Exact set appeared without a fresh key-down; latch so repeats cannot fire.
        // VI: Tập khớp xuất hiện không do nhấn mới; chốt để phím lặp không bắn.
        self.latched = true;
        false
    }

    /// EN: Clears all tracked state.
    /// VI: Xoá toàn bộ trạng thái đang theo dõi.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// EN: Registers the fixed replay hotkey Ctrl+Shift+F12 for the tray window.
/// VI: Đăng ký hotkey replay cố định Ctrl+Shift+F12 cho cửa sổ tray.
pub fn register_replay(target: HWND) -> Result<(), WinError> {
    let mods = kbd::MOD_CONTROL | kbd::MOD_SHIFT | kbd::MOD_NOREPEAT;
    // SAFETY: EN — system hotkey with a fixed id, window belongs to this process.
    // SAFETY: VI — phím tắt hệ thống với id cố định, cửa sổ thuộc process này.
    unsafe { kbd::RegisterHotKey(Some(target), REPLAY_ID, mods, u32::from(kbd::VK_F12.0)) }
        .map_err(|_| WinError::NoHotkey)
}

/// EN: Unregisters the replay hotkey (best effort).
/// VI: Gỡ hotkey replay (best effort).
pub fn unregister_replay(target: HWND) {
    // SAFETY: EN — removes the fixed replay hotkey id from this process window.
    // SAFETY: VI — gỡ id hotkey replay cố định khỏi cửa sổ của process này.
    unsafe {
        let _ = kbd::UnregisterHotKey(Some(target), REPLAY_ID);
    }
}

/// Gỡ phím tắt (lỗi thì bỏ qua — không có gì để sửa).
pub fn unregister_for(target: HWND) {
    // SAFETY: EN — removes the fixed hotkey id if it was registered; a no-op is harmless.
    // SAFETY: VI — gỡ đúng id cố định đã đăng ký nếu có; gọi khi chưa đăng ký vẫn vô hại.
    unsafe {
        let _ = kbd::UnregisterHotKey(Some(target), ID);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::fn_params_excessive_bools)]
    fn chord(ctrl: bool, shift: bool, alt: bool, win: bool) -> Modifiers {
        Modifiers {
            ctrl,
            shift,
            alt,
            win,
        }
    }

    /// EN: G1 blank key is modifier-only; `register_for` succeeds without calling `RegisterHotKey`.
    /// VI: G1 phím trống là chỉ modifier; `register_for` thành công mà không gọi `RegisterHotKey`.
    #[test]
    fn g1_blank_key_is_modifier_only_and_registers_as_noop() {
        assert!(is_modifier_only(0));
        assert!(!is_modifier_only(0x20));
        assert!(register_for(HWND::default(), Modifiers::default(), 0).is_ok());
    }

    /// EN: Modifier-only chord fires once, rearms after release, and blocks extra/other keys.
    /// VI: Tổ hợp chỉ modifier bắn một lần, lên lại sau khi nhả, và chặn thừa phím/khác.
    #[test]
    fn g1_modifier_chord_fires_once_and_requires_exact_clear_press() {
        let required = chord(true, true, false, false);
        let mut tracker = ChordTracker::new();

        assert!(!tracker.observe(0xA2, true, required, true));
        assert!(tracker.observe(0xA0, true, required, true));
        // EN: Auto-repeat of the same chord must not fire again.
        // VI: Phím lặp của cùng tổ hợp không được bắn lại.
        assert!(!tracker.observe(0xA0, true, required, true));
        // EN: Releasing and pressing again rearms.
        // VI: Nhả rồi nhấn lại sẽ lên cò.
        assert!(!tracker.observe(0xA0, false, required, true));
        assert!(tracker.observe(0xA0, true, required, true));
        // EN: An extra modifier blocks the chord and resets the latch.
        // VI: Thừa modifier sẽ chặn tổ hợp và xoá chốt.
        assert!(!tracker.observe(0xA4, true, required, true));
        assert!(!tracker.observe(0xA4, false, required, true));
        assert!(!tracker.observe(0xA0, true, required, true));
        assert!(!tracker.observe(0xA0, false, required, true));
        assert!(tracker.observe(0xA0, true, required, true));

        // EN: A held non-modifier key blocks a fresh chord until pressed again.
        // VI: Phím không phải modifier đang giữ chặn tổ hợp mới tới khi nhấn lại.
        let mut blocked = ChordTracker::new();
        assert!(!blocked.observe(0x41, true, required, true));
        assert!(blocked.any_non_modifier());
        assert!(!blocked.observe(0xA2, true, required, true));
        assert!(!blocked.observe(0xA0, true, required, true));
        assert!(!blocked.observe(0x41, false, required, true));
        assert!(!blocked.any_non_modifier());
        assert!(!blocked.observe(0xA0, false, required, true));
        assert!(blocked.observe(0xA0, true, required, true));

        // EN: Disabled (key hotkey mode) never fires; empty required set never fires.
        // VI: Tắt (chế độ hotkey có phím) không bao giờ bắn; tập yêu cầu rỗng cũng không.
        let mut disabled = ChordTracker::new();
        assert!(!disabled.observe(0xA2, true, required, false));
        assert!(!disabled.observe(0xA0, true, required, false));
        let mut empty = ChordTracker::new();
        assert!(!empty.observe(0xA2, true, Modifiers::default(), true));
        assert!(!empty.observe(0xA0, true, Modifiers::default(), true));
    }

    /// EN: A lock/unlock reset clears keys whose key-up happened on the secure desktop.
    /// VI: Đặt lại sau khoá/mở khoá xoá phím có sự kiện nhả xảy ra trên màn hình khoá.
    #[test]
    fn g1_chord_tracker_reset_clears_keys_held_across_lock() {
        let required = chord(true, true, false, false);
        let mut tracker = ChordTracker::new();

        // EN: Win+L reaches the hook as two key-downs; the matching key-ups arrive on the lock desktop.
        // VI: Win+L đến hook dưới dạng hai lần nhấn; hai lần nhả tương ứng đến ở desktop màn hình khoá.
        assert!(!tracker.observe(0x5B, true, required, true));
        assert!(!tracker.observe(0x4C, true, required, true));
        assert!(!tracker.observe(0xA2, true, required, true));
        assert!(!tracker.observe(0xA0, true, required, true));

        tracker.reset();

        // EN: After the reset a fresh Ctrl+Shift chord fires again.
        // VI: Sau khi đặt lại, một tổ hợp Ctrl+Shift mới lại bắn.
        assert!(!tracker.observe(0xA2, true, required, true));
        assert!(tracker.observe(0xA0, true, required, true));
    }
}
