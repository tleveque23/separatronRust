//! Change Chord (a double click on a chord in the lane under the tracks, or Song > Change Chord…, Ctrl+Alt+G): a search, the
//! root, quality and bass of the chord, and its guitar positions, ← → from one to the next; the chord is
//! changed in the song (here, or every one like it) and the position chosen is kept with the song. New
//! Position and Edit Position make a position on the diagram itself: a click on a string at a fret puts a dot,
//! then a finger, a click over the nut opens or mutes the string; its Barre checkbox makes the dots of a fret a barre. The person's positions are kept for every
//! song (`core::GuitarChordLibrary`). Port of the Mac app's `ChordPicker.swift`.

use crate::chord_diagrams::{Colors, Layout};
use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Dialog, Message};
use iced::mouse;
use iced::widget::canvas::{Action, Event, Frame, Geometry, Program};
use iced::widget::{
    button, canvas as canvas_widget, checkbox, column, container, pick_list, row, rule, text, text_input,
};
use iced::{Alignment, Element, Length, Rectangle, Renderer, Task, Theme};
use separatron_core::{
    ChordEdit, ChordPicker, ChordPosition, ChordRules, GuitarChord, GuitarChordEditor, GuitarChordLibrary,
    GuitarPosition, PositionOrigin, guitar_chord_edit::same_chord,
};
use uuid::Uuid;

/// The height of the big diagram.
const DIAGRAM_HEIGHT: f32 = 220.0;
/// Between the arrows: room for the longest chord name.
const DIAGRAM_WIDTH: f32 = 280.0;
/// The picker's width.
const WIDTH: f32 = 600.0;
/// The most search results shown.
const RESULTS: usize = 20;

#[derive(Debug, Clone)]
pub enum PickerMessage {
    /// Opens the picker on a chord of the diagrams, by its index; `None` the one in the middle.
    Open(Option<usize>),
    /// Opens the picker to add a chord at this time (a beat of the chord grid where none starts), lasting until
    /// the chord playing there would have ended, or this long at the end.
    Add {
        at: f64,
        length: f64,
    },
    Query(String),
    /// A search result chosen.
    Choose(String),
    Root(i32),
    Quality(&'static str),
    Bass(BassChoice),
    /// The previous or the next position.
    Step(i32),
    Everywhere(bool),
    Save,
    NewPosition,
    EditPosition,
    /// Takes away one of the person's positions, or gives back the database's.
    RemovePosition,
    /// A click on the diagram being edited: a string, and its row (0 over the nut).
    Tap(usize, i32),
    MoveFret(i32),
    /// The Barre checkbox of the position being edited.
    Barre(bool),
    EndEditing {
        save: bool,
    },
}

/// A bass in the picker's menu: semitones above the root, 0 for none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BassChoice {
    pub semitones: i32,
    label: String,
}

impl std::fmt::Display for BassChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A position being made or changed.
pub struct PositionEditor {
    pub shape: GuitarChord,
    /// The Barre checkbox: it stays on before two dots are on a fret.
    pub barre: bool,
    /// The position changed; `None` for a new one.
    pub edited: Option<GuitarPosition>,
}

pub struct PickerState {
    song: Uuid,
    /// Where the chord starts in the song.
    start: f64,
    /// The chord as the diagram showed it (with a capo, the shape played), and as it is now.
    original: String,
    chord: String,
    query: String,
    results: Vec<String>,
    positions: Vec<GuitarPosition>,
    index: usize,
    everywhere: bool,
    /// Adding a chord at `start`, with its length at the end of the song, not changing one.
    adding: Option<f64>,
    /// How many chords of the song are the same as the one opened, it included.
    same: usize,
    editor: Option<PositionEditor>,
}

impl PickerState {
    fn parts(&self) -> (i32, &str, i32) {
        ChordRules::parts(&self.chord).unwrap_or((0, "maj", 0))
    }

    fn position(&self) -> Option<&GuitarPosition> {
        self.positions.get(self.index)
    }
}

fn name(harte: &str) -> String {
    ChordRules::display(harte).unwrap_or_default()
}

