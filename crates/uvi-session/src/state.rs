//! EN: One typing session: raw word log, live shadow, Backspace-frozen text, committed history.
//! VI: Một phiên gõ: log phím thô, shadow đang hiển thị, chữ đóng băng sau Backspace, lịch sử đã chốt.
//!
//! EN: The raw log still recomputes live text; D17 freezes a tail, D18/D19 reopen raw-key state.
//! VI: Log phím thô vẫn tính lại chữ đang gõ; D17 đóng băng phần đuôi, D18/D19 mở lại trạng thái log.

use arrayvec::{ArrayString, ArrayVec};
use uvi_lang::render::MAX_OUT;
use uvi_lang::{RenderCfg, TypedKey, TypedWord};

use crate::effect::{Effect, diff};

/// EN: Maximum pass-through characters kept after commit.
/// VI: Số ký tự đi qua tối đa được giữ lại sau khi chốt.
///
/// EN: Past this gap the committed text may no longer sit right before the cursor, so drop it.
/// VI: Quá khoảng cách này thì không còn chắc chữ đã chốt nằm ngay trước con trỏ, nên bỏ lịch sử.
pub const MAX_GAP: u8 = 8;

/// EN: Maximum number of recently committed words kept in RAM for keyboard navigation.
/// VI: Số từ vừa chốt tối đa được giữ trong RAM cho điều hướng bàn phím.
pub const MAX_HISTORY_WORDS: usize = 8;

/// EN: One committed word snapshot: raw keys, display prefix/suffix and gap after it.
/// VI: Một snapshot từ đã chốt: phím thô, tiền tố/hậu tố hiển thị và gap sau nó.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    word: TypedWord,
    frozen: ArrayString<MAX_OUT>,
    shadow: ArrayString<MAX_OUT>,
    /// EN: Delimiter chars following the word before the next tracked word/caret.
    /// VI: Ký tự kết thúc theo sau từ trước từ được ghi kế tiếp/con trỏ.
    gap: u8,
}

/// EN: Cursor position inside one tracked entry: `offset` counts chars from its word start.
/// VI: Vị trí con trỏ trong một entry: `offset` đếm ký tự từ đầu từ của entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Nav {
    entry: usize,
    offset: usize,
}

// EN: Combining marks emitted by NFD rendering (Vietnamese marks live in U+0300..U+036F).
// VI: Dấu tổ hợp do render NFD sinh ra (dấu tiếng Việt nằm trong U+0300..U+036F).
fn is_combining_mark(ch: char) -> bool {
    matches!(ch, '\u{0300}'..='\u{036F}')
}

// EN: Byte offset where the last visible character starts: a base char plus trailing marks.
// VI: Vị trí byte bắt đầu ký tự hiển thị cuối: một chữ gốc cùng các dấu tổ hợp theo sau.
fn last_grapheme_start(s: &str) -> Option<usize> {
    let (idx, last) = s.char_indices().next_back()?;
    if !is_combining_mark(last) {
        return Some(idx);
    }
    let mut start = idx;
    for (i, ch) in s.char_indices().rev().skip(1) {
        start = i;
        if !is_combining_mark(ch) {
            break;
        }
    }
    Some(start)
}

// EN: Copy `old` without its last visible character.
// VI: Chép `old` bỏ đi ký tự hiển thị cuối cùng.
fn without_last_grapheme(old: &ArrayString<MAX_OUT>) -> ArrayString<MAX_OUT> {
    let end = last_grapheme_start(old.as_str()).unwrap_or(0);
    let mut out = ArrayString::new();
    for ch in old.as_str()[..end].chars() {
        out.try_push(ch).ok();
    }
    out
}

