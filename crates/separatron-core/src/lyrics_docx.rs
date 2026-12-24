//! The lyrics and chords as a Word document (.docx): the same lines, chords, and paragraphs as the
//! PDF, in Courier New, the chords over their letters with spaces. Word puts them in columns and
//! pages; a paragraph stays in one column when it fits. Port of the Mac app's `LyricsDocx.swift`.

use crate::lyrics_sheet::{SheetBlock, SheetChord};
use crate::text;

/// How the lyrics are put in a Word document: the PDF's options, and the paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LyricsDocxOptions {
    /// 1 or 2.
    pub columns: usize,
    /// The words' size, in points; the chords have the same.
    pub font_size: f64,
    pub bold_chords: bool,
    /// The room over and under the text, in points.
    pub top_margin: f64,
    pub bottom_margin: f64,
    /// The paper, in points.
    pub paper_width: f64,
    pub paper_height: f64,
}

impl Default for LyricsDocxOptions {
    fn default() -> Self {
        Self {
            columns: 2,
            font_size: 12.0,
            bold_chords: true,
            top_margin: 54.0,
            bottom_margin: 54.0,
            paper_width: 612.0,
            paper_height: 792.0,
        }
    }
}

impl LyricsDocxOptions {
    /// The side margins and the room between two columns, in points: the PDF's.
    pub const SIDE_MARGIN: f64 = 54.0;
    pub const COLUMN_GAP: f64 = 24.0;
    /// Courier New's letters are 1229/2048 of the font size wide, bold or not.
    pub const LETTER_WIDTH: f64 = 1229.0 / 2048.0;

    /// The letters that fit in a column.
    pub fn letters_per_column(&self) -> usize {
        let columns = self.columns.max(1) as f64;
        let width = (self.paper_width - Self::SIDE_MARGIN * 2.0 - Self::COLUMN_GAP * (columns - 1.0)) / columns;
        ((width / (self.font_size * Self::LETTER_WIDTH)) as usize).max(8)
    }
}

/// A printed row of a Word document: every letter the same width, so a chord stands over its
/// letter in any word processor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxRow {
    /// Chords over the words under them, or on their own.
    Chords(String),
    /// Sung words.
    Words(String),
    /// A new paragraph.
    Blank,
}

/// A row of chords being filled, its length counted in characters.
#[derive(Default)]
struct Band {
    text: String,
    len: usize,
}

impl Band {
    fn pad_to(&mut self, x: usize) {
        while self.len < x {
            self.text.push(' ');
            self.len += 1;
        }
    }

    fn push(&mut self, name: &str) {
        self.text.push_str(name);
        self.len += text::char_count(name);
    }
}

pub struct LyricsDocx;

