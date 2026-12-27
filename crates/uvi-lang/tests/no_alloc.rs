//! R12: duong go khong duoc cap phat heap.
//!
//! Ngoai le duy nhat cua R5: test-only `GlobalAlloc` bat buoc phai `unsafe`, va file nay
//! khong nam trong binary.
//!
//! Test nay dem so lan cap phat *trong dung mot lan render* — hook chay ham nay moi phim,
//! va `LowLevelHooksTimeout` (300 ms) khong phai cho de "chi mot `Vec` nho".
//!
//! Bo dem la thread-local: cargo chay nhieu test song song trong cung process, dem toan cuc
//! se cong ca cap phat cua thread khac vao mot phep do khong lam gi ca.

#![allow(unsafe_code)]

use std::cell::Cell;

use uvi_lang::{RenderCfg, Style, TypedKey, TypedWord, words_from_keys};

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: moi ham chi tang mot bo dem thread-local roi goi lai `System` — khong giu con tro,
// khong doi layout, khong doc/ghi vung nho nao ngoai bo dem.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        // SAFETY: layout do caller dua, `System` la allocator nen tang.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: con tro va layout den tu `alloc`/`realloc` cua chinh allocator nay.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        // SAFETY: nhu tren, `new_size` do caller bao.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn typed(word: &str) -> TypedWord {
    let mut w = TypedWord::new();
    for c in word.chars() {
        w.push(TypedKey::plain(c));
    }
    w
}

fn count_allocs(f: impl FnOnce()) -> usize {
    ALLOCS.with(|c| c.set(0));
    f();
    ALLOCS.with(Cell::get)
}

#[test]
fn r12_rendering_a_word_allocates_nothing() {
    let w = typed("dduowngf");
    let nfc = count_allocs(|| {
        let out = w.render(RenderCfg::default());
        assert_eq!(out.as_str(), "đường");
    });
    assert_eq!(nfc, 0, "render NFC cap phat {nfc} lan");

    let nfd_cfg = RenderCfg {
        style: Style::Classic,
        compound: true,
    };
    let nfd = count_allocs(|| {
        let out = w.render(nfd_cfg);
        assert_eq!(out.as_str(), "đu\u{031B}o\u{031B}\u{0300}ng");
    });
    assert_eq!(nfd, 0, "render NFD cap phat {nfd} lan");
}

#[test]
fn r12_engine_entry_allocates_nothing() {
    // Duong go cua uvi-lang: `words_from_keys` nhan slice co san, khong tu tao `Vec`.
    let keys: Vec<char> = "truowngf".chars().collect();
    let n = count_allocs(|| {
        let out = words_from_keys(&keys, RenderCfg::default());
        assert_eq!(out.as_str(), "trường");
    });
    assert_eq!(n, 0, "words_from_keys cap phat {n} lan");

    // Va ca cac nhanh huy modifier (truoc day nhanh `w` tao `Vec` moi phim).
    for keys in ["aww", "ass", "ooo", "uoww", "ddd", "[", "tw"] {
        let chars: Vec<char> = keys.chars().collect();
        let n = count_allocs(|| {
            let _ = words_from_keys(&chars, RenderCfg::default());
        });
        assert_eq!(n, 0, "{keys:?} cap phat {n} lan");
    }
}
