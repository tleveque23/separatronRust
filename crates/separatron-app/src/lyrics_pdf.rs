//! A song's lyrics and chords as a PDF: the lines, the chords over their letters, and the paragraphs
//! of the lyrics view, in one or two columns, black on white. Port of the Mac app's `LyricsPDF`.
//! Written with krilla in Inter (bundled, so the pages are the same on every system), measured
//! with the font's own advances, and drawn back into pictures with hayro for the preview.
//! With `PdfOptions::word`, the pages show what the Word export (`LyricsDocx` in the core) prints:
//! its rows in Liberation Mono, as wide as Word's Courier New.

use crate::i18n::t;
use krilla::Document;
use krilla::geom::Point;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::text::{Font, TextDirection};
use separatron_core::{
    ChordRules, ChordSpan, DocxRow, LyricLine, LyricsDocx, LyricsDocxOptions, LyricsSheet, SheetBlock, text,
};
use std::sync::{Arc, OnceLock};

const REGULAR: &[u8] = crate::style::FONT_FACES[0];
const BOLD: &[u8] = crate::style::FONT_FACES[3];
const MONO: &[u8] = include_bytes!("../fonts/LiberationMono-Regular.ttf");
const MONO_BOLD: &[u8] = include_bytes!("../fonts/LiberationMono-Bold.ttf");

/// The page's side margins and the room between two columns, in points.
pub const MARGIN: f32 = 54.0;
pub const COLUMN_GAP: f32 = 24.0;

/// Paper sizes, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    Letter,
    A4,
}

impl Paper {
    pub const ALL: [Paper; 2] = [Paper::Letter, Paper::A4];

    pub fn size(self) -> (f32, f32) {
        match self {
            Paper::Letter => (612.0, 792.0),
            Paper::A4 => (595.28, 841.89),
        }
    }

    /// Letter in the Americas that use it, A4 elsewhere. Cached once per process.
    pub fn local() -> Self {
        static LOCAL: std::sync::OnceLock<Paper> = std::sync::OnceLock::new();
        *LOCAL.get_or_init(|| {
            let region = std::env::var("LC_PAPER")
                .or_else(|_| std::env::var("LC_ALL"))
                .or_else(|_| std::env::var("LANG"))
                .unwrap_or_default();
            let letter = ["_US", "_CA", "_MX", "_PH", "_CL", "_CO", "_VE"].iter().any(|code| region.contains(code));
            if letter || (region.is_empty() && cfg!(target_os = "macos")) { Paper::Letter } else { Paper::A4 }
        })
    }

    /// Millimetres or inches, as people measure where the paper is used.
    pub fn is_metric(self) -> bool {
        self == Paper::A4
    }
}

impl std::fmt::Display for Paper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Paper::Letter => t("US Letter"),
            Paper::A4 => t("A4"),
        })
    }
}

/// How the lyrics are put on paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfOptions {
    /// 1 or 2.
    pub columns: usize,
    /// The words' size, in points; the chords have the same.
    pub font_size: f32,
    pub bold_chords: bool,
    /// The room over and under the text, in points.
    pub top_margin: f32,
    pub bottom_margin: f32,
    pub paper: Paper,
    /// A Word document (.docx) instead of a PDF; the preview shows its letters, all as wide.
    pub word: bool,
}

impl PdfOptions {
    /// The Word document's options: the same.
    pub fn docx(&self) -> LyricsDocxOptions {
        let (paper_width, paper_height) = self.paper.size();
        LyricsDocxOptions {
            columns: self.columns,
            font_size: f64::from(self.font_size),
            bold_chords: self.bold_chords,
            top_margin: f64::from(self.top_margin),
            bottom_margin: f64::from(self.bottom_margin),
            paper_width: f64::from(paper_width),
            paper_height: f64::from(paper_height),
        }
    }

    pub const FONT_SIZES: (f32, f32) = (8.0, 24.0);
    /// From 5 mm to 2 inches.
    pub const MARGINS: (f32, f32) = (14.0, 144.0);
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            columns: 2,
            font_size: 12.0,
            bold_chords: true,
            top_margin: 54.0,
            bottom_margin: 54.0,
            paper: Paper::local(),
            word: false,
        }
    }
}

pub struct PdfDocument {
    pub data: Vec<u8>,
    pub pages: usize,
}

