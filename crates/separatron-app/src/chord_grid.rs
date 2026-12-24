//! The chords of a song in a grid, as on Chordify (View > Chord Grid, Ctrl+3): a cell per beat, a bar
//! line between bars, four bars in a row, each section from a new row under its colored label. A chord is
//! written where it starts. The beat playing is filled with the accent and its row stays in view. A click
//! goes to a beat, a drag over beats loops them, a double click changes the chord. A right click on a bar
//! splits, changes, renames, or merges a section; a click on a section's label opens its panel, a drag moves
//! its start; Ctrl+Z and Ctrl+Shift+Z undo and redo. Port of the Mac app's `ChordGridView`; the rules
//! are `core::chord_grid` and `core::sections`.

use crate::chord_picker::PickerMessage;
use crate::dialogs::Dialog;
use crate::i18n::t;
use crate::lyrics_view::analysis_progress;
use crate::mixer::MixerMessage;
use crate::song_list::unavailable;
use crate::style::{self, radius, size, space};
use crate::{App, Message};
use iced::mouse;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Program};
use iced::widget::{Column, button, center, column, container, mouse_area, opaque, rule, scrollable, stack, text};
use iced::{Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme, Vector};
use separatron_core::{
    Beat, ChordGridBar, ChordGridGeometry, ChordGridMetrics, ChordGridRules, ChordSpan, LoopRegion, LyricLine,
    SectionKind, SectionRules, SongFolder, SongSection,
};
use separatron_engine::queue::Analysis;
use separatron_library::Song;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The grid's scrollable, for following the row playing.
pub const GRID_SCROLL: &str = "chord-grid";
pub const METRICS: ChordGridMetrics = ChordGridMetrics {
    label_width: 24.0,
    label_gap: 4.0,
    cell_gap: 4.0,
    bar_gap: 12.0,
    row_height: 48.0,
    row_gap: 4.0,
    block_gap: 16.0,
    min_cell: 40.0,
};
/// Wider than this, the grid stays this wide, in the middle.
const MAX_WIDTH: f32 = 1200.0;
const BAR_LINE: f32 = 4.0;
const CHORD_SIZE: f32 = 22.0;
/// The smallest a long chord name gets to fit its cell.
const MIN_CHORD_SIZE: f32 = 13.0;
/// The smallest a section's title gets in a short label.
const MIN_LABEL_SIZE: f32 = 10.0;
/// About how wide a letter of Inter is, in its size.
const TEXT_WIDTH: f32 = 0.6;
/// Two clicks on the same beat closer than this are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// A press that moves this far is a drag (a loop), not a click.
const DRAG_DISTANCE: f32 = 6.0;
const MENU_WIDTH: f32 = 240.0;
/// The most section changes kept to undo.
const UNDO_DEPTH: usize = 50;

/// The chord grid of the selected song: its beats (the metronome's), bars, and sections, the ones the
/// person set or else the ones guessed from the lyrics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridData {
    pub beats: Vec<Beat>,
    pub meter: usize,
    pub bars: Vec<ChordGridBar>,
    /// False without chords.json.
    pub has_chords: bool,
    pub sections: Vec<SongSection>,
    pub titles: Vec<String>,
    /// The sections are the person's (`sections.json`), not guessed.
    pub saved: bool,
}

/// The section menu, open on a bar: at the mouse (a right click), or in the middle (the Song menu); or a
/// section's panel, from a click on its label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionMenu {
    pub bar: usize,
    pub at: Option<Point>,
    /// The section whose label was clicked: its panel, not the bar's menu.
    pub panel: Option<usize>,
    /// The beat right-clicked, for its chord's items.
    pub beat: Option<usize>,
}

/// The sections before a change: the person's, or `None` for the guessed ones.
type SectionsState = Option<Vec<SongSection>>;

/// What the grid was made from: the song, its chords' and lyrics' versions, the key and the capo (`Song::chord_offset`), the sections' version, the
/// beats' count, and the first and last beats' times (their bits).
type GridKey = (Uuid, u64, u64, i32, u64, usize, u64, u64);
/// The grid laid out, with the song's key and the width (its bits) it is for.
type CachedGeometry = (Option<GridKey>, u32, Arc<ChordGridGeometry>);

#[derive(Default)]
pub struct GridState {
    key: Option<GridKey>,
    pub data: Arc<GridData>,
    /// Cached `ChordGridGeometry` keyed by `(GridKey, width_bits)` so 30 Hz ticks don't rebuild the grid.
    cached_geometry: std::sync::Mutex<Option<CachedGeometry>>,
    pub menu: Option<SectionMenu>,
    /// Changes when the sections are saved or guessed again, so they are read again.
    sections_version: u64,
    /// The scrolled offset and the visible height of the grid, once scrolled.
    viewport: Option<(f32, f32)>,
    /// The row last scrolled to, by its top.
    followed: Option<u32>,
    /// The window's size, for the grid's width outside of its view.
    pub window: Option<Size>,
    /// The section panel's name, as typed.
    pub panel_name: String,
    /// Section changes to undo and redo, for the song they were made on.
    undo: Vec<SectionsState>,
    redo: Vec<SectionsState>,
}

