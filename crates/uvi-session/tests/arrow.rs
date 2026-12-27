//! EN: D21 — `ArrowLeft` walks back through the last commit's gap and reopens it for further marks.
//! VI: D21 — `ArrowLeft` lùi qua gap của từ đã chốt rồi mở lại để gõ tiếp dấu.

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
        Self {
            chars: Vec::new(),
            pos: 0,
            st: SessionState::new(),
            ctx: Context::new(RenderCfg::default()),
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
