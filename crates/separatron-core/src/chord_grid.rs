//! The chords of a song in a grid, as on Chordify: a cell per beat, bars in rows of four, each section
//! from a new row under its label. Port of `ChordGrid.swift`.

use crate::chords::ChordSpan;
use crate::sections::SongSection;
use crate::tempo::{Beat, LoopRegion, TempoRules};
use std::collections::HashMap;

/// One beat of the chord grid.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordGridCell {
    /// The beat's index in the beats of the grid (`TempoRules::grid`).
    pub beat: usize,
    pub time: f64,
    /// The chord written in the cell, where one starts: its name, or `ChordGridRules::NO_CHORD`.
    /// `None` where the chord before goes on.
    pub label: Option<String>,
    /// The chord playing on this beat, written or not. `None` before the first chord.
    pub chord: Option<String>,
}

/// One bar of the grid: a cell per beat.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordGridBar {
    /// Empty places before the first cell, in a bar the song starts in the middle of (a pickup).
    pub lead: usize,
    pub cells: Vec<ChordGridCell>,
}

impl ChordGridBar {
    pub fn start(&self) -> f64 {
        self.cells.first().map_or(0.0, |cell| cell.time)
    }
}

/// A part of the grid under one section's label: its rows of bars. The bars before the first section
/// have no section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordGridBlock {
    /// The section's index in the song's sections.
    pub section: Option<usize>,
    /// The bars of each row, by their index.
    pub rows: Vec<Vec<usize>>,
}

/// The chords of a song in a grid. A chord is written where it starts, on the beat nearest to it. The
/// beats are the metronome's (`TempoRules::grid`), so a tempo set moves the grid too.
pub struct ChordGridRules;

impl ChordGridRules {
    /// What a cell shows where no chord plays.
    pub const NO_CHORD: &'static str = "N.C.";
    /// Bars in a row, when there is room.
    pub const BARS_PER_ROW: usize = 4;

    /// The number of beats in a bar: the most common length between two first beats of a bar, 4 without.
    pub fn meter(beats: &[Beat]) -> usize {
        let downbeats: Vec<usize> = (0..beats.len()).filter(|&index| beats[index].is_downbeat).collect();
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for pair in downbeats.windows(2) {
            *counts.entry(pair[1] - pair[0]).or_default() += 1;
        }
        // The shorter length wins a tie.
        let best = counts.into_iter().max_by(|a, b| (a.1, std::cmp::Reverse(a.0)).cmp(&(b.1, std::cmp::Reverse(b.0))));
        match best {
            Some((length, _)) if (2..=12).contains(&length) => length,
            _ => 4,
        }
    }

    /// The bars of the grid, with each chord on the beat nearest to where it starts. `chords` should be
    /// cleaned, and with a capo the shapes played.
    pub fn bars(beats: &[Beat], chords: &[ChordSpan], meter: usize) -> Vec<ChordGridBar> {
        if beats.is_empty() || meter == 0 {
            return Vec::new();
        }
        // The chord written on each beat: the longest of those that start nearest to it.
        let mut written: HashMap<usize, (String, f64)> = HashMap::new();
        for span in chords {
            let Some(label) = Self::label(span) else { continue };
            let beat = Self::nearest_beat(span.start, beats);
            let length = span.end - span.start;
            if written.get(&beat).is_some_and(|found| found.1 >= length) {
                continue;
            }
            written.insert(beat, (label, length));
        }
        // Every bar has `meter` beats, as a meter keeps them: the bars start where most first beats found are, and
        // a first beat found elsewhere (the model heard one late, or missed one) changes nothing.
        let phase = Self::phase(beats, meter);
        let mut bars: Vec<ChordGridBar> = Vec::new();
        let mut cells: Vec<ChordGridCell> = Vec::new();
        let mut playing: Option<String> = None;
        let close = |bars: &mut Vec<ChordGridBar>, cells: &mut Vec<ChordGridCell>| {
            if cells.is_empty() {
                return;
            }
            // Only the first bar can start late: the song starts in the middle of it.
            let lead = if bars.is_empty() { meter.saturating_sub(cells.len()) } else { 0 };
            bars.push(ChordGridBar { lead, cells: std::mem::take(cells) });
        };
        for (index, beat) in beats.iter().enumerate() {
            if index % meter == phase {
                close(&mut bars, &mut cells);
            }
            let mut label = None;
            if let Some((found, _)) = written.get(&index)
                && playing.as_ref() != Some(found)
            {
                label = Some(found.clone());
                playing = Some(found.clone());
            }
            cells.push(ChordGridCell { beat: index, time: beat.time, label, chord: playing.clone() });
        }
        close(&mut bars, &mut cells);
        bars
    }

