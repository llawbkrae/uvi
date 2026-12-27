//! EN: D20 `d` free-marking test against independent oracle rows (classic style).
//! VI: Test D20 đánh dấu `d` không liền kề đối chiếu các dòng oracle độc lập (kiểu cổ điển).

use std::fs;

use uvi_lang::{RenderCfg, Style, words_from_keys};

/// (id, engine expected, reason) — known pre-existing R7 deviations, not D20 free-marking.
/// (id, giá trị engine phải ra, lý do) — sai lệch R7 có sẵn từ trước, không phải free-marking D20.
const DEVIATIONS: &[(&str, &str, &str)] = &[
    (
        "B20",
        "ađid",
        "luật dd liền kề hiện có sau nguyên âm; oracle ghi addid — ngoài phạm vi D20",
    ),
    (
        "B21",
        "ađi",
        "luật dd liền kề hiện có sau nguyên âm; oracle ghi addi — ngoài phạm vi D20",
    ),
];

struct Case {
    id: String,
    telex: String,
    expect: String,
}

fn load() -> Vec<Case> {
    let raw =
        fs::read_to_string("tests/fixtures/d-late.tsv").expect("doc tests/fixtures/d-late.tsv");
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

#[test]
fn d_late_khop_oracle() {
    let cases = load();
    assert!(cases.len() >= 100, "fixture qua nho: {}", cases.len());
    let mut bad = Vec::new();
    let mut deviated = 0;
    let mut seen_dev = Vec::new();
    for case in &cases {
        let got = engine(&case.telex);
        if let Some((_, want, why)) = DEVIATIONS.iter().find(|(id, _, _)| *id == case.id) {
            seen_dev.push(case.id.clone());
            if got == *want {
                deviated += 1;
            } else {
                bad.push(format!(
                    "id={} telex={} lech co chu dich: phai ra {:?} nhung ra {:?} ({why})",
                    case.id, case.telex, want, got
                ));
            }
        } else if got != case.expect {
            bad.push(format!(
                "id={} telex={} oracle={:?} engine={:?}",
                case.id, case.telex, case.expect, got
            ));
        }
    }
    println!(
        "[d-late] khop oracle {} · lech co chu dich {deviated} · sai {}",
        cases.len() - bad.len() - deviated,
        bad.len()
    );
    for line in &bad {
        println!("  {line}");
    }
    assert_eq!(
        seen_dev.len(),
        DEVIATIONS.len(),
        "co ca lech khong con xuat hien trong fixture"
    );
    assert!(bad.is_empty(), "{} ca d-late sai", bad.len());
}
