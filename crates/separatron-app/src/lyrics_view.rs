//! The lyrics of a song with each chord above the word sung when it starts: the line being sung is bright
//! and stays a third of the way down, a click on a line plays from it. Under them, a small player and the
//! chords. And the chord bar under the tracks. Port of the Mac app's `LyricsView`, `LyricsBar`,
//! `MiniPlayer` and the status part of `ChordLane`.

use crate::chord_lane::{self, ChordLane};
use crate::chord_picker::PickerMessage;
use crate::i18n::t;
use crate::icons;
use crate::mixer::{HEADER_WIDTH, MixerMessage};
use crate::song_list::unavailable;
use crate::style::{self, size, space};
use crate::{App, Message};
use iced::widget::{
    Column, Row, Space, button, canvas, center, column, container, mouse_area, opaque, progress_bar, row, rule,
    scrollable, stack, text,
};
use iced::{Alignment, Element, Font, Length};
use separatron_core::{
    ChordDiagramStrip, ChordRules, ChordSpan, GuitarChord, GuitarChordLibrary, KeyRules, LyricRow, LyricsFile,
    LyricsLayout, SongFolder, SongGuitarChords, text as letters,
};
use separatron_engine::queue::Analysis;
use separatron_library::Song;
use std::sync::Arc;
use uuid::Uuid;

/// The scrollable of the lyrics, for following the line sung.
pub const LYRICS_SCROLL: &str = "lyrics";
const WORD_SIZE: f32 = 28.0;
const CHORD_SIZE: f32 = 18.0;
const LYRICS_WIDTH: f32 = 900.0;
/// Where the bar's Tracks button starts: the bar's padding.
const TRACKS_BUTTON_LEFT: f32 = space::LG;

/// Tracks, lyrics, or the chord grid, on the song's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetailMode {
    #[default]
    Tracks,
    Lyrics,
    Grid,
}

/// The chords and lyrics of the selected song, read from its folder.
#[derive(Default)]
pub struct SongTexts {
    /// The song, and the queue's versions of the files when they were read.
    key: Option<(Uuid, u64, u64, i32, bool, u64)>,
    /// The key the song was recorded in, guessed from its chords.
    pub recorded_key: Option<(i32, bool)>,
    /// `None` when the song has no chords file. In the song's key as played; with a capo, the shapes.
    pub chords: Option<Arc<Vec<ChordSpan>>>,
    pub label_widths: Arc<Vec<f64>>,
    /// The chords with a name, for the chord diagrams.
    pub diagram_chords: Arc<Vec<ChordSpan>>,
    /// The guitar position each of them shows.
    pub diagram_shapes: Arc<Vec<Option<GuitarChord>>>,
    /// The positions chosen in the song.
    pub guitar: SongGuitarChords,
    pub lyrics: Option<LyricsFile>,
    pub rows: Vec<LyricRow>,
    /// Where each row starts, estimated, in points from the top of the lyrics.
    tops: Vec<f32>,
    height: f32,
}

impl SongTexts {
    /// Reads the files again when the song changed, the queue wrote new ones, the key or the capo moved, or the
    /// person's own guitar positions changed (`versions.2`). While the chords are found again, the lyrics
    /// show none.
    pub fn refresh(
        &mut self,
        song: Option<Uuid>,
        folder: Option<SongFolder>,
        versions: (u64, u64, u64),
        offset: i32,
        finding_chords: bool,
        guitar_library: &GuitarChordLibrary,
    ) -> bool {
        let key = song.map(|id| (id, versions.0, versions.1, offset, finding_chords, versions.2));
        if key == self.key {
            return false;
        }
        self.key = key;
        let Some(folder) = folder else {
            *self = Self::default();
            return true;
        };
        let recorded = ChordRules::load(&folder.chords()).map(|spans| ChordRules::clean(&spans, ChordRules::SHORTEST));
        self.recorded_key = recorded.as_deref().and_then(KeyRules::key);
        let chords = recorded.map(|spans| ChordRules::shapes(&spans, offset));
        self.label_widths = Arc::new(
            chords.iter().flatten().map(|span| chord_lane::label_width(&span.name().unwrap_or_default())).collect(),
        );
        self.lyrics = LyricsFile::load(&folder.lyrics());
        self.rows = LyricsLayout::rows(
            self.lyrics.as_ref().map_or(&[][..], |file| &file.lines),
            chords.as_deref().filter(|_| !finding_chords).unwrap_or(&[]),
        );
        self.diagram_chords = Arc::new(chords.as_deref().map(ChordDiagramStrip::chords).unwrap_or_default());
        self.guitar = SongGuitarChords::load(&folder.guitar());
        self.diagram_shapes =
            Arc::new(self.diagram_chords.iter().map(|span| guitar_library.shape(&span.chord, &self.guitar)).collect());
        self.chords = chords.map(Arc::new);
        self.estimate();
        true
    }