#[derive(Debug, Clone)]
pub enum GridMessage {
    Seek(f64),
    Loop(f64, f64),
    /// A double click on a beat, or Change Chord… or Add Chord… in its menu: the chord written there changed,
    /// or one added.
    ChordAt(usize),
    /// Remove Chord: the chord written on this beat goes.
    RemoveChord(usize),
    OpenMenu(SectionMenu),
    /// Song > Sections…: the menu on the bar playing.
    OpenMenuHere,
    CloseMenu,
    /// Split Section Here: a section from this bar.
    Split(usize),
    /// Split at Bar Playing.
    SplitHere,
    Change(usize, SectionKind),
    Rename(usize),
    RenameEdited(String),
    ConfirmRename,
    /// The name typed in a section's panel, then saved.
    PanelName(String),
    SavePanelName,
    MergeWithPrevious(usize),
    MergeWithNext(usize),
    /// A section's label dragged: it starts on this bar.
    Move(usize, usize),
    /// Guess Sections Again…: asks first when the sections were changed.
    RequestGuessAgain,
    GuessAgain,
    Undo,
    Redo,
    Scrolled(iced::widget::scrollable::Viewport),
}

impl GridState {
    /// Makes the grid again when the song, its chords, lyrics, key, capo, sections, or beats changed.
    #[allow(clippy::too_many_arguments)]
    pub fn refresh(
        &mut self,
        song: Option<Uuid>,
        folder: Option<&SongFolder>,
        versions: (u64, u64),
        offset: i32,
        chords: Option<&[ChordSpan]>,
        lines: &[LyricLine],
        beats: &[Beat],
    ) {
        let key = song.map(|id| {
            (
                id,
                versions.0,
                versions.1,
                offset,
                self.sections_version,
                beats.len(),
                beats.first().map_or(0, |beat| beat.time.to_bits()),
                beats.last().map_or(0, |beat| beat.time.to_bits()),
            )
        });
        if key == self.key {
            return;
        }
        if key.map(|key| key.0) != self.key.map(|key| key.0) {
            self.menu = None;
            self.followed = None;
            self.undo.clear();
            self.redo.clear();
        }
        self.key = key;
        let Some(folder) = folder else {
            self.data = Arc::default();
            return;
        };
        let meter = ChordGridRules::meter(beats);
        let bars = ChordGridRules::bars(beats, chords.unwrap_or(&[]), meter);
        let saved = SectionRules::load(&folder.sections());
        let sections = saved.clone().unwrap_or_else(|| SectionRules::guess(lines, &bars));
        let titles = SectionRules::titles_with(&sections, |kind| t(kind.title()).to_owned());
        self.data = Arc::new(GridData {
            beats: beats.to_vec(),
            meter,
            bars,
            has_chords: chords.is_some(),
            sections,
            titles,
            saved: saved.is_some(),
        });
    }

    /// The grid's width in a detail page this wide.
    fn width_in(detail: f32) -> f32 {
        (detail - 2.0 * space::SECTION).clamp(1.0, MAX_WIDTH)
    }

    fn geometry(data: &GridData, width: f32) -> ChordGridGeometry {
        let width = f64::from(width);
        let per_row = ChordGridRules::bars_per_row(width, data.meter, &METRICS);
        let blocks = ChordGridRules::blocks(&data.bars, &data.sections, per_row);
        ChordGridGeometry::new(&data.bars, &blocks, data.meter, per_row, width, &METRICS)
    }

    fn geometry_cached(&self, width: f32) -> Arc<ChordGridGeometry> {
        let bits = width.to_bits();
        let mut guard = self.cached_geometry.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((key, cached_bits, geom)) = guard.as_ref()
            && *key == self.key
            && *cached_bits == bits
        {
            return Arc::clone(geom);
        }
        let built = Arc::new(Self::geometry(&self.data, width));
        *guard = Some((self.key, bits, Arc::clone(&built)));
        built
    }

    /// Where to scroll so the row playing is in view, a third of the way down; `None` while it is.
    pub fn follow(&mut self, position: f64, detail_width: Option<f32>) -> Option<f32> {
        let beat = ChordGridRules::beat_at(position, &self.data.beats)?;
        let geometry = self.geometry_cached(Self::width_in(detail_width?));
        let top = geometry.cells.get(&beat)?.y as f32 + space::XL;
        if self.followed == Some(top.to_bits()) {
            return None;
        }
        self.followed = Some(top.to_bits());
        let row = METRICS.row_height as f32;
        if let Some((offset, height)) = self.viewport
            && top >= offset
            && top + 2.0 * row <= offset + height
        {
            return None;
        }
        let height = self.viewport.map_or(500.0, |viewport| viewport.1);
        Some((top - height * 0.3).max(0.0))
    }
}

