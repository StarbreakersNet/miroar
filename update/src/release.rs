//! Lecture d'une Release GitHub : version, archive de ce programme, empreintes.

use serde::Deserialize;

use crate::{Error, ErrorKind};

pub const SUMS: &str = "SHA256SUMS";

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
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

/// La Release si elle est plus récente que `current`, avec l'archive nommée `asset`.
pub fn parse(json: &str, current: &str, asset: Option<&str>) -> Result<Option<Release>, Error> {
    let release: GhRelease =
        serde_json::from_str(json).map_err(|error| Error::new(ErrorKind::InvalidResponse, error))?;
    let version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_owned();
    if !is_newer(&version, current) {
        return Ok(None);
    }
    let find = |name: &str| release.assets.iter().find(|a| a.name == name).cloned();
    Ok(Some(Release {
        notes: release.body.unwrap_or_default(),
        url: release.html_url,
        archive: asset.and_then(find),
        sums: find(SUMS),
        version,
    }))
}

/// `0.7.1` → `[0, 7, 1]` ; un suffixe (`-beta`) est ignoré.
fn version_numbers(version: &str) -> Option<Vec<u64>> {
    let version = version.split(['-', '+']).next()?;
    version.split('.').map(|n| n.parse().ok()).collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (version_numbers(candidate), version_numbers(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Empreinte d'un fichier dans un `SHA256SUMS` (`<hex>  <nom>` ou `<hex> *<nom>`).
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

    const JSON: &str = r#"{
        "tag_name": "v0.2.1",
        "html_url": "https://github.com/StarbreakersNet/miroar/releases/tag/0.2.1",
        "body": "Corrections",
        "assets": [
            {"name": "Miroar-macOS.zip", "size": 1234, "browser_download_url": "https://x/mac.zip"},
            {"name": "Miroar-Server-Windows.zip", "size": 999, "browser_download_url": "https://x/win.zip"},
            {"name": "SHA256SUMS", "size": 300, "browser_download_url": "https://x/sums"}
        ]
    }"#;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("0.7.0", "0.6.0"));
        assert!(is_newer("0.10.0", "0.9.3"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.6.0", "0.6.0"));
        assert!(!is_newer("0.5.9", "0.6.0"));
        assert!(!is_newer("pas-une-version", "0.6.0"));
        assert!(!is_newer("0.7.0-beta", "0.7.0"));
    }

    #[test]
    fn release_is_read_from_github_json() {
        let release = parse(JSON, "0.2.0", Some("Miroar-Server-Windows.zip")).unwrap().unwrap();
        assert_eq!(release.version, "0.2.1");
        assert_eq!(release.notes, "Corrections");
        assert_eq!(release.archive.unwrap().browser_download_url, "https://x/win.zip");
        assert_eq!(release.sums.unwrap().name, SUMS);
    }

    #[test]
    fn up_to_date_or_without_archive() {
        assert_eq!(parse(JSON, "0.2.1", Some("Miroar-macOS.zip")).unwrap(), None);
        assert_eq!(parse(JSON, "0.2.0", Some("Miroar-Linux.tar.gz")).unwrap().unwrap().archive, None);
        assert_eq!(parse(JSON, "0.2.0", None).unwrap().unwrap().archive, None);
        assert_eq!(parse("<html>", "0.2.0", None).unwrap_err().kind, ErrorKind::InvalidResponse);
    }

    #[test]
    fn checksums_are_found_by_file_name() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let sums = format!("{a}  Miroar-macOS.zip\n{b} *Miroar-Server-Windows.zip\nnimportequoi\n");
        assert_eq!(checksum_for(&sums, "Miroar-macOS.zip"), Some(a));
        assert_eq!(checksum_for(&sums, "Miroar-Server-Windows.zip"), Some("b".repeat(64)));
        assert_eq!(checksum_for(&sums, "Miroar-Linux.tar.gz"), None);
        assert_eq!(hex(&Sha256::digest(b"abc"))[..8], *"ba7816bf");
    }
}
