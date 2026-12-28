//! Render am tiet ra chuoi theo bang ma.

use arrayvec::ArrayString;
use unicode_normalization::UnicodeNormalization;

use crate::case::CaseMask;
use crate::parse::Syllable;
use crate::tone::{Style, Tone, apply};
use crate::typed::MAX_KEYS;

/// EN: Byte capacity of rendered text: `MAX_KEYS` keys, each NFC char at most 4 UTF-8 bytes
/// EN: (worst-case NFD expansion of an alphanumeric char is 12 bytes), so `MAX_KEYS * 12`.
/// VI: Sức chứa byte của chữ render: `MAX_KEYS` phím, mỗi ký tự NFC tối đa 4 byte UTF-8
/// VI: (NFD của một ký tự alphanumeric xấu nhất là 12 byte), nên lấy `MAX_KEYS * 12`.
pub const MAX_OUT: usize = MAX_KEYS * 12;

/// Cau hinh render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderCfg {
    /// Kieu dat dau (A6).
    pub style: Style,
    /// Bang ma: `false` = Unicode dung san (B1), `true` = Unicode to hop / NFD (B4).
    pub compound: bool,
}

impl Default for RenderCfg {
    fn default() -> Self {
        Self {
            style: Style::Classic,
            compound: false,
        }
    }
}

/// Dat dau vao dung vi tri trong van, roi ghep onset + van + coda.
///
/// `case` la mask hoa theo vi tri ky tu trong chuoi goc (ca #20). `CaseMask::NONE` = chu thuong.
pub fn render(syl: &Syllable, cfg: RenderCfg, case: CaseMask) -> ArrayString<MAX_OUT> {
    let idx = syl.tone_index(cfg.style);
    let onset_len = syl.onset.chars().count();
    let vowel_len = syl.vowel.chars().count();
    let vowel_off = onset_len;
    let coda_off = onset_len + vowel_len;
    let mut out: ArrayString<MAX_OUT> = ArrayString::new();

    for (i, ch) in syl.onset.chars().enumerate() {
        push_out(&mut out, apply_case(ch, case.is_upper(i)));
    }

    for (j, ch) in syl.vowel.chars().enumerate() {
        let t = if j == idx { syl.tone } else { None };
        let c = apply_case(apply(ch, t), case.is_upper(vowel_off + j));
        push_char(&mut out, c, cfg.compound);
    }

    for (k, ch) in syl.coda.chars().enumerate() {
        push_out(&mut out, apply_case(ch, case.is_upper(coda_off + k)));
    }
    out
}

/// EN: Push one char, failing loudly in debug builds if the output is full.
/// VI: Đẩy một ký tự, báo lỗi rõ ở bản debug nếu đầu ra đầy.
fn push_out(out: &mut ArrayString<MAX_OUT>, ch: char) {
    if out.try_push(ch).is_err() {
        debug_assert!(false, "render output exceeds MAX_OUT={MAX_OUT}");
    }
}

/// EN: Push one char into `out`, decomposed to NFD in Compound mode.
/// EN: Callers stay within `MAX_OUT` when they feed at most `MAX_KEYS` alphanumeric keys.
/// VI: Đẩy một ký tự vào `out`, phân rã NFD ở bảng mã Compound.
/// VI: Bên gọi không vượt `MAX_OUT` khi đưa tối đa `MAX_KEYS` phím alphanumeric.
pub(crate) fn push_char(out: &mut ArrayString<MAX_OUT>, ch: char, compound: bool) {
    if compound {
        for d in ch.nfd() {
            push_out(out, d);
        }
    } else {
        push_out(out, ch);
    }
}

/// EN: Uppercase one character; if the Unicode mapping expands to several characters, keep it.
/// VI: Viết hoa một ký tự; nếu ánh xạ Unicode mở rộng thành nhiều ký tự thì giữ nguyên ký tự đó.
pub(crate) fn apply_case(ch: char, upper: bool) -> char {
    if !upper || ch.is_uppercase() {
        return ch;
    }
    // EN: Do not silently drop characters when Unicode uppercasing expands (e.g. `ß`).
    // VI: Không âm thầm cắt ký tự khi ánh xạ Unicode khi viết hoa mở rộng thành nhiều ký tự.
    let mut mapped = ch.to_uppercase();
    let first = mapped.next().unwrap_or(ch);
    if mapped.next().is_some() { ch } else { first }
}

