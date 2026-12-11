//! The songs of the page: a header with the page's actions, the search field, and the rows.

use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Message, Page};
use iced::widget::{Column, button, center, column, container, row, scrollable, space as gap, text, text_input};
use iced::{Alignment, Element, Length};
use separatron_core::SeparationState;
use separatron_library::Song;

/// About how many characters fit on the first line of a row.
const ROW_CHARACTERS: usize = 26;

/// The title and artist cut to about `limit` characters together, with an ellipsis: the artist first.
pub fn shorten(title: &str, artist: &str, limit: usize) -> (String, String) {
    let count = |text: &str| separatron_core::text::char_count(text);
    let cut = |text: &str, keep: usize| -> String {
        if count(text) <= keep {
            return text.to_owned();
        }
        use unicode_segmentation::UnicodeSegmentation;
        let kept: String = text.graphemes(true).take(keep.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    };
    let title_count = count(title);
    if title_count + count(artist) + 3 <= limit {
        return (title.to_owned(), artist.to_owned());
    }
    if title_count + 3 + 6 <= limit && !artist.is_empty() {
        return (title.to_owned(), cut(artist, limit - title_count - 3));
    }
    (cut(title, limit), String::new())
}

/// The search field, for Ctrl/⌘ F.
pub const SEARCH_FIELD: &str = "search";

impl App {
    pub(crate) fn song_list(&self) -> Element<'_, Message> {
        let title = match self.selected_playlist() {
            Some(playlist) => playlist.name.clone(),
            None if self.page == Page::Recent => t("Recent").to_owned(),
            None => t("All").to_owned(),
        };
        let action: Element<'_, Message> = if self.importing > 0 {
            text(t("Importing…")).size(size::CALLOUT).style(style::secondary_text).into()
        } else if let Some(playlist) = self.selected_playlist() {
            crate::icons::button(
                crate::icons::PLUS,
                t("Add songs from the library (Ctrl/⌘ Shift A)"),
                Some(Message::OpenAddSongs(playlist.id)),
            )
        } else {
            crate::icons::button(crate::icons::PLUS, t("Import songs (Ctrl/⌘ O)"), Some(Message::ChooseFiles))
        };
        let mut header = column![
            row![
                crate::icons::toggle(
                    crate::icons::PANEL_LEFT,
                    if self.show_sidebar {
                        t("Hide the library (Ctrl/⌘ Alt S)")
                    } else {
                        t("Show the library (Ctrl/⌘ Alt S)")
                    },
                    self.show_sidebar,
                    Some(Message::ToggleSidebar)
                ),
                text(title).size(size::HEADLINE).wrapping(text::Wrapping::None).width(Length::Fill),
                action
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center)
        ]
        .spacing(space::XS);
        if let Some(playlist) = self.selected_playlist() {
            header = header.push(
                row![
                    tool(t("Rename"), Message::StartRename(playlist.id)),
                    tool(t("Delete Playlist…"), Message::RequestDeletePlaylist(playlist.id))
                ]
                .spacing(space::XS),
            );
        }
        let search = text_input(t("Title or artist"), &self.search)
            .style(style::search_field)
            .id(SEARCH_FIELD)
            .on_input(Message::Search)
            .padding([space::XS, space::SM]);
        let mut content =
            column![container(column![header, search].spacing(space::SM)).padding([space::SM, space::MD]),];
        if let Some(deleted) = &self.deleted {
            content = content.push(crate::dialogs::banner(
                crate::tr!("“{title}” was deleted.", title = deleted.song.title),
                t("Undo"),
                Message::Undo,
            ));
        }
        let visible = self.visible_songs();
        let body: Element<'_, Message> = if visible.is_empty() {
            self.empty_state()
        } else {
            let rows = visible.into_iter().fold(Column::new().spacing(2), |rows, song| rows.push(self.song_row(song)));
            scrollable(container(rows).padding([space::XS, space::SM]))
                .style(style::scrollbar)
                .height(Length::Fill)
                .into()
        };
        let body = container(body).height(Length::Fill).width(Length::Fill);
        let body = if self.drop_hover {
            body.style(|theme: &iced::Theme| iced::widget::container::Style {
                border: iced::Border {
                    color: theme.palette().primary,
                    width: 2.0,
                    radius: style::radius::MEDIUM.into(),
                },
                ..Default::default()
            })
        } else {
            body
        };
        content.push(body).into()
    }

    fn song_row<'a>(&self, song: &'a Song) -> Element<'a, Message> {
        let selected = self.selection == Some(song.id);
        let (title, artist) = shorten(&song.title, &song.artist, ROW_CHARACTERS);
        let mut first =
            row![text(title).wrapping(text::Wrapping::None).style(style::row_text(selected))].spacing(space::XS);
        if !artist.is_empty() {
            first = first
                .push(text("·").style(style::row_secondary(selected)))
                .push(text(artist).wrapping(text::Wrapping::None).style(style::row_secondary(selected)));
        }
        let second = row![
            text(crate::duration_label(song.duration)).size(size::CALLOUT).style(style::row_secondary(selected)),
            gap().width(Length::Fill),
            text(self.badge(song)).size(size::CALLOUT).style(style::row_secondary(selected)),
        ]
        .spacing(space::XS);
        button(container(column![first, second].spacing(space::XS)).clip(true))
            .style(style::list_row(selected))
            .padding([space::SM, space::SM])
            .width(Length::Fill)
            .on_press(Message::Select(song.id))
            .into()
    }

    /// What a song is doing, in a few words; empty when there is nothing to say.
    fn badge(&self, song: &Song) -> String {
        match song.state {
            SeparationState::Separating if self.snapshot.current == Some(song.id) => {
                crate::tr!(
                    "Separating {percent} %",
                    percent = format!("{:.0}", self.snapshot.progress.fraction() * 100.0)
                )
            }
            SeparationState::Separating => t("Separating").to_owned(),
            SeparationState::Queued => t("Waiting").to_owned(),
            SeparationState::Failed => t("⚠ Failed").to_owned(),
            SeparationState::NotSeparated => t("Not separated").to_owned(),
            SeparationState::Separated => String::new(),
        }
    }

    fn empty_state(&self) -> Element<'_, Message> {
        let (title, description, action): (&str, &str, Option<(&str, Message)>) = if !self.search.is_empty() {
            (t("No Results"), t("No song matches this search."), None)
        } else {
            match self.page {
                Page::All => (
                    t("No Songs"),
                    t("Drag audio files here, import them, or paste a YouTube link (Ctrl/⌘ Shift O)."),
                    Some((t("Import…"), Message::ChooseFiles)),
                ),
                Page::Playlist(id) => (
                    t("No Songs in This Playlist"),
                    t("Add songs from the library, or choose Add to Playlist on a song."),
                    Some((t("Add Songs…"), Message::OpenAddSongs(id))),
                ),
                Page::Recent => (t("No Songs Here"), t("Songs imported in the last week show here."), None),
            }
        };
        unavailable(title, description, action)
    }
}

