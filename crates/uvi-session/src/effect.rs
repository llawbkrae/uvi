//! Tac dong ra ngoai cua policy — ban than policy khong co side effect (R6).

use arrayvec::ArrayString;
use uvi_lang::render::MAX_OUT;

/// Mot quyet dinh cho mot phim.
///
/// EN: `Replace` is intentionally the large stack variant: output stays inline (no heap) and
/// EN: holds `MAX_OUT` bytes for up to `MAX_KEYS` Unicode keys in NFC or NFD.
/// VI: `Replace` cố ý là biến thể lớn trên stack: đầu ra nằm nội tuyến (không heap) và chứa
/// VI: `MAX_OUT` byte cho tối đa `MAX_KEYS` phím Unicode ở NFC hoặc NFD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Effect {
    /// An phim, khong gui gi them: man hinh khong doi.
    Eat,
    /// De phim di qua nguyen ven (`CallNextHookEx`).
    Pass,
    /// EN: Swallow the key; delete `backspaces` code points, then type `text`.
    /// VI: Nuốt phím; xoá `backspaces` code point rồi gõ `text`.
    ///
    /// EN: The unit is a code point, not a byte. Deleting one visible NFD character (D17)
    /// can require several backspaces because a Compound character is 2–3 code points.
    /// VI: Đơn vị là code point, không phải byte. Xoá một ký tự hiển thị NFD (D17)
    /// có thể cần nhiều backspace vì ký tự Compound gồm 2–3 code point.
    Replace {
        backspaces: u16,
        text: ArrayString<MAX_OUT>,
    },
    /// Che do V/E vua doi (G1).
    ModeChanged { vn: bool },
}

/// Tinh `Replace` toi thieu de bien `old` (dang hien) thanh `new`.
///
/// Chi xoa phan duoi khac nhau — giu nguyen tien to chung, nho vay khong nhay con tro
/// va khong lam hong undo stack cua app nhieu hon can thiet.
pub(crate) fn diff(old: &str, new: &str) -> Option<Effect> {
    let common = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let backspaces = old.chars().count() - common;

    let mut text: ArrayString<MAX_OUT> = ArrayString::new();
    for c in new.chars().skip(common) {
        text.try_push(c).ok();
    }

    if backspaces == 0 && text.is_empty() {
        None
    } else {
        Some(Effect::Replace {
            backspaces: u16::try_from(backspaces).unwrap_or(u16::MAX),
            text,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replace(backspaces: u16, text: &str) -> Effect {
        Effect::Replace {
            backspaces,
            text: ArrayString::from(text).expect("vua cap"),
        }
    }

    #[test]
    fn keeps_common_prefix() {
        assert_eq!(diff("trường", "trương"), Some(replace(3, "ơng")));
    }

    #[test]
    fn nothing_to_do_when_equal() {
        assert_eq!(diff("việt", "việt"), None);
        assert_eq!(diff("", ""), None);
    }

    #[test]
    fn plain_append_sends_no_backspace() {
        assert_eq!(diff("truơ", "truơn"), Some(replace(0, "n")));
        assert_eq!(diff("", "a"), Some(replace(0, "a")));
    }

    #[test]
    fn deleting_everything_sends_only_backspaces() {
        assert_eq!(diff("việt", ""), Some(replace(4, "")));
    }

    #[test]
    fn compound_change_replaces_from_the_mark_to_the_end() {
        // NFD cua "ê" la e + U+0302. Doi sang "ệ" phai xoa tu dau mu tro di:
        // Backspace chi xoa ve phia truoc con tro, nen khong the "giu lai duoi" —
        // phan duoi chuoi luon bi go lai.
        assert_eq!(
            diff("vie\u{0302}t", "vie\u{0323}\u{0302}t"),
            Some(replace(2, "\u{0323}\u{0302}t"))
        );
    }
}
