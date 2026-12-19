//! Check this fork's stable GitHub release. Never install or launch a remote asset.
use crate::{Result, catalog};
use semver::Version;
use serde::Deserialize;
use std::io::Read;

macro_rules! fork_url {
    ($base:literal, $suffix:literal) => {
        concat!($base, "Daves26/league-profile-tool", $suffix)
    };
}
pub const PROJECT: &str = fork_url!("https://github.com/", "");
pub const RELEASES: &str = fork_url!("https://github.com/", "/releases");
const LATEST: &str = fork_url!("https://api.github.com/repos/", "/releases/latest");

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Latest {
    pub version: String,
    pub newer: bool,
}

fn published(bytes: &[u8], installed: &str) -> Result<Latest> {
    let release: Release = serde_json::from_slice(bytes).map_err(|_| "Invalid release.")?;
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .map_err(|_| "Invalid release version.")?;
    if release.draft || release.prerelease || !version.pre.is_empty() {
        return Err("Not a stable release.".into());
    }
    let local = Version::parse(installed).map_err(|_| "Invalid installed version.")?;
    Ok(Latest {
        newer: version.cmp_precedence(&local).is_gt(),
        version: version.to_string(),
    })
}

pub fn check() -> Result<Option<Latest>> {
    // The public (never LCU-authenticated) client already sets a User-Agent and timeouts.
    let response = catalog::public_client()?
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|_| "Cannot check for updates.")?;
    // Don't silently switch release channels if the repository is moved.
    if response.url().as_str() != LATEST {
        return Err("Unexpected release source.".into());
    }
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let response = response
        .error_for_status()
        .map_err(|_| "Cannot check for updates.")?;
    let mut bytes = Vec::new();
    const MAX: u64 = 1024 * 1024;
    response
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Response interrupted.")?;
    if bytes.len() as u64 > MAX {
        return Err("Release response too large.".into());
    }
    published(&bytes, env!("CARGO_PKG_VERSION")).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(tag: &str, draft: bool, prerelease: bool) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "tag_name": tag, "draft": draft, "prerelease": prerelease,
            // Neither the release page nor any asset URL in a response is ever launched.
            "html_url": "https://example.invalid/", "assets":[{"browser_download_url":"file:///ignored"}]
        })).unwrap()
    }

    #[test]
    fn checks_stable_numeric_versions_and_never_prompts_for_downgrades() {
        let tag = candidate("v3.10.0", false, false);
        assert!(published(&tag, "3.9.8").unwrap().newer);
        assert!(!published(&tag, "3.11.0").unwrap().newer);
        assert!(!published(&tag, "3.10.0+local").unwrap().newer);
        assert!(published(&tag, "3.10.0-rc.1").unwrap().newer);
        assert_eq!(
            published(&candidate("3.0.2", false, false), "3.0.2").unwrap(),
            Latest {
                version: "3.0.2".into(),
                newer: false
            }
        );
    }

    #[test]
    fn ignores_unreleased_or_malformed_metadata() {
        for release in [
            candidate("v4.0.0", true, false),
            candidate("v4.0.0", false, true),
            candidate("v4.0.0-beta.1", false, false),
            candidate("not/a/version", false, false),
            b"{}".to_vec(),
        ] {
            assert!(published(&release, "3.0.2").is_err());
        }
    }

    #[test]
    fn links_are_fixed_to_the_same_fork_as_the_release_check() {
        let project = "Daves26/league-profile-tool";
        assert_eq!(PROJECT, format!("https://github.com/{project}"));
        assert_eq!(RELEASES, format!("{PROJECT}/releases"));
        assert_eq!(
            LATEST,
            format!("https://api.github.com/repos/{project}/releases/latest")
        );
    }
}
