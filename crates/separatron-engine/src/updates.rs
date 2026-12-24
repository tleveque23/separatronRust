//! The latest release of the app on GitHub, to tell people when a new version is out. Only a request
//! for the recent releases leaves the computer.

use separatron_core::{ReleaseNote, UpdateRules};

/// The app's repository on GitHub.
pub const REPOSITORY: &str = "tleveque23/separatronRust";

/// A release: its tag ("v0.1.5"), its page, and its combined release notes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
    #[serde(rename = "html_url")]
    pub page: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    /// Release notes to show in the update dialog (newest first; for a patch release like 1.5.1,
    /// includes 1.5.1 and earlier releases in the same 1.5.x series).
    #[serde(skip)]
    pub notes: Vec<ReleaseNote>,
}

const MAX_RESPONSE_BYTES: usize = 512 * 1024;

/// The latest published release with its notes, in French or English; `None` offline, or when GitHub doesn't answer.
pub async fn latest(french: bool) -> Option<Release> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=10");
    let response =
        crate::lrclib::client()?.get(url).header("Accept", "application/vnd.github+json").send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = crate::lrclib::read_bounded(response, MAX_RESPONSE_BYTES).await?;
    let releases: Vec<Release> = serde_json::from_slice(&bytes).ok()?;
    let expected = format!("https://github.com/{REPOSITORY}/");
    let mut published: Vec<Release> = releases
        .into_iter()
        .filter(|r| {
            !r.draft && !r.prerelease && r.page.starts_with(&expected) && UpdateRules::version(&r.tag).is_some()
        })
        .collect();
    published.sort_by(|a, b| {
        let mut va = UpdateRules::version(&a.tag).unwrap_or_default();
        let mut vb = UpdateRules::version(&b.tag).unwrap_or_default();
        let len = va.len().max(vb.len());
        va.resize(len, 0);
        vb.resize(len, 0);
        vb.cmp(&va)
    });
    let mut latest = published.first()?.clone();
    let pairs: Vec<(&str, &str)> = published.iter().map(|r| (r.tag.as_str(), r.body.as_str())).collect();
    latest.notes = UpdateRules::collect_notes(&pairs, &latest.tag, french);
    Some(latest)
}
