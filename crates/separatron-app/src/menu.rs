//! The menu bar at the top of the window: File, Edit, Song, Playback, Track, View, Tools, Help. Every action of the
//! app is in a menu, with its keyboard shortcut. Port of the Mac app's `commands` in `App.swift`.

use crate::chord_grid::GridMessage;
use crate::i18n::t;
use crate::lyrics_editor::EditorMessage;
use crate::lyrics_view::DetailMode;
use crate::mixer::{MixerMessage, SKIP_SECONDS, TrackGroup};
use crate::settings::SettingsMessage;
use crate::style::{self, radius, size, space};
use crate::{App, Message, Page};
use iced::widget::{Column, Row, Space, button, column, container, mouse_area, opaque, row, rule, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};
use separatron_core::{MixRules, SeparationPreset, SeparationState};

/// The bar's height.
pub const BAR_HEIGHT: f32 = 28.0;
const MENU_WIDTH: f32 = 340.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuId {
    File,
    Edit,
    Song,
    Playback,
    Track,
    View,
    Tools,
    Help,
}

impl MenuId {
    pub const ALL: [MenuId; 8] = [
        MenuId::File,
        MenuId::Edit,
        MenuId::Song,
        MenuId::Playback,
        MenuId::Track,
        MenuId::View,
        MenuId::Tools,
        MenuId::Help,
    ];

