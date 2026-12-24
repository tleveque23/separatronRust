//! A song's chord grid as a PDF: its sections, bars, and chords, in one or two columns, black on white.
//! Port of the Mac app's `ChordGridPDF` view. The pages come from `ChordGridPdf` in the core; each piece of a
//! section is drawn where `ChordGridGeometry` puts its cells, at the column's width.

use crate::chord_grid::GridData;
use crate::lyrics_pdf::{self, COLUMN_GAP, Face, MARGIN, Paper, PdfDocument, printable};
use krilla::Document;
use krilla::color::luma;
use krilla::geom::{Path, PathBuilder, Point, Transform};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::TextDirection;
use separatron_core::{ChordGridGeometry, ChordGridPdf, ChordGridRules, GridRect};

/// How the chord grid is put on paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPdfOptions {
    /// 1 or 2.
    pub columns: usize,
    /// The chords' size, in points; the grid grows with it.
    pub font_size: f32,
    pub top_margin: f32,
    pub bottom_margin: f32,
}

impl Default for GridPdfOptions {
    fn default() -> Self {
        Self { columns: 1, font_size: 12.0, top_margin: 54.0, bottom_margin: 54.0 }
    }
}

/// About where a capital letter's middle is under the baseline's height, in the text's size.
const MIDDLE: f32 = 0.36;
/// Chord names get this much smaller, at most, to fit their cell.
const SMALLEST_CHORD: f32 = 0.7;
/// Section titles get this much smaller, at most, in a short label; then they are cut.
const SMALLEST_LABEL: f32 = 0.75;

/// The PDF of this grid. `bpm`: the song's tempo, printed under the title after `details` (`detail::printed_details`).
pub fn make(
    title: &str,
    artist: &str,
    details: &str,
    bpm: Option<f64>,
    data: &GridData,
    options: &GridPdfOptions,
    paper: Paper,
) -> PdfDocument {
    let (regular, bold) = lyrics_pdf::faces();
    let semibold = lyrics_pdf::semibold();
    let size = options.font_size;
    let metrics = ChordGridPdf::metrics(f64::from(size));
    let (paper_width, paper_height) = paper.size();
    let columns = options.columns.max(1);
    let width = (paper_width - MARGIN * 2.0 - COLUMN_GAP * (columns - 1) as f32) / columns as f32;
    let meter = data.meter.max(1);
    let per_row = ChordGridRules::bars_per_row(f64::from(width), meter, &metrics);
    let blocks = ChordGridRules::blocks(&data.bars, &data.sections, per_row);

    // The title, the artist, and the key, capo and tempo over the first page; the page numbers under every page.
    let title_size = (size * 1.6).max(16.0);
    let artist_size = (size * 1.1).max(11.0);
    let footer_size = (size * 0.8).max(9.0);
    let mut info = Vec::new();
    if !details.is_empty() {
        info.push(details.to_owned());
    }
    if let Some(bpm) = bpm.filter(|bpm| *bpm > 0.0) {
        info.push(crate::tr!("{tempo} BPM", tempo = bpm.round() as i64));
    }
    let info = info.join(" · ");
    let header = bold.line_height(title_size)
        + if artist.is_empty() { 0.0 } else { regular.line_height(artist_size) }
        + if info.is_empty() { 0.0 } else { bold.line_height(artist_size) }
        + size * 1.5;
    let footer = regular.line_height(footer_size) + size;
    let (top, bottom) = (options.top_margin, options.bottom_margin);
    let column = paper_height - top - bottom - footer;
    let pages = ChordGridPdf::pages(
        &blocks,
        &metrics,
        f64::from(column - header).max(0.0),
        f64::from(column).max(0.0),
        columns,
    );

    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(title.to_owned()).creator("Separatron".to_owned()));
    let count = pages.len();
    for (number, page_columns) in pages.iter().enumerate() {
        let Some(settings) = PageSettings::from_wh(paper_width, paper_height) else { continue };
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let mut first = top;
        if number == 0 {
            draw_text(&mut surface, bold, title_size, MARGIN, top, title);
            let mut y = top + bold.line_height(title_size);
            if !artist.is_empty() {
                draw_text(&mut surface, regular, artist_size, MARGIN, y, artist);
                y += regular.line_height(artist_size);
            }
            if !info.is_empty() {
                draw_text(&mut surface, bold, artist_size, MARGIN, y, &info);
            }
            first += header;
        }
        for (index, pieces) in page_columns.iter().enumerate() {
            let x = MARGIN + index as f32 * (width + COLUMN_GAP);
            let mut y = first;
            for piece in pieces {
                let geometry = ChordGridGeometry::new(
                    &data.bars,
                    std::slice::from_ref(&piece.block),
                    meter,
                    per_row,
                    f64::from(width),
                    &metrics,
                );
                draw_piece(&mut surface, &geometry, data, size, x, y, semibold);
                y += geometry.height as f32 + metrics.block_gap as f32;
            }
        }
        if count > 1 {
            let label = format!("{} / {count}", number + 1);
            let label_width = regular.width(&label, footer_size);
            let y = paper_height - bottom - regular.line_height(footer_size);
            draw_text(&mut surface, regular, footer_size, (paper_width - label_width) / 2.0, y, &label);
        }
        surface.finish();
        page.finish();
    }
    let data = document.finish().unwrap_or_default();
    PdfDocument { pages: if data.is_empty() { 0 } else { count }, data }
}

