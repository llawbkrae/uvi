//! EN: Session-level fuzz with structural invariants — random key streams, no expected text.
//! VI: Fuzz tầng phiên với bất biến cấu trúc — chuỗi phím ngẫu nhiên, không có "chữ đúng".
//!
//! EN: Uses the in-memory `Editor` harness (`tests/support`), which replays `Effect` exactly as
//! an application would (Pass inserts, Replace deletes then inserts).
//! VI: Dùng harness `Editor` trong bộ nhớ (`tests/support`), áp `Effect` đúng như app thật
//! (Pass chèn ký tự, Replace xoá rồi chèn).

mod support;

use support::Editor;
use uvi_session::{Effect, Key};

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

/// EN: Word chars for the typing model: lowercase letters plus digits (digits stay in the word).
/// VI: Ký tự của từ: chữ thường và chữ số (chữ số không kết thúc từ).
fn word_alphabet() -> Vec<char> {
    ('a'..='z').chain('0'..='9').collect()
}

/// EN: SE1 — random words: live shadow is a suffix, Backspace removes one visible character per
/// press, Space commits without changing the screen.
/// VI: SE1 — từ ngẫu nhiên: shadow luôn là đuôi của text, mỗi lần Backspace xoá một ký tự hiển thị,
/// Space chốt từ mà không đổi nội dung trên màn hình.
#[test]
fn se_fuzz_tu_ngau_nhien_backspace_va_bien_tu() {
    const N: usize = 100_000;
    let alpha = word_alphabet();
    let mut rng = SplitMix64(0x5E50_2026_1214);
    let mut fails: Vec<String> = Vec::new();
    let mut buf = [char::default(); 10];

    for i in 0..N {
        let len = 1 + rng.below(10);
        for slot in &mut buf[..len] {
            *slot = alpha[rng.below(alpha.len())];
        }
        let keys = &buf[..len];
        let word: String = keys.iter().collect();

        let mut ed = Editor::classic();
        ed.type_str(&word);
        let full = ed.text.clone();

        // EN: Shadow must be a suffix of the visible text after typing the whole word.
        // VI: Shadow phải là đuôi của text nhìn thấy sau khi gõ xong cả từ.
        if !ed.text.ends_with(ed.st.live_text()) {
            fails.push(format!(
                "i={i} word={word:?} shadow={:?} text={:?}",
                ed.st.live_text(),
                ed.text
            ));
        }
        if ed.st.live_len() != len {
            fails.push(format!(
                "i={i} word={word:?} live_len={} len={len}",
                ed.st.live_len()
            ));
        }

        // EN: Each Backspace removes one visible character; D18 may reopen a raw-key prefix.
        // VI: Mỗi lần Backspace bỏ một ký tự hiển thị; D18 có thể mở lại tiền tố log phím thô.
        if i % 8 == 0 {
            let mut probe = Editor::classic();
            probe.type_str(&word);
            let mut expected = full.clone();
            while !expected.is_empty() {
                expected.pop();
                probe.key(Key::Backspace);
                if probe.text != expected || !probe.text.ends_with(probe.st.live_text()) {
                    fails.push(format!(
                        "i={i} word={word:?} expected={expected:?} probe={:?} live_text={:?} live_len={}",
                        probe.text,
                        probe.st.live_text(),
                        probe.st.live_len()
                    ));
                    break;
                }
            }
            if !probe.text.is_empty() {
                fails.push(format!(
                    "i={i} word={word:?} full={full:?} con lai={:?}",
                    probe.text
                ));
            }
        }

        // EN: Space commits the word: one Pass effect and the screen gains exactly one space.
        // VI: Space chốt từ: đúng một effect Pass và màn hình thêm đúng một dấu cách.
        if i % 4 == 1 {
            let fx = ed.key(Key::Char(' '));
            if fx != vec![Effect::Pass] {
                fails.push(format!("i={i} word={word:?} space fx={fx:?}"));
            }
            if ed.text != format!("{full} ") || !ed.st.live_text().is_empty() {
                fails.push(format!(
                    "i={i} word={word:?} space text={:?} shadow={:?}",
                    ed.text,
                    ed.st.live_text()
                ));
            }
        }

        if fails.len() >= 20 {
            break;
        }
    }

    println!("[fuzz-session SE1] {N} tu, sai {}", fails.len());
    for f in &fails {
        println!("  HONG {f}");
    }
    assert!(fails.is_empty(), "SE1: {} bat bien bi vi pham", fails.len());
}

