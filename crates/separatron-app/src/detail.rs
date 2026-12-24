//! The song's page: its toolbar, then its tracks, its separation in progress, or the choice of a preset
//! when it has no tracks yet. And the inspector beside it: title, artist, notes, information.

use crate::i18n::t;
use crate::icons;
use crate::lyrics_editor::EditorMessage;
use crate::lyrics_view::DetailMode;
use crate::mixer::{BarForm, MixerMessage};
use crate::song_list::{tool, unavailable};
use crate::style::{self, size, space};
use crate::{App, Message};
use iced::widget::{
    Column, button, center, column, container, progress_bar, row, rule, scrollable, space as gap, text, text_editor,
    text_input,
};
use iced::{Alignment, Element, Length};
use separatron_core::{ChordRules, KeyRules, SeparationPreset, SeparationState};
use separatron_engine::EngineStatus;
use separatron_library::Song;
use uuid::Uuid;

/// The toolbar's height.
pub const TOOLBAR_HEIGHT: f32 = 52.0;

/// A menu of the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarMenu {
    Separate,
    Key,
    Capo,
}

/// The Capo button's width: the same for "No Capo" and "Capo 11", so the toolbar doesn't move.
const CAPO_WIDTH: f32 = 112.0;

/// "No Capo", "Capo 3".
pub fn capo_title(fret: i32) -> String {
    if fret == 0 { t("No Capo").to_owned() } else { crate::tr!("Capo {fret}", fret = fret) }
}

/// The Key button's width: the same for "Key" and "Key +2", so the toolbar doesn't move.
const KEY_WIDTH: f32 = 104.0;

/// Both buttons' width in a narrow window: a shorter title, without the arrow.
const SHORT_WIDTH: f32 = 68.0;

/// The room the toolbar keeps for the song's title before its buttons get shorter.
const TITLE_ROOM: f32 = 100.0;

/// "+2 (A)", "Original Key (G)": the key a song recorded in `recorded` is in, `semitones` from its own.
fn key_title(semitones: i32, recorded: Option<(i32, bool)>) -> String {
    let label = if semitones == 0 { t("Original Key").to_owned() } else { KeyRules::label(semitones) };
    match recorded {
        Some(key) => format!("{label} ({})", KeyRules::name(key, semitones)),
        None => label,
    }
}

/// Printed under the artist: "Transposed +2 · Capo 3"; empty with neither.
pub fn printed_details(song: &Song) -> String {
    let mut details = Vec::new();
    if song.key_shift != 0 {
        details.push(crate::tr!("Transposed {key}", key = KeyRules::label(song.key_shift)));
    }
    if song.capo != 0 {
        details.push(capo_title(song.capo));
    }
    details.join(" · ")
}

/// Tracks, Lyrics, or Chord Grid: icons in one outline, like the Mac app's segmented picker.
fn mode_picker<'a>(mode: DetailMode, enabled: bool) -> Element<'a, Message> {
    let segment = |glyph: char, tip: &'a str, this: DetailMode, first: bool, last: bool| {
        iced::widget::tooltip(
            button(icons::icon(glyph, 16.0))
                .padding([5.0, 12.0])
                .style(style::segment(mode == this, first, last))
                .on_press_maybe(enabled.then_some(Message::ShowDetail(this))),
            container(text(tip).size(size::CALLOUT)).padding(space::SM).style(style::tooltip),
            iced::widget::tooltip::Position::Bottom,
        )
    };
    row![
        segment(icons::SLIDERS, t("Show the tracks (Ctrl/⌘ 1)"), DetailMode::Tracks, true, false),
        segment(icons::QUOTE, t("Show the lyrics with their chords (Ctrl/⌘ 2)"), DetailMode::Lyrics, false, false),
        segment(icons::GRID, crate::chord_grid::mode_tip(), DetailMode::Grid, false, true),
    ]
    .into()
}

/// A preset in the Separate menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetChoice(pub SeparationPreset);

