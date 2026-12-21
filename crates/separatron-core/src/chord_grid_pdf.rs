//! The chord grid on paper: its sizes at a text size, and its blocks laid out in columns and pages. Port of
//! the Mac app's `ChordGridPDF`; the app draws the pieces with `ChordGridGeometry`.

use crate::chord_grid::{ChordGridBlock, ChordGridMetrics};

/// A part of a section in one column. `continued`: the section began in an earlier column, and its label is
/// drawn again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordGridPdfPiece {
    pub block: ChordGridBlock,
    pub continued: bool,
}

pub struct ChordGridPdf;

impl ChordGridPdf {
    pub const FONT_SIZES: (f64, f64) = (8.0, 24.0);

    /// The grid's sizes for chords printed at `size` points.
    pub fn metrics(size: f64) -> ChordGridMetrics {
        ChordGridMetrics {
            label_width: size * 1.8,
            label_gap: size * 0.4,
            cell_gap: size * 0.2,
            bar_gap: size * 0.6,
            row_height: size * 2.2,
            row_gap: size * 0.2,
            block_gap: size,
            min_cell: size * 1.8,
        }
    }

    /// How tall `rows` rows are.
    pub fn height(rows: usize, metrics: &ChordGridMetrics) -> f64 {
        if rows == 0 { 0.0 } else { rows as f64 * metrics.row_height + (rows - 1) as f64 * metrics.row_gap }
    }

    /// The pages, each with its columns of pieces. A section's rows stay together when they fit in a column;
    /// else they go on to the next column, the label drawn again. The first page's columns are `first_column`
    /// high (under the title), the others `column`.
    pub fn pages(
        blocks: &[ChordGridBlock],
        metrics: &ChordGridMetrics,
        first_column: f64,
        column: f64,
        columns: usize,
    ) -> Vec<Vec<Vec<ChordGridPdfPiece>>> {
        let columns = columns.max(1);
        let room = |index: usize| if index < columns { first_column } else { column };
        let mut filled: Vec<Vec<ChordGridPdfPiece>> = vec![Vec::new()];
        let mut used = 0.0;
        for block in blocks {
            let mut rows = block.rows.clone();
            let mut continued = false;
            while !rows.is_empty() {
                let current = filled.len() - 1;
                let empty = filled[current].is_empty();
                let gap = if empty { 0.0 } else { metrics.block_gap };
                let here = room(current);
                let whole = Self::height(rows.len(), metrics);
                let piece = |rows: Vec<Vec<usize>>| ChordGridPdfPiece {
                    block: ChordGridBlock { section: block.section, rows },
                    continued,
                };
                if used + gap + whole <= here {
                    filled[current].push(piece(rows));
                    used += gap + whole;
                    break;
                }
                if !empty && whole <= room(current + 1) {
                    filled.push(Vec::new());
                    used = 0.0;
                    continue;
                }
                let mut fit = (0..=rows.len())
                    .rev()
                    .find(|count| used + gap + Self::height(*count, metrics) <= here)
                    .unwrap_or(0);
                if fit == 0 {
                    if !empty {
                        filled.push(Vec::new());
                        used = 0.0;
                        continue;
                    }
                    fit = 1;
                }
                let rest = rows.split_off(fit);
                filled[current].push(piece(rows));
                rows = rest;
                continued = true;
                filled.push(Vec::new());
                used = 0.0;
            }
        }
        if filled.len() > 1 && filled.last().is_some_and(Vec::is_empty) {
            filled.pop();
        }
        filled.chunks(columns).map(<[_]>::to_vec).collect()
    }
}