/// One piece of a section, its top left at `x`, `y`.
fn draw_piece(
    surface: &mut Surface,
    geometry: &ChordGridGeometry,
    data: &GridData,
    size: f32,
    x: f32,
    y: f32,
    face: &Face,
) {
    let place = |rect: &GridRect| (x + rect.x as f32, y + rect.y as f32, rect.width as f32, rect.height as f32);
    let gray = |level: f32| Fill { paint: luma::Color::new((level * 255.0).round() as u8).into(), ..Fill::default() };
    let radius = size * 0.2;

    // The section's label, its title read from the top.
    for label in &geometry.labels {
        let (lx, ly, lw, lh) = place(&label.rect);
        fill(surface, rounded(lx, ly, lw, lh, radius), gray(0.85));
        let title = data.titles.get(label.section).cloned().unwrap_or_default();
        // Smaller in a short label, as far as it stays easy to read, then cut where it ends.
        let room = lh - 2.0 * radius;
        let full = size * 0.8;
        let wide = face.width(&title, full);
        let title_size = if wide > room && wide > 0.0 { (full * room / wide).max(full * SMALLEST_LABEL) } else { full };
        let title = fitted(&title, face, title_size, room);
        let title_width = face.width(&title, title_size);
        surface.push_transform(&Transform::from_row(0.0, 1.0, -1.0, 0.0, lx + lw / 2.0, ly + lh / 2.0));
        surface.set_fill(Some(Fill::default()));
        if !title.is_empty() {
            let start = Point::from_xy(-title_width / 2.0, title_size * MIDDLE);
            surface.draw_text(start, face.font.clone(), title_size, &title, false, TextDirection::Auto);
        }
        surface.pop();
    }

    // The cells, with the bar lines between the bars.
    for rect in geometry.cells.values() {
        let (cx, cy, cw, ch) = place(rect);
        let Some(path) = rect_path(cx, cy, cw, ch) else { continue };
        surface.set_fill(Some(gray(0.95)));
        surface.set_stroke(Some(Stroke {
            paint: luma::Color::new((0.7_f32 * 255.0).round() as u8).into(),
            width: 0.5,
            ..Stroke::default()
        }));
        surface.draw_path(&path);
        surface.set_stroke(None);
    }
    for line in &geometry.bar_lines {
        let (bx, by, bw, bh) = place(line);
        let thickness = 1.2;
        if let Some(path) = rect_path(bx + (bw - thickness) / 2.0, by, thickness, bh) {
            fill(surface, Some(path), Fill::default());
        }
    }

    // The chords, where they change: a long name gets smaller, then goes over the empty cells after it.
    surface.set_fill(Some(Fill::default()));
    for row in &geometry.rows {
        for &bar_index in &row.bars {
            let Some(bar) = data.bars.get(bar_index) else { continue };
            for cell in &bar.cells {
                let (Some(label), Some(rect)) = (&cell.label, geometry.cells.get(&cell.beat)) else { continue };
                let (cx, cy, cw, ch) = place(rect);
                let name = printable(label);
                let inset = size * 0.3;
                let wide = face.width(&name, size);
                let room = cw - 2.0 * inset;
                let chord_size =
                    if wide > room && wide > 0.0 { (size * room / wide).max(size * SMALLEST_CHORD) } else { size };
                let start = Point::from_xy(cx + inset, cy + ch / 2.0 + chord_size * MIDDLE);
                surface.draw_text(start, face.font.clone(), chord_size, &name, false, TextDirection::Auto);
            }
        }
    }
}

/// A text, drawn from its top left, in black.
fn draw_text(surface: &mut Surface, face: &Face, size: f32, x: f32, y: f32, text: &str) {
    if !text.is_empty() {
        surface.set_fill(Some(Fill::default()));
        let start = Point::from_xy(x, y + face.ascent(size));
        surface.draw_text(start, face.font.clone(), size, text, false, TextDirection::Auto);
    }
}

