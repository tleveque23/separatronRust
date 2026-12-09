//! Looks a song's lyrics up on LRCLIB (lrclib.net), port of the Swift app's `LyricsSearch`. Only the
//! title and the artist leave the computer.

use separatron_core::{FoundLyrics, LRCLib, LRCLibResult};
use std::sync::OnceLock;
use std::time::Duration;

pub(crate) fn client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder().user_agent("Separatron").timeout(Duration::from_secs(15)).build().ok()
        })
        .as_ref()
}

/// The plain lyrics of the first result about as long as the song, with when each line is sung
/// when LRCLIB knows; `None` when LRCLIB doesn't know it, or can't be reached.
pub async fn find(title: &str, artist: &str, duration: f64) -> Option<FoundLyrics> {
    let response = client()?.get(LRCLib::search_url(title, artist)).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let results: Vec<LRCLibResult> = response.json().await.ok()?;
    LRCLib::pick(&results, duration)
}