impl App {
    fn guitar_library_file(&self) -> std::path::PathBuf {
        self.library.root().join(GuitarChordLibrary::FILE_NAME)
    }

    /// The chord's positions, the one its diagrams show chosen.
    fn load_positions(&self, state: &mut PickerState) {
        state.positions = self.guitar_library.positions(&state.chord);
        let shown = self.guitar_library.shape(&state.chord, &self.texts.guitar);
        state.index = shown
            .and_then(|shown| state.positions.iter().position(|position| position.shape.same_position(&shown)))
            .unwrap_or(0);
    }

    fn set_chord(&self, state: &mut PickerState, chord: String) {
        state.chord = chord;
        state.editor = None;
        self.load_positions(state);
    }

    pub(crate) fn can_change_chord(&self) -> bool {
        self.editing.is_none()
            && (self.show_chords || self.detail_mode == crate::DetailMode::Grid)
            && self.selected_song().is_some_and(|song| !self.snapshot.is_finding_chords(song.id))
            && !self.texts.diagram_chords.is_empty()
    }

    pub(crate) fn handle_picker(&mut self, message: PickerMessage) -> Task<Message> {
        if let PickerMessage::Open(index) = message {
            self.open_picker(index);
            return Task::none();
        }
        if let PickerMessage::Add { at, length } = message {
            self.open_adding(at, length);
            return Task::none();
        }
        let Some(Dialog::Picker(mut state)) = self.dialog.take() else { return Task::none() };
        let mut keep = true;
        match message {
            PickerMessage::Open(_) | PickerMessage::Add { .. } => {}
            PickerMessage::Query(query) => {
                state.results = ChordPicker::search(&query);
                state.results.truncate(RESULTS);
                state.query = query;
            }
            PickerMessage::Choose(chord) => self.set_chord(&mut state, chord),
            PickerMessage::Root(root) => {
                let (_, quality, bass) = state.parts();
                let chord = ChordPicker::harte(root, quality, bass, &state.original);
                self.set_chord(&mut state, chord);
            }
            PickerMessage::Quality(quality) => {
                let (root, _, bass) = state.parts();
                let chord = ChordPicker::harte(root, quality, bass, &state.original);
                self.set_chord(&mut state, chord);
            }
            PickerMessage::Bass(bass) => {
                let (root, quality, _) = state.parts();
                let chord = ChordPicker::harte(root, quality, bass.semitones, &state.original);
                self.set_chord(&mut state, chord);
            }
            PickerMessage::Step(by) if state.editor.is_none() && !state.positions.is_empty() => {
                let count = state.positions.len() as i32;
                state.index = (state.index as i32 + by).rem_euclid(count) as usize;
            }
            PickerMessage::Step(_) => {}
            PickerMessage::Everywhere(on) => state.everywhere = on,
            PickerMessage::Save if state.editor.is_none() => {
                self.save_picked(&state);
                keep = false;
            }
            PickerMessage::Save => self.end_editing(&mut state, true),
            PickerMessage::NewPosition => {
                state.editor = Some(PositionEditor { shape: GuitarChordEditor::blank(), barre: false, edited: None });
            }
            PickerMessage::EditPosition => {
                if let Some(position) = state.position().cloned() {
                    state.editor = Some(PositionEditor {
                        shape: position.shape.clone(),
                        barre: !position.shape.barres.is_empty(),
                        edited: Some(position),
                    });
                }
            }
            PickerMessage::RemovePosition => {
                if let Some(position) = state.position().cloned()
                    && self.guitar_library.remove(&state.chord, &position)
                {
                    self.save_guitar_library();
                    self.load_positions(&mut state);
                }
            }
            PickerMessage::Tap(string, row) => {
                if let Some(editor) = &mut state.editor {
                    editor.shape = if row == 0 {
                        GuitarChordEditor::tap_nut(&editor.shape, string, editor.barre)
                    } else {
                        GuitarChordEditor::tap(&editor.shape, string, row, editor.barre)
                    };
                }
            }
            PickerMessage::MoveFret(by) => {
                if let Some(editor) = &mut state.editor {
                    editor.shape = GuitarChordEditor::move_first_fret(&editor.shape, by);
                }
            }
            PickerMessage::Barre(on) => {
                if let Some(editor) = &mut state.editor {
                    editor.barre = on;
                    editor.shape = GuitarChordEditor::set_barre(&editor.shape, on);
                }
            }
            PickerMessage::EndEditing { save } => self.end_editing(&mut state, save),
        }
        if keep {
            self.dialog = Some(Dialog::Picker(state));
        }
        Task::none()
    }

