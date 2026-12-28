//! `uvi-config` — config.toml **15 key**, đọc không bao giờ fail, ghi bằng atomic rename.
//!
//! Hai nguyên tắc:
//! 1. **Config hỏng thì dùng default, không crash** (PROGRESS.md §12.4) — người dùng sửa tay
//!    file này, một dấu phẩy sai không được làm bộ gõ chết.
//! 2. **Ghi thì phải atomic** — ghi file tạm, `sync_all`, rồi `rename`. Không bao giờ để trạng thái
//!    "file cụt" nếu máy tắt giữa chừng.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uvi_lang::{RenderCfg, Style};

/// Phiên bản schema. Tăng khi đổi nghĩa của key.
pub const VERSION: u32 = 1;

/// EN: Shared file header for atomic config writes.
/// VI: Phần đầu file dùng chung cho các lần ghi config atomic.
const TOML_HEADER: &str = "# uvi — config. File nay nam canh uvi.exe. Sua tay duoc; uvi tu doc lai.\n\
                           # code_table: unicode | unicode_compound · icon_style: auto (icon V/E chu cam)\n\
                           # theme: system | light | dark · default_mode: v | e · vk: 0 = chi to hop modifier\n";

/// EN: Builds an `InvalidData` error for unreadable or invalid config text.
/// VI: Tạo lỗi `InvalidData` cho nội dung config không đọc hoặc parse được.
fn invalid_data(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

/// Toàn bộ config — đúng 15 key như [`docs/08 §5`](../../docs/08-pham-vi-chuc-nang.md).
///
/// `#[serde(default)]` ở cả cấp struct và cấp field: file thiếu section nào thì section đó
/// lấy default; key lạ thì bị bỏ qua (để bản cũ đọc được file của bản mới).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub input: Input,
    pub features: Features,
    pub hotkey: Hotkey,
    pub ui: Ui,
}

/// `[input]` — bảng mã (B1/B4) và kiểu đặt dấu (A6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    pub code_table: CodeTable,
    pub modern_ortho: bool,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            code_table: CodeTable::Unicode,
            modern_ortho: true,
        }
    }
}

/// Bảng mã.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeTable {
    /// B1 — Unicode dựng sẵn (NFC).
    #[default]
    Unicode,
    /// B4 — Unicode tổ hợp (NFD).
    UnicodeCompound,
}

/// `[features]`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Features {
    pub beep_on_switch: bool,
    pub debug_log: bool,
    /// EN: D25 — the user chose the persistent elevated (Administrator) mode.
    /// VI: D25 — người dùng đã chọn chế độ Quản trị viên thường trực.
    pub run_as_admin: bool,
}

/// `[hotkey]` — G1. `vk = 0` nghĩa là chỉ tổ hợp modifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
// 4 bool doc lap la dung schema 5 key cua config (docs/08 §5) — khong phai co lap trang thai.
#[allow(clippy::struct_excessive_bools)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub vk: u32,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            // EN: 0 = modifier-only chord (default Ctrl+Shift, blank key; detected in the hook).
            // VI: 0 = chỉ tổ hợp modifier (mặc định Ctrl+Shift, phím trống; dò trong hook).
            vk: 0,
        }
    }
}

/// `[ui]`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ui {
    pub icon_style: IconStyle,
    /// EN: D13 — CPUI Settings interface language, separate from V/E input mode.
    /// VI: D13 — ngôn ngữ giao diện Settings CPUI, tách biệt chế độ gõ V/E.
    pub language: Language,
    /// EN: D15 — 3-state appearance: follow system, force light, force dark.
    /// VI: D15 — giao diện 3 trạng thái: theo hệ thống, ép sáng, ép tối.
    pub theme: ThemeMode,
    /// EN: D15/J2 — input mode selected on startup (V or E).
    /// VI: D15/J2 — chế độ gõ mặc định khi khởi động (V hoặc E).
    pub default_mode: DefaultMode,
}