    /// Row heights, as the view lays them out at full width.
    fn estimate(&mut self) {
        let per_line = (LYRICS_WIDTH - 2.0 * space::SECTION) / (WORD_SIZE * 0.55);
        let mut y = space::SECTION;
        self.tops.clear();
        for row in &self.rows {
            self.tops.push(y);
            let height = match row {
                LyricRow::Blank => space::LG,
                LyricRow::Chords(_) => CHORD_SIZE * 1.4,
                LyricRow::Line { cells, trailing, .. } => {
                    let chars: usize = cells.iter().map(|cell| letters::char_count(&cell.text) + 1).sum();
                    let wraps = (chars as f32 / per_line).ceil().max(1.0);
                    let chorded = !trailing.is_empty() || cells.iter().any(|cell| cell.chord.is_some());
                    wraps * (WORD_SIZE * 1.3 + if chorded { CHORD_SIZE * 1.3 } else { 0.0 })
                }
            };
            y += height + space::XL;
        }
        self.height = y + space::SECTION;
    }

    /// The row of the line sung at `position`.
    pub fn current_row(&self, position: f64) -> Option<usize> {
        let lines = &self.lyrics.as_ref()?.lines;
        let line = LyricsLayout::line_index(position, lines)?;
        self.rows.iter().position(|row| matches!(row, LyricRow::Line { index, .. } if *index == line))
    }

    /// Lines before the first sung one, which the editor leaves out.
    fn leading_blanks(&self) -> usize {
        self.lyrics.as_ref().map_or(0, |file| file.lines.iter().take_while(|line| line.words.is_empty()).count())
    }

    /// The first sung line at the top of the view, scrolled `offset` down, counted from the first sung
    /// line as in the editor.
    pub fn line_at(&self, offset: f32, viewport: (f32, f32)) -> Option<usize> {
        let ratio = if self.height > 0.0 { viewport.1 / self.height } else { 1.0 };
        let blanks = self.leading_blanks();
        self.rows.iter().zip(&self.tops).find_map(|(row, top)| match row {
            LyricRow::Line { index, .. } if top * ratio >= offset - 1.0 => Some(index.saturating_sub(blanks)),
            _ => None,
        })
    }

    /// How far to scroll so a line, counted as in the editor, is at the top.
    pub fn offset_of_line(&self, line: usize, viewport: (f32, f32)) -> Option<f32> {
        let ratio = if self.height > 0.0 { viewport.1 / self.height } else { 1.0 };
        let line = line + self.leading_blanks();
        let row = self.rows.iter().position(|row| matches!(row, LyricRow::Line { index, .. } if *index >= line))?;
        Some((self.tops.get(row)? * ratio - space::SM).max(0.0))
    }

    /// How far to scroll so a row sits a third of the way down.
    pub fn offset_for(&self, row: usize, viewport: Option<(f32, f32)>) -> f32 {
        let top = self.tops.get(row).copied().unwrap_or(0.0);
        let (visible, content) = viewport.unwrap_or((500.0, self.height));
        let ratio = if self.height > 0.0 { content / self.height } else { 1.0 };
        (top * ratio - visible * 0.3).max(0.0)
    }
}

