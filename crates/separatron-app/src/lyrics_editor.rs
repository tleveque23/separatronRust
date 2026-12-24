//! The lyrics with their chords while they are edited (Edit, Ctrl+Alt+E on the Lyrics page). A click
//! on a chord opens it under its line: rename, move to the word before or after, or delete it; a drag
//! puts it on another letter, word, or line. + over a word or after a line adds one. A click on a
//! line's words types in it, the caret where it was clicked: Return cuts it in two, Backspace at its
//! start joins it to the line above. Nothing is written until Save. Port of the Mac app's
//! `LyricsEditor`; the lines are drawn by `editor_lines`.

use crate::dialogs::{buttons, sheet};
use crate::editor_lines::{self, Chip, WORD_SIZE};
use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Dialog, Message};
use iced::widget::{
    Column, Space, button, column, container, mouse_area, row, scrollable, text, text_editor, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Task};
use separatron_core::{ChordId, ChordPlace, ChordRules, DraftChord, LineId, LyricsDraft, LyricsFile, LyricsPart};
use separatron_engine::queue;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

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
    /// The line to bring to the top once the lines are laid out: where the lyrics were.
    scroll_to: Option<usize>,
    /// Where each line starts, in the window, and where the scrolled content starts.
    line_tops: Vec<f32>,
    content_top: Option<f32>,
}

impl Editing {
    /// Opened from the lyrics: the line they showed goes to the top, once the lines are laid out.
    fn scroll_if_asked(&mut self) -> Task<Message> {
        let (Some(line), Some(content_top)) = (self.scroll_to, self.content_top) else { return Task::none() };
        let Some(top) = self.line_tops.get(line) else { return Task::none() };
        self.scroll_to = None;
        iced::widget::operation::scroll_to(
            EDITOR_SCROLL,
            iced::widget::scrollable::AbsoluteOffset { x: None, y: Some((top - content_top - space::SM).max(0.0)) },
        )
    }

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
    /// Starts typing in a line, the caret before a letter (`None`: at the end).
    Type(LineId, Option<usize>),
    Action(text_editor::Action),
    EndTyping,
    /// Adds a chord on a word, after a line (`word` `None`), or before the first line (`line` `None`).
    Add(Option<usize>, Option<usize>),
    Open(ChordId),
    /// A chord dragged to another place.
    Move(ChordId, ChordPlace),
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
    /// Where each line starts, once laid out.
    LineTops(Vec<f32>),
    Scrolled(iced::widget::scrollable::Viewport),
}