    fn open_picker(&mut self, index: Option<usize>) {
        if !self.can_change_chord() {
            return;
        }
        let Some(song) = self.selected_song() else { return };
        let chords = &self.texts.diagram_chords;
        let index = index.unwrap_or_else(|| separatron_core::ChordDiagramStrip::playing(self.mixer.position(), chords));
        let Some(span) = chords.get(index) else { return };
        let spans = self.texts.chords.as_deref().map_or(&[][..], |spans| spans.as_slice());
        let mut state = PickerState {
            song: song.id,
            start: span.start,
            original: span.chord.clone(),
            chord: span.chord.clone(),
            query: String::new(),
            results: Vec::new(),
            positions: Vec::new(),
            index: 0,
            everywhere: false,
            adding: None,
            same: ChordEdit::count_same(spans, span.start),
            editor: None,
        };
        self.load_positions(&mut state);
        self.dialog = Some(Dialog::Picker(Box::new(state)));
    }

    /// Add Chord: the picker on the chord playing at `at`, or C where none plays, saved as a new chord there.
    fn open_adding(&mut self, at: f64, length: f64) {
        if !self.can_change_chord() {
            return;
        }
        let Some(song) = self.selected_song() else { return };
        let chords = &self.texts.diagram_chords;
        let playing = chords
            .iter()
            .find(|span| span.start <= at && at < span.end)
            .map(|span| span.chord.clone())
            .filter(|chord| ChordRules::parts(chord).is_some())
            .unwrap_or_else(|| "C:maj".to_string());
        let mut state = PickerState {
            song: song.id,
            start: at,
            original: playing.clone(),
            chord: playing,
            query: String::new(),
            results: Vec::new(),
            positions: Vec::new(),
            index: 0,
            everywhere: false,
            adding: Some(length),
            same: 0,
            editor: None,
        };
        self.load_positions(&mut state);
        self.dialog = Some(Dialog::Picker(Box::new(state)));
    }

    fn save_guitar_library(&mut self) {
        if let Err(error) = self.guitar_library.save(&self.guitar_library_file()) {
            self.error = Some(format!("{}: {error}", t("Your chord positions couldn’t be saved")));
        }
        self.guitar_library_version += 1;
    }

    fn end_editing(&mut self, state: &mut PickerState, save: bool) {
        let Some(editor) = state.editor.take() else { return };
        if !save || !GuitarChordEditor::is_playable(&editor.shape) {
            return;
        }
        self.guitar_library.save_position(&state.chord, editor.shape.clone(), editor.edited.as_ref());
        self.save_guitar_library();
        state.positions = self.guitar_library.positions(&state.chord);
        state.index = state.positions.iter().position(|p| p.shape.same_position(&editor.shape)).unwrap_or(0);
    }

    /// Saves the chord in the song (as recorded, whatever the key and the capo), and the position chosen when it isn't the
    /// one its diagrams would show anyway.
    fn save_picked(&mut self, state: &PickerState) {
        let Some(song) = self.song(state.song) else { return };
        let folder = self.library.folder(song.id);
        let spans = (state.adding.is_some() || !same_chord(&state.chord, &state.original))
            .then(|| ChordRules::load(&folder.chords()))
            .flatten()
            .map(|found| {
                let cleaned = ChordRules::clean(&found, ChordRules::SHORTEST);
                let flats = ChordRules::uses_flats(&cleaned, 0);
                let sounding = ChordRules::transpose(&state.chord, song.chord_offset(), flats);
                match state.adding {
                    Some(length) => ChordEdit::insert(&cleaned, state.start, &sounding, length),
                    None => ChordEdit::replace(&cleaned, state.start, &sounding, state.everywhere),
                }
            });
        let shown = self.guitar_library.shape(&state.chord, &self.texts.guitar);
        let position = state
            .position()
            .filter(|position| shown.as_ref().is_none_or(|shown| !shown.same_position(&position.shape)))
            .map(|position| ChordPosition { chord: state.chord.clone(), shape: position.shape.clone() });
        if spans.is_some() || position.is_some() {
            self.queue.save_chords(song.id, spans, position);
        }
    }

