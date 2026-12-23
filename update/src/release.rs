//! Reading the GitHub releases: the newest version of a channel, this program's archive, checksums.

use std::cmp::Ordering;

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

/// The first version with channels: going back further would leave an app that cannot come back.
const OLDEST_GO_BACK: &str = "0.11.0";

/// The newest release that a channel accepts, compared with the running version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Newer(Release),
    /// Older than the running version, which comes from a less stable channel.
    GoBack(Release),
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub found: Found,
    /// Of the running version, `None` if it is not published.
    pub current_notes: Option<String>,
}

/// `asset`: name of this program's archive.
pub fn parse(json: &str, current: &str, channel: Channel, asset: Option<&str>) -> Result<Answer, Error> {
    let releases: Vec<GhRelease> =
        serde_json::from_str(json).map_err(|error| Error::new(ErrorKind::InvalidResponse, error))?;
    if releases.is_empty() {
        return Err(Error::new(ErrorKind::NotPublished, "no release"));
    }
    let current_notes = releases.iter().find(|release| release.number() == current).and_then(|r| r.body.clone());
    let found = find(releases, current, channel, asset);
    Ok(Answer { found, current_notes })
}

fn find(releases: Vec<GhRelease>, current: &str, channel: Channel, asset: Option<&str>) -> Found {
    let newest = releases
        .into_iter()
        .filter_map(|release| Some((release.version()?, release)))
        .filter(|(version, _)| channel.accepts(*version))
        .max_by_key(|(version, _)| *version);
    let (Some((version, release)), Some(current)) = (newest, Version::parse(current)) else {
        return Found::Nothing;
    };
    let can_go_back =
        !channel.accepts(current) && Version::parse(OLDEST_GO_BACK).is_some_and(|oldest| version >= oldest);
    match version.cmp(&current) {
        Ordering::Greater => Found::Newer(release.into_release(asset)),
        Ordering::Less if can_go_back => Found::GoBack(release.into_release(asset)),
        _ => Found::Nothing,
    }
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
        newer(parse(json, current, channel, None).unwrap().found).map(|release| release.version)
    }

    fn newer(found: Found) -> Option<Release> {
        match found {
            Found::Newer(release) => Some(release),
            _ => None,
        }
    }

    fn go_back(json: &str, current: &str, channel: Channel) -> Option<String> {
        match parse(json, current, channel, None).unwrap().found {
            Found::GoBack(release) => Some(release.version),
            _ => None,
        }
    }

    #[test]
    fn release_is_read_from_github_json() {
        let release = newer(parse(JSON, "0.2.0", Channel::Stable, Some("Miroar-Windows.zip")).unwrap().found).unwrap();
        assert_eq!(release.version, "0.2.1");
        assert_eq!(release.notes, "Corrections");
        assert_eq!(release.archive.unwrap().browser_download_url, "https://x/win.zip");
        assert_eq!(release.sums.unwrap().name, SUMS);
    }

    #[test]
    fn up_to_date_or_without_archive() {
        assert_eq!(parse(JSON, "0.2.1", Channel::Stable, Some("Miroar-macOS.zip")).unwrap().found, Found::Nothing);
        for asset in [Some("Miroar-Linux.tar.gz"), None] {
            assert_eq!(newer(parse(JSON, "0.2.0", Channel::Stable, asset).unwrap().found).unwrap().archive, None);
        }
        assert_eq!(parse("<html>", "0.2.0", Channel::Stable, None).unwrap_err().kind, ErrorKind::InvalidResponse);
    }

    #[test]
    fn the_notes_of_the_running_version_come_with_the_answer() {
        let notes = |current| parse(JSON, current, Channel::Stable, None).unwrap().current_notes;
        assert_eq!(notes("0.2.1").as_deref(), Some("Corrections"));
        assert_eq!(notes("0.2.0"), None);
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
    fn a_calmer_channel_offers_to_go_back() {
        let json = published(&[("0.13.0-alpha.1", true), ("0.12.0-beta.2", true), ("0.11.0", false)]);
        assert_eq!(go_back(&json, "0.12.0-beta.2", Channel::Stable).as_deref(), Some("0.11.0"));
        assert_eq!(go_back(&json, "0.13.0-alpha.1", Channel::Beta).as_deref(), Some("0.12.0-beta.2"));
        assert_eq!(go_back(&json, "0.12.0-beta.2", Channel::Beta), None);
        assert_eq!(go_back(&json, "0.11.1", Channel::Stable), None, "a withdrawn release");
    }

    #[test]
    fn nothing_to_go_back_to_before_the_channels() {
        let json = published(&[("0.11.0-beta.1", true), ("0.10.8", false)]);
        assert_eq!(go_back(&json, "0.11.0-beta.1", Channel::Stable), None);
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