    /// Where the bars start, as a place in `meter`: the one most first beats found are on; on a tie, the first one
    /// found; 0 without any.
    pub fn phase(beats: &[Beat], meter: usize) -> usize {
        if meter == 0 {
            return 0;
        }
        let mut counts = vec![0usize; meter];
        let mut first = None;
        for (index, _) in beats.iter().enumerate().filter(|(_, beat)| beat.is_downbeat) {
            counts[index % meter] += 1;
            first.get_or_insert(index % meter);
        }
        let most = counts.iter().copied().max().unwrap_or(0);
        match first {
            Some(first) if counts[first] == most => first,
            Some(_) => counts.iter().position(|count| *count == most).unwrap_or(0),
            None => 0,
        }
    }

    /// What a cell shows for a chord: its name, `NO_CHORD` for "N", `None` for what can't be read.
    pub fn label(span: &ChordSpan) -> Option<String> {
        span.name().or_else(|| (span.chord.trim() == "N").then(|| Self::NO_CHORD.to_string()))
    }

    /// The beat nearest to `time`.
    pub fn nearest_beat(time: f64, beats: &[Beat]) -> usize {
        let after = TempoRules::first_index_at_or_after(time, beats);
        if after == 0 {
            return 0;
        }
        if after >= beats.len() {
            return beats.len() - 1;
        }
        if time - beats[after - 1].time <= beats[after].time - time { after - 1 } else { after }
    }

    /// The beat playing at `time`: the last one at or before it. `None` before the first.
    pub fn beat_at(time: f64, beats: &[Beat]) -> Option<usize> {
        TempoRules::first_index_at_or_after(time + 0.0005, beats).checked_sub(1)
    }

    /// The bar and the cell of a beat.
    pub fn place_of_beat(beat: usize, bars: &[ChordGridBar]) -> Option<(usize, usize)> {
        let index =
            bars.partition_point(|bar| bar.cells.first().is_some_and(|cell| cell.beat + bar.cells.len() <= beat));
        let bar = bars.get(index)?;
        let first = bar.cells.first()?.beat;
        (beat >= first && beat < first + bar.cells.len()).then_some((index, beat - first))
    }

    /// The bar playing at `time`, or the first.
    pub fn bar_at(time: f64, bars: &[ChordGridBar]) -> Option<usize> {
        if bars.is_empty() {
            return None;
        }
        Some(bars.iter().rposition(|bar| bar.start() <= time + 0.0005).unwrap_or(0))
    }

    /// The bar whose start is nearest to `time`: where a section starting then begins.
    pub fn nearest_bar(time: f64, bars: &[ChordGridBar]) -> Option<usize> {
        let mut best: Option<usize> = None;
        for index in 0..bars.len() {
            if best.is_none_or(|best| (bars[index].start() - time).abs() < (bars[best].start() - time).abs()) {
                best = Some(index);
            }
        }
        best
    }

    /// The bars where each section starts: bar index to section index. Two sections on one bar: the later one.
    pub fn section_bars(sections: &[SongSection], bars: &[ChordGridBar]) -> HashMap<usize, usize> {
        let mut starts = HashMap::new();
        for (index, section) in sections.iter().enumerate() {
            if let Some(bar) = Self::nearest_bar(section.start, bars) {
                starts.insert(bar, index);
            }
        }
        starts
    }