/// Dat dau thanh len mot am tiet da co san (dung cho test va cho duong doc lai).
pub fn apply_tone(syl: &mut Syllable, tone: Option<Tone>) {
    syl.tone = tone;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::Syllable;
    use unicode_normalization::UnicodeNormalization;

    fn word(base: &str, tone: Option<Tone>, style: Style, compound: bool) -> String {
        let mut s = Syllable::split(base).expect("tach duoc");
        s.tone = tone;
        render(&s, RenderCfg { style, compound }, CaseMask::NONE).to_string()
    }

    #[test]
    fn renders_tones_in_both_styles() {
        assert_eq!(word("hoa", Some(Tone::Huyen), Style::Classic, false), "hòa");
        assert_eq!(word("hoa", Some(Tone::Huyen), Style::Modern, false), "hoà");
        assert_eq!(word("thuy", Some(Tone::Sac), Style::Classic, false), "thúy");
        assert_eq!(word("thuy", Some(Tone::Sac), Style::Modern, false), "thuý");
        assert_eq!(
            word("dươc", Some(Tone::Nang), Style::Classic, false),
            "dược"
        );
        assert_eq!(
            word("khuyu", Some(Tone::Hoi), Style::Classic, false),
            "khuỷu"
        );
    }

    #[test]
    fn compound_decomposes_to_nfd() {
        let nfd = word("viêt", Some(Tone::Nang), Style::Classic, true);
        // v i e 0302 0323 t
        // NFD sap xep combining mark theo ccc tang dan: dot below (220) truoc circumflex (230)
        let want: String = "vie\u{0323}\u{0302}t".to_string();
        assert_eq!(nfd, want);
    }

    #[test]
    fn b5_push_char_keeps_32_nfd_e_characters() {
        let mut nfc: ArrayString<MAX_OUT> = ArrayString::new();
        let mut nfd: ArrayString<MAX_OUT> = ArrayString::new();
        for _ in 0..MAX_KEYS {
            push_char(&mut nfc, 'ệ', false);
            push_char(&mut nfd, 'ệ', true);
        }
        assert_eq!(nfc.chars().count(), MAX_KEYS);
        assert_eq!(nfc.len(), MAX_KEYS * 'ệ'.len_utf8());
        let expected_nfd = "e\u{0323}\u{0302}".repeat(MAX_KEYS);
        assert_eq!(nfd.as_str(), expected_nfd);
        assert_eq!(nfd.chars().count(), MAX_KEYS * 3);
        assert_eq!(nfd.len(), MAX_KEYS * 5);
        let roundtrip: String = nfd.as_str().nfc().collect();
        assert_eq!(roundtrip, nfc.as_str());
    }

    #[test]
    fn b5_max_out_holds_worst_case_nfd_for_32_alphanumeric_chars() {
        let mut worst_char = 'a';
        let mut worst_bytes = 0usize;
        for code in 0..=0x0010_FFFFu32 {
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            if !c.is_alphanumeric() {
                continue;
            }
            let bytes: usize = c.nfd().map(char::len_utf8).sum();
            if bytes > worst_bytes {
                worst_bytes = bytes;
                worst_char = c;
            }
        }
        assert!(
            worst_bytes <= 12,
            "worst alphanumeric char {worst_char:?} needs {worst_bytes} NFD bytes"
        );
        assert!(MAX_OUT >= MAX_KEYS * worst_bytes);

        let mut out: ArrayString<MAX_OUT> = ArrayString::new();
        for _ in 0..MAX_KEYS {
            push_char(&mut out, worst_char, true);
        }
        assert_eq!(out.len(), MAX_KEYS * worst_bytes);
        let roundtrip: String = out.as_str().nfc().collect();
        assert_eq!(roundtrip, worst_char.to_string().repeat(MAX_KEYS));
    }

    #[test]
    fn case_is_applied_per_position() {
        let mut s = Syllable::split("truong").expect("tach duoc");
        s.tone = None;
        let m = CaseMask::NONE.with_upper(0).with_upper(2);
        let out = render(
            &s,
            RenderCfg {
                style: Style::Classic,
                compound: false,
            },
            m,
        )
        .to_string();
        assert_eq!(out, "TrUong");
    }

    #[test]
    fn apply_case_keeps_expanding_uppercase() {
        // EN: A multi-character uppercase mapping is not truncated to its first character.
        // VI: Ánh xạ viết hoa nhiều ký tự không bị cắt còn ký tự đầu tiên.
        assert_eq!(apply_case('ß', true), 'ß');
    }
}