impl std::fmt::Display for PresetChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t(self.0.display_name()))
    }
}

/// A playlist in the Add to Playlist menu; `None` makes a new one with the song.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistChoice {
    pub id: Option<Uuid>,
    pub name: String,
}

impl std::fmt::Display for PlaylistChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// A toolbar menu of choices, a check on the one in use: (title, in use, what it does).
fn checked_list<'a>(choices: impl Iterator<Item = (String, bool, Message)>) -> Element<'a, Message> {
    let mut list = Column::new().width(180).spacing(2);
    for (title, current, message) in choices {
        let line = row![icons::icon(if current { icons::CHECK } else { ' ' }, 14.0), text(title).size(size::CALLOUT)]
            .spacing(space::SM)
            .align_y(Alignment::Center);
        list = list.push(
            button(line)
                .width(Length::Fill)
                .padding([space::XS, space::SM])
                .style(crate::menu::item_style)
                .on_press(Message::ToolbarChoose(Box::new(message))),
        );
    }
    container(list).padding(space::XS).style(style::popover).into()
}

impl App {
    pub(crate) fn detail(&self) -> Element<'_, Message> {
        let Some(song) = self.selected_song() else {
            return unavailable(t("No Song Chosen"), t("Choose a song in the list to see and mix its tracks."), None);
        };
        let busy = self.snapshot.is_busy(song.id);
        let body: Element<'_, Message> = match song.state {
            SeparationState::Separated if !busy && self.detail_mode == DetailMode::Lyrics => self.lyrics_page(song),
            SeparationState::Separated if !busy && self.detail_mode == DetailMode::Grid => self.grid_page(song),
            SeparationState::Separated if !busy => {
                // The chord diagrams under the lanes, with the chords shown; the level meter at the right of both.
                let mut left = column![self.mixer.lane_list().map(Message::Mixer)];
                if self.show_chords {
                    left = left.push(self.chord_diagrams(song));
                }
                let lanes = row![left, rule::vertical(1), self.mixer.level_meter().map(Message::Mixer),];
                let mut page = column![self.mixer.transport().map(Message::Mixer), rule::horizontal(1), lanes];
                if self.show_chords {
                    page = page.push(rule::horizontal(1)).push(self.chord_bar(song));
                }
                page.into()
            }
            SeparationState::Queued | SeparationState::Separating => self.progress_view(song),
            _ if busy => self.progress_view(song),
            _ => column![self.mixer.transport().map(Message::Mixer), rule::horizontal(1), self.separate_view(song),]
                .into(),
        };
        let page = column![self.toolbar_bar(song), rule::horizontal(1), body];
        // The count before the song, over the page; the clicks go through it.
        let page: Element<'_, Message> = match self.mixer.count_number() {
            Some(number) if !busy => iced::widget::stack![page, number.map(Message::Mixer)].into(),
            _ => page.into(),
        };
        if let Some(menu) = self.toolbar_overlay(song) {
            return iced::widget::stack![page, menu].into();
        }
        if self.mixer.tempo_open && !busy {
            return iced::widget::stack![page, self.tempo_overlay(song)].into();
        }
        if self.mixer.count_in_open && !busy {
            return iced::widget::stack![page, self.count_in_overlay(song)].into();
        }
        page
    }

    fn toolbar_bar<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        container(iced::widget::responsive(move |page| self.toolbar(song, self.is_narrow(song, page.width))))
            .height(TOOLBAR_HEIGHT)
            .into()
    }

    /// The Key and Capo buttons get shorter when the toolbar has no room for them and the song's title.
    fn is_narrow(&self, song: &Song, width: f32) -> bool {
        // Separate, Export, Chords, the tuner and the inspector; Edit and PDF, or PDF alone.
        let icons = match self.detail_mode {
            _ if song.state != SeparationState::Separated => 5.0,
            DetailMode::Tracks => 5.0,
            DetailMode::Lyrics => 7.0,
            DetailMode::Grid => 6.0,
        };
        let modes = 3.0 * (16.0 + 2.0 * 12.0);
        let buttons = modes + icons * (icons::SIZE + 14.0) + KEY_WIDTH + CAPO_WIDTH + (icons + 2.0) * space::SM;
        width < 2.0 * space::LG + TITLE_ROOM + space::MD + buttons
    }

    fn toolbar<'a>(&'a self, song: &'a Song, narrow: bool) -> Element<'a, Message> {
        let titles = column![
            text(song.title.as_str()).size(size::HEADLINE).wrapping(text::Wrapping::None),
            text(song.artist.as_str()).size(size::CALLOUT).style(style::secondary_text).wrapping(text::Wrapping::None),
        ]
        .width(Length::Fill)
        .clip(true);
        let separated = song.state == SeparationState::Separated;
        let actions: Element<'a, Message> = if self.is_editing(song.id) {
            let valid = self.editing.as_ref().is_some_and(|editing| editing.draft.is_valid());
            let editor = |message: EditorMessage| Message::Editor(message);
            let mut actions = row![].spacing(space::SM).align_y(Alignment::Center);
            if self.has_original(song.id) {
                actions = actions.push(tool(t("Revert to Original…"), editor(EditorMessage::RequestRevert)));
            }
            actions
                .push(
                    button(text(t("Cancel")).size(size::CALLOUT))
                        .style(style::secondary_button)
                        .on_press(editor(EditorMessage::Cancel)),
                )
                .push(
                    button(text(t("Save")).size(size::CALLOUT))
                        .style(style::primary_button)
                        .on_press_maybe(valid.then_some(editor(EditorMessage::Save))),
                )
                .into()
        } else {
            let mut actions =
                row![mode_picker(self.detail_mode, separated)].spacing(space::SM).align_y(Alignment::Center);
            if self.detail_mode == DetailMode::Lyrics && separated {
                actions = actions
                    .push(icons::button(
                        icons::PENCIL,
                        t("Edit the lyrics and chords (Ctrl/⌘ Alt E)"),
                        self.can_edit_lyrics(song.id).then_some(Message::Editor(EditorMessage::Start)),
                    ))
                    .push(icons::button(
                        icons::FILE_TEXT,
                        t("Export the lyrics and chords as a PDF or a Word document (Ctrl/⌘ Shift E)"),
                        self.can_export_pdf(song.id).then_some(Message::OpenPdf(song.id)),
                    ));
            }
            if self.detail_mode == DetailMode::Grid && separated {
                actions = actions.push(icons::button(
                    icons::FILE_TEXT,
                    t("Export the chord grid as a PDF (Ctrl/⌘ Alt P)"),
                    self.can_export_grid_pdf(song.id).then_some(Message::OpenGridPdf(song.id)),
                ));
            }
            let separate = if self.snapshot.is_busy(song.id) {
                icons::button(icons::STOP, t("Cancel Separation (Ctrl/⌘ .)"), Some(Message::CancelSeparation(song.id)))
            } else {
                icons::toggle(
                    icons::LAYERS,
                    t("Separate again with another preset"),
                    self.toolbar_menu == Some(ToolbarMenu::Separate),
                    Some(Message::ToolbarMenu(Some(ToolbarMenu::Separate))),
                )
            };
            actions
                .push(separate)
                .push(icons::button(
                    icons::SHARE,
                    t("Export the tracks or the mix (Ctrl/⌘ E)"),
                    self.can_export(song.id).then_some(Message::OpenExport(song.id)),
                ))
                .push(icons::toggle(
                    icons::CHORDS,
                    if self.show_chords {
                        t("Hide the chords (Ctrl/⌘ Shift K)")
                    } else {
                        t("Show the chords under the tracks (Ctrl/⌘ Shift K)")
                    },
                    self.show_chords,
                    Some(Message::ToggleChords),
                ))
                .push(self.key_button(song, narrow))
                .push(self.capo_button(song, narrow))
                .push(icons::tuning_fork(
                    t("Tune a guitar or a ukulele with the microphone (Ctrl/⌘ Shift T)"),
                    Some(Message::Tuner(crate::tuner::TunerMessage::Toggle)),
                ))
                .push(icons::toggle(
                    icons::PANEL_RIGHT,
                    if self.show_inspector {
                        t("Hide Inspector (Ctrl/⌘ I)")
                    } else {
                        t("Show Inspector (Ctrl/⌘ I)")
                    },
                    self.show_inspector,
                    Some(Message::ToggleInspector),
                ))
                .into()
        };
        container(row![titles, actions].spacing(space::MD).align_y(Alignment::Center))
            .padding([0.0, space::LG])
            .height(TOOLBAR_HEIGHT)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
    }

    /// The Separate menu under its toolbar button: the presets, each with what it gives.
    fn separate_menu<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let mut list = Column::new().width(320).spacing(2);
        for preset in SeparationPreset::ALL {
            let current = song.preset == Some(preset) && song.state == SeparationState::Separated;
            let line = column![
                text(t(preset.display_name())).size(size::CALLOUT),
                text(t(preset.summary())).size(size::CAPTION).style(style::secondary_text),
            ]
            .spacing(2);
            let line = row![icons::icon(if current { icons::CHECK } else { ' ' }, 14.0), line]
                .spacing(space::SM)
                .align_y(Alignment::Center);
            list = list.push(
                button(line)
                    .width(Length::Fill)
                    .padding([space::XS, space::SM])
                    .style(crate::menu::item_style)
                    .on_press(Message::ToolbarChoose(Box::new(Message::Separate(song.id, preset)))),
            );
        }
        container(list).padding(space::XS).style(style::popover).into()
    }

    // Capo

    /// The capo can move on a song, but not while lyrics are edited.
    pub(crate) fn can_set_capo(&self, id: Uuid) -> bool {
        self.song(id).is_some() && self.editing.is_none()
    }

    /// Song > Raise Capo (+1) and Lower Capo (-1), on the selected song.
    pub(crate) fn can_move_capo(&self, frets: i32) -> bool {
        self.selected_song()
            .is_some_and(|song| self.can_set_capo(song.id) && ChordRules::CAPO_FRETS.contains(&(song.capo + frets)))
    }

    /// Puts the capo of a song on a fret (0 takes it off).
    pub(crate) fn set_capo(&mut self, id: Uuid, fret: i32) {
        if !self.can_set_capo(id) {
            return;
        }
        let fret = fret.clamp(*ChordRules::CAPO_FRETS.start(), *ChordRules::CAPO_FRETS.end());
        if self.library.set_capo(id, fret).is_ok()
            && let Some(song) = self.songs.iter_mut().find(|song| song.id == id)
        {
            song.capo = fret;
        }
    }

    pub(crate) fn move_capo(&mut self, frets: i32) {
        if let Some(song) = self.selected_song().filter(|_| self.can_move_capo(frets)) {
            let (id, fret) = (song.id, song.capo + frets);
            self.set_capo(id, fret);
        }
    }

    /// The Capo button: where the capo is, in words, and a menu of the frets under it.
    fn capo_button<'a>(&'a self, song: &'a Song, narrow: bool) -> Element<'a, Message> {
        self.word_button(
            if narrow && song.capo == 0 { t("Capo").to_owned() } else { capo_title(song.capo) },
            if narrow { None } else { Some(CAPO_WIDTH) },
            ToolbarMenu::Capo,
            self.can_set_capo(song.id),
            t("Put a capo on a fret: the chords show the shapes to play (Ctrl/⌘ Alt ↑ ↓)"),
        )
    }

    /// A toolbar button in words that opens a menu; without a `width`, the short one of a narrow window.
    fn word_button<'a>(
        &self,
        title: String,
        width: Option<f32>,
        menu: ToolbarMenu,
        enabled: bool,
        tip: &'a str,
    ) -> Element<'a, Message> {
        let open = self.toolbar_menu == Some(menu);
        let mut label = row![text(title).size(size::CALLOUT)].spacing(space::XS).align_y(Alignment::Center);
        if width.is_some() {
            label = label.push(icons::icon(icons::CHEVRON_DOWN, 12.0));
        }
        let button = button(container(label).center_x(Length::Fill))
            .width(width.unwrap_or(SHORT_WIDTH))
            .padding([5.0, 7.0])
            .style(style::icon_toggle(open))
            .on_press_maybe(enabled.then_some(Message::ToolbarMenu(Some(menu))));
        icons::tip_over(button, tip, icons::TipPosition::Bottom)
    }

    /// The frets under the Capo button, with a check on the capo's.
    fn capo_menu<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let frets = ChordRules::CAPO_FRETS;
        checked_list(frets.map(|fret| (capo_title(fret), fret == song.capo, Message::SetCapo(song.id, fret))))
    }

    // Key

    /// Song > Raise Key (+1) and Lower Key (-1), on the selected song.
    pub(crate) fn can_move_key(&self, semitones: i32) -> bool {
        self.selected_song()
            .is_some_and(|song| self.can_set_capo(song.id) && KeyRules::RANGE.contains(&(song.key_shift + semitones)))
    }

    /// Moves a song `semitones` from its own key, its chords with it; it plays on in the new key. Like the
    /// capo, not while lyrics are edited: their chords are shown in that key.
    pub(crate) fn set_key(&mut self, id: Uuid, semitones: i32) {
        if !self.can_set_capo(id) {
            return;
        }
        let semitones = KeyRules::clamped(semitones);
        if self.library.set_key_shift(id, semitones).is_ok()
            && let Some(song) = self.songs.iter_mut().find(|song| song.id == id)
        {
            song.key_shift = semitones;
            if self.mixer.song() == Some(id) {
                self.mixer.set_key(semitones);
            }
        }
    }

    pub(crate) fn move_key(&mut self, semitones: i32) {
        if let Some(song) = self.selected_song().filter(|_| self.can_move_key(semitones)) {
            let (id, moved) = (song.id, song.key_shift + semitones);
            self.set_key(id, moved);
        }
    }

    /// The Key button: how far the song is from its own key, and a menu of the keys under it.
    fn key_button<'a>(&'a self, song: &'a Song, narrow: bool) -> Element<'a, Message> {
        let title = match song.key_shift {
            0 => t("Key").to_owned(),
            key if narrow => KeyRules::label(key),
            key => crate::tr!("Key {key}", key = KeyRules::label(key)),
        };
        self.word_button(
            title,
            if narrow { None } else { Some(KEY_WIDTH) },
            ToolbarMenu::Key,
            self.can_set_capo(song.id),
            t("Play the song in another key, its chords too; the drums stay as they are (Ctrl/⌘ Alt Shift ↑ ↓)"),
        )
    }

    /// The keys under the Key button, the highest first, with a check on the song's.
    fn key_menu<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let keys = KeyRules::RANGE.rev();
        checked_list(
            keys.map(|key| {
                (key_title(key, self.texts.recorded_key), key == song.key_shift, Message::SetKey(song.id, key))
            }),
        )
    }

    /// The toolbar's open menu over the page, under its button; a click elsewhere closes it.
    fn toolbar_overlay<'a>(&'a self, song: &'a Song) -> Option<Element<'a, Message>> {
        let menu = self.toolbar_menu?;
        let overlay = iced::widget::responsive(move |page| {
            let icon_button = icons::SIZE + 14.0;
            let narrow = self.is_narrow(song, page.width);
            let (key, capo) = if narrow { (SHORT_WIDTH, SHORT_WIDTH) } else { (KEY_WIDTH, CAPO_WIDTH) };
            let (content, right) = match menu {
                // Export, Chords, Key, Capo, the tuner and the inspector are to the right of Separate.
                ToolbarMenu::Separate => {
                    (self.separate_menu(song), space::LG + 4.0 * icon_button + key + capo + 6.0 * space::SM)
                }
                // Capo, the tuner and the inspector are to the right of Key.
                ToolbarMenu::Key => (self.key_menu(song), space::LG + 2.0 * icon_button + capo + 3.0 * space::SM),
                // The tuner and the inspector are to the right of Capo.
                ToolbarMenu::Capo => (self.capo_menu(song), space::LG + 2.0 * (icon_button + space::SM)),
            };
            let close = iced::widget::mouse_area(gap::Space::new().width(Length::Fill).height(Length::Fill))
                .on_press(Message::ToolbarMenu(None));
            let placed = container(iced::widget::opaque(content))
                .width(Length::Fill)
                .align_right(Length::Fill)
                .padding(iced::Padding::default().right(right).top(TOOLBAR_HEIGHT));
            iced::widget::stack![iced::widget::opaque(close), placed].into()
        });
        Some(overlay.into())
    }

    /// The tempo panel over the page, under the tempo in the transport bar; a click elsewhere closes it.
    fn tempo_overlay<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let zoom = self.bar_zooms(song);
        iced::widget::responsive(move |page| {
            under_bar(self.mixer.tempo_panel(), BarForm::fit(page.width, zoom).tempo_right(), MixerMessage::CloseTempo)
        })
        .into()
    }

    /// The count-in's menu over the page, under its button in the transport bar.
    fn count_in_overlay<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let zoom = self.bar_zooms(song);
        iced::widget::responsive(move |page| {
            let right = BarForm::fit(page.width, zoom).count_in_right();
            under_bar(self.mixer.count_in_menu(), right, MixerMessage::CountInMenu(false))
        })
        .into()
    }

    /// The transport bar has the zoom buttons: over the lanes, and before the separation.
    fn bar_zooms(&self, song: &Song) -> bool {
        song.state != SeparationState::Separated || self.detail_mode == DetailMode::Tracks
    }

    /// A song with no tracks yet, or whose separation failed.
    fn separate_view<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let chosen = self.separate_preset.or(song.preset).unwrap_or(self.default_preset);
        let failed = song.state == SeparationState::Failed;
        let mut content = Column::new()
            .spacing(space::MD)
            .align_x(Alignment::Center)
            .max_width(440)
            .push(text(if failed { t("Separation Failed") } else { t("Not Separated Yet") }).size(size::TITLE));
        match (&song.last_error, failed) {
            (Some(error), true) => {
                content = content.push(
                    container(
                        scrollable(text(error.as_str()).size(size::CALLOUT).style(style::secondary_text))
                            .style(style::scrollbar),
                    )
                    .max_height(140),
                )
            }
            _ => {
                content = content.push(
                    text(t("This song has no tracks yet. Choose how many to extract.")).style(style::secondary_text),
                )
            }
        }
        content = content
            .push(preset_picker(chosen, Message::ChoosePreset))
            .push(
                button(text(if failed { t("Try Again") } else { t("Separate") }).size(size::HEADLINE))
                    .style(style::primary_button)
                    .padding([space::SM, space::XL])
                    .on_press(Message::Separate(song.id, chosen)),
            )
            .push(self.preset_footnote(chosen, Alignment::Center));
        center(content).padding(space::SECTION).into()
    }

    /// A song waiting in the queue or being separated.
    fn progress_view<'a>(&'a self, song: &'a Song) -> Element<'a, Message> {
        let current = self.snapshot.current == Some(song.id);
        let mut content = Column::new()
            .spacing(space::LG)
            .align_x(Alignment::Center)
            .max_width(400)
            .push(text(if current { t("Separating") } else { t("Waiting") }).size(size::TITLE));
        if current {
            let progress = &self.snapshot.progress;
            let fraction = progress.fraction() as f32;
            content = content.push(
                column![
                    row![
                        text(crate::i18n::progress_label(&progress.label)).size(size::CALLOUT).width(Length::Fill),
                        text(format!("{:.0} %", fraction * 100.0)).size(size::CALLOUT).style(style::secondary_text),
                    ],
                    progress_bar(0.0..=1.0, fraction).girth(8),
                ]
                .spacing(space::XS),
            );
        } else {
            content =
                content.push(text(t("The separation starts after the current one.")).style(style::secondary_text));
        }
        if let Some(preset) = song.preset {
            content = content.push(
                text(crate::tr!(
                    "{preset} preset: {summary}",
                    preset = t(preset.display_name()),
                    summary = t(preset.summary())
                ))
                .size(size::CALLOUT)
                .style(style::secondary_text)
                .align_x(Alignment::Center),
            );
        }
        content = content.push(
            button(text(t("Cancel"))).style(style::secondary_button).on_press(Message::CancelSeparation(song.id)),
        );
        center(content).padding(space::SECTION).into()
    }

    /// What a preset gives, and what its first run downloads, so a long wait is expected.
    pub(crate) fn preset_footnote(&self, preset: SeparationPreset, align: Alignment) -> Element<'_, Message> {
        let missing = preset.download_size(&self.models_present);
        let needs_engine = matches!(self.engine.status(), EngineStatus::Missing | EngineStatus::Failed(_));
        let size_label = bytes(missing);
        let note = match (needs_engine, missing > 0) {
            (true, true) => Some(crate::tr!(
                "The first time, Separatron downloads the engine (1 to 3 GB) and the models ({size}). It can take a few minutes.",
                size = size_label
            )),
            (true, false) => Some(
                t("The first time, Separatron downloads the engine (1 to 3 GB). It can take a few minutes.").to_owned(),
            ),
            (false, true) => Some(crate::tr!(
                "The first time, Separatron downloads the models ({size}). It can take a few minutes.",
                size = size_label
            )),
            (false, false) => None,
        };
        let mut content = column![text(t(preset.summary())).style(style::secondary_text).align_x(align)]
            .spacing(space::XS)
            .align_x(align);
        if let Some(note) = note {
            content = content.push(text(note).size(size::CAPTION).style(style::secondary_text).align_x(align));
        }
        content.into()
    }

    pub(crate) fn inspector(&self) -> Element<'_, Message> {
        let Some(song) = self.selected_song() else {
            return unavailable(t("No Selection"), t("Choose a song to see its information."), None);
        };
        let field = |label: &'static str, field: Element<'static, Message>| -> Element<'static, Message> {
            column![text(label).size(size::CALLOUT).style(style::secondary_text), field].spacing(space::XS).into()
        };
        let editing = column![
            field(
                t("Title"),
                text_input(t("Title"), &self.title_draft)
                    .style(style::field)
                    .on_input(Message::TitleEdited)
                    .on_submit(Message::TitleSubmitted)
                    .padding([space::XS, space::SM])
                    .into()
            ),
            field(
                t("Artist"),
                text_input(t("Artist"), &self.artist_draft)
                    .style(style::field)
                    .on_input(Message::ArtistEdited)
                    .padding([space::XS, space::SM])
                    .into()
            ),
            column![
                text(t("Notes")).size(size::CALLOUT).style(style::secondary_text),
                text_editor(&self.notes).on_action(Message::NotesEdited).height(96).padding(space::SM),
            ]
            .spacing(space::XS),
        ]
        .spacing(space::MD);
        let mut lines: Vec<(&'static str, String)> = Vec::new();
        let mut line = |label: &'static str, value: String| lines.push((label, value));
        line(t("File"), song.source_file_name.clone());
        line(t("Duration"), crate::duration_label(song.duration));
        line(t("Status"), t(crate::state_label(song.state)).to_owned());
        if let Some(preset) = song.preset {
            line(t("Preset"), t(preset.display_name()).to_owned());
        }
        if let Some(seconds) = song.processing_seconds {
            line(t("Processing"), minutes_seconds(seconds));
        }
        line(t("Added"), date_label(song.created_at));
        let playlists: Vec<&str> = self
            .playlists
            .iter()
            .filter(|playlist| self.playlist_songs.get(&playlist.id).is_some_and(|ids| ids.contains(&song.id)))
            .map(|playlist| playlist.name.as_str())
            .collect();
        if !playlists.is_empty() {
            line(t("Playlists"), playlists.join(", "));
        }
        let info = lines.into_iter().fold(Column::new().spacing(space::SM), |info, (label, value)| {
            info.push(
                row![
                    text(label).size(size::CALLOUT).style(style::secondary_text).width(88),
                    text(value).size(size::CALLOUT).width(Length::Fill),
                ]
                .spacing(space::SM),
            )
        });
        let content = column![
            text(t("Song")).size(size::HEADLINE),
            container(editing).padding(space::MD).style(style::group).width(Length::Fill),
            gap().height(space::XS),
            text(t("Information")).size(size::HEADLINE),
            container(info).padding(space::MD).style(style::group).width(Length::Fill),
        ]
        .spacing(space::SM);
        scrollable(container(content).padding(space::LG)).style(style::scrollbar).height(Length::Fill).into()
    }
}