// EN: Join frozen prefix and active suffix; if too long, keep the newest graphemes.
// VI: Ghép tiền tố đóng băng và hậu tố đang gõ; nếu quá dài thì giữ các ký tự hiển thị mới nhất.
fn join_tail(prefix: &str, suffix: &str) -> ArrayString<MAX_OUT> {
    let room = MAX_OUT.saturating_sub(suffix.len());
    let mut start = 0;
    if prefix.len() > room {
        start = prefix.len();
        for (i, ch) in prefix.char_indices() {
            if prefix.len() - i <= room && !is_combining_mark(ch) {
                start = i;
                break;
            }
        }
    }
    let mut out = ArrayString::new();
    for ch in prefix[start..].chars().chain(suffix.chars()) {
        out.try_push(ch).ok();
    }
    out
}

pub struct SessionState {
    vn: bool,
    word: TypedWord,
    shadow: ArrayString<MAX_OUT>,
    /// EN: Remainder frozen by Backspace when no raw-key state can be restored (D17/D19).
    /// VI: Phần còn lại bị Backspace đóng băng khi không khôi phục được trạng thái log phím (D17/D19).
    /// EN: It no longer composes, but Backspace can still delete it.
    /// VI: Phần này không còn soạn tiếp, nhưng Backspace vẫn xoá được.
    frozen: ArrayString<MAX_OUT>,
    /// EN: Recent committed words, oldest first; capacity is fixed and heap-free.
    /// VI: Các từ vừa chốt, cũ trước mới sau; sức chứa cố định, không cấp phát heap.
    history: ArrayVec<Entry, MAX_HISTORY_WORDS>,
    /// EN: Non-empty while ArrowLeft/ArrowRight is walking the tracked text.
    /// VI: Không rỗng khi ArrowLeft/ArrowRight đang đi trong vùng văn bản đã biết.
    nav: Option<Nav>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionState {
    /// Luon bat dau o V mode (docs/08 §3.4 — J2 da bi cat, gia tri nay hardcode).
    pub fn new() -> Self {
        Self {
            vn: true,
            word: TypedWord::new(),
            shadow: ArrayString::new(),
            frozen: ArrayString::new(),
            history: ArrayVec::new(),
            nav: None,
        }
    }

    pub fn is_vn(&self) -> bool {
        self.vn
    }

    /// EN: Visible text of the current composing suffix (empty when not composing).
    /// VI: Chữ đang hiển thị của hậu tố đang gõ (rỗng khi không gõ).
    pub fn live_text(&self) -> &str {
        self.shadow.as_str()
    }

    /// EN: Number of raw keys in the current composing buffer.
    /// VI: Số phím thô trong buffer soạn hiện tại.
    pub fn live_len(&self) -> usize {
        self.word.len()
    }

    /// EN: Copies the raw composing keys as UTF-8 into `out`; returns bytes written (no allocation).
    /// VI: Chép các phím thô đang soạn dạng UTF-8 vào `out`; trả số byte đã ghi (không cấp phát).
    pub fn raw_text_into(&self, out: &mut [u8]) -> usize {
        let mut written = 0usize;
        for key in self.word.keys() {
            let mut buf = [0u8; 4];
            let bytes = key.ch.encode_utf8(&mut buf).as_bytes();
            if written + bytes.len() > out.len() {
                break;
            }
            out[written..written + bytes.len()].copy_from_slice(bytes);
            written += bytes.len();
        }
        written
    }

    /// Doi che do V/E (G1). Tra `ModeChanged` khi che do thuc su doi.
    ///
    /// Doi che do xoa sach buffer: R8 noi E mode khong co buffer, va mot tu dang do
    /// khong duoc phep "hoi sinh" khi quay lai V — chu da go van o tren man hinh,
    /// nhung engine khong con quyen sua no nua.
    pub fn set_vn(&mut self, vn: bool) -> Option<Effect> {
        if self.vn == vn {
            return None;
        }
        self.vn = vn;
        self.forget_history();
        Some(Effect::ModeChanged { vn })
    }

    /// EN: Forget all tracked words and the active composition without emitting an Effect.
    /// EN: The text already on screen is untouched; the next key starts from a clean engine state.
    /// VI: Quên mọi từ đã theo dõi và phần đang soạn mà không sinh Effect.
    /// VI: Chữ đã ở trên màn hình không bị đổi; phím kế tiếp bắt đầu từ trạng thái engine sạch.
    pub fn forget_history(&mut self) {
        self.clear_live();
        self.history.clear();
        self.nav = None;
    }

    fn clear_live(&mut self) {
        self.word.clear();
        self.shadow.clear();
        self.frozen.clear();
    }

    fn entry_text(entry: &Entry) -> ArrayString<MAX_OUT> {
        join_tail(entry.frozen.as_str(), entry.shadow.as_str())
    }

    fn entry_len(&self, idx: usize) -> usize {
        self.history
            .get(idx)
            .map_or(0, |entry| Self::entry_text(entry).chars().count())
    }

    fn push_entry(&mut self, entry: Entry) {
        debug_assert!(self.nav.is_none(), "push_entry while navigating");
        if self.history.len() == MAX_HISTORY_WORDS {
            let _ = self.history.remove(0);
        }
        if self.history.try_push(entry).is_err() {
            debug_assert!(false, "history capacity is {MAX_HISTORY_WORDS}");
        }
    }

    fn push_live_entry(&mut self, gap: u8) -> bool {
        if self.word.is_empty() && self.shadow.is_empty() && self.frozen.is_empty() {
            return false;
        }
        let entry = Entry {
            word: std::mem::take(&mut self.word),
            frozen: std::mem::replace(&mut self.frozen, ArrayString::new()),
            shadow: std::mem::replace(&mut self.shadow, ArrayString::new()),
            gap,
        };
        self.push_entry(entry);
        true
    }

    /// EN: Commit the visible text when a word terminator arrives.
    /// VI: Chốt chữ đang hiển thị khi gặp phím kết thúc từ.
    ///
    /// EN: `gap_inc` is the number of characters the terminator inserts (space/punctuation: 1).
    /// VI: `gap_inc` là số ký tự mà phím kết thúc chèn vào văn bản (space/dấu câu: 1).
    pub(crate) fn commit(&mut self, gap_inc: u8) {
        if self.push_live_entry(gap_inc) {
            return;
        }
        // EN: No live text left — only widen the pass-through gap of the committed text.
        // VI: Không còn chữ đang sống — chỉ nới khoảng cách ký tự đi qua của chữ đã chốt.
        if let Some(h) = self.history.last_mut() {
            h.gap = h.gap.saturating_add(gap_inc);
            if h.gap > MAX_GAP {
                self.history.clear();
                self.nav = None;
            }
        }
    }

    /// EN: Drop live composition and all tracked words for keys that leave the known region.
    /// VI: Bỏ phần soạn và mọi từ đã theo dõi với phím rời khỏi vùng đã biết.
    pub(crate) fn commit_then_drop(&mut self) {
        self.forget_history();
    }

    /// EN: Move the logical caret one char left across tracked words, gaps and delimiters.
    /// EN: Returns false when the caret leaves the tracked region; that region is then forgotten.
    /// VI: Đưa con trỏ logic sang trái một ký tự qua từ, gap và dấu kết thúc đã theo dõi.
    /// VI: Trả false khi con trỏ rời vùng đã biết; khi đó vùng này bị quên.
    pub(crate) fn arrow_left(&mut self) -> bool {
        if self.nav.is_none() {
            if !self.word.is_empty() || !self.shadow.is_empty() || !self.frozen.is_empty() {
                let _ = self.push_live_entry(0);
            }
            let Some(entry) = self.history.len().checked_sub(1) else {
                return false;
            };
            let offset = self.entry_len(entry) + usize::from(self.history[entry].gap);
            self.nav = Some(Nav { entry, offset });
        }
        let Some(nav) = self.nav else {
            return false;
        };
        if nav.offset > 0 {
            self.nav = Some(Nav {
                entry: nav.entry,
                offset: nav.offset - 1,
            });
            return true;
        }
        if nav.entry > 0 {
            let entry = nav.entry - 1;
            let total = self.entry_len(entry) + usize::from(self.history[entry].gap);
            self.nav = Some(Nav {
                entry,
                offset: total.saturating_sub(1),
            });
            return true;
        }
        self.forget_history();
        false
    }

    /// EN: Move the logical caret one char right; false means the caret left the tracked region.
    /// VI: Đưa con trỏ logic sang phải một ký tự; false nghĩa là con trỏ rời vùng đã biết.
    pub(crate) fn arrow_right(&mut self) -> bool {
        let Some(nav) = self.nav else {
            return false;
        };
        let Some(entry) = self.history.get(nav.entry) else {
            self.forget_history();
            return false;
        };
        let total = self.entry_len(nav.entry) + usize::from(entry.gap);
        if nav.offset < total {
            self.nav = Some(Nav {
                entry: nav.entry,
                offset: nav.offset + 1,
            });
            return true;
        }
        if nav.entry + 1 < self.history.len() {
            self.nav = Some(Nav {
                entry: nav.entry + 1,
                offset: 1,
            });
            return true;
        }
        self.forget_history();
        false
    }

    /// EN: At the exact end of an entry's word, adopt it as live composition for tone editing.
    /// EN: Entries to its right are dropped from tracking; their visible text is not changed.
    /// VI: Khi con trỏ đúng cuối từ của một entry, lấy entry làm phần soạn để đổi dấu.
    /// VI: Các entry bên phải bị bỏ khỏi theo dõi; chữ hiển thị của chúng không bị đổi.
    fn adopt_nav_at_word_end(&mut self) -> bool {
        let Some(nav) = self.nav else {
            return false;
        };
        if nav.offset != self.entry_len(nav.entry) {
            return false;
        }
        while self.history.len() > nav.entry + 1 {
            let _ = self.history.pop();
        }
        let Some(entry) = self.history.pop() else {
            self.nav = None;
            return false;
        };
        self.word = entry.word;
        self.frozen = entry.frozen;
        self.shadow = entry.shadow;
        self.nav = None;
        true
    }

    /// EN: One word char: edit at a word end, otherwise leave the tracked region and start fresh.
    /// VI: Một phím chữ: sửa khi ở cuối từ, ngược lại rời vùng đã biết và bắt đầu từ mới.
    pub(crate) fn on_word_char(&mut self, ch: char, cfg: RenderCfg) -> Effect {
        if self.nav.is_some() && !self.adopt_nav_at_word_end() {
            self.forget_history();
        }
        self.push_char(ch, cfg)
    }

    /// EN: A terminator commits at the normal end; while navigating it leaves the tracked region.
    /// VI: Dấu kết thúc chốt ở cuối bình thường; khi đang điều hướng thì rời vùng đã theo dõi.
    pub(crate) fn on_terminator(&mut self) {
        if self.nav.is_some() {
            self.forget_history();
        } else {
            self.commit(1);
        }
    }

    /// EN: Push one raw key into the composing buffer and return the display effect.
    /// VI: Thêm một phím thô vào buffer đang soạn và trả về tác động hiển thị.
    pub(crate) fn push_char(&mut self, ch: char, cfg: RenderCfg) -> Effect {
        if !self.word.push(TypedKey { ch }) {
            // EN: 32-key limit: commit current text and start a new buffer with gap 0.
            // VI: Chạm trần 32 phím: chốt chữ hiện tại rồi mở buffer mới với gap = 0.
            self.commit(0);
            self.word.push(TypedKey { ch });
        }
        self.rerender(cfg)
    }

    /// EN: Backspace deletes one visible character (base + combining marks) from the right.
    /// VI: Backspace xoá một ký tự hiển thị (chữ gốc + dấu tổ hợp) tính từ bên phải.
    ///
    /// EN: D17/D18/D19: reopen a recoverable raw log, otherwise freeze; the last delimiter reopens history.
    /// VI: D17/D18/D19: mở lại log phím khôi phục được, ngược lại đóng băng; dấu kết thúc cuối mở lịch sử.
    pub(crate) fn backspace(&mut self, cfg: RenderCfg) -> Effect {
        // EN: Navigation mode: delete gap chars natively, or adopt an entry at its word end.
        // EN: Inside a word we leave the tracked region and let the application delete natively.
        // VI: Chế độ điều hướng: xoá ký tự gap tự nhiên, hoặc lấy entry khi ở đúng cuối từ.
        // VI: Đang ở giữa từ thì rời vùng theo dõi và để ứng dụng xoá tự nhiên.
        if let Some(nav) = self.nav {
            let len = self.entry_len(nav.entry);
            if nav.offset > len {
                if let Some(entry) = self.history.get_mut(nav.entry) {
                    entry.gap = entry.gap.saturating_sub(1);
                    self.nav = Some(Nav {
                        entry: nav.entry,
                        offset: nav.offset - 1,
                    });
                } else {
                    self.forget_history();
                }
                return Effect::Pass;
            }
            if nav.offset == len {
                if !self.adopt_nav_at_word_end() {
                    self.forget_history();
                    return Effect::Pass;
                }
            } else {
                self.forget_history();
                return Effect::Pass;
            }
        }

        // EN: Active composing suffix — delete from its rendering, reopening a raw log if possible.
        // VI: Hậu tố đang soạn — xoá trên phần đã render, mở lại log phím nếu có thể.
        if !self.word.is_empty() || !self.shadow.is_empty() {
            let old = self.shadow;
            let target = without_last_grapheme(&old);
            let fx = diff(old.as_str(), target.as_str()).unwrap_or(Effect::Eat);
            if !self.reopen_raw_state(&target, cfg) {
                self.frozen = join_tail(self.frozen.as_str(), target.as_str());
                self.word.clear();
                self.shadow.clear();
            }
            return fx;
        }

        // EN: Frozen remainder from an earlier Backspace — app shows it; replace by grapheme.
        // VI: Phần đã đóng băng từ lần Backspace trước — app đang hiển thị; thay theo ký tự hiển thị.
        if !self.frozen.is_empty() {
            let old = self.frozen;
            let target = without_last_grapheme(&old);
            let fx = diff(old.as_str(), target.as_str()).unwrap_or(Effect::Eat);
            self.frozen = target;
            return fx;
        }

        // EN: No live text left — remove gap characters, then delete committed text.
        // VI: Hết chữ đang sống — xoá ký tự chen giữa, rồi xoá chữ đã chốt.
        let Some(last_idx) = self.history.len().checked_sub(1) else {
            return Effect::Pass;
        };
        if self.history[last_idx].gap > 0 {
            self.history[last_idx].gap -= 1;
            // EN: The last delimiter just disappeared: restore composition state for the next key.
            // VI: Dấu kết thúc cuối vừa bị xoá: khôi phục trạng thái soạn cho phím kế tiếp.
            if self.history[last_idx].gap == 0
                && let Some(entry) = self.history.pop()
            {
                self.word = entry.word;
                self.frozen = entry.frozen;
                self.shadow = entry.shadow;
            }
            return Effect::Pass;
        }

        let old = Self::entry_text(&self.history[last_idx]);
        let target = without_last_grapheme(&old);
        let fx = diff(old.as_str(), target.as_str()).unwrap_or(Effect::Eat);
        if target.is_empty() {
            let _ = self.history.pop();
        } else {
            // EN: A partly deleted committed text can no longer be restored as a full word.
            // VI: Chữ đã chốt bị xoá dở không còn khôi phục được thành từ đầy đủ.
            let entry = &mut self.history[last_idx];
            entry.word.clear();
            entry.shadow.clear();
            entry.frozen = target;
        }
        fx
    }

    /// EN: Restore a raw-key log whose rendering equals `target`: a proper prefix (D18),
    /// VI: Khôi phục log phím thô render ra đúng `target`: tiền tố thật (D18),
    /// EN: or the log without one raw key (`D19`).
    /// VI: hoặc log đã bỏ một phím thô (`D19`).
    fn reopen_raw_state(&mut self, target: &ArrayString<MAX_OUT>, cfg: RenderCfg) -> bool {
        self.reopen_raw_prefix(target, cfg) || self.reopen_raw_without_one(target, cfg)
    }

    /// EN: Restore the longest raw-key prefix whose rendering equals `target`.
    /// VI: Khôi phục tiền tố log phím thô dài nhất render ra đúng `target`.
    fn reopen_raw_prefix(&mut self, target: &ArrayString<MAX_OUT>, cfg: RenderCfg) -> bool {
        let mut prefix = self.word.clone();
        while prefix.pop().is_some() {
            if prefix.render(cfg) == *target {
                self.word = prefix;
                self.shadow = *target;
                return true;
            }
        }
        false
    }

    /// EN: Restore the latest raw-key removal whose rendering equals `target`.
    /// VI: Khôi phục phép bỏ một phím thô muộn nhất render ra đúng `target`.
    fn reopen_raw_without_one(&mut self, target: &ArrayString<MAX_OUT>, cfg: RenderCfg) -> bool {
        let len = self.word.len();
        for skip in (0..len).rev() {
            let mut candidate = TypedWord::new();
            for (i, key) in self.word.keys().iter().enumerate() {
                if i != skip {
                    candidate.push(*key);
                }
            }
            if candidate.render(cfg) == *target {
                self.word = candidate;
                self.shadow = *target;
                return true;
            }
        }
        false
    }

    fn rerender(&mut self, cfg: RenderCfg) -> Effect {
        let text = self.word.render(cfg);
        let fx = diff(&self.shadow, &text).unwrap_or(Effect::Eat);
        self.shadow = text;
        fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> RenderCfg {
        RenderCfg::default()
    }

    fn typed(s: &str) -> SessionState {
        let mut st = SessionState::new();
        for c in s.chars() {
            st.push_char(c, cfg());
        }
        st
    }

    #[test]
    fn starts_in_v_mode() {
        assert!(SessionState::new().is_vn());
    }

    #[test]
    fn commit_moves_word_to_history() {
        let mut st = typed("as");
        assert_eq!(st.live_text(), "á");
        st.commit(1);
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        let h = st.history.last().expect("con lich su");
        assert_eq!(SessionState::entry_text(h).as_str(), "á");
        assert_eq!(h.gap, 1);
    }

    #[test]
    fn gap_grows_then_cap_drops_history() {
        let mut st = typed("as");
        st.commit(1);
        for _ in 0..MAX_GAP {
            st.commit(1);
        }
        assert!(st.history.is_empty(), "qua {MAX_GAP} ky tu thi bo lich su");
    }

    #[test]
    fn set_vn_clears_everything() {
        let mut st = typed("truowng");
        assert!(st.set_vn(false).is_some());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.backspace(cfg()), Effect::Pass);
        assert!(st.history.is_empty());
        assert!(st.nav.is_none());
    }

    #[test]
    fn d19_backspace_reopens_remainder_by_dropping_interior_raw_key() {
        let mut st = typed("truowngf");
        assert_eq!(st.live_text(), "trường");

        let fx = st.backspace(cfg());
        assert!(matches!(
            fx,
            Effect::Replace { backspaces: 1, ref text } if text.is_empty()
        ));
        assert_eq!(st.live_len(), 7);
        assert_eq!(st.live_text(), "trườn");
        assert_eq!(st.frozen.as_str(), "");

        let fx = st.backspace(cfg());
        assert!(matches!(
            fx,
            Effect::Replace { backspaces: 1, ref text } if text.is_empty()
        ));
        assert_eq!(st.live_len(), 6);
        assert_eq!(st.live_text(), "trườ");

        let fx = st.backspace(cfg());
        assert!(matches!(
            fx,
            Effect::Replace { backspaces: 1, ref text } if text.is_empty()
        ));
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        assert_eq!(st.frozen.as_str(), "trư");
    }

    #[test]
    fn d17_backspace_removes_combining_marks_with_their_base() {
        let word = ArrayString::<MAX_OUT>::from("vie\u{0323}\u{0302}t").expect("vua cap");
        let without_t = without_last_grapheme(&word);
        assert_eq!(without_t.as_str(), "vie\u{0323}\u{0302}");
        let without_e = without_last_grapheme(&without_t);
        assert_eq!(without_e.as_str(), "vi");
    }

    #[test]
    fn d21_arrow_left_over_gap_stops_at_word_end() {
        let mut st = typed("hinhf");
        assert_eq!(st.live_text(), "hình");
        st.push_char('f', cfg());
        assert_eq!(st.live_text(), "hinhf");
        st.commit(1);
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");

        assert!(st.arrow_left());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");

        let fx = st.backspace(cfg());
        assert!(matches!(
            fx,
            Effect::Replace { backspaces: 1, ref text } if text.is_empty()
        ));
        assert_eq!(st.live_text(), "hinh");
        st.push_char('f', cfg());
        assert_eq!(st.live_text(), "hình");
    }

    #[test]
    fn d21_arrow_left_walks_the_whole_gap_to_word_end() {
        let mut st = typed("as");
        st.commit(1);
        st.commit(1);
        assert!(st.arrow_left());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        assert!(st.arrow_left());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        let _ = st.on_word_char('j', cfg());
        assert_eq!(st.live_text(), "ạ");
    }

    #[test]
    fn d21_forget_history_clears_without_effect() {
        let mut st = typed("hinhf");
        st.commit(1);
        assert!(st.arrow_left());
        st.forget_history();
        assert!(st.history.is_empty());
        assert!(st.nav.is_none());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        let fx = st.on_word_char('s', cfg());
        assert!(matches!(
            fx,
            Effect::Replace { backspaces: 0, ref text } if text.as_str() == "s"
        ));
        assert_eq!(st.live_text(), "s");
    }

    #[test]
    fn d21_history_keeps_only_the_last_words() {
        let mut st = SessionState::new();
        for ch in ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i'] {
            let _ = st.on_word_char(ch, cfg());
            st.commit(1);
        }
        assert_eq!(st.history.len(), MAX_HISTORY_WORDS);
        assert_eq!(
            SessionState::entry_text(&st.history[0]).as_str(),
            "b",
            "tu cu nhat (a) phai bi loai"
        );
        assert_eq!(
            SessionState::entry_text(st.history.last().expect("con entry")).as_str(),
            "i"
        );
    }