/// EN: D15 — appearance setting for Settings and tray menu (3 states).
/// VI: D15 — thiết lập giao diện cho Settings và menu tray (3 trạng thái).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    /// EN: Follow the Windows app theme.
    /// VI: Theo giao diện ứng dụng của Windows.
    #[default]
    System,
    /// EN: Always light (E-Ink palette).
    /// VI: Luôn sáng (bảng màu E-Ink).
    Light,
    /// EN: Always dark (Dusk palette).
    /// VI: Luôn tối (bảng màu Dusk).
    Dark,
}

/// EN: J2 — startup input mode.
/// VI: J2 — chế độ gõ khởi động.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultMode {
    /// EN: Vietnamese (V mode).
    /// VI: Tiếng Việt (V mode).
    #[default]
    V,
    /// EN: English (E mode, pass-through 100%).
    /// VI: Tiếng Anh (E mode, pass-through 100%).
    E,
}

/// EN: Interface language for the CPUI Settings window (D13); legacy configs default to Vietnamese.
/// VI: Ngôn ngữ giao diện cho cửa sổ Settings CPUI (D13); config cũ mặc định Tiếng Việt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// EN: Vietnamese (default).
    /// VI: Tiếng Việt (mặc định).
    #[default]
    Vi,
    /// EN: English.
    /// VI: Tiếng Anh.
    En,
}

/// I8/D27 — kiểu icon khay. Chỉ còn icon chữ cam theo V/E; `"color"` cũ được đọc như `auto`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    /// EN: Orange V/E letter icon on a transparent background (no dark ink or tile).
    /// VI: Icon chữ V/E màu cam trên nền trong suốt (không mực đậm hay tile).
    #[default]
    #[serde(alias = "color")]
    Auto,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            input: Input::default(),
            features: Features::default(),
            hotkey: Hotkey::default(),
            ui: Ui::default(),
        }
    }
}

impl Config {
    /// Đường dẫn mặc định: `config.toml` **cạnh `uvi.exe`** ([docs/08 §5](../../docs/08-pham-vi-chuc-nang.md)).
    pub fn path_near_exe() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default()
            .join("config.toml")
    }

    /// Đọc config. **Không fail**: file thiếu, quyền, TOML sai → default.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(s) => Self::from_toml_str(&s),
            Err(_) => Self::default(),
        }
    }

    /// EN: Reads and parses config strictly; I/O errors and invalid TOML are returned, never defaulted.
    /// VI: Đọc và parse config nghiêm ngặt; lỗi I/O và TOML hỏng được trả về, không bao giờ dùng default.
    pub fn read(path: &Path) -> io::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        Self::from_toml_str_checked(&text)
    }

    /// EN: Parses TOML strictly (`InvalidData` on error) and normalizes schema version 0 to `VERSION`.
    /// VI: Parse TOML nghiêm ngặt (`InvalidData` khi lỗi) và chuẩn hoá version schema 0 thành `VERSION`.
    pub fn from_toml_str_checked(s: &str) -> io::Result<Self> {
        let mut cfg: Self = toml::from_str(s).map_err(invalid_data)?;
        if cfg.version == 0 {
            cfg.version = VERSION;
        }
        Ok(cfg)
    }

    /// Parse TOML, lỗi thì default.
    pub fn from_toml_str(s: &str) -> Self {
        Self::from_toml_str_checked(s).unwrap_or_default()
    }

    /// EN: Serializes TOML to write to disk (all 15 keys, with short comments).
    /// VI: Sinh TOML để ghi ra file (luôn có đủ 15 key, kèm comment ngắn).
    pub fn to_toml_string(&self) -> String {
        let body = toml::to_string(self).unwrap_or_default();
        format!("{TOML_HEADER}{body}")
    }

    /// Ghi atomic: file tạm cùng thư mục → `sync_all` → `rename`.
    ///
    /// Cùng thư mục là điều kiện để `rename` không phải copy (atomic trên NTFS).
    pub fn save_atomic(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &self.to_toml_string())
    }

    /// EN: Three-way merge of known fields and atomic write: draft fields changed from `baseline`
    /// EN: win, unchanged fields take disk (or defaults when the file is missing), and unknown TOML
    /// EN: keys are kept at every level. Invalid or unreadable disk content is rejected without writing.
    /// VI: Merge ba chiều các field đã biết rồi ghi atomic: field draft khác `baseline` thắng, field
    /// VI: không đổi lấy từ đĩa (hoặc mặc định khi thiếu file), và key TOML lạ được giữ ở mọi cấp.
    /// VI: Nội dung đĩa hỏng/không đọc được bị từ chối, không ghi đè.
    pub fn save_merged_atomic(&self, baseline: &Config, path: &Path) -> io::Result<Config> {
        let disk_text = match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let disk_cfg = match &disk_text {
            Some(text) => Self::from_toml_str_checked(text)?,
            None => Self::default(),
        };
        let mut disk_doc: toml::Table = match &disk_text {
            Some(text) => toml::from_str(text).map_err(invalid_data)?,
            None => toml::Table::new(),
        };
        let baseline_table = config_table(baseline)?;
        let draft_table = config_table(self)?;
        let disk_table = config_table(&disk_cfg)?;
        merge_known_fields(&baseline_table, &draft_table, &disk_table, &mut disk_doc);
        let mut text = String::from(TOML_HEADER);
        text.push_str(&toml::to_string(&disk_doc).map_err(invalid_data)?);
        // EN: Validate the exact text before writing so a serialization defect never touches disk.
        // VI: Kiểm tra đúng nội dung sắp ghi để lỗi tuần tự hoá không bao giờ đụng tới đĩa.
        let effective = Self::from_toml_str_checked(&text)?;
        write_atomic(path, &text)?;
        Ok(effective)
    }

    /// Cấu hình render cho engine.
    pub fn render_cfg(&self) -> RenderCfg {
        RenderCfg {
            style: if self.input.modern_ortho {
                Style::Modern
            } else {
                Style::Classic
            },
            compound: self.input.code_table == CodeTable::UnicodeCompound,
        }
    }
}