    /// Remove Chord: the chord starting at `start` goes from the song, the one before plays on.
    pub(crate) fn remove_chord(&mut self, start: f64) {
        let Some(song) = self.selected_song() else { return };
        let folder = self.library.folder(song.id);
        let Some(found) = ChordRules::load(&folder.chords()) else { return };
        let cleaned = ChordRules::clean(&found, ChordRules::SHORTEST);
        let spans = ChordEdit::remove(&cleaned, start);
        if spans != cleaned {
            self.queue.save_chords(song.id, Some(spans), None);
        }
    }

    pub(crate) fn picker_sheet<'a>(&'a self, state: &'a PickerState) -> Element<'a, Message> {
        fn picker(message: PickerMessage) -> Message {
            Message::Picker(message)
        }
        let title = text(if state.adding.is_some() { t("Add Chord") } else { t("Change Chord") }).size(size::HEADLINE);
        let content: Element<'a, Message> = match &state.editor {
            Some(editor) => self.position_editor(state, editor),
            None => {
                let search = text_input(t("Search: Am7, F#m, D/F#…"), &state.query)
                    .on_input(|query| picker(PickerMessage::Query(query)))
                    .style(style::search_field)
                    .padding([space::XS, space::SM]);
                let mut top = column![search].spacing(space::SM);
                if !state.query.trim().is_empty() {
                    if state.results.is_empty() {
                        top = top.push(text(t("No chord by that name.")).style(style::secondary_text));
                    } else {
                        let chips = state.results.iter().map(|harte| {
                            let chosen = same_chord(harte, &state.chord);
                            button(text(name(harte)).size(size::CALLOUT))
                                .style(move |theme, status| style::chip(theme, status, chosen))
                                .padding([2.0, space::SM])
                                .on_press(picker(PickerMessage::Choose(harte.clone())))
                                .into()
                        });
                        top = top.push(row(chips).spacing(space::XS).wrap().vertical_spacing(space::XS));
                    }
                }
                column![top, self.chord_choice(state), rule::horizontal(1), self.positions_view(state)]
                    .spacing(space::MD)
                    .into()
            }
        };
        let mut bottom = row![].spacing(space::MD).align_y(Alignment::Center);
        if state.editor.is_none() {
            let changed = !same_chord(&state.chord, &state.original);
            if changed && state.same > 1 && state.adding.is_none() {
                bottom = bottom.push(
                    checkbox(state.everywhere)
                        .label(crate::tr!(
                            "Change all {count} {chord} chords of the song",
                            count = state.same,
                            chord = name(&state.original)
                        ))
                        .text_size(size::CALLOUT)
                        .on_toggle(|on| picker(PickerMessage::Everywhere(on))),
                );
            }
            bottom = bottom
                .push(iced::widget::space::horizontal())
                .push(button(text(t("Cancel"))).style(style::secondary_button).on_press(Message::CloseDialog))
                .push(button(text(t("Save"))).style(style::primary_button).on_press(picker(PickerMessage::Save)));
        } else {
            let playable = state.editor.as_ref().is_some_and(|editor| GuitarChordEditor::is_playable(&editor.shape));
            bottom = bottom
                .push(iced::widget::space::horizontal())
                .push(
                    button(text(t("Cancel")))
                        .style(style::secondary_button)
                        .on_press(picker(PickerMessage::EndEditing { save: false })),
                )
                .push(
                    button(text(t("Save Position")))
                        .style(style::primary_button)
                        .on_press_maybe(playable.then_some(picker(PickerMessage::EndEditing { save: true }))),
                );
        }
        let body = column![title, content, bottom].spacing(space::MD);
        container(body).padding(space::XL).width(WIDTH).style(style::dialog).into()
    }

    /// The root, the quality and the bass.
    fn chord_choice<'a>(&'a self, state: &'a PickerState) -> Element<'a, Message> {
        let (root, quality, bass) = state.parts();
        let roots = (0..12).map(|pitch| {
            let label = name(&format!("{}:maj", ChordPicker::root_name(pitch, &state.original)));
            button(text(label).size(size::CALLOUT).align_x(Alignment::Center).width(Length::Fill))
                .style(style::segment(pitch == root, pitch == 0, pitch == 11))
                .padding([2.0, 0.0])
                .width(Length::Fill)
                .on_press(Message::Picker(PickerMessage::Root(pitch)))
                .into()
        });
        let root_name = ChordPicker::root_name(root, &state.original);
        let qualities = ChordPicker::QUALITIES.iter().map(|&q| {
            let chosen = q == quality;
            button(text(name(&format!("{root_name}:{q}"))).size(size::CALLOUT))
                .style(move |theme, status| style::chip(theme, status, chosen))
                .padding([2.0, space::SM])
                .on_press(Message::Picker(PickerMessage::Quality(q)))
                .into()
        });
        let flats = root_name.contains('b');
        let basses: Vec<BassChoice> = (0..12)
            .map(|semitones| BassChoice {
                semitones,
                label: if semitones == 0 {
                    t("No bass").to_owned()
                } else {
                    format!("/{}", ChordPicker::note_name(root + semitones, flats))
                },
            })
            .collect();
        let chosen_bass = basses.iter().find(|choice| choice.semitones == bass).cloned();
        column![
            row(roots).spacing(0),
            row(qualities).spacing(space::XS).wrap().vertical_spacing(space::XS),
            row![
                text(t("Bass")).size(size::CALLOUT),
                pick_list(basses, chosen_bass, |choice| Message::Picker(PickerMessage::Bass(choice)))
                    .style(style::popup)
                    .text_size(size::CALLOUT),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        ]
        .spacing(space::SM)
        .into()
    }

    /// The chord's position, ← → to the others, and what can be done with it.
    fn positions_view<'a>(&'a self, state: &'a PickerState) -> Element<'a, Message> {
        let picker = |message: PickerMessage| Message::Picker(message);
        let count = state.positions.len();
        let step = |label: &'static str, by: i32| {
            button(text(label).size(size::HEADLINE))
                .style(style::secondary_button)
                .on_press_maybe((count > 1).then_some(picker(PickerMessage::Step(by))))
        };
        let diagram = canvas_widget(PositionView {
            name: name(&state.chord),
            shape: state.position().map(|position| position.shape.clone()),
            editable: false,
        })
        .width(DIAGRAM_WIDTH)
        .height(DIAGRAM_HEIGHT);
        let mut caption = if count == 0 {
            t("No position yet for this chord.").to_owned()
        } else {
            crate::tr!("Position {number} of {count}", number = state.index + 1, count = count)
        };
        match state.position().map(|position| position.origin) {
            Some(PositionOrigin::Mine) => caption = format!("{caption} · {}", t("Yours")),
            Some(PositionOrigin::Corrected) => caption = format!("{caption} · {}", t("Corrected")),
            _ => {}
        }
        let notes = state
            .position()
            .map(|position| GuitarChordEditor::note_names(&position.shape, state.chord.contains('b')).join(" "))
            .unwrap_or_default();
        let mut actions = row![
            button(text(t("New Position")).size(size::CALLOUT))
                .style(style::secondary_button)
                .on_press(picker(PickerMessage::NewPosition)),
            button(text(t("Edit Position")).size(size::CALLOUT))
                .style(style::secondary_button)
                .on_press_maybe(state.position().map(|_| picker(PickerMessage::EditPosition))),
        ]
        .spacing(space::SM);
        match state.position().map(|position| position.origin) {
            Some(PositionOrigin::Mine) => {
                actions = actions.push(
                    button(text(t("Delete Position")).size(size::CALLOUT))
                        .style(style::secondary_button)
                        .on_press(picker(PickerMessage::RemovePosition)),
                );
            }
            Some(PositionOrigin::Corrected) => {
                actions = actions.push(
                    button(text(t("Restore Original")).size(size::CALLOUT))
                        .style(style::secondary_button)
                        .on_press(picker(PickerMessage::RemovePosition)),
                );
            }
            _ => {}
        }
        column![
            container(row![step("←", -1), diagram, step("→", 1)].spacing(space::MD).align_y(Alignment::Center))
                .center_x(Length::Fill),
            column![text(caption).size(size::CALLOUT), text(notes).size(size::CALLOUT).style(style::secondary_text),]
                .spacing(space::XS)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            container(actions).center_x(Length::Fill),
        ]
        .spacing(space::SM)
        .into()
    }

    /// The diagram being made: clicks on it, the first fret, the notes it plays.
    fn position_editor<'a>(&'a self, state: &'a PickerState, editor: &'a PositionEditor) -> Element<'a, Message> {
        let picker = |message: PickerMessage| Message::Picker(message);
        let diagram =
            canvas_widget(PositionView { name: name(&state.chord), shape: Some(editor.shape.clone()), editable: true })
                .width(Length::Fill)
                .height(DIAGRAM_HEIGHT);
        let fret = editor.shape.first_fret;
        let frets = row![
            checkbox(editor.barre)
                .label(t("Barre"))
                .size(14)
                .text_size(size::CALLOUT)
                .on_toggle(move |on| picker(PickerMessage::Barre(on))),
            iced::widget::space::horizontal().width(space::LG),
            text(t("First fret")).size(size::CALLOUT),
            button(text("−"))
                .style(style::secondary_button)
                .on_press_maybe((fret > 1).then_some(picker(PickerMessage::MoveFret(-1)))),
            text(fret.to_string()).size(size::CALLOUT).width(24).align_x(Alignment::Center),
            button(text("+")).style(style::secondary_button).on_press_maybe(
                (fret < GuitarChordEditor::HIGHEST_FIRST_FRET).then_some(picker(PickerMessage::MoveFret(1))),
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let notes = GuitarChordEditor::note_names(&editor.shape, state.chord.contains('b')).join(" ");
        let heading = if editor.edited.is_some() { t("Edit Position") } else { t("New Position") };
        column![
            text(heading).size(size::CALLOUT).font(style::semibold()),
            text(t(
                "Click a string at a fret to put a finger there, again to number it. Click over the nut to open or mute a string. Check Barre to hold the strings of a fret with one finger."
            ))
            .size(size::CALLOUT)
            .style(style::secondary_text),
            diagram,
            container(frets).center_x(Length::Fill),
            container(text(notes).size(size::CALLOUT).style(style::secondary_text)).center_x(Length::Fill),
        ]
        .spacing(space::SM)
        .into()
    }
}

/// One big diagram, in the middle; while a position is made, its clicks.
struct PositionView {
    name: String,
    shape: Option<GuitarChord>,
    editable: bool,
}

impl PositionView {
    fn left(&self, layout: &Layout, bounds: Rectangle) -> f32 {
        (bounds.width - layout.width()) / 2.0
    }
}

impl Program<Message> for PositionView {
    type State = ();

    fn update(&self, _: &mut (), event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        if !self.editable {
            return None;
        }
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else { return None };
        let point = cursor.position_in(bounds)?;
        let layout = Layout::new(bounds.height);
        let (string, row) = layout.hit(self.left(&layout, bounds), point)?;
        Some(Action::publish(Message::Picker(PickerMessage::Tap(string, row))).and_capture())
    }

    fn draw(&self, _: &(), renderer: &Renderer, theme: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let layout = Layout::new(bounds.height);
        let left = self.left(&layout, bounds);
        layout.draw(&mut frame, left, &self.name, self.shape.as_ref(), true, &Colors::new(theme));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &(), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.editable && cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}