impl App {
    /// The lyrics page of a separated song.
    pub(crate) fn lyrics_page<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let body: Element<'a, Message> = match &self.texts.lyrics {
            _ if self.is_editing(song.id) => match &self.editing {
                Some(editing) => self.lyrics_editor(editing),
                None => Space::new().into(),
            },
            // Found again: the old lyrics go away while the new ones are found.
            _ if self.snapshot.is_finding_lyrics(song.id) => {
                let running = self.snapshot.is_running(Analysis::Lyrics, song.id);
                let label = if running && !self.snapshot.lyrics_stage.is_empty() {
                    crate::i18n::t_str(&self.snapshot.lyrics_stage)
                } else {
                    t("Waiting to find the lyrics…").to_owned()
                };
                let fraction = self.snapshot.analysis_progress.filter(|_| running);
                center(container(analysis_progress(label, fraction, Length::Fill)).max_width(400)).into()
            }
            Some(lyrics) if !self.texts.rows.is_empty() => self.lyrics_content(lyrics),
            lyrics => {
                if let Some(error) = self.snapshot.lyrics_errors.get(&song.id) {
                    unavailable(t("Lyrics Not Found"), error, Some((t("Try Again"), Message::FindLyrics(song.id))))
                } else if lyrics.is_none() {
                    unavailable(
                        t("No Lyrics"),
                        t("Find the lyrics in the vocals of this song."),
                        Some((t("Find Lyrics"), Message::FindLyrics(song.id))),
                    )
                } else {
                    unavailable(
                        t("No Lyrics"),
                        t("No singing was heard in this song."),
                        Some((t("Try Again"), Message::FindLyrics(song.id))),
                    )
                }
            }
        };
        self.with_bar(song, container(body).height(Length::Fill).into())
    }

    /// The lyrics or the chord grid between the player at the top, as over the tracks, and the bar of the
    /// track controls at the bottom, which open over them.
    pub(crate) fn with_bar<'a>(&'a self, song: &'a Song, body: Element<'a, Message>) -> Element<'a, Message> {
        let page = column![
            self.mixer.transport_bar(false).map(Message::Mixer),
            rule::horizontal(1),
            body,
            rule::horizontal(1),
            self.lyrics_bar(song)
        ];
        if !(self.show_track_controls && self.mixer.has_tracks()) {
            return page.into();
        }
        // The track controls open over the lyrics, above the bar's Tracks button; a click elsewhere closes them.
        let close =
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::ToggleTrackControls);
        let popover = container(opaque(
            container(self.mixer.track_controls().map(Message::Mixer)).padding(space::MD).style(style::popover),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(
            iced::Padding::default().left(TRACKS_BUTTON_LEFT).bottom(chord_lane::HEIGHT + 2.0 * space::SM + space::XS),
        );
        stack![page, opaque(close), popover].into()
    }

    fn lyrics_content<'a>(&'a self, lyrics: &'a LyricsFile) -> Element<'a, Message> {
        let position = self.mixer.position();
        let current = LyricsLayout::line_index(position, &lyrics.lines);
        let rows = self.texts.rows.iter().fold(Column::new().spacing(space::XL), |column, row| {
            column.push(lyric_row(row, lyrics, current, position))
        });
        scrollable(container(container(rows).max_width(LYRICS_WIDTH)).padding(space::SECTION).center_x(Length::Fill))
            .style(style::scrollbar)
            .id(LYRICS_SCROLL)
            .on_scroll(Message::LyricsScrolled)
            .height(Length::Fill)
            .into()
    }

    /// Under the lyrics: the button of the track controls, and the chords.
    fn lyrics_bar<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let enabled = self.mixer.has_tracks();
        let player = container(icons::toggle_at(
            icons::SLIDERS,
            t("Turn the tracks on or off and set their volume (Ctrl/⌘ T)"),
            icons::TipPosition::Top,
            self.show_track_controls,
            enabled.then_some(Message::ToggleTrackControls),
        ))
        .center_y(chord_lane::HEIGHT);
        let mut bar = row![player].spacing(space::LG).align_y(Alignment::Center);
        if self.show_chords {
            bar = bar
                .push(container(rule::vertical(1)).height(chord_lane::HEIGHT))
                .push(self.chords_or_status(song, None));
        }
        container(bar).padding([space::SM, space::LG]).width(Length::Fill).style(style::bar).into()
    }

    /// The bar under the tracks, its boxes lined up with the waveforms when they can be read.
    pub(crate) fn chord_bar<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        // The lanes start after the padding of the list, of a row, the header, and the gap after it.
        let left = space::XS + HEADER_WIDTH + space::MD;
        container(self.chords_or_status(song, Some(left)))
            .padding([space::SM, space::LG])
            .width(Length::Fill)
            .style(style::bar)
            .into()
    }

    fn chords_or_status<'a>(&'a self, song: &'a Song, aligned_left: Option<f32>) -> Element<'a, Message> {
        // Found again: the old chords go away while the new ones are found.
        if self.snapshot.is_finding_chords(song.id) {
            let running = self.snapshot.is_running(Analysis::Chords, song.id);
            let label = if running { t("Finding the chords…") } else { t("Waiting to find the chords…") };
            let fraction = self.snapshot.analysis_progress.filter(|_| running);
            return container(analysis_progress(label.to_owned(), fraction, Length::Fixed(240.0)))
                .height(chord_lane::HEIGHT)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .clip(true)
                .into();
        }
        if let Some(spans) = self.texts.chords.as_ref().filter(|spans| !spans.is_empty()) {
            let lane = ChordLaneView {
                spans: Arc::clone(spans),
                label_widths: Arc::clone(&self.texts.label_widths),
                aligned_left,
                app: self,
            };
            return iced::widget::responsive(move |size| lane.view(size.width)).height(chord_lane::HEIGHT).into();
        }
        let status: Element<'a, Message> = if let Some(error) = self.snapshot.chord_errors.get(&song.id) {
            row![
                text(format!("⚠ {}", crate::i18n::t_str(error)))
                    .style(style::secondary_text)
                    .wrapping(text::Wrapping::None),
                small(t("Try Again"), Message::FindChords(song.id)),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .into()
        } else if self.texts.chords.is_some() {
            text(t("No chords found in this song.")).style(style::secondary_text).into()
        } else {
            small(t("Find Chords"), Message::FindChords(song.id))
        };
        container(status).height(chord_lane::HEIGHT).align_y(Alignment::Center).width(Length::Fill).clip(true).into()
    }
}

