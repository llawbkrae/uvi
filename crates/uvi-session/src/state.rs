//! EN: One typing session: raw word log, live shadow, Backspace-frozen text, committed history.
//! VI: Một phiên gõ: log phím thô, shadow đang hiển thị, chữ đóng băng sau Backspace, lịch sử đã chốt.
//!
//! EN: The raw log still recomputes live text; D17 freezes a tail, D18/D19 reopen raw-key state.
//! VI: Log phím thô vẫn tính lại chữ đang gõ; D17 đóng băng phần đuôi, D18/D19 mở lại trạng thái log.

use arrayvec::ArrayString;
use uvi_lang::render::MAX_OUT;
use uvi_lang::{RenderCfg, TypedKey, TypedWord};

use crate::effect::{Effect, diff};

/// EN: Maximum pass-through characters kept after commit.
/// VI: Số ký tự đi qua tối đa được giữ lại sau khi chốt.
///
/// EN: Past this gap the committed text may no longer sit right before the cursor, so drop it.
/// VI: Quá khoảng cách này thì không còn chắc chữ đã chốt nằm ngay trước con trỏ, nên bỏ lịch sử.
pub const MAX_GAP: u8 = 8;

/// EN: Committed text plus gap/restore state used by Backspace (docs/09 case #15).
/// VI: Chữ đã chốt kèm gap/trạng thái khôi phục dùng cho Backspace (docs/09 ca #15).
#[derive(Clone, Debug)]
pub(crate) struct History {
    /// EN: Rendered text shown at commit time (snapshot, not re-rendered after config changes).
    /// VI: Chuỗi chữ đang hiển thị lúc chốt (snapshot, không render lại khi config đổi).
    pub text: ArrayString<MAX_OUT>,
    /// EN: Pass-through characters typed after commit; 0 means the text is adjacent to the cursor.
    /// VI: Số ký tự đi qua sau khi chốt; 0 nghĩa là chữ đang sát con trỏ.
    pub gap: u8,
    /// EN: Composition state saved so deleting the last pass-through delimiter can reopen the word.
    /// VI: Trạng thái soạn đã lưu để xoá dấu kết thúc cuối có thể mở lại từ.
    restore: Option<Restore>,
}