    /// The grid's blocks: rows of `per_row` bars, a new block, from a new row, at each section.
    pub fn blocks(bars: &[ChordGridBar], sections: &[SongSection], per_row: usize) -> Vec<ChordGridBlock> {
        let per_row = per_row.max(1);
        let starts = Self::section_bars(sections, bars);
        let mut blocks = Vec::new();
        let mut block = ChordGridBlock { section: None, rows: Vec::new() };
        for bar in 0..bars.len() {
            if let Some(&section) = starts.get(&bar) {
                if !block.rows.is_empty() {
                    blocks.push(block);
                }
                block = ChordGridBlock { section: Some(section), rows: vec![vec![bar]] };
            } else if let Some(last) = block.rows.last_mut().filter(|row| row.len() < per_row) {
                last.push(bar);
            } else {
                block.rows.push(vec![bar]);
            }
        }
        if !block.rows.is_empty() {
            blocks.push(block);
        }
        blocks
    }

    /// Bars in a row for a width: four while a cell is at least `min_cell` wide, else two, else one.
    pub fn bars_per_row(width: f64, meter: usize, metrics: &ChordGridMetrics) -> usize {
        for count in [Self::BARS_PER_ROW, 2] {
            if ChordGridGeometry::cell_width(width, count, meter, metrics) >= metrics.min_cell {
                return count;
            }
        }
        1
    }

    /// The loop over the beats from `first` to `last`, both played.
    pub fn loop_region(first: usize, last: usize, beats: &[Beat], duration: f64) -> Option<LoopRegion> {
        if first >= beats.len() || last >= beats.len() {
            return None;
        }
        let (low, high) = (first.min(last), first.max(last));
        let end = beats.get(high + 1).map_or(duration, |beat| beat.time);
        LoopRegion::new(beats[low].time, end, duration)
    }
}