impl App {
    /// The detail page's width: the window less the columns beside it.
    pub(crate) fn detail_width(&self) -> Option<f32> {
        let window = self.grid.window?;
        let mut width = window.width - style::width::SONG_LIST - 1.0;
        if self.show_sidebar {
            width -= style::width::SIDEBAR + 1.0;
        }
        if self.show_inspector {
            width -= style::width::INSPECTOR + 1.0;
        }
        Some(width)
    }

    /// The chord grid page of a separated song: the player on top, the grid, the chord diagrams, and the
    /// bar of the track controls.
    pub(crate) fn grid_page<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let data = &self.grid.data;
        let body: Element<'a, Message> = if self.snapshot.is_finding_chords(song.id) {
            let running = self.snapshot.is_running(Analysis::Chords, song.id);
            let label = if running { t("Finding the chords…") } else { t("Waiting to find the chords…") };
            let fraction = self.snapshot.analysis_progress.filter(|_| running);
            center(container(analysis_progress(label.to_owned(), fraction, Length::Fill)).max_width(400)).into()
        } else if self.snapshot.is_finding_tempo(song.id) {
            let running = self.snapshot.is_running(Analysis::Tempo, song.id);
            let fraction = self.snapshot.analysis_progress.filter(|_| running);
            center(
                container(analysis_progress(t("Finding the tempo…").to_owned(), fraction, Length::Fill)).max_width(400),
            )
            .into()
        } else if let Some(error) = self.snapshot.chord_errors.get(&song.id) {
            unavailable(t("Chords Not Found"), error, Some((t("Try Again"), Message::FindChords(song.id))))
        } else if data.beats.is_empty() {
            let error = self.snapshot.tempo_errors.get(&song.id).map(String::as_str);
            unavailable(
                t("No Beats"),
                error.unwrap_or(t("Find the beats of this song to see its chords in a grid.")),
                self.mixer.can_find_tempo().then_some((t("Find Tempo"), Message::Mixer(MixerMessage::FindTempo))),
            )
        } else if !data.has_chords {
            unavailable(
                t("No Chords"),
                t("Find the chords of this song to see them in a grid."),
                Some((t("Find Chords"), Message::FindChords(song.id))),
            )
        } else {
            self.grid_content()
        };
        let mut middle = column![container(body).height(Length::Fill)];
        middle = middle.push(self.chord_diagrams(song));
        self.with_bar(song, middle.into())
    }

    fn grid_content(&self) -> Element<'_, Message> {
        let data = Arc::clone(&self.grid.data);
        let position = self.mixer.position();
        let playing = ChordGridRules::beat_at(position, &data.beats);
        let shown_loop = self.mixer.loop_region().filter(|_| self.mixer.is_looping());
        let duration = self.mixer.duration();
        let can_change = self.can_change_sections();
        iced::widget::responsive(move |available| {
            let width = GridState::width_in(available.width);
            let geometry = Arc::new(GridState::geometry(&data, width));
            let height = geometry.height as f32;
            let grid = canvas::Canvas::new(GridCanvas {
                can_change,
                data: Arc::clone(&data),
                geometry,
                playing,
                shown_loop,
                duration,
            })
            .width(width)
            .height(height);
            scrollable(container(grid).padding([space::XL, space::SECTION]).center_x(Length::Fill))
                .style(style::scrollbar)
                .id(GRID_SCROLL)
                .on_scroll(|viewport| Message::Grid(GridMessage::Scrolled(viewport)))
                .height(Length::Fill)
                .into()
        })
        .into()
    }

    pub(crate) fn handle_grid(&mut self, message: GridMessage) -> iced::Task<Message> {
        let data = Arc::clone(&self.grid.data);
        let song = self.selected_song().map(|song| (song.id, self.library.folder(song.id)));
        match message {
            GridMessage::Seek(time) => {
                return self.handle(Message::Mixer(MixerMessage::SeekTo(time)));
            }
            GridMessage::Loop(start, end) => {
                return self.handle(Message::Mixer(MixerMessage::SetLoop(start, end)));
            }
            GridMessage::ChordAt(beat) => {
                self.grid.menu = None;
                let Some(time) = data.beats.get(beat).map(|beat| beat.time) else { return iced::Task::none() };
                let written = self.chord_written_on(beat);
                let index = written.as_ref().and_then(|span| {
                    self.texts.diagram_chords.iter().position(|shown| (shown.start - span.start).abs() < 1e-6)
                });
                let message = match index {
                    Some(index) => PickerMessage::Open(Some(index)),
                    None => {
                        let length = data.beats.get(beat + 1).map_or(1.0, |next| next.time - time);
                        PickerMessage::Add { at: written.map_or(time, |span| span.start), length }
                    }
                };
                return self.handle(Message::Picker(message));
            }
            GridMessage::RemoveChord(beat) => {
                self.grid.menu = None;
                if let Some(span) = self.chord_written_on(beat) {
                    self.remove_chord(span.start);
                }
            }
            GridMessage::OpenMenu(menu) => {
                if let Some(index) = menu.panel {
                    self.grid.panel_name =
                        data.sections.get(index).and_then(|section| section.name.clone()).unwrap_or_default();
                }
                self.grid.menu = self.can_change_sections().then_some(menu);
            }
            GridMessage::OpenMenuHere => {
                self.grid.menu = ChordGridRules::bar_at(self.mixer.position(), &data.bars)
                    .filter(|_| self.can_change_sections())
                    .map(|bar| SectionMenu { bar, at: None, panel: None, beat: None });
            }
            GridMessage::CloseMenu => self.close_section_menu(),
            GridMessage::Split(bar) => {
                self.grid.menu = None;
                self.save_sections(SectionRules::splitting(bar, &data.sections, &data.bars));
            }
            GridMessage::SplitHere => {
                self.grid.menu = None;
                if let Some(bar) = self.bar_playing() {
                    self.save_sections(SectionRules::splitting(bar, &data.sections, &data.bars));
                }
            }
            GridMessage::Change(index, kind) => {
                // In a panel, the kind changes and the panel stays.
                if self.grid.menu.is_none_or(|menu| menu.panel.is_none()) {
                    self.grid.menu = None;
                }
                self.save_sections(SectionRules::changing(index, kind, &data.sections));
            }
            GridMessage::PanelName(name) => self.grid.panel_name = name,
            GridMessage::SavePanelName => {
                self.save_panel_name();
                self.grid.menu = None;
            }
            GridMessage::MergeWithPrevious(index) => {
                self.grid.menu = None;
                self.save_sections(SectionRules::merging_with_previous(index, &data.sections));
            }
            GridMessage::MergeWithNext(index) => {
                self.grid.menu = None;
                self.save_sections(SectionRules::merging_with_next(index, &data.sections));
            }
            GridMessage::Move(index, bar) => {
                self.save_sections(SectionRules::moving(index, bar, &data.sections, &data.bars));
            }
            GridMessage::Rename(index) => {
                self.grid.menu = None;
                if let (Some((id, _)), Some(title)) = (song, data.titles.get(index)) {
                    self.dialog = Some(Dialog::RenameSection { song: id, index, name: title.clone() });
                }
            }
            GridMessage::RenameEdited(name) => {
                if let Some(Dialog::RenameSection { name: draft, .. }) = self.dialog.as_mut() {
                    *draft = name;
                }
            }
            GridMessage::ConfirmRename => {
                if let Some(Dialog::RenameSection { song: id, index, name }) = self.dialog.take()
                    && song.as_ref().is_some_and(|(selected, _)| *selected == id)
                {
                    self.save_sections(SectionRules::renaming(index, &name, &data.sections));
                }
            }
            GridMessage::RequestGuessAgain => {
                self.grid.menu = None;
                match song {
                    Some((id, _)) if data.saved => self.dialog = Some(Dialog::GuessSections(id)),
                    _ => return self.handle_grid(GridMessage::GuessAgain),
                }
            }
            GridMessage::GuessAgain => {
                self.grid.menu = None;
                if let Some(Dialog::GuessSections(id)) = self.dialog {
                    self.dialog = None;
                    if song.as_ref().is_none_or(|(selected, _)| *selected != id) {
                        return iced::Task::none();
                    }
                }
                if song.is_some() && data.saved {
                    let before = self.sections_state();
                    self.grid.undo.push(before);
                    self.grid.redo.clear();
                    self.apply_sections(None);
                }
            }
            GridMessage::Undo => {
                if let Some(state) = self.grid.undo.pop() {
                    let now = self.sections_state();
                    self.grid.redo.push(now);
                    self.apply_sections(state);
                }
            }
            GridMessage::Redo => {
                if let Some(state) = self.grid.redo.pop() {
                    let now = self.sections_state();
                    self.grid.undo.push(now);
                    self.apply_sections(state);
                }
            }
            GridMessage::Scrolled(viewport) => {
                self.grid.viewport = Some((viewport.absolute_offset().y, viewport.bounds().height));
            }
        }
        iced::Task::none()
    }

    /// Keeps the row playing in view.
    pub(crate) fn follow_grid(&mut self) -> iced::Task<Message> {
        let width = self.detail_width();
        match self.grid.follow(self.mixer.position(), width) {
            Some(y) => iced::widget::operation::scroll_to(
                GRID_SCROLL,
                iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(y) },
            ),
            None => iced::Task::none(),
        }
    }

    /// The sections can change: the grid shown, with its bars, not while lyrics are edited.
    pub(crate) fn can_change_sections(&self) -> bool {
        self.detail_mode == crate::DetailMode::Grid
            && self.editing.is_none()
            && self.selected_song().is_some_and(|song| song.state == separatron_core::SeparationState::Separated)
            && !self.grid.data.bars.is_empty()
    }

    /// Saves the song's sections in `sections.json`: from now on they are the person's, not guessed. Undo
    /// puts back the ones before.
    fn save_sections(&mut self, sections: Vec<SongSection>) {
        if sections == self.grid.data.sections && self.grid.data.saved {
            return;
        }
        let before = self.sections_state();
        if self.grid.undo.len() >= UNDO_DEPTH {
            self.grid.undo.remove(0);
        }
        self.grid.undo.push(before);
        self.grid.redo.clear();
        self.apply_sections(Some(sections));
    }

    /// The sections as they are now, to undo a change.
    fn sections_state(&self) -> SectionsState {
        self.grid.data.saved.then(|| self.grid.data.sections.clone())
    }

    /// Writes the sections, or with `None` goes back to the guessed ones.
    fn apply_sections(&mut self, state: SectionsState) {
        let Some(song) = self.selected_song() else { return };
        let path = self.library.folder(song.id).sections();
        let result = match state {
            Some(sections) => SectionRules::save(&sections, &path),
            None => std::fs::remove_file(&path).or_else(|error| match error.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(error),
            }),
        };
        if let Err(error) = result {
            self.error = Some(error.to_string());
        }
        self.grid.sections_version += 1;
    }

    /// Edit > Undo and Redo, for the sections while the grid is shown.
    pub(crate) fn can_undo_sections(&self) -> bool {
        self.can_change_sections() && !self.grid.undo.is_empty()
    }

    pub(crate) fn can_redo_sections(&self) -> bool {
        self.can_change_sections() && !self.grid.redo.is_empty()
    }

    /// Closes the section menu or panel; a name typed in the panel is kept.
    fn close_section_menu(&mut self) {
        self.save_panel_name();
        self.grid.menu = None;
    }

    fn save_panel_name(&mut self) {
        let Some(index) = self.grid.menu.and_then(|menu| menu.panel) else { return };
        let data = Arc::clone(&self.grid.data);
        let Some(section) = data.sections.get(index) else { return };
        let typed = self.grid.panel_name.trim();
        if section.name.as_deref().unwrap_or("") != typed {
            self.save_sections(SectionRules::renaming(index, typed, &data.sections));
        }
    }

    /// The chord written on a beat of the grid: of the chords starting nearest to it, the longest, as the grid
    /// shows them.
    fn chord_written_on(&self, beat: usize) -> Option<ChordSpan> {
        let beats = &self.grid.data.beats;
        let chords = self.texts.chords.as_deref()?;
        chords
            .iter()
            .filter(|span| ChordGridRules::label(span).is_some())
            .filter(|span| ChordGridRules::nearest_beat(span.start, beats) == beat)
            .max_by(|a, b| (a.end - a.start).total_cmp(&(b.end - b.start)))
            .cloned()
    }

    /// The bar playing, in the grid.
    fn bar_playing(&self) -> Option<usize> {
        ChordGridRules::bar_at(self.mixer.position(), &self.grid.data.bars)
    }

    /// Song > Split Section Here, on the bar playing, where no section starts yet.
    pub(crate) fn can_split_here(&self) -> bool {
        self.can_change_sections()
            && self
                .bar_playing()
                .is_some_and(|bar| !SectionRules::starts_at_bar(bar, &self.grid.data.sections, &self.grid.data.bars))
    }

    /// The section a bar is in, its index and title.
    fn section_of(&self, bar: usize) -> Option<(usize, &str)> {
        let data = &self.grid.data;
        let index = SectionRules::section_containing_bar(bar, &data.sections, &data.bars)?;
        Some((index, data.titles.get(index)?.as_str()))
    }

    /// Song > Rename Section… and Merge, on the section playing.
    pub(crate) fn section_playing(&self) -> Option<usize> {
        if !self.can_change_sections() {
            return None;
        }
        let bar = self.bar_playing()?;
        self.section_of(bar).map(|(index, _)| index)
    }

    /// The section menu over the window, at the mouse; a click elsewhere closes it. From a label, the section's
    /// panel: its kind, its name, merge, and split.
    pub(crate) fn section_menu_overlay(&self) -> Option<Element<'_, Message>> {
        let menu = self.grid.menu?;
        let data = &self.grid.data;
        let grid = Message::Grid;
        let item = |label: String, message: Option<Message>| {
            button(text(label).size(size::CALLOUT))
                .width(Length::Fill)
                .padding([space::XS, space::SM])
                .style(crate::menu::item_style)
                .on_press_maybe(message)
        };
        let heading = |label: String| text(label).size(size::CAPTION).style(style::secondary_text);
        let separator = || container(rule::horizontal(1)).padding([space::XS, space::SM]);
        let count = data.sections.len();
        let mut items = Column::new().width(MENU_WIDTH).spacing(2);
        let rows;
        match menu.panel {
            Some(index) => {
                let section = data.sections.get(index)?;
                let title = data.titles.get(index).cloned().unwrap_or_default();
                items = items.push(
                    container(text(title).size(size::HEADLINE).font(style::semibold())).padding([space::XS, space::SM]),
                );
                items = items.push(container(heading(t("Section Kind").to_owned())).padding([0.0, space::SM]));
                for kind in SectionKind::ALL {
                    let mark = if kind == section.kind { "✓ " } else { "    " };
                    items = items
                        .push(item(format!("{mark}{}", t(kind.title())), Some(grid(GridMessage::Change(index, kind)))));
                }
                items = items.push(separator()).push(
                    container(
                        iced::widget::text_input(t(section.kind.title()), &self.grid.panel_name)
                            .style(style::field)
                            .on_input(|name| Message::Grid(GridMessage::PanelName(name)))
                            .on_submit(grid(GridMessage::SavePanelName))
                            .padding([space::XS, space::SM]),
                    )
                    .padding([space::XS, space::SM]),
                );
                items = items
                    .push(separator())
                    .push(item(
                        t("Merge with Previous").to_owned(),
                        (index > 0).then_some(grid(GridMessage::MergeWithPrevious(index))),
                    ))
                    .push(item(
                        t("Merge with Next").to_owned(),
                        (index + 1 < count).then_some(grid(GridMessage::MergeWithNext(index))),
                    ))
                    .push(item(
                        t("Split at Bar Playing").to_owned(),
                        self.can_split_here().then_some(grid(GridMessage::SplitHere)),
                    ));
                rows = SectionKind::ALL.len() as f32 + 7.0;
            }
            None => {
                // The chord of the cell clicked, then the bar's section.
                let can_chord = self.can_change_chord();
                if let Some(beat) = menu.beat {
                    let written = self.chord_written_on(beat).is_some();
                    let label = if written { t("Change Chord…") } else { t("Add Chord…") };
                    items = items
                        .push(item(label.to_owned(), can_chord.then_some(grid(GridMessage::ChordAt(beat)))))
                        .push(item(
                            t("Remove Chord").to_owned(),
                            (can_chord && written).then_some(grid(GridMessage::RemoveChord(beat))),
                        ))
                        .push(separator());
                }
                let starts_here = SectionRules::starts_at_bar(menu.bar, &data.sections, &data.bars);
                let section = self.section_of(menu.bar);
                items = items.push(item(
                    t("Split Section Here").to_owned(),
                    (!starts_here).then_some(grid(GridMessage::Split(menu.bar))),
                ));
                if let Some((index, _)) = section {
                    let current = data.sections.get(index).map(|section| section.kind);
                    items = items
                        .push(separator())
                        .push(container(heading(t("Section Kind").to_owned())).padding([0.0, space::SM]));
                    for kind in SectionKind::ALL {
                        let mark = if Some(kind) == current { "✓ " } else { "    " };
                        items = items.push(item(
                            format!("{mark}{}", t(kind.title())),
                            Some(grid(GridMessage::Change(index, kind))),
                        ));
                    }
                }
                let rename = match section {
                    Some((_, title)) => crate::tr!("Rename “{title}”…", title = title),
                    None => t("Rename Section…").to_owned(),
                };
                let index = section.map(|(index, _)| index);
                items = items
                    .push(separator())
                    .push(item(rename, index.map(|index| grid(GridMessage::Rename(index)))))
                    .push(item(
                        t("Merge with Previous").to_owned(),
                        index.filter(|index| *index > 0).map(|index| grid(GridMessage::MergeWithPrevious(index))),
                    ))
                    .push(item(
                        t("Merge with Next").to_owned(),
                        index.filter(|index| index + 1 < count).map(|index| grid(GridMessage::MergeWithNext(index))),
                    ))
                    .push(separator())
                    .push(item(
                        t("Guess Sections Again…").to_owned(),
                        data.saved.then_some(grid(GridMessage::RequestGuessAgain)),
                    ));
                rows = if section.is_some() { SectionKind::ALL.len() as f32 + 7.0 } else { 6.0 }
                    + if menu.beat.is_some() { 3.0 } else { 0.0 };
            }
        }
        let card = opaque(container(items).padding(space::XS).style(style::popover));
        let close = mouse_area(iced::widget::Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(grid(GridMessage::CloseMenu));
        let placed: Element<'_, Message> = match (menu.at, self.grid.window) {
            (Some(at), window) => {
                // Inside the window: up or left of the mouse when it would go past an edge.
                let height = 30.0 * rows;
                let (x, y) = match window {
                    Some(window) => (
                        if at.x + MENU_WIDTH + space::SM > window.width { at.x - MENU_WIDTH } else { at.x },
                        if at.y + height > window.height { (window.height - height).max(space::XS) } else { at.y },
                    ),
                    None => (at.x, at.y),
                };
                container(card).padding(iced::Padding::default().left(x.max(space::XS)).top(y)).into()
            }
            (None, _) => center(card).into(),
        };
        Some(stack![opaque(close), placed].into())
    }

    /// Rename Section: a name for a section of the grid; an empty one gives back its kind's title.
    pub(crate) fn rename_section_sheet(&self, name: &str) -> Element<'_, Message> {
        let grid = |message: GridMessage| Message::Grid(message);
        crate::dialogs::sheet(
            column![
                text(t("Rename Section")).size(size::HEADLINE),
                iced::widget::text_input(t("Name"), name)
                    .style(style::field)
                    .on_input(|name| Message::Grid(GridMessage::RenameEdited(name)))
                    .on_submit(grid(GridMessage::ConfirmRename))
                    .padding([space::XS, space::SM]),
                crate::dialogs::buttons(
                    Some((t("Cancel"), Message::CloseDialog)),
                    (t("Rename"), Some(grid(GridMessage::ConfirmRename)))
                ),
            ]
            .spacing(space::MD)
            .into(),
        )
    }
}

