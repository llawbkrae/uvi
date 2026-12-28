//! EN: Keyboard word walk — ArrowLeft/Right span recent words; at a word end tone keys can edit it.
//! VI: Đi bộ giữa các từ bằng bàn phím — ArrowLeft/Right đi qua từ gần đây; ở cuối từ phím dấu sửa được từ.

use uvi_lang::RenderCfg;
use uvi_session::{Context, Effect, Key, KeyEvent, SessionState, on_key};

/// EN: A tiny editor with a real caret so `ArrowLeft` can move into committed text.
/// VI: Trình soạn thảo nhỏ có con trỏ thật để `ArrowLeft` có thể đi vào văn bản đã chốt.
struct CaretEditor {
    chars: Vec<char>,
    pos: usize,
    st: SessionState,
    ctx: Context,
}

impl CaretEditor {
    fn new() -> Self {
        Self::with_cfg(RenderCfg::default())
    }

    fn with_cfg(cfg: RenderCfg) -> Self {
        Self {
            chars: Vec::new(),
            pos: 0,
            st: SessionState::new(),
            ctx: Context::new(cfg),
        }
    }

    fn text(&self) -> String {
        self.chars.iter().collect()
    }

    fn key(&mut self, key: Key) -> Vec<Effect> {
        let ev = KeyEvent::down(key);
        let fx: Vec<Effect> = on_key(&mut self.st, ev, &self.ctx).into_vec();
        for effect in &fx {
            self.apply(ev.key, effect);
        }
        fx
    }

    fn type_str(&mut self, s: &str) {
        for c in s.chars() {
            self.key(Key::Char(c));
        }
    }

    fn apply(&mut self, key: Key, effect: &Effect) {
        match effect {
            Effect::Pass => match key {
                Key::Char(c) => {
                    self.chars.insert(self.pos, c);
                    self.pos += 1;
                }
                Key::Backspace => {
                    if self.pos > 0 {
                        self.pos -= 1;
                        self.chars.remove(self.pos);
                    }
                }
                Key::ArrowLeft => self.pos = self.pos.saturating_sub(1),
                Key::ArrowRight => self.pos = (self.pos + 1).min(self.chars.len()),
                _ => {}
            },
            Effect::Replace { backspaces, text } => {
                for _ in 0..*backspaces {
                    if self.pos > 0 {
                        self.pos -= 1;
                        self.chars.remove(self.pos);
                    }
                }
                for c in text.chars() {
                    self.chars.insert(self.pos, c);
                    self.pos += 1;
                }
            }
            Effect::Eat | Effect::ModeChanged { .. } => {}
        }
    }
}

#[test]
fn d21_arrow_left_across_space_then_backspace_reopens_tone() {
    let mut ed = CaretEditor::new();
    ed.type_str("hinhf");
    assert_eq!(ed.text(), "hình");
    ed.type_str("f");
    assert_eq!(ed.text(), "hinhf");
    ed.type_str(" ");
    assert_eq!(ed.text(), "hinhf ");

    assert_eq!(ed.key(Key::ArrowLeft), vec![Effect::Pass]);
    assert_eq!(ed.pos, 5, "con tro phai o sau f, truoc dau cach");

    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text(), "hinh ");
    assert_eq!(ed.pos, 4);

    ed.type_str("f");
    assert_eq!(ed.text(), "hình ");
    assert_eq!(ed.pos, 4);
}

#[test]
fn d21_arrow_left_multi_words_retone() {
    let mut ed = CaretEditor::new();
    ed.type_str("hinhf hocj ");
    assert_eq!(ed.text(), "hình học ");

    for _ in 0..5 {
        assert_eq!(ed.key(Key::ArrowLeft), vec![Effect::Pass]);
    }
    assert_eq!(ed.pos, 4, "con tro o cuoi tu hinh");

    ed.type_str("s");
    assert_eq!(ed.text(), "hính học ");
    assert_eq!(ed.pos, 4);
}

#[test]
fn d21_arrow_right_returns_to_earlier_word_end() {
    let mut ed = CaretEditor::new();
    ed.type_str("hinhf hocj ");
    for _ in 0..5 {
        ed.key(Key::ArrowLeft);
    }
    ed.key(Key::ArrowLeft); // di vao trong tu hinh
    assert_eq!(ed.pos, 3);
    assert_eq!(ed.key(Key::ArrowRight), vec![Effect::Pass]);
    assert_eq!(ed.pos, 4);

    ed.type_str("s");
    assert_eq!(ed.text(), "hính học ");
}

#[test]
fn d21_arrow_left_backspace_at_earlier_word_end() {
    let mut ed = CaretEditor::new();
    ed.type_str("hinhf hocj ");
    for _ in 0..5 {
        ed.key(Key::ArrowLeft);
    }
    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text(), "hìn học ");
}

#[test]
fn d21_forget_history_prevents_old_word_edit() {
    let mut ed = CaretEditor::new();
    ed.type_str("hinhf hocj ");
    for _ in 0..5 {
        ed.key(Key::ArrowLeft);
    }
    ed.st.forget_history();
    ed.type_str("s");
    assert_eq!(ed.text(), "hìnhs học ");
    assert_eq!(ed.st.live_len(), 1);
}

#[test]
fn d21_backspace_crosses_two_entry_boundaries() {
    let mut ed = CaretEditor::new();
    ed.type_str("as as ");
    assert_eq!(ed.text(), "á á ");

    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text(), "á á");
    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text(), "á ");

    assert_eq!(ed.key(Key::Backspace), vec![Effect::Pass]);
    assert_eq!(ed.text(), "á");
    let fx = ed.key(Key::Backspace);
    assert!(matches!(
        fx.as_slice(),
        [Effect::Replace { backspaces: 1, text }] if text.is_empty()
    ));
    assert_eq!(ed.text(), "");
}

#[test]
fn d21_arrow_left_beyond_oldest_stops_editing() {
    let mut ed = CaretEditor::new();
    ed.type_str("as ");
    for _ in 0..3 {
        assert_eq!(ed.key(Key::ArrowLeft), vec![Effect::Pass]);
    }
    assert_eq!(ed.pos, 0);
    ed.type_str("s");
    assert_eq!(ed.text(), "sá ");
    assert_eq!(ed.st.live_len(), 1);
    assert_eq!(ed.st.live_text(), "s");
}

#[test]
fn d21_backspace_inside_word_leaves_native_delete() {
    let mut ed = CaretEditor::new();
    ed.type_str("hinhf ");
    ed.key(Key::ArrowLeft); // cuoi tu
    ed.key(Key::ArrowLeft); // trong tu
    assert_eq!(ed.pos, 3);
    let fx = ed.key(Key::Backspace);
    assert_eq!(fx, vec![Effect::Pass]);
    assert_eq!(ed.text(), "hìh ");
    assert_eq!(ed.st.live_len(), 0);
}

#[test]
fn d21_compound_nfd_word_end_retone() {
    let mut ed = CaretEditor::with_cfg(RenderCfg {
        compound: true,
        ..RenderCfg::default()
    });
    ed.type_str("hinhf ");
    assert_eq!(ed.text(), "hi\u{0300}nh ");
    assert_eq!(ed.key(Key::ArrowLeft), vec![Effect::Pass]);
    ed.type_str("s");
    assert_eq!(ed.text(), "hi\u{0301}nh ");
}
