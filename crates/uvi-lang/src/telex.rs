//! Go phim Simple Telex -> chuoi hien thi.
//!
//! Mo hinh: **append-only + tinh lai toan bo**. Moi lan go, ta chay lai tu dau chuoi phim,
//! khong "sua dan" trang thai. Nho vay khong co drift, va moi thu la ham thuan.
//!
//! Mot luat = mot ham (`apply_w`, `apply_d`, ...), khong nhet vao mot `match` khong lo:
//! luat nao sai thi test chi ra dung ten ham do.

use arrayvec::{ArrayString, ArrayVec};

use crate::case::CaseMask;
use crate::parse::Syllable;
use crate::render::{MAX_OUT, RenderCfg, apply_case, push_char, render};
use crate::tone::{Tone, is_base_vowel, tone_pos};
use crate::typed::MAX_KEYS;

/// EN: Byte capacity of the raw buffer: each of `MAX_KEYS` keys adds at most one base char and
/// EN: one UTF-8 char is at most 4 bytes, so `MAX_KEYS * 4`. Longer key logs violate the contract.
/// VI: Sức chứa byte của buffer gốc: mỗi phím trong `MAX_KEYS` phím thêm tối đa một ký tự gốc và
/// VI: một ký tự UTF-8 tối đa 4 byte, nên lấy `MAX_KEYS * 4`. Log phím dài hơn vi phạm hợp đồng.
/// (`ArrayString::len()` dem **byte**, khong dem ky tu — vi vay phai giu rieng so ky tu.)
pub const MAX_BASE: usize = MAX_KEYS * 4;

/// EN: Escape latch after a tone/modifier escape: the next tone/modifier is literal
/// EN: until a tone applies successfully (only a circumflex escape allows a tone).
/// VI: Khoá escape sau khi huỷ dấu/modifier: phím dấu/modifier kế tiếp là literal cho tới
/// VI: khi một dấu thanh được áp dụng thành công (chỉ escape kiểu mũ cho phép phím dấu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscapeKind {
    Tone,
    Circumflex,
    Horn,
    Breve,
    Stroke,
}

/// EN: Lowercase a key without losing case information for non-1:1 Unicode mappings.
/// VI: Hạ chữ thường một phím mà không làm mất thông tin hoa/thường với ánh xạ Unicode không 1-1.
fn fold_case(raw: char) -> Option<(char, bool)> {
    let mut lower = raw.to_lowercase();
    let low = lower.next()?;
    if lower.next().is_some() {
        return None;
    }
    if low == raw {
        return Some((low, false));
    }
    if !raw.is_uppercase() {
        return None;
    }
    let mut upper = low.to_uppercase();
    let up = upper.next()?;
    if upper.next().is_none() && up == raw {
        Some((low, true))
    } else {
        None
    }
}

/// EN: Characters whose following tone/modifier keys must stay literal to preserve input:
/// EN: precomposed Vietnamese vowels carrying a tone, combining marks and foreign symbols.
/// VI: Ký tự mà các phím dấu/modifier sau phải giữ literal để bảo toàn đầu vào:
/// VI: nguyên âm Việt dựng sẵn đã có thanh, dấu tổ hợp và ký hiệu ngoài ASCII.
fn is_opaque_input(c: char) -> bool {
    crate::tone::strip(c).is_some_and(|(_, tone)| tone.is_some())
        || (!c.is_ascii() && !c.is_alphanumeric())
}

/// Map phim dau thanh.
fn tone_key(k: char) -> Option<Tone> {
    match k {
        's' => Some(Tone::Sac),
        'f' => Some(Tone::Huyen),
        'r' => Some(Tone::Hoi),
        'x' => Some(Tone::Nga),
        'j' => Some(Tone::Nang),
        _ => None,
    }
}

/// Buffer goc: chuoi (luon chu thuong) + mask hoa theo vi tri.
///
/// Case **khong** nam trong chuoi: `Syllable::split` can chu thuong de so onset/van/coda,
/// con case duoc ap lai luc [`render`] (ca #20).
struct Base {
    s: ArrayString<MAX_BASE>,
    /// So **ky tu** (khong phai byte) — chi so cho mask va `nth_from_end`.
    len: u8,
    upper: CaseMask,
    /// EN: The leading `d`/`đ` already used its modifier, so it is not marked again.
    /// VI: `d`/`đ` đầu buffer đã dùng modifier nên không tự đánh dấu lại lần nữa.
    d_spent: bool,
}

impl Base {
    fn new() -> Self {
        Self {
            s: ArrayString::new(),
            len: 0,
            upper: CaseMask::NONE,
            d_spent: false,
        }
    }

    fn has_vowel(&self) -> bool {
        self.s.chars().any(is_base_vowel)
    }