/// A small button of a header or toolbar.
pub fn tool(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(size::CALLOUT))
        .style(style::toolbar)
        .padding([space::XS, space::SM])
        .on_press(message)
        .into()
}

/// An empty state: a title, a sentence, and maybe one button.
pub fn unavailable<'a>(
    title: &'a str,
    description: &'a str,
    action: Option<(&'a str, Message)>,
) -> Element<'a, Message> {
    let mut content = column![
        text(title).size(size::TITLE),
        text(description).style(style::secondary_text).align_x(Alignment::Center),
    ]
    .spacing(space::SM)
    .align_x(Alignment::Center)
    .max_width(320);
    if let Some((label, message)) = action {
        content = content
            .push(gap().height(space::XS))
            .push(button(text(label)).style(style::primary_button).on_press(message));
    }
    center(content).padding(space::LG).into()
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn long_titles_and_artists_are_cut_with_an_ellipsis() {
        assert_eq!(shorten("Take Five", "Dave Brubeck", 30), ("Take Five".into(), "Dave Brubeck".into()));
        assert_eq!(
            shorten("Au pays des sapins géants", "Les Cowboys Fringants", 30),
            ("Au pays des sapins géants".into(), String::new())
        );
        assert_eq!(
            shorten("High Hope Solo", "Pink Floyd and Friends", 30),
            ("High Hope Solo".into(), "Pink Floyd a…".into())
        );
        assert_eq!(
            shorten("A very very long title that never ends", "", 20),
            ("A very very long ti…".into(), String::new())
        );
    }
}
