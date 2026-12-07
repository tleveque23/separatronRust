use separatron_core::*;
use std::collections::BTreeSet;

#[test]
fn safe_names() {
    for (input, expected) in [
        ("AC/DC: Back in Black", "AC DC Back in Black"),
        ("  Hello\n\tWorld  ", "Hello World"),
        ("...", "Untitled"),
        ("", "Untitled"),
    ] {
        assert_eq!(ExportNaming::safe(input), expected);
    }
}

#[test]
fn export_names() {
    assert_eq!(
        ExportNaming::track_file("Hotel California", "Basse", ExportFormat::Wav),
        "Hotel California - Basse.wav"
    );
    assert_eq!(ExportNaming::mix_file("Take 5", ExportFormat::Aac), "Take 5 (mix).m4a");
    assert_eq!(ExportNaming::folder("A/B"), "A B - tracks");
    assert_eq!(ExportNaming::safe(&"x".repeat(300)).chars().count(), 120);
}

#[test]
fn model_downloads() {
    assert_eq!(SeparationPreset::Fast.model_files(), ["htdemucs_6s.yaml"]);
    assert_eq!(SeparationPreset::Maximum.model_files().len(), 4);
    assert_eq!(SeparationPreset::Standard.download_size(&BTreeSet::new()), 695_000_000);
    let present: BTreeSet<String> = SeparationPreset::Standard.model_files().into_iter().map(String::from).collect();
    assert_eq!(SeparationPreset::Standard.download_size(&present), 0);
}
