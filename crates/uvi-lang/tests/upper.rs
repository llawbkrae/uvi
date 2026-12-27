//! Ca #20 — chu HOA.
//!
//! Fixture `fixtures/upper.tsv` do **oracle độc lập** trả lời (`Telex`, `Unicode`, kiểu cũ),
//! thu bang `spike/oracle-upper*.tsv`. Test nay khong duoc sinh ky vong tu engine (docs/13 §3.1 A1).
//!
//! Quy tac do duoc: **case di theo tung phim**, va modifier khong dong gop case —
//! `w`, phim dau thanh, va ky tu thu hai cua `aa`/`dd` deu khong lam chu ket qua thanh HOA.

use uvi_lang::{RenderCfg, Style, TypedKey, TypedWord, words_from_keys};

fn rows() -> Vec<(String, String, String)> {
    let raw = include_str!("fixtures/upper.tsv");
    raw.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let mut it = l.split('\t');
            let id = it.next().expect("id").trim();
            let keys = it.next().expect("phim").trim();
            let want = it.next().expect("ket qua").trim();
            (id.to_string(), keys.to_string(), want.to_string())
        })
        .collect()
}

fn render_typed(keys: &str, cfg: RenderCfg) -> String {
    let mut w = TypedWord::new();
    for c in keys.chars() {
        w.push(TypedKey::plain(c));
    }
    w.render(cfg).to_string()
}

#[test]
fn case20_khop_oracle_tung_dong() {
    let rows = rows();
    assert_eq!(rows.len(), 20, "fixture phải có đủ 20 dòng oracle");
    for (id, keys, want) in rows {
        let got = render_typed(&keys, RenderCfg::default());
        assert_eq!(got, want, "ca #{id} phim={keys:?}");
    }
}

#[test]
fn case20_chu_dau_tien_giu_hoa() {
    assert_eq!(render_typed("Truowngf", RenderCfg::default()), "Trường");
    assert_eq!(render_typed("Vieejt", RenderCfg::default()), "Việt");
    assert_eq!(render_typed("Quas", RenderCfg::default()), "Quá");
}

#[test]
fn case20_modifier_khong_dong_gop_case() {
    // w viết hoa nhưng chữ bị sửa là chữ thường -> kết quả thường (oracle: "aWs" -> "ắ")
    assert_eq!(render_typed("aWs", RenderCfg::default()), "ắ");
    // phim dau thanh viet hoa khong lam chu cuoi thanh hoa
    assert_eq!(render_typed("TruowngF", RenderCfg::default()), "Trường");
    // ky tu thu hai cua `dd` bi an mat -> case cua no khong tinh
    assert_eq!(render_typed("dDuowngf", RenderCfg::default()), "đường");
}

#[test]
fn case20_case_cua_cap_modifier_lay_tu_chu_dau() {
    assert_eq!(render_typed("DDo", RenderCfg::default()), "Đo");
    assert_eq!(render_typed("dD", RenderCfg::default()), "đ");
    assert_eq!(render_typed("DD", RenderCfg::default()), "Đ");
    assert_eq!(render_typed("AA", RenderCfg::default()), "Â");
}

#[test]
fn case20_viet_hoa_ca_tu() {
    assert_eq!(render_typed("TRUOWNGF", RenderCfg::default()), "TRƯỜNG");
    assert_eq!(render_typed("HOAS", RenderCfg::default()), "HÓA");
    assert_eq!(render_typed("DDI", RenderCfg::default()), "ĐI");
}

#[test]
fn case20_hoa_giua_tu_giu_nguyen_vi_tri() {
    // Oracle: "tRuowngf" -> "tRường" (không phải "Trường") — case không bị dồn về đầu từ
    assert_eq!(render_typed("tRuowngf", RenderCfg::default()), "tRường");
    // Hai T khong gop thanh modifier, va tu khong tach duoc am tiet -> van dat dau dung cho
    assert_eq!(render_typed("TTieengs", RenderCfg::default()), "TTiếng");
}

#[test]
fn case20_compound_va_unicode_cung_mot_tu() {
    use unicode_normalization::UnicodeNormalization;

    for keys in ["Truowngf", "TRUOWNGF", "DDo", "AWs"] {
        let nfc = render_typed(keys, RenderCfg::default());
        let nfd: String = render_typed(
            keys,
            RenderCfg {
                style: Style::Classic,
                compound: true,
            },
        )
        .nfc()
        .collect();
        assert_eq!(nfd, nfc, "phim={keys:?}");
    }
}

#[test]
fn case20_khong_doi_hanh_vi_chu_thuong() {
    // Cung chuoi, chu thuong: ket qua phai y nhu oracle cu (khong hoi quy)
    for (lower, upper) in [
        ("truowngf", "TruowngF"),
        ("vieejt", "Vieejt"),
        ("hoas", "HOAS"),
    ] {
        let lower_out = render_typed(lower, RenderCfg::default());
        let upper_out = render_typed(upper, RenderCfg::default());
        assert_ne!(lower_out, upper_out, "{lower} vs {upper} phai khac case");
        assert_eq!(
            lower_out.to_lowercase(),
            upper_out.to_lowercase(),
            "chi duoc khac case"
        );
    }
}

#[test]
fn case20_mask_khong_lam_hong_chuoi_dai() {
    // 32 phim HOA lien tiep (mask dung ca 32 bit, ke ca bit 31): khong tran, khong panic.
    let keys: Vec<char> = "B".repeat(32).chars().collect();
    let out = words_from_keys(&keys, RenderCfg::default());
    assert_eq!(out.chars().count(), 32);
    assert!(out.chars().all(|c| c == 'B'), "nhan duoc {out:?}");
}