    pub fn title(self) -> &'static str {
        match self {
            MenuId::File => t("File"),
            // Not the Edit button of the lyrics: "Édition" in French.
            MenuId::Edit if crate::i18n::is_french() => "Édition",
            MenuId::Edit => "Edit",
            MenuId::Song => t("Song"),
            MenuId::Playback => t("Playback"),
            MenuId::Track => t("Track"),
            MenuId::View => t("View"),
            MenuId::Tools => t("Tools"),
            MenuId::Help => t("Help"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum MenuMessage {
    /// Opens a menu, or closes the one open with `None`.
    Open(Option<MenuId>),
    /// The pointer went over a title: that menu opens when another is open.
    Hover(MenuId),
    /// An item was chosen: the menu closes, then this happens.
    Choose(Box<Message>),
}

/// An item of a menu; a separator is `None`.
struct Item {
    label: String,
    shortcut: String,
    message: Option<Message>,
    checked: Option<bool>,
}

/// A shortcut as people read it on this system: "Ctrl+Shift+E", or "⇧⌘E" on a Mac.
fn shortcut(keys: &str) -> String {
    if !cfg!(target_os = "macos") {
        return keys.to_owned();
    }
    let mut out = String::new();
    let mut key = keys;
    for (name, symbol) in [("Ctrl+", "⌘"), ("Alt+", "⌥"), ("Shift+", "⇧")] {
        if let Some(rest) = key.strip_prefix(name) {
            out.push_str(symbol);
            key = rest;
        }
    }
    // The order a Mac shows them in: ⌥⇧⌘.
    let mut symbols: Vec<char> = out.chars().collect();
    symbols.sort_by_key(|symbol| match symbol {
        '⌃' => 0,
        '⌥' => 1,
        '⇧' => 2,
        _ => 3,
    });
    symbols.into_iter().collect::<String>() + key
}

struct Builder {
    entries: Vec<Option<Item>>,
}

impl Builder {
    fn new() -> Self {
        Self { entries: Vec::new() }
    }

    fn item(mut self, label: impl Into<String>, keys: &str, message: Option<Message>) -> Self {
        self.entries.push(Some(Item { label: label.into(), shortcut: shortcut(keys), message, checked: None }));
        self
    }

    fn toggle(mut self, label: impl Into<String>, keys: &str, on: bool, message: Option<Message>) -> Self {
        self.entries.push(Some(Item { label: label.into(), shortcut: shortcut(keys), message, checked: Some(on) }));
        self
    }

    fn entries_from(mut self, items: Vec<Option<Item>>) -> Self {
        self.entries.extend(items);
        self
    }

    fn separator(mut self) -> Self {
        self.entries.push(None);
        self
    }
}

impl App {
    pub(crate) fn handle_menu(&mut self, message: MenuMessage) -> iced::Task<Message> {
        match message {
            MenuMessage::Open(menu) => {
                self.open_menu = if menu == self.open_menu { None } else { menu };
            }
            MenuMessage::Hover(menu) => {
                if self.open_menu.is_some() {
                    self.open_menu = Some(menu);
                }
            }
            MenuMessage::Choose(message) => {
                self.open_menu = None;
                return self.update(*message);
            }
        }
        iced::Task::none()
    }

    /// Add to Playlist: each playlist the song isn't in, then a new one with it.
    fn add_to_playlist_items(&self, song: Option<uuid::Uuid>) -> Vec<Option<Item>> {
        let Some(song) = song else { return Vec::new() };
        let mut items = vec![None];
        for playlist in &self.playlists {
            if self.playlist_songs.get(&playlist.id).is_some_and(|ids| ids.contains(&song)) {
                continue;
            }
            let choice = crate::detail::PlaylistChoice { id: Some(playlist.id), name: playlist.name.clone() };
            items.push(Some(Item {
                label: crate::tr!("Add to “{name}”", name = playlist.name),
                shortcut: String::new(),
                message: Some(Message::AddToPlaylist(choice)),
                checked: None,
            }));
        }
        let choice = crate::detail::PlaylistChoice { id: None, name: t("New Playlist with Song").to_owned() };
        items.push(Some(Item {
            label: t("New Playlist with Song").to_owned(),
            shortcut: String::new(),
            message: Some(Message::AddToPlaylist(choice)),
            checked: None,
        }));
        items
    }

    /// View > Sort by…: the fields, then the order; off on Recent, always the newest first.
    fn sort_items(&self) -> Vec<Option<Item>> {
        use separatron_core::SongSortField;
        let sortable = self.page != Page::Recent;
        let mut items: Vec<Option<Item>> = [
            (SongSortField::DateAdded, t("Sort by Date Added")),
            (SongSortField::Title, t("Sort by Title")),
            (SongSortField::Artist, t("Sort by Artist")),
            (SongSortField::Duration, t("Sort by Duration")),
        ]
        .into_iter()
        .map(|(field, label)| {
            Some(Item {
                label: label.to_owned(),
                shortcut: String::new(),
                message: sortable.then_some(Message::SortSongs(field)),
                checked: Some(sortable && self.song_sort == field),
            })
        })
        .collect();
        for (label, ascending) in [(t("Ascending"), true), (t("Descending"), false)] {
            items.push(Some(Item {
                label: label.to_owned(),
                shortcut: String::new(),
                message: sortable.then_some(Message::SortAscending(ascending)),
                checked: Some(sortable && self.song_sort_ascending == ascending),
            }));
        }
        items
    }

    /// The items of a menu that have a shortcut, and the shortcut, for Help > Keyboard Shortcuts.
    pub(crate) fn shortcuts(&self, menu: MenuId) -> Vec<(String, String)> {
        self.entries(menu)
            .into_iter()
            .flatten()
            .filter(|item| !item.shortcut.is_empty())
            .map(|item| (item.label, item.shortcut))
            .collect()
    }

    fn entries(&self, menu: MenuId) -> Vec<Option<Item>> {
        let song = self.selected_song();
        let id = song.map(|song| song.id);
        let separated = song.is_some_and(|song| song.state == SeparationState::Separated);
        let busy = id.is_some_and(|id| self.snapshot.is_busy(id));
        let editing = self.editing.is_some();
        let tracks = self.mixer.has_tracks() && !editing;
        let playlist = match self.page {
            Page::Playlist(playlist) => Some(playlist),
            _ => None,
        };
        let when = |on: bool, message: Message| on.then_some(message);
        let mixer = |message: MixerMessage| Some(Message::Mixer(message));
        let builder = Builder::new();
        let builder = match menu {
            MenuId::File => builder
                .item(t("Import…"), "Ctrl+O", Some(Message::ChooseFiles))
                .item(
                    t("Import from YouTube…"),
                    "Ctrl+Shift+O",
                    Some(Message::YouTube(crate::youtube_sheet::YouTubeMessage::Open)),
                )
                .item(t("New Playlist"), "Ctrl+N", Some(Message::NewPlaylist))
                .item(t("Add Songs to Playlist…"), "Ctrl+Shift+A", playlist.map(Message::OpenAddSongs))
                .item(t("Rename Playlist"), "", playlist.map(Message::StartRename))
                .item(t("Delete Playlist…"), "", playlist.map(Message::RequestDeletePlaylist))
                .separator()
                .item(t("Export…"), "Ctrl+E", id.filter(|id| self.can_export(*id)).map(Message::OpenExport))
                .item(
                    t("Export Lyrics as PDF or Word…"),
                    "Ctrl+Shift+E",
                    id.filter(|id| self.can_export_pdf(*id)).map(Message::OpenPdf),
                )
                .item(
                    t("Export Chord Grid as PDF…"),
                    "Ctrl+Alt+P",
                    id.filter(|id| self.can_export_grid_pdf(*id)).map(Message::OpenGridPdf),
                )
                .separator()
                .item(t("Settings…"), "Ctrl+,", Some(Message::Settings(SettingsMessage::Open)))
                .separator()
                .item(t("Quit Separatron"), "Ctrl+Q", Some(Message::Quit)),
            MenuId::Edit => builder
                .item(t("Undo Delete"), "Ctrl+Z", when(self.deleted.is_some(), Message::Undo))
                .item(
                    t("Undo Section Change"),
                    "Ctrl+Z",
                    self.can_undo_sections().then_some(Message::Grid(GridMessage::Undo)),
                )
                .item(
                    t("Redo Section Change"),
                    "Ctrl+Shift+Z",
                    self.can_redo_sections().then_some(Message::Grid(GridMessage::Redo)),
                )
                .separator()
                .item(t("Find"), "Ctrl+F", Some(Message::FocusSearch))
                .separator()
                .item(t("Delete Song…"), "Delete", id.map(Message::RequestDelete))
                .item(t("Show in Folder"), "Ctrl+Shift+R", id.map(Message::ShowInFolder))
                .separator()
                .item(
                    t("Remove from Playlist"),
                    "Ctrl+Alt+Delete",
                    playlist.zip(id).map(|(playlist, id)| Message::RemoveFromPlaylist(playlist, id)),
                )
                .entries_from(self.add_to_playlist_items(id)),
            MenuId::Song => {
                let mut builder = builder
                    .item(
                        t("Separate"),
                        "Ctrl+Enter",
                        song.filter(|_| !busy && !editing)
                            .map(|song| Message::Separate(song.id, song.preset.unwrap_or(self.default_preset))),
                    )
                    .separator();
                for preset in SeparationPreset::ALL {
                    let label = crate::tr!("Separate With {preset}", preset = t(preset.display_name()));
                    builder = builder.item(
                        label,
                        "",
                        id.filter(|_| !busy && !editing).map(|id| Message::Separate(id, preset)),
                    );
                }
                let open_chord = self.editing.as_ref().is_some_and(|editing| editing.has_open_chord());
                builder
                    .item(t("Cancel Separation"), "Ctrl+.", id.filter(|_| busy).map(Message::CancelSeparation))
                    .separator()
                    .item(
                        t("Find Chords Again"),
                        "Ctrl+Alt+K",
                        id.filter(|_| separated && !busy && !editing).map(Message::FindChords),
                    )
                    .item(
                        t("Find Lyrics Again"),
                        "Ctrl+Alt+L",
                        id.filter(|_| separated && !busy && !editing).map(Message::FindLyrics),
                    )
                    .item(
                        t("Find Tempo Again"),
                        "Ctrl+Alt+B",
                        when(
                            separated && !busy && self.mixer.can_find_tempo(),
                            Message::Mixer(MixerMessage::FindTempo),
                        ),
                    )
                    .item(
                        t("Set Tempo…"),
                        "Ctrl+Shift+B",
                        when(separated && !busy && !self.mixer.tempo_open, Message::Mixer(MixerMessage::ToggleTempo)),
                    )
                    .item(
                        t("Change Chord…"),
                        "Ctrl+Alt+G",
                        when(self.can_change_chord(), Message::Picker(crate::chord_picker::PickerMessage::Open(None))),
                    )
                    .separator()
                    .item(
                        t("Sections…"),
                        "",
                        when(self.can_change_sections(), Message::Grid(GridMessage::OpenMenuHere)),
                    )
                    .item(
                        t("Split Section Here"),
                        "",
                        self.can_split_here().then_some(Message::Grid(GridMessage::SplitHere)),
                    )
                    .item(
                        t("Merge with Previous"),
                        "",
                        self.section_playing()
                            .filter(|index| *index > 0)
                            .map(|index| Message::Grid(GridMessage::MergeWithPrevious(index))),
                    )
                    .item(
                        t("Merge with Next"),
                        "",
                        self.section_playing()
                            .filter(|index| index + 1 < self.grid.data.sections.len())
                            .map(|index| Message::Grid(GridMessage::MergeWithNext(index))),
                    )
                    .item(
                        t("Rename Section…"),
                        "",
                        self.section_playing().map(|index| Message::Grid(GridMessage::Rename(index))),
                    )
                    .item(
                        t("Guess Sections Again…"),
                        "",
                        when(
                            self.can_change_sections() && self.grid.data.saved,
                            Message::Grid(GridMessage::RequestGuessAgain),
                        ),
                    )
                    .separator()
                    .item(t("Raise Key"), "Ctrl+Alt+Shift+↑", self.can_move_key(1).then_some(Message::MoveKey(1)))
                    .item(t("Lower Key"), "Ctrl+Alt+Shift+↓", self.can_move_key(-1).then_some(Message::MoveKey(-1)))
                    .item(
                        t("Original Key"),
                        "Ctrl+Alt+Shift+0",
                        id.filter(|id| {
                            self.can_set_capo(*id) && self.song(*id).is_some_and(|song| song.key_shift != 0)
                        })
                        .map(|id| Message::SetKey(id, 0)),
                    )
                    .separator()
                    .item(t("Raise Capo"), "Ctrl+Alt+↑", self.can_move_capo(1).then_some(Message::MoveCapo(1)))
                    .item(t("Lower Capo"), "Ctrl+Alt+↓", self.can_move_capo(-1).then_some(Message::MoveCapo(-1)))
                    .item(
                        t("No Capo"),
                        "Ctrl+Alt+0",
                        id.filter(|id| self.can_set_capo(*id) && self.song(*id).is_some_and(|song| song.capo != 0))
                            .map(|id| Message::SetCapo(id, 0)),
                    )
                    .separator()
                    .item(
                        t("Edit Lyrics and Chords"),
                        "Ctrl+Alt+E",
                        when(
                            separated && !editing && self.texts.lyrics.is_some(),
                            Message::Editor(EditorMessage::Start),
                        ),
                    )
                    .item(t("Save Lyrics and Chords"), "Ctrl+S", when(editing, Message::Editor(EditorMessage::Save)))
                    .item(t("Cancel Editing"), "Ctrl+Alt+.", when(editing, Message::Editor(EditorMessage::Cancel)))
                    .item(
                        t("Move Chord Left"),
                        "Ctrl+Alt+←",
                        when(open_chord, Message::Editor(EditorMessage::Step(-1))),
                    )
                    .item(
                        t("Move Chord Right"),
                        "Ctrl+Alt+→",
                        when(open_chord, Message::Editor(EditorMessage::Step(1))),
                    )
                    .item(
                        t("Revert to Original Lyrics and Chords…"),
                        "Ctrl+Alt+Shift+E",
                        id.filter(|id| separated && self.has_original(*id))
                            .map(|_| Message::Editor(EditorMessage::RequestRevert)),
                    )
            }
            MenuId::Playback => {
                let on = |message: MixerMessage| if tracks { mixer(message) } else { None };
                builder
                    .item(
                        if self.mixer.is_playing() { t("Pause") } else { t("Play") },
                        "Space",
                        on(MixerMessage::TogglePlayback),
                    )
                    .item(t("Go to Start"), "Ctrl+←", on(MixerMessage::ReturnToStart))
                    .item(t("Back 5 Seconds"), "←", on(MixerMessage::Skip(-SKIP_SECONDS)))
                    .item(t("Forward 5 Seconds"), "→", on(MixerMessage::Skip(SKIP_SECONDS)))
                    .separator()
                    .item(
                        t("Louder"),
                        "Ctrl+↑",
                        when(tracks && self.mixer.master_volume() < MixRules::MAX_MASTER_VOLUME, Message::Louder),
                    )
                    .item(t("Softer"), "Ctrl+↓", when(tracks && self.mixer.master_volume() > 0.0, Message::Softer))
                    .separator()
                    .item(t("Slower"), "Ctrl+[", on(MixerMessage::Slower))
                    .item(t("Faster"), "Ctrl+]", on(MixerMessage::Faster))
                    .item(t("Normal Speed"), "Ctrl+0", on(MixerMessage::NormalSpeed))
                    .separator()
                    .toggle(t("Loop"), "Ctrl+L", self.mixer.is_looping(), on(MixerMessage::ToggleLoop))
                    .item(t("Set Loop Start"), "I", on(MixerMessage::LoopEdge(true)))
                    .item(t("Set Loop End"), "O", on(MixerMessage::LoopEdge(false)))
                    .item(
                        t("Clear Loop"),
                        "Ctrl+Shift+L",
                        when(tracks && self.mixer.loop_region().is_some(), Message::Mixer(MixerMessage::ClearLoop)),
                    )
                    .separator()
                    .toggle(t("Metronome"), "Ctrl+B", self.mixer.metronome_on(), on(MixerMessage::ToggleMetronome))
                    .toggle(
                        t("Count-In"),
                        "Ctrl+Alt+Shift+B",
                        self.mixer.count_in_on(),
                        on(MixerMessage::ToggleCountIn),
                    )
                    .item(t("Count-In Options"), "", on(MixerMessage::CountInMenu(true)))
            }
            MenuId::Track => {
                let on = |message: MixerMessage| if tracks { mixer(message) } else { None };
                let selected = tracks && self.mixer.selected_stem().is_some();
                builder
                    .item(t("Previous Track"), "Alt+↑", when(tracks, Message::MoveTrack(-1)))
                    .item(t("Next Track"), "Alt+↓", when(tracks, Message::MoveTrack(1)))
                    .separator()
                    .toggle(t("Track On"), "M", self.mixer.selected_is_on(), when(selected, Message::ToggleTrack))
                    .item(t("Solo Track"), "S", when(selected, Message::SoloTrack))
                    .separator()
                    .item(
                        t("Rename Track…"),
                        "Ctrl+Alt+N",
                        self.mixer.selected_stem.and_then(|kind| on(MixerMessage::Rename(kind))),
                    )
                    .item(
                        if self.mixer.selected_grouping() == Some(false) {
                            t("Put Track Back in Group")
                        } else {
                            t("Take Track Out of Group")
                        },
                        "Ctrl+Alt+Shift+J",
                        self.mixer.grouping_action().and_then(on),
                    )
                    .separator()
                    .item(
                        if self.mixer.has_split_guitars() { t("Join the Guitars") } else { t("Split the Guitars…") },
                        "Ctrl+Alt+Shift+G",
                        self.mixer.guitar_action().and_then(on),
                    )
                    .item(
                        if self.mixer.guitars_expanded { t("Hide Guitar Tracks") } else { t("Show Guitar Tracks") },
                        "Ctrl+Shift+J",
                        when(
                            tracks && self.mixer.has_group(TrackGroup::Guitars),
                            Message::Mixer(MixerMessage::ToggleGroup(TrackGroup::Guitars)),
                        ),
                    )
                    .item(
                        if self.mixer.drums_expanded { t("Hide Drum Tracks") } else { t("Show Drum Tracks") },
                        "Ctrl+Shift+D",
                        on(MixerMessage::ToggleGroup(TrackGroup::Drums)),
                    )
                    .separator()
                    .item(t("Turn All Tracks Off"), "Ctrl+Alt+Shift+M", on(MixerMessage::AllOff))
                    .item(t("Turn All Tracks On"), "Ctrl+Shift+M", on(MixerMessage::AllOn))
            }
            MenuId::View => builder
                .toggle(
                    t("Tracks"),
                    "Ctrl+1",
                    self.detail_mode == DetailMode::Tracks,
                    when(separated, Message::ShowDetail(DetailMode::Tracks)),
                )
                .toggle(
                    t("Lyrics"),
                    "Ctrl+2",
                    self.detail_mode == DetailMode::Lyrics,
                    when(separated, Message::ShowDetail(DetailMode::Lyrics)),
                )
                .toggle(
                    t("Chord Grid"),
                    "Ctrl+3",
                    self.detail_mode == DetailMode::Grid,
                    when(separated, Message::ShowDetail(DetailMode::Grid)),
                )
                .separator()
                .toggle(t("Show Chords"), "Ctrl+Shift+K", self.show_chords, Some(Message::ToggleChords))
                .toggle(
                    t("Show Chord Diagrams"),
                    "Ctrl+Shift+G",
                    self.show_chord_diagrams,
                    (self.show_chords || self.detail_mode == DetailMode::Grid).then_some(Message::ToggleChordDiagrams),
                )
                .separator()
                .entries_from(self.sort_items())
                .separator()
                .item(t("Zoom In"), "Ctrl++", when(tracks, Message::Mixer(MixerMessage::ZoomIn)))
                .item(t("Zoom Out"), "Ctrl+-", when(tracks, Message::Mixer(MixerMessage::ZoomOut)))
                .separator()
                .toggle(
                    t("Track Controls"),
                    "Ctrl+T",
                    self.show_track_controls,
                    when(tracks && self.detail_mode != DetailMode::Tracks, Message::ToggleTrackControls),
                )
                .separator()
                .item(
                    if self.show_sidebar { t("Hide Library") } else { t("Show Library") },
                    "Ctrl+Alt+S",
                    Some(Message::ToggleSidebar),
                )
                .item(
                    if self.show_inspector { t("Hide Inspector") } else { t("Show Inspector") },
                    "Ctrl+I",
                    Some(Message::ToggleInspector),
                ),
            MenuId::Tools => {
                builder.item(t("Tuner"), "Ctrl+Shift+T", Some(Message::Tuner(crate::tuner::TunerMessage::Toggle)))
            }
            MenuId::Help => builder
                .item(t("Separatron Help"), "F1", Some(Message::OpenHelp(crate::help::HelpPage::Guide)))
                .item(t("Keyboard Shortcuts"), "Ctrl+/", Some(Message::OpenHelp(crate::help::HelpPage::Shortcuts)))
                .separator()
                .item(t("What’s New in Separatron"), "", Some(Message::OpenHelp(crate::help::HelpPage::WhatsNew)))
                .item(t("About Separatron"), "", Some(Message::OpenHelp(crate::help::HelpPage::About))),
        };
        builder.entries
    }

    fn menu_title(&self, menu: MenuId) -> Element<'_, Message> {
        let open = self.open_menu == Some(menu);
        mouse_area(
            button(text(menu.title()).size(size::CALLOUT))
                .padding([space::XS, space::SM])
                .style(move |theme: &Theme, status| title_style(theme, status, open))
                .on_press(Message::Menu(MenuMessage::Open(Some(menu)))),
        )
        .on_enter(Message::Menu(MenuMessage::Hover(menu)))
        .into()
    }

    /// The bar, in the window's flow.
    pub(crate) fn menu_bar(&self) -> Element<'_, Message> {
        let titles =
            Row::with_children(MenuId::ALL.map(|menu| self.menu_title(menu))).spacing(2).align_y(Alignment::Center);
        container(titles)
            .padding([0.0, space::XS])
            .height(BAR_HEIGHT)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .style(style::sidebar)
            .into()
    }

    /// The open menu, over the window: the titles up to it again (so it sits under its own), and a
    /// ground that closes it when clicked.
    pub(crate) fn menu_overlay(&self) -> Option<Element<'_, Message>> {
        let open = self.open_menu?;
        let close = Message::Menu(MenuMessage::Open(None));
        let ground = column![
            Space::new().height(BAR_HEIGHT),
            opaque(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(close.clone())),
        ];
        let mut titles = Row::new().spacing(2);
        for menu in MenuId::ALL {
            if menu == open {
                titles = titles.push(column![self.menu_title(menu), Space::new().height(2), self.dropdown(menu)]);
                break;
            }
            titles = titles.push(self.menu_title(menu));
        }
        let bar = container(titles).padding(iced::Padding::default().left(space::XS).top((BAR_HEIGHT - 26.0) / 2.0));
        Some(iced::widget::stack![ground, bar].into())
    }

