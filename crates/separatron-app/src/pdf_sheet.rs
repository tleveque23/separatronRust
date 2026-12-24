//! Export Lyrics: a PDF or a Word document, the options beside a preview of the pages, redrawn at
//! each change, then Export. Port of the Mac app's `LyricsPDFSheet`.

use crate::chord_grid::GridData;
use crate::detail::printed_details;
use crate::dialogs::buttons;
use crate::grid_pdf;
use crate::i18n::t;
use crate::lyrics_pdf::{self, Paper, PdfDocument, PdfOptions};
use crate::style::{self, size, space};
use crate::{App, Message, blocking};
use iced::widget::{
    Column, button, checkbox, column, container, image, pick_list, responsive, row, rule, scrollable, slider,
    space as gap, text,
};
use iced::{Alignment, Element, Length, Task};
use separatron_core::{ChordRules, ExportNaming, LyricsFile};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

/// Pixels per point in the pictures of the pages.
const PREVIEW_SCALE: f32 = 2.0;
const ZOOMS: [f32; 8] = [0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.5, 2.0];

/// How large the preview shows the pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zoom {
    /// As wide as the preview (at first).
    PageWidth,
    /// A whole page in the preview.
    WholePage,
    /// Points to pixels.
    Scale(f32),
}

pub struct PdfState {
    title: String,
    artist: String,
    lines: Arc<Vec<separatron_core::LyricLine>>,
    chords: Arc<Vec<separatron_core::ChordSpan>>,
    /// What is taken off the chords as recorded (`Song::chord_offset`), and the line that says why.
    offset: i32,
    details: String,
    /// The chord grid, when this exports the grid instead of the lyrics.
    grid: Option<GridPrint>,
    /// The PDF as last drawn, and the pictures of its pages.
    document: Option<Arc<PdfDocument>>,
    pages: Vec<image::Handle>,
    /// Counts the drawings asked for: an older one coming back late is dropped.
    generation: u64,
    zoom: Zoom,
    error: Option<String>,
}

/// What the chord grid's PDF is made from: the grid as shown, and the song's tempo.
#[derive(Clone)]
struct GridPrint {
    data: Arc<GridData>,
    bpm: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum PdfMessage {
    Word(bool),
    Columns(usize),
    FontSize(f32),
    FontSizePreview(f32),
    FontSizeReleased,
    BoldChords(bool),
    TopMargin(i32),
    BottomMargin(i32),
    Paper(Paper),
    Rendered(u64, Arc<PdfDocument>, Vec<image::Handle>),
    ZoomIn,
    ZoomOut,
    ToggleWholePage,
    Export,
    Chosen(Option<PathBuf>),
    Saved(Result<(), String>),
}

impl std::fmt::Debug for PdfDocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PdfDocument({} pages)", self.pages)
    }
}

impl App {
    pub(crate) fn can_export_pdf(&self, song: Uuid) -> bool {
        self.song(song).is_some_and(|_| self.library.folder(song).lyrics().exists()) && !self.snapshot.is_busy(song)
    }

    pub(crate) fn open_pdf(&mut self, id: Uuid) -> Task<Message> {
        let Some(song) = self.song(id) else { return Task::none() };
        if !self.can_export_pdf(id) {
            return Task::none();
        }
        let folder = self.library.folder(id);
        let lines = LyricsFile::load(&folder.lyrics()).map(|lyrics| lyrics.lines).unwrap_or_default();
        let chords = ChordRules::load(&folder.chords())
            .map(|spans| ChordRules::clean(&spans, ChordRules::SHORTEST))
            .unwrap_or_default();
        self.dialog = Some(crate::Dialog::Pdf(Box::new(PdfState {
            title: song.title.clone(),
            artist: song.artist.clone(),
            lines: Arc::new(lines),
            chords: Arc::new(chords),
            offset: song.chord_offset(),
            details: printed_details(song),
            grid: None,
            document: None,
            pages: Vec::new(),
            generation: 0,
            zoom: Zoom::PageWidth,
            error: None,
        })));
        self.render_pdf()
    }

    /// File > Export Chord Grid as PDF: the song is separated, its grid has bars and chords, and no lyrics
    /// are being edited.
    pub(crate) fn can_export_grid_pdf(&self, song: Uuid) -> bool {
        let data = &self.grid.data;
        self.editing.is_none()
            && self.selected_song().is_some_and(|selected| {
                selected.id == song && selected.state == separatron_core::SeparationState::Separated
            })
            && data.has_chords
            && !data.bars.is_empty()
            && !self.snapshot.is_finding_chords(song)
    }

