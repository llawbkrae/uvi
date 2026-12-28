//! EN: Package SHA-256/size verification and safe ZIP extraction with a fixed allowlist.
//! VI: Xác minh SHA-256/kích thước gói và giải nén ZIP an toàn theo danh sách cho phép cố định.

use std::io::{Cursor, Read};
use std::sync::LazyLock;

use sha2::{Digest, Sha256};

use crate::UpdateError;
use crate::manifest::{MAX_ARCHIVE_SIZE, Manifest};

/// EN: Only these package files may be written by an update, in this order.
/// VI: Chỉ các tệp gói này được ghi khi cập nhật, theo thứ tự này.
pub const PACKAGE_FILES: [&str; 6] = [
    "uvi.exe",
    "README.md",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "third_party/cpui/LICENSE",
    "third_party/cpui/NOTICE",
];

/// EN: Allowed ZIP directory entries (created by PowerShell Compress-Archive).
/// VI: Các mục thư mục ZIP được phép (do PowerShell Compress-Archive tạo).
const ALLOWED_DIRECTORIES: [&str; 2] = ["third_party/", "third_party/cpui/"];

/// EN: One verified package file read from the ZIP into memory.
/// VI: Một tệp gói đã được đọc từ ZIP vào bộ nhớ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageFile {
    pub path: &'static str,
    pub bytes: Vec<u8>,
}

/// EN: Lowercase hex SHA-256 of bytes.
/// VI: SHA-256 của bytes dạng hex thường.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

/// EN: Checks archive length and SHA-256 against the signed manifest.
/// VI: Kiểm tra độ dài và SHA-256 của gói với manifest có chữ ký.
pub fn verify_archive(manifest: &Manifest, archive: &[u8]) -> Result<(), UpdateError> {
    let actual_size = u64::try_from(archive.len()).unwrap_or(u64::MAX);
    if actual_size != manifest.asset.size {
        return Err(UpdateError::SizeMismatch);
    }
    if !sha256_hex(archive).eq_ignore_ascii_case(&manifest.asset.sha256) {
        return Err(UpdateError::HashMismatch);
    }
    Ok(())
}

