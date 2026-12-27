//! Su kien phim da chuan hoa va ngu canh cau hinh.

use uvi_lang::RenderCfg;

/// Mot phim, da phan loai o bien Win32 (`uvi-win`).
///
/// Crate nay khong biet ma phim ao (VK code) — nho vay khong phu thuoc `windows` (R4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Ky tu van ban that su: layout da ap shift/caps.
    ///
    /// Phim co ctrl/alt/win KHONG duoc map vao day — chung la [`Key::Other`], neu khong
    /// Ctrl+S se thanh chu `s` di vao engine.
    Char(char),
    Backspace,
    Enter,
    Tab,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    /// Moi phim con lai: F1–F12, Delete, PageUp/PageDown, Esc, phim he thong...
    Other,
}

impl Key {
    /// Ky tu thuoc "tu dang go": chu va so.
    ///
    /// So KHONG ket thuc tu (docs/09 ca #14) nen no phai nam trong tu; dau cau thi khong.
    pub fn is_word_char(c: char) -> bool {
        c.is_alphanumeric()
    }
}

/// Mot lan bam hoac nha phim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub is_down: bool,
}

impl KeyEvent {
    pub fn down(key: Key) -> Self {
        Self { key, is_down: true }
    }

    pub fn up(key: Key) -> Self {
        Self {
            key,
            is_down: false,
        }
    }

    pub fn char(ch: char) -> Self {
        Self::down(Key::Char(ch))
    }
}

/// Ngu canh cau hinh ma policy duoc phep doc — khong I/O, khong doc bien toan cuc.
///
/// Bang ma va kieu dat dau di vao day thay vi goi ra file, nho vay cung mot test chay
/// duoc nhieu cau hinh ma khong can khoi tao lai process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub render: RenderCfg,
}

impl Context {
    pub fn new(render: RenderCfg) -> Self {
        Self { render }
    }
}
