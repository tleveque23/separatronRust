//! The lyrics with their chords while they are edited (Edit, Ctrl+Alt+E on the Lyrics page). A click
//! on a chord opens it under its line: rename, move to the word before or after, or delete it. + over
//! a word or after a line adds one. A click on a line's words types in it: Return cuts it in two,
//! Backspace at its start joins it to the line above. Nothing is written until Save. Port of the Mac
//! app's `LyricsEditor`; a chord moves with its arrows (Ctrl+Alt+← →) instead of being dragged.

use crate::dialogs::{buttons, sheet};
use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Dialog, Message};
use iced::widget::{
    Column, Row, Space, button, column, container, mouse_area, row, scrollable, text, text_editor, text_input,
};
use iced::{Alignment, Element, Font, Length, Task, font};
use separatron_core::{
    ChordId, ChordPlace, ChordRules, DraftChord, LineId, LyricsDraft, LyricsEdit, LyricsFile, LyricsPart,
};
use separatron_engine::queue;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

const WORD_SIZE: f32 = 22.0;
const CHORD_SIZE: f32 = 16.0;
const CHORD_FIELD: &str = "chord-name";
const LINE_FIELD: &str = "lyric-line";

/// An edit of a song's lyrics and chords.
pub struct Editing {
    pub song: Uuid,
    pub draft: LyricsDraft,
    /// The line whose words are being typed, and its words so far.
    typing: Option<(LineId, text_editor::Content)>,
    /// The chord open under its line, and its name as typed.
    open: Option<(ChordId, String)>,
    /// The word under the pointer, for its +.
    hovered: Option<(usize, usize)>,
}

impl Editing {
    /// The words typed go into the draft.
    fn commit(&mut self) {
        let Some((id, content)) = self.typing.take() else { return };
        if let Some(index) = self.draft.lines.iter().position(|line| line.id == id) {
            let typed = content.text().replace('\n', " ");
            self.draft.set_text(typed.trim_end(), index);
        }
    }

    /// The draft with the words being typed in it.
    /// True when a chord is open under its line.
    pub fn has_open_chord(&self) -> bool {
        self.open.is_some()
    }

    pub fn is_changed(&mut self) -> bool {
        self.commit();
        self.draft.is_changed()
    }

    /// A chord left without a name is taken out when it closes.
    fn close_chord(&mut self) {
        if let Some((id, _)) = self.open.take()
            && self.draft.chord(id).is_some_and(|chord| chord.name.is_empty())
        {
            self.draft.remove(id);
        }
    }
}

#[derive(Debug, Clone)]
pub enum EditorMessage {
    Start,
    Save,
    Cancel,
    /// Starts typing in a line.
    Type(LineId),
    Action(text_editor::Action),
    EndTyping,
    Hover(Option<(usize, usize)>),
    /// Adds a chord on a word, after a line (`word` `None`), or before the first line (`line` `None`).
    Add(Option<usize>, Option<usize>),
    Open(ChordId),
    Name(String),
    Done,
    Step(isize),
    Delete,
    RequestRevert,
    Revert(Vec<LyricsPart>),
    /// The question when leaving an edit with changes: save it or not, then go on.
    Leave {
        save: bool,
    },
}

impl App {
    /// True when the song's lyrics and chords can be edited: both are there and not being found.
    pub(crate) fn can_edit_lyrics(&self, id: Uuid) -> bool {
        self.editing.is_none()
            && self.song(id).is_some_and(|song| song.state == separatron_core::SeparationState::Separated)
            && !self.snapshot.is_busy(id)
            && !self.snapshot.is_finding_lyrics(id)
            && !self.snapshot.is_finding_chords(id)
            && self.library.folder(id).lyrics().exists()
    }

    pub(crate) fn is_editing(&self, id: Uuid) -> bool {
        self.editing.as_ref().is_some_and(|editing| editing.song == id)
    }

    pub(crate) fn has_original(&self, id: Uuid) -> bool {
        queue::has_original(&self.library.folder(id), None)
    }