/// A font and what is needed to measure with it.
pub(crate) struct Face {
    pub(crate) font: Font,
    units: f32,
    /// Advance of each character, in font units, read once.
    advances: std::collections::HashMap<char, u16>,
    missing: u16,
    /// Ascender and line height, in font units.
    ascender: f32,
    line: f32,
}

impl Face {
    fn load(data: &'static [u8]) -> Self {
        let face = ttf_parser::Face::parse(data, 0).expect("bundled font");
        let missing = face.glyph_hor_advance(ttf_parser::GlyphId(0)).unwrap_or(0);
        let mut advances = std::collections::HashMap::new();
        if let Some(table) = face.tables().cmap {
            for subtable in table.subtables.into_iter().filter(|table| table.is_unicode()) {
                subtable.codepoints(|code| {
                    if let Some(c) = char::from_u32(code)
                        && let Some(glyph) = subtable.glyph_index(code)
                    {
                        advances.entry(c).or_insert_with(|| face.glyph_hor_advance(glyph).unwrap_or(missing));
                    }
                });
            }
        }
        let ascender = f32::from(face.ascender());
        let line = ascender - f32::from(face.descender()) + f32::from(face.line_gap());
        let font = Font::new(Arc::new(data.to_vec()).into(), 0).expect("bundled font");
        Self { font, units: f32::from(face.units_per_em()), advances, missing, ascender, line }
    }

    pub(crate) fn width(&self, text: &str, size: f32) -> f32 {
        let units: u32 = text.chars().map(|c| u32::from(*self.advances.get(&c).unwrap_or(&self.missing))).sum();
        units as f32 / self.units * size
    }

    pub(crate) fn line_height(&self, size: f32) -> f32 {
        (self.line / self.units * size).ceil()
    }

    pub(crate) fn ascent(&self, size: f32) -> f32 {
        self.ascender / self.units * size
    }
}

/// A chord as the PDF's font can print it: Inter has no ♯ or ♭, so "F#m" and "Bb", as chord sheets write them.
pub(crate) fn printable(chord: &str) -> String {
    chord.replace('♯', "#").replace('♭', "b")
}

pub(crate) fn faces() -> &'static (Face, Face) {
    static FACES: OnceLock<(Face, Face)> = OnceLock::new();
    FACES.get_or_init(|| (Face::load(REGULAR), Face::load(BOLD)))
}

/// Inter's semibold face, for the chord grid.
pub(crate) fn semibold() -> &'static Face {
    static FACE: OnceLock<Face> = OnceLock::new();
    FACE.get_or_init(|| Face::load(crate::style::FONT_FACES[2]))
}

fn mono_faces() -> &'static (Face, Face) {
    static FACES: OnceLock<(Face, Face)> = OnceLock::new();
    FACES.get_or_init(|| (Face::load(MONO), Face::load(MONO_BOLD)))
}

/// A piece of text, from the top left of its block.
#[derive(Debug, Clone)]
struct Item {
    text: String,
    chord: bool,
    x: f32,
    y: f32,
}

/// What a block draws, and how tall it is.
struct Laid {
    height: f32,
    items: Vec<Item>,
}

/// The sizes the layout uses.
struct Metrics<'a> {
    text: &'a Face,
    chord: &'a Face,
    size: f32,
    line_height: f32,
    chord_height: f32,
    /// Between two chords, and after a line's last word.
    space: f32,
    /// After each line.
    after: f32,
}

impl Metrics<'_> {
    fn new(options: &PdfOptions) -> Self {
        let (regular, bold) = if options.word { mono_faces() } else { faces() };
        let size = options.font_size;
        let chord = if options.bold_chords { bold } else { regular };
        Metrics {
            text: regular,
            chord,
            size,
            line_height: regular.line_height(size),
            chord_height: chord.line_height(size),
            space: size * 0.6,
            after: size * 0.25,
        }
    }

    fn text_width(&self, text: &str) -> f32 {
        self.text.width(text, self.size)
    }

    fn chord_width(&self, text: &str) -> f32 {
        self.chord.width(&printable(text), self.size)
    }
}

