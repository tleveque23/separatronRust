use separatron_core::*;
use std::path::Path;
use uuid::Uuid;

#[test]
fn titles_from_file_names() {
    for (name, expected) in [
        ("Hotel California.mp3", "Hotel California"),
        ("01_My  Song.flac", "01 My Song"),
        ("  .wav", "Untitled"),
        ("No Extension", "No Extension"),
    ] {
        assert_eq!(LibraryRules::title_from_file_name(name), expected);
    }
}

#[test]
fn accepts_audio_files_only() {
    assert!(LibraryRules::is_audio_file(Path::new("/a/b.MP3")));
    assert!(LibraryRules::is_audio_file(Path::new("/a/b.flac")));
    assert!(!LibraryRules::is_audio_file(Path::new("/a/b.pdf")));
}

#[test]
fn song_folder_layout() {
    let id = Uuid::parse_str("00000000-0000-0000-0000-00000000000a").unwrap();
    let folder = SongFolder::new(Path::new("/lib"), id);
    let base = Path::new("/lib/songs/00000000-0000-0000-0000-00000000000A");
    assert_eq!(folder.original("MP3"), base.join("original.mp3"));
    assert_eq!(folder.stem(StemKind::Bass), base.join("stems").join("bass.flac"));
    assert_eq!(folder.peaks_of(StemKind::Kick), base.join("peaks").join("kick.bin"));
}

#[test]
fn search_matches_title_and_artist() {
    for (query, expected) in
        [("", true), ("queen", true), ("bohemian queen", true), ("BOHÉMIAN", true), ("rhapsody eagles", false)]
    {
        assert_eq!(LibraryRules::matches(query, "Bohemian Rhapsody", "Queen"), expected, "{query}");
    }
}

#[test]
fn unique_names_get_a_number() {
    let none: [&str; 0] = [];
    assert_eq!(LibraryRules::unique_name("Untitled Playlist", &none), "Untitled Playlist");
    assert_eq!(LibraryRules::unique_name("Untitled Playlist", &["untitled playlist"]), "Untitled Playlist 2");
    assert_eq!(
        LibraryRules::unique_name("Untitled Playlist", &["Untitled Playlist", "Untitled Playlist 2"]),
        "Untitled Playlist 3"
    );
}

#[test]
fn optional_text_is_trimmed_and_can_be_empty() {
    assert_eq!(LibraryRules::clean_text("  Les   Cowboys Fringants "), "Les Cowboys Fringants");
    assert_eq!(LibraryRules::clean_text("   "), "");
}

#[test]
fn artist_suggestions_match_what_is_typed() {
    let artists = [
        "Les Cowboys Fringants",
        "Queen",
        "les cowboys fringants",
        "Céline Dion",
        "Eagles",
        "",
        "The Dave Brubeck Quartet",
    ];
    let suggest = |typed: &str| LibraryRules::artist_suggestions(typed, &artists, 8);
    assert!(suggest("").is_empty());
    assert_eq!(suggest("cow"), ["Les Cowboys Fringants"]);
    assert_eq!(suggest("celine"), ["Céline Dion"]);
    // A word that starts with the text comes before a name that only contains it.
    assert_eq!(suggest("e"), ["Eagles", "Céline Dion", "Les Cowboys Fringants", "Queen", "The Dave Brubeck Quartet"]);
    // The exact name already typed needs no suggestion.
    assert!(suggest("queen ").is_empty());
    assert!(suggest("zzz").is_empty());
}

#[test]
fn a_newer_release_is_found() {
    use separatron_core::UpdateRules;
    assert_eq!(UpdateRules::version("v0.1.5"), Some(vec![0, 1, 5]));
    assert_eq!(UpdateRules::version("0.2.0-beta"), Some(vec![0, 2, 0]));
    assert_eq!(UpdateRules::version("nightly"), None);
    assert!(UpdateRules::is_newer("v0.1.5", "0.1.4"));
    assert!(UpdateRules::is_newer("v0.2", "0.1.9"));
    assert!(UpdateRules::is_newer("v0.10.0", "0.9.0"));
    assert!(!UpdateRules::is_newer("v0.1.4", "0.1.4"));
    assert!(!UpdateRules::is_newer("v0.1", "0.1.0"));
    assert!(!UpdateRules::is_newer("v0.1.3", "0.1.4"));
    assert!(!UpdateRules::is_newer("latest", "0.1.4"));
}

#[test]
fn whats_new_opens_at_the_first_launch_of_a_newer_version() {
    use separatron_core::WhatsNewRules;
    assert!(WhatsNewRules::shows_at_launch(Some("0.8.0"), "0.9.0", true));
    assert!(WhatsNewRules::shows_at_launch(Some("0.8.0"), "0.9.0", false));
    assert!(!WhatsNewRules::shows_at_launch(Some("0.9.0"), "0.9.0", true));
    assert!(!WhatsNewRules::shows_at_launch(Some("0.10.0"), "0.9.0", true));
    // Before the window existed: an older version was used when there are songs.
    assert!(WhatsNewRules::shows_at_launch(None, "0.9.0", true));
    assert!(!WhatsNewRules::shows_at_launch(None, "0.9.0", false));
}
