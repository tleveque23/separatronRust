//! The dialogs over the window: import, delete a song or a playlist, add songs to a playlist, and the
//! files that couldn't be imported. And the banner under the toolbar (Undo, errors).

use crate::detail::preset_picker;
use crate::files::ImportDraft;
use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Message};
use iced::widget::{
    Column, button, center, checkbox, column, container, mouse_area, opaque, row, scrollable, space as gap, text,
    text_input,
};
use iced::{Alignment, Element, Length};
use separatron_core::{LibraryRules, SeparationPreset};
use std::collections::BTreeSet;
use uuid::Uuid;

pub enum Dialog {
    Import(ImportState),
    DeleteSong(Uuid),
    DeletePlaylist(Uuid),
    AddSongs {
        playlist: Uuid,
        chosen: BTreeSet<Uuid>,
    },
    Alert {
        title: String,
        message: String,
    },
    Export(crate::export_sheet::ExportState),
    Pdf(Box<crate::pdf_sheet::PdfState>),
    /// Revert to Original, for this song.
    Revert(Uuid),
    /// Leaving an edit with changes, then this.
    LeaveEdit(Box<crate::Message>),
    Settings(Box<crate::settings::SettingsState>),
    YouTube(Box<crate::youtube_sheet::YouTubeState>),
    /// Help > Separatron Help or Keyboard Shortcuts.
    Help(crate::help::HelpPage),
    /// Tools > Tuner.
    Tuner,
    /// A newer version is out on GitHub.
    Update(separatron_engine::updates::Release),
    /// Change Chord, from a chord diagram.
    Picker(Box<crate::chord_picker::PickerState>),
    /// Find Chords Again on a song whose chords were changed.
    FindChordsAgain(Uuid),
    /// Guess Sections Again, on sections the person changed.
    GuessSections(Uuid),
    /// Rename Section, on a section of the chord grid, with the name being typed.
    RenameSection {
        song: Uuid,
        index: usize,
        name: String,
    },
}

impl Dialog {
    /// The files an import couldn't read.
    pub fn failures(names: Vec<String>) -> Self {
        let title = if names.len() == 1 {
            t("A file couldn’t be imported").to_owned()
        } else {
            crate::tr!("{count} files couldn’t be imported", count = names.len())
        };
        let list: Vec<String> = names.into_iter().take(8).collect();
        let message = format!(
            "{}\n\n{}",
            t("Only readable audio files (MP3, WAV, AIFF, M4A, FLAC, CAF) can be imported."),
            list.join("\n")
        );
        Self::Alert { title, message }
    }
}

/// The import sheet: the title and artist of each file, filled from its tags or its name, and the preset.
pub struct ImportState {
    pub drafts: Vec<ImportDraft>,
    pub preset: SeparationPreset,
    /// Files that could not be read, shown once the sheet closes.
    pub failures: Vec<String>,
}

impl ImportState {
    pub fn is_ready(&self) -> bool {
        self.drafts.iter().all(|draft| !LibraryRules::clean_text(&draft.title).is_empty())
    }
}

