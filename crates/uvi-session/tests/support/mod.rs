//! Harness test: mo phong mot o soan thao de ap `Effect` — khong can Win32.
//!
//! `Pass` duoc xu ly nhu app that: ky tu tu chen, Backspace tu xoa mot code point.
//! Nho vay test do duoc dung chuoi nguoi dung nhin thay, khong chi do `Effect`.
#![allow(dead_code)]

use uvi_lang::RenderCfg;
use uvi_session::{Context, Effect, Key, KeyEvent, SessionState, on_key};

pub struct Editor {
    pub text: String,
    pub st: SessionState,
    pub ctx: Context,
}

impl Editor {
    pub fn new(render: RenderCfg) -> Self {
        Self {
            text: String::new(),
            st: SessionState::new(),
            ctx: Context::new(render),
        }
    }

    pub fn classic() -> Self {
        Self::new(RenderCfg::default())
    }

    pub fn key(&mut self, key: Key) -> Vec<Effect> {
        self.event(KeyEvent::down(key))
    }

    pub fn event(&mut self, ev: KeyEvent) -> Vec<Effect> {
        let fx: Vec<Effect> = on_key(&mut self.st, ev, &self.ctx).into_vec();
        for e in &fx {
            self.apply(ev.key, ev.is_down, e);
        }
        fx
    }

    /// Go mot chuoi (khong co shift) va tra ve hieu ung cua phim cuoi.
    pub fn type_str(&mut self, s: &str) -> Vec<Effect> {
        let mut last = Vec::new();
        for c in s.chars() {
            last = self.key(Key::Char(c));
        }
        last
    }

    fn apply(&mut self, key: Key, is_down: bool, e: &Effect) {
        if !is_down {
            // Nha phim khong chen gi vao van ban.
            return;
        }
        match e {
            // App tu xu ly phim di qua.
            Effect::Pass => match key {
                Key::Char(c) => self.text.push(c),
                Key::Backspace => {
                    self.text.pop();
                }
                Key::Enter => self.text.push('\n'),
                Key::Tab => self.text.push('\t'),
                _ => {}
            },
            Effect::Replace { backspaces, text } => {
                for _ in 0..*backspaces {
                    self.text.pop();
                }
                self.text.push_str(text.as_str());
            }
            Effect::Eat | Effect::ModeChanged { .. } => {}
        }
    }
}