/// EN: Extracts only the fixed package files, rejecting unexpected, duplicate, oversized, or unsafe entries.
/// VI: Chỉ giải nén các tệp gói cố định, từ chối mục lạ, trùng, quá lớn hoặc không an toàn.
pub fn extract_package(archive: &[u8]) -> Result<Vec<PackageFile>, UpdateError> {
    static INDEX_BY_PATH: LazyLock<std::collections::HashMap<&'static str, usize>> =
        LazyLock::new(|| {
            PACKAGE_FILES
                .iter()
                .enumerate()
                .map(|(index, path)| (*path, index))
                .collect()
        });
    let cursor = Cursor::new(archive);
    let mut zip = zip::ZipArchive::new(cursor)
        .map_err(|error| UpdateError::ArchiveInvalid(error.to_string()))?;
    let mut selected: [Option<Vec<u8>>; PACKAGE_FILES.len()] = std::array::from_fn(|_| None);
    let mut total_bytes = 0u64;

    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| UpdateError::ArchiveInvalid(error.to_string()))?;
        let name = entry.name().to_owned();
        if entry.is_dir() {
            if ALLOWED_DIRECTORIES.contains(&name.as_str()) {
                continue;
            }
            return Err(UpdateError::UnexpectedFile(name));
        }
        if name.contains('\\') || name.starts_with('/') || name.contains("..") {
            return Err(UpdateError::UnexpectedFile(name));
        }
        let Some(&file_index) = INDEX_BY_PATH.get(name.as_str()) else {
            return Err(UpdateError::UnexpectedFile(name));
        };
        if selected[file_index].is_some() {
            return Err(UpdateError::DuplicateFile(name));
        }
        let declared = entry.size();
        if declared > MAX_ARCHIVE_SIZE {
            return Err(UpdateError::FileTooLarge(name));
        }
        let capacity = usize::try_from(declared).unwrap_or(0);
        let mut bytes = Vec::with_capacity(capacity);
        let mut limited = (&mut entry).take(MAX_ARCHIVE_SIZE + 1);
        limited
            .read_to_end(&mut bytes)
            .map_err(|error| UpdateError::ArchiveInvalid(error.to_string()))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_ARCHIVE_SIZE {
            return Err(UpdateError::FileTooLarge(name));
        }
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) != declared {
            return Err(UpdateError::ArchiveInvalid(format!(
                "kích thước giải nén của {name} không khớp"
            )));
        }
        total_bytes = total_bytes.saturating_add(declared);
        if total_bytes > MAX_ARCHIVE_SIZE {
            return Err(UpdateError::FileTooLarge(name));
        }
        if file_index == 0 && !bytes.starts_with(b"MZ") {
            return Err(UpdateError::ArchiveInvalid(
                "uvi.exe không phải tệp PE".to_owned(),
            ));
        }
        selected[file_index] = Some(bytes);
    }

    let mut package = Vec::with_capacity(PACKAGE_FILES.len());
    for (index, path) in PACKAGE_FILES.into_iter().enumerate() {
        let Some(bytes) = selected[index].take() else {
            return Err(UpdateError::MissingFile(path));
        };
        package.push(PackageFile { path, bytes });
    }
    Ok(package)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{ManifestAsset, UPDATE_SCHEMA, package_asset_name};
    use semver::Version;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn sample_manifest(archive: &[u8]) -> Manifest {
        let version = Version::parse("0.1.0-beta.1").expect("version hop le");
        Manifest {
            schema: UPDATE_SCHEMA,
            version: version.to_string(),
            tag: format!("v{version}"),
            prerelease: true,
            asset: ManifestAsset {
                name: package_asset_name(&version),
                size: u64::try_from(archive.len()).expect("kich thuoc zip"),
                sha256: sha256_hex(archive),
            },
        }
    }

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(*name, options).expect("them tep zip");
            writer.write_all(bytes).expect("ghi tep zip");
        }
        writer.finish().expect("hoan tat zip").into_inner()
    }

    fn good_entries() -> Vec<(&'static str, &'static [u8])> {
        vec![
            ("uvi.exe", b"MZuvitest" as &[u8]),
            ("README.md", b"readme"),
            ("LICENSE", b"license"),
            ("THIRD_PARTY_NOTICES.md", b"notices"),
            ("third_party/cpui/LICENSE", b"cpui license"),
            ("third_party/cpui/NOTICE", b"cpui notice"),
        ]
    }

    #[test]
    fn u1_package_hash_and_size_match_signed_manifest() {
        let archive = build_zip(&good_entries());
        let manifest = sample_manifest(&archive);
        verify_archive(&manifest, &archive).expect("goi hop le");

        let mut wrong_size = manifest.clone();
        wrong_size.asset.size += 1;
        assert_eq!(
            verify_archive(&wrong_size, &archive),
            Err(UpdateError::SizeMismatch)
        );

        let mut wrong_hash = manifest;
        wrong_hash.asset.sha256 = "0".repeat(64);
        assert_eq!(
            verify_archive(&wrong_hash, &archive),
            Err(UpdateError::HashMismatch)
        );
    }

    #[test]
    fn u1_package_extracts_only_allowlisted_files_in_order() {
        let archive = build_zip(&good_entries());
        let package = extract_package(&archive).expect("goi hop le");
        let names: Vec<&str> = package.iter().map(|file| file.path).collect();
        assert_eq!(names, PACKAGE_FILES);
        assert_eq!(package[0].bytes, b"MZuvitest");
    }

    #[test]
    fn u1_package_rejects_unexpected_missing_and_parent_paths() {
        let mut unexpected = good_entries();
        unexpected.push(("config.toml", b"x"));
        let archive = build_zip(&unexpected);
        assert!(matches!(
            extract_package(&archive),
            Err(UpdateError::UnexpectedFile(_))
        ));

        let mut missing = good_entries();
        missing.pop();
        let archive = build_zip(&missing);
        assert_eq!(
            extract_package(&archive),
            Err(UpdateError::MissingFile("third_party/cpui/NOTICE"))
        );

        let mut traversal = good_entries();
        traversal.push(("../evil", b"x"));
        let archive = build_zip(&traversal);
        assert!(matches!(
            extract_package(&archive),
            Err(UpdateError::UnexpectedFile(_))
        ));
    }
}