/// The presets side by side; the chosen one lit.
pub fn preset_picker(
    chosen: SeparationPreset,
    on_choose: fn(SeparationPreset) -> Message,
) -> Element<'static, Message> {
    SeparationPreset::ALL
        .into_iter()
        .fold(row![].spacing(2), |row, preset| {
            row.push(
                button(text(t(preset.display_name())).size(size::CALLOUT))
                    .style(style::toggle_button(preset == chosen))
                    .padding([space::XS, space::MD])
                    .on_press(on_choose(preset)),
            )
        })
        .into()
}

/// "1.2 GB", "340 MB".
pub fn bytes(count: i64) -> String {
    let count = count.max(0) as f64;
    if count >= 1e9 { format!("{:.1} GB", count / 1e9) } else { format!("{:.0} MB", (count / 1e6).max(1.0)) }
}

/// "2 min 05 s", "45 s".
pub fn minutes_seconds(seconds: f64) -> String {
    let total = seconds.round().max(0.0) as u64;
    if total >= 60 {
        crate::tr!("{minutes} min {seconds} s", minutes = total / 60, seconds = format!("{:02}", total % 60))
    } else {
        format!("{total} s")
    }
}

/// A date in seconds since 1970, as year-month-day (UTC).
pub fn date_label(seconds: f64) -> String {
    let days = (seconds / 86_400.0).floor() as i64;
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02}")
}

