//! EN: Brute-force inverse test — every (onset x nucleus x coda x tone) is rendered back from
//! several Telex spellings; the expectation is the target syllable itself, never engine output.
//! VI: Test nghich dao sinh hang loat — moi (onset x nucleus x coda x thanh) phai ra lai dung
//! am tiet dich tu nhieu cach go Telex; ky vong la am tiet dich, khong bao gio lay engine lam chuan.
//!
//! EN: The nucleus list lives in `tests/fixtures/van.tsv` (phonology, not oracle, not engine).
//! VI: Danh sách nucleus nằm ở `tests/fixtures/van.tsv` (ngữ âm học, không phải oracle, không do engine sinh).

use std::fs;

use uvi_lang::{RenderCfg, Style, words_from_keys};

/// EN: A representative subset of Vietnamese onsets; full validity co-occurrence is irrelevant
/// because the engine has no validity gate (R7).
/// VI: Tap onset dai dien; rang buoc dong xuat hien khong quan trong vi engine khong co validity gate (R7).
const ONSETS: &[&str] = &["", "b", "ch", "đ", "kh", "ng", "qu", "th"];

/// EN: The 9 codas of the syllable model.
/// VI: 9 phu am cuoi cua mo hinh am tiet.
const CODAS: &[&str] = &["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];

/// EN: Tone keys in Telex order (sac, huyen, hoi, nga, nang).
/// VI: Phim dau thanh theo thu tu Telex (sac, huyen, hoi, nga, nang).
const TONE_KEYS: [char; 5] = ['s', 'f', 'r', 'x', 'j'];

fn nuclei() -> Vec<String> {
    let raw = fs::read_to_string("tests/fixtures/van.tsv").expect("doc van.tsv");
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(ToOwned::to_owned)
        .collect()
}

/// EN: Independent implementation of the documented tone placement rule (docs/09 A6).
/// VI: Cai dat doc lap quy tac dat dau thanh theo tai lieu (docs/09 A6).
fn expected_tone_pos(nucleus: &str, has_coda: bool, style: Style) -> usize {
    let chars: Vec<char> = nucleus.chars().collect();
    for marked in ['ê', 'ơ', 'ô', 'â', 'ă', 'ư'] {
        if let Some(i) = chars.iter().position(|c| *c == marked) {
            return i;
        }
    }
    match chars.len() {
        0 | 1 => 0,
        2 => {
            let special = matches!(nucleus, "oa" | "oe" | "uy");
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

/// EN: Apply one of the five tone marks to a base vowel; `None` if the char cannot take a tone.
/// VI: Ap mot trong nam dau thanh len nguyen am goc; tra `None` neu ky tu khong nhan dau duoc.
fn with_tone(c: char, tone: usize) -> Option<char> {
    let marks: [char; 5] = match c {
        'a' => ['á', 'à', 'ả', 'ã', 'ạ'],
        'ă' => ['ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
        'â' => ['ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
        'e' => ['é', 'è', 'ẻ', 'ẽ', 'ẹ'],
        'ê' => ['ế', 'ề', 'ể', 'ễ', 'ệ'],
        'i' => ['í', 'ì', 'ỉ', 'ĩ', 'ị'],
        'o' => ['ó', 'ò', 'ỏ', 'õ', 'ọ'],
        'ô' => ['ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
        'ơ' => ['ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
        'u' => ['ú', 'ù', 'ủ', 'ũ', 'ụ'],
        'ư' => ['ứ', 'ừ', 'ử', 'ữ', 'ự'],
        'y' => ['ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
        _ => return None,
    };
    Some(marks[tone])
}

/// EN: Expected syllable string: tone mark placed by the rule above.
/// VI: Chuoi am tiet mong doi: dat dau thanh theo quy tac o tren.
fn expected(onset: &str, nucleus: &str, coda: &str, tone: usize, style: Style) -> String {
    let pos = expected_tone_pos(nucleus, !coda.is_empty(), style);
    let mut out = String::from(onset);
    for (i, c) in nucleus.chars().enumerate() {
        if i == pos {
            out.push(with_tone(c, tone).expect("nguyen am nhan duoc dau"));
        } else {
            out.push(c);
        }
    }
    out.push_str(coda);
    out
}

/// EN: Canonical Telex keys: every marked vowel is followed by its modifier key.
/// VI: Phim Telex chuan: moi nguyen am co dau di kem phim modifier ngay sau.
fn encode_canonical(base: &str) -> String {
    let mut out = String::new();
    for c in base.chars() {
        match c {
            'ă' => out.push_str("aw"),
            'â' => out.push_str("aa"),
            'ê' => out.push_str("ee"),
            'ô' => out.push_str("oo"),
            'ơ' => out.push_str("ow"),
            'ư' => out.push_str("uw"),
            'đ' => out.push_str("dd"),
            other => out.push(other),
        }
    }
    out
}

/// EN: "Late w" keys: horn/breve marks are typed as the plain vowel and one `w` at word end;
/// `â/ê/ô/đ` keep their adjacency rule because Telex has no late form for them.
/// VI: Kieu "w muon": dau moc/trang go bang nguyen am goc + mot `w` cuoi tu; `â/ê/ô/đ` van phai
/// lien ke vi Telex khong co kieu go muon cho chung.
fn encode_late_w(base: &str) -> String {
    let mut out = String::new();
    for c in base.chars() {
        match c {
            'ă' => out.push('a'),
            'ơ' => out.push('o'),
            'ư' => out.push('u'),
            'â' => out.push_str("aa"),
            'ê' => out.push_str("ee"),
            'ô' => out.push_str("oo"),
            'đ' => out.push_str("dd"),
            other => out.push(other),
        }
    }
    out
}

/// EN: All Telex spellings generated for one syllable (same keys for both tone-placement styles).
/// VI: Moi cach go Telex sinh cho mot am tiet (cung bo phim cho ca hai kieu dat dau).
fn spellings(base: &str, tone_key: char) -> Vec<String> {
    let canon = encode_canonical(base);
    let mut out = vec![format!("{canon}{tone_key}")];

    // EN: `ươ` can be typed as `uow` (single w after the pair) or with adjacent modifiers.
    // VI: `ươ` co the go `uow` (mot w sau cap) hoac modifier lien ke.
    if canon.contains("uwow") {
        out.push(format!("{}{tone_key}", canon.replace("uwow", "uow")));
    }

    // EN: `w` typed at the end of the word (after vowels and coda), with tone before or after it.
    // VI: `w` go o cuoi tu (sau nguyen am va coda), voi phim thanh truoc hoac sau no.
    if base.chars().any(|c| matches!(c, 'ă' | 'ơ' | 'ư')) {
        let late = encode_late_w(base);
        out.push(format!("{late}w{tone_key}"));
        out.push(format!("{late}{tone_key}w"));
    }

    out
}

struct Report {
    total: usize,
    failures: Vec<String>,
    per_style: [usize; 2],
}

fn run_style(report: &mut Report, style: Style, index: usize) {
    for &onset in ONSETS {
        for nucleus in nuclei() {
            for &coda in CODAS {
                let base = format!("{onset}{nucleus}{coda}");
                for (tone, &tone_key) in TONE_KEYS.iter().enumerate() {
                    let want = expected(onset, &nucleus, coda, tone, style);
                    for keys in spellings(&base, tone_key) {
                        let chars: Vec<char> = keys.chars().collect();
                        let got = words_from_keys(
                            &chars,
                            RenderCfg {
                                style,
                                compound: false,
                            },
                        )
                        .to_string();
                        report.total += 1;
                        if got != want {
                            report.per_style[index] += 1;
                            if report.failures.len() < 60 {
                                report.failures.push(format!(
                                    "base={base} keys={keys} style={style:?} mong={want:?} duoc={got:?}"
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// EN: A3 inverse coverage: every generated syllable x spelling must render back to itself.
/// VI: A3 phu nghich dao: moi am tiet x cach go sinh ra phai ra lai chinh no.
#[test]
fn a3_nghich_dao_moi_am_tiet_va_cach_go() {
    let mut report = Report {
        total: 0,
        failures: Vec::new(),
        per_style: [0; 2],
    };
    run_style(&mut report, Style::Classic, 0);
    run_style(&mut report, Style::Modern, 1);

    println!(
        "[inverse] {} luot ({} am tiet x {} thanh x nhieu cach go) · sai classic={} modern={}",
        report.total,
        ONSETS.len() * nuclei().len() * CODAS.len(),
        TONE_KEYS.len(),
        report.per_style[0],
        report.per_style[1]
    );
    for f in report.failures.iter().take(40) {
        println!("  LECH {f}");
    }
    assert_eq!(
        report.per_style[0] + report.per_style[1],
        0,
        "co {} luot sai (in 40 dong dau) — xem danh sach o tren",
        report.per_style[0] + report.per_style[1]
    );
}
