use crate::chords::ChordSpan;
use crate::lyrics::{LyricLine, LyricRow, LyricsLayout};
use crate::text;

/// A chord over a line of a printed sheet: its name, over a letter of the
/// line's text (counted in characters, the words joined by one space).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetChord {
    pub name: String,
    pub letter: usize,
}

impl SheetChord {
    pub fn new(name: impl Into<String>, letter: usize) -> Self {
        Self { name: name.into(), letter }
    }
}

/// A piece of a printed sheet, in the order of the lyrics view.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetBlock {
    /// A sung line, its chords over its letters, and the chords after it.
    Line { text: String, chords: Vec<SheetChord>, trailing: Vec<String> },
    /// Chords on their own: before the first line.
    Chords(Vec<String>),
    /// A new paragraph.
    Blank,
}

/// The lyrics and chords on paper: the same lines, chords, and paragraphs as
/// the lyrics view, cut into pages and columns.
pub struct LyricsSheet;

impl LyricsSheet {
    pub fn blocks(lines: &[LyricLine], chords: &[ChordSpan]) -> Vec<SheetBlock> {
        LyricsLayout::rows(lines, chords)
            .into_iter()
            .map(|row| match row {
                LyricRow::Blank => SheetBlock::Blank,
                LyricRow::Chords(spans) => SheetBlock::Chords(spans.iter().filter_map(ChordSpan::name).collect()),
                LyricRow::Line { cells, trailing, .. } => {
                    let mut offset = 0;
                    let mut placed = Vec::new();
                    for cell in &cells {
                        let count = text::char_count(&cell.text);
                        if let Some(chord) = &cell.chord {
                            placed.push(SheetChord::new(
                                chord.clone(),
                                offset + cell.letter.min(count.saturating_sub(1)),
                            ));
                        }
                        offset += count + 1;
                    }
                    SheetBlock::Line {
                        text: cells.iter().map(|cell| cell.text.as_str()).collect::<Vec<_>>().join(" "),
                        chords: placed,
                        trailing: trailing.iter().filter_map(ChordSpan::name).collect(),
                    }
                }
            })
            .collect()
    }

    /// Puts blocks of these heights in columns, then pages of `columns`
    /// columns: top to bottom, then left to right. A paragraph stays in one
    /// column when it fits in one; a longer one is cut between lines. No
    /// column starts with a blank. The first page's columns are shorter (the
    /// title is over them). Returns, for each page, its columns' blocks.
    pub fn paginate(
        heights: &[f64],
        is_blank: &[bool],
        first_column_height: f64,
        column_height: f64,
        columns: usize,
    ) -> Vec<Vec<Vec<usize>>> {
        let columns = columns.max(1);
        let blank = |index: usize| is_blank.get(index).copied().unwrap_or(false);
        // Paragraphs: the blocks between blanks, with the blanks before them.
        let mut paragraphs: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
        let mut blanks: Vec<usize> = Vec::new();
        let mut current: Vec<usize> = Vec::new();
        for index in 0..heights.len() {
            if blank(index) {
                if !current.is_empty() {
                    paragraphs.push((std::mem::take(&mut blanks), std::mem::take(&mut current)));
                }
                blanks.push(index);
            } else {
                current.push(index);
            }
        }
        if !current.is_empty() {
            paragraphs.push((blanks, current));
        }

        let room = |column: usize| if column < columns { first_column_height } else { column_height };
        let height = |indices: &[usize]| indices.iter().map(|&index| heights[index]).sum::<f64>();
        let mut filled: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used = 0.0;
        for (paragraph_blanks, lines) in paragraphs {
            let last = filled.len() - 1;
            let gap: Vec<usize> = if filled[last].is_empty() { Vec::new() } else { paragraph_blanks };
            let size = height(&lines);
            if used + height(&gap) + size <= room(last) {
                used += height(&gap) + size;
                filled[last].extend(gap);
                filled[last].extend(lines);
                continue;
            }
            if size <= room(filled.len()) && !filled[last].is_empty() {
                filled.push(lines);
                used = size;
                continue;
            }
            // Longer than a column: cut between lines.
            if used + height(&gap) <= room(last) {
                used += height(&gap);
                filled[last].extend(gap);
            }
            for line in lines {
                let last = filled.len() - 1;
                if used + heights[line] > room(last) && !filled[last].is_empty() {
                    filled.push(Vec::new());
                    used = 0.0;
                }
                filled.last_mut().expect("a column").push(line);
                used += heights[line];
            }
        }
        // The blanks at the end of a column are not drawn.
        for column in &mut filled {
            while column.last().is_some_and(|&last| blank(last)) {
                column.pop();
            }
        }
        filled.chunks(columns).map(<[Vec<usize>]>::to_vec).collect()
    }
}
