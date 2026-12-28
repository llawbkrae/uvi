//! EN: Signed update manifest, release URLs, and Ed25519 verification.
//! VI: Manifest cập nhật có chữ ký, URL release và xác minh Ed25519.

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::UpdateError;

/// EN: GitHub repository that owns releases.
/// VI: Repository GitHub sở hữu release.
pub const GITHUB_REPOSITORY: &str = "llawbkrae/uvi";
/// EN: Manifest asset name attached to each release.
/// VI: Tên asset manifest gắn với mỗi release.
pub const MANIFEST_ASSET_NAME: &str = "update.json";
/// EN: Signature asset name attached to each release.
/// VI: Tên asset chữ ký gắn với mỗi release.
pub const SIGNATURE_ASSET_NAME: &str = "update.json.sig";
/// EN: Largest update archive accepted from the network or ZIP.
/// VI: Kích thước tối đa của gói cập nhật nhận từ mạng hoặc ZIP.
pub const MAX_ARCHIVE_SIZE: u64 = 64 * 1024 * 1024;
/// EN: Largest GitHub Releases API response accepted.
/// VI: Kích thước tối đa của phản hồi GitHub Releases API.
pub const MAX_RELEASES_RESPONSE_SIZE: usize = 8 * 1024 * 1024;
/// EN: Largest update manifest accepted.
/// VI: Kích thước tối đa của manifest cập nhật.
pub const MAX_MANIFEST_SIZE: usize = 64 * 1024;
/// EN: Largest signature file accepted.
/// VI: Kích thước tối đa của tệp chữ ký.
pub const MAX_SIGNATURE_SIZE: usize = 1024;
/// EN: Schema version understood by this build.
/// VI: Phiên bản schema mà bản build này hiểu.
pub const UPDATE_SCHEMA: u32 = 1;
/// EN: Public key (hex Ed25519) embedded in the application.
/// VI: Khóa công khai (Ed25519 dạng hex) nhúng trong ứng dụng.
pub const UPDATE_PUBLIC_KEY_HEX: &str = include_str!("../../../scripts/update-public-key.hex");

/// EN: One downloadable release archive described by the signed manifest.
/// VI: Một gói phát hành tải được, được mô tả trong manifest có chữ ký.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestAsset {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// EN: Signed metadata for one Windows x64 update.
/// VI: Metadata có chữ ký cho một bản cập nhật Windows x64.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub version: String,
    pub tag: String,
    pub prerelease: bool,
    pub asset: ManifestAsset,
}

/// EN: Parses a repository tag such as `v0.1.0-beta.1` into semver.
/// VI: Phân tích tag repository như `v0.1.0-beta.1` thành semver.
pub fn version_from_tag(tag: &str) -> Option<Version> {
    let text = tag.strip_prefix('v')?;
    let version = Version::parse(text).ok()?;
    (format!("v{version}") == tag).then_some(version)
}

/// EN: Builds the expected Windows x64 package asset name for a version.
/// VI: Tạo tên asset gói Windows x64 mong đợi cho một phiên bản.
pub fn package_asset_name(version: &Version) -> String {
    format!("uvi-v{version}-windows-x64.zip")
}

/// EN: GitHub Releases API endpoint listing releases for the fixed repository.
/// VI: Endpoint GitHub Releases API liệt kê release của repository cố định.
pub fn releases_api_url() -> &'static str {
    "https://api.github.com/repos/llawbkrae/uvi/releases?per_page=100"
}

/// EN: GitHub endpoint for the latest non-prerelease, non-draft release (stable channel).
/// VI: Endpoint GitHub cho release ổn định mới nhất không phải prerelease/draft (kênh stable).
pub fn releases_latest_url() -> &'static str {
    "https://api.github.com/repos/llawbkrae/uvi/releases/latest"
}

fn release_asset_url(version: &Version, asset: &str) -> String {
    format!("https://github.com/{GITHUB_REPOSITORY}/releases/download/v{version}/{asset}")
}

/// EN: Download URL for the signed manifest of a validated version.
/// VI: URL tải manifest có chữ ký của một phiên bản đã được kiểm tra.
pub fn manifest_url(version: &Version) -> String {
    release_asset_url(version, MANIFEST_ASSET_NAME)
}

/// EN: Download URL for the manifest signature of a validated version.
/// VI: URL tải chữ ký manifest của một phiên bản đã được kiểm tra.
pub fn signature_url(version: &Version) -> String {
    release_asset_url(version, SIGNATURE_ASSET_NAME)
}

