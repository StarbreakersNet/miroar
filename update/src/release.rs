//! Reading the GitHub releases: the newest version of a channel, this program's archive, checksums.

use serde::Deserialize;

use crate::{Channel, Error, ErrorKind, Version};

pub const SUMS: &str = "SHA256SUMS";

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub archive: Option<GhAsset>,
    pub sums: Option<GhAsset>,
}

/// The newest release that `channel` accepts, if it is newer than `current`, with the archive named `asset`.
pub fn parse(json: &str, current: &str, channel: Channel, asset: Option<&str>) -> Result<Option<Release>, Error> {
    let releases: Vec<GhRelease> =
        serde_json::from_str(json).map_err(|error| Error::new(ErrorKind::InvalidResponse, error))?;
    if releases.is_empty() {
        return Err(Error::new(ErrorKind::NotPublished, "no release"));
    }
    let newest = releases
        .into_iter()
        .filter_map(|release| Some((release.version()?, release)))
        .filter(|(version, _)| channel.accepts(*version))
        .max_by_key(|(version, _)| *version);
    let current = Version::parse(current);
    Ok(newest
        .filter(|(version, _)| current.is_some_and(|current| *version > current))
        .map(|(_, release)| release.into_release(asset)))
}

impl GhRelease {
    fn number(&self) -> &str {
        self.tag_name.trim().trim_start_matches(['v', 'V'])
    }

    /// A stable number still marked as a pre-release on GitHub is not published to everyone.
    fn version(&self) -> Option<Version> {
        Version::parse(self.number()).filter(|version| version.channel() != Channel::Stable || !self.prerelease)
    }

    fn into_release(self, asset: Option<&str>) -> Release {
        let find = |name: &str| self.assets.iter().find(|asset| asset.name == name).cloned();
        Release {
            version: self.number().to_owned(),
            archive: asset.and_then(find),
            sums: find(SUMS),
            notes: self.body.unwrap_or_default(),
            url: self.html_url,
        }
    }
}

/// Checksum of a file in a `SHA256SUMS` (`<hex>  <name>` or `<hex> *<name>`).
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        let is_hash = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        (file == name && is_hash).then(|| hash.to_ascii_lowercase())
    })
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    const JSON: &str = r#"[{
        "tag_name": "v0.2.1",
        "html_url": "https://github.com/StarbreakersNet/miroar/releases/tag/0.2.1",
        "body": "Corrections",
        "assets": [
            {"name": "Miroar-macOS.zip", "size": 1234, "browser_download_url": "https://x/mac.zip"},
            {"name": "Miroar-Windows.zip", "size": 999, "browser_download_url": "https://x/win.zip"},
            {"name": "SHA256SUMS", "size": 300, "browser_download_url": "https://x/sums"}
        ]
    }]"#;

    /// In the order GitHub gives them: by date, not by number.
    fn published(tags: &[(&str, bool)]) -> String {
        let releases: Vec<_> = tags
            .iter()
            .map(|(tag, prerelease)| serde_json::json!({"tag_name": tag, "html_url": "", "prerelease": prerelease}))
            .collect();
        serde_json::to_string(&releases).unwrap()
    }

    fn found(json: &str, current: &str, channel: Channel) -> Option<String> {
        parse(json, current, channel, None).unwrap().map(|release| release.version)
    }

    #[test]
    fn release_is_read_from_github_json() {
        let release = parse(JSON, "0.2.0", Channel::Stable, Some("Miroar-Windows.zip")).unwrap().unwrap();
        assert_eq!(release.version, "0.2.1");
        assert_eq!(release.notes, "Corrections");
        assert_eq!(release.archive.unwrap().browser_download_url, "https://x/win.zip");
        assert_eq!(release.sums.unwrap().name, SUMS);
    }

    #[test]
    fn up_to_date_or_without_archive() {
        assert_eq!(parse(JSON, "0.2.1", Channel::Stable, Some("Miroar-macOS.zip")).unwrap(), None);
        assert_eq!(parse(JSON, "0.2.0", Channel::Stable, Some("Miroar-Linux.tar.gz")).unwrap().unwrap().archive, None);
        assert_eq!(parse(JSON, "0.2.0", Channel::Stable, None).unwrap().unwrap().archive, None);
        assert_eq!(parse("<html>", "0.2.0", Channel::Stable, None).unwrap_err().kind, ErrorKind::InvalidResponse);
    }

    #[test]
    fn each_channel_gets_its_newest_version() {
        let json = published(&[
            ("0.10.9", false),
            ("0.12.0-alpha.1", true),
            ("0.11.0-beta.10", true),
            ("0.11.0-beta.9", true),
            ("nightly", true),
            ("0.10.8", false),
        ]);
        assert_eq!(found(&json, "0.10.8", Channel::Stable).as_deref(), Some("0.10.9"));
        assert_eq!(found(&json, "0.11.0-beta.9", Channel::Beta).as_deref(), Some("0.11.0-beta.10"));
        assert_eq!(found(&json, "0.10.8", Channel::Alpha).as_deref(), Some("0.12.0-alpha.1"));
        assert_eq!(found(&json, "0.11.0-beta.10", Channel::Beta), None);
        assert_eq!(found(&json, "0.11.0-beta.10", Channel::Stable), None);
    }

    #[test]
    fn a_beta_moves_on_to_its_stable() {
        let json = published(&[("0.11.0", false), ("0.11.0-beta.3", true)]);
        assert_eq!(found(&json, "0.11.0-beta.3", Channel::Beta).as_deref(), Some("0.11.0"));
        assert_eq!(found(&json, "0.11.0-beta.3", Channel::Stable).as_deref(), Some("0.11.0"));
    }

    #[test]
    fn a_stable_number_marked_as_a_pre_release_is_not_offered() {
        let json = published(&[("0.11.0", true), ("0.10.9", false)]);
        assert_eq!(found(&json, "0.10.8", Channel::Stable).as_deref(), Some("0.10.9"));
    }

    #[test]
    fn no_release_yet() {
        assert_eq!(parse("[]", "0.2.0", Channel::Stable, None).unwrap_err().kind, ErrorKind::NotPublished);
    }

    #[test]
    fn checksums_are_found_by_file_name() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let sums = format!("{a}  Miroar-macOS.zip\n{b} *Miroar-Windows.zip\nnimportequoi\n");
        assert_eq!(checksum_for(&sums, "Miroar-macOS.zip"), Some(a));
        assert_eq!(checksum_for(&sums, "Miroar-Windows.zip"), Some("b".repeat(64)));
        assert_eq!(checksum_for(&sums, "Miroar-Linux.tar.gz"), None);
        assert_eq!(hex(&Sha256::digest(b"abc"))[..8], *"ba7816bf");
    }
}
