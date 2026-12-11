//! The sidebar: the library filters, then the playlists, and New Playlist at the bottom.

use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Message, Page};
use iced::widget::{Column, button, column, container, row, scrollable, space as gap, text, text_input};
use iced::{Alignment, Element, Length};

/// The field of the playlist being renamed.
pub const RENAME_FIELD: &str = "playlist-name";

impl App {
    pub(crate) fn sidebar(&self) -> Element<'_, Message> {
        let mut list = Column::new().spacing(space::XS).push(section(t("Library")));
        list = list.push(self.page_row(Page::All, crate::icons::LIST_MUSIC, t("All"), self.songs.len()));
        let recent = self.songs.iter().filter(|song| song.is_recent(separatron_library::now())).count();
        list = list.push(self.page_row(Page::Recent, crate::icons::CLOCK, t("Recent"), recent));
        if !self.playlists.is_empty() {
            list = list.push(gap().height(space::SM)).push(section(t("Playlists")));
            for playlist in &self.playlists {
                let count = self.playlist_songs.get(&playlist.id).map_or(0, Vec::len);
                let row: Element<'_, Message> = match &self.renaming {
                    Some((id, draft)) if *id == playlist.id => text_input(t("Name"), draft)
                        .style(style::field)
                        .id(RENAME_FIELD)
                        .on_input(Message::RenameEdited)
                        .on_submit(Message::RenameSubmitted)
                        .padding([space::XS, space::SM])
                        .into(),
                    _ => self.page_row(Page::Playlist(playlist.id), crate::icons::MUSIC, &playlist.name, count),
                };
                list = list.push(row);
            }
        }
        let new_playlist = button(
            row![
                crate::icons::icon(crate::icons::PLUS, 14.0),
                text(t("New Playlist")).size(size::CALLOUT).wrapping(text::Wrapping::None)
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center),
        )
        .style(style::toolbar)
        .padding([space::XS, space::SM])
        .on_press(Message::NewPlaylist);
        column![
            scrollable(container(list).padding(space::SM)).style(style::scrollbar).height(Length::Fill),
            container(new_playlist).padding(space::SM),
        ]
        .into()
    }

    fn page_row<'a>(&self, page: Page, icon: char, title: &'a str, count: usize) -> Element<'a, Message> {
        let selected = self.page == page;
        let label = row![
            crate::icons::icon(icon, 16.0).style(style::row_text(selected)),
            text(title).wrapping(text::Wrapping::None).width(Length::Fill).style(style::row_text(selected)),
            text(count.to_string()).size(size::CALLOUT).style(style::row_secondary(selected)),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let row = button(label).style(style::list_row(selected)).padding([space::XS, space::SM]).width(Length::Fill);
        let row = row.on_press(Message::Page(page));
        match page {
            // A double click renames a playlist.
            Page::Playlist(id) => iced::widget::mouse_area(row).on_double_click(Message::StartRename(id)).into(),
            _ => row.into(),
        }
    }
}

fn section(title: &str) -> Element<'_, Message> {
    container(text(title).size(size::CAPTION).style(style::secondary_text)).padding([space::XS, space::SM]).into()
}