    pub(crate) fn handle_editor(&mut self, message: EditorMessage) -> Task<Message> {
        match message {
            EditorMessage::Start => {
                let Some(id) = self.selection.filter(|id| self.can_edit_lyrics(*id)) else { return Task::none() };
                let folder = self.library.folder(id);
                let Some(lyrics) = LyricsFile::load(&folder.lyrics()) else { return Task::none() };
                let chords =
                    ChordRules::load(&folder.chords()).map(|spans| ChordRules::clean(&spans, ChordRules::SHORTEST));
                let capo = self.song(id).map_or(0, |song| song.capo);
                let draft = LyricsDraft::with_capo(&lyrics, &chords.unwrap_or_default(), capo);
                self.editing = Some(Editing { song: id, draft, typing: None, open: None, hovered: None });
                self.detail_mode = crate::DetailMode::Lyrics;
                return Task::none();
            }
            EditorMessage::Save => {
                let Some(mut editing) = self.editing.take() else { return Task::none() };
                editing.commit();
                editing.close_chord();
                if !editing.draft.is_valid() {
                    self.editing = Some(editing);
                    return Task::none();
                }
                if editing.draft.is_changed() {
                    self.queue.save_edit(editing.song, editing.draft);
                }
                return Task::none();
            }
            EditorMessage::Cancel => self.editing = None,
            EditorMessage::Leave { save } => {
                let Some(Dialog::LeaveEdit(then)) = self.dialog.take() else { return Task::none() };
                if save {
                    let _ = self.handle_editor(EditorMessage::Save);
                    if self.editing.is_some() {
                        // Not valid: back to the edit.
                        return Task::none();
                    }
                } else {
                    self.editing = None;
                }
                return self.update(*then);
            }
            EditorMessage::RequestRevert => {
                if let Some(id) = self.selection.filter(|id| self.has_original(*id)) {
                    self.dialog = Some(Dialog::Revert(id));
                }
            }
            EditorMessage::Revert(parts) => {
                let Some(Dialog::Revert(id)) = self.dialog.take() else { return Task::none() };
                if self.is_editing(id) {
                    self.editing = None;
                }
                self.queue.revert(id, parts);
            }
            message => {
                let Some(editing) = self.editing.as_mut() else { return Task::none() };
                return edit(editing, message);
            }
        }
        Task::none()
    }

    /// The editor, in place of the lyrics.
    pub(crate) fn lyrics_editor<'a>(&'a self, editing: &'a Editing) -> Element<'a, Message> {
        let mut rows = Column::new().spacing(space::XL).push(
            text(
                "Click a chord to change it, or + to add one. Click a line to edit its words: Return cuts it in \
                 two, Backspace at its start joins it to the line above.",
            )
            .size(size::CALLOUT)
            .style(style::secondary_text),
        );
        // The chords before the first line.
        let mut intro = Row::new().spacing(space::LG).align_y(Alignment::Center);
        for chord in &editing.draft.intro {
            intro = intro.push(chip(chord, editing));
        }
        intro = intro.push(add_button(EditorMessage::Add(None, None), true));
        rows = rows.push(intro.wrap().vertical_spacing(space::SM));
        if editing.open.as_ref().is_some_and(|(id, _)| editing.draft.intro.iter().any(|chord| chord.id == *id)) {
            rows = rows.push(chord_panel(editing));
        }
        for (index, line) in editing.draft.lines.iter().enumerate() {
            rows = rows.push(line_row(editing, index));
            let open_here = editing
                .open
                .as_ref()
                .is_some_and(|(id, _)| line.chords.iter().chain(&line.trailing).any(|chord| chord.id == *id));
            if open_here {
                rows = rows.push(chord_panel(editing));
            }
        }
        let content = container(rows.max_width(900)).padding(space::SECTION).center_x(Length::Fill);
        // A click outside the words ends the typing.
        mouse_area(scrollable(content).height(Length::Fill)).on_press(editor(EditorMessage::EndTyping)).into()
    }

