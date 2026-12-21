//! Port of `ChordGridTests.swift`.

use separatron_core::{
    Beat, ChordGridBlock, ChordGridGeometry, ChordGridMetrics, ChordGridRules, ChordSpan, GridRect, LyricLine,
    LyricWord, SectionKind, SectionRules, SongSection,
};

/// Beats every half second; the first beat of a bar at `first_downbeat`, then every `meter` beats.
fn beats(count: usize, first_downbeat: usize, meter: usize) -> Vec<Beat> {
    (0..count)
        .map(|index| Beat {
            time: index as f64 * 0.5,
            is_downbeat: index >= first_downbeat && (index - first_downbeat).is_multiple_of(meter),
        })
        .collect()
}

fn line(start: f64, end: f64, text: &str) -> LyricLine {
    let words: Vec<&str> = text.split(' ').collect();
    let step = (end - start) / words.len().max(1) as f64;
    LyricLine::new(
        start,
        end,
        words
            .iter()
            .enumerate()
            .map(|(index, word)| LyricWord::new(*word, start + index as f64 * step, start + (index + 1) as f64 * step))
            .collect(),
    )
}

fn blank() -> LyricLine {
    LyricLine::new(0.0, 0.0, Vec::new())
}

fn labels(cells: &[separatron_core::ChordGridCell]) -> Vec<Option<&str>> {
    cells.iter().map(|cell| cell.label.as_deref()).collect()
}

#[test]
fn chord_grid_meter() {
    assert_eq!(ChordGridRules::meter(&beats(16, 0, 4)), 4);
    assert_eq!(ChordGridRules::meter(&beats(15, 0, 3)), 3);
    assert_eq!(ChordGridRules::meter(&beats(16, 99, 4)), 4);
}

#[test]
fn chord_grid_bars_and_chords() {
    // A pickup of two beats, then bars of four.
    let grid = beats(10, 2, 4);
    let chords = [
        ChordSpan::new(0.0, 1.0, "N"),
        ChordSpan::new(1.0, 3.0, "C:maj"),
        // Nearest to the C's beat, but shorter: the C stays.
        ChordSpan::new(1.2, 1.4, "G:maj"),
        ChordSpan::new(3.0, 4.0, "A:min"),
        // The same chord again: not written again.
        ChordSpan::new(4.0, 5.0, "A:min"),
    ];
    let bars = ChordGridRules::bars(&grid, &chords, 4);
    assert_eq!(bars.len(), 3);
    assert_eq!(bars[0].lead, 2);
    assert_eq!(labels(&bars[0].cells), [Some("N.C."), None]);
    assert_eq!(bars[1].lead, 0);
    assert_eq!(labels(&bars[1].cells), [Some("C"), None, None, None]);
    assert_eq!(labels(&bars[2].cells), [Some("Am"), None, None, None]);
    assert_eq!(bars[1].cells[3].chord.as_deref(), Some("C"));
    assert_eq!(bars[2].cells.iter().map(|cell| cell.beat).collect::<Vec<_>>(), [6, 7, 8, 9]);
    assert_eq!(bars[1].start(), 1.0);
}

#[test]
fn chord_grid_bars_always_have_the_meter() {
    // First beats found every 4 beats from beat 1, but one heard 2 beats early (at 7) and one missed (at 13):
    // the bars still have 4 beats each, from beat 1.
    let mut grid = beats(20, 1, 4);
    grid[7].is_downbeat = true;
    grid[13].is_downbeat = false;
    assert_eq!(ChordGridRules::phase(&grid, 4), 1);
    let bars = ChordGridRules::bars(&grid, &[], 4);
    assert_eq!(
        bars.iter().map(|bar| (bar.lead, bar.cells.len())).collect::<Vec<_>>(),
        [(3, 1), (0, 4), (0, 4), (0, 4), (0, 4), (0, 3)]
    );
    assert_eq!(bars[2].cells[0].beat, 5);
    // A tie goes to the first one found; none starts at 0.
    let mut tie = beats(8, 99, 4);
    tie[2].is_downbeat = true;
    tie[5].is_downbeat = true;
    assert_eq!(ChordGridRules::phase(&tie, 4), 2);
    assert_eq!(ChordGridRules::phase(&beats(8, 99, 4), 4), 0);
}