/// The PDF of these lyrics. `chords` as they sound: with a capo, they are printed as the shapes
/// played, and the capo under the title.
pub fn make(
    title: &str,
    artist: &str,
    lines: &[LyricLine],
    chords: &[ChordSpan],
    capo: i32,
    options: &PdfOptions,
) -> PdfDocument {
    let (regular, bold) = faces();
    let metrics = Metrics::new(options);
    let size = options.font_size;
    let (paper_width, paper_height) = options.paper.size();
    let columns = options.columns.max(1);
    let width = (paper_width - MARGIN * 2.0 - COLUMN_GAP * (columns - 1) as f32) / columns as f32;
    let blocks = LyricsSheet::blocks(lines, &ChordRules::shapes(chords, capo));
    let letters = options.docx().letters_per_column();
    let laid: Vec<Laid> = blocks
        .iter()
        .map(|block| if options.word { layout_word(block, letters, &metrics) } else { layout(block, width, &metrics) })
        .collect();

    // The title and the artist over the first page; the page numbers under every page.
    let title_size = (size * 1.6).max(16.0);
    let artist_size = (size * 1.1).max(11.0);
    let footer_size = (size * 0.8).max(9.0);
    let header = bold.line_height(title_size)
        + if artist.is_empty() { 0.0 } else { regular.line_height(artist_size) }
        + if capo == 0 { 0.0 } else { bold.line_height(artist_size) }
        + size * 1.5;
    let capo_text = crate::tr!("Capo {fret}", fret = capo);
    let footer = regular.line_height(footer_size) + size;
    let (top, bottom) = (options.top_margin, options.bottom_margin);
    let column = paper_height - top - bottom - footer;
    let heights: Vec<f64> = laid.iter().map(|laid| f64::from(laid.height)).collect();
    let blank: Vec<bool> = blocks.iter().map(|block| *block == SheetBlock::Blank).collect();
    let pages = LyricsSheet::paginate(&heights, &blank, f64::from(column - header), f64::from(column), columns);

    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(title.to_owned()).creator("Separatron".to_owned()));
    let count = pages.len();
    // A text, drawn from its top left.
    let draw = |surface: &mut krilla::surface::Surface, face: &Face, size: f32, x: f32, y: f32, text: &str| {
        if !text.is_empty() {
            let start = Point::from_xy(x, y + face.ascent(size));
            surface.draw_text(start, face.font.clone(), size, text, false, TextDirection::Auto);
        }
    };
    for (number, page_columns) in pages.iter().enumerate() {
        let Some(settings) = PageSettings::from_wh(paper_width, paper_height) else { continue };
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let mut first = top;
        if number == 0 {
            draw(&mut surface, bold, title_size, MARGIN, top, title);
            let mut y = top + bold.line_height(title_size);
            if !artist.is_empty() {
                draw(&mut surface, regular, artist_size, MARGIN, y, artist);
                y += regular.line_height(artist_size);
            }
            if capo != 0 {
                draw(&mut surface, bold, artist_size, MARGIN, y, &capo_text);
            }
            first += header;
        }
        for (index, column_blocks) in page_columns.iter().enumerate() {
            let x = MARGIN + index as f32 * (width + COLUMN_GAP);
            let mut y = first;
            for &block in column_blocks {
                for item in &laid[block].items {
                    let face = if item.chord { metrics.chord } else { metrics.text };
                    draw(&mut surface, face, size, x + item.x, y + item.y, &item.text);
                }
                y += laid[block].height;
            }
        }
        if count > 1 {
            let label = format!("{} / {count}", number + 1);
            let label_width = regular.width(&label, footer_size);
            let y = paper_height - bottom - regular.line_height(footer_size);
            draw(&mut surface, regular, footer_size, (paper_width - label_width) / 2.0, y, &label);
        }
        surface.finish();
        page.finish();
    }
    let data = document.finish().unwrap_or_default();
    PdfDocument { pages: if data.is_empty() { 0 } else { count }, data }
}