impl LyricsDocx {
    /// The rows of a block in a column `width` letters wide: a line too wide is cut at a word, its
    /// chords over the same letters on the part they are in, never over each other, and no row is
    /// wider than the column.
    pub fn rows(block: &SheetBlock, width: usize) -> Vec<DocxRow> {
        match block {
            SheetBlock::Blank => vec![DocxRow::Blank],
            SheetBlock::Chords(names) => {
                let names: Vec<String> = names.iter().map(|name| Self::ascii(name)).collect();
                chord_rows(&names, width).into_iter().map(DocxRow::Chords).collect()
            }
            SheetBlock::Line { text: line, chords, trailing } => {
                let trailing: Vec<String> = trailing.iter().map(|name| Self::ascii(name)).collect();
                let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
                if words.is_empty() {
                    return chord_rows(&trailing, width).into_iter().map(DocxRow::Chords).collect();
                }
                let chords: Vec<SheetChord> =
                    chords.iter().map(|chord| SheetChord::new(Self::ascii(&chord.name), chord.letter)).collect();
                let mut starts = Vec::with_capacity(words.len());
                let mut offset = 0;
                for word in &words {
                    starts.push(offset);
                    offset += text::char_count(word) + 1;
                }
                // The words of each row: as many as fit, with their chords.
                let mut rows: Vec<(usize, usize)> = Vec::new();
                let mut first = 0;
                while first < words.len() {
                    let mut last = first;
                    while last + 1 < words.len() {
                        let next = if last + 2 < words.len() { starts[last + 2] } else { usize::MAX };
                        let candidate = words[first..=last + 1].join(" ");
                        let band = chord_band(&chords, starts[first], next);
                        if text::char_count(&candidate) > width || band.len > width {
                            break;
                        }
                        last += 1;
                    }
                    rows.push((first, last));
                    first = last + 1;
                }
                let mut result = Vec::new();
                for (number, &(first, last)) in rows.iter().enumerate() {
                    let row_text = words[first..=last].join(" ");
                    let next = rows.get(number + 1).map_or(usize::MAX, |row| starts[row.0]);
                    let mut band = chord_band(&chords, starts[first], next);
                    let mut below: Vec<String> = Vec::new();
                    if number == rows.len() - 1 && !trailing.is_empty() {
                        // Together: all after the words, or all under them.
                        let names = trailing.join(" ");
                        let x = (text::char_count(&row_text) + 2).max(if band.len == 0 { 0 } else { band.len + 1 });
                        if x + text::char_count(&names) > width {
                            below = trailing.clone();
                        } else {
                            band.pad_to(x);
                            band.push(&names);
                        }
                    }
                    if band.len > 0 {
                        result.push(DocxRow::Chords(band.text));
                    }
                    result.push(DocxRow::Words(row_text));
                    result.extend(chord_rows(&below, width).into_iter().map(DocxRow::Chords));
                }
                result
            }
        }
    }

    /// ♯ and ♭ as # and b: not every font that has the others has them, and another font's letters
    /// are not as wide.
    pub fn ascii(chord: &str) -> String {
        chord.replace('♯', "#").replace('♭', "b")
    }

    /// The .docx file. `blocks` from `LyricsSheet::blocks`, their chords as shown (moved with the key,
    /// shapes with a capo). `details`: the line under the artist, the key's change and the capo, if any.
    pub fn document(
        title: &str,
        artist: &str,
        details: &str,
        blocks: &[SheetBlock],
        options: &LyricsDocxOptions,
    ) -> Vec<u8> {
        let mut zip = ZipWriter::default();
        zip.add("[Content_Types].xml", CONTENT_TYPES);
        zip.add("_rels/.rels", ROOT_RELS);
        zip.add("docProps/core.xml", &core(title));
        zip.add("word/_rels/document.xml.rels", DOCUMENT_RELS);
        zip.add("word/styles.xml", &styles(options));
        zip.add("word/settings.xml", &settings());
        zip.add("word/footer1.xml", &footer());
        zip.add("word/document.xml", &body(title, artist, details, blocks, options));
        zip.finish()
    }
}

/// The chords over the letters `from` up to `to` (not included): each over its letter, or one
/// space after the one before.
fn chord_band(chords: &[SheetChord], from: usize, to: usize) -> Band {
    let mut band = Band::default();
    for chord in chords.iter().filter(|chord| chord.letter >= from && chord.letter < to) {
        let x = (chord.letter - from).max(if band.len == 0 { 0 } else { band.len + 1 });
        band.pad_to(x);
        band.push(&chord.name);
    }
    band
}

/// Chords one space apart, onto the next row when the row is full.
fn chord_rows(names: &[String], width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for name in names {
        match rows.last_mut() {
            Some(last) if !last.is_empty() && text::char_count(last) + 1 + text::char_count(name) <= width => {
                last.push(' ');
                last.push_str(name);
            }
            _ => rows.push(name.clone()),
        }
    }
    rows
}

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>\
<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
</Types>";

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
</Relationships>";

const DOCUMENT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>\
<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>\
</Relationships>";

fn settings() -> String {
    format!(
        "{HEADER}<w:settings {W}><w:defaultTabStop w:val=\"720\"/><w:compat><w:compatSetting w:name=\"compatibilityMode\" \
         w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
    )
}

fn core(title: &str) -> String {
    format!(
        "{HEADER}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        escape(title)
    )
}

