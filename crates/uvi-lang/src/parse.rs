//! Tach mot am tiet thanh onset / van / coda.

use arrayvec::ArrayString;

use crate::tone::{CODAS, ONSETS, Style, Tone, is_base_vowel};

pub const MAX_SYL: usize = 24;

/// Mot am tiet da tach. `tone` la None khi chua co dau thanh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Syllable {
    pub onset: ArrayString<MAX_SYL>,
    pub vowel: ArrayString<MAX_SYL>,
    pub coda: ArrayString<MAX_SYL>,
    pub tone: Option<Tone>,
}

impl Syllable {
    /// Tach `base` (da bo dau thanh) thanh onset/van/coda.
    ///
    /// Tra `None` neu khong tach duoc — hien tai khong dung `None` de chan tu (R7),
    /// nhung giu `Option` de sau nay them A8/C1 khong phai doi signature.
    pub fn split(base: &str) -> Option<Syllable> {
        if base.is_empty() {
            return None;
        }
        for onset in ONSETS {
            if !base.starts_with(onset) {
                continue;
            }
            let rest = &base[onset.len()..];
            if rest.is_empty() {
                continue;
            }
            for coda in CODAS {
                if !rest.ends_with(coda) {
                    continue;
                }
                let vowel = &rest[..rest.len() - coda.len()];
                if vowel.is_empty() || !vowel.chars().all(is_base_vowel) {
                    continue;
                }
                let mut s = Syllable {
                    onset: ArrayString::new(),
                    vowel: ArrayString::new(),
                    coda: ArrayString::new(),
                    tone: None,
                };
                s.onset.try_push_str(onset).ok()?;
                s.vowel.try_push_str(vowel).ok()?;
                s.coda.try_push_str(coda).ok()?;
                return Some(s);
            }
        }
        None
    }

    pub fn has_coda(&self) -> bool {
        !self.coda.is_empty()
    }

    /// Vi tri dat dau trong `vowel` theo kieu dat dau.
    pub fn tone_index(&self, style: Style) -> usize {
        crate::tone::tone_pos(&self.vowel, self.has_coda(), style)
    }

    /// Do dai cua am tiet khi da render (uoc luong, dung de cap phat).
    pub fn len(&self) -> usize {
        self.onset.len() + self.vowel.len() + self.coda.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(w: &str) -> (String, String, String) {
        let s = Syllable::split(w).expect("phai tach duoc");
        (s.onset.to_string(), s.vowel.to_string(), s.coda.to_string())
    }

    #[test]
    fn splits_common_words() {
        assert_eq!(parts("truong"), ("tr".into(), "uo".into(), "ng".into()));
        assert_eq!(parts("giay"), ("gi".into(), "ay".into(), String::new()));
        assert_eq!(parts("qua"), ("qu".into(), "a".into(), String::new()));
        assert_eq!(parts("gi"), ("g".into(), "i".into(), String::new()));
        // "quyen" tach ra qu + ye + n (coda n) — hop le, va la cach viet cua "quyên"
        assert_eq!(parts("quyen"), ("qu".into(), "ye".into(), "n".into()));
    }

    #[test]
    fn gi_is_onset_only_when_a_vowel_follows() {
        assert_eq!(parts("giu").0, "gi");
        assert_eq!(parts("gin").0, "g");
    }
}