impl App {
    pub(crate) fn dialog_view<'a>(&'a self, dialog: &'a Dialog) -> Element<'a, Message> {
        let content: Element<'a, Message> = match dialog {
            Dialog::Import(state) => self.import_sheet(state),
            Dialog::DeleteSong(id) => {
                let title = self.song(*id).map(|song| song.title.as_str()).unwrap_or("");
                confirm(
                    crate::tr!("Delete “{title}”?", title = title),
                    t("The file and its tracks go to the trash. Undo puts them back.").to_owned(),
                    t("Delete"),
                    Message::ConfirmDelete(*id),
                )
            }
            Dialog::DeletePlaylist(id) => {
                let name =
                    self.playlists.iter().find(|playlist| playlist.id == *id).map(|p| p.name.as_str()).unwrap_or("");
                confirm(
                    crate::tr!("Delete the playlist “{name}”?", name = name),
                    t("The songs stay in the library.").to_owned(),
                    t("Delete"),
                    Message::ConfirmDeletePlaylist(*id),
                )
            }
            Dialog::AddSongs { playlist, chosen } => self.add_songs(*playlist, chosen),
            Dialog::Export(state) => self.export_sheet(state),
            Dialog::Pdf(state) => self.pdf_sheet(state),
            Dialog::Revert(id) => self.revert_sheet(*id),
            Dialog::Picker(state) => self.picker_sheet(state),
            Dialog::FindChordsAgain(id) => confirm(
                t("Find the chords again?").to_owned(),
                t("The chords you changed in this song will be lost. The guitar positions you chose stay.").to_owned(),
                t("Find Again"),
                Message::ConfirmFindChords(*id),
            ),
            Dialog::GuessSections(_) => confirm(
                t("Guess the sections again?").to_owned(),
                t("The sections you changed in this song will be lost.").to_owned(),
                t("Guess Again"),
                Message::Grid(crate::chord_grid::GridMessage::GuessAgain),
            ),
            Dialog::LeaveEdit(_) => self.leave_sheet(),
            Dialog::RenameSection { name, .. } => self.rename_section_sheet(name),
            Dialog::Settings(state) => self.settings_sheet(state),
            Dialog::Help(page) => self.help_sheet(*page),
            Dialog::Tuner => self.tuner_sheet(),
            Dialog::YouTube(state) => self.youtube_sheet(state),
            Dialog::Update(release) => sheet(
                column![
                    text(crate::tr!(
                        "Separatron {version} is available",
                        version = release.tag.trim_start_matches(['v', 'V'])
                    ))
                    .size(size::HEADLINE),
                    text(crate::tr!(
                        "You have version {installed}. Download the new one from its page on GitHub.",
                        installed = env!("CARGO_PKG_VERSION")
                    ))
                    .style(style::secondary_text),
                    buttons(
                        Some((t("Later"), Message::CloseDialog)),
                        (t("Download"), Some(Message::OpenRelease(release.page.clone())))
                    ),
                ]
                .spacing(space::MD)
                .into(),
            ),
            Dialog::Alert { title, message } => sheet(
                column![
                    text(title.as_str()).size(size::HEADLINE),
                    text(message.as_str()).style(style::secondary_text),
                    buttons(None, ("OK", Some(Message::CloseDialog))),
                ]
                .spacing(space::MD)
                .into(),
            ),
        };
        opaque(mouse_area(center(opaque(content)).style(style::backdrop)).on_press(Message::CloseDialog))
    }

    fn import_sheet<'a>(&'a self, state: &'a ImportState) -> Element<'a, Message> {
        let files = state.drafts.iter().enumerate().fold(Column::new().spacing(space::MD), |list, (index, draft)| {
            list.push(
                container(
                    column![
                        text(format!("♪ {}", draft.file_name())).size(size::CALLOUT).style(style::secondary_text),
                        text_input(t("Title"), &draft.title)
                            .style(style::field)
                            .on_input(move |title| Message::DraftTitle(index, title))
                            .on_submit(Message::ConfirmImport)
                            .padding([space::XS, space::SM]),
                        text_input(t("Artist"), &draft.artist)
                            .style(style::field)
                            .on_input(move |artist| Message::DraftArtist(index, artist))
                            .on_submit(Message::ConfirmImport)
                            .padding([space::XS, space::SM]),
                    ]
                    .spacing(space::SM),
                )
                .padding(space::MD)
                .style(style::group),
            )
        });
        let count = state.drafts.len();
        let label = if count == 1 {
            t("Import and Separate").to_owned()
        } else {
            crate::tr!("Import {count} Songs and Separate", count = count)
        };
        let content = column![
            text(if count == 1 {
                t("Import a Song").to_owned()
            } else {
                crate::tr!("Import {count} Songs", count = count)
            })
            .size(size::HEADLINE),
            scrollable(files).style(style::scrollbar).height(Length::Shrink),
            text(t("Separation")).size(size::CALLOUT),
            preset_picker(state.preset, Message::ImportPreset),
            self.preset_footnote(state.preset, Alignment::Start),
            buttons(
                Some((t("Cancel"), Message::CloseDialog)),
                (&label, state.is_ready().then_some(Message::ConfirmImport))
            ),
        ]
        .spacing(space::MD);
        sheet(container(content).max_height(640).into())
    }

    fn add_songs(&self, playlist: Uuid, chosen: &BTreeSet<Uuid>) -> Element<'_, Message> {
        let inside = self.playlist_songs.get(&playlist).cloned().unwrap_or_default();
        let missing: Vec<_> = self.songs.iter().filter(|song| !inside.contains(&song.id)).collect();
        let name = self.playlists.iter().find(|p| p.id == playlist).map(|p| p.name.as_str()).unwrap_or("");
        let list: Element<'_, Message> = if missing.is_empty() {
            text(t("Every song of the library is in this playlist.")).style(style::secondary_text).into()
        } else {
            let rows = missing.into_iter().fold(Column::new().spacing(space::SM), |rows, song| {
                let label = if song.artist.is_empty() {
                    song.title.clone()
                } else {
                    format!("{} · {}", song.title, song.artist)
                };
                let id = song.id;
                rows.push(
                    checkbox(chosen.contains(&id)).label(label).on_toggle(move |on| Message::AddSongsToggled(id, on)),
                )
            });
            scrollable(rows).style(style::scrollbar).height(Length::Shrink).into()
        };
        let label = match chosen.len() {
            0 | 1 => t("Add").to_owned(),
            count => crate::tr!("Add {count} Songs", count = count),
        };
        sheet(
            container(
                column![
                    text(crate::tr!("Add Songs to “{name}”", name = name)).size(size::HEADLINE),
                    list,
                    buttons(
                        Some((t("Cancel"), Message::CloseDialog)),
                        (&label, (!chosen.is_empty()).then_some(Message::ConfirmAddSongs))
                    ),
                ]
                .spacing(space::MD),
            )
            .max_height(560)
            .into(),
        )
    }
}

