//! Mask hoa cho chuoi hien thi (ca #20 — theo dữ liệu oracle, xem `docs/09`).

/// Bit `i` = ky tu thu `i` cua chuoi duoc go HOA.
///
/// Newtype thay cho `u32` tran (m05): moi thao tac tu kiem `i < 32`, nen khong the
/// sinh ra "bit ngoai chuoi" hay tra loi `true` cho vi tri khong ton tai.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaseMask(u32);

impl CaseMask {
    /// Chu thuong toan bo.
    pub const NONE: Self = Self(0);

    /// Dung cho test va cho duong doc lai tu the gioi ben ngoai.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub fn is_upper(self, i: usize) -> bool {
        i < 32 && self.0 & (1 << i) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Dat bit `i`. Vi tri ngoai chuoi bi bo qua thay vi panic (duong hook — R12).
    #[must_use]
    pub fn with_upper(self, i: usize) -> Self {
        if i < 32 {
            Self(self.0 | (1 << i))
        } else {
            self
        }
    }

    #[must_use]
    pub fn without_upper(self, i: usize) -> Self {
        if i < 32 {
            Self(self.0 & !(1 << i))
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_roundtrip_and_bounds() {
        let m = CaseMask::NONE.with_upper(0).with_upper(31);
        assert!(m.is_upper(0));
        assert!(m.is_upper(31));
        assert!(!m.is_upper(1));
        // Vi tri ngoai vung: khong panic, khong bat bit.
        assert!(!m.with_upper(64).is_upper(64));
        assert_eq!(m.without_upper(64), m);
        assert_eq!(CaseMask::from_bits(5).bits(), 5);
        assert!(CaseMask::NONE.is_empty());
    }
}