/// What the grid's canvas draws, and how it answers the mouse.
struct GridCanvas {
    /// Sections can be changed: a label can be clicked or dragged.
    can_change: bool,
    data: Arc<GridData>,
    geometry: Arc<ChordGridGeometry>,
    playing: Option<usize>,
    shown_loop: Option<LoopRegion>,
    duration: f64,
}

/// A press on the grid: where and on which beat, whether it became a drag, and the last click.
#[derive(Default)]
struct Press {
    down: Option<(Point, Option<usize>)>,
    dragging: bool,
    last_click: Option<(Instant, usize)>,
    /// A press on a section's label: a click opens its panel, a drag moves its start to `target`.
    label: Option<usize>,
    target: Option<usize>,
}

impl GridCanvas {
    /// The section whose label is at `point`.
    fn label_at(&self, point: Point) -> Option<usize> {
        let (x, y) = (f64::from(point.x), f64::from(point.y));
        self.geometry
            .labels
            .iter()
            .find(|label| {
                x >= label.rect.x
                    && x <= label.rect.x + label.rect.width
                    && y >= label.rect.y
                    && y <= label.rect.y + label.rect.height
            })
            .map(|label| label.section)
    }

    /// The bar a dragged section would start on: the one at the pointer, kept between its neighbors.
    fn target_bar(&self, section: usize, point: Point) -> Option<usize> {
        let beat = self.geometry.nearest_beat(f64::from(point.x), f64::from(point.y))?;
        let (bar, _) = ChordGridRules::place_of_beat(beat, &self.data.bars)?;
        let (low, high) = SectionRules::movable_bars(section, &self.data.sections, &self.data.bars)?;
        Some(bar.clamp(low, high))
    }
}