/// A dialog's box.
pub(crate) fn sheet(content: Element<'_, Message>) -> Element<'_, Message> {
    container(content).padding(space::XL).width(style::width::DIALOG).style(style::dialog).into()
}

/// Cancel, then the default button, on the right.
pub(crate) fn buttons<'a>(cancel: Option<(&'a str, Message)>, main: (&str, Option<Message>)) -> Element<'a, Message> {
    let mut row = row![gap().width(Length::Fill)].spacing(space::MD);
    if let Some((label, message)) = cancel {
        row = row.push(button(text(label)).style(style::secondary_button).on_press(message));
    }
    row.push(button(text(main.0.to_owned())).style(style::primary_button).on_press_maybe(main.1)).into()
}

/// A question with a destructive answer.
fn confirm(title: String, message: String, action: &str, on_confirm: Message) -> Element<'static, Message> {
    sheet(
        column![
            text(title).size(size::HEADLINE),
            text(message).style(style::secondary_text),
            row![
                gap().width(Length::Fill),
                button(text(t("Cancel"))).style(style::secondary_button).on_press(Message::CloseDialog),
                button(text(action.to_owned())).style(style::danger_button).on_press(on_confirm),
            ]
            .spacing(space::MD),
        ]
        .spacing(space::MD)
        .into(),
    )
}

/// A line of news with one button, across the top of a column.
pub fn banner(message: String, action: &str, on_press: Message) -> Element<'static, Message> {
    container(
        row![
            text(message).size(size::CALLOUT).width(Length::Fill),
            button(text(action.to_owned()).size(size::CALLOUT))
                .style(style::secondary_button)
                .padding([2.0, space::SM])
                .on_press(on_press),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center),
    )
    .padding([space::SM, space::MD])
    .width(Length::Fill)
    .style(style::bar)
    .into()
}
