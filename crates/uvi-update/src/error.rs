//! EN: Errors shared by the pure update policy crate.
//! VI: Lỗi dùng chung của crate chính sách cập nhật thuần.

use thiserror::Error;

/// EN: A validation or verification failure in update metadata or a package.
/// VI: Lỗi kiểm tra/ xác minh metadata cập nhật hoặc gói cập nhật.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum UpdateError {
    #[error("chữ ký manifest không hợp lệ")]
    SignatureInvalid,
    #[error("manifest không hợp lệ: {0}")]
    ManifestInvalid(String),
    #[error("phiên bản không hợp lệ: {0}")]
    VersionInvalid(String),
    #[error("dữ liệu GitHub Releases không hợp lệ: {0}")]
    ReleasesInvalid(String),
    #[error("SHA-256 của gói cập nhật không khớp")]
    HashMismatch,
    #[error("kích thước gói cập nhật không khớp")]
    SizeMismatch,
    #[error("gói ZIP không hợp lệ: {0}")]
    ArchiveInvalid(String),
    #[error("gói ZIP thiếu tệp bắt buộc: {0}")]
    MissingFile(&'static str),
    #[error("gói ZIP chứa tệp không được phép: {0}")]
    UnexpectedFile(String),
    #[error("gói ZIP chứa tệp bị trùng: {0}")]
    DuplicateFile(String),
    #[error("gói ZIP có tệp quá lớn: {0}")]
    FileTooLarge(String),
}
