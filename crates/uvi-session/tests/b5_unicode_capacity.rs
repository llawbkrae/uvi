//! B5: V mode keeps 32 alphanumeric Unicode keys (3-byte and 4-byte UTF-8) without losing keys.

mod support;

use support::Editor;
use unicode_normalization::UnicodeNormalization;
use uvi_lang::{MAX_KEYS, RenderCfg, Style};
use uvi_session::Key;

fn cfg(compound: bool) -> RenderCfg {
    RenderCfg {
        style: Style::Classic,
        compound,
    }
}

#[test]
fn b5_v_mode_keeps_32_three_byte_chars_in_nfc() {
    let mut ed = Editor::new(cfg(false));
    for i in 1..=MAX_KEYS {
        ed.key(Key::Char('ệ'));
        assert_eq!(ed.st.live_len(), i);
        assert_eq!(ed.st.live_text().chars().count(), i);
        assert_eq!(ed.text.chars().count(), i);
    }
    let expected = "ệ".repeat(MAX_KEYS);
    assert_eq!(ed.text, expected);
    assert_eq!(ed.st.live_text(), expected);
    assert_eq!(ed.st.live_len(), MAX_KEYS);
}

#[test]
fn b5_v_mode_keeps_32_three_byte_chars_in_compound() {
    let mut ed = Editor::new(cfg(true));
    let unit = "e\u{0323}\u{0302}";
    for i in 1..=MAX_KEYS {
        ed.key(Key::Char('ệ'));
        assert_eq!(ed.st.live_len(), i);
        assert_eq!(ed.st.live_text(), unit.repeat(i));
        assert_eq!(ed.text, unit.repeat(i));
        assert_eq!(ed.text.chars().count(), i * 3);
    }
    let expected = unit.repeat(MAX_KEYS);
    assert_eq!(ed.text, expected);
    assert_eq!(ed.text.len(), MAX_KEYS * 5);
    let nfc: String = ed.text.nfc().collect();
    assert_eq!(nfc, "ệ".repeat(MAX_KEYS));
}

#[test]
fn b5_v_mode_keeps_32_four_byte_alphanumeric_chars() {
    let text = "𐐨".repeat(MAX_KEYS);
    assert!(
        text.chars()
            .all(|c| c.is_alphanumeric() && c.len_utf8() == 4)
    );
    for compound in [false, true] {
        let mut ed = Editor::new(cfg(compound));
        for i in 1..=MAX_KEYS {
            ed.key(Key::Char('𐐨'));
            assert_eq!(ed.st.live_len(), i, "compound={compound}");
            assert_eq!(ed.st.live_text(), "𐐨".repeat(i), "compound={compound}");
            assert_eq!(ed.text, "𐐨".repeat(i), "compound={compound}");
        }
        assert_eq!(ed.text, text, "compound={compound}");
        assert_eq!(ed.text.len(), MAX_KEYS * 4);
    }
}

#[test]
fn b5_session_holds_max_keys_then_rolls_over() {
    let mut ed = Editor::new(cfg(false));
    for i in 1..=MAX_KEYS {
        ed.key(Key::Char('ệ'));
        assert_eq!(ed.st.live_len(), i);
        assert_eq!(ed.st.live_text(), "ệ".repeat(i));
    }
    assert_eq!(ed.text, "ệ".repeat(MAX_KEYS));

    ed.key(Key::Char('ệ'));
    assert_eq!(ed.st.live_len(), 1, "33rd key starts a fresh buffer");
    assert_eq!(ed.st.live_text(), "ệ");
    assert_eq!(ed.text, "ệ".repeat(MAX_KEYS + 1));
}
