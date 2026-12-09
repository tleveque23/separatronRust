use separatron_core::*;

fn line(text: &str, chords: &[(&str, usize)], trailing: &[&str]) -> SheetBlock {
    SheetBlock::Line {
        text: text.into(),
        chords: chords.iter().map(|(name, letter)| SheetChord::new(*name, *letter)).collect(),
        trailing: trailing.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn chords(text: &str) -> DocxRow {
    DocxRow::Chords(text.into())
}

fn words(text: &str) -> DocxRow {
    DocxRow::Words(text.into())
}

#[test]
fn each_chord_stands_over_its_letter() {
    let block = line("Je rentre à la maison", &[("G", 3), ("Em", 18)], &["A"]);
    assert_eq!(LyricsDocx::rows(&block, 40), vec![chords("   G              Em   A"), words("Je rentre à la maison")]);
    // Sharps and flats as # and b.
    let block = line("Pis un bon café", &[("C♯m", 0), ("B♭", 4)], &[]);
    assert_eq!(LyricsDocx::rows(&block, 40), vec![chords("C#m Bb"), words("Pis un bon café")]);
}

#[test]
fn chords_too_close_move_one_space_after_the_one_before() {
    let block = line("ab cd", &[("Am7", 0), ("G", 1)], &[]);
    assert_eq!(LyricsDocx::rows(&block, 40), vec![chords("Am7 G"), words("ab cd")]);
}

#[test]
fn a_line_too_wide_is_cut_at_a_word_with_its_chords() {
    // "one two three four": "three" starts at letter 8.
    let block = line("one two three four", &[("C", 0), ("D", 9), ("E", 14)], &[]);
    assert_eq!(
        LyricsDocx::rows(&block, 10),
        vec![chords("C"), words("one two"), chords(" D    E"), words("three four")]
    );
}

#[test]
fn a_row_of_chords_wider_than_the_column_cuts_the_line_earlier() {
    // The words fit in 12 letters, but the chords over them don't.
    let block = line("aa bb cc", &[("Cmaj7", 0), ("Dmaj7", 3), ("Emaj7", 6)], &[]);
    assert_eq!(LyricsDocx::rows(&block, 12), vec![chords("Cmaj7 Dmaj7"), words("aa bb"), chords("Emaj7"), words("cc")]);
}

#[test]
fn trailing_chords_go_after_the_words_or_all_under_them() {
    let block = line("la la", &[], &["G", "D"]);
    assert_eq!(LyricsDocx::rows(&block, 20), vec![chords("       G D"), words("la la")]);
    assert_eq!(LyricsDocx::rows(&block, 9), vec![words("la la"), chords("G D")]);
}

#[test]
fn chords_alone_wrap_and_blanks_stay() {
    let block = SheetBlock::Chords(vec!["Am".into(), "F".into(), "C".into(), "G".into()]);
    assert_eq!(LyricsDocx::rows(&block, 7), vec![chords("Am F C"), chords("G")]);
    assert_eq!(LyricsDocx::rows(&SheetBlock::Blank, 8), vec![DocxRow::Blank]);
}

#[test]
fn the_columns_hold_as_many_letters_as_fit() {
    let options = LyricsDocxOptions { columns: 1, font_size: 12.0, ..Default::default() };
    // 504 points of text in letters of 7.2 points.
    assert_eq!(options.letters_per_column(), 69);
    let options = LyricsDocxOptions { columns: 2, ..options };
    assert_eq!(options.letters_per_column(), 33);
}

#[test]
fn the_document_is_a_zip_with_the_word_parts() {
    let blocks = vec![line("Hello <world> & you", &[("C", 0)], &[]), SheetBlock::Blank, line("bye", &[], &[])];
    let data = LyricsDocx::document("Song", "Band", 2, "Capo 2", &blocks, &LyricsDocxOptions::default());
    assert_eq!(&data[..4], b"PK\x03\x04");
    let text = String::from_utf8_lossy(&data);
    for part in ["[Content_Types].xml", "word/document.xml", "word/styles.xml", "word/footer1.xml"] {
        assert!(text.contains(part), "{part}");
    }
    assert!(text.contains("Hello &lt;world&gt; &amp; you"));
    assert!(text.contains("<w:cols w:num=\"2\""));
    assert!(text.contains("Capo 2"));
    assert!(text.contains("Courier New"));
}

/// `SEPARATRON_DOCX_OUT=/tmp/lyrics cargo test -p separatron-core --test lyrics_docx_tests` writes
/// `/tmp/lyrics-1.docx` and `-2.docx` (one and two columns) to open in a word processor.
#[test]
fn writes_a_document_to_look_at() {
    let Ok(out) = std::env::var("SEPARATRON_DOCX_OUT") else { return };
    let mut blocks = vec![SheetBlock::Chords(vec!["Am".into(), "F".into(), "C".into(), "G".into()]), SheetBlock::Blank];
    for verse in 0..6 {
        blocks.push(line(
            "Je rentre à la maison après une longue journée de travail",
            &[("G", 3), ("Em", 18), ("C", 40), ("D7", 55)],
            &[],
        ));
        blocks.push(line("Pis un bon café", &[("C♯m", 0), ("B♭", 4)], &["A", "E"]));
        blocks.push(line(
            "Où sont passés les étés d'antan, mon amour",
            &[("Fmaj7", 0), ("G", 9), ("Am", 25), ("Dsus4", 38)],
            &[],
        ));
        blocks.push(line(&format!("Refrain numéro {verse}"), &[("F", 0), ("G", 8)], &["C"]));
        blocks.push(SheetBlock::Blank);
    }
    for columns in [1, 2] {
        let options = LyricsDocxOptions { columns, ..Default::default() };
        let data = LyricsDocx::document("Le café", "Les Exemples", 3, "Capo 3", &blocks, &options);
        std::fs::write(format!("{out}-{columns}.docx"), data).unwrap();
    }
}
