//! So phim da go — append-only, khong cap phat heap.

use arrayvec::{ArrayString, ArrayVec};

use crate::render::{MAX_OUT, RenderCfg};
use crate::telex::words_from_keys;

/// Tran cung: khong tu tieng Viet nao dai hon 32 phim.
pub const MAX_KEYS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypedKey {
    pub ch: char,
}

impl TypedKey {
    pub fn plain(ch: char) -> Self {
        Self { ch }
    }
}

/// Log phim append-only. `push`/`pop` la duy nhat thay doi duoc no.
///
/// EN: Capacity counts keys, not bytes: 32 Unicode keys always fit, and `render` output
/// EN: (`MAX_OUT`) covers NFC and NFD for every key in that bound.
/// VI: Sức chứa tính theo phím, không theo byte: 32 phím Unicode luôn vừa, và đầu ra `render`
/// VI: (`MAX_OUT`) đủ cho NFC lẫn NFD với mọi phím trong giới hạn đó.
#[derive(Clone, Debug)]
pub struct TypedWord {
    keys: [TypedKey; MAX_KEYS],
    len: u8,
}

impl Default for TypedWord {
    fn default() -> Self {
        Self {
            keys: [TypedKey { ch: ' ' }; MAX_KEYS],
            len: 0,
        }
    }
}

impl TypedWord {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, key: TypedKey) -> bool {
        if usize::from(self.len) >= MAX_KEYS {
            return false;
        }
        self.keys[usize::from(self.len)] = key;
        self.len += 1;
        true
    }

    pub fn pop(&mut self) -> Option<TypedKey> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        Some(self.keys[usize::from(self.len)])
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn keys(&self) -> &[TypedKey] {
        &self.keys[..usize::from(self.len)]
    }

    /// Render lai tu dau — khong co trang thai trung gian nao khac ngoai danh sach phim.
    ///
    /// Khong cap phat heap: hook goi ham nay moi phim (R12). `ArrayVec` giu nguyen tran
    /// 32 phim va nam tren stack.
    pub fn render(&self, cfg: RenderCfg) -> ArrayString<MAX_OUT> {
        let mut chars: ArrayVec<char, MAX_KEYS> = ArrayVec::new();
        for k in self.keys() {
            chars.push(k.ch);
        }
        words_from_keys(&chars, cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_pop_is_a_stack() {
        let mut w = TypedWord::new();
        assert!(w.push(TypedKey::plain('a')));
        assert!(w.push(TypedKey::plain('s')));
        assert_eq!(w.len(), 2);
        assert_eq!(w.pop().map(|k| k.ch), Some('s'));
        assert_eq!(w.len(), 1);
        assert_eq!(w.render(RenderCfg::default()).to_string(), "a");
    }

    #[test]
    fn stop_at_max_keys() {
        let mut w = TypedWord::new();
        for _ in 0..MAX_KEYS {
            assert!(w.push(TypedKey::plain('a')));
        }
        assert!(!w.push(TypedKey::plain('a')));
    }

    #[test]
    fn render_equals_direct_call() {
        let mut w = TypedWord::new();
        for c in "truowngf".chars() {
            w.push(TypedKey::plain(c));
        }
        assert_eq!(w.render(RenderCfg::default()).to_string(), "trường");
    }

    #[test]
    fn b5_push_accepts_32_three_byte_keys_and_rejects_the_33rd() {
        let mut w = TypedWord::new();
        for _ in 0..MAX_KEYS {
            assert!(w.push(TypedKey::plain('ệ')));
        }
        assert_eq!(w.len(), MAX_KEYS);
        assert!(!w.push(TypedKey::plain('ệ')));
        assert_eq!(w.len(), MAX_KEYS);

        let nfc = w.render(RenderCfg::default());
        assert_eq!(nfc.as_str(), "ệ".repeat(MAX_KEYS));
        let nfd = w.render(RenderCfg {
            compound: true,
            ..RenderCfg::default()
        });
        let expected_nfd = "e\u{0323}\u{0302}".repeat(MAX_KEYS);
        assert_eq!(nfd.as_str(), expected_nfd);
        assert_eq!(nfd.chars().count(), MAX_KEYS * 3);
    }
}