fn fill(surface: &mut Surface, path: Option<Path>, paint: Fill) {
    if let Some(path) = path {
        surface.set_stroke(None);
        surface.set_fill(Some(paint));
        surface.draw_path(&path);
    }
}

fn rect_path(x: f32, y: f32, width: f32, height: f32) -> Option<Path> {
    let mut builder = PathBuilder::new();
    builder.push_rect(krilla::geom::Rect::from_xywh(x, y, width.max(0.01), height.max(0.01))?);
    builder.finish()
}

/// A rectangle with round corners.
fn rounded(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Option<Path> {
    let r = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    let (right, bottom) = (x + width, y + height);
    let mut builder = PathBuilder::new();
    builder.move_to(x + r, y);
    builder.line_to(right - r, y);
    builder.quad_to(right, y, right, y + r);
    builder.line_to(right, bottom - r);
    builder.quad_to(right, bottom, right - r, bottom);
    builder.line_to(x + r, bottom);
    builder.quad_to(x, bottom, x, bottom - r);
    builder.line_to(x, y + r);
    builder.quad_to(x, y, x + r, y);
    builder.close();
    builder.finish()
}

/// A title cut with an ellipsis where it ends, when it is still too long at its smallest.
fn fitted(title: &str, face: &Face, size: f32, room: f32) -> String {
    if face.width(title, size) <= room {
        return title.to_owned();
    }
    let mut letters: Vec<char> = title.chars().collect();
    while !letters.is_empty() {
        letters.pop();
        let cut = letters.iter().collect::<String>().trim_end().to_owned() + "…";
        if face.width(&cut, size) <= room {
            return cut;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use separatron_core::{Beat, ChordSpan, SectionKind, SectionRules, SongSection};

    /// A song of `bars` bars of four beats at 120 BPM, a chord every bar, and a section every eight bars.
    fn grid(bars: usize) -> GridData {
        let beats: Vec<Beat> = (0..bars * 4).map(|i| Beat { time: i as f64 * 0.5, is_downbeat: i % 4 == 0 }).collect();
        let names = ["C:maj", "A:min7", "F#:maj7", "G:7", "E:min", "Bb:maj", "D:min7/b3", "G:maj"];
        let chords: Vec<ChordSpan> =
            (0..bars).map(|i| ChordSpan::new(i as f64 * 2.0, i as f64 * 2.0 + 2.0, names[i % names.len()])).collect();
        let meter = ChordGridRules::meter(&beats);
        let bars = ChordGridRules::bars(&beats, &chords, meter);
        // Eight bars each, but a short Instrumental of four: its label is one row high.
        let kinds = [SectionKind::Intro, SectionKind::Verse, SectionKind::Instrumental, SectionKind::Chorus];
        let sections: Vec<SongSection> = (0..bars.len() / 8)
            .map(|i| SongSection::new(i as f64 * 16.0 - if i % 4 == 3 { 8.0 } else { 0.0 }, kinds[i % kinds.len()]))
            .collect();
        let titles = SectionRules::titles_with(&sections, |kind| kind.title().to_owned());
        GridData { beats, meter, bars, has_chords: true, sections, titles, saved: true }
    }

    #[test]
    fn grid_pdf_pages() {
        let data = grid(24);
        let short = make(
            "Take Five",
            "Dave Brubeck",
            "Transposed +2 · Capo 3",
            Some(136.0),
            &data,
            &GridPdfOptions::default(),
            Paper::Letter,
        );
        assert_eq!(short.pages, 1);
        assert!(short.data.starts_with(b"%PDF"));
        let long_data = grid(160);
        let big = GridPdfOptions { font_size: 20.0, ..GridPdfOptions::default() };
        let long = make("Take Five", "", "", None, &long_data, &big, Paper::A4);
        assert!(long.pages > 2, "{} pages", long.pages);
        // SEPARATRON_PDF_OUT=/tmp/grid writes a PDF in one and two columns, to look at.
        if let Ok(out) = std::env::var("SEPARATRON_PDF_OUT") {
            let data = grid(64);
            for (name, columns) in [("1col", 1), ("2col", 2)] {
                let options = GridPdfOptions { columns, ..GridPdfOptions::default() };
                let document = make(
                    "Take Five",
                    "Dave Brubeck",
                    "Transposed +2 · Capo 3",
                    Some(136.0),
                    &data,
                    &options,
                    Paper::Letter,
                );
                std::fs::write(format!("{out}-{name}.pdf"), &document.data).unwrap();
            }
        }
    }
}
