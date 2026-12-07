mod common;
use common::line;
use separatron_core::*;

#[test]
fn the_sheet_has_the_lines_chords_and_paragraphs_of_the_view() {
    let lines =
        vec![line(10.0, "Je rentre à la maison"), LyricLine::new(14.9, 14.9, vec![]), line(20.0, "Pis un bon café")];
    let chords = vec![
        ChordSpan::new(2.0, 11.0, "F:maj"),
        ChordSpan::new(11.0, 14.45, "G:maj"),
        // Over the "s" of "maison" (14 to 14.9 s, 6 letters).
        ChordSpan::new(14.45, 16.0, "E:min"),
        ChordSpan::new(16.0, 19.8, "A:maj"),
        ChordSpan::new(19.8, 24.0, "C:maj"),
    ];
    let blocks = LyricsSheet::blocks(&lines, &chords);
    assert_eq!(
        blocks,
        vec![
            SheetBlock::Chords(vec!["F".into()]),
            SheetBlock::Line {
                text: "Je rentre à la maison".into(),
                chords: vec![SheetChord::new("G", 3), SheetChord::new("Em", 18)],
                trailing: vec!["A".into()],
            },
            SheetBlock::Blank,
            SheetBlock::Line {
                text: "Pis un bon café".into(),
                chords: vec![SheetChord::new("C", 0)],
                trailing: vec![]
            },
        ]
    );
}

#[test]
fn a_paragraph_stays_in_one_column() {
    // Two paragraphs of two lines: the second doesn't fit under the first.
    let heights = [10.0; 5];
    let blank = [false, false, true, false, false];
    let pages = LyricsSheet::paginate(&heights, &blank, 35.0, 35.0, 2);
    assert_eq!(pages, vec![vec![vec![0, 1], vec![3, 4]]]);
    // In one column: two pages, and no page starts with the blank.
    assert_eq!(LyricsSheet::paginate(&heights, &blank, 35.0, 35.0, 1), vec![vec![vec![0, 1]], vec![vec![3, 4]]]);
    // Room for both: the blank between them.
    assert_eq!(LyricsSheet::paginate(&heights, &blank, 50.0, 50.0, 1), vec![vec![vec![0, 1, 2, 3, 4]]]);
}

#[test]
fn a_paragraph_longer_than_a_column_is_cut_between_lines() {
    let pages = LyricsSheet::paginate(&[10.0; 6], &[false; 6], 25.0, 25.0, 2);
    assert_eq!(pages, vec![vec![vec![0, 1], vec![2, 3]], vec![vec![4, 5]]]);
}

#[test]
fn the_first_page_leaves_room_for_the_title() {
    let pages = LyricsSheet::paginate(&[10.0, 10.0, 10.0], &[false, false, false], 15.0, 30.0, 1);
    assert_eq!(pages, vec![vec![vec![0]], vec![vec![1, 2]]]);
    assert_eq!(LyricsSheet::paginate(&[], &[], 15.0, 30.0, 2), vec![vec![Vec::<usize>::new()]]);
}
