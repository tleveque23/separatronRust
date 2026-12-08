//! LRCLIB on the network: `cargo test -p separatron-engine --test lrclib_tests -- --ignored`.

#[tokio::test]
#[ignore = "needs lrclib.net"]
async fn finds_the_lyrics_of_a_known_song() {
    let lyrics = separatron_engine::lrclib::find("Wish You Were Here", "Pink Floyd", 334.0).await;
    let lyrics = lyrics.expect("LRCLIB knows this song");
    assert!(lyrics.to_lowercase().contains("wish you were here"), "{lyrics}");
}

#[tokio::test]
#[ignore = "needs api.github.com"]
async fn finds_the_latest_release() {
    let release = separatron_engine::updates::latest().await.expect("GitHub answers");
    assert!(release.tag.starts_with('v'), "{release:?}");
    assert!(release.page.starts_with("https://github.com/tleveque23/separatronRust/releases/"), "{release:?}");
}