/// Half points, as Word counts font sizes.
fn half(points: f64) -> i64 {
    (points * 2.0).round() as i64
}

/// Twentieths of a point, as Word counts lengths.
fn twips(points: f64) -> i64 {
    (points * 20.0).round() as i64
}

const MONO: &str =
    "<w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\" w:cs=\"Courier New\" w:eastAsia=\"Courier New\"/>";
const SANS: &str = "<w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\" w:eastAsia=\"Arial\"/>";

fn styles(options: &LyricsDocxOptions) -> String {
    let size = options.font_size;
    format!(
        "{HEADER}<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr>{MONO}<w:color w:val=\"000000\"/><w:sz w:val=\"{s}\"/>\
         <w:szCs w:val=\"{s}\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>\
         <w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>\
         <w:qFormat/><w:rPr>{SANS}<w:b/><w:sz w:val=\"{title}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Subtitle\"><w:name w:val=\"Subtitle\"/><w:basedOn w:val=\"Normal\"/>\
         <w:next w:val=\"Normal\"/><w:qFormat/><w:rPr>{SANS}<w:sz w:val=\"{subtitle}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Chords\"><w:name w:val=\"Chords\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Lyrics\"/>\
         <w:qFormat/><w:pPr><w:keepNext/></w:pPr><w:rPr>{bold}</w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Lyrics\"><w:name w:val=\"Lyrics\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:spacing w:after=\"{after}\"/></w:pPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Footer\"><w:name w:val=\"footer\"/><w:basedOn w:val=\"Normal\"/>\
         <w:pPr><w:jc w:val=\"center\"/></w:pPr><w:rPr>{SANS}<w:sz w:val=\"{footer}\"/></w:rPr></w:style>\
         </w:styles>",
        s = half(size),
        title = half((size * 1.6).max(16.0)),
        subtitle = half((size * 1.1).max(11.0)),
        bold = if options.bold_chords { "<w:b/>" } else { "" },
        after = twips(size * 0.25),
        footer = half((size * 0.8).max(9.0)),
    )
}

/// The page number and the pages, under every page.
fn footer() -> String {
    let field = |name: &str| {
        format!(
            "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {name} </w:instrText></w:r>\
             <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>"
        )
    };
    format!(
        "{HEADER}<w:ftr {W}><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>{}<w:r><w:t xml:space=\"preserve\"> / </w:t></w:r>{}</w:p></w:ftr>",
        field("PAGE"),
        field("NUMPAGES")
    )
}

fn section(options: &LyricsDocxOptions, columns: usize, continuous: bool) -> String {
    let side = twips(LyricsDocxOptions::SIDE_MARGIN);
    // The footer sits in the bottom margin's place; the text stops over it, as in the PDF.
    let footer = options.font_size * 1.25 + options.font_size;
    format!(
        "<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rId3\"/>{}<w:pgSz w:w=\"{}\" w:h=\"{}\"/>\
         <w:pgMar w:top=\"{}\" w:right=\"{side}\" w:bottom=\"{}\" w:left=\"{side}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>\
         <w:cols w:num=\"{columns}\" w:space=\"{}\"/></w:sectPr>",
        if continuous { "<w:type w:val=\"continuous\"/>" } else { "" },
        twips(options.paper_width),
        twips(options.paper_height),
        twips(options.top_margin),
        twips(options.bottom_margin + footer),
        twips(options.top_margin / 2.0),
        twips(options.bottom_margin),
        twips(LyricsDocxOptions::COLUMN_GAP),
    )
}

fn run(text: &str, bold: bool) -> String {
    format!(
        "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        if bold { "<w:rPr><w:b/></w:rPr>" } else { "" },
        escape(text)
    )
}

