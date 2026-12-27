//! Property test bat buoc cua P2, chay tren harness khong can Win32.

mod support;

use support::Editor;
use unicode_normalization::UnicodeNormalization;
use uvi_lang::{RenderCfg, Style};
use uvi_session::{Effect, Key, KeyEvent};

const WORDS: &[&str] = &[
    "vieejt", "dduowngf", "truowngf", "nghieeng", "hoas", "quar", "gif", "khuuyu", "aww", "ass",
    "ddd", "uo", "uow", "a", "z",
];

#[test]
fn d17_backspace_removes_last_display_char() {
    for word in WORDS {
        let mut ed = Editor::classic();
        ed.type_str(word);
        let mut expected = ed.text.clone();
        while !expected.is_empty() {
            expected.pop();
            ed.key(Key::Backspace);
            assert_eq!(ed.text, expected, "{word}: xoa ky tu hien thi cuoi");
            assert!(
                ed.text.ends_with(ed.st.live_text()),
                "{word}: shadow {:?} phai la duoi cua {:?}",
                ed.st.live_text(),
                ed.text
            );
        }
        assert_eq!(ed.text, "");
        assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    }
}

#[test]
fn d17_compound_backspace_removes_whole_visible_char() {
    for word in WORDS {
        let mut ed = Editor::new(RenderCfg {
            style: Style::Classic,
            compound: true,
        });
        ed.type_str(word);
        let full_nfc: String = ed.text.nfc().collect();
        let mut expected_nfc = full_nfc.clone();
        while !expected_nfc.is_empty() {
            expected_nfc.pop();
            ed.key(Key::Backspace);
            let got_nfc: String = ed.text.nfc().collect();
            assert_eq!(
                got_nfc, expected_nfc,
                "{word}: compound xoa tron ky tu hien thi"
            );
            assert!(ed.text.ends_with(ed.st.live_text()));
        }
        assert_eq!(ed.text, "");
        assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    }
}

#[test]
fn d17_compound_history_backspace_removes_whole_visible_char() {
    for word in ["truowngf", "vieejt", "dduowngf"] {
        let mut ed = Editor::new(RenderCfg {
            style: Style::Classic,
            compound: true,
        });
        ed.type_str(word);
        ed.key(Key::Char(' '));
        assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);

        let mut expected_nfc: String = ed.text.nfc().collect();
        while !expected_nfc.is_empty() {
            expected_nfc.pop();
            ed.key(Key::Backspace);
            let got_nfc: String = ed.text.nfc().collect();
            assert_eq!(
                got_nfc, expected_nfc,
                "{word}: lich su compound xoa tron ky tu"
            );
            assert!(ed.text.ends_with(ed.st.live_text()));
        }
        assert_eq!(ed.text, "");
        assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    }
}

#[test]
fn live_shadow_is_always_a_suffix_of_the_editor() {
    for word in WORDS {
        let mut ed = Editor::classic();
        for c in word.chars() {
            ed.key(Key::Char(c));
            assert!(
                ed.text.ends_with(ed.st.live_text()),
                "{word}: shadow {:?} khong phai duoi cua {:?}",
                ed.st.live_text(),
                ed.text
            );
        }
    }
}

#[test]
fn boundary_commit_never_changes_what_is_on_screen() {
    for word in WORDS {
        let mut ed = Editor::classic();
        ed.type_str(word);
        let before = ed.text.clone();
        let fx = ed.key(Key::Char(' '));
        assert_eq!(fx, vec![Effect::Pass]);
        assert_eq!(ed.text, format!("{before} "));
    }
}

#[test]
fn escape_is_pass_through_not_cancel() {
    // docs/08 §3.1: G2 (Esc huy tu) da bi cat — Esc chi ket thuc tu.
    let mut ed = Editor::classic();
    ed.type_str("ab");
    assert_eq!(ed.key(Key::Other), vec![Effect::Pass]);
    ed.type_str("c");
    assert_eq!(ed.text, "abc");
}

#[test]
fn compound_and_unicode_round_trip_to_the_same_keys() {
    // Cung mot chuoi phim, hai bang ma: chu hien ra khac nhau ve byte,
    // nhung neu gop NFD ve NFC thi phai ra cung mot tu.
    for word in WORDS {
        let mut nfc = Editor::new(RenderCfg::default());
        nfc.type_str(word);
        let mut nfd = Editor::new(RenderCfg {
            style: Style::Classic,
            compound: true,
        });
        nfd.type_str(word);

        let composed: String = nfd.text.nfc().collect();
        assert_eq!(composed, nfc.text, "{word}: NFC/NFD phai cung mot tu");
    }
}

#[test]
fn key_up_is_never_eaten() {
    for key in [
        Key::Char('a'),
        Key::Backspace,
        Key::Enter,
        Key::Tab,
        Key::Other,
    ] {
        let mut ed = Editor::classic();
        let fx = ed.event(KeyEvent::up(key));
        assert_eq!(fx, vec![Effect::Pass], "{key:?} nha phim phai di qua");
    }
}
