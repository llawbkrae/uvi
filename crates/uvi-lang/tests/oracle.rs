//! Đối chiếu engine với fixture oracle độc lập (không phải do engine sinh ra).
//!
//! Fixture: tests/fixtures/oracle.tsv  (id, telex, classic, modern, note)
//! - classic = "?"  : chua thu duoc, bo qua (co test rieng dem so dong nay)
//! - note chua "x"  : ca khong phai tu that, bo qua nhung ghi ro ly do (docs/09 3.1)

use std::fs;

use uvi_lang::{RenderCfg, Style, words_from_keys};

struct Row {
    id: String,
    telex: String,
    classic: String,
    modern: String,
    note: String,
}

impl Row {
    /// Ca khong phai tu that (vd. `ua` + coda) — xem docs/09 3.1.
    fn excluded(&self) -> bool {
        self.note.contains('x')
    }
}

fn load() -> Vec<Row> {
    let raw = fs::read_to_string("tests/fixtures/oracle.tsv").expect("doc oracle.tsv");
    let mut rows = Vec::new();
    for line in raw.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() < 4 {
            continue;
        }
        rows.push(Row {
            id: p[0].to_string(),
            telex: p[1].to_string(),
            classic: p[2].to_string(),
            modern: p[3].to_string(),
            note: p.get(4).map_or_default(|s| s.trim().to_string()),
        });
    }
    rows
}

fn render_with(telex: &str, style: Style) -> String {
    let keys: Vec<char> = telex.chars().collect();
    words_from_keys(
        &keys,
        RenderCfg {
            style,
            compound: false,
        },
    )
    .to_string()
}

#[test]
fn oracle_classic_matches() {
    let (mut checked, mut skipped, mut bad) = (0, 0, Vec::new());
    for row in load() {
        if row.classic == "?" || row.excluded() {
            skipped += 1;
            continue;
        }
        let got = render_with(&row.telex, Style::Classic);
        checked += 1;
        if got != row.classic {
            bad.push(format!(
                "id={} telex={} mong={:?} duoc={:?}",
                row.id, row.telex, row.classic, got
            ));
        }
    }
    println!(
        "[oracle classic] khop {}/{} · bo qua {skipped}",
        checked - bad.len(),
        checked
    );
    for b in &bad {
        println!("  LECH {b}");
    }
    assert_eq!(bad.len(), 0, "{} dong lech", bad.len());
}

#[test]
fn oracle_modern_matches() {
    let (mut checked, mut bad) = (0, Vec::new());
    for row in load() {
        if row.modern == "?" || row.excluded() {
            continue;
        }
        let got = render_with(&row.telex, Style::Modern);
        checked += 1;
        if got != row.modern {
            bad.push(format!(
                "id={} telex={} mong={:?} duoc={:?}",
                row.id, row.telex, row.modern, got
            ));
        }
    }
    println!("[oracle modern] khop {}/{}", checked - bad.len(), checked);
    for b in &bad {
        println!("  LECH {b}");
    }
    assert_eq!(bad.len(), 0, "{} dong lech (kieu moi)", bad.len());
}

#[test]
fn fixture_du_108_dong_va_khong_mat_du_lieu() {
    let rows = load();
    assert_eq!(rows.len(), 108, "fixture phai du 108 dong");
    let unknown = rows.iter().filter(|r| r.classic == "?").count();
    let excluded = rows.iter().filter(|r| r.excluded()).count();
    println!("[fixture] 108 dong · chua thu duoc {unknown} · loai {excluded}");
    assert!(unknown <= 11, "so dong chua thu duoc tang: {unknown}");
}