/// EN: State needed to resume composition after Space/punctuation is removed by Backspace.
/// VI: Trạng thái cần để soạn tiếp sau khi Space/dấu câu bị Backspace xoá.
#[derive(Clone, Debug)]
struct Restore {
    /// EN: Raw key log of the active suffix at commit time.
    /// VI: Log phím thô của hậu tố đang soạn lúc chốt.
    word: TypedWord,
    /// EN: Frozen display prefix that preceded the active suffix.
    /// VI: Tiền tố hiển thị đã đóng băng trước hậu tố đang soạn.
    frozen: ArrayString<MAX_OUT>,
    /// EN: Rendered active suffix at commit time (snapshot; config may change later).
    /// VI: Hậu tố đang soạn đã render lúc chốt (snapshot; config có thể đổi sau đó).
    shadow: ArrayString<MAX_OUT>,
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
    history: Option<History>,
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
            history: None,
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
        self.clear_live();
        self.history = None;
        Some(Effect::ModeChanged { vn })
    }

    fn clear_live(&mut self) {
        self.word.clear();
        self.shadow.clear();
        self.frozen.clear();
    }

    /// EN: Commit the visible text when a word terminator arrives.
    /// VI: Chốt chữ đang hiển thị khi gặp phím kết thúc từ.
    ///
    /// EN: `gap_inc` is the number of characters the terminator inserts (space/punctuation: 1).
    /// VI: `gap_inc` là số ký tự mà phím kết thúc chèn vào văn bản (space/dấu câu: 1).
    pub(crate) fn commit(&mut self, gap_inc: u8) {
        if !self.word.is_empty() || !self.shadow.is_empty() || !self.frozen.is_empty() {
            let text = join_tail(self.frozen.as_str(), self.shadow.as_str());
            self.history = Some(History {
                text,
                gap: gap_inc,
                restore: Some(Restore {
                    word: self.word.clone(),
                    frozen: self.frozen,
                    shadow: self.shadow,
                }),
            });
            self.word.clear();
            self.shadow.clear();
            self.frozen.clear();
            return;
        }
        // EN: No live text left — only widen the pass-through gap of the committed text.
        // VI: Không còn chữ đang sống — chỉ nới khoảng cách ký tự đi qua của chữ đã chốt.
        if let Some(h) = self.history.as_mut() {
            h.gap = h.gap.saturating_add(gap_inc);
            if h.gap > MAX_GAP {
                self.history = None;
            }
        }
    }

    /// EN: Commit and drop history for keys that move the cursor out of the word region.
    /// VI: Chốt và bỏ lịch sử với phím làm con trỏ rời khỏi vùng từ (mũi tên, Enter, Tab, phím lạ).
    pub(crate) fn commit_then_drop(&mut self) {
        self.commit(0);
        self.history = None;
    }

    /// EN: Moves the caret left over one trailing gap char; restores the word when gap reaches zero.
    /// VI: Đưa con trỏ trái qua một ký tự gap; khôi phục từ khi gap về 0.
    ///
    /// EN: Returns false when live text exists or no gap remains — the caller then drops history.
    /// VI: Trả false khi có chữ đang sống hoặc không còn gap — bên gọi khi đó bỏ lịch sử.
    pub(crate) fn cursor_left_over_gap(&mut self) -> bool {
        if !self.word.is_empty() || !self.shadow.is_empty() || !self.frozen.is_empty() {
            return false;
        }
        let Some(history) = self.history.as_mut() else {
            return false;
        };
        if history.gap == 0 {
            return false;
        }
        history.gap -= 1;
        let reopen = history.gap == 0 && history.restore.is_some();
        if reopen
            && let Some(history) = self.history.take()
            && let Some(restore) = history.restore
        {
            self.word = restore.word;
            self.frozen = restore.frozen;
            self.shadow = restore.shadow;
        }
        true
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
        let (in_gap, reopen) = match self.history.as_mut() {
            Some(h) if h.gap > 0 => {
                h.gap -= 1;
                (true, h.gap == 0)
            }
            _ => (false, false),
        };
        if in_gap {
            // EN: The last delimiter just disappeared: restore composition state for the next key.
            // VI: Dấu kết thúc cuối vừa bị xoá: khôi phục trạng thái soạn cho phím kế tiếp.
            if reopen
                && let Some(h) = self.history.take()
                && let Some(restore) = h.restore
            {
                self.word = restore.word;
                self.frozen = restore.frozen;
                self.shadow = restore.shadow;
            }
            return Effect::Pass;
        }

        if let Some(h) = self.history.as_mut() {
            let old = h.text;
            let target = without_last_grapheme(&old);
            let fx = diff(old.as_str(), target.as_str()).unwrap_or(Effect::Eat);
            if target.is_empty() {
                self.history = None;
            } else {
                h.text = target;
                // EN: A partly deleted committed text can no longer be restored as a full word.
                // VI: Chữ đã chốt bị xoá dở không còn khôi phục được thành từ đầy đủ.
                h.restore = None;
            }
            return fx;
        }

        Effect::Pass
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
        let h = st.history.as_ref().expect("con lich su");
        assert_eq!(h.text.as_str(), "á");
        assert_eq!(h.gap, 1);
    }

    #[test]
    fn gap_grows_then_cap_drops_history() {
        let mut st = typed("as");
        st.commit(1);
        for _ in 0..MAX_GAP {
            st.commit(1);
        }
        assert!(st.history.is_none(), "qua {MAX_GAP} ky tu thi bo lich su");
    }

    #[test]
    fn set_vn_clears_everything() {
        let mut st = typed("truowng");
        assert!(st.set_vn(false).is_some());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.backspace(cfg()), Effect::Pass);
        assert!(st.history.is_none());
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
    fn d21_arrow_left_over_gap_reopens_committed_word() {
        let mut st = typed("hinhf");
        assert_eq!(st.live_text(), "hình");
        st.push_char('f', cfg());
        assert_eq!(st.live_text(), "hinhf");
        st.commit(1);
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");

        assert!(st.cursor_left_over_gap());
        assert_eq!(st.live_len(), 6);
        assert_eq!(st.live_text(), "hinhf");
        assert!(st.history.is_none());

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
    fn d21_arrow_left_walks_the_whole_gap_then_stops_at_live_word() {
        let mut st = typed("as");
        st.commit(1);
        st.commit(1);
        assert!(st.cursor_left_over_gap());
        assert_eq!(st.live_len(), 0);
        assert_eq!(st.live_text(), "");
        assert!(st.cursor_left_over_gap());
        assert_eq!(st.live_len(), 2);
        assert_eq!(st.live_text(), "á");
        assert!(!st.cursor_left_over_gap());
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