    /// Revert to Original: the words, the chords, or both, as they were found.
    pub(crate) fn revert_sheet(&self, id: Uuid) -> Element<'_, Message> {
        let folder = self.library.folder(id);
        let words = queue::has_original(&folder, Some(LyricsPart::Words));
        let chords = queue::has_original(&folder, Some(LyricsPart::Chords));
        let title = self.song(id).map(|song| song.title.as_str()).unwrap_or("");
        let message = match (words, chords) {
            (true, true) => {
                "Put back the words as they were found, the chords where they were found, or both. The changes \
                 you revert are lost."
            }
            (true, false) => {
                t("Only the words were changed. They come back as they were found, and your changes are lost.")
            }
            _ => t("Only the chords were changed. They come back where they were found, and your changes are lost."),
        };
        let revert = |parts: Vec<LyricsPart>| editor(EditorMessage::Revert(parts));
        let mut actions = row![Space::new().width(Length::Fill), cancel_button()].spacing(space::MD);
        if words && chords {
            actions = actions
                .push(button(text(t("Words"))).style(button::secondary).on_press(revert(vec![LyricsPart::Words])))
                .push(button(text(t("Chords"))).style(button::secondary).on_press(revert(vec![LyricsPart::Chords])))
                .push(
                    button(text(t("Both")))
                        .style(button::danger)
                        .on_press(revert(vec![LyricsPart::Words, LyricsPart::Chords])),
                );
        } else {
            actions = actions.push(
                button(text(t("Revert")))
                    .style(button::danger)
                    .on_press(revert(vec![LyricsPart::Words, LyricsPart::Chords])),
            );
        }
        sheet(
            column![
                text(crate::tr!("Revert “{title}” to the original lyrics and chords?", title = title))
                    .size(size::HEADLINE),
                text(message).style(style::secondary_text),
                actions,
            ]
            .spacing(space::MD)
            .into(),
        )
    }

    /// Leaving an edit with changes: Save, Don't Save, or Cancel.
    pub(crate) fn leave_sheet(&self) -> Element<'_, Message> {
        let title = self.editing.as_ref().and_then(|editing| self.song(editing.song)).map_or("", |song| &song.title);
        sheet(
            column![
                text(crate::tr!("Save the changes to the lyrics and chords of “{title}”?", title = title))
                    .size(size::HEADLINE),
                text(t("Your changes are lost if you don’t save them.")).style(style::secondary_text),
                row![
                    button(text(t("Don’t Save")))
                        .style(button::secondary)
                        .on_press(editor(EditorMessage::Leave { save: false })),
                    buttons(
                        Some((t("Cancel"), Message::CloseDialog)),
                        (t("Save"), Some(editor(EditorMessage::Leave { save: true })))
                    ),
                ]
                .spacing(space::MD)
                .align_y(Alignment::Center),
            ]
            .spacing(space::MD)
            .into(),
        )
    }
}

fn editor(message: EditorMessage) -> Message {
    Message::Editor(message)
}

fn cancel_button() -> Element<'static, Message> {
    button(text(t("Cancel"))).style(button::secondary).on_press(Message::CloseDialog).into()
}

/// What an edit does to the draft.
fn edit(editing: &mut Editing, message: EditorMessage) -> Task<Message> {
    match message {
        EditorMessage::Type(id) => {
            if editing.typing.as_ref().is_some_and(|(typing, _)| *typing == id) {
                return Task::none();
            }
            editing.commit();
            editing.close_chord();
            let Some(line) = editing.draft.lines.iter().find(|line| line.id == id) else { return Task::none() };
            let mut content = text_editor::Content::with_text(&line.text);
            content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            editing.typing = Some((id, content));
            return iced::widget::operation::focus(LINE_FIELD);
        }
        EditorMessage::Action(action) => {
            let Some((id, content)) = editing.typing.as_mut() else { return Task::none() };
            let id = *id;
            let Some(index) = editing.draft.lines.iter().position(|line| line.id == id) else { return Task::none() };
            let cursor = content.cursor();
            let typed = content.text();
            let caret =
                typed.get(..cursor.position.column.min(typed.len())).map_or(0, |before| before.graphemes(true).count());
            let at_start =
                cursor.position == text_editor::Position { line: 0, column: 0 } && cursor.selection.is_none();
            match action {
                text_editor::Action::Edit(text_editor::Edit::Enter) => {
                    // The words after the caret go on a new line below, their chords with them.
                    editing.typing = None;
                    if let Some(new) = editing.draft.split_line(index, &typed, caret) {
                        return start_typing(editing, new, Some(0));
                    }
                }
                text_editor::Action::Edit(text_editor::Edit::Backspace) if at_start && index > 0 => {
                    // It goes to the end of the line above, its chords with it.
                    editing.typing = None;
                    editing.draft.set_text(&typed, index);
                    let above = editing.draft.lines[index - 1].id;
                    if let Some(caret) = editing.draft.join_line(index) {
                        return start_typing(editing, above, Some(caret));
                    }
                }
                action => content.perform(action),
            }
        }
        EditorMessage::EndTyping => {
            editing.commit();
            editing.close_chord();
        }
        EditorMessage::Hover(word) => editing.hovered = word,
        EditorMessage::Add(line, word) => {
            editing.commit();
            editing.close_chord();
            let id = editing.draft.add_chord(line, word);
            editing.open = Some((id, String::new()));
            return iced::widget::operation::focus(CHORD_FIELD);
        }
        EditorMessage::Open(id) => {
            editing.commit();
            if editing.open.as_ref().is_some_and(|(open, _)| *open == id) {
                return Task::none();
            }
            editing.close_chord();
            let name = editing.draft.chord(id).map(|chord| chord.name.clone()).unwrap_or_default();
            editing.open = Some((id, name));
            return iced::widget::operation::focus(CHORD_FIELD);
        }
        EditorMessage::Name(name) => {
            if let Some((_, typed)) = editing.open.as_mut() {
                *typed = name;
            }
        }
        EditorMessage::Done => {
            if let Some((id, name)) = editing.open.clone()
                && ChordRules::harte(&name).is_some()
            {
                editing.draft.rename(id, &name);
                editing.open = None;
            }
        }
        EditorMessage::Step(delta) => {
            if let Some((id, name)) = editing.open.clone()
                && editing.draft.chord(id).is_some_and(|chord| !chord.name.is_empty())
            {
                if ChordRules::harte(&name).is_some() {
                    editing.draft.rename(id, &name);
                }
                editing.draft.step(id, delta);
            }
        }
        EditorMessage::Delete => {
            if let Some((id, _)) = editing.open.take() {
                editing.draft.remove(id);
            }
        }
        _ => {}
    }
    Task::none()
}

