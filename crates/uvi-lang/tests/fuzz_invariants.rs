//! EN: Fuzz test with structural invariants only — random key strings, no expected text.
//! VI: Fuzz test chỉ dùng bất biến cấu trúc — chuỗi phím ngẫu nhiên, không có "chữ đúng" để so.
//!
//! EN: The PRNG is hand-written (splitmix64) with a fixed seed so any failure is reproducible.
//! VI: PRNG viết tay (splitmix64), seed cố định để mọi ca hỏng đều tái hiện được.
//! EN: 10^6 sequences, length 1..=16, over lowercase/uppercase letters, digits and punctuation.
//! VI: 10^6 chuỗi, dài 1..=16, trên chữ thường/hoa, chữ số và dấu câu.

use unicode_normalization::UnicodeNormalization;
use uvi_lang::render::MAX_OUT;
use uvi_lang::{RenderCfg, Style, words_from_keys};

/// EN: splitmix64 — tiny deterministic PRNG, no dependency.
/// VI: splitmix64 — PRNG nhỏ, tất định, không thêm dependency.
struct SplitMix64(u64);

impl SplitMix64 {
    /// EN: Next 64-bit value.
    /// VI: Giá trị 64-bit kế tiếp.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// EN: Uniform value in `0..n`.
    /// VI: Giá trị đều trong `0..n`.
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).expect("n > 0")
    }
}

/// EN: Input alphabet: ASCII letters (both cases), digits, punctuation, Telex keys included.
/// VI: Bảng chữ đầu vào: chữ ASCII (cả hai case), chữ số, dấu câu; gồm cả các phím Telex.
fn alphabet() -> Vec<char> {
    let mut v: Vec<char> = ('a'..='z').chain('A'..='Z').chain('0'..='9').collect();
    v.extend("[].,!?-_@/:;'\"()".chars());
    v
}

/// EN: Run the engine and return its stack buffer (no heap).
/// VI: Chạy engine và trả buffer trên stack (không cấp phát heap).
fn render(keys: &[char], style: Style, compound: bool) -> arrayvec::ArrayString<MAX_OUT> {
    words_from_keys(keys, RenderCfg { style, compound })
}

/// EN: Record at most 20 failures, formatting the key string only when something fails.
/// VI: Ghi tối đa 20 ca hỏng; chỉ dựng chuỗi phím khi thật sự có ca hỏng.
fn fail(fails: &mut Vec<String>, i: usize, keys: &[char], msg: &str) {
    if fails.len() < 20 {
        let key_str: String = keys.iter().collect();
        fails.push(format!("i={i} keys={key_str:?} {msg}"));
    }
}

/// EN: Check the output length bound and pure-literal pass-through.
/// VI: Kiểm giới hạn độ dài output và đầu vào literal đi qua nguyên vẹn.
fn check_bounds_and_literal(fails: &mut Vec<String>, i: usize, keys: &[char], out: &str) {
    let out_n = out.chars().count();
    let len = keys.len();
    if out_n == 0 || out_n > len {
        fail(
            fails,
            i,
            keys,
            &format!("out={out:?} out_n={out_n} len={len}"),
        );
    }
    if keys.iter().all(|c| !c.is_ascii_alphabetic()) {
        let raw: String = keys.iter().collect();
        if out != raw {
            fail(fails, i, keys, &format!("literal out={out:?}"));
        }
    }
}

/// EN: Compound (NFD) normalised to NFC must equal the precomposed output.
/// VI: Compound (NFD) chuẩn hoá về NFC phải bằng output dựng sẵn.
fn check_compound(fails: &mut Vec<String>, i: usize, keys: &[char], out: &str, style: Style) {
    let nfd = render(keys, style, true);
    let nfc: String = nfd.as_str().nfc().collect();
    if nfc != out {
        fail(fails, i, keys, &format!("nfd_nfc={nfc:?} nfc={out:?}"));
    }
}

/// EN: All-uppercase keys produce exactly the uppercase of the lowercase output.
/// VI: Phím viết hoa toàn bộ cho đúng chữ hoa của output chữ thường.
fn check_upper(fails: &mut Vec<String>, i: usize, keys: &[char], out: &str) {
    let upper_keys: Vec<char> = keys.iter().map(char::to_ascii_uppercase).collect();
    let upper_out = render(&upper_keys, Style::Classic, false);
    let expected: String = out.chars().flat_map(char::to_uppercase).collect();
    if upper_out.as_str() != expected {
        fail(
            fails,
            i,
            keys,
            &format!("upper={:?} upper(out)={expected:?}", upper_out.as_str()),
        );
    }
}

/// EN: A3 — random key strings must satisfy structural invariants (not spelling).
/// VI: A3 — chuỗi phím ngẫu nhiên phải giữ các bất biến cấu trúc (không phải chính tả).
#[test]
fn a3_fuzz_bat_bien_tren_10_6_chuoi_phim() {
    const N: usize = 1_000_000;
    let alpha = alphabet();
    let mut rng = SplitMix64(0x5EED_2026_1214);
    let mut fails: Vec<String> = Vec::new();
    let mut total_keys = 0usize;
    let mut buf = [char::default(); 16];

    for i in 0..N {
        let len = 1 + rng.below(16);
        for slot in &mut buf[..len] {
            *slot = alpha[rng.below(alpha.len())];
        }
        let keys = &buf[..len];
        total_keys += len;

        let out = render(keys, Style::Classic, false);
        let out_s = out.as_str();
        check_bounds_and_literal(&mut fails, i, keys, out_s);

        // EN: Determinism (sampled 1/4).
        // VI: Tất định (lấy mẫu 1/4).
        if i % 4 == 0 && render(keys, Style::Classic, false).as_str() != out_s {
            fail(
                &mut fails,
                i,
                keys,
                &format!("out={out_s:?} khong tat dinh"),
            );
        }
        if i % 8 == 0 {
            check_compound(&mut fails, i, keys, out_s, Style::Classic);
        }
        if i % 8 == 1 {
            let modern = render(keys, Style::Modern, false);
            check_bounds_and_literal(&mut fails, i, keys, modern.as_str());
            if i % 16 == 9 {
                check_compound(&mut fails, i, keys, modern.as_str(), Style::Modern);
            }
        }
        if i % 16 == 2 {
            check_upper(&mut fails, i, keys, out_s);
        }
    }

    println!(
        "[fuzz-lang] {N} chuoi, {total_keys} phim, sai {}",
        fails.len()
    );
    for f in &fails {
        println!("  HONG {f}");
    }
    assert!(
        fails.is_empty(),
        "{N} chuoi: {} bat bien bi vi pham",
        fails.len()
    );
}