/// What finding the chords or the lyrics is doing: the stage, then how far it is, as a bar and in percent,
/// once the worker says (`None` while it waits or starts).
pub(crate) fn analysis_progress<'a, M: 'a>(label: String, fraction: Option<f64>, bar: Length) -> Element<'a, M> {
    let label = text(label).size(size::CALLOUT).style(style::secondary_text).wrapping(text::Wrapping::None);
    let Some(fraction) = fraction else { return label.into() };
    let fraction = fraction.clamp(0.0, 1.0) as f32;
    let percent = text(format!("{:.0} %", fraction * 100.0)).size(size::CALLOUT).style(style::secondary_text);
    if bar == Length::Fill {
        column![row![label.width(Length::Fill), percent], progress_bar(0.0..=1.0, fraction).girth(8)]
            .spacing(space::XS)
            .into()
    } else {
        row![label, progress_bar(0.0..=1.0, fraction).length(bar).girth(6), percent]
            .spacing(space::MD)
            .align_y(Alignment::Center)
            .into()
    }
}

/// What a responsive chord lane needs to build its canvas at the width it gets.
struct ChordLaneView<'a> {
    spans: Arc<Vec<ChordSpan>>,
    label_widths: Arc<Vec<f64>>,
    aligned_left: Option<f32>,
    app: &'a App,
}