/// EN: SE2 — E mode is pass-through for every key: only Pass effects, text equals raw input.
/// VI: SE2 — E mode đi qua nguyên văn mọi phím: chỉ có Pass, text bằng đúng đầu vào.
#[test]
fn se_fuzz_e_mode_di_qua_nguyen_van() {
    const N: usize = 50_000;
    let alpha: Vec<char> = ('a'..='z')
        .chain('A'..='Z')
        .chain('0'..='9')
        .chain(" [].,!?-_@/:;'\"()".chars())
        .collect();
    let mut rng = SplitMix64(0xE0E0_2026_1214);
    let mut fails: Vec<String> = Vec::new();
    let mut buf = [char::default(); 12];

    for i in 0..N {
        let len = 1 + rng.below(12);
        let mut raw = String::new();
        for slot in &mut buf[..len] {
            *slot = alpha[rng.below(alpha.len())];
            raw.push(*slot);
        }
        let mut ed = Editor::classic();
        ed.st.set_vn(false);
        for &c in &buf[..len] {
            let fx = ed.key(Key::Char(c));
            if fx != vec![Effect::Pass] {
                fails.push(format!("i={i} raw={raw:?} c={c:?} fx={fx:?}"));
                break;
            }
        }
        if ed.text != raw {
            fails.push(format!("i={i} raw={raw:?} text={:?}", ed.text));
        }
        if fails.len() >= 20 {
            break;
        }
    }

    println!("[fuzz-session SE2] {N} chuoi, sai {}", fails.len());
    for f in &fails {
        println!("  HONG {f}");
    }
    assert!(fails.is_empty(), "SE2: {} bat bien bi vi pham", fails.len());
}

/// EN: SE3 — any random stream of real key variants never panics and the shadow stays a suffix.
/// VI: SE3 — chuỗi phím trộn mọi loại phím không được panic và shadow luôn là đuôi của text.
#[test]
fn se_fuzz_moi_loai_phim_khong_panic_va_shadow_la_duoi() {
    const N: usize = 50_000;
    let alpha: Vec<char> = ('a'..='z')
        .chain('A'..='Z')
        .chain('0'..='9')
        .chain(" [].,!?-_@/:;'\"()".chars())
        .collect();
    let mut rng = SplitMix64(0xC0DE_2026_1214);
    let mut fails: Vec<String> = Vec::new();

    for i in 0..N {
        let len = 1 + rng.below(20);
        let mut ed = Editor::classic();
        let mut trace = String::new();
        for _ in 0..len {
            let kind = rng.below(12);
            let c = alpha[rng.below(alpha.len())];
            let (key, label) = match kind {
                0..=7 => (Key::Char(c), c.to_string()),
                8 => (Key::Backspace, "<BS>".to_string()),
                9 => (Key::Enter, "<Enter>".to_string()),
                10 => (Key::Tab, "<Tab>".to_string()),
                _ => (Key::Other, "<Other>".to_string()),
            };
            trace.push_str(&label);
            let _ = ed.key(key);
            if !ed.text.ends_with(ed.st.live_text()) {
                fails.push(format!(
                    "i={i} trace={trace:?} shadow={:?} text={:?}",
                    ed.st.live_text(),
                    ed.text
                ));
                break;
            }
        }
        if fails.len() >= 20 {
            break;
        }
    }

    println!("[fuzz-session SE3] {N} chuoi, sai {}", fails.len());
    for f in &fails {
        println!("  HONG {f}");
    }
    assert!(fails.is_empty(), "SE3: {} bat bien bi vi pham", fails.len());
}
