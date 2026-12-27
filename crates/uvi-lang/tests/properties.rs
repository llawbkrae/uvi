//! Property test tren toan bo fixture (khong can thu vien proptest).

use std::fs;

use unicode_normalization::UnicodeNormalization;

use uvi_lang::parse::Syllable;
use uvi_lang::{CaseMask, RenderCfg, Style, render, words_from_keys};
use uvi_lang::{Tone, tone};

fn rows() -> Vec<String> {
    let raw = fs::read_to_string("tests/fixtures/oracle.tsv").expect("doc oracle.tsv");
    let mut v = Vec::new();
    for line in raw.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 4 || p[2] == "?" || p.get(4).is_some_and(|n| n.contains('x')) {
            continue;
        }
        v.push(p[1].to_string());
    }
    v
}

fn render_with(telex: &str, style: Style, compound: bool) -> String {
    let keys: Vec<char> = telex.chars().collect();
    words_from_keys(&keys, RenderCfg { style, compound }).to_string()
}

/// B4: dang to hop (NFD) sau khi NFC phai bang dang dung san (B1).
#[test]
fn nfd_nfc_roundtrip_tren_moi_tu() {
    for telex in rows() {
        let nfc = render_with(&telex, Style::Classic, false);
        let nfd = render_with(&telex, Style::Classic, true);
        let back: String = nfd.nfc().collect();
        assert_eq!(back, nfc, "telex={telex}");
    }
}

/// parse -> render phai on dinh: bo dau, tach am tiet, dat lai dau -> ra dung chuoi cu.
#[test]
fn parse_roi_render_on_dinh() {
    for telex in rows() {
        let out = render_with(&telex, Style::Classic, false);
        let mut base = String::new();
        let mut tone: Option<Tone> = None;
        for c in out.chars() {
            match tone::strip(c) {
                Some((b, t)) => {
                    base.push(b);
                    if t.is_some() {
                        tone = t;
                    }
                }
                None => base.push(c),
            }
        }
        let mut syl = Syllable::split(&base).expect("tach duoc");
        syl.tone = tone;
        let again = render(
            &syl,
            RenderCfg {
                style: Style::Classic,
                compound: false,
            },
            CaseMask::NONE,
        )
        .to_string();
        assert_eq!(again, out, "telex={telex}");
    }
}

/// Chieu doc: moi dong fixture deu phai tach duoc thanh am tiet (khong roi vao fallback).
#[test]
fn moi_dong_fixture_deu_tach_duoc_am_tiet() {
    for telex in rows() {
        let out = render_with(&telex, Style::Classic, false);
        let mut base = String::new();
        for c in out.chars() {
            base.push(tone::strip(c).map_or(c, |(b, _)| b));
        }
        assert!(Syllable::split(&base).is_some(), "telex={telex} out={out}");
    }
}