/// The grid's sizes, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChordGridMetrics {
    /// The section labels' column, and the space after it.
    pub label_width: f64,
    pub label_gap: f64,
    /// Between two cells of a bar, and between two bars (where the bar line is).
    pub cell_gap: f64,
    pub bar_gap: f64,
    pub row_height: f64,
    pub row_gap: f64,
    /// Between two sections.
    pub block_gap: f64,
    /// Narrower cells: fewer bars in a row.
    pub min_cell: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl GridRect {
    pub fn max_x(&self) -> f64 {
        self.x + self.width
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.height
    }

    pub fn mid_y(&self) -> f64 {
        self.y + self.height / 2.0
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.max_x() && y >= self.y && y < self.max_y()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GridLabel {
    pub block: usize,
    pub section: usize,
    pub rect: GridRect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GridRow {
    pub block: usize,
    pub bars: Vec<usize>,
    pub rect: GridRect,
}

/// Where every cell, bar line, and section label of the grid goes for a width. The Mac app draws it in
/// a Canvas, this app in its own; both find the cell under the mouse here.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordGridGeometry {
    pub per_row: usize,
    pub cell_width: f64,
    pub width: f64,
    pub height: f64,
    /// Each beat's cell, by beat index.
    pub cells: HashMap<usize, GridRect>,
    /// The line before each bar that doesn't start a row.
    pub bar_lines: Vec<GridRect>,
    pub labels: Vec<GridLabel>,
    pub rows: Vec<GridRow>,
    /// The empty places of a pickup bar.
    pub leads: Vec<GridRect>,
}

impl ChordGridGeometry {
    /// The width of a cell with `per_row` bars of `meter` beats in `width`.
    pub fn cell_width(width: f64, per_row: usize, meter: usize, metrics: &ChordGridMetrics) -> f64 {
        let places = (per_row * meter) as f64;
        let gaps = (per_row.saturating_sub(1)) as f64 * metrics.bar_gap
            + (per_row * meter.saturating_sub(1)) as f64 * metrics.cell_gap;
        (width - metrics.label_width - metrics.label_gap - gaps) / places.max(1.0)
    }

    pub fn new(
        bars: &[ChordGridBar],
        blocks: &[ChordGridBlock],
        meter: usize,
        per_row: usize,
        width: f64,
        metrics: &ChordGridMetrics,
    ) -> Self {
        let cell = Self::cell_width(width, per_row, meter, metrics).max(1.0);
        let bar_width = meter as f64 * cell + meter.saturating_sub(1) as f64 * metrics.cell_gap;
        let left = metrics.label_width + metrics.label_gap;
        let mut geometry = Self {
            per_row,
            cell_width: cell,
            width,
            height: 0.0,
            cells: HashMap::new(),
            bar_lines: Vec::new(),
            labels: Vec::new(),
            rows: Vec::new(),
            leads: Vec::new(),
        };
        let mut y = 0.0;
        for (block_index, block) in blocks.iter().enumerate() {
            if block_index > 0 {
                y += metrics.block_gap;
            }
            let top = y;
            for (row_index, row) in block.rows.iter().enumerate() {
                if row_index > 0 {
                    y += metrics.row_gap;
                }
                geometry.rows.push(GridRow {
                    block: block_index,
                    bars: row.clone(),
                    rect: GridRect { x: left, y, width: width - left, height: metrics.row_height },
                });
                for (place, &bar_index) in row.iter().enumerate() {
                    let bar_x = left + place as f64 * (bar_width + metrics.bar_gap);
                    if place > 0 {
                        geometry.bar_lines.push(GridRect {
                            x: bar_x - metrics.bar_gap,
                            y,
                            width: metrics.bar_gap,
                            height: metrics.row_height,
                        });
                    }
                    let bar = &bars[bar_index];
                    for slot in 0..(bar.lead + bar.cells.len()) {
                        let rect = GridRect {
                            x: bar_x + slot as f64 * (cell + metrics.cell_gap),
                            y,
                            width: cell,
                            height: metrics.row_height,
                        };
                        if slot < bar.lead {
                            geometry.leads.push(rect);
                        } else {
                            geometry.cells.insert(bar.cells[slot - bar.lead].beat, rect);
                        }
                    }
                }
                y += metrics.row_height;
            }
            if let Some(section) = block.section {
                geometry.labels.push(GridLabel {
                    block: block_index,
                    section,
                    rect: GridRect { x: 0.0, y: top, width: metrics.label_width, height: y - top },
                });
            }
        }
        geometry.height = y;
        geometry
    }

    /// The beat whose cell is at a point, `None` between cells.
    pub fn beat_at(&self, x: f64, y: f64) -> Option<usize> {
        self.cells.iter().find(|(_, rect)| rect.contains(x, y)).map(|(&beat, _)| beat)
    }

    /// The beat nearest to a point in a row, for a drag that crosses a gap or leaves the grid.
    pub fn nearest_beat(&self, x: f64, y: f64) -> Option<usize> {
        if let Some(beat) = self.beat_at(x, y) {
            return Some(beat);
        }
        let distance = |rect: &GridRect| {
            if y < rect.y {
                rect.y - y
            } else if y >= rect.max_y() {
                y - rect.max_y()
            } else {
                0.0
            }
        };
        let row = self.rows.iter().min_by(|a, b| distance(&a.rect).total_cmp(&distance(&b.rect)))?;
        self.cells
            .iter()
            .filter(|(_, rect)| rect.y == row.rect.y)
            .min_by(|a, b| {
                let da = (a.1.x + a.1.width / 2.0 - x).abs();
                let db = (b.1.x + b.1.width / 2.0 - x).abs();
                da.total_cmp(&db).then(a.0.cmp(b.0))
            })
            .map(|(&beat, _)| beat)
    }

    /// The bar at a point, for the menu of a right click.
    pub fn bar_at(&self, x: f64, y: f64, bars: &[ChordGridBar]) -> Option<usize> {
        let beat = self.nearest_beat(x, y)?;
        ChordGridRules::place_of_beat(beat, bars).map(|(bar, _)| bar)
    }
}