    pub(crate) fn open_grid_pdf(&mut self, id: Uuid) -> Task<Message> {
        if !self.can_export_grid_pdf(id) {
            return Task::none();
        }
        let Some((title, artist, offset, details)) = self
            .song(id)
            .map(|song| (song.title.clone(), song.artist.clone(), song.chord_offset(), printed_details(song)))
        else {
            return Task::none();
        };
        self.grid.menu = None;
        self.dialog = Some(crate::Dialog::Pdf(Box::new(PdfState {
            title,
            artist,
            lines: Arc::default(),
            chords: Arc::default(),
            offset,
            details,
            grid: Some(GridPrint { data: Arc::clone(&self.grid.data), bpm: self.mixer.tempo() }),
            document: None,
            pages: Vec::new(),
            generation: 0,
            zoom: Zoom::PageWidth,
            error: None,
        })));
        self.render_pdf()
    }

    /// Draws the PDF and its pages again, off the window's thread.
    fn render_pdf(&mut self) -> Task<Message> {
        let Some(crate::Dialog::Pdf(state)) = &mut self.dialog else { return Task::none() };
        state.generation += 1;
        let generation = state.generation;
        let (title, artist, details) = (state.title.clone(), state.artist.clone(), state.details.clone());
        let (lines, chords, offset, options) =
            (Arc::clone(&state.lines), Arc::clone(&state.chords), state.offset, self.pdf_options);
        let grid = state.grid.clone();
        let grid_options = self.grid_pdf_options;
        Task::perform(
            blocking(move || {
                let document = match grid {
                    Some(grid) => {
                        grid_pdf::make(&title, &artist, &details, grid.bpm, &grid.data, &grid_options, options.paper)
                    }
                    None => lyrics_pdf::make(&title, &artist, &lines, &chords, offset, &details, &options),
                };
                let pages = lyrics_pdf::render(&document.data, PREVIEW_SCALE)
                    .into_iter()
                    .map(|(width, height, pixels)| image::Handle::from_rgba(width, height, pixels))
                    .collect();
                (Arc::new(document), pages)
            }),
            move |result| match result {
                Some((document, pages)) => Message::Pdf(PdfMessage::Rendered(generation, document, pages)),
                None => Message::Nothing,
            },
        )
    }

    pub(crate) fn handle_pdf(&mut self, message: PdfMessage) -> Task<Message> {
        let Some(crate::Dialog::Pdf(state)) = &mut self.dialog else { return Task::none() };
        let options = &mut self.pdf_options;
        let step = margin_step(options.paper);
        let (low, high) = PdfOptions::MARGINS;
        // The grid has its own columns, size and margins; the paper is the same.
        let grid = &mut self.grid_pdf_options;
        let (columns, font_size, top_margin, bottom_margin) = if state.grid.is_some() {
            (&mut grid.columns, &mut grid.font_size, &mut grid.top_margin, &mut grid.bottom_margin)
        } else {
            (&mut options.columns, &mut options.font_size, &mut options.top_margin, &mut options.bottom_margin)
        };
        match message {
            PdfMessage::Word(on) => options.word = on,
            PdfMessage::Columns(count) => *columns = count,
            PdfMessage::FontSize(value) => {
                *font_size = value.round().clamp(PdfOptions::FONT_SIZES.0, PdfOptions::FONT_SIZES.1);
            }
            PdfMessage::FontSizePreview(value) => {
                *font_size = value.round().clamp(PdfOptions::FONT_SIZES.0, PdfOptions::FONT_SIZES.1);
                return Task::none();
            }
            PdfMessage::FontSizeReleased => {}
            PdfMessage::BoldChords(on) => options.bold_chords = on,
            PdfMessage::TopMargin(delta) => {
                *top_margin = on_step(*top_margin + delta as f32 * step, step).clamp(low, high);
            }
            PdfMessage::BottomMargin(delta) => {
                *bottom_margin = on_step(*bottom_margin + delta as f32 * step, step).clamp(low, high);
            }
            PdfMessage::Paper(paper) => options.paper = paper,
            PdfMessage::Rendered(generation, document, pages) => {
                if generation == state.generation {
                    state.document = Some(document);
                    state.pages = pages;
                }
                return Task::none();
            }
            PdfMessage::ZoomIn | PdfMessage::ZoomOut => {
                let now = match state.zoom {
                    Zoom::Scale(scale) => scale,
                    _ => 0.75,
                };
                let next = if matches!(message, PdfMessage::ZoomIn) {
                    ZOOMS.iter().copied().find(|zoom| *zoom > now + 0.01)
                } else {
                    ZOOMS.iter().rev().copied().find(|zoom| *zoom < now - 0.01)
                };
                state.zoom = Zoom::Scale(next.unwrap_or(now));
                return Task::none();
            }
            PdfMessage::ToggleWholePage => {
                state.zoom = if state.zoom == Zoom::WholePage { Zoom::PageWidth } else { Zoom::WholePage };
                return Task::none();
            }
            PdfMessage::Export => {
                let word = options.word && state.grid.is_none();
                let (filter, extension) = if word { (t("Word Document"), "docx") } else { ("PDF", "pdf") };
                let name = if state.grid.is_some() {
                    format!(
                        "{} - {}.{extension}",
                        ExportNaming::safe(&state.title),
                        ExportNaming::safe(t("Chord Grid"))
                    )
                } else {
                    format!("{}.{extension}", ExportNaming::safe(&state.title))
                };
                let dialog = rfd::AsyncFileDialog::new()
                    .set_can_create_directories(true)
                    .add_filter(filter, &[extension])
                    .set_file_name(name);
                return Task::perform(
                    async move { dialog.save_file().await.map(|file| file.path().to_owned()) },
                    |path| Message::Pdf(PdfMessage::Chosen(path)),
                );
            }
            PdfMessage::Chosen(None) => return Task::none(),
            PdfMessage::Chosen(Some(path)) => {
                let Some(document) = state.document.clone() else { return Task::none() };
                let word = (options.word && state.grid.is_none()).then(|| {
                    (
                        state.title.clone(),
                        state.artist.clone(),
                        Arc::clone(&state.lines),
                        Arc::clone(&state.chords),
                        state.offset,
                        state.details.clone(),
                    )
                });
                let options = *options;
                return Task::perform(
                    blocking(move || {
                        let data = match word {
                            Some((title, artist, lines, chords, offset, details)) => {
                                lyrics_pdf::make_docx(&title, &artist, &lines, &chords, offset, &details, &options)
                            }
                            None => document.data.clone(),
                        };
                        std::fs::write(path, data).map_err(|error| error.to_string())
                    }),
                    |result| Message::Pdf(PdfMessage::Saved(result.unwrap_or(Err(String::new())))),
                );
            }
            PdfMessage::Saved(Ok(())) => {
                self.dialog = None;
                return Task::none();
            }
            PdfMessage::Saved(Err(error)) => {
                state.error = Some(error);
                return Task::none();
            }
        }
        self.render_pdf()
    }

