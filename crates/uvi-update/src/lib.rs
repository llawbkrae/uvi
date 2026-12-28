//! EN: Pure update policy for manual uvi updates: signed manifest, semver selection, safe ZIP extraction.
//! VI: Chính sách cập nhật thuần cho cập nhật thủ công uvi: manifest ký, chọn semver, giải nén ZIP an toàn.
//!
//! EN: This crate performs no network, filesystem, process, or clock I/O; callers supply bytes and paths.
//! VI: Crate này không I/O mạng, tệp, tiến trình hay đồng hồ; bên gọi cung cấp bytes và đường dẫn.

#![forbid(unsafe_code)]

mod error;
mod manifest;
mod package;
mod release;

pub use error::UpdateError;
pub use manifest::{
    GITHUB_REPOSITORY, MANIFEST_ASSET_NAME, MAX_ARCHIVE_SIZE, MAX_MANIFEST_SIZE,
    MAX_RELEASES_RESPONSE_SIZE, MAX_SIGNATURE_SIZE, Manifest, ManifestAsset, SIGNATURE_ASSET_NAME,
    UPDATE_PUBLIC_KEY_HEX, UPDATE_SCHEMA, manifest_url, package_asset_name, package_url,
    releases_api_url, releases_latest_url, signature_url, verify_signature, verify_signed_manifest,
    verify_signed_manifest_with_key, version_from_tag,
};
pub use package::{PACKAGE_FILES, PackageFile, extract_package, sha256_hex, verify_archive};
pub use release::{ReleaseInfo, parse_latest_release, parse_releases, select_release};
pub use semver::Version;