    fn push(&mut self, ch: char, upper: bool) {
        if self.s.try_push(ch).is_err() {
            // EN: At most MAX_KEYS keys each add one base char of at most 4 bytes, so a valid
            // EN: key log can never fill MAX_BASE = MAX_KEYS * 4; fail loudly in debug builds.
            // VI: Tối đa MAX_KEYS phím, mỗi phím thêm một ký tự gốc tối đa 4 byte, nên log hợp lệ
            // VI: không thể đầy MAX_BASE = MAX_KEYS * 4; bản debug báo lỗi rõ thay vì bỏ im lặng.
            debug_assert!(
                false,
                "Base overflow: MAX_BASE={MAX_BASE}, MAX_KEYS={MAX_KEYS}"
            );
            return;
        }
        if upper {
            self.upper = self.upper.with_upper(usize::from(self.len));
        }
        self.len += 1;
    }

    /// Pop va tra ve (ky tu, co hoa khong).
    fn pop(&mut self) -> Option<(char, bool)> {
        let ch = self.s.pop()?;
        self.len = self.len.saturating_sub(1);
        let i = usize::from(self.len);
        let upper = self.upper.is_upper(i);
        self.upper = self.upper.without_upper(i);
        Some((ch, upper))
    }

    /// Ky tu thu `n` tinh tu cuoi (0 = cuoi cung), kem case.
    fn nth_from_end(&self, n: usize) -> Option<(char, bool)> {
        let len = usize::from(self.len);
        if n >= len {
            return None;
        }
        let i = len - 1 - n;
        self.s.chars().nth(i).map(|c| (c, self.upper.is_upper(i)))
    }

    /// EN: Replace the first base character, preserving its case.
    /// VI: Thay ký tự đầu của buffer gốc, giữ nguyên kiểu hoa/thường của nó.
    fn replace_first(&mut self, ch: char) {
        let Some((_, upper)) = self.nth_from_end(usize::from(self.len).saturating_sub(1)) else {
            return;
        };
        let mut tail: ArrayVec<(char, bool), MAX_KEYS> = ArrayVec::new();
        while let Some(item) = self.pop() {
            tail.push(item);
        }
        self.push(ch, upper);
        for &(c, u) in tail.iter().rev().skip(1) {
            self.push(c, u);
        }
    }

    /// Phim dau thanh. Tra `true` neu phim nay la phim dau (da xu ly hoac da bo qua).
    fn apply_tone_key(
        &mut self,
        k: char,
        upper: bool,
        tone: &mut Option<Tone>,
        escape: &mut Option<EscapeKind>,
    ) -> bool {
        let Some(t) = tone_key(k) else {
            return false;
        };
        if !self.has_vowel() {
            // Chua co nguyen am -> literal.
            self.push(k, upper);
        } else if *tone == Some(t) {
            // Gõ lặp phím dấu -> huỷ dấu và thành chữ thường (vd. "ass" -> "as").
            *tone = None;
            self.push(k, upper);
            *escape = Some(EscapeKind::Tone);
        } else {
            *tone = Some(t);
            *escape = None;
        }
        true
    }

    /// EN: Strip the circumflex of the last plain/`â` vowel after horn-ing `u` (P1/P5).
    /// VI: Bỏ mũ của nguyên âm `a/â` cuối cùng sau khi móc `u` (P1/P5).
    fn clear_sister_circumflex(buf: &mut [(char, bool)]) {
        if let Some(a) = (0..buf.len())
            .rev()
            .find(|&i| matches!(buf[i].0, 'a' | 'â'))
            && buf[a].0 == 'â'
        {
            buf[a].0 = 'a';
        }
    }

    /// EN: Clear a preceding horned `ư` when circumflex is applied to `o`.
    /// VI: Xoá `ư` đứng ngay trước khi áp mũ lên `o`.
    fn clear_leading_horn_u(buf: &mut [(char, bool)], o_idx: usize) {
        if o_idx > 0 && buf[o_idx - 1].0 == 'ư' {
            buf[o_idx - 1].0 = 'u';
        }
    }