#[test]
fn chord_grid_finds_beats_and_bars() {
    let grid = beats(10, 2, 4);
    let bars = ChordGridRules::bars(&grid, &[], 4);
    assert_eq!(ChordGridRules::nearest_beat(1.26, &grid), 3);
    assert_eq!(ChordGridRules::nearest_beat(-1.0, &grid), 0);
    assert_eq!(ChordGridRules::nearest_beat(99.0, &grid), 9);
    assert_eq!(ChordGridRules::beat_at(3.2, &grid), Some(6));
    assert_eq!(ChordGridRules::beat_at(3.0, &grid), Some(6));
    assert_eq!(ChordGridRules::beat_at(-0.1, &grid), None);
    assert_eq!(ChordGridRules::place_of_beat(7, &bars), Some((2, 1)));
    assert_eq!(ChordGridRules::place_of_beat(1, &bars), Some((0, 1)));
    assert_eq!(ChordGridRules::place_of_beat(10, &bars), None);
    assert_eq!(ChordGridRules::bar_at(2.9, &bars), Some(1));
    assert_eq!(ChordGridRules::nearest_bar(2.8, &bars), Some(2));
    let region = ChordGridRules::loop_region(7, 2, &grid, 6.0).unwrap();
    assert_eq!((region.start(), region.end()), (1.0, 4.0));
    assert_eq!(ChordGridRules::loop_region(9, 9, &grid, 6.0).unwrap().end(), 6.0);
}

#[test]
fn chord_grid_blocks() {
    let bars = ChordGridRules::bars(&beats(40, 0, 4), &[], 4);
    assert_eq!(bars.len(), 10);
    let sections = [SongSection::new(0.0, SectionKind::Verse), SongSection::new(12.1, SectionKind::Chorus)];
    assert_eq!(
        ChordGridRules::blocks(&bars, &sections, 4),
        [
            ChordGridBlock { section: Some(0), rows: vec![vec![0, 1, 2, 3], vec![4, 5]] },
            ChordGridBlock { section: Some(1), rows: vec![vec![6, 7, 8, 9]] },
        ]
    );
    assert_eq!(
        ChordGridRules::blocks(&bars, &[SongSection::new(16.0, SectionKind::Outro)], 4),
        [
            ChordGridBlock { section: None, rows: vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]] },
            ChordGridBlock { section: Some(0), rows: vec![vec![8, 9]] },
        ]
    );
}