impl ChordLaneView<'_> {
    fn view(&self, width: f32) -> Element<'static, Message> {
        let mixer = &self.app.mixer;
        // The waveforms end where the lane ends, less the padding of a row.
        let aligned = self.aligned_left.map(|left| (left, (width - left - space::XS).max(0.0)));
        canvas(ChordLane {
            spans: Arc::clone(&self.spans),
            label_widths: Arc::clone(&self.label_widths),
            window: mixer.timeline(),
            duration: mixer.duration(),
            position: mixer.position(),
            has_tracks: mixer.has_tracks(),
            aligned,
            on_seek: |time| Message::Mixer(MixerMessage::SeekTo(time)),
            on_change: |index| Message::Picker(PickerMessage::Open(Some(index))),
        })
        .width(Length::Fill)
        .height(chord_lane::HEIGHT)
        .into()
    }
}

fn small(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(size::CALLOUT))
        .style(style::secondary_button)
        .padding([2.0, space::SM])
        .on_press(message)
        .into()
}

fn semibold() -> Font {
    style::semibold()
}

fn chord_text(name: String) -> iced::widget::Text<'static> {
    text(name)
        .size(CHORD_SIZE)
        .font(semibold())
        .style(|theme: &iced::Theme| text::Style { color: Some(chord_lane::chord_color(theme)) })
}

/// One row of the lyrics: a line with its chords, the chords before the first line, or a space.
fn lyric_row<'a>(
    row: &'a LyricRow,
    lyrics: &'a LyricsFile,
    current: Option<usize>,
    position: f64,
) -> Element<'a, Message> {
    match row {
        LyricRow::Blank => Space::new().height(space::LG).into(),
        LyricRow::Chords(spans) => {
            let names = spans.iter().fold(Row::new().spacing(space::LG), |names, span| {
                names.push(chord_text(span.name().unwrap_or_default()))
            });
            let start = spans.first().map_or(0.0, |span| span.start);
            mouse_area(names.wrap().vertical_spacing(space::SM))
                .on_press(Message::Mixer(MixerMessage::SeekTo(start)))
                .interaction(iced::mouse::Interaction::Pointer)
                .into()
        }
        LyricRow::Line { index, cells, trailing } => {
            let line = &lyrics.lines[*index];
            let is_current = current == Some(*index);
            let sung = if is_current { LyricsLayout::words_sung(position, line) } else { 0 };
            let chorded = !trailing.is_empty() || cells.iter().any(|cell| cell.chord.is_some());
            let mut words = Row::new().spacing(space::SM).align_y(Alignment::End);
            for (number, cell) in cells.iter().enumerate() {
                let shade = if !is_current {
                    0.35
                } else if number < sung {
                    1.0
                } else {
                    0.6
                };
                let word = text(cell.text.as_str()).size(WORD_SIZE).font(crate::style::medium()).style(
                    move |theme: &iced::Theme| text::Style { color: Some(theme.palette().text.scale_alpha(shade)) },
                );
                let mut cell_column = Column::new();
                if chorded {
                    // Over the letter it starts on.
                    let lead = cell.letter as f32 * WORD_SIZE * 0.5;
                    cell_column = cell_column.push(
                        container(chord_text(cell.chord.clone().unwrap_or_else(|| " ".to_owned())))
                            .padding(iced::Padding::default().left(lead)),
                    );
                }
                words = words.push(cell_column.push(word));
            }
            // Chords played after the line, before the next one, after its last word.
            for (number, span) in trailing.iter().enumerate() {
                let gap = if number == 0 { space::MD } else { space::LG - space::SM };
                words = words.push(
                    container(column![chord_text(span.name().unwrap_or_default()), text(" ").size(WORD_SIZE)])
                        .padding(iced::Padding::default().left(gap)),
                );
            }
            mouse_area(words.wrap().vertical_spacing(space::SM))
                .on_press(Message::Mixer(MixerMessage::SeekTo((line.start - 0.3).max(0.0))))
                .interaction(iced::mouse::Interaction::Pointer)
                .into()
        }
    }
}