    /// EN: Applies one `w` key: Telex modifier for ă/ơ/ư, or escape/literal.
    /// VI: Áp một phím `w`: modifier Telex cho ă/ơ/ư, hoặc huỷ/literal.
    ///
    /// EN: Scans the whole buffer in priority order without the validity gate (R7):
    /// `ua`→ưa, `uo`→ươ, `oa`→oă, escape when already marked, then standalone u/o/a.
    /// `w` may stand anywhere after the vowel, not only next to it.
    /// VI: Quét cả buffer theo thứ tự ưu tiên, bỏ cổng kiểm tra hợp lệ (R7):
    /// `ua`→ưa, `uo`→ươ, `oa`→oă, huỷ khi đã có dấu, rồi u/o/a đơn.
    /// `w` được phép đứng bất kỳ đâu sau nguyên âm, không chỉ kề nó.
    fn apply_w(&mut self, upper: bool, escape: &mut Option<EscapeKind>) {
        // EN: Pop the whole buffer so any position can be edited on the stack; no heap.
        // VI: Pop cả buffer để sửa được vị trí bất kỳ trên stack; không cấp phát heap.
        let mut buf: ArrayVec<(char, bool), MAX_KEYS> = ArrayVec::new();
        while let Some(item) = self.pop() {
            if buf.try_push(item).is_err() {
                for i in (0..buf.len()).rev() {
                    self.push(buf[i].0, buf[i].1);
                }
                self.push('w', upper);
                return;
            }
        }
        buf[..].reverse();
        let n = buf.len();

        // EN: Simple Telex gate: `w` is literal when the buffer has no a/o/u vowel at all.
        // VI: Cổng Simple Telex: `w` literal khi buffer chưa có nguyên âm a/o/u.
        if !buf.iter().any(|(c, _)| is_ao_u(*c)) {
            self.restore_buf(&buf);
            self.push('w', upper);
            return;
        }

        let mut literal_w = false;
        let mut handled = false;

        // P1: `ua` -> horn the last plain `u`.
        // VI: `ua` -> móc `u` trơn cuối cùng.
        if (0..n.saturating_sub(1)).any(|i| {
            base_letter(buf[i].0) == 'u' && base_letter(buf[i + 1].0) == 'a' && !qu_u(&buf, i)
        }) && let Some(u) = (0..n).rev().find(|&i| buf[i].0 == 'u' && !qu_u(&buf, i))
        {
            buf[u].0 = 'ư';
            Self::clear_sister_circumflex(&mut buf);
            handled = true;
        }

        // P2: `uo` pair -> `ươ`; both already horned -> escape (undo + literal `w`).
        // VI: cặp `uo` -> `ươ`; cả hai đã móc -> huỷ (trả gốc + `w` literal).
        if !handled
            && let Some(i) = (0..n.saturating_sub(1)).rev().find(|&i| {
                base_letter(buf[i].0) == 'u' && base_letter(buf[i + 1].0) == 'o' && !qu_u(&buf, i)
            })
        {
            if buf[i].0 == 'ư' && buf[i + 1].0 == 'ơ' {
                buf[i].0 = 'u';
                buf[i + 1].0 = 'o';
                literal_w = true;
                *escape = Some(EscapeKind::Horn);
            } else {
                buf[i].0 = 'ư';
                buf[i + 1].0 = 'ơ';
            }
            handled = true;
        }

        // P3: `oa` -> breve on `a`.
        // VI: `oa` -> trăng trên `a`.
        if !handled
            && (0..n.saturating_sub(1))
                .any(|i| base_letter(buf[i].0) == 'o' && base_letter(buf[i + 1].0) == 'a')
            && let Some(a) = (0..n).rev().find(|&i| matches!(buf[i].0, 'a' | 'â'))
        {
            buf[a].0 = 'ă';
            handled = true;
        }

        // P4: escape the last marked vowel only (horn before breve), then emit literal `w`.
        // VI: huỷ nguyên âm có dấu cuối cùng (móc trước trăng), rồi ghi `w` literal.
        if !handled {
            if let Some(horned) = (0..n).rev().find(|&i| matches!(buf[i].0, 'ơ' | 'ư')) {
                // EN: The companion-horn rule clears `ư` before clearing `ơ`.
                // VI: Luật móc đi kèm xoá `ư` trước khi xoá `ơ`.
                if buf[horned].0 == 'ơ' && horned > 0 && buf[horned - 1].0 == 'ư' {
                    buf[horned - 1].0 = 'u';
                }
                buf[horned].0 = if buf[horned].0 == 'ư' { 'u' } else { 'o' };
                literal_w = true;
                *escape = Some(EscapeKind::Horn);
                handled = true;
            } else if let Some(breved) = (0..n).rev().find(|&i| buf[i].0 == 'ă') {
                buf[breved].0 = 'a';
                literal_w = true;
                *escape = Some(EscapeKind::Breve);
                handled = true;
            }
        }

        // P5: standalone `u` -> `ư`; for `uu` the first `u` gets the horn (lưu, cừu).
        // VI: `u` đơn -> `ư`; gặp `uu` thì `u` đầu nhận móc (lưu, cừu).
        if !handled {
            let has_uu = (0..n.saturating_sub(1))
                .any(|i| buf[i].0 == 'u' && buf[i + 1].0 == 'u' && !qu_u(&buf, i));
            let target = if has_uu {
                (0..n).find(|&i| buf[i].0 == 'u' && !qu_u(&buf, i))
            } else {
                (0..n).rev().find(|&i| buf[i].0 == 'u' && !qu_u(&buf, i))
            };
            if let Some(u) = target {
                buf[u].0 = 'ư';
                Self::clear_sister_circumflex(&mut buf);
                handled = true;
            }
        }

        // P6: standalone `o` -> `ơ` (not the `o` of an `oa` already handled above).
        // VI: `o` đơn -> `ơ` (không phải `o` của `oa` đã xử lý ở P3).
        if !handled && let Some(o) = (0..n).rev().find(|&i| buf[i].0 == 'o') {
            buf[o].0 = 'ơ';
            handled = true;
        }

        // P7: standalone `a` -> `ă`.
        // VI: `a` đơn -> `ă`.
        if !handled && let Some(a) = (0..n).rev().find(|&i| buf[i].0 == 'a') {
            buf[a].0 = 'ă';
            handled = true;
        }

        // EN: Nothing matched: `w` stays literal (e.g. `tw`, `giw`, `tinw`).
        // VI: Không luật nào khớp: `w` ở lại literal (vd. `tw`, `giw`, `tinw`).
        if !handled {
            literal_w = true;
        }

        self.restore_buf(&buf);
        if literal_w {
            self.push('w', upper);
        }
    }