/// EN: Download URL for the package archive of a validated version.
/// VI: URL tải gói ZIP của một phiên bản đã được kiểm tra.
pub fn package_url(version: &Version) -> String {
    release_asset_url(version, &package_asset_name(version))
}

impl Manifest {
    /// EN: Parses and validates manifest bytes; callers must verify the signature first.
    /// VI: Phân tích và kiểm tra bytes manifest; bên gọi phải xác minh chữ ký trước.
    pub fn parse_and_validate(bytes: &[u8]) -> Result<Self, UpdateError> {
        let manifest: Self = serde_json::from_slice(bytes)
            .map_err(|error| UpdateError::ManifestInvalid(error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// EN: Checks schema, semver/tag agreement, prerelease flag, asset name, size, and hash shape.
    /// VI: Kiểm tra schema, sự khớp semver/tag, cờ prerelease, tên asset, kích thước và dạng hash.
    pub fn validate(&self) -> Result<(), UpdateError> {
        if self.schema != UPDATE_SCHEMA {
            return Err(UpdateError::ManifestInvalid(format!(
                "schema {} không được hỗ trợ",
                self.schema
            )));
        }
        let version = Version::parse(&self.version)
            .map_err(|_| UpdateError::VersionInvalid(self.version.clone()))?;
        if self.tag != format!("v{version}") {
            return Err(UpdateError::ManifestInvalid(
                "tag không khớp version".to_owned(),
            ));
        }
        if self.prerelease == version.pre.is_empty() {
            return Err(UpdateError::ManifestInvalid(
                "cờ prerelease không khớp version".to_owned(),
            ));
        }
        if self.asset.name != package_asset_name(&version) {
            return Err(UpdateError::ManifestInvalid(
                "tên asset không đúng định dạng Windows x64".to_owned(),
            ));
        }
        if self.asset.size == 0 || self.asset.size > MAX_ARCHIVE_SIZE {
            return Err(UpdateError::ManifestInvalid(
                "kích thước asset ngoài giới hạn".to_owned(),
            ));
        }
        let digest = hex::decode(self.asset.sha256.trim())
            .map_err(|_| UpdateError::ManifestInvalid("SHA-256 không phải hex".to_owned()))?;
        if digest.len() != 32 {
            return Err(UpdateError::ManifestInvalid(
                "SHA-256 phải dài 32 byte".to_owned(),
            ));
        }
        Ok(())
    }

    /// EN: Parsed semver for a manifest that has already passed `validate`.
    /// VI: Semver đã phân tích cho manifest đã vượt qua `validate`.
    pub fn version(&self) -> Result<Version, UpdateError> {
        Version::parse(&self.version).map_err(|_| UpdateError::VersionInvalid(self.version.clone()))
    }
}

fn decode_hex_array<const N: usize>(value: &str) -> Option<[u8; N]> {
    let bytes = hex::decode(value.trim()).ok()?;
    bytes.try_into().ok()
}

/// EN: Verifies an Ed25519 signature over exact manifest bytes with the given public key.
/// VI: Xác minh chữ ký Ed25519 trên đúng bytes manifest bằng khóa công khai cho trước.
pub fn verify_signature(
    manifest_bytes: &[u8],
    signature_hex: &str,
    public_key_hex: &str,
) -> Result<(), UpdateError> {
    let signature_bytes: [u8; 64] =
        decode_hex_array(signature_hex).ok_or(UpdateError::SignatureInvalid)?;
    let key_bytes: [u8; 32] =
        decode_hex_array(public_key_hex).ok_or(UpdateError::SignatureInvalid)?;
    let verifying_key =
        VerifyingKey::from_bytes(&key_bytes).map_err(|_| UpdateError::SignatureInvalid)?;
    let signature = Signature::from_bytes(&signature_bytes);
    verifying_key
        .verify_strict(manifest_bytes, &signature)
        .map_err(|_| UpdateError::SignatureInvalid)
}

/// EN: Verifies the signature with the embedded application key, then parses the manifest.
/// VI: Xác minh chữ ký bằng khóa nhúng trong ứng dụng rồi mới phân tích manifest.
pub fn verify_signed_manifest(
    manifest_bytes: &[u8],
    signature_hex: &str,
) -> Result<Manifest, UpdateError> {
    verify_signed_manifest_with_key(manifest_bytes, signature_hex, UPDATE_PUBLIC_KEY_HEX)
}

/// EN: Same as `verify_signed_manifest` but with an explicit key, mainly for tests.
/// VI: Như `verify_signed_manifest` nhưng truyền khóa tường minh, chủ yếu cho test.
pub fn verify_signed_manifest_with_key(
    manifest_bytes: &[u8],
    signature_hex: &str,
    public_key_hex: &str,
) -> Result<Manifest, UpdateError> {
    verify_signature(manifest_bytes, signature_hex, public_key_hex)?;
    Manifest::parse_and_validate(manifest_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn sample_manifest(version: &str, prerelease: bool) -> Manifest {
        Manifest {
            schema: UPDATE_SCHEMA,
            version: version.to_owned(),
            tag: format!("v{version}"),
            prerelease,
            asset: ManifestAsset {
                name: package_asset_name(&Version::parse(version).expect("version hop le")),
                size: 1234,
                sha256: "0".repeat(64),
            },
        }
    }

    #[test]
    fn u1_manifest_accepts_matching_prerelease_version_and_rejects_mismatches() {
        let manifest = sample_manifest("0.1.0-beta.1", true);
        manifest.validate().expect("manifest hop le");
        assert_eq!(
            manifest.version().expect("semver").to_string(),
            "0.1.0-beta.1"
        );

        let mut wrong_tag = manifest.clone();
        wrong_tag.tag = "v0.1.0-beta.2".to_owned();
        assert!(wrong_tag.validate().is_err());

        let mut wrong_pre = manifest.clone();
        wrong_pre.prerelease = false;
        assert!(wrong_pre.validate().is_err());

        let mut wrong_asset = manifest.clone();
        wrong_asset.asset.name = "uvi.zip".to_owned();
        assert!(wrong_asset.validate().is_err());

        let mut wrong_hash = manifest.clone();
        wrong_hash.asset.sha256 = "xyz".to_owned();
        assert!(wrong_hash.validate().is_err());

        let mut wrong_schema = manifest;
        wrong_schema.schema = 2;
        assert!(wrong_schema.validate().is_err());
    }

    #[test]
    fn u1_manifest_signature_verifies_exact_bytes_and_rejects_tampering() {
        let signing_key = SigningKey::from_bytes(&[7u8; 32]);
        let public_hex = hex::encode(signing_key.verifying_key().to_bytes());
        let manifest = sample_manifest("0.1.0-beta.1", true);
        let bytes = serde_json::to_vec(&manifest).expect("serialize manifest");
        let signature = signing_key.sign(&bytes);
        let signature_hex = hex::encode(signature.to_bytes());

        let parsed = verify_signed_manifest_with_key(&bytes, &signature_hex, &public_hex)
            .expect("chu ky hop le");
        assert_eq!(parsed, manifest);

        let mut tampered = bytes.clone();
        tampered.push(b' ');
        assert_eq!(
            verify_signed_manifest_with_key(&tampered, &signature_hex, &public_hex),
            Err(UpdateError::SignatureInvalid)
        );

        let other_key = hex::encode(
            SigningKey::from_bytes(&[8u8; 32])
                .verifying_key()
                .to_bytes(),
        );
        assert_eq!(
            verify_signed_manifest_with_key(&bytes, &signature_hex, &other_key),
            Err(UpdateError::SignatureInvalid)
        );
        assert_eq!(
            verify_signature(&bytes, "not-hex", &public_hex),
            Err(UpdateError::SignatureInvalid)
        );
    }

    #[test]
    fn u1_release_urls_are_fixed_to_repository_and_validated_version() {
        let version = Version::parse("0.1.0-beta.1").expect("version hop le");
        assert_eq!(
            manifest_url(&version),
            "https://github.com/llawbkrae/uvi/releases/download/v0.1.0-beta.1/update.json"
        );
        assert_eq!(
            signature_url(&version),
            "https://github.com/llawbkrae/uvi/releases/download/v0.1.0-beta.1/update.json.sig"
        );
        assert_eq!(
            package_url(&version),
            "https://github.com/llawbkrae/uvi/releases/download/v0.1.0-beta.1/uvi-v0.1.0-beta.1-windows-x64.zip"
        );
        assert_eq!(
            releases_api_url(),
            "https://api.github.com/repos/llawbkrae/uvi/releases?per_page=100"
        );
        assert_eq!(
            releases_latest_url(),
            "https://api.github.com/repos/llawbkrae/uvi/releases/latest"
        );
        assert_eq!(version_from_tag("v0.1.0-beta.1"), Some(version));
        assert_eq!(version_from_tag("0.1.0-beta.1"), None);
    }

    #[test]
    fn u1_embedded_update_public_key_is_valid_ed25519() {
        let key: [u8; 32] = decode_hex_array(UPDATE_PUBLIC_KEY_HEX).expect("khoa cong khai hex");
        VerifyingKey::from_bytes(&key).expect("khoa cong khai Ed25519 hop le");
    }
}