/// Types in a line, the caret at a letter (`None`: at the end).
fn start_typing(editing: &mut Editing, id: LineId, caret: Option<usize>) -> Task<Message> {
    let Some(line) = editing.draft.lines.iter().find(|line| line.id == id) else { return Task::none() };
    let mut content = text_editor::Content::with_text(&line.text);
    match caret {
        None => content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd)),
        Some(letters) => {
            for _ in 0..letters {
                content.perform(text_editor::Action::Move(text_editor::Motion::Right));
            }
        }
    }
    editing.typing = Some((id, content));
    iced::widget::operation::focus(LINE_FIELD)
}

fn semibold() -> Font {
    Font { weight: font::Weight::Semibold, ..Font::DEFAULT }
}

/// A chord's name on a light fill: a click opens it. Red while it isn't a chord.
fn chip(chord: &DraftChord, editing: &Editing) -> Element<'static, Message> {
    let open = editing.open.as_ref().is_some_and(|(id, _)| *id == chord.id);
    let valid = chord.is_valid() || chord.name.is_empty();
    let name = if chord.name.is_empty() { " ".to_owned() } else { chord.name.clone() };
    button(text(name).size(CHORD_SIZE).font(semibold()).style(move |theme: &iced::Theme| text::Style {
        color: Some(if valid { crate::chord_lane::chord_color(theme) } else { theme.palette().danger }),
    }))
    .padding([0.0, space::XS])
    .style(move |theme, status| style::chip(theme, status, open))
    .on_press(editor(EditorMessage::Open(chord.id)))
    .into()
}

/// + to add a chord. Over a word, it shows only while the pointer is on the word.
fn add_button(message: EditorMessage, shown: bool) -> Element<'static, Message> {
    let label = text(t("+")).size(CHORD_SIZE).style(move |theme: &iced::Theme| text::Style {
        color: Some(theme.palette().text.scale_alpha(if shown { 0.5 } else { 0.0 })),
    });
    button(label).padding([0.0, space::XS]).style(button::text).on_press(editor(message)).into()
}

