//! EN: GitHub Releases list parsing and manual-update channel selection.
//! VI: Phân tích danh sách GitHub Releases và chọn kênh cập nhật thủ công.

use semver::Version;
use serde::Deserialize;

use crate::UpdateError;
use crate::manifest::version_from_tag;

/// EN: A non-draft release discovered from the fixed repository.
/// VI: Một release không phải draft được phát hiện từ repository cố định.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: Version,
    pub tag: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    draft: bool,
}

/// EN: Parses GitHub API release JSON, skipping drafts and tags that are not strict semver with `v`.
/// VI: Phân tích JSON release của GitHub, bỏ qua draft và tag không phải semver chặt có tiền tố `v`.
pub fn parse_releases(bytes: &[u8]) -> Result<Vec<ReleaseInfo>, UpdateError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::ReleasesInvalid(error.to_string()))?;
    let array = value
        .as_array()
        .ok_or_else(|| UpdateError::ReleasesInvalid("phản hồi không phải mảng".to_owned()))?;
    let mut releases = Vec::new();
    for item in array {
        let Ok(entry) = serde_json::from_value::<ApiRelease>(item.clone()) else {
            continue;
        };
        if entry.draft {
            continue;
        }
        let Some(tag) = entry.tag_name else {
            continue;
        };
        let Some(version) = version_from_tag(&tag) else {
            continue;
        };
        releases.push(ReleaseInfo { version, tag });
    }
    Ok(releases)
}

/// EN: Parses the `/releases/latest` object; stable channel rejects prerelease or invalid tags.
/// VI: Phân tích đối tượng `/releases/latest`; kênh stable từ chối prerelease hoặc tag không hợp lệ.
pub fn parse_latest_release(bytes: &[u8]) -> Result<Option<ReleaseInfo>, UpdateError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::ReleasesInvalid(error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| UpdateError::ReleasesInvalid("phản hồi không phải đối tượng".to_owned()))?;
    if object.get("draft").and_then(serde_json::Value::as_bool) == Some(true)
        || object
            .get("prerelease")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
    {
        return Ok(None);
    }
    let Some(tag) = object.get("tag_name").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let Some(version) = version_from_tag(tag) else {
        return Ok(None);
    };
    if !version.pre.is_empty() {
        return Ok(None);
    }
    Ok(Some(ReleaseInfo {
        version,
        tag: tag.to_owned(),
    }))
}

/// EN: Selects the highest version newer than current; stable clients never receive prereleases.
/// VI: Chọn phiên bản cao nhất mới hơn hiện tại; bản stable không bao giờ nhận prerelease.
pub fn select_release(releases: &[ReleaseInfo], current: &Version) -> Option<ReleaseInfo> {
    releases
        .iter()
        .filter(|release| release.version > *current)
        .filter(|release| !current.pre.is_empty() || release.version.pre.is_empty())
        .max_by(|left, right| left.version.cmp(&right.version))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn releases_json() -> &'static [u8] {
        br#"[
            {"tag_name":"v0.1.0-beta.1","draft":false},
            {"tag_name":"v0.1.0-beta.2","draft":false},
            {"tag_name":"v0.1.1","draft":false},
            {"tag_name":"v0.2.0","draft":true},
            {"tag_name":"not-a-version","draft":false},
            {"tag_name":"v9.0.0","draft":true}
        ]"#
    }

    #[test]
    fn u1_release_parser_skips_drafts_and_invalid_tags() {
        let releases = parse_releases(releases_json()).expect("JSON hop le");
        let versions: Vec<String> = releases
            .iter()
            .map(|release| release.version.to_string())
            .collect();
        assert_eq!(versions, ["0.1.0-beta.1", "0.1.0-beta.2", "0.1.1"]);
        assert!(parse_releases(br#"{"message":"rate limited"}"#).is_err());
        assert!(parse_releases(b"not json").is_err());
    }

    #[test]
    fn u1_release_selection_orders_prereleases_and_respects_stable_channel() {
        let releases = parse_releases(releases_json()).expect("JSON hop le");
        let beta = Version::parse("0.1.0-beta.1").expect("version hop le");
        let selected = select_release(&releases, &beta).expect("co ban moi hon");
        assert_eq!(selected.version.to_string(), "0.1.1");

        let stable = Version::parse("0.1.0").expect("version hop le");
        let selected = select_release(&releases, &stable).expect("co ban moi hon");
        assert_eq!(selected.version.to_string(), "0.1.1");

        let newest = Version::parse("0.1.1").expect("version hop le");
        assert_eq!(select_release(&releases, &newest), None);

        let beta_only = parse_releases(br#"[{"tag_name":"v0.1.0-beta.2","draft":false}]"#)
            .expect("JSON hop le");
        assert_eq!(
            select_release(&beta_only, &beta)
                .expect("co ban beta moi hon")
                .version
                .to_string(),
            "0.1.0-beta.2"
        );
        assert_eq!(select_release(&beta_only, &stable), None);
    }

    #[test]
    fn u1_stable_channel_ignores_newer_prerelease() {
        let releases = parse_releases(
            br#"[{"tag_name":"v0.2.0-beta.1","draft":false},{"tag_name":"v0.1.1","draft":false}]"#,
        )
        .expect("JSON hop le");
        let stable = Version::parse("0.1.0").expect("version hop le");
        let selected = select_release(&releases, &stable).expect("co ban on dinh moi hon");
        assert_eq!(selected.version.to_string(), "0.1.1");
    }

    #[test]
    fn u1_latest_release_parser_requires_stable_valid_tag() {
        let stable =
            parse_latest_release(br#"{"tag_name":"v0.2.0","draft":false,"prerelease":false}"#)
                .expect("JSON hop le")
                .expect("co ban stable");
        assert_eq!(stable.version.to_string(), "0.2.0");
        assert_eq!(stable.tag, "v0.2.0");

        assert_eq!(
            parse_latest_release(
                br#"{"tag_name":"v0.2.0-beta.1","draft":false,"prerelease":true}"#
            )
            .expect("JSON hop le"),
            None
        );
        assert_eq!(
            parse_latest_release(br#"{"tag_name":"v0.2.0","draft":true,"prerelease":false}"#)
                .expect("JSON hop le"),
            None
        );
        assert!(parse_latest_release(b"[]").is_err());
    }
}
