//! The latest release of the app on GitHub, to tell people when a new version is out. Only a request
//! for the release leaves the computer.

/// The app's repository on GitHub.
pub const REPOSITORY: &str = "tleveque23/separatronRust";

/// A release: its tag ("v0.1.5") and its page, where its files are downloaded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
    #[serde(rename = "html_url")]
    pub page: String,
}

/// The latest release; `None` offline, or when GitHub doesn't answer.
pub async fn latest() -> Option<Release> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let response =
        crate::lrclib::client()?.get(url).header("Accept", "application/vnd.github+json").send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let release: Release = response.json().await.ok()?;
    release.page.starts_with("https://github.com/").then_some(release)
}