/// A block in a column: a line too wide wraps at a word, its chords over the same letters on the
/// part they are in, never over each other.
fn layout(block: &SheetBlock, width: f32, metrics: &Metrics) -> Laid {
    let chord_item = |name: &str, x: f32, y: f32| Item { text: printable(name), chord: true, x, y };
    match block {
        SheetBlock::Blank => Laid { height: metrics.line_height * 0.8, items: Vec::new() },
        SheetBlock::Chords(names) => {
            let mut items = Vec::new();
            let (mut x, mut y) = (0.0, 0.0);
            for name in names {
                let label = metrics.chord_width(name);
                if x > 0.0 && x + label > width {
                    x = 0.0;
                    y += metrics.chord_height;
                }
                items.push(chord_item(name, x, y));
                x += label + metrics.space;
            }
            Laid { height: y + metrics.chord_height + metrics.after, items }
        }
        SheetBlock::Line { text: line, chords, trailing } => {
            let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
            let mut starts = Vec::with_capacity(words.len());
            let mut offset = 0;
            for word in &words {
                starts.push(offset);
                offset += text::char_count(word) + 1;
            }
            // The words of each printed row.
            let mut rows: Vec<Vec<usize>> = Vec::new();
            for index in 0..words.len() {
                match rows.last_mut() {
                    Some(last) => {
                        let joined = last.iter().chain([&index]).map(|&i| words[i]).collect::<Vec<_>>().join(" ");
                        if metrics.text_width(&joined) > width {
                            rows.push(vec![index]);
                        } else {
                            last.push(index);
                        }
                    }
                    None => rows.push(vec![index]),
                }
            }
            let mut items = Vec::new();
            let mut y = 0.0;
            for (number, row) in rows.iter().enumerate() {
                let row_text = row.iter().map(|&i| words[i]).collect::<Vec<_>>().join(" ");
                let first = starts[row[0]];
                let next = rows.get(number + 1).map_or(usize::MAX, |next| starts[next[0]]);
                let mut placed: Vec<(String, f32)> = Vec::new();
                let mut end = f32::MIN;
                for chord in chords.iter().filter(|chord| chord.letter >= first && chord.letter < next) {
                    let before = metrics.text_width(text::prefix(&row_text, chord.letter - first));
                    let x = before.max(end + metrics.space);
                    end = x + metrics.chord_width(&chord.name);
                    placed.push((chord.name.clone(), x));
                }
                // The chords after the line, after its last word; when they don't fit in the
                // column, on their own rows under it. Together: all after the words, or all under them.
                let mut below: Vec<String> = Vec::new();
                if number == rows.len() - 1 && !trailing.is_empty() {
                    let mut x = (metrics.text_width(&row_text) + metrics.space * 2.0).max(end + metrics.space);
                    let total: f32 = trailing.iter().map(|name| metrics.chord_width(name) + metrics.space).sum::<f32>()
                        - metrics.space;
                    if x + total > width {
                        below = trailing.clone();
                    } else {
                        for name in trailing {
                            placed.push((name.clone(), x));
                            x += metrics.chord_width(name) + metrics.space;
                        }
                    }
                }
                let band = if placed.is_empty() { 0.0 } else { metrics.chord_height };
                items.extend(placed.into_iter().map(|(name, x)| chord_item(&name, x, y)));
                items.push(Item { text: row_text, chord: false, x: 0.0, y: y + band });
                y += band + metrics.line_height;
                if !below.is_empty() {
                    let rest = layout(&SheetBlock::Chords(below), width, metrics);
                    items.extend(rest.items.into_iter().map(|item| Item { y: y + item.y, ..item }));
                    y += rest.height - metrics.after;
                }
            }
            Laid { height: y + metrics.after, items }
        }
    }
}

/// A block as the Word export prints it: its rows one under the other, each from the column's left.
fn layout_word(block: &SheetBlock, letters: usize, metrics: &Metrics) -> Laid {
    let mut items = Vec::new();
    let mut y = 0.0;
    let rows = LyricsDocx::rows(block, letters);
    if rows == [DocxRow::Blank] {
        return Laid { height: metrics.line_height, items };
    }
    for row in rows {
        match row {
            DocxRow::Blank => y += metrics.line_height,
            DocxRow::Chords(text) => {
                items.push(Item { text, chord: true, x: 0.0, y });
                y += metrics.chord_height;
            }
            DocxRow::Words(text) => {
                items.push(Item { text, chord: false, x: 0.0, y });
                y += metrics.line_height + metrics.after;
            }
        }
    }
    Laid { height: y, items }
}