/// EN: Writes text atomically via a sibling temp file, `sync_all`, then `rename`.
/// VI: Ghi nội dung atomic qua file tạm cùng thư mục, `sync_all`, rồi `rename`.
fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension("toml.tmp");
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// EN: Serializes a `Config` into a TOML table for the three-way merge.
/// VI: Tuần tự hoá `Config` thành bảng TOML để merge ba chiều.
fn config_table(cfg: &Config) -> io::Result<toml::Table> {
    match toml::Value::try_from(cfg).map_err(invalid_data)? {
        toml::Value::Table(table) => Ok(table),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "config did not serialize to a TOML table",
        )),
    }
}

/// EN: Recursively merges known fields into the disk document while preserving unknown keys.
/// VI: Merge đệ quy các field đã biết vào tài liệu trên đĩa, giữ nguyên các key lạ.
fn merge_known_fields(
    baseline: &toml::Table,
    draft: &toml::Table,
    disk_cfg: &toml::Table,
    disk_doc: &mut toml::Table,
) {
    for (key, baseline_value) in baseline {
        let draft_value = draft.get(key).unwrap_or(baseline_value);
        let disk_value = disk_cfg.get(key).unwrap_or(baseline_value);
        let chosen = if draft_value == baseline_value {
            disk_value
        } else {
            draft_value
        };
        if let (
            toml::Value::Table(baseline_sub),
            toml::Value::Table(draft_sub),
            toml::Value::Table(disk_sub),
        ) = (baseline_value, draft_value, disk_value)
        {
            // EN: Reuse the disk table so unknown keys inside a known section survive the merge.
            // VI: Dùng lại bảng trên đĩa để key lạ trong section đã biết sống sót qua merge.
            if !matches!(disk_doc.get(key), Some(toml::Value::Table(_))) {
                disk_doc.insert(key.clone(), toml::Value::Table(toml::Table::new()));
            }
            if let Some(toml::Value::Table(disk_sub_doc)) = disk_doc.get_mut(key) {
                merge_known_fields(baseline_sub, draft_sub, disk_sub, disk_sub_doc);
            }
        } else {
            disk_doc.insert(key.clone(), chosen.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Đúng file mẫu trong docs/08 §5 — nếu file này đổi thì test phải đổi theo.
    const DOC_SAMPLE: &str = r#"
version = 1

[input]
code_table   = "unicode"
modern_ortho = true

[features]
beep_on_switch = false
debug_log      = false
run_as_admin   = false

[hotkey]
ctrl  = true
shift = true
alt   = false
win   = false
vk    = 0

[ui]
icon_style   = "auto"
language     = "vi"
theme        = "system"
default_mode = "v"
"#;

    /// Thu muc tam nam trong `target/` cua workspace — khong dung `%TEMP%` (bi chan tren may nay).
    fn test_dir(tag: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        dir
    }

    #[test]
    fn ten_cau_hinh_mac_dinh_khop_ban_mau_trong_docs() {
        let cfg = Config::from_toml_str(DOC_SAMPLE);
        assert_eq!(cfg, Config::default());
        assert_eq!(cfg.version, VERSION);
    }

    #[test]
    fn file_thieu_section_thi_lay_default() {
        let cfg = Config::from_toml_str("[input]\ncode_table = \"unicode_compound\"\n");
        assert_eq!(cfg.input.code_table, CodeTable::UnicodeCompound);
        assert_eq!(cfg.hotkey, Hotkey::default());
        assert_eq!(cfg.ui.icon_style, IconStyle::Auto);
    }

    #[test]
    fn toml_sai_thi_dung_default_chu_khong_panic() {
        let cfg = Config::from_toml_str("day khong phai toml {{{");
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn key_la_bi_bo_qua() {
        // Ban cu doc file cua ban moi: khong duoc chet vi key la.
        let cfg = Config::from_toml_str("version = 1\n[input]\nfoo = 3\n");
        assert_eq!(cfg.version, VERSION);
        assert_eq!(cfg.input.code_table, CodeTable::Unicode);
    }

    #[test]
    fn render_cfg_map_dung_bon_to_hop() {
        let mut cfg = Config::default();
        assert!(!cfg.render_cfg().compound);
        assert_eq!(cfg.render_cfg().style, Style::Modern);

        cfg.input.modern_ortho = false;
        assert_eq!(cfg.render_cfg().style, Style::Classic);

        cfg.input.code_table = CodeTable::UnicodeCompound;
        assert!(cfg.render_cfg().compound);
    }

    #[test]
    fn ghi_va_doc_lai_khong_mat_gi() {
        let dir = test_dir("cfg");
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");

        let mut cfg = Config::default();
        cfg.input.modern_ortho = false;
        cfg.features.beep_on_switch = true;
        cfg.hotkey.alt = true;
        cfg.ui.theme = ThemeMode::Dark;
        cfg.ui.default_mode = DefaultMode::E;

        cfg.save_atomic(&path).expect("ghi duoc");
        let back = Config::load(&path);
        assert_eq!(back, cfg);
        // File tam phai bi don sach.
        assert!(!path.with_extension("toml.tmp").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ghi_de_len_file_cu_van_doc_duoc() {
        let dir = test_dir("replace");
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        std::fs::write(&path, "rac rac rac").expect("tao file cu");
        let cfg = Config::default();
        cfg.save_atomic(&path).expect("de len duoc");
        assert_eq!(Config::load(&path), cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_khong_ton_tai_thi_default() {
        let cfg = Config::load(Path::new("Z:/khong/co/config.toml"));
        assert_eq!(cfg, Config::default());
    }

    /// EN: Legacy `icon_style = "color"` still loads as the single `Auto` style.
    /// VI: `icon_style = "color"` cũ vẫn đọc thành kiểu `Auto` duy nhất.
    #[test]
    fn i8_legacy_color_alias_loads_as_auto() {
        let cfg = Config::from_toml_str("[ui]\nicon_style = \"color\"\n");
        assert_eq!(cfg.ui.icon_style, IconStyle::Auto);
        assert!(cfg.to_toml_string().contains("icon_style = \"auto\""));
    }

    /// EN: Missing `ui.language` defaults to Vietnamese; English round-trips through TOML.
    /// VI: Thiếu `ui.language` mặc định Tiếng Việt; English ghi/đọc lại đúng qua TOML.
    #[test]
    fn i1_language_defaults_to_vi_and_roundtrips_en() {
        let cfg = Config::from_toml_str("[ui]\nicon_style = \"auto\"\n");
        assert_eq!(cfg.ui.language, Language::Vi);

        let mut cfg = Config::default();
        cfg.ui.language = Language::En;
        let text = cfg.to_toml_string();
        assert!(text.contains("language = \"en\""), "{text}");
        assert_eq!(Config::from_toml_str(&text).ui.language, Language::En);
    }

    /// EN: D15 — `theme/default_mode` defaults for legacy configs and TOML round-trip for all values.
    /// VI: D15 — `theme/default_mode` mặc định cho config cũ và ghi/đọc lại đủ giá trị qua TOML.
    #[test]
    fn d15_theme_and_default_mode_defaults_roundtrip() {
        let legacy = Config::from_toml_str("[ui]\nlanguage = \"en\"\n");
        assert_eq!(legacy.ui.theme, ThemeMode::System);
        assert_eq!(legacy.ui.default_mode, DefaultMode::V);
        assert_eq!(Config::default().hotkey.vk, 0);

        for (theme, text) in [
            (ThemeMode::System, "\"system\""),
            (ThemeMode::Light, "\"light\""),
            (ThemeMode::Dark, "\"dark\""),
        ] {
            let mut cfg = Config::default();
            cfg.ui.theme = theme;
            let toml = cfg.to_toml_string();
            assert!(toml.contains(&format!("theme = {text}")), "{toml}");
            assert_eq!(Config::from_toml_str(&toml).ui.theme, theme);
        }
        for (mode, text) in [(DefaultMode::V, "\"v\""), (DefaultMode::E, "\"e\"")] {
            let mut cfg = Config::default();
            cfg.ui.default_mode = mode;
            let toml = cfg.to_toml_string();
            assert!(toml.contains(&format!("default_mode = {text}")), "{toml}");
            assert_eq!(Config::from_toml_str(&toml).ui.default_mode, mode);
        }
    }

    /// EN: Old configs that still store Space (`vk = 32`) keep loading as Space.
    /// VI: Config cũ còn lưu Space (`vk = 32`) vẫn đọc thành Space như trước.
    #[test]
    fn d15_legacy_space_hotkey_still_loads() {
        let cfg = Config::from_toml_str("[hotkey]\nvk = 32\n");
        assert_eq!(cfg.hotkey.vk, 0x20);
        assert_eq!(Config::default().hotkey.vk, 0);
    }

    /// EN: D25 — legacy configs default `features.run_as_admin` to false; true round-trips through TOML.
    /// VI: D25 — config cũ mặc định `features.run_as_admin` là false; true ghi/đọc lại đúng qua TOML.
    #[test]
    fn d25_run_as_admin_defaults_false_and_roundtrips() {
        assert!(!Config::default().features.run_as_admin);
        assert!(
            !Config::from_toml_str("[features]\nrun_as_admin = true\n")
                .features
                .beep_on_switch
        );
        let cfg = Config::from_toml_str("[features]\nrun_as_admin = true\n");
        assert!(cfg.features.run_as_admin);
        let mut with_admin = Config::default();
        with_admin.features.run_as_admin = true;
        let toml = with_admin.to_toml_string();
        assert!(toml.contains("run_as_admin = true"), "{toml}");
        assert!(Config::from_toml_str(&toml).features.run_as_admin);
    }

    /// EN: B2 — `read` rejects missing/corrupt files and `from_toml_str_checked` rejects bad TOML
    /// EN: while normalizing version 0; `from_toml_str` keeps its defaults fallback.
    /// VI: B2 — `read` từ chối file thiếu/hỏng và `from_toml_str_checked` từ chối TOML sai
    /// VI: đồng thời chuẩn hoá version 0; `from_toml_str` vẫn giữ fallback mặc định.
    #[test]
    fn b2_strict_read_parse_reports_errors_and_normalizes_version() {
        let dir = test_dir("b2-strict");
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");

        let missing = Config::read(&path).expect_err("file thieu phai loi");
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);

        std::fs::write(&path, "day khong phai toml {{{").expect("ghi file hong");
        let invalid = Config::read(&path).expect_err("toml hong phai loi");
        assert_eq!(invalid.kind(), io::ErrorKind::InvalidData);
        assert_eq!(Config::load(&path), Config::default());

        let checked = Config::from_toml_str_checked("[input]\ncode_table = \"unicode_compound\"\n")
            .expect("toml hop le");
        assert_eq!(checked.version, VERSION);
        assert_eq!(checked.input.code_table, CodeTable::UnicodeCompound);
        let bad = Config::from_toml_str_checked("not toml [").expect_err("parse phai loi");
        assert_eq!(bad.kind(), io::ErrorKind::InvalidData);
        let wrong_type =
            Config::from_toml_str_checked("[input]\ncode_table = 5\n").expect_err("sai kieu");
        assert_eq!(wrong_type.kind(), io::ErrorKind::InvalidData);

        let mut saved = Config::default();
        saved.ui.theme = ThemeMode::Dark;
        saved.save_atomic(&path).expect("ghi config");
        assert_eq!(Config::read(&path).expect("doc lai"), saved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B2 — a three-way merge keeps an external field change, applies draft changes, and lets
    /// EN: the draft win when both changed the same field.
    /// VI: B2 — merge ba chiều giữ thay đổi field từ đĩa, áp dụng thay đổi bản nháp, và draft
    /// VI: thắng khi cả hai cùng đổi một field.
    #[test]
    fn b2_merged_save_keeps_external_and_draft_field_changes() {
        let dir = test_dir("b2-merge");
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");

        let baseline_cfg = Config::default();
        baseline_cfg.save_atomic(&path).expect("ghi baseline");
        let baseline = Config::read(&path).expect("doc baseline");

        let mut draft = baseline.clone();
        draft.ui.theme = ThemeMode::Dark;
        draft.features.debug_log = true;
        draft.ui.language = Language::En;

        let mut external = baseline.clone();
        external.features.beep_on_switch = true;
        external.hotkey.alt = true;
        external.ui.theme = ThemeMode::Light;
        external.ui.language = Language::En;
        external.save_atomic(&path).expect("ghi thay doi ben ngoai");

        let written = draft
            .save_merged_atomic(&baseline, &path)
            .expect("merge va ghi");
        let mut expected = baseline.clone();
        expected.features.beep_on_switch = true;
        expected.hotkey.alt = true;
        expected.features.debug_log = true;
        expected.ui.theme = ThemeMode::Dark;
        expected.ui.language = Language::En;
        assert_eq!(written, expected);
        assert_eq!(Config::read(&path).expect("doc lai"), expected);
        assert!(!path.with_extension("toml.tmp").exists());

        // EN: After a save, the returned config is the new baseline; later disk changes survive.
        // VI: Sau khi lưu, config trả về là baseline mới; thay đổi đĩa về sau vẫn được giữ.
        let mut external = expected.clone();
        external.hotkey.win = true;
        external.save_atomic(&path).expect("ghi thay doi thu hai");
        let second = written
            .save_merged_atomic(&written, &path)
            .expect("merge lan hai");
        assert!(second.hotkey.win);
        assert_eq!(Config::read(&path).expect("doc lai lan hai"), second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B2 — unknown TOML keys at the root, inside known sections (including nested tables),
    /// EN: and in unknown sections survive a merged save.
    /// VI: B2 — key TOML lạ ở root, trong section đã biết (kể cả bảng lồng nhau), và section lạ
    /// VI: đều được giữ qua lần lưu merge.
    #[test]
    fn b2_merged_save_preserves_unknown_keys_at_every_level() {
        let dir = test_dir("b2-unknown");
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let original = r#"
version = 1
future_root = "root-kept"

[input]
code_table = "unicode"
modern_ortho = true
future_input = 3

[input.future_nested]
tag = "nested-kept"

[features]
beep_on_switch = false
debug_log = false
future_features = true

[hotkey]
ctrl = true
shift = true
future_hotkey = "kept"

[ui]
icon_style = "auto"
future_ui = 7

[plugin]
enabled = true
"#;
        std::fs::write(&path, original).expect("ghi config co key la");
        let baseline = Config::read(&path).expect("doc config");
        let mut draft = baseline.clone();
        draft.ui.theme = ThemeMode::Dark;
        let written = draft
            .save_merged_atomic(&baseline, &path)
            .expect("merge config");
        assert_eq!(written.ui.theme, ThemeMode::Dark);

        let text = std::fs::read_to_string(&path).expect("doc text");
        let doc: toml::Table = toml::from_str(&text).expect("toml hop le");
        assert_eq!(
            doc.get("future_root").and_then(toml::Value::as_str),
            Some("root-kept")
        );
        let input = doc
            .get("input")
            .and_then(toml::Value::as_table)
            .expect("co input");
        assert_eq!(
            input.get("future_input").and_then(toml::Value::as_integer),
            Some(3)
        );
        assert_eq!(
            input
                .get("future_nested")
                .and_then(toml::Value::as_table)
                .and_then(|t| t.get("tag"))
                .and_then(toml::Value::as_str),
            Some("nested-kept")
        );
        let features = doc
            .get("features")
            .and_then(toml::Value::as_table)
            .expect("co features");
        assert_eq!(
            features
                .get("future_features")
                .and_then(toml::Value::as_bool),
            Some(true)
        );
        let hotkey = doc
            .get("hotkey")
            .and_then(toml::Value::as_table)
            .expect("co hotkey");
        assert_eq!(
            hotkey.get("future_hotkey").and_then(toml::Value::as_str),
            Some("kept")
        );
        let ui = doc
            .get("ui")
            .and_then(toml::Value::as_table)
            .expect("co ui");
        assert_eq!(
            ui.get("future_ui").and_then(toml::Value::as_integer),
            Some(7)
        );
        let plugin = doc
            .get("plugin")
            .and_then(toml::Value::as_table)
            .expect("co plugin");
        assert_eq!(
            plugin.get("enabled").and_then(toml::Value::as_bool),
            Some(true)
        );
        assert_eq!(Config::read(&path).expect("doc lai"), written);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B2 — a corrupt or semantically invalid file makes the merged save fail and leaves the
    /// EN: original bytes untouched.
    /// VI: B2 — file hỏng cú pháp hoặc sai kiểu làm lưu merge thất bại và giữ nguyên bytes cũ.
    #[test]
    fn b2_merged_save_rejects_corrupt_disk_without_overwriting() {
        for (tag, original) in [
            ("b2-corrupt-syntax", "day khong phai toml {{{\n"),
            ("b2-corrupt-type", "[input]\ncode_table = 5\n"),
        ] {
            let dir = test_dir(tag);
            std::fs::create_dir_all(&dir).expect("tao thu muc tam");
            let path = dir.join("config.toml");
            std::fs::write(&path, original).expect("ghi file hong");
            let baseline = Config::default();
            let mut draft = baseline.clone();
            draft.ui.theme = ThemeMode::Dark;
            let error = draft
                .save_merged_atomic(&baseline, &path)
                .expect_err("file hong phai tu choi ghi");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{tag}");
            assert_eq!(
                std::fs::read_to_string(&path).expect("doc lai"),
                original,
                "{tag}"
            );
            assert!(!path.with_extension("toml.tmp").exists(), "{tag}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// EN: B2 — when the file does not exist, a merged save treats disk as defaults, writes the
    /// EN: effective config, and returns what was written.
    /// VI: B2 — khi chưa có file, lưu merge coi đĩa là mặc định, ghi config hiệu lực và trả lại
    /// VI: đúng nội dung đã ghi.
    #[test]
    fn b2_merged_save_missing_file_uses_defaults() {
        let dir = test_dir("b2-missing");
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let baseline = Config::default();
        let mut draft = baseline.clone();
        draft.ui.theme = ThemeMode::Dark;
        draft.hotkey.vk = 0x56;
        let written = draft
            .save_merged_atomic(&baseline, &path)
            .expect("ghi file moi");
        assert_eq!(written, draft);
        assert_eq!(Config::read(&path).expect("doc lai"), draft);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