    pub(crate) fn pdf_sheet<'a>(&'a self, state: &'a PdfState) -> Element<'a, Message> {
        let options = &self.pdf_options;
        let is_grid = state.grid.is_some();
        let grid = &self.grid_pdf_options;
        let (columns, font_size, top_margin, bottom_margin) = if is_grid {
            (grid.columns, grid.font_size, grid.top_margin, grid.bottom_margin)
        } else {
            (options.columns, options.font_size, options.top_margin, options.bottom_margin)
        };
        let word = options.word && !is_grid;
        let on = Message::Pdf;
        let choice = |label: &'static str, count: usize| {
            button(text(label).size(size::CALLOUT))
                .style(style::segment(columns == count, count == 1, count == 2))
                .on_press(on(PdfMessage::Columns(count)))
        };
        let stepper = |label: &'static str, value: String, minus: PdfMessage, plus: PdfMessage| {
            row![
                text(label).width(Length::Fill),
                button(text("−")).style(style::secondary_button).padding([0.0, space::SM]).on_press(on(minus)),
                text(value).width(64).align_x(Alignment::Center),
                button(text(t("+"))).style(style::secondary_button).padding([0.0, space::SM]).on_press(on(plus)),
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center)
        };
        let pages_text = match &state.document {
            Some(_) if word => {
                t("Word lays out the pages. Every letter is as wide, so the chords stay over their letters.").to_owned()
            }
            Some(document) if document.pages == 1 => t("Fits on one page.").to_owned(),
            Some(document) => crate::tr!("{count} pages.", count = document.pages),
            None => String::new(),
        };
        let format = |label: &'static str, word: bool| {
            button(text(label).size(size::CALLOUT))
                .style(style::segment(options.word == word, !word, word))
                .on_press(on(PdfMessage::Word(word)))
        };
        let mut form = column![text(format!("“{}”", state.title)).size(size::HEADLINE)];
        if !is_grid {
            form = form.push(
                row![text(t("Format")).width(Length::Fill), row![format("PDF", false), format(t("Word"), true)]]
                    .align_y(Alignment::Center),
            );
        }
        form = form.push(
            row![text(t("Columns")).width(Length::Fill), row![choice(t("One"), 1), choice(t("Two"), 2)]]
                .align_y(Alignment::Center),
        );
        form = form
            .push(stepper(
                t("Font Size"),
                format!("{font_size} pt"),
                PdfMessage::FontSize(font_size - 1.0),
                PdfMessage::FontSize(font_size + 1.0),
            ))
            .push(
                slider(PdfOptions::FONT_SIZES.0..=PdfOptions::FONT_SIZES.1, font_size, |value| {
                    Message::Pdf(PdfMessage::FontSizePreview(value))
                })
                .on_release(Message::Pdf(PdfMessage::FontSizeReleased))
                .style(style::slider)
                .step(1.0_f32),
            );
        if !is_grid {
            form = form.push(
                checkbox(options.bold_chords)
                    .label(t("Bold Chords"))
                    .on_toggle(|on| Message::Pdf(PdfMessage::BoldChords(on))),
            );
        }
        let form = form
            .extend([
                stepper(
                    t("Top Margin"),
                    margin_text(top_margin, options.paper),
                    PdfMessage::TopMargin(-1),
                    PdfMessage::TopMargin(1),
                )
                .into(),
                stepper(
                    t("Bottom Margin"),
                    margin_text(bottom_margin, options.paper),
                    PdfMessage::BottomMargin(-1),
                    PdfMessage::BottomMargin(1),
                )
                .into(),
                row![
                    text(t("Paper")).width(Length::Fill),
                    pick_list(Paper::ALL, Some(options.paper), |paper| Message::Pdf(PdfMessage::Paper(paper)))
                        .style(style::popup)
                        .text_size(size::CALLOUT),
                ]
                .align_y(Alignment::Center)
                .into(),
                text(pages_text)
                    .size(size::CALLOUT)
                    .style(style::secondary_text)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(space::LG)
            .width(288)
            .padding(space::XL);
        let whole = state.zoom == Zoom::WholePage;
        let mut bar = row![
            button(text("−").size(size::CALLOUT)).style(style::secondary_button).on_press(on(PdfMessage::ZoomOut)),
            button(text(t("+")).size(size::CALLOUT)).style(style::secondary_button).on_press(on(PdfMessage::ZoomIn)),
            button(text(if whole { t("Page Width") } else { t("Whole Page") }).size(size::CALLOUT))
                .style(style::secondary_button)
                .on_press(on(PdfMessage::ToggleWholePage)),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        if let Some(error) = &state.error {
            bar = bar.push(text(format!("⚠ {error}")).style(style::secondary_text));
        }
        let export = state.document.as_ref().filter(|document| document.pages > 0).map(|_| on(PdfMessage::Export));
        let bar = bar.push(
            container(buttons(Some((t("Cancel"), Message::CloseDialog)), (t("Export…"), export))).width(Length::Fill),
        );
        let content = column![
            row![form, rule::vertical(1), self.pdf_preview(state)].height(Length::Fill),
            rule::horizontal(1),
            container(bar).padding(space::LG),
        ];
        container(content).width(920).height(720).style(style::dialog).into()
    }

    /// The pages one under the other, on a gray ground.
    fn pdf_preview<'a>(&'a self, state: &'a PdfState) -> Element<'a, Message> {
        let (paper_width, paper_height) = self.pdf_options.paper.size();
        let zoom = state.zoom;
        let pages = state.pages.clone();
        let preview = responsive(move |bounds| {
            let room = (bounds.width - space::LG * 2.0).max(100.0);
            let width = match zoom {
                Zoom::PageWidth => room,
                Zoom::WholePage => room.min((bounds.height - space::LG * 2.0).max(100.0) * paper_width / paper_height),
                Zoom::Scale(scale) => paper_width * scale,
            };
            let list = pages.iter().fold(Column::new().spacing(space::LG).align_x(Alignment::Center), |list, page| {
                list.push(container(image(page.clone()).width(width)).style(style::page))
            });
            scrollable(container(list).padding(space::LG).center_x(Length::Fill))
                .style(style::scrollbar)
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::default(),
                    horizontal: scrollable::Scrollbar::default(),
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        });
        let ground = container(preview).width(Length::Fill).height(Length::Fill).style(style::preview_ground);
        if state.pages.is_empty() { container(gap()).width(Length::Fill).into() } else { ground.into() }
    }
}

/// One step of the margins: 5 mm, or a quarter inch.
fn margin_step(paper: Paper) -> f32 {
    if paper.is_metric() { 5.0 * 72.0 / 25.4 } else { 18.0 }
}

/// Rounds a margin to whole steps.
fn on_step(points: f32, step: f32) -> f32 {
    (points / step).round() * step
}

fn margin_text(points: f32, paper: Paper) -> String {
    if paper.is_metric() {
        format!("{} mm", (points * 25.4 / 72.0 / 5.0).round() * 5.0)
    } else {
        let inches = (points / 72.0 * 4.0).round() / 4.0;
        format!("{inches} in")
    }
}