    fn dropdown(&self, menu: MenuId) -> Element<'_, Message> {
        let mut list = Column::new().width(MENU_WIDTH);
        for entry in self.entries(menu) {
            match entry {
                None => {
                    list = list.push(container(rule::horizontal(1)).padding([space::XS, space::SM]));
                }
                Some(Item { label, shortcut, message, checked }) => {
                    let mark = text(if checked == Some(true) { "✓" } else { "" }).size(size::CALLOUT).width(16);
                    let label = text(label).size(size::CALLOUT).width(Length::Fill);
                    let keys = text(shortcut).size(size::CALLOUT).style(style::secondary_text);
                    let line = row![mark, label, keys].spacing(space::XS).align_y(Alignment::Center);
                    list = list.push(
                        button(line)
                            .width(Length::Fill)
                            .padding([space::XS, space::SM])
                            .style(item_style)
                            .on_press_maybe(
                                message.map(|message| Message::Menu(MenuMessage::Choose(Box::new(message)))),
                            ),
                    );
                }
            }
        }
        opaque(container(list).padding(space::XS).style(menu_style))
    }
}

fn title_style(theme: &Theme, status: button::Status, open: bool) -> button::Style {
    let palette = theme.extended_palette();
    let lit = open || matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: lit.then(|| Background::Color(palette.background.strong.color.scale_alpha(0.6))),
        text_color: palette.background.base.text,
        border: Border { radius: radius::SMALL.into(), ..Border::default() },
        ..button::Style::default()
    }
}

pub(crate) fn item_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(palette.primary.base.color)),
            text_color: palette.primary.base.text,
            border: Border { radius: radius::SMALL.into(), ..Border::default() },
            ..button::Style::default()
        },
        button::Status::Disabled => {
            button::Style { text_color: palette.background.base.text.scale_alpha(0.35), ..button::Style::default() }
        }
        button::Status::Active => {
            button::Style { text_color: palette.background.base.text, ..button::Style::default() }
        }
    }
}

fn menu_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        border: Border { color: palette.background.strong.color, width: 1.0, radius: radius::MEDIUM.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.25),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_read_as_on_the_system() {
        if cfg!(target_os = "macos") {
            assert_eq!(shortcut("Ctrl+Alt+Shift+E"), "⌥⇧⌘E");
            assert_eq!(shortcut("Space"), "Space");
        } else {
            assert_eq!(shortcut("Ctrl+Shift+E"), "Ctrl+Shift+E");
        }
    }
}