/// A line: its chords over its words, the chords after it, and + to add more. The line being typed
/// in shows its words in a field under the chords.
fn line_row<'a>(editing: &'a Editing, index: usize) -> Element<'a, Message> {
    let line = &editing.draft.lines[index];
    let typing = editing.typing.as_ref().filter(|(id, _)| *id == line.id);
    // While the words are typed, the chords follow them.
    let shown = typing.map(|(_, content)| {
        let mut copy = editing.draft.clone();
        copy.set_text(&content.text().replace('\n', " "), index);
        copy.lines[index].clone()
    });
    let shown = shown.as_ref().unwrap_or(line);
    let words = LyricsEdit::words(&shown.text);
    let mut cells = Row::new().spacing(space::SM).align_y(Alignment::End);
    for (number, word) in words.iter().enumerate() {
        let chords: Vec<&DraftChord> = shown.chords.iter().filter(|chord| chord.word == number).collect();
        let mut over = Row::new().spacing(space::XS);
        if chords.is_empty() {
            let hovered = editing.hovered == Some((index, number));
            over = over.push(add_button(EditorMessage::Add(Some(index), Some(number)), hovered));
        } else {
            // Over the letter it starts on.
            let lead = chords[0].letter as f32 * WORD_SIZE * 0.5;
            over = over.push(Space::new().width(lead));
            for chord in chords {
                over = over.push(chip(chord, editing));
            }
        }
        let word: Element<'a, Message> = if typing.is_some() {
            text(word.clone()).size(size::CALLOUT).style(style::secondary_text).into()
        } else {
            mouse_area(text(word.clone()).size(WORD_SIZE))
                .on_press(editor(EditorMessage::Type(line.id)))
                .interaction(iced::mouse::Interaction::Text)
                .into()
        };
        cells = cells.push(
            mouse_area(column![over, word])
                .on_enter(editor(EditorMessage::Hover(Some((index, number)))))
                .on_exit(editor(EditorMessage::Hover(None))),
        );
    }
    // A blank line is a paragraph break: no chords on it.
    if words.is_empty() && typing.is_none() {
        cells = cells.push(
            mouse_area(
                text("¶")
                    .size(WORD_SIZE)
                    .style(|theme: &iced::Theme| text::Style { color: Some(theme.palette().text.scale_alpha(0.25)) }),
            )
            .on_press(editor(EditorMessage::Type(line.id)))
            .interaction(iced::mouse::Interaction::Text),
        );
    }
    for chord in &line.trailing {
        cells = cells.push(column![chip(chord, editing), text(" ").size(WORD_SIZE)]);
    }
    if !words.is_empty() {
        cells = cells.push(column![add_button(EditorMessage::Add(Some(index), None), true), text(" ").size(WORD_SIZE)]);
    }
    let cells = cells.wrap().vertical_spacing(space::SM);
    match typing {
        Some((_, content)) => column![
            cells,
            text_editor(content)
                .id(LINE_FIELD)
                .size(WORD_SIZE)
                .height(Length::Shrink)
                .on_action(|action| editor(EditorMessage::Action(action))),
        ]
        .spacing(space::XS)
        .into(),
        None => cells.into(),
    }
}

/// The open chord, under its line: its name, its arrows, Delete, and Done.
fn chord_panel(editing: &Editing) -> Element<'_, Message> {
    let Some((id, name)) = &editing.open else { return Space::new().into() };
    let is_new = editing.draft.chord(*id).is_none_or(|chord| chord.span.is_none() && chord.name.is_empty());
    let valid = ChordRules::harte(name).is_some();
    let place = editing.draft.place_of(*id);
    let places = editing.draft.places();
    let at = place.and_then(|place| places.iter().position(|other| *other == place));
    let can_left = !is_new && at.is_some_and(|at| at > 0) && place != Some(ChordPlace::Intro);
    let can_right = !is_new && at.is_some_and(|at| at + 1 < places.len());
    let mut panel = row![
        text_input("Am7", name)
            .id(CHORD_FIELD)
            .width(120)
            .on_input(|name| editor(EditorMessage::Name(name)))
            .on_submit(editor(EditorMessage::Done)),
        button(text("←")).style(button::secondary).on_press_maybe(can_left.then_some(editor(EditorMessage::Step(-1)))),
        button(text("→")).style(button::secondary).on_press_maybe(can_right.then_some(editor(EditorMessage::Step(1)))),
        button(text(if is_new { t("Cancel") } else { t("Delete") }))
            .style(if is_new { button::secondary } else { button::danger })
            .on_press(editor(EditorMessage::Delete)),
        button(text(t("Done"))).style(button::primary).on_press_maybe(valid.then_some(editor(EditorMessage::Done))),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if !name.is_empty() && !valid {
        panel =
            panel.push(text(t("Write a chord like C, Am7, or G/B.")).size(size::CALLOUT).style(style::secondary_text));
    }
    container(panel).padding(space::MD).style(style::group).into()
}