/// The Word document of these lyrics: the same blocks as the PDF, the chords as the shapes played
/// with the capo.
pub fn make_docx(
    title: &str,
    artist: &str,
    lines: &[LyricLine],
    chords: &[ChordSpan],
    capo: i32,
    options: &PdfOptions,
) -> Vec<u8> {
    let blocks = LyricsSheet::blocks(lines, &ChordRules::shapes(chords, capo));
    let capo_text = crate::tr!("Capo {fret}", fret = capo);
    LyricsDocx::document(title, artist, capo, &capo_text, &blocks, &options.docx())
}

/// The pages of a PDF as pictures, `scale` pixels per point, RGBA.
pub fn render(data: &[u8], scale: f32) -> Vec<(u32, u32, Vec<u8>)> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::hayro_syntax::Pdf;
    use hayro::vello_cpu::color::palette::css::WHITE;
    let Ok(pdf) = Pdf::new(data.to_vec()) else { return Vec::new() };
    let cache = hayro::RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let settings = hayro::RenderSettings::default();
    let pixmap = hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE };
    pdf.pages()
        .iter()
        .map(|page| {
            let picture = hayro::render(page, &cache, &interpreter, &settings, &pixmap);
            (u32::from(picture.width()), u32::from(picture.height()), picture.data_as_u8_slice().to_vec())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use separatron_core::LyricWord;

    /// Lines of words, half a second each, a chord every two seconds, and paragraphs.
    fn song(lines: usize) -> (Vec<LyricLine>, Vec<ChordSpan>) {
        let mut time = 1.0;
        let mut out = Vec::new();
        for index in 0..lines {
            let text = if index % 5 == 4 { "" } else { "Take five and rest a while, the night is young and so are we" };
            let words: Vec<LyricWord> = text
                .split(' ')
                .filter(|word| !word.is_empty())
                .enumerate()
                .map(|(i, word)| LyricWord::new(word, time + i as f64 * 0.5, time + i as f64 * 0.5 + 0.4))
                .collect();
            let end = time + words.len().max(1) as f64 * 0.5;
            out.push(LyricLine::new(time, end, words));
            time = end + 0.5;
        }
        let names = ["C:maj", "A:min7", "F:maj", "G:7", "E:min", "D:min7", "G:maj/3"];
        let chords = (0..(time / 2.0) as usize)
            .map(|i| ChordSpan::new(i as f64 * 2.0, i as f64 * 2.0 + 2.0, names[i % names.len()]))
            .collect();
        (out, chords)
    }

    #[test]
    fn short_lyrics_fit_on_one_page_and_long_ones_get_more() {
        let (lines, chords) = song(8);
        let short = make("Take Five", "Dave Brubeck", &lines, &chords, 0, &PdfOptions::default());
        assert_eq!(short.pages, 1);
        assert!(short.data.starts_with(b"%PDF"));
        let (lines, chords) = song(120);
        let options = PdfOptions { columns: 1, font_size: 16.0, ..PdfOptions::default() };
        let long = make("Take Five", "", &lines, &chords, 0, &options);
        assert!(long.pages > 2, "{} pages", long.pages);
    }

    #[test]
    fn the_preview_draws_the_pages() {
        let (lines, chords) = song(12);
        let options = PdfOptions { paper: Paper::Letter, ..PdfOptions::default() };
        let document = make("Take Five", "Dave Brubeck", &lines, &chords, 3, &options);
        let pages = render(&document.data, 1.0);
        assert_eq!(pages.len(), document.pages);
        let (width, height, pixels) = &pages[0];
        assert_eq!((*width, *height), (612, 792));
        let dark = pixels.chunks(4).filter(|pixel| pixel[0] < 128).count();
        assert!(dark > 1000, "{dark} dark pixels");
        // SEPARATRON_PDF_OUT=/tmp/lyrics writes the PDF and page 1, to look at.
        if let Ok(out) = std::env::var("SEPARATRON_PDF_OUT") {
            std::fs::write(format!("{out}.pdf"), &document.data).unwrap();
            let pages = render(&document.data, 2.0);
            let (width, height, pixels) = &pages[0];
            let file = std::fs::File::create(format!("{out}.ppm")).unwrap();
            use std::io::Write;
            let mut file = std::io::BufWriter::new(file);
            write!(file, "P6\n{width} {height}\n255\n").unwrap();
            for pixel in pixels.chunks(4) {
                file.write_all(&pixel[..3]).unwrap();
            }
        }
    }
}
