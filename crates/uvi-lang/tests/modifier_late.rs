//! EN: Non-adjacent Telex modifier test against independent oracle rows.
//! EN: `a`/`e`/`o` may mark an earlier matching vowel across intervening characters
//! EN: (e.g. `lenehj` → `lệnh`, `banas` → `bấn`, `khongo` → `không`).
//! VI: Test modifier Telex không liền kề đối chiếu các dòng oracle độc lập.
//! VI: `a`/`e`/`o` có thể đánh dấu nguyên âm cùng loại đứng trước qua ký tự xen giữa
//! VI: (vd. `lenehj` → `lệnh`, `banas` → `bấn`, `khongo` → `không`).

use std::fs;

use uvi_lang::{RenderCfg, Style, words_from_keys};

struct Case {
    id: String,
    telex: String,
    expect: String,
}

fn load() -> Vec<Case> {
    let raw = fs::read_to_string("tests/fixtures/modifier-late.tsv")
        .expect("doc tests/fixtures/modifier-late.tsv");
    raw.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let p: Vec<&str> = line.split('\t').collect();
            (p.len() >= 3).then(|| Case {
                id: p[0].trim().to_string(),
                telex: p[1].trim().to_string(),
                expect: p[2].trim().to_string(),
            })
        })
        .collect()
}

fn engine(telex: &str) -> String {
    let keys: Vec<char> = telex.chars().collect();
    words_from_keys(
        &keys,
        RenderCfg {
            style: Style::Classic,
            compound: false,
        },
    )
    .to_string()
}

/// EN: Every late-modifier oracle row must match the expected oracle output.
/// VI: Mọi dòng oracle modifier gõ muộn phải khớp kết quả oracle.
#[test]
fn modifier_late_khop_oracle() {
    let cases = load();
    assert!(cases.len() >= 60, "fixture qua nho: {}", cases.len());
    let mut bad = Vec::new();
    for case in &cases {
        let got = engine(&case.telex);
        if got != case.expect {
            bad.push(format!(
                "id={} telex={} oracle={:?} engine={:?}",
                case.id, case.telex, case.expect, got
            ));
        }
    }
    println!(
        "[modifier-late] khop oracle {}/{}",
        cases.len() - bad.len(),
        cases.len()
    );
    for line in &bad {
        println!("  {line}");
    }
    assert!(bad.is_empty(), "{} ca modifier-late sai", bad.len());
}
