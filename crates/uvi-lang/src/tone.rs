//! Dau thanh, nguyen am, va quy tac dat dau (A6).
//!
//! Mot bang duy nhat cho ca hai chieu: `apply` (nguyen am + dau -> ky tu dung san)
//! va `strip` (ky tu dung san -> nguyen am goc + dau). Nho vay khong the lech giua hai chieu.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Sac,
    Huyen,
    Hoi,
    Nga,
    Nang,
}

impl Tone {
    fn index(self) -> usize {
        match self {
            Tone::Sac => 0,
            Tone::Huyen => 1,
            Tone::Hoi => 2,
            Tone::Nga => 3,
            Tone::Nang => 4,
        }
    }

    pub fn from_index(i: usize) -> Option<Tone> {
        Some(match i {
            0 => Tone::Sac,
            1 => Tone::Huyen,
            2 => Tone::Hoi,
            3 => Tone::Nga,
            4 => Tone::Nang,
            _ => return None,
        })
    }
}

/// Kieu dat dau cho am tiet mo co cum `oa` / `oe` / `uy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// `hoa` -> `hòa`, `thuy` -> `thúy`, `khoe` -> `khỏe`
    Classic,
    /// `hoa` -> `hoà`, `thuy` -> `thuý`, `khoe` -> `khoẻ`
    Modern,
}

/// 12 nguyen am co ban, moi nguyen am 5 dau thanh theo thu tu Sac/Huyen/Hoi/Nga/Nang.
const VOWELS: &[(char, [char; 5])] = &[
    ('a', ['á', 'à', 'ả', 'ã', 'ạ']),
    ('ă', ['ắ', 'ằ', 'ẳ', 'ẵ', 'ặ']),
    ('â', ['ấ', 'ầ', 'ẩ', 'ẫ', 'ậ']),
    ('e', ['é', 'è', 'ẻ', 'ẽ', 'ẹ']),
    ('ê', ['ế', 'ề', 'ể', 'ễ', 'ệ']),
    ('i', ['í', 'ì', 'ỉ', 'ĩ', 'ị']),
    ('o', ['ó', 'ò', 'ỏ', 'õ', 'ọ']),
    ('ô', ['ố', 'ồ', 'ổ', 'ỗ', 'ộ']),
    ('ơ', ['ớ', 'ờ', 'ở', 'ỡ', 'ợ']),
    ('u', ['ú', 'ù', 'ủ', 'ũ', 'ụ']),
    ('ư', ['ứ', 'ừ', 'ử', 'ữ', 'ự']),
    ('y', ['ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ']),
];

pub fn is_vowel(c: char) -> bool {
    VOWELS.iter().any(|(b, _)| *b == c) || strip(c).is_some_and(|(_, t)| t.is_some())
}

pub fn is_base_vowel(c: char) -> bool {
    VOWELS.iter().any(|(b, _)| *b == c)
}

/// Ky tu -> (nguyen am goc, dau thanh neu co). `None` neu khong phai nguyen am.
pub fn strip(c: char) -> Option<(char, Option<Tone>)> {
    if let Some((b, _)) = VOWELS.iter().find(|(b, _)| *b == c) {
        return Some((*b, None));
    }
    for (base, marks) in VOWELS {
        if let Some(i) = marks.iter().position(|m| *m == c) {
            return Some((*base, Some(Tone::from_index(i)?)));
        }
    }
    None
}

/// Nguyen am goc + dau thanh -> ky tu dung san. Neu `tone` la `None` thi tra lai chinh `v`.
pub fn apply(v: char, tone: Option<Tone>) -> char {
    match tone {
        None => v,
        Some(t) => VOWELS
            .iter()
            .find(|(b, _)| *b == v)
            .map_or(v, |(_, marks)| marks[t.index()]),
    }
}

/// Onset, dai truoc ngan sau.
pub const ONSETS: &[&str] = &[
    "ngh", "ng", "nh", "ch", "gh", "gi", "kh", "ph", "th", "tr", "qu", "b", "c", "d", "đ", "g",
    "h", "k", "l", "m", "n", "p", "r", "s", "t", "v", "x", "",
];

/// Coda, dai truoc ngan sau.
pub const CODAS: &[&str] = &["ng", "nh", "ch", "c", "m", "n", "p", "t", ""];

/// Vi tri dat dau trong van (tinh theo ky tu, tinh ca vi tri 0).
///
/// Thu tu kiem tra quan trong: `ê` truoc `ơ` truoc `ô` — vi `ươ` phai dat tren `ơ`,
/// `uô` tren `ô`, `iê`/`yê` tren `ê`.
///
/// Khong cap phat: duong hook goi ham nay moi phim (R12), nen khong duoc tao `Vec`.
pub fn tone_pos(vowel: &str, has_coda: bool, style: Style) -> usize {
    for marked in ['ê', 'ơ', 'ô', 'â', 'ă', 'ư'] {
        if let Some(i) = vowel.chars().position(|c| c == marked) {
            return i;
        }
    }
    match vowel.chars().count() {
        0 | 1 => 0,
        2 => {
            let special = matches!(vowel, "oa" | "oe" | "uy");
            if special && !has_coda {
                match style {
                    Style::Classic => 0,
                    Style::Modern => 1,
                }
            } else {
                usize::from(has_coda)
            }
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_and_strip_roundtrip() {
        for (base, marks) in VOWELS {
            for (i, m) in marks.iter().enumerate() {
                let t = Tone::from_index(i).unwrap();
                assert_eq!(apply(*base, Some(t)), *m);
                assert_eq!(strip(*m), Some((*base, Some(t))));
            }
            assert_eq!(strip(*base), Some((*base, None)));
        }
    }

    #[test]
    fn tone_position_rules() {
        assert_eq!(tone_pos("ươ", true, Style::Classic), 1);
        assert_eq!(tone_pos("uô", true, Style::Classic), 1);
        assert_eq!(tone_pos("iê", true, Style::Classic), 1);
        assert_eq!(tone_pos("oa", false, Style::Classic), 0);
        assert_eq!(tone_pos("oa", false, Style::Modern), 1);
        assert_eq!(tone_pos("oa", true, Style::Modern), 1); // toan: co coda thi ca hai kieu nhu nhau
        assert_eq!(tone_pos("uyu", false, Style::Classic), 1);
    }
}
