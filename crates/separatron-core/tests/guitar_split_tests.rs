use separatron_core::{ExportNaming, GuitarSplit, GuitarSplitResult, SongFolder, StemKind};
use uuid::Uuid;

fn split(guitar: f64, acoustic: f64, electric: f64, rest: f64) -> GuitarSplit {
    let levels = [
        (StemKind::Guitar, guitar),
        (StemKind::AcousticGuitar, acoustic),
        (StemKind::ElectricGuitar, electric),
        (StemKind::OtherGuitar, rest),
    ];
    GuitarSplit { loudest: levels.map(|(kind, level)| (kind.raw_value().to_owned(), level)).into() }
}

#[test]
fn both_guitars_make_a_split_and_the_remainder_shows_when_heard() {
    // Levels measured on a song with both.
    assert_eq!(split(-19.81, -23.83, -22.21, -25.30).result(), GuitarSplitResult::Split(GuitarSplit::PARTS.to_vec()));
    assert_eq!(
        split(-19.81, -23.83, -22.21, -55.0).result(),
        GuitarSplitResult::Split(vec![StemKind::AcousticGuitar, StemKind::ElectricGuitar])
    );
}

#[test]
fn a_nearly_silent_guitar_is_no_split() {
    assert_eq!(split(-20.0, -21.0, -66.0, -30.0).result(), GuitarSplitResult::Single(Some(StemKind::AcousticGuitar)));
    assert_eq!(split(-20.0, -51.0, -21.0, -30.0).result(), GuitarSplitResult::Single(Some(StemKind::ElectricGuitar)));
    assert_eq!(split(-20.0, -80.0, -80.0, -20.0).result(), GuitarSplitResult::Single(None));
    // A soft song: under the guitar, but not by much.
    assert!(!split(-35.0, -58.0, -36.0, -80.0).is_quiet(StemKind::AcousticGuitar));
    assert!(!GuitarSplit::default().is_quiet(StemKind::AcousticGuitar), "no level: heard");
}

#[test]
fn a_saved_split_needs_its_three_files() {
    let root = tempfile::tempdir().unwrap();
    let folder = SongFolder::new(root.path(), Uuid::new_v4());
    std::fs::create_dir_all(folder.stems()).unwrap();
    std::fs::write(folder.guitar_split(), serde_json::to_vec(&split(-20.0, -21.0, -22.0, -23.0)).unwrap()).unwrap();
    assert_eq!(GuitarSplit::saved(&folder), None);
    for part in GuitarSplit::PARTS {
        std::fs::write(folder.stem(part), "").unwrap();
    }
    assert_eq!(GuitarSplit::saved(&folder), Some(split(-20.0, -21.0, -22.0, -23.0)));
}

#[test]
fn tracks_with_the_same_name_get_different_files() {
    let names = ["Solo", "solo", "Solo", "Bass/Low"].map(str::to_owned);
    let unique = ExportNaming::unique(&names);
    let lower: std::collections::BTreeSet<String> = unique.iter().map(|name| name.to_lowercase()).collect();
    assert_eq!(lower.len(), 4, "{unique:?}");
    assert_eq!(unique[0], "Solo");
    assert!(!unique[3].contains('/'));
}
