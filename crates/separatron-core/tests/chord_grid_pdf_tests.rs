//! Port of `ChordGridPDFTests.swift`.

use separatron_core::{ChordGridBlock, ChordGridPdf, ChordGridRules};

fn block(section: Option<usize>, bars: std::ops::Range<usize>) -> ChordGridBlock {
    ChordGridBlock { section, rows: bars.map(|bar| vec![bar]).collect() }
}

/// A piece's section, its rows' first bars, and whether it goes on from an earlier column.
type Shape = (Option<usize>, Vec<usize>, bool);

fn rows(piece: &separatron_core::ChordGridPdfPiece) -> Vec<usize> {
    piece.block.rows.iter().map(|row| row[0]).collect()
}

#[test]
fn chord_grid_pdf_sizes() {
    let metrics = ChordGridPdf::metrics(10.0);
    assert_eq!(
        (
            metrics.label_width,
            metrics.label_gap,
            metrics.cell_gap,
            metrics.bar_gap,
            metrics.row_height,
            metrics.row_gap,
            metrics.block_gap,
            metrics.min_cell
        ),
        (18.0, 4.0, 2.0, 6.0, 22.0, 2.0, 10.0, 18.0)
    );
    assert_eq!(ChordGridPdf::height(3, &metrics), 70.0);
    assert_eq!(ChordGridPdf::height(0, &metrics), 0.0);
    let twelve = ChordGridPdf::metrics(12.0);
    assert_eq!(ChordGridRules::bars_per_row(504.0, 4, &twelve), 4);
    assert_eq!(ChordGridRules::bars_per_row(240.0, 4, &twelve), 2);
    assert_eq!(ChordGridRules::bars_per_row(240.0, 4, &ChordGridPdf::metrics(24.0)), 1);
}

#[test]
fn chord_grid_pdf_pages() {
    let metrics = ChordGridPdf::metrics(10.0);
    let blocks = [block(None, 0..2), block(Some(0), 2..5), block(Some(1), 5..11)];
    let pages = ChordGridPdf::pages(&blocks, &metrics, 60.0, 100.0, 2);
    assert_eq!(pages.len(), 2);
    let shape: Vec<Vec<Vec<Shape>>> = pages
        .iter()
        .map(|page| {
            page.iter()
                .map(|column| column.iter().map(|piece| (piece.block.section, rows(piece), piece.continued)).collect())
                .collect()
        })
        .collect();
    assert_eq!(
        shape,
        [
            vec![vec![(None, vec![0, 1], false)], vec![(Some(0), vec![2, 3], false)]],
            vec![
                vec![(Some(0), vec![4], true), (Some(1), vec![5, 6], false)],
                vec![(Some(1), vec![7, 8, 9, 10], true)]
            ],
        ]
    );

    let two = ChordGridPdf::pages(&[block(Some(0), 0..3), block(Some(1), 3..6)], &metrics, 100.0, 100.0, 2);
    assert_eq!(two.len(), 1);
    assert_eq!(
        two[0]
            .iter()
            .map(|column| column.iter().map(|piece| piece.block.rows.len()).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [vec![3], vec![3]]
    );

    let one = ChordGridPdf::pages(&[block(Some(0), 0..1), block(Some(1), 1..3)], &metrics, 100.0, 100.0, 1);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].len(), 1);
    assert_eq!(one[0][0].len(), 2);

    assert_eq!(ChordGridPdf::pages(&[], &metrics, 100.0, 100.0, 2), vec![vec![vec![]]]);
}