impl Program<Message> for GridCanvas {
    type State = Press;

    fn update(
        &self,
        press: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let grid = |message: GridMessage| Message::Grid(message);
        let geometry = &self.geometry;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let point = cursor.position_in(bounds)?;
                let beat = geometry.nearest_beat(f64::from(point.x), f64::from(point.y));
                press.down = Some((point, beat));
                press.dragging = false;
                press.label = self.label_at(point).filter(|_| self.can_change);
                press.target = None;
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (start, first) = press.down?;
                let point = cursor.position_from(bounds.position())?;
                if !press.dragging && start.distance(point) < DRAG_DISTANCE {
                    return None;
                }
                press.dragging = true;
                if let Some(section) = press.label {
                    let target = self.target_bar(section, point);
                    if target != press.target {
                        press.target = target;
                        return Some(Action::request_redraw().and_capture());
                    }
                    return Some(Action::capture());
                }
                let last = geometry.nearest_beat(f64::from(point.x), f64::from(point.y))?;
                let region = ChordGridRules::loop_region(first?, last, &self.data.beats, self.duration)?;
                Some(Action::publish(grid(GridMessage::Loop(region.start(), region.end()))).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let (point, _) = press.down.take()?;
                let dragged = std::mem::take(&mut press.dragging);
                if let Some(section) = press.label.take() {
                    let target = press.target.take();
                    let message = if dragged {
                        GridMessage::Move(section, target?)
                    } else {
                        let bar = geometry.bar_at(f64::from(point.x), f64::from(point.y), &self.data.bars).unwrap_or(0);
                        GridMessage::OpenMenu(SectionMenu {
                            bar,
                            at: cursor.position(),
                            panel: Some(section),
                            beat: None,
                        })
                    };
                    return Some(Action::publish(grid(message)).and_capture());
                }
                if dragged {
                    return Some(Action::capture());
                }
                let beat = geometry.beat_at(f64::from(point.x), f64::from(point.y))?;
                let time = self.data.beats.get(beat)?.time;
                let now = Instant::now();
                // A second click on the same beat changes its chord.
                if let Some((at, clicked)) = press.last_click.take()
                    && clicked == beat
                    && now.duration_since(at) < DOUBLE_CLICK
                {
                    return Some(Action::publish(grid(GridMessage::ChordAt(beat))).and_capture());
                }
                press.last_click = Some((now, beat));
                Some(Action::publish(grid(GridMessage::Seek(time))).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let point = cursor.position_in(bounds)?;
                let bar = geometry.bar_at(f64::from(point.x), f64::from(point.y), &self.data.bars)?;
                let at = cursor.position();
                let beat = geometry.beat_at(f64::from(point.x), f64::from(point.y));
                Some(
                    Action::publish(grid(GridMessage::OpenMenu(SectionMenu { bar, at, panel: None, beat })))
                        .and_capture(),
                )
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        press: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let palette = theme.extended_palette();
        let geometry = &self.geometry;
        let rect = |r: &separatron_core::GridRect| {
            Rectangle::new(Point::new(r.x as f32, r.y as f32), Size::new(r.width as f32, r.height as f32))
        };
        for line in &geometry.bar_lines {
            let line = rect(line);
            let bar = Rectangle::new(
                Point::new(line.x + (line.width - BAR_LINE) / 2.0, line.y),
                Size::new(BAR_LINE, line.height),
            );
            frame.fill(
                &Path::rounded_rectangle(bar.position(), bar.size(), (BAR_LINE / 2.0).into()),
                palette.background.strongest.color,
            );
        }
        let cell_color = palette.background.strong.color.scale_alpha(0.45);
        let accent = palette.primary.base.color;
        for bar in &self.data.bars {
            for cell in &bar.cells {
                let Some(frame_rect) = geometry.cells.get(&cell.beat) else { continue };
                let cell_rect = rect(frame_rect);
                let is_playing = self.playing == Some(cell.beat);
                let in_loop = self.shown_loop.is_some_and(|region| region.contains(cell.time + 0.001));
                let fill = if is_playing {
                    accent
                } else if in_loop {
                    accent.scale_alpha(0.25)
                } else {
                    cell_color
                };
                frame
                    .fill(&Path::rounded_rectangle(cell_rect.position(), cell_rect.size(), radius::SMALL.into()), fill);
                let Some(label) = &cell.label else { continue };
                // A long name gets smaller to fit its cell, as far as it stays easy to read.
                let room = cell_rect.width - 2.0 * space::XS;
                let wide = separatron_core::text::char_count(label) as f32 * TEXT_WIDTH;
                let chord_size = (room / wide).clamp(MIN_CHORD_SIZE, CHORD_SIZE);
                let inset = if wide * chord_size + 2.0 * space::SM <= cell_rect.width { space::SM } else { space::XS };
                frame.fill_text(canvas::Text {
                    content: label.clone(),
                    position: Point::new(cell_rect.x + inset, cell_rect.center_y()),
                    color: if is_playing { palette.primary.base.text } else { palette.background.base.text },
                    size: chord_size.into(),
                    font: style::medium(),
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        }
        for label in &geometry.labels {
            let label_rect = rect(&label.rect);
            let Some(section) = self.data.sections.get(label.section) else { continue };
            frame.fill(
                &Path::rounded_rectangle(label_rect.position(), label_rect.size(), radius::SMALL.into()),
                style::section_color(section.kind).scale_alpha(0.35),
            );
            let title = self.data.titles.get(label.section).cloned().unwrap_or_default();
            // Read from the top, as on Chordify; smaller in a short label, then cut where it ends.
            let room = label_rect.height - space::SM;
            let count = separatron_core::text::char_count(&title) as f32;
            let label_size = (room / (count * TEXT_WIDTH).max(1.0)).clamp(MIN_LABEL_SIZE, size::CALLOUT);
            let fits = (room / (label_size * TEXT_WIDTH)).floor().max(0.0) as usize;
            let title: String = if separatron_core::text::char_count(&title) > fits {
                title.chars().take(fits.saturating_sub(1)).chain(std::iter::once('…')).collect()
            } else {
                title
            };
            frame.with_save(|frame| {
                frame.translate(Vector::new(label_rect.center_x(), label_rect.center_y()));
                frame.rotate(Radians(std::f32::consts::FRAC_PI_2));
                frame.fill_text(canvas::Text {
                    content: title,
                    position: Point::ORIGIN,
                    color: palette.background.base.text,
                    size: label_size.into(),
                    font: style::medium(),
                    align_x: iced::advanced::text::Alignment::Center,
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            });
        }
        // Where a dragged label's section would start: its bar outlined.
        if let Some(bar) = press.target.and_then(|bar| self.data.bars.get(bar)) {
            let cells: Vec<Rectangle> =
                bar.cells.iter().filter_map(|cell| geometry.cells.get(&cell.beat)).map(rect).collect();
            if let (Some(first), Some(last)) = (cells.first(), cells.last()) {
                let outline = Rectangle::new(
                    Point::new(first.x - 2.0, first.y - 2.0),
                    Size::new(last.x + last.width - first.x + 4.0, first.height + 4.0),
                );
                frame.stroke(
                    &Path::rounded_rectangle(outline.position(), outline.size(), radius::SMALL.into()),
                    canvas::Stroke::default().with_color(accent).with_width(2.0),
                );
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, press: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if press.label.is_some() && press.dragging {
            return mouse::Interaction::Grabbing;
        }
        let Some(point) = cursor.position_in(bounds) else { return mouse::Interaction::default() };
        if self.can_change && self.label_at(point).is_some() {
            return mouse::Interaction::Grab;
        }
        let over = self.geometry.beat_at(f64::from(point.x), f64::from(point.y));
        if over.is_some() { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

/// The toolbar segment's tip.
pub fn mode_tip() -> &'static str {
    t("Show the chords in a grid (Ctrl/⌘ 3)")
}