    /// EN: Push popped characters back in their original order.
    /// VI: Đẩy các ký tự đã pop trở lại theo đúng thứ tự gốc.
    fn restore_buf(&mut self, buf: &[(char, bool)]) {
        for &(c, upper) in buf {
            self.push(c, upper);
        }
    }

    /// EN: Applies a Telex circumflex key (`a`/`e`/`o`). The matching vowel does not have to be
    /// EN: adjacent: free marking crosses intervening consonants (e.g. `lenehj` → `lệnh`), while
    /// EN: refusing to cross another vowel plus a consonant or a lone non-coda consonant.
    /// VI: Áp phím mũ Telex (`a`/`e`/`o`). Nguyên âm đích không cần liền kề: free-marking đi qua
    /// VI: phụ âm xen giữa (vd. `lenehj` → `lệnh`), nhưng không băng qua nguyên âm khác + phụ âm
    /// VI: hoặc một phụ âm đơn không thể làm coda.
    fn apply_circumflex(&mut self, k: char, upper: bool, escape: &mut Option<EscapeKind>) {
        // EN: Pop the whole buffer so a target before intervening characters can be edited on stack.
        // VI: Pop cả buffer để sửa được đích đứng trước các ký tự xen giữa trên stack.
        let mut buf: ArrayVec<(char, bool), MAX_KEYS> = ArrayVec::new();
        while let Some(item) = self.pop() {
            if buf.try_push(item).is_err() {
                for i in (0..buf.len()).rev() {
                    self.push(buf[i].0, buf[i].1);
                }
                self.push(k, upper);
                return;
            }
        }
        buf[..].reverse();

        // EN: A contiguous triphthong (`oao`, `oai`, `oay`, `oeo`, `uya`, `uyu`) stays literal.
        // VI: Một nguyên âm ba liền nhau (`oao`, `oai`, `oay`, `oeo`, `uya`, `uyu`) giữ literal.
        let n = buf.len();
        if n >= 2
            && is_base_vowel(buf[n - 2].0)
            && is_base_vowel(buf[n - 1].0)
            && is_triphthong(buf[n - 2].0, buf[n - 1].0, k)
        {
            self.restore_buf(&buf);
            self.push(k, upper);
            return;
        }

        let mut consonants = 0usize;
        let mut single_coda: Option<char> = None;
        let mut crossed_other_vowel = false;
        let mut target: Option<usize> = None;
        for i in (0..buf.len()).rev() {
            let c = buf[i].0;
            if is_base_vowel(c) {
                if vowel_family(c) == Some(k) {
                    target = Some(i);
                    break;
                }
                crossed_other_vowel = true;
            } else {
                consonants += 1;
                if consonants == 1 {
                    single_coda = Some(c);
                }
            }
        }

        let mut changed = false;
        if let Some(i) = target {
            match (k, buf[i].0) {
                ('a', 'â') | ('e', 'ê') | ('o', 'ô') => {
                    // EN: Second press on an already marked vowel: revert it and emit literal key.
                    // EN: Adjacent toggle does not set a latch with spell check off; a non-adjacent
                    // EN: toggle does (circumflex escape).
                    // VI: Bấm lại trên nguyên âm đã có mũ: bỏ mũ và ghi phím literal.
                    // VI: Toggle liền kề không đặt khoá khi tắt spell check; toggle không liền kề thì có.
                    let adjacent = i + 1 == buf.len();
                    buf[i].0 = k;
                    self.restore_buf(&buf);
                    self.push(k, upper);
                    if !adjacent {
                        *escape = Some(EscapeKind::Circumflex);
                    }
                    return;
                }
                ('a', 'ă') => {
                    // EN: Switching breve to circumflex is allowed unless another vowel is crossed.
                    // VI: Đổi trăng sang mũ được phép trừ khi băng qua nguyên âm khác.
                    if !crossed_other_vowel {
                        buf[i].0 = 'â';
                        changed = true;
                    }
                }
                ('o', 'ơ') => {
                    // EN: Switching horn to circumflex is always allowed across vowels.
                    // VI: Đổi móc sang mũ luôn được phép khi băng qua nguyên âm.
                    buf[i].0 = 'ô';
                    Self::clear_leading_horn_u(&mut buf, i);
                    changed = true;
                }
                ('a', 'a') | ('e', 'e') | ('o', 'o') => {
                    let cross_vowel_and_consonant = crossed_other_vowel && consonants > 0;
                    let bad_single_coda = !crossed_other_vowel
                        && consonants == 1
                        && !matches!(single_coda, Some('c' | 'k' | 'm' | 'n' | 'p' | 't'));
                    if !cross_vowel_and_consonant && !bad_single_coda {
                        buf[i].0 = match k {
                            'a' => 'â',
                            'e' => 'ê',
                            'o' => 'ô',
                            _ => k,
                        };
                        if k == 'o' {
                            Self::clear_leading_horn_u(&mut buf, i);
                        }
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        self.restore_buf(&buf);
        if !changed {
            self.push(k, upper);
        }
    }

    /// EN: `dd` -> đ; D20 also lets a later `d` mark a leading `d` + vowel, or cancel `đ`.
    /// VI: `dd` -> đ; D20 cho phép `d` sau đánh dấu `d` đầu + nguyên âm, hoặc huỷ `đ`.
    fn apply_d(&mut self, upper: bool, escape: &mut Option<EscapeKind>) {
        let len = usize::from(self.len);
        match self.nth_from_end(0) {
            Some(('đ', u)) => {
                self.pop();
                self.push('d', u);
                self.push('d', upper);
                self.d_spent = true;
                *escape = Some(EscapeKind::Stroke);
            }
            Some(('d', u)) => {
                if len == 1 {
                    self.pop();
                    self.push('đ', u);
                    self.d_spent = true;
                } else if matches!(self.nth_from_end(len - 1), Some(('d', _))) {
                    self.push('d', upper);
                } else {
                    self.pop();
                    self.push('đ', u);
                }
            }
            _ => {
                let first = self.nth_from_end(len.saturating_sub(1));
                let second = if len > 1 {
                    self.nth_from_end(len - 2)
                } else {
                    None
                };
                match (first, second) {
                    (Some(('d', _)), Some((c, _))) if is_base_vowel(c) && !self.d_spent => {
                        self.replace_first('đ');
                        self.d_spent = true;
                    }
                    (Some(('đ', _)), _) => {
                        self.replace_first('d');
                        self.push('d', upper);
                        self.d_spent = true;
                        *escape = Some(EscapeKind::Stroke);
                    }
                    _ => self.push('d', upper),
                }
            }
        }
    }
}

/// EN: Apply one key to the raw buffer (no tone yet); accepts at most `MAX_KEYS` keys.
/// EN: A longer slice violates the contract and trips a debug assertion.
/// VI: Áp một phím vào buffer gốc (chưa có dấu thanh); nhận tối đa `MAX_KEYS` phím.
/// VI: Slice dài hơn vi phạm hợp đồng và sẽ chạm debug assertion.
///
/// Tra ve `(chuoi goc, dau thanh, mask hoa)`. Case cua ky tu ket qua lay tu **ky tu dang
/// duoc go**, con cac phim modifier (`w`, phim dau, ky tu thu hai cua `aa`/`dd`) khong dong
/// gộp case — đúng hành vi oracle ghi tại [`docs/09` ca #20](../../docs/09-do-phu-engine.md).
pub fn fold(keys: &[char]) -> (ArrayString<MAX_BASE>, Option<Tone>, CaseMask) {
    debug_assert!(
        keys.len() <= MAX_KEYS,
        "fold accepts at most {MAX_KEYS} keys, got {}",
        keys.len()
    );
    let mut base = Base::new();
    let mut tone: Option<Tone> = None;
    let mut escape: Option<EscapeKind> = None;
    let mut opaque = false;

    for &raw in keys {
        // EN: Keep characters with non-1:1 case mappings verbatim so literal input is preserved.
        // VI: Giữ nguyên ký tự có ánh xạ hoa/thường không 1-1 để bảo toàn đầu vào literal.
        let Some((k, upper)) = fold_case(raw) else {
            base.push(raw, false);
            continue;
        };

        // EN: Once precomposed/combining input appears, keep the rest literal to preserve it.
        // VI: Khi đã có ký tự dựng sẵn/dấu tổ hợp, giữ phần còn lại literal để bảo toàn.
        if opaque {
            base.push(k, upper);
            continue;
        }
        if is_opaque_input(k) {
            base.push(k, upper);
            opaque = true;
            continue;
        }

        if tone_key(k).is_some() {
            // EN: An active tone/horn/breve/stroke escape blocks the next tone; a circumflex
            // EN: escape lets the tone through.
            // VI: Escape kiểu dấu/móc/trăng/nét chặn phím dấu kế tiếp; escape kiểu mũ cho
            // VI: phím dấu đi qua.
            if escape.is_some_and(|kind| kind != EscapeKind::Circumflex) {
                base.push(k, upper);
            } else {
                base.apply_tone_key(k, upper, &mut tone, &mut escape);
            }
            continue;
        }

        // EN: Any active escape blocks the next Telex modifier as a literal key.
        // VI: Mọi escape đang hoạt động biến phím modifier Telex kế tiếp thành literal.
        if escape.is_some() && matches!(k, 'w' | 'a' | 'e' | 'o' | 'd') {
            base.push(k, upper);
            continue;
        }

        match k {
            'z' if base.has_vowel() && tone.is_some() => tone = None,
            'w' => base.apply_w(upper, &mut escape),
            'a' | 'e' | 'o' => base.apply_circumflex(k, upper, &mut escape),
            'd' => base.apply_d(upper, &mut escape),
            _ => base.push(k, upper),
        }
    }

    (base.s, tone, base.upper)
}

/// Vi tri cua cum nguyen am **cuoi cung** trong `base`, dang `[start, end)`.
/// Rong khi khong co nguyen am nao.
fn last_vowel_run(base: &str) -> (usize, usize) {
    let mut start = 0usize;
    let mut end = 0usize;
    let mut in_run = false;
    for (i, c) in base.chars().enumerate() {
        if is_base_vowel(c) {
            if !in_run {
                start = i;
                in_run = true;
            }
            end = i + 1;
        } else {
            in_run = false;
        }
    }
    (start, end)
}

/// Nhanh du phong: chuoi khong tach duoc thanh am tiet (onset la khong co trong bang, vi du "tt").
///
/// Khong chan gi (R7), nhung van dat dau nhu mot am tiet that: tim **cum nguyen am cuoi cung**
/// va dung bang dat dau chung, thay vi "nguyen am dau tien".
/// Theo dữ liệu oracle: `TTieengs` -> `TTiếng` (dấu trên ê, không phải trên i) — ca #208.
fn render_unsplit(
    base: &str,
    tone: Option<Tone>,
    case: CaseMask,
    cfg: RenderCfg,
) -> ArrayString<MAX_OUT> {
    let total = base.chars().count();
    let (start, end) = last_vowel_run(base);
    let tone_at = if end > start {
        let mut run: ArrayString<MAX_BASE> = ArrayString::new();
        for c in base.chars().skip(start).take(end - start) {
            if run.try_push(c).is_err() {
                // EN: The vowel run is a substring of a valid base (at most MAX_KEYS chars).
                // VI: Cụm nguyên âm là chuỗi con của buffer gốc hợp lệ (tối đa MAX_KEYS ký tự).
                debug_assert!(false, "vowel run exceeds MAX_BASE={MAX_BASE}");
                break;
            }
        }
        let has_coda = end < total && base.chars().skip(end).all(char::is_alphabetic);
        Some(start + tone_pos(&run, has_coda, cfg.style))
    } else {
        None
    };

    let mut out: ArrayString<MAX_OUT> = ArrayString::new();
    for (i, c) in base.chars().enumerate() {
        let c = if Some(i) == tone_at {
            crate::tone::apply(c, tone)
        } else {
            c
        };
        push_char(&mut out, apply_case(c, case.is_upper(i)), cfg.compound);
    }
    out
}

/// EN: Main path: key string -> display string. Accepts at most `MAX_KEYS` keys; the output
/// EN: capacity `MAX_OUT` covers NFC (4 bytes/char) and NFD (up to 12 bytes/char) for that bound.
/// VI: Đường đi chính: chuỗi phím -> chuỗi hiển thị. Nhận tối đa `MAX_KEYS` phím; sức chứa `MAX_OUT`
/// VI: đủ cho NFC (4 byte/ký tự) và NFD (tối đa 12 byte/ký tự) trong giới hạn đó.
pub fn words_from_keys(keys: &[char], cfg: RenderCfg) -> ArrayString<MAX_OUT> {
    let (base, tone, case) = fold(keys);
    match Syllable::split(&base) {
        Some(mut syl) => {
            syl.tone = tone;
            render(&syl, cfg, case)
        }
        None => render_unsplit(&base, tone, case, cfg),
    }
}

/// EN: True when the char is an a/o/u vowel (plain or marked).
/// VI: Đúng khi ký tự là nguyên âm a/o/u (trơn hoặc có dấu).
fn is_ao_u(c: char) -> bool {
    matches!(c, 'a' | 'ă' | 'â' | 'o' | 'ô' | 'ơ' | 'u' | 'ư')
}

/// EN: Unmarked base letter of a marked vowel.
/// VI: Chữ gốc không dấu của một nguyên âm có dấu.
fn base_letter(c: char) -> char {
    match c {
        'ă' | 'â' => 'a',
        'ê' => 'e',
        'ô' | 'ơ' => 'o',
        'ư' => 'u',
        other => other,
    }
}

/// EN: Plain base vowel of a circumflex modifier key, or `None` when `c` is not a/e/o.
/// VI: Nguyên âm gốc không dấu của phím mũ, hoặc `None` khi `c` không phải a/e/o.
fn vowel_family(c: char) -> Option<char> {
    match c {
        'a' | 'ă' | 'â' => Some('a'),
        'e' | 'ê' => Some('e'),
        'o' | 'ô' | 'ơ' => Some('o'),
        _ => None,
    }
}

/// EN: Vietnamese triphthongs whose last two vowels must not be collapsed by free marking.
/// VI: Các bộ ba nguyên âm mà hai nguyên âm cuối không được gộp bởi free-marking.
fn is_triphthong(v1: char, v2: char, v3: char) -> bool {
    matches!(
        (base_letter(v1), base_letter(v2), v3),
        ('o', 'a', 'i' | 'o' | 'y') | ('o', 'e', 'o') | ('u', 'y', 'a' | 'u')
    )
}

/// EN: `u` at index `i` belongs to the QU onset and is never a modifier target.
/// VI: `u` tại vị trí `i` thuộc onset QU, không bao giờ là đích của modifier.
fn qu_u(buf: &[(char, bool)], i: usize) -> bool {
    i > 0 && buf[i - 1].0 == 'q' && matches!(buf[i].0, 'u' | 'ư')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tone::Style;

    fn t(keys: &str) -> String {
        let k: Vec<char> = keys.chars().collect();
        words_from_keys(&k, RenderCfg::default()).to_string()
    }

    #[test]
    fn a3_double_vowel_folds() {
        assert_eq!(t("aa"), "â");
        assert_eq!(t("ee"), "ê");
        assert_eq!(t("oo"), "ô");
        assert_eq!(t("dduowng"), "đương");
    }

    #[test]
    fn a3_w_after_a_o_u() {
        assert_eq!(t("aw"), "ă");
        assert_eq!(t("ow"), "ơ");
        assert_eq!(t("uw"), "ư");
        assert_eq!(t("uow"), "ươ");
    }

    #[test]
    fn a3_escape_latch_after_tone_cancel() {
        // EN: Escape latch keeps the next tone/modifier literal; tone cancellations lock it.
        // VI: Khoá escape giữ phím dấu/modifier kế tiếp literal; huỷ dấu thì khoá lại.
        assert_eq!(t("asss"), "ass");
        assert_eq!(t("assf"), "asf");
    }

    #[test]
    fn a3_escape_latch_after_w_escape() {
        // EN: After a horn/breve escape, the next key (even a tone key) is literal.
        // VI: Sau escape móc/trăng, phím kế tiếp (kể cả phím dấu) là literal.
        assert_eq!(t("awws"), "aws");
        assert_eq!(t("awww"), "aww");
        assert_eq!(t("awwa"), "awa");
        assert_eq!(t("uowws"), "uows");
        assert_eq!(t("uowww"), "uoww");
    }

    #[test]
    fn a3_escape_latch_after_d_escape() {
        // EN: Cancelling `đ` locks following tone/modifier keys; forward typing keeps them literal.
        // VI: Huỷ `đ` khoá phím dấu/modifier kế tiếp; khi gõ xuôi chúng vẫn là literal.
        assert_eq!(t("ddids"), "dids");
        assert_eq!(t("didd"), "did");
        assert_eq!(t("diddd"), "didd");
    }

    #[test]
    fn a3_circumflex_toggle_allowed_with_coda() {
        // EN: Reference behavior allows removing/switching circumflex even with coda or crossed vowel;
        // EN: a non-adjacent toggle locks the next modifier, but a tone still applies.
        // VI: Cho bỏ/đổi mũ dù có coda hay băng qua nguyên âm; toggle không liền kề
        // VI: khoá modifier kế tiếp, còn phím dấu vẫn áp dụng.
        assert_eq!(t("baaga"), "baga");
        assert_eq!(t("baagas"), "bagá");
        assert_eq!(t("baaba"), "baba");
        assert_eq!(t("baabaa"), "babaa");
        assert_eq!(t("baania"), "bania");
        assert_eq!(t("awoa"), "ăoa");
        assert_eq!(t("eawia"), "eăia");
    }

    #[test]
    fn a3_w_horn_clears_sister_circumflex() {
        // EN: Horn-ing `u` in P1/P5 also removes the circumflex of the sister `a`.
        // VI: Móc `u` ở P1/P5 cũng bỏ mũ của `a` đi kèm.
        assert_eq!(t("uaaw"), "ưa");
        assert_eq!(t("aauw"), "aư");
        assert_eq!(t("UAAW"), "ƯA");
    }

    #[test]
    fn a3_circumflex_clears_companion_horn_u() {
        // EN: Applying circumflex to `o`/`ơ` removes the horn of a preceding `ư`.
        // VI: Áp mũ lên `o`/`ơ` xoá móc của `ư` đứng ngay trước.
        assert_eq!(t("uowo"), "uô");
        assert_eq!(t("uowoo"), "uoo");
        assert_eq!(t("uwoo"), "uô");
    }

    #[test]
    fn a3_w_escape_clears_last_marked_vowel_only() {
        // EN: P4 clears only the last horned/breved vowel, not every marked vowel.
        // VI: P4 chỉ xoá nguyên âm có dấu cuối cùng, không xoá mọi nguyên âm có dấu.
        assert_eq!(t("owuaww"), "ơuaw");
        assert_eq!(t("owuawws"), "ơuaws");
    }

    #[test]
    fn a3_unicode_case_preserves_non_bijective() {
        // EN: Characters whose Unicode case mapping is not 1:1 stay literal, not truncated.
        // VI: Ký tự có ánh xạ hoa/thường Unicode không 1-1 được giữ literal, không bị cắt.
        for keys in ["İ", "ẞ", "ǅ", "ǈ", "Ǆ", "ǆ", "ᾈ", "İs", "ẞs", "ǅs"] {
            assert_eq!(t(keys), keys, "literal must be preserved: {keys:?}");
        }
    }

    #[test]
    fn a3_precomposed_and_nfd_input_stays_literal() {
        // EN: Precomposed accented vowels and combining marks are preserved; later marks stay literal.
        // VI: Nguyên âm dựng sẵn có dấu và dấu tổ hợp được giữ nguyên; phím dấu sau đó là literal.
        for keys in ["việj", "việtj", "Ệj", "Ệjs", "vệj", "mệj"] {
            assert_eq!(
                t(keys),
                keys,
                "precomposed input must be preserved: {keys:?}"
            );
        }
        let nfd = "e\u{0323}\u{0302}s";
        assert_eq!(t(nfd), nfd);
        assert_eq!(t("e\u{0323}\u{0302}"), "e\u{0323}\u{0302}");
    }

    #[test]
    fn a3_w_literal_without_vowel() {
        assert_eq!(t("w"), "w");
        assert_eq!(t("tw"), "tw");
    }

    #[test]
    fn a3_w_after_coda() {
        // Quy ước oracle: `w` sau phụ âm cuối vẫn là modifier (docs/09 ca #21).
        assert_eq!(t("tuongw"), "tương");
        assert_eq!(t("tuongwf"), "tường");
        assert_eq!(t("truongwf"), "trường");
        assert_eq!(t("thuongwf"), "thường");
        assert_eq!(t("uongw"), "ương");
        assert_eq!(t("banw"), "băn");
        assert_eq!(t("banws"), "bắn");
        // Coda giu nguyen, khong bi coi la nguyen am.
        assert_eq!(t("tuongwfz"), "tương");
        // `w` lan nua: huy modifier, `w` thanh literal (nhu luat 2).
        assert_eq!(t("tuongww"), "tuongw");
        // Khong co nguyen am nao -> van literal.
        assert_eq!(t("tnghw"), "tnghw");
        // Tu chi co nguyen am khong thuoc a/o/u -> literal.
        assert_eq!(t("tinw"), "tinw");
    }

    #[test]
    fn a3_w_after_coda_giu_case() {
        assert_eq!(t("TuongwF"), "Tường");
        assert_eq!(t("TUONGWF"), "TƯỜNG");
    }

    /// EN: `w` scans the whole vowel run, so a late `w` still marks an earlier vowel.
    /// VI: `w` quét cả cụm nguyên âm, nên `w` gõ muộn vẫn đánh dấu được nguyên âm đứng trước.
    #[test]
    fn a3_w_quet_ca_cum_nguyen_am() {
        // EN: The bug found by hand typing on 2026-12-09: `uoi` + late w.
        // VI: Lỗi phát hiện khi gõ tay 2026-12-09: `uoi` + w gõ muộn.
        assert_eq!(t("nguoiw"), "ngươi");
        assert_eq!(t("nguoiwf"), "người");
        assert_eq!(t("muoiwf"), "mười");
        // EN: `ua` pair, `uu` pair and standalone vowels follow the same whole-buffer scan.
        // VI: Cặp `ua`, cặp `uu` và nguyên âm đơn đi theo cùng cách quét cả buffer.
        assert_eq!(t("buaw"), "bưa");
        assert_eq!(t("luuw"), "lưu");
        assert_eq!(t("khoiw"), "khơi");
        assert_eq!(t("aiw"), "ăi");
        // EN: QU onset and no a/o/u vowel keep `w` literal.
        // VI: Onset QU và buffer không có a/o/u thì `w` vẫn literal.
        assert_eq!(t("quaw"), "quă");
        assert_eq!(t("giw"), "giw");
    }

    #[test]
    fn a3_brackets_literal() {
        assert_eq!(t("["), "[");
        assert_eq!(t("]"), "]");
    }

    #[test]
    fn a3_tone_keys() {
        assert_eq!(t("as"), "á");
        assert_eq!(t("af"), "à");
        assert_eq!(t("ar"), "ả");
        assert_eq!(t("ax"), "ã");
        assert_eq!(t("aj"), "ạ");
        assert_eq!(t("asz"), "a");
    }

    #[test]
    fn a6_style_changes_open_syllable() {
        let k: Vec<char> = "hoas".chars().collect();
        let classic = words_from_keys(
            &k,
            RenderCfg {
                style: Style::Classic,
                compound: false,
            },
        )
        .to_string();
        let modern = words_from_keys(
            &k,
            RenderCfg {
                style: Style::Modern,
                compound: false,
            },
        )
        .to_string();
        assert_eq!(classic, "hóa");
        assert_eq!(modern, "hoá");
    }

    #[test]
    fn b5_fold_keeps_32_four_byte_alphanumeric_keys() {
        let keys: Vec<char> = "𐐨".repeat(MAX_KEYS).chars().collect();
        assert_eq!(keys.len(), MAX_KEYS);
        assert!(
            keys.iter()
                .all(|c| c.is_alphanumeric() && c.len_utf8() == 4)
        );
        let (base, _, _) = fold(&keys);
        assert_eq!(base.chars().count(), MAX_KEYS);
        assert_eq!(base.len(), MAX_BASE);
        assert_eq!(base.as_str(), "𐐨".repeat(MAX_KEYS));
    }
}