/// A panel over the page, under the transport bar, its right edge `right` from the page's; a click elsewhere
/// sends `close`.
fn under_bar<'a>(panel: Element<'a, MixerMessage>, right: f32, close: MixerMessage) -> Element<'a, Message> {
    let top = TOOLBAR_HEIGHT + 1.0 + crate::mixer::PLAY_SIZE + space::XS + 2.0 * space::SM;
    let ground = iced::widget::mouse_area(gap::Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::Mixer(close));
    let placed = container(iced::widget::opaque(panel.map(Message::Mixer)))
        .width(Length::Fill)
        .align_right(Length::Fill)
        .padding(iced::Padding::default().right(right).top(top));
    iced::widget::stack![iced::widget::opaque(ground), placed].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_year_month_day() {
        assert_eq!(date_label(0.0), "1970-01-01");
        assert_eq!(date_label(1_796_659_200.0), "2026-12-07");
        assert_eq!(date_label(951_782_400.0), "2000-02-29");
    }

    #[test]
    fn sizes_and_times_read_simply() {
        assert_eq!(bytes(1_234_000_000), "1.2 GB");
        assert_eq!(bytes(340_000_000), "340 MB");
        assert_eq!(minutes_seconds(125.4), "2 min 05 s");
        assert_eq!(minutes_seconds(45.0), "45 s");
    }
}