fn body(title: &str, artist: &str, details: &str, blocks: &[SheetBlock], options: &LyricsDocxOptions) -> String {
    let columns = options.columns.max(1);
    let mut heading = vec![("Title", title, false)];
    if !artist.is_empty() {
        heading.push(("Subtitle", artist, false));
    }
    if !details.is_empty() {
        heading.push(("Subtitle", details, true));
    }
    let mut xml = format!("{HEADER}<w:document {W}><w:body>");
    for (index, (style, line, bold)) in heading.iter().enumerate() {
        let last = index == heading.len() - 1;
        // The title over every column: a section of its own, then the lyrics' columns.
        let spacing =
            if last { format!("<w:spacing w:after=\"{}\"/>", twips(options.font_size * 1.5)) } else { String::new() };
        let sect = if last && columns > 1 { section(options, 1, false) } else { String::new() };
        xml += &format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/><w:keepNext/>{spacing}{sect}</w:pPr>{}</w:p>",
            run(line, *bold)
        );
    }
    let width = options.letters_per_column();
    // A paragraph's rows keep together: each keeps with the next, but the last.
    let printed: Vec<DocxRow> = blocks.iter().flat_map(|block| LyricsDocx::rows(block, width)).collect();
    for (index, row) in printed.iter().enumerate() {
        let next_is_blank = printed.get(index + 1).is_none_or(|next| *next == DocxRow::Blank);
        let keep = if next_is_blank { "" } else { "<w:keepNext/>" };
        match row {
            DocxRow::Blank => xml += "<w:p/>",
            DocxRow::Chords(text) => {
                xml += &format!("<w:p><w:pPr><w:pStyle w:val=\"Chords\"/>{keep}</w:pPr>{}</w:p>", run(text, false));
            }
            DocxRow::Words(text) => {
                xml += &format!("<w:p><w:pPr><w:pStyle w:val=\"Lyrics\"/>{keep}</w:pPr>{}</w:p>", run(text, false));
            }
        }
    }
    xml += &section(options, columns, columns > 1);
    xml += "</w:body></w:document>";
    xml
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{0000}'..='\u{0008}' | '\u{000B}' | '\u{000C}' | '\u{000E}'..='\u{001F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => out.push(character),
        }
    }
    out
}

/// A zip file of stored (not compressed) files, as a .docx is.
#[derive(Default)]
struct ZipWriter {
    data: Vec<u8>,
    directory: Vec<u8>,
    count: u16,
}

impl ZipWriter {
    fn add(&mut self, name: &str, text: &str) {
        let content = text.as_bytes();
        let name = name.as_bytes();
        let crc = crc32(content);
        let offset = self.data.len() as u32;
        let size = content.len() as u32;
        // 1980-01-01 00:00: the same file for the same lyrics.
        let (time, date) = (0u16, 0x21u16);
        let data = &mut self.data;
        data.extend(0x0403_4b50u32.to_le_bytes());
        for value in [20u16, 0x0800, 0, time, date] {
            data.extend(value.to_le_bytes());
        }
        for value in [crc, size, size] {
            data.extend(value.to_le_bytes());
        }
        data.extend((name.len() as u16).to_le_bytes());
        data.extend(0u16.to_le_bytes());
        data.extend(name);
        data.extend(content);

        let directory = &mut self.directory;
        directory.extend(0x0201_4b50u32.to_le_bytes());
        for value in [20u16, 20, 0x0800, 0, time, date] {
            directory.extend(value.to_le_bytes());
        }
        for value in [crc, size, size] {
            directory.extend(value.to_le_bytes());
        }
        for value in [name.len() as u16, 0, 0, 0, 0] {
            directory.extend(value.to_le_bytes());
        }
        directory.extend(0u32.to_le_bytes());
        directory.extend(offset.to_le_bytes());
        directory.extend(name);
        self.count += 1;
    }

    fn finish(self) -> Vec<u8> {
        let mut out = self.data;
        let start = out.len() as u32;
        out.extend(&self.directory);
        out.extend(0x0605_4b50u32.to_le_bytes());
        for value in [0u16, 0, self.count, self.count] {
            out.extend(value.to_le_bytes());
        }
        out.extend((self.directory.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    crc ^ 0xFFFF_FFFF
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_zip_checksum_is_crc32() {
        assert_eq!(super::crc32(b"123456789"), 0xCBF4_3926);
    }
}
