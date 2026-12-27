//! Đối chiếu nhóm modifier / quy ước với dữ liệu oracle.
//!
//! 5 ca dưới đây engine CỐ Ý không khớp oracle — mỗi ca ghi rõ lý do và giá trị engine phải ra.
//! Danh sach nay la hop dong: doi hanh vi thi test phai doi theo, khong the am tham lech.

use std::fs;

use uvi_lang::{RenderCfg, Style, words_from_keys};

/// (id, gia tri engine phai ra, ly do)
const DEVIATIONS: &[(&str, &str, &str)] = &[
    (
        "25",
        "aray[0]",
        "oracle ẩn chữ số 0 trong 'array[0]' — không phải hành vi đang làm theo",
    ),
    (
        "38",
        "thươ",
        "oracle cho 'thuơ' khi không có thanh điệu; xem docs/09 ca #19",
    ),
    (
        "39",
        "thưở",
        "oracle cho 'thuở'; cùng ca #19, engine chọn ươ",
    ),
    ("40", "hươ", "oracle cho 'huơ'; cùng ca #19"),
];

struct M {
    id: String,
    telex: String,
    expect: String,
}

fn load() -> Vec<M> {
    let raw = fs::read_to_string("tests/fixtures/modifier.tsv").expect("doc modifier.tsv");
    let mut v = Vec::new();
    for line in raw.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 3 {
            continue;
        }
        v.push(M {
            id: p[0].trim().to_string(),
            telex: p[1].trim().to_string(),
            expect: p[2].trim().to_string(),
        });
    }
    v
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
fn modifier_khop_oracle_tru_cac_ca_da_ghi() {
    let mut ok = 0;
    let mut deviated = 0;
    let mut bad = Vec::new();
    let mut seen_dev: Vec<String> = Vec::new();

    for m in load() {
        let got = engine(&m.telex);
        match DEVIATIONS.iter().find(|(id, _, _)| *id == m.id) {
            Some((_, want, why)) => {
                seen_dev.push(m.id.clone());
                if got == *want {
                    deviated += 1;
                } else {
                    bad.push(format!(
                        "id={} telex={} lech CO CHU DICH: phai ra {:?} nhung ra {:?} ({why})",
                        m.id, m.telex, want, got
                    ));
                }
            }
            None => {
                if got == m.expect {
                    ok += 1;
                } else {
                    bad.push(format!(
                        "id={} telex={} oracle={:?} engine={:?}",
                        m.id, m.telex, m.expect, got
                    ));
                }
            }
        }
    }

    println!(
        "[modifier] khop oracle {ok} · lech co chu dich {deviated} · sai {}",
        bad.len()
    );
    for b in &bad {
        println!("  {b}");
    }
    assert_eq!(
        seen_dev.len(),
        DEVIATIONS.len(),
        "co ca lech khong con xuat hien trong fixture"
    );
    assert_eq!(bad.len(), 0, "{} ca sai", bad.len());
}
