//! GitHub releases: what the latest release is and which of its files fits
//! this platform.

use semver::Version;
use serde_json::Value;

use crate::Error;

/// A published release newer than the running version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Its version, from the tag `v<version>`.
    pub version: Version,
    /// The release page, for the notes.
    pub page_url: String,
    /// The installer for this platform.
    pub asset: Asset,
    /// `SHA256SUMS.txt` of the release.
    pub sums_url: String,
}

/// A file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// File name.
    pub name: String,
    /// Download address.
    pub url: String,
    /// Size in bytes, as GitHub lists it.
    pub size: u64,
}

/// Reads the `releases/latest` reply. `None` when the latest release is a
/// draft, a pre-release, or not newer than `current`; an error when it is
/// newer but has no file for this platform or no checksums.
pub fn parse_latest(
    json: &str,
    current: &Version,
    suffixes: &[impl AsRef<str>],
) -> Result<Option<Release>, Error> {
    let v: Value = serde_json::from_str(json).map_err(|e| Error::BadReply(e.to_string()))?;
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return Ok(None);
    }
    let tag = v["tag_name"]
        .as_str()
        .ok_or_else(|| Error::BadReply("no tag_name".into()))?;
    let version = Version::parse(tag.trim_start_matches('v'))
        .map_err(|_| Error::BadReply(format!("release tag {tag} is not a version")))?;
    if version <= *current {
        return Ok(None);
    }
    let assets: Vec<Asset> = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Asset {
                name: a["name"].as_str()?.to_string(),
                url: a["browser_download_url"].as_str()?.to_string(),
                size: a["size"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    let asset = suffixes
        .iter()
        .find_map(|s| assets.iter().find(|a| a.name.ends_with(s.as_ref())))
        .cloned()
        .ok_or_else(|| Error::NoAssetForPlatform {
            version: version.to_string(),
        })?;
    let sums_url = assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .map(|a| a.url.clone())
        .ok_or_else(|| Error::NoChecksums {
            version: version.to_string(),
        })?;
    for url in [&asset.url, &sums_url] {
        if !is_https(url) {
            return Err(Error::NotHttps { url: url.clone() });
        }
    }
    Ok(Some(Release {
        version,
        page_url: v["html_url"].as_str().unwrap_or_default().to_string(),
        asset,
        sums_url,
    }))
}

/// Whether `url` is an https address with a host.
pub fn is_https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
        && url.len() > 8
}

