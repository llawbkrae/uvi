//! Mo lai tu da commit khi Backspace (docs/09 ca #15) va cac gioi han cua no.

mod support;

use support::Editor;
use uvi_session::{Effect, Key, MAX_GAP};

#[test]
fn docs09_15_backspace_reaches_committed_word() {
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    assert_eq!(ed.text, "trường");

    ed.key(Key::Char(' '));
    assert_eq!(ed.text, "trường ");

    // Backspace thu nhat: app xoa khoang trang, engine chua cham vao tu.
    let fx = ed.key(Key::Backspace);
    assert_eq!(fx, vec![Effect::Pass]);
    assert_eq!(ed.text, "trường");

    // EN: Second Backspace deletes the last visible character `g`, keeping the tone.
    // VI: Backspace thứ hai xoá ký tự hiển thị cuối `g`, giữ nguyên dấu huyền.
    let fx = ed.key(Key::Backspace);
    match fx.as_slice() {
        [Effect::Replace { backspaces, text }] => {
            assert_eq!(*backspaces, 1, "chi xoa dung ky tu cuoi");
            assert!(text.is_empty(), "khong go lai gi");
        }
        other => panic!("phai la Replace, nhan duoc {other:?}"),
    }
    assert_eq!(ed.text, "trườn");
    assert_eq!(ed.st.live_len(), 7);
    assert_eq!(ed.st.live_text(), "trườn");

    // EN: D19 keeps the remainder editable when dropping a raw key reproduces it.
    // VI: D19 giữ phần còn lại soạn tiếp được khi bỏ một phím thô tạo ra đúng nó.
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "trườ");
    assert_eq!(ed.st.live_len(), 6);
    assert_eq!(ed.st.live_text(), "trườ");
}

#[test]
fn docs09_15_history_survives_one_space_only_as_far_as_gap() {
    let mut ed = Editor::classic();
    ed.type_str("as"); // "á"
    ed.key(Key::Char(' '));
    ed.key(Key::Char(' '));

    // Hai khoang trang: hai lan Backspace chi xoa khoang trang.
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text, "á");

    // EN: Third press reaches the committed word and deletes the whole visible character `á`.
    // VI: Lần thứ ba chạm từ đã chốt và xoá trọn ký tự hiển thị `á`.
    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text, "");
}

#[test]
fn docs09_15_arrow_keeps_known_word_editable() {
    let mut ed = Editor::classic();
    ed.type_str("as");
    ed.key(Key::Char(' '));
    ed.key(Key::Backspace); // xoa khoang trang, tu da sat con tro
    ed.key(Key::ArrowLeft); // con tro vao trong tu nhung van trong vung da biet
    ed.key(Key::ArrowRight); // tro lai cuoi tu

    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text, "");
}

#[test]
fn docs09_15_enter_drops_history() {
    let mut ed = Editor::classic();
    ed.type_str("as");
    ed.key(Key::Enter);
    ed.key(Key::Backspace); // xoa newline
    let fx = ed.key(Key::Backspace);
    assert_eq!(fx, vec![Effect::Pass]);
}

#[test]
fn docs09_15_gap_cap_drops_history() {
    let mut ed = Editor::classic();
    ed.type_str("as");
    for _ in 0..=uvi_session::MAX_GAP {
        ed.key(Key::Char(' '));
    }
    // Xoa het khoang trang: neu lich su con thi lan thu 10 se mo lai tu ("a" thay vi "").
    for _ in 0..=uvi_session::MAX_GAP {
        assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    }
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(
        ed.text, "",
        "lich su da bi bo vi con tro di qua {MAX_GAP} ky tu"
    );
}

#[test]
fn backspace_after_space_reopens_committed_word_for_tone() {
    let mut ed = Editor::classic();
    ed.type_str("lai");
    assert_eq!(ed.key(Key::Char(' ')), vec![Effect::Pass]);
    assert_eq!(ed.text, "lai ");

    // EN: Removing the terminator reopens `lai` so `j` becomes its tone key.
    // VI: Xoá dấu kết thúc mở lại `lai` để `j` trở thành phím dấu của từ.
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text, "lai");
    assert_eq!(ed.st.live_len(), 3);
    assert_eq!(ed.st.live_text(), "lai");

    ed.key(Key::Char('j'));
    assert_eq!(ed.text, "lại");
}

#[test]
fn committed_word_reopens_only_after_its_last_delimiter_is_removed() {
    let mut spaced = Editor::classic();
    spaced.type_str("lai");
    spaced.key(Key::Char(' '));
    spaced.key(Key::Char('j'));
    assert_eq!(spaced.text, "lai j", "dau cach con do thi j la tu moi");

    let mut two_spaces = Editor::classic();
    two_spaces.type_str("lai");
    two_spaces.key(Key::Char(' '));
    two_spaces.key(Key::Char(' '));
    assert_eq!(two_spaces.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(two_spaces.text, "lai ");
    assert_eq!(two_spaces.st.live_len(), 0);
    assert_eq!(two_spaces.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(two_spaces.text, "lai");
    assert_eq!(two_spaces.st.live_len(), 3);
    two_spaces.key(Key::Char('j'));
    assert_eq!(two_spaces.text, "lại");

    for punct in ['.', ',', '!', '?', ';', ':', '-', ')'] {
        let mut ed = Editor::classic();
        ed.type_str("lai");
        ed.key(Key::Char(punct));
        assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
        assert_eq!(ed.text, "lai", "dau cau {punct:?}");
        assert_eq!(ed.st.live_len(), 3, "dau cau {punct:?}");
        ed.key(Key::Char('j'));
        assert_eq!(ed.text, "lại", "dau cau {punct:?}");
    }
}

#[test]
fn reopened_word_still_deletes_one_visible_char_per_backspace() {
    let mut ed = Editor::classic();
    ed.type_str("lai");
    ed.key(Key::Char(' '));
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text, "lai");

    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text, "la");
    assert_eq!(ed.st.live_len(), 2);
    assert_eq!(ed.st.live_text(), "la");

    ed.key(Key::Backspace);
    assert_eq!(ed.text, "l");
    assert_eq!(ed.st.live_len(), 1);
    assert_eq!(ed.st.live_text(), "l");
    ed.key(Key::Backspace);
    assert_eq!(ed.text, "");
    assert_eq!(ed.st.live_len(), 0);
    assert_eq!(ed.st.live_text(), "");
}

#[test]
fn reopened_word_keeps_frozen_prefix_outside_composition() {
    // EN: `trư` is frozen after Backspace; only the fresh `a` suffix reopens after commit.
    // VI: `trư` bị đóng băng sau Backspace; chỉ hậu tố `a` mới mở lại sau khi chốt.
    let mut ed = Editor::classic();
    ed.type_str("truowngf");
    for _ in 0..3 {
        ed.key(Key::Backspace);
    }
    assert_eq!(ed.text, "trư");
    ed.type_str("a");
    assert_eq!(ed.text, "trưa");

    ed.key(Key::Char(' '));
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text, "trưa");
    assert_eq!(ed.st.live_len(), 1);
    assert_eq!(ed.st.live_text(), "a");
    ed.key(Key::Char('j'));
    assert_eq!(ed.text, "trưạ");
}

#[test]
fn backspace_with_nothing_pending_passes() {
    let mut ed = Editor::classic();
    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text, "");
}