    #[test]
    fn d21_forget_history_clears_uncommitted_live_word() {
        let mut st = typed("hinhf");
        assert_eq!(st.live_text(), "hình");
        st.forget_history();
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        assert!(st.history.is_empty());
        let _ = st.on_word_char('s', cfg());
        assert_eq!(st.live_text(), "s");
    }

    #[test]
    fn d21_set_vn_clears_navigation_and_history() {
        let mut st = typed("as");
        st.commit(1);
        assert!(st.arrow_left());
        assert!(st.nav.is_some());
        assert!(st.set_vn(false).is_some());
        assert!(st.history.is_empty());
        assert!(st.nav.is_none());
        assert_eq!(st.live_len(), 0);
        assert!(st.set_vn(true).is_some());
        let _ = st.on_word_char('s', cfg());
        assert_eq!(st.live_text(), "s");
    }

    #[test]
    fn raw_text_into_copies_raw_keys_and_truncates_cleanly() {
        let st = typed("vieejt");
        let mut buf = [0u8; 64];
        let n = st.raw_text_into(&mut buf);
        assert_eq!(&buf[..n], b"vieejt");

        let mut small = [0u8; 3];
        let n = st.raw_text_into(&mut small);
        assert_eq!(n, 3);
        assert_eq!(&small, b"vie");
    }
}
