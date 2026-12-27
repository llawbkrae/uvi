//! B5: V mode keeps 32 alphanumeric Unicode keys (3-byte and 4-byte UTF-8) in NFC and NFD.

use unicode_normalization::UnicodeNormalization;
use uvi_lang::render::MAX_OUT;
use uvi_lang::telex::MAX_BASE;
use uvi_lang::{MAX_KEYS, RenderCfg, Style, TypedKey, TypedWord, words_from_keys};

fn cfg(compound: bool) -> RenderCfg {
    RenderCfg {
        style: Style::Classic,
        compound,
    }
}

fn typed(text: &str) -> TypedWord {
    let mut word = TypedWord::new();
    for ch in text.chars() {
        assert!(
            word.push(TypedKey::plain(ch)),
            "TypedWord must accept key {ch:?}"
        );
    }
    word
}

#[test]
fn b5_32_three_byte_chars_render_full_nfc_and_nfd() {
    let text = "ệ".repeat(MAX_KEYS);
    assert_eq!(text.chars().count(), MAX_KEYS);
    assert!(
        text.chars()
            .all(|c| c.is_alphanumeric() && c.len_utf8() == 3)
    );
    let keys: Vec<char> = text.chars().collect();

    let nfc = words_from_keys(&keys, cfg(false));
    assert_eq!(nfc.as_str(), text);
    assert_eq!(nfc.chars().count(), MAX_KEYS);
    assert_eq!(nfc.len(), MAX_KEYS * 3);

    let nfd = words_from_keys(&keys, cfg(true));
    let expected_nfd = "e\u{0323}\u{0302}".repeat(MAX_KEYS);
    assert_eq!(nfd.as_str(), expected_nfd);
    assert_eq!(nfd.chars().count(), MAX_KEYS * 3);
    assert_eq!(nfd.len(), MAX_KEYS * 5);
    let roundtrip: String = nfd.as_str().nfc().collect();
    assert_eq!(roundtrip, text);

    let word = typed(&text);
    assert_eq!(word.render(cfg(false)).as_str(), text);
    assert_eq!(word.render(cfg(true)).as_str(), expected_nfd);
}

#[test]
fn b5_32_four_byte_alphanumeric_chars_render_full_nfc_and_nfd() {
    let text = "𐐨".repeat(MAX_KEYS);
    assert_eq!(text.chars().count(), MAX_KEYS);
    assert!(
        text.chars()
            .all(|c| c.is_alphanumeric() && c.len_utf8() == 4)
    );
    let keys: Vec<char> = text.chars().collect();

    for compound in [false, true] {
        let out = words_from_keys(&keys, cfg(compound));
        assert_eq!(out.as_str(), text, "compound={compound}");
        assert_eq!(out.chars().count(), MAX_KEYS);
        assert_eq!(out.len(), MAX_KEYS * 4);
        let roundtrip: String = out.as_str().nfc().collect();
        assert_eq!(roundtrip, text);
    }

    let word = typed(&text);
    assert_eq!(word.render(cfg(false)).as_str(), text);
    assert_eq!(word.render(cfg(true)).as_str(), text);
}

#[test]
fn b5_capacity_constants_and_push_limit() {
    assert_eq!(MAX_KEYS, 32);
    assert_eq!(MAX_BASE, MAX_KEYS * 4);
    assert_eq!(MAX_OUT, MAX_KEYS * 12);

    let mut word = TypedWord::new();
    for _ in 0..MAX_KEYS {
        assert!(word.push(TypedKey::plain('ệ')));
    }
    assert_eq!(word.len(), MAX_KEYS);
    assert!(!word.push(TypedKey::plain('ệ')));
}