#[test]
fn chord_grid_geometry() {
    let metrics = ChordGridMetrics {
        label_width: 24.0,
        label_gap: 4.0,
        cell_gap: 4.0,
        bar_gap: 12.0,
        row_height: 48.0,
        row_gap: 4.0,
        block_gap: 16.0,
        min_cell: 36.0,
    };
    // 28 for the labels, 3 bar gaps of 12, 12 cell gaps of 4: 112 points, then 16 cells of 50.
    assert_eq!(ChordGridGeometry::cell_width(912.0, 4, 4, &metrics), 50.0);
    assert_eq!(ChordGridRules::bars_per_row(912.0, 4, &metrics), 4);
    assert_eq!(ChordGridRules::bars_per_row(500.0, 4, &metrics), 2);
    assert_eq!(ChordGridRules::bars_per_row(200.0, 4, &metrics), 1);

    let bars = ChordGridRules::bars(&beats(26, 2, 4), &[], 4);
    let blocks = ChordGridRules::blocks(
        &bars,
        &[SongSection::new(1.0, SectionKind::Verse), SongSection::new(9.0, SectionKind::Chorus)],
        4,
    );
    let geometry = ChordGridGeometry::new(&bars, &blocks, 4, 4, 912.0, &metrics);
    // The pickup's two beats in the last two places of the first bar, in a block before the verse.
    assert_eq!(blocks[0].section, None);
    assert_eq!(geometry.leads.len(), 2);
    let cell = |x: f64, y: f64| GridRect { x, y, width: 50.0, height: 48.0 };
    assert_eq!(geometry.cells[&0], cell(28.0 + 2.0 * 54.0, 0.0));
    // The verse: from a new block, 16 below; its second bar after a bar gap.
    assert_eq!(geometry.cells[&2], cell(28.0, 64.0));
    assert_eq!(geometry.cells[&6], cell(28.0 + 4.0 * 54.0 - 4.0 + 12.0, 64.0));
    assert_eq!(geometry.labels.iter().map(|label| label.section).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(geometry.labels[0].rect, GridRect { x: 0.0, y: 64.0, width: 24.0, height: 48.0 });
    assert_eq!(geometry.beat_at(30.0, 70.0), Some(2));
    assert_eq!(geometry.beat_at(80.0, 70.0), None);
    assert_eq!(geometry.nearest_beat(81.0, 70.0), Some(3));
    assert_eq!(geometry.bar_at(30.0, 70.0, &bars), Some(1));
    assert_eq!(geometry.height, geometry.rows.last().unwrap().rect.max_y());
}

#[test]
fn section_titles() {
    let sections = [
        SongSection::new(0.0, SectionKind::Intro),
        SongSection::new(8.0, SectionKind::Verse),
        SongSection::new(16.0, SectionKind::Chorus),
        SongSection::new(24.0, SectionKind::Verse),
        SongSection::named(32.0, SectionKind::Chorus, " Big One "),
    ];
    assert_eq!(SectionRules::titles(&sections), ["Intro", "Verse 1", "Chorus", "Verse 2", "Big One"]);
}

#[test]
fn sections_changed() {
    let bars = ChordGridRules::bars(&beats(40, 0, 4), &[], 4);
    let mut sections = vec![SongSection::new(0.0, SectionKind::Verse)];
    sections = SectionRules::starting(SectionKind::Chorus, 4, &sections, &bars);
    assert_eq!(sections, [SongSection::new(0.0, SectionKind::Verse), SongSection::new(8.0, SectionKind::Chorus)]);
    sections = SectionRules::starting(SectionKind::Intro, 0, &sections, &bars);
    assert_eq!(
        sections.iter().map(|section| section.kind).collect::<Vec<_>>(),
        [SectionKind::Intro, SectionKind::Chorus]
    );
    assert_eq!(SectionRules::section_containing_bar(6, &sections, &bars), Some(1));
    assert!(SectionRules::starts_at_bar(4, &sections, &bars));
    assert!(!SectionRules::starts_at_bar(5, &sections, &bars));
    sections = SectionRules::renaming(1, "Hook", &sections);
    assert_eq!(SectionRules::titles(&sections), ["Intro", "Hook"]);
    sections = SectionRules::changing(1, SectionKind::Bridge, &sections);
    assert_eq!(sections[1], SongSection::new(8.0, SectionKind::Bridge));
    sections = SectionRules::removing(0, &sections);
    assert_eq!(sections, [SongSection::new(8.0, SectionKind::Bridge)]);
    assert_eq!(SectionRules::section_containing_bar(2, &sections, &bars), None);

    let folder = std::env::temp_dir().join(format!("sections-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("sections.json");
    SectionRules::save(
        &[SongSection::new(8.0, SectionKind::Chorus), SongSection::named(0.0, SectionKind::Intro, "Count-in")],
        &path,
    )
    .unwrap();
    assert_eq!(
        SectionRules::load(&path).unwrap(),
        [SongSection::named(0.0, SectionKind::Intro, "Count-in"), SongSection::new(8.0, SectionKind::Chorus)]
    );
    // The Mac app's file.
    std::fs::write(&path, r#"{"sections":[{"kind":"preChorus","start":4}]}"#).unwrap();
    assert_eq!(SectionRules::load(&path).unwrap(), [SongSection::new(4.0, SectionKind::PreChorus)]);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn sections_guessed_from_the_lyrics() {
    // Bars of 2 s, 40 of them.
    let bars = ChordGridRules::bars(&beats(160, 0, 4), &[], 4);
    let chorus = ["na na hey hey", "goodbye my friend tonight"];
    let lines = [
        line(8.0, 11.0, "the sun is rising"),
        line(11.0, 15.0, "over this little town"),
        blank(),
        line(16.0, 19.0, chorus[0]),
        line(19.0, 23.0, chorus[1]),
        blank(),
        line(24.0, 27.0, "a river runs beside"),
        line(27.0, 31.0, "the road we used to walk"),
        blank(),
        line(32.0, 35.0, chorus[0]),
        line(35.0, 39.0, chorus[1]),
        blank(),
        line(40.0, 43.0, "and when the night"),
        line(43.0, 47.0, "is falling down on me"),
        blank(),
        line(48.0, 51.0, chorus[0]),
        line(51.0, 55.0, chorus[1]),
    ];
    use SectionKind::*;
    let guessed = SectionRules::guess(&lines, &bars);
    assert_eq!(
        guessed.iter().map(|section| section.kind).collect::<Vec<_>>(),
        [Intro, Verse, Chorus, Verse, Chorus, Bridge, Chorus, Outro]
    );
    assert_eq!(
        guessed.iter().map(|section| section.start).collect::<Vec<_>>(),
        [0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 48.0, 56.0]
    );
    assert_eq!(
        SectionRules::titles(&guessed),
        ["Intro", "Verse 1", "Chorus 1", "Verse 2", "Chorus 2", "Bridge", "Chorus 3", "Outro"]
    );

    // Without blank lines, a pause of more than a bar and a half starts a stanza; a long gap is an instrumental part.
    let paused = [
        line(0.2, 4.0, chorus[0]),
        line(4.0, 7.5, chorus[1]),
        line(20.0, 22.5, "some other words here"),
        line(26.0, 30.0, chorus[0]),
        line(30.0, 34.0, chorus[1]),
    ];
    let second = SectionRules::guess(&paused, &bars);
    assert_eq!(
        second.iter().map(|section| section.kind).collect::<Vec<_>>(),
        [Chorus, Instrumental, Verse, Chorus, Outro]
    );
    assert_eq!(second.iter().map(|section| section.start).collect::<Vec<_>>(), [0.0, 8.0, 20.0, 26.0, 36.0]);

    assert!(SectionRules::guess(&[], &bars).is_empty());
}

#[test]
fn sections_split_merged_and_moved() {
    // Bars of 2 s, 10 of them.
    let bars = ChordGridRules::bars(&beats(40, 0, 4), &[], 4);
    let mut sections =
        vec![SongSection::new(2.0, SectionKind::Verse), SongSection::named(10.0, SectionKind::Chorus, "Hook")];
    // Split: the kind of the section it was in; before the first, Section; on a start, nothing.
    sections = SectionRules::splitting(3, &sections, &bars);
    assert_eq!(sections[1], SongSection::new(6.0, SectionKind::Verse));
    assert_eq!(SectionRules::splitting(0, &sections, &bars)[0], SongSection::new(0.0, SectionKind::Other));
    assert_eq!(SectionRules::splitting(5, &sections, &bars), sections);
    assert_eq!(SectionRules::splitting(10, &sections, &bars), sections);
    // Merge: the one before keeps its kind and name.
    assert_eq!(SectionRules::merging_with_previous(2, &sections)[1], SongSection::new(6.0, SectionKind::Verse));
    assert_eq!(SectionRules::merging_with_previous(0, &sections), sections);
    assert_eq!(
        SectionRules::merging_with_next(1, &sections),
        [SongSection::new(2.0, SectionKind::Verse), SongSection::new(6.0, SectionKind::Verse)]
    );
    assert_eq!(SectionRules::merging_with_next(2, &sections), sections);
    // Move: between its neighbors' starts.
    assert_eq!(SectionRules::movable_bars(1, &sections, &bars), Some((2, 4)));
    assert_eq!(SectionRules::movable_bars(0, &sections, &bars), Some((0, 2)));
    assert_eq!(SectionRules::movable_bars(2, &sections, &bars), Some((4, 9)));
    assert_eq!(SectionRules::moving(1, 4, &sections, &bars)[1].start, 8.0);
    assert_eq!(SectionRules::moving(1, 9, &sections, &bars)[1].start, 8.0);
    assert_eq!(SectionRules::moving(1, 0, &sections, &bars)[1].start, 4.0);
    assert_eq!(SectionRules::moving(2, 7, &sections, &bars)[2], SongSection::named(14.0, SectionKind::Chorus, "Hook"));
    assert_eq!(SectionRules::moving(5, 7, &sections, &bars), sections);
}

#[test]
fn sections_guessed_merge_verses_and_hear_chords() {
    use SectionKind::*;
    // Bars of 2 s, 40 of them; stanzas of 4 bars with nothing sung again: one verse up to 16 bars.
    let bars = ChordGridRules::bars(&beats(160, 0, 4), &[], 4);
    let lines: Vec<LyricLine> = (0..6)
        .flat_map(|index| {
            let start = index as f64 * 8.0;
            let words = [
                "sun rises high",
                "rain falls down",
                "wind blows cold",
                "night comes soon",
                "birds fly far",
                "snow lies deep",
            ];
            [line(start, start + 7.0, words[index]), blank()]
        })
        .collect();
    let guessed = SectionRules::guess(&lines, &bars);
    assert_eq!(
        guessed.iter().map(|section| (section.start, section.kind)).collect::<Vec<_>>(),
        [(0.0, Verse), (32.0, Verse), (48.0, Outro)]
    );

    // The same chords again where no words are: a chorus.
    let grid = beats(192, 0, 4);
    let span = |start: f64, chord: &str| ChordSpan { start, end: start + 2.0, chord: chord.into() };
    let mut chords = Vec::new();
    for part in 0..6 {
        let start = part as f64 * 16.0;
        let names = if part % 2 == 1 { ["G", "D", "Em", "C"] } else { ["A", "B", "C", "D"] };
        let names: Vec<String> = if part % 2 == 0 {
            names.iter().map(|name| format!("{name}{part}")).collect()
        } else {
            names.map(String::from).to_vec()
        };
        for (index, name) in names.iter().enumerate() {
            chords.push(span(start + index as f64 * 4.0, name));
        }
    }
    let bars = ChordGridRules::bars(&grid, &chords, 4);
    let lines: Vec<LyricLine> = (0..6)
        .flat_map(|index| {
            let start = index as f64 * 16.0;
            let words = [
                "one two three",
                "four five six",
                "seven eight nine",
                "ten eleven twelve",
                "red green blue",
                "cat dog bird",
            ];
            [line(start, start + 15.0, words[index]), blank()]
        })
        .collect();
    let guessed = SectionRules::guess(&lines, &bars);
    assert_eq!(
        guessed.iter().map(|section| section.kind).collect::<Vec<_>>(),
        [Verse, Chorus, Verse, Chorus, Verse, Chorus]
    );
}
