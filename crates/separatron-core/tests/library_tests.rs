use separatron_core::*;
use std::path::Path;
use uuid::Uuid;

#[test]
fn titles_from_file_names() {
    for (name, expected) in [
        ("Hotel California.mp3", "Hotel California"),
        ("01_My  Song.flac", "My Song"),
        ("01 Hotel California.mp3", "Hotel California"),
        ("02 - Hotel California.mp3", "Hotel California"),
        ("3. Hotel California.mp3", "Hotel California"),
        ("12 Long Road.mp3", "Long Road"),
        ("1-04 Song.flac", "Song"),
        ("05_my_song.wav", "my song"),
        ("7 Seconds.mp3", "7 Seconds"),
        ("1979.mp3", "1979"),
        ("2-4-6-8 Motorway.mp3", "2-4-6-8 Motorway"),
        ("1.5 Miles.mp3", "1.5 Miles"),
        ("01.mp3", "01"),
        ("99 Luftballons.mp3", "Luftballons"),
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

#[test]
fn sorts_songs() {
    let day = 86_400.0;
    let songs = [("Song 10", "Zoé", 200.0, 3.0 * day), ("song 2", "", 100.0, day), ("Été", "Ariane", 300.0, 2.0 * day)];
    let titles = |field: SongSortField, ascending: bool| {
        let mut sorted = songs.to_vec();
        SongSortRules::sort(&mut sorted, field, ascending, |song| SongSortKey {
            title: song.0,
            artist: song.1,
            duration: song.2,
            created_at: song.3,
        });
        sorted.iter().map(|song| song.0).collect::<Vec<_>>()
    };
    assert_eq!(titles(SongSortField::Title, true), ["Été", "song 2", "Song 10"]);
    assert_eq!(titles(SongSortField::Title, false), ["Song 10", "song 2", "Été"]);
    assert_eq!(titles(SongSortField::Artist, true), ["Été", "Song 10", "song 2"]);
    assert_eq!(titles(SongSortField::Artist, false), ["Song 10", "Été", "song 2"]);
    assert_eq!(titles(SongSortField::Duration, true), ["song 2", "Song 10", "Été"]);
    assert_eq!(titles(SongSortField::DateAdded, false), ["Song 10", "Été", "song 2"]);
    assert!(!SongSortField::DateAdded.starts_ascending() && SongSortField::Title.starts_ascending());
}

#[test]
fn patch_release_includes_earlier_notes_in_same_minor_series() {
    let releases = [
        ("v1.5.1", "Fix metronome.\n\n## Installer\n| OS | File |"),
        ("v1.5.0", "## Nouveau\n- Accordeur\n\n## Limites connues\n- None"),
        ("v1.4.1", "Older series"),
    ];
    let notes = UpdateRules::collect_notes(&releases, "v1.5.1", false);
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].version, "1.5.1");
    assert_eq!(notes[0].body, "Fix metronome.");
    assert_eq!(notes[1].version, "1.5.0");
    assert_eq!(notes[1].body, "## Nouveau\n- Accordeur");

    let major = UpdateRules::collect_notes(&releases[1..], "v1.5.0", false);
    assert_eq!(major.len(), 1);
    assert_eq!(major[0].version, "1.5.0");
}

#[test]
fn release_notes_are_in_the_language_of_the_app() {
    let body = "- Tuner\n\n## Install\nTable\n\n---\n\n- Accordeur\n\n## Installer\nTableau";
    assert_eq!(UpdateRules::extract_notes(body, false), "- Tuner");
    assert_eq!(UpdateRules::extract_notes(body, true), "- Accordeur");
    assert_eq!(UpdateRules::extract_notes("- Accordeur", false), "- Accordeur");
}

#[test]
fn earlier_notes_already_in_a_patch_release_show_once() {
    let releases = [("v1.5.1", "## New in 1.5.1\n- Loop\n\n## New in 1.5.0\n- Tuner"), ("v1.5.0", "- Tuner")];
    let notes = UpdateRules::collect_notes(&releases, "v1.5.1", false);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].version, "1.5.1");
}
