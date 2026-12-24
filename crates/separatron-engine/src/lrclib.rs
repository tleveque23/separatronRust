//! Looks a song's lyrics up on LRCLIB (lrclib.net), port of the Swift app's `LyricsSearch`. Only the
//! title and the artist leave the computer.

use separatron_core::{FoundLyrics, LRCLib, LRCLibResult};
use std::sync::OnceLock;
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent("Separatron")
                .https_only(true)
                .timeout(Duration::from_secs(15))
                .build()
                .ok()
        })
        .as_ref()
}

pub(crate) async fn read_bounded(mut response: reqwest::Response, max_bytes: usize) -> Option<Vec<u8>> {
    if response.content_length().is_some_and(|len| len > max_bytes as u64) {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    Some(body)
}

/// The plain lyrics of the first result about as long as the song, with when each line is sung
/// when LRCLIB knows; `None` when LRCLIB doesn't know it, or can't be reached.
pub async fn find(title: &str, artist: &str, duration: f64) -> Option<FoundLyrics> {
    let response = client()?.get(LRCLib::search_url(title, artist)).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = read_bounded(response, MAX_RESPONSE_BYTES).await?;
    let results: Vec<LRCLibResult> = serde_json::from_slice(&bytes).ok()?;
    LRCLib::pick(&results, duration)
}