/// The editor's scrollable, to open it where the lyrics were.
pub const EDITOR_SCROLL: &str = "lyrics-editor";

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
                let offset = self.song(id).map_or(0, separatron_library::Song::chord_offset);
                let draft = LyricsDraft::with_capo(&lyrics, &chords.unwrap_or_default(), offset);
                // It opens at the first line the lyrics showed.
                let scroll_to = self.lyrics_top.filter(|(song, line)| *song == id && *line > 0).map(|(_, line)| line);
                self.editor_top = None;
                self.editing = Some(Editing {
                    song: id,
                    draft,
                    typing: None,
                    open: None,
                    scroll_to,
                    line_tops: Vec::new(),
                    content_top: None,
                });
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
            EditorMessage::LineTops(tops) => {
                let Some(editing) = self.editing.as_mut() else { return Task::none() };
                editing.line_tops = tops;
                return editing.scroll_if_asked();
            }
            EditorMessage::Scrolled(viewport) => {
                let Some(editing) = self.editing.as_mut() else { return Task::none() };
                let content_top = viewport.content_bounds().y;
                editing.content_top = Some(content_top);
                // The first line on screen: the lyrics come back there.
                let offset = viewport.absolute_offset().y;
                let line = editing.line_tops.iter().position(|top| top - content_top >= offset - 1.0);
                if let Some(line) = line {
                    self.editor_top = Some((editing.song, line));
                }
                return editing.scroll_if_asked();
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
        let help =
            text(t("Click a chord to change it, drag it to move it, or click + to add one. Click a line to edit its \
             words: Return cuts it in two, Backspace at its start joins it to the line above."))
            .size(size::CALLOUT)
            .style(style::secondary_text);
        let open = editing.open.as_ref().map(|(id, _)| *id);
        let chip = |chord: &DraftChord| Chip {
            id: chord.id,
            name: chord.name.clone(),
            valid: chord.is_valid() || chord.name.is_empty(),
            open: open == Some(chord.id),
        };
        let intro = editing.draft.intro.iter().map(chip).collect();
        let mut panel_under = open.filter(|id| editing.draft.intro.iter().any(|chord| chord.id == *id)).map(|_| None);
        let mut editor_field = None;
        let mut lines = Vec::new();
        for (index, line) in editing.draft.lines.iter().enumerate() {
            let typing = editing.typing.as_ref().filter(|(id, _)| *id == line.id);
            // While the words are typed, the chords follow them.
            let shown = typing.map(|(_, content)| {
                let mut copy = editing.draft.clone();
                copy.set_text(&content.text().replace('\n', " "), index);
                copy.lines[index].clone()
            });
            let shown = shown.as_ref().unwrap_or(line);
            if open.is_some_and(|id| line.chords.iter().chain(&line.trailing).any(|chord| chord.id == id)) {
                panel_under = Some(Some(index));
            }
            let caret = typing.map(|(_, content)| {
                let typed = content.text();
                let offset = |position: text_editor::Position| {
                    typed.split('\n').take(position.line).map(|part| part.len() + 1).sum::<usize>() + position.column
                };
                let cursor = content.cursor();
                (offset(cursor.position), cursor.selection.map(offset))
            });
            if let Some((_, content)) = typing {
                editor_field = Some(
                    text_editor(content)
                        .id(LINE_FIELD)
                        .size(WORD_SIZE)
                        .line_height(iced::Pixels(editor_lines::SLOT))
                        .padding(editor_lines::editor_padding())
                        .height(Length::Shrink)
                        // The widget draws the words, the caret, and the selection.
                        .style(|_, _| text_editor::Style {
                            background: Background::Color(Color::TRANSPARENT),
                            border: Border::default(),
                            placeholder: Color::TRANSPARENT,
                            value: Color::TRANSPARENT,
                            selection: Color::TRANSPARENT,
                        })
                        .on_action(|action| editor(EditorMessage::Action(action)))
                        .into(),
                );
            }
            lines.push(editor_lines::Line {
                id: line.id,
                text: typing.map_or_else(|| shown.text.clone(), |(_, content)| content.text().replace('\n', " ")),
                chords: shown.chords.iter().map(|chord| (chip(chord), chord.word, chord.letter)).collect(),
                trailing: shown.trailing.iter().map(chip).collect(),
                typing: caret,
            });
        }
        let panel = panel_under.map(|under| (under, chord_panel(editing)));
        let body = editor_lines::lines(intro, lines, editor_field, panel);
        let rows = Column::new().spacing(space::XL).push(help).push(body);
        let content = container(rows.max_width(900)).padding(space::SECTION).center_x(Length::Fill);
        // A click outside the words ends the typing.
        mouse_area(
            scrollable(content)
                .style(style::scrollbar)
                .id(EDITOR_SCROLL)
                .on_scroll(|viewport| editor(EditorMessage::Scrolled(viewport)))
                .height(Length::Fill),
        )
        .on_press(editor(EditorMessage::EndTyping))
        .into()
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
                .push(button(text(t("Words"))).style(style::secondary_button).on_press(revert(vec![LyricsPart::Words])))
                .push(
                    button(text(t("Chords"))).style(style::secondary_button).on_press(revert(vec![LyricsPart::Chords])),
                )
                .push(
                    button(text(t("Both")))
                        .style(style::danger_button)
                        .on_press(revert(vec![LyricsPart::Words, LyricsPart::Chords])),
                );
        } else {
            actions = actions.push(
                button(text(t("Revert")))
                    .style(style::danger_button)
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
                        .style(style::secondary_button)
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
    button(text(t("Cancel"))).style(style::secondary_button).on_press(Message::CloseDialog).into()
}

/// What an edit does to the draft.
fn edit(editing: &mut Editing, message: EditorMessage) -> Task<Message> {
    match message {
        EditorMessage::Type(id, caret) => {
            if editing.typing.as_ref().is_some_and(|(typing, _)| *typing == id) {
                return Task::none();
            }
            editing.commit();
            editing.close_chord();
            return start_typing(editing, id, caret);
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
        EditorMessage::Move(id, place) => {
            // The words typed go in first: the place counts their words.
            editing.commit();
            editing.draft.move_chord(id, place);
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
            .style(style::field)
            .id(CHORD_FIELD)
            .width(120)
            .on_input(|name| editor(EditorMessage::Name(name)))
            .on_submit(editor(EditorMessage::Done)),
        button(text("←"))
            .style(style::secondary_button)
            .on_press_maybe(can_left.then_some(editor(EditorMessage::Step(-1)))),
        button(text("→"))
            .style(style::secondary_button)
            .on_press_maybe(can_right.then_some(editor(EditorMessage::Step(1)))),
        button(text(if is_new { t("Cancel") } else { t("Delete") }))
            .style(if is_new { style::secondary_button } else { style::danger_button })
            .on_press(editor(EditorMessage::Delete)),
        button(text(t("Done")))
            .style(style::primary_button)
            .on_press_maybe(valid.then_some(editor(EditorMessage::Done))),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if !name.is_empty() && !valid {
        panel =
            panel.push(text(t("Write a chord like C, Am7, or G/B.")).size(size::CALLOUT).style(style::secondary_text));
    }
    container(panel).padding(space::MD).style(style::group).into()
}
