use separatron_core::*;
use std::collections::BTreeSet;

#[test]
fn each_preset_gives_the_expected_tracks() {
    for (preset, expected) in
        [(SeparationPreset::Fast, 6), (SeparationPreset::Standard, 6), (SeparationPreset::Maximum, 12)]
    {
        assert_eq!(preset.final_stems().len(), expected, "{preset:?}");
    }
}

#[test]
fn maximum_splits_vocals_and_drums() {
    let stems = SeparationPreset::Maximum.final_stems();
    assert!(stems.contains(&StemKind::LeadVocals));
    assert!(stems.contains(&StemKind::Kick));
    assert!(!stems.contains(&StemKind::Vocals));
    assert!(!stems.contains(&StemKind::Drums));
    assert!(!stems.contains(&StemKind::Instrumental));
}

#[test]
fn every_step_reads_the_mix_or_an_earlier_output() {
    for preset in SeparationPreset::ALL {
        let mut made: BTreeSet<StemKind> = BTreeSet::new();
        for step in preset.steps() {
            if let Some(input) = step.input {
                assert!(made.contains(&input), "{preset:?} reads {input:?} before it exists");
            }
            made.extend(step.outputs());
        }
    }
}

#[test]
fn final_stems_follow_mixer_order() {
    let stems = SeparationPreset::Maximum.final_stems();
    let mut sorted = stems.clone();
    sorted.sort_by_key(|kind| kind.sort_index());
    assert_eq!(stems, sorted);
}

#[test]
fn presets_and_states_read_back_their_raw_values() {
    for preset in SeparationPreset::ALL {
        assert_eq!(SeparationPreset::from_raw(preset.raw_value()), Some(preset));
    }
    for state in SeparationState::ALL {
        assert_eq!(SeparationState::from_raw(state.raw_value()), Some(state));
        // The same names as the JSON the Swift app writes.
        assert_eq!(serde_json::to_string(&state).unwrap(), format!("\"{}\"", state.raw_value()));
    }
    assert_eq!(SeparationPreset::from_raw("huge"), None);
    assert_eq!(SeparationState::from_raw(""), None);
}
