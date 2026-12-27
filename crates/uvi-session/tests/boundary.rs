//! Bien tu (docs/09 ca #14), che do V/E (R8, G1).

mod support;

use support::Editor;
use uvi_session::{Effect, Key, SessionState};

#[test]
fn docs09_14_space_ends_word() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    assert_eq!(ed.text, "trường");

    let fx = ed.key(Key::Char(' '));
    assert_eq!(fx, vec![Effect::Pass]);
    assert_eq!(ed.text, "trường ");
    assert_eq!(ed.st.live_len(), 0);
    assert_eq!(ed.st.live_text(), "");

    // Tu moi bat dau lai tu dau: khong dinh modifier cua tu truoc.
    ed.type_str("aa");
    assert_eq!(ed.text, "trường â");
}

#[test]
fn docs09_14_punctuation_ends_word() {
    for punct in ['.', ',', '!', '?', ';', ':', '-', ')'] {
        let mut ed = Editor::classic();
        ed.type_str("as");
        ed.key(Key::Char(punct));
        assert_eq!(ed.text, format!("á{punct}"));
        assert_eq!(ed.st.live_len(), 0, "dau cau {punct:?} phai ket thuc tu");
    }
}

#[test]
fn docs09_14_enter_tab_and_arrows_end_word() {
    for key in [
        Key::Enter,
        Key::Tab,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::ArrowUp,
        Key::ArrowDown,
        Key::Home,
        Key::End,
        Key::Other,
    ] {
        let mut ed = Editor::classic();
        ed.type_str("as");
        let fx = ed.key(key);
        assert_eq!(fx, vec![Effect::Pass], "{key:?} phai di qua");
        assert_eq!(ed.st.live_len(), 0, "{key:?} phai ket thuc tu");
    }
}

#[test]
fn docs09_14_digit_does_not_end_word() {
    let mut ed = Editor::classic();
    ed.type_str("a");
    ed.key(Key::Char('1'));
    ed.key(Key::Char('2'));
    assert_eq!(ed.st.live_len(), 3, "so nam trong tu chu khong ket thuc tu");
    assert_eq!(ed.text, "a12");
}

#[test]
fn r8_e_mode_passes_every_key() {
    let mut ed = Editor::classic();
    assert_eq!(ed.st.set_vn(false), Some(Effect::ModeChanged { vn: false }));

    for c in "vieejt".chars() {
        let fx = ed.key(Key::Char(c));
        assert_eq!(fx, vec![Effect::Pass], "E mode khong duoc an phim {c:?}");
    }
    assert_eq!(ed.text, "vieejt");
    assert_eq!(ed.st.live_len(), 0);

    // Ngay ca phim modifier cua Telex cung khong duoc xu ly.
    let fx = ed.key(Key::Char('w'));
    assert_eq!(fx, vec![Effect::Pass]);
    assert_eq!(ed.text, "vieejtw");
}

#[test]
fn r8_switch_to_e_clears_live_word() {
    let mut ed = Editor::classic();
    ed.type_str("truowng");
    assert_eq!(ed.text, "trương");

    ed.st.set_vn(false);
    assert_eq!(ed.st.live_len(), 0);
    assert_eq!(ed.st.live_text(), "");

    // Backspace sau do khong duoc sua vao tu vua go.
    let fx = ed.key(Key::Backspace);
    assert_eq!(fx, vec![Effect::Pass]);
    assert_eq!(ed.text, "trươn");
}

#[test]
fn g1_mode_changed_only_when_value_changes() {
    let mut st = SessionState::new();
    assert!(st.is_vn(), "khoi dong phai o V mode (docs/08 §3.4)");
    assert_eq!(st.set_vn(true), None);
    assert_eq!(st.set_vn(false), Some(Effect::ModeChanged { vn: false }));
    assert_eq!(st.set_vn(false), None);
    assert_eq!(st.set_vn(true), Some(Effect::ModeChanged { vn: true }));
}