/// The SHA-256 (lower-case hex) that `SHA256SUMS.txt` lists for `name`.
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        // `sha256sum` marks binary mode with a leading `*`.
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATEST: &str = r#"{
        "tag_name": "v0.2.0", "draft": false, "prerelease": false,
        "html_url": "https://github.com/o/r/releases/tag/v0.2.0",
        "assets": [
            {"name": "app-0.2.0-macos-universal.dmg", "size": 19000000,
             "browser_download_url": "https://example.test/mac.dmg"},
            {"name": "app-0.2.0-windows-x64-setup.exe", "size": 8000000,
             "browser_download_url": "https://example.test/setup.exe"},
            {"name": "app-0.2.0-linux-x64.tar.gz", "size": 9000000,
             "browser_download_url": "https://example.test/linux.tar.gz"},
            {"name": "SHA256SUMS.txt", "size": 204,
             "browser_download_url": "https://example.test/sums"}
        ]
    }"#;

    const WIN: &[&str] = &["-windows-x64-setup.exe"];

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn a_newer_release_brings_the_file_for_this_platform() {
        let r = parse_latest(LATEST, &v("0.1.0"), WIN).unwrap().unwrap();
        assert_eq!(r.version, v("0.2.0"));
        assert_eq!(r.asset.name, "app-0.2.0-windows-x64-setup.exe");
        assert_eq!(r.asset.size, 8_000_000);
        assert_eq!(r.sums_url, "https://example.test/sums");
        assert!(r.page_url.ends_with("/v0.2.0"));
        let linux = parse_latest(LATEST, &v("0.1.0"), &["-linux-x64.tar.gz"])
            .unwrap()
            .unwrap();
        assert_eq!(linux.asset.url, "https://example.test/linux.tar.gz");
    }

    #[test]
    fn a_legacy_file_is_used_when_the_current_one_is_missing() {
        let mac = parse_latest(
            LATEST,
            &v("0.1.0"),
            &["-macos-arm64.dmg", "-macos-universal.dmg"],
        )
        .unwrap()
        .unwrap();
        assert_eq!(mac.asset.url, "https://example.test/mac.dmg");
    }

    #[test]
    fn the_same_or_an_older_release_is_not_an_update() {
        assert_eq!(parse_latest(LATEST, &v("0.2.0"), WIN).unwrap(), None);
        assert_eq!(parse_latest(LATEST, &v("0.3.0"), WIN).unwrap(), None);
        // A pre-release of 0.2.0 is older than 0.2.0.
        assert!(
            parse_latest(LATEST, &v("0.2.0-beta.1"), WIN)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn a_release_without_a_file_for_this_platform_is_an_error() {
        let e = parse_latest(LATEST, &v("0.1.0"), &["-windows-arm64-setup.exe"]).unwrap_err();
        assert!(matches!(e, Error::NoAssetForPlatform { .. }), "{e}");
        let no_sums = LATEST.replace("SHA256SUMS.txt", "other.txt");
        let e = parse_latest(&no_sums, &v("0.1.0"), WIN).unwrap_err();
        assert!(matches!(e, Error::NoChecksums { .. }), "{e}");
    }

    #[test]
    fn drafts_and_prereleases_are_ignored() {
        let pre = LATEST.replace(r#""prerelease": false"#, r#""prerelease": true"#);
        assert_eq!(parse_latest(&pre, &v("0.1.0"), WIN).unwrap(), None);
        let draft = LATEST.replace(r#""draft": false"#, r#""draft": true"#);
        assert_eq!(parse_latest(&draft, &v("0.1.0"), WIN).unwrap(), None);
    }

    #[test]
    fn downloads_must_use_https() {
        assert!(is_https(
            "https://github.com/o/r/releases/download/v1/a.exe"
        ));
        assert!(is_https("HTTPS://github.com/a"));
        assert!(!is_https("http://github.com/a"));
        assert!(!is_https("https://"));
        assert!(!is_https("file:///C:/a.exe"));
        assert!(!is_https(""));

        let plain = LATEST.replace(
            "https://example.test/setup.exe",
            "http://example.test/setup.exe",
        );
        let e = parse_latest(&plain, &v("0.1.0"), WIN).unwrap_err();
        assert!(matches!(e, Error::NotHttps { .. }), "{e}");
        let sums = LATEST.replace("https://example.test/sums", "http://example.test/sums");
        assert!(parse_latest(&sums, &v("0.1.0"), WIN).is_err());
    }

    #[test]
    fn checksums_are_found_by_file_name() {
        let sums = "6970ea381f12530845a7848d3bb5d1d34cbc1dd8ae891be85c89ef3dbb090d3e  app-0.1.0-macos-universal.dmg\n\
                    FC694D7C5CDD6B03C76DD9858AC5B7E3F90C41CCE649C6FF490C530BACBBD809 *app-0.1.0-windows-x64-setup.exe\n";
        assert_eq!(
            checksum_for(sums, "app-0.1.0-windows-x64-setup.exe").as_deref(),
            Some("fc694d7c5cdd6b03c76dd9858ac5b7e3f90c41cce649c6ff490c530bacbbd809")
        );
        assert!(checksum_for(sums, "app-0.1.0-macos-universal.dmg").is_some());
        assert_eq!(checksum_for(sums, "other.zip"), None);
        assert_eq!(checksum_for("abc  x.zip", "x.zip"), None);
    }
}
