//! Hanh vi go co ban: chu hien ra dung, va moi phim chi sinh mot tac dong.

mod support;

use support::Editor;
use uvi_lang::{RenderCfg, Style};
use uvi_session::{Effect, Key};

#[test]
fn a3_telex_word_appears_in_editor() {
    let mut ed = Editor::classic();
    ed.type_str("vieejt");
    assert_eq!(ed.text, "việt");
}

#[test]
fn a3_dd_w_and_tone_combine() {
    let mut ed = Editor::classic();
    ed.type_str("dduowngf");
    assert_eq!(ed.text, "đường");
}

#[test]
fn a3_modifier_cancel_is_visible() {
    let mut ed = Editor::classic();
    ed.type_str("ass");
    assert_eq!(ed.text, "as");
}

#[test]
fn a6_style_comes_from_context() {
    let mut classic = Editor::classic();
    classic.type_str("hoas");
    assert_eq!(classic.text, "hóa");

    let mut modern = Editor::new(RenderCfg {
        style: Style::Modern,
        compound: false,
    });
    modern.type_str("hoas");
    assert_eq!(modern.text, "hoá");
}

#[test]
fn b4_compound_writes_nfd() {
    let mut ed = Editor::new(RenderCfg {
        style: Style::Classic,
        compound: true,
    });
    ed.type_str("vieejt");
    assert_eq!(ed.text, "vie\u{0323}\u{0302}t");
}

#[test]
fn case20_typing_uppercase_word() {
    let mut ed = Editor::classic();
    ed.type_str("Truowngf");
    assert_eq!(ed.text, "Trường");
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "Trườn");

    let mut caps = Editor::classic();
    caps.type_str("TRUOWNGF");
    assert_eq!(caps.text, "TRƯỜNG");
}

#[test]
fn d17_backspace_deletes_one_display_char() {
    // EN: Backspace removes the last visible character even when the tone key was typed last.
    // VI: Backspace xoá ký tự hiển thị cuối, kể cả khi phím dấu được gõ sau cùng.
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    assert_eq!(ed.text, "trường");
    for expected in ["trườn", "trườ", "trư", "tr", "t", ""] {
        ed.key(Key::Backspace);
        assert_eq!(ed.text, expected);
        assert!(ed.text.ends_with(ed.st.live_text()));
    }

    let mut viet = Editor::classic();
    viet.type_str("vieejt");
    assert_eq!(viet.text, "việt");
    for expected in ["việ", "vi", "v", ""] {
        viet.key(Key::Backspace);
        assert_eq!(viet.text, expected);
    }

    let mut duong = Editor::classic();
    duong.type_str("dduowngf");
    assert_eq!(duong.text, "đường");
    for expected in ["đườn", "đườ", "đư", "đ", ""] {
        duong.key(Key::Backspace);
        assert_eq!(duong.text, expected);
    }
}

#[test]
fn d17_backspace_allows_retyping_full_accented_char_from_scratch() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    for _ in 0..3 {
        ed.key(Key::Backspace);
    }
    assert_eq!(ed.text, "trư");
    ed.type_str("owf");
    assert_eq!(ed.text, "trườ");
    ed.type_str("ng");
    assert_eq!(ed.text, "trường");

    let mut viet = Editor::classic();
    viet.type_str("vieejt");
    viet.key(Key::Backspace);
    viet.key(Key::Backspace);
    assert_eq!(viet.text, "vi");
    viet.type_str("eej");
    assert_eq!(viet.text, "việ");
    viet.type_str("t");
    assert_eq!(viet.text, "việt");
}

#[test]
fn d17_frozen_prefix_does_not_accept_lone_mark_key() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    for _ in 0..3 {
        ed.key(Key::Backspace);
    }
    assert_eq!(ed.text, "trư");
    ed.key(Key::Char('f'));
    assert_eq!(ed.text, "trưf");
}

#[test]
fn d18_backspace_reopens_recoverable_raw_prefix_for_tone() {
    let mut ed = Editor::classic();
    ed.type_str("hair");
    assert_eq!(ed.text, "hải");
    ed.key(Key::Char('r'));
    assert_eq!(ed.text, "hair");

    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text, "hai");
    assert_eq!(ed.st.live_len(), 3);
    assert_eq!(ed.st.live_text(), "hai");

    ed.key(Key::Char('r'));
    assert_eq!(ed.text, "hải");
}

#[test]
fn d18_reopens_only_active_suffix_before_frozen_prefix() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    for _ in 0..3 {
        ed.key(Key::Backspace);
    }
    assert_eq!(ed.text, "trư");
    ed.type_str("ng");
    assert_eq!(ed.text, "trưng");

    ed.key(Key::Backspace);
    assert_eq!(ed.text, "trưn");
    assert_eq!(ed.st.live_len(), 1);
    assert_eq!(ed.st.live_text(), "n");
    ed.type_str("g");
    assert_eq!(ed.text, "trưng");
}

#[test]
fn d19_backspace_drops_interior_raw_key_before_tone() {
    let mut ed = Editor::classic();
    ed.type_str("hinhf");
    assert_eq!(ed.text, "hình");

    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text, "hìn");
    assert_eq!(ed.st.live_len(), 4);
    assert_eq!(ed.st.live_text(), "hìn");

    ed.key(Key::Char('f'));
    assert_eq!(ed.text, "hinf");
}

#[test]
fn d19_backspace_drops_coda_before_tone_and_reopens() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "trườn");
    assert_eq!(ed.st.live_len(), 7);
    assert_eq!(ed.st.live_text(), "trườn");
    ed.key(Key::Char('f'));
    assert_eq!(ed.text, "trươnf");
}

#[test]
fn d19_unrecoverable_remainder_stays_frozen() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    for _ in 0..3 {
        ed.key(Key::Backspace);
    }
    assert_eq!(ed.text, "trư");
    assert_eq!(ed.st.live_len(), 0);
    assert_eq!(ed.st.live_text(), "");
    ed.type_str("f");
    assert_eq!(ed.text, "trưf");
}

#[test]
fn d17_backspace_combines_frozen_prefix_with_new_suffix() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    for _ in 0..3 {
        ed.key(Key::Backspace);
    }
    assert_eq!(ed.text, "trư");

    ed.type_str("ng");
    assert_eq!(ed.text, "trưng");
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "trưn");
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "trư");
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "tr");
}

#[test]
fn key_up_never_touches_state() {
    let mut ed = Editor::classic();
    ed.type_str("vi");
    let before = ed.st.live_len();
    let fx = ed.event(uvi_session::KeyEvent::up(Key::Char('e')));
    assert_eq!(fx, vec![Effect::Pass]);
    assert_eq!(ed.st.live_len(), before);
    assert_eq!(ed.text, "vi");
}

#[test]
fn one_display_effect_per_key() {
    for c in "dduowngf".chars() {
        let mut ed = Editor::classic();
        ed.type_str("truo");
        let fx = ed.key(Key::Char(c));
        assert_eq!(fx.len(), 1, "phim {c:?} phai tra dung mot Effect");
    }
}
