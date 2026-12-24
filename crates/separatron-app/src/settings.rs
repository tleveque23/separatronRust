//! Settings, kept in `settings.json` beside the library, and the Settings sheet (Ctrl+,): General,
//! Engine, Appearance. Port of the Mac app's `SettingsView`, `AppearanceSettings` and `Theme`.

use crate::grid_pdf::GridPdfOptions;
use crate::i18n::{Language, t};
use crate::lyrics_pdf::{Paper, PdfOptions};
use crate::lyrics_view::DetailMode;
use crate::style::{self, size, space};
use crate::{App, Dialog, Message, blocking};
use iced::widget::{Column, Space, button, checkbox, column, container, pick_list, row, text};
use iced::{Alignment, Color, Element, Length, Task, Theme, theme};
use separatron_core::{CookieBrowser, ExportFormat, SeparationPreset, SongSortField};
use separatron_engine::EngineStatus;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Light or dark: as the system, or always one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];
}

impl std::fmt::Display for Appearance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Appearance::System => t("System"),
            Appearance::Light => t("Light"),
            Appearance::Dark => t("Dark"),
        })
    }
}

/// An accent color, as in the Mac app.
pub struct Accent {
    pub id: &'static str,
    pub name: &'static str,
    /// `None` keeps the toolkit's own. Text on it is dark or light as it reads best.
    pub color: Option<u32>,
}

pub const ACCENTS: [Accent; 11] = [
    Accent { id: "system", name: "System", color: None },
    Accent { id: "blue", name: "Blue", color: Some(0x0A84FF) },
    Accent { id: "indigo", name: "Indigo", color: Some(0x5E6AD2) },
    Accent { id: "violet", name: "Violet", color: Some(0x7B5CFF) },
    Accent { id: "pink", name: "Pink", color: Some(0xE84A93) },
    Accent { id: "red", name: "Red", color: Some(0xE11D48) },
    Accent { id: "orange", name: "Orange", color: Some(0xF97316) },
    Accent { id: "yellow", name: "Yellow", color: Some(0xF5B800) },
    Accent { id: "mint", name: "Mint", color: Some(0x2BC48A) },
    Accent { id: "teal", name: "Teal", color: Some(0x06B6D4) },
    Accent { id: "graphite", name: "Graphite", color: Some(0x7C7C84) },
];

fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// What is kept between launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: Language,
    pub appearance: Appearance,
    pub accent: String,
    pub confirm_delete: bool,
    pub default_preset: SeparationPreset,
    pub show_chords: bool,
    /// The guitar chord diagrams under the tracks, and their height in points.
    pub show_chord_diagrams: bool,
    pub chord_diagrams_height: f32,
    pub lyrics_online: bool,
    pub export_format: ExportFormat,
    /// The Audacity project of the last export: "aup3" or "aup4".
    pub audacity_version: String,
    /// The chords and lyrics go in the Audacity and SoundCraft projects, as labels and markers.
    pub export_labels: bool,
    pub lyrics_mode: bool,
    /// The song's page shows the chord grid (wins over `lyrics_mode`).
    pub grid_mode: bool,
    pub show_sidebar: bool,
    /// The output by name; `None`: the system's default.
    pub output_device: Option<String>,
    pub pdf_columns: usize,
    pub pdf_font_size: f32,
    pub pdf_bold_chords: bool,
    pub pdf_top_margin: f32,
    pub pdf_bottom_margin: f32,
    /// `None`: as the system's region.
    pub pdf_paper: Option<PaperSetting>,
    /// Export Lyrics makes a Word document instead of a PDF.
    pub lyrics_word: bool,
    /// The chord grid's PDF: its columns, chord size and margins (the paper is the lyrics').
    pub grid_pdf_columns: usize,
    pub grid_pdf_font_size: f32,
    pub grid_pdf_top_margin: f32,
    pub grid_pdf_bottom_margin: f32,
    /// The browser whose YouTube session Import from YouTube uses.
    pub youtube_browser: CookieBrowser,
    /// The metronome track: on, its volume, and its sound (`MetronomeSound`'s raw value).
    pub metronome_on: bool,
    pub metronome_volume: f64,
    pub metronome_sound: String,
    /// The count before the song: on, its bars, and its volume.
    pub count_in_on: bool,
    pub count_in_bars: usize,
    pub count_in_volume: f64,
    /// The version whose What's New was last seen.
    pub whats_new_seen: Option<String>,
    /// What the songs are sorted by, everywhere but Recent (View > Sort By).
    pub song_sort: SongSortField,
    pub song_sort_ascending: bool,
    pub tuner: crate::tuner::TunerSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaperSetting {
    Letter,
    A4,
}

impl Default for Settings {
    fn default() -> Self {
        let pdf = PdfOptions::default();
        let grid = GridPdfOptions::default();
        Self {
            language: Language::System,
            appearance: Appearance::System,
            accent: "system".to_owned(),
            confirm_delete: true,
            default_preset: SeparationPreset::Standard,
            show_chords: false,
            show_chord_diagrams: false,
            chord_diagrams_height: crate::chord_diagrams::DEFAULT_HEIGHT,
            lyrics_online: true,
            export_format: ExportFormat::Wav,
            audacity_version: "aup3".to_owned(),
            export_labels: true,
            lyrics_mode: false,
            grid_mode: false,
            show_sidebar: true,
            output_device: None,
            pdf_columns: pdf.columns,
            pdf_font_size: pdf.font_size,
            pdf_bold_chords: pdf.bold_chords,
            pdf_top_margin: pdf.top_margin,
            pdf_bottom_margin: pdf.bottom_margin,
            pdf_paper: None,
            lyrics_word: false,
            grid_pdf_columns: grid.columns,
            grid_pdf_font_size: grid.font_size,
            grid_pdf_top_margin: grid.top_margin,
            grid_pdf_bottom_margin: grid.bottom_margin,
            youtube_browser: CookieBrowser::None,
            metronome_on: false,
            metronome_volume: 0.8,
            metronome_sound: "click".to_owned(),
            count_in_on: false,
            count_in_bars: 1,
            count_in_volume: 0.8,
            whats_new_seen: None,
            song_sort: SongSortField::DateAdded,
            song_sort_ascending: false,
            tuner: crate::tuner::TunerSettings::default(),
        }
    }
}

impl Settings {
    /// Beside the library, so a test library has its own.
    pub fn file(root: &Path) -> PathBuf {
        root.join("settings.json")
    }

    /// The saved settings; the defaults when there are none or they can't be read.
    pub fn load(file: &Path) -> Self {
        std::fs::read(file).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) {
        let Ok(data) = serde_json::to_vec_pretty(self) else { return };
        let partial = file.with_extension("json.part");
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if std::fs::write(&partial, data).is_ok() {
            let _ = std::fs::rename(&partial, file);
        }
    }

    pub fn pdf_options(&self) -> PdfOptions {
        PdfOptions {
            columns: self.pdf_columns.clamp(1, 2),
            font_size: self.pdf_font_size.clamp(PdfOptions::FONT_SIZES.0, PdfOptions::FONT_SIZES.1),
            bold_chords: self.pdf_bold_chords,
            top_margin: self.pdf_top_margin.clamp(PdfOptions::MARGINS.0, PdfOptions::MARGINS.1),
            bottom_margin: self.pdf_bottom_margin.clamp(PdfOptions::MARGINS.0, PdfOptions::MARGINS.1),
            paper: match self.pdf_paper {
                Some(PaperSetting::Letter) => Paper::Letter,
                Some(PaperSetting::A4) => Paper::A4,
                None => Paper::local(),
            },
            word: self.lyrics_word,
        }
    }

    pub fn grid_pdf_options(&self) -> GridPdfOptions {
        let (low, high) = PdfOptions::MARGINS;
        GridPdfOptions {
            columns: self.grid_pdf_columns.clamp(1, 2),
            font_size: self.grid_pdf_font_size.clamp(PdfOptions::FONT_SIZES.0, PdfOptions::FONT_SIZES.1),
            top_margin: self.grid_pdf_top_margin.clamp(low, high),
            bottom_margin: self.grid_pdf_bottom_margin.clamp(low, high),
        }
    }

    pub fn set_grid_pdf_options(&mut self, options: &GridPdfOptions) {
        self.grid_pdf_columns = options.columns;
        self.grid_pdf_font_size = options.font_size;
        self.grid_pdf_top_margin = options.top_margin;
        self.grid_pdf_bottom_margin = options.bottom_margin;
    }

    pub fn set_pdf_options(&mut self, options: &PdfOptions) {
        self.pdf_columns = options.columns;
        self.pdf_font_size = options.font_size;
        self.pdf_bold_chords = options.bold_chords;
        self.pdf_top_margin = options.top_margin;
        self.pdf_bottom_margin = options.bottom_margin;
        self.lyrics_word = options.word;
        let paper = match options.paper {
            Paper::Letter => PaperSetting::Letter,
            Paper::A4 => PaperSetting::A4,
        };
        // The region's paper stays unsaved, so it follows the region.
        self.pdf_paper = (options.paper != Paper::local()).then_some(paper);
    }

    pub fn detail_mode(&self) -> DetailMode {
        if self.grid_mode {
            DetailMode::Grid
        } else if self.lyrics_mode {
            DetailMode::Lyrics
        } else {
            DetailMode::Tracks
        }
    }

    /// The app's theme: the light or dark one, with the accent. `None` leaves it all to the toolkit.
    pub fn theme(&self, system: theme::Mode) -> Option<Theme> {
        let accent = ACCENTS.iter().find(|accent| accent.id == self.accent).and_then(|accent| accent.color);
        let dark = match self.appearance {
            Appearance::System => system == theme::Mode::Dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        Some(style::theme(dark, accent.map(rgb)))
    }
}

/// The tabs of the Settings sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Engine,
    Appearance,
}

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    Open,
    Tab(SettingsTab),
    Language(Language),
    Appearance(Appearance),
    Accent(&'static str),
    ConfirmDelete(bool),
    DefaultPreset(crate::detail::PresetChoice),
    ShowChords(bool),
    LyricsOnline(bool),
    ExportFormat(crate::export_sheet::FormatChoice),
    Output(OutputChoice),
    Install,
    Installed,
    ShowModels,
    ShowLibrary,
    DeleteModels,
    ConfirmDeleteModels,
    ModelsDeleted,
    Sizes(u64, u64),
    YouTubeBrowser(BrowserChoice),
    UpdateDownloader,
    /// The ? button beside the downloader.
    DownloaderHelp,
    /// The yt-dlp version, after a check or an update, and what went wrong.
    Downloader(Option<String>, Option<String>),
}

/// A browser in the pick list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserChoice(pub CookieBrowser);

impl std::fmt::Display for BrowserChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t(self.0.display_name()))
    }
}

/// An output in the pick list: the system's default, or one by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputChoice(pub Option<String>);

impl std::fmt::Display for OutputChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(name) => f.write_str(name),
            None => f.write_str(t("System Default")),
        }
    }
}

/// The sheet's state: its tab, and what it measured.
#[derive(Default)]
pub struct SettingsState {
    tab: SettingsTab,
    outputs: Vec<String>,
    models_size: Option<u64>,
    library_size: Option<u64>,
    asking_delete_models: bool,
    /// The yt-dlp version, once checked.
    downloader_version: Option<String>,
    updating_downloader: bool,
    downloader_error: Option<String>,
    /// The explanation under the downloader's ? button.
    downloader_help: bool,
}

impl App {
    pub(crate) fn handle_settings(&mut self, message: SettingsMessage) -> Task<Message> {
        if let SettingsMessage::Open = message {
            self.dialog = Some(Dialog::Settings(Box::new(SettingsState {
                outputs: separatron_audio::output_devices(),
                ..SettingsState::default()
            })));
            self.read_models();
            return Task::batch([self.measure(), self.check_downloader(false)]);
        }
        let state = match &mut self.dialog {
            Some(Dialog::Settings(state)) => Some(state),
            _ => None,
        };
        match message {
            SettingsMessage::Open => {}
            SettingsMessage::Tab(tab) => {
                if let Some(state) = state {
                    state.tab = tab;
                }
            }
            SettingsMessage::Language(language) => {
                self.settings.language = language;
                crate::i18n::set_language(language);
            }
            SettingsMessage::Appearance(appearance) => self.settings.appearance = appearance,
            SettingsMessage::Accent(id) => self.settings.accent = id.to_owned(),
            SettingsMessage::ConfirmDelete(on) => self.settings.confirm_delete = on,
            SettingsMessage::DefaultPreset(choice) => self.default_preset = choice.0,
            SettingsMessage::ShowChords(on) => {
                if on != self.show_chords {
                    return self.update(Message::ToggleChords);
                }
            }
            SettingsMessage::LyricsOnline(on) => {
                self.settings.lyrics_online = on;
                self.send_queue_options();
            }
            SettingsMessage::ExportFormat(choice) => self.export_format = choice.0,
            SettingsMessage::Output(choice) => {
                self.settings.output_device = choice.0.clone();
                self.mixer.set_output_device(choice.0);
            }
            SettingsMessage::Install => {
                let engine = std::sync::Arc::clone(&self.engine);
                return Task::perform(
                    async move {
                        let cancel = tokio_util::sync::CancellationToken::new();
                        let _ = crate::runtime().spawn(async move { engine.install(&cancel).await }).await;
                    },
                    |_| Message::Settings(SettingsMessage::Installed),
                );
            }
            SettingsMessage::Installed => return self.measure(),
            SettingsMessage::ShowModels => {
                let folder = self.engine.paths().models.clone();
                let _ = std::fs::create_dir_all(&folder);
                return Task::perform(blocking(move || open::that_detached(folder)), |_| Message::Nothing);
            }
            SettingsMessage::ShowLibrary => {
                let folder = self.library.root().join("songs");
                return Task::perform(blocking(move || open::that_detached(folder)), |_| Message::Nothing);
            }
            SettingsMessage::DeleteModels => {
                if let Some(state) = state {
                    state.asking_delete_models = true;
                }
            }
            SettingsMessage::ConfirmDeleteModels => {
                if let Some(state) = state {
                    state.asking_delete_models = false;
                }
                let folder = self.engine.paths().models.clone();
                return Task::perform(
                    blocking(move || {
                        let _ = std::fs::remove_dir_all(folder);
                    }),
                    |_| Message::Settings(SettingsMessage::ModelsDeleted),
                );
            }
            SettingsMessage::ModelsDeleted => {
                self.read_models();
                return self.measure();
            }
            SettingsMessage::Sizes(models, library) => {
                if let Some(state) = state {
                    state.models_size = Some(models);
                    state.library_size = Some(library);
                }
            }
            SettingsMessage::YouTubeBrowser(choice) => self.settings.youtube_browser = choice.0,
            SettingsMessage::DownloaderHelp => {
                if let Some(state) = state {
                    state.downloader_help = !state.downloader_help;
                }
            }
            SettingsMessage::UpdateDownloader => {
                if let Some(state) = state {
                    state.updating_downloader = true;
                    state.downloader_error = None;
                }
                return self.check_downloader(true);
            }
            SettingsMessage::Downloader(version, error) => {
                if let Some(state) = state {
                    state.updating_downloader = false;
                    state.downloader_version = version;
                    state.downloader_error = error;
                }
            }
        }
        Task::none()
    }

    /// Reads the yt-dlp version, after updating it when `update`.
    fn check_downloader(&self, update: bool) -> Task<Message> {
        let engine = std::sync::Arc::clone(&self.engine);
        Task::perform(
            async move {
                let task = crate::runtime().spawn(async move {
                    let cancel = tokio_util::sync::CancellationToken::new();
                    let error = if update {
                        engine
                            .update_downloader(&cancel)
                            .await
                            .err()
                            .map(|error| crate::i18n::t_str(&error.to_string()))
                    } else {
                        None
                    };
                    (engine.downloader_version(&cancel).await, error)
                });
                task.await.unwrap_or((None, None))
            },
            |(version, error)| Message::Settings(SettingsMessage::Downloader(version, error)),
        )
    }

    /// How much room the models and the songs take.
    fn measure(&self) -> Task<Message> {
        let models = self.engine.paths().models.clone();
        let songs = self.library.root().join("songs");
        Task::perform(
            blocking(move || (separatron_audio::Exporter::size(&models), separatron_audio::Exporter::size(&songs))),
            |sizes| {
                let (models, library) = sizes.unwrap_or_default();
                Message::Settings(SettingsMessage::Sizes(models, library))
            },
        )
    }

    pub(crate) fn settings_sheet<'a>(&'a self, state: &'a SettingsState) -> Element<'a, Message> {
        let on = Message::Settings;
        let tab = |label: &'static str, tab: SettingsTab, first: bool, last: bool| {
            button(text(t(label)).size(size::CALLOUT))
                .style(style::segment(state.tab == tab, first, last))
                .padding([space::XS, space::MD])
                .on_press(on(SettingsMessage::Tab(tab)))
        };
        let tabs = row![
            tab("General", SettingsTab::General, true, false),
            tab("Engine", SettingsTab::Engine, false, false),
            tab("Appearance", SettingsTab::Appearance, false, true),
        ];
        let body = match state.tab {
            SettingsTab::General => self.general_settings(state),
            SettingsTab::Engine => self.engine_settings(state),
            SettingsTab::Appearance => self.appearance_settings(),
        };
        let done = row![
            Space::new().width(Length::Fill),
            button(text(t("Done"))).style(style::primary_button).on_press(Message::CloseDialog)
        ];
        container(
            column![
                container(tabs).center_x(Length::Fill),
                iced::widget::scrollable(body).spacing(space::MD).height(Length::Fill),
                done
            ]
            .spacing(space::LG),
        )
        .padding(space::XL)
        .width(600)
        .height(680)
        .style(style::dialog)
        .into()
    }

    fn general_settings<'a>(&'a self, state: &'a SettingsState) -> Element<'a, Message> {
        let on = Message::Settings;
        let presets: Vec<crate::detail::PresetChoice> =
            SeparationPreset::ALL.into_iter().map(crate::detail::PresetChoice).collect();
        let mut outputs = vec![OutputChoice(None)];
        outputs.extend(state.outputs.iter().cloned().map(|name| OutputChoice(Some(name))));
        let lyrics_note = if self.settings.lyrics_online {
            t(
                "Only the title and the artist are sent to lrclib.net. Songs it doesn’t know are heard in the vocals on your computer.",
            )
        } else {
            t("The lyrics are heard in the vocals on your computer, with a few mistakes now and then.")
        };
        column![
            group(
                None,
                column![labeled(
                    t("Language"),
                    pick_list(Language::ALL, Some(self.settings.language), |language| Message::Settings(SettingsMessage::Language(language))).style(style::popup)
                        .into()
                )]
                .into(),
                Some(t("By default, Separatron uses the language of your computer.")),
            ),
            group(
                Some(t("Library")),
                checkbox(self.settings.confirm_delete)
                    .label(t("Ask before deleting a song"))
                    .on_toggle(|on_| Message::Settings(SettingsMessage::ConfirmDelete(on_)))
                    .into(),
                None,
            ),
            group(
                Some(t("Separation")),
                labeled(
                    t("Default preset"),
                    pick_list(presets, Some(crate::detail::PresetChoice(self.default_preset)), |choice| {
                        Message::Settings(SettingsMessage::DefaultPreset(choice))
                    }).style(style::popup)
                    .into()
                ),
                Some(t(self.default_preset.summary())),
            ),
            group(
                Some(t("Chords")),
                checkbox(self.show_chords)
                    .label(t("Show the chords under the tracks"))
                    .on_toggle(|on_| Message::Settings(SettingsMessage::ShowChords(on_)))
                    .into(),
                Some(t(
                    "Found on your computer in the tracks without vocals and drums, after each separation. Also in View > Show Chords (Ctrl+Shift+K)."
                )),
            ),
            group(
                Some(t("Lyrics")),
                checkbox(self.settings.lyrics_online)
                    .label(t("Look for the lyrics online (LRCLIB)"))
                    .on_toggle(|on_| Message::Settings(SettingsMessage::LyricsOnline(on_)))
                    .into(),
                Some(lyrics_note),
            ),
            group(
                Some(t("Sound")),
                labeled(
                    t("Output"),
                    pick_list(outputs, Some(OutputChoice(self.settings.output_device.clone())), |choice| {
                        Message::Settings(SettingsMessage::Output(choice))
                    }).style(style::popup)
                    .width(280)
                    .text_shaping(text::Shaping::Advanced)
                    .into()
                ),
                None,
            ),
            group(
                Some(t("Export")),
                labeled(
                    t("Default format"),
                    pick_list(
                        ExportFormat::ALL.map(crate::export_sheet::FormatChoice).to_vec(),
                        Some(crate::export_sheet::FormatChoice(self.export_format)),
                        |choice| Message::Settings(SettingsMessage::ExportFormat(choice))
                    ).style(style::popup)
                    .into()
                ),
                None,
            ),
            group(
                Some(t("Storage")),
                column![
                    labeled(t("Library"), text(self.library.root().display().to_string()).size(size::CALLOUT).into()),
                    labeled(t("Space used"), text(size_text(state.library_size)).into()),
                    button(text(t("Show Folder")).size(size::CALLOUT))
                        .style(style::secondary_button)
                        .on_press(on(SettingsMessage::ShowLibrary)),
                ]
                .spacing(space::SM)
                .into(),
                Some(t("Each song keeps its original file and its tracks as FLAC.")),
            ),
        ]
        .spacing(space::LG)
        .into()
    }

    fn engine_settings<'a>(&'a self, state: &'a SettingsState) -> Element<'a, Message> {
        let on = Message::Settings;
        let status = self.engine.status();
        let busy = matches!(status, EngineStatus::Installing | EngineStatus::Checking | EngineStatus::Unknown);
        let mut engine = column![labeled(t("Status"), text(t(status.display_name())).into())].spacing(space::SM);
        if let EngineStatus::Failed(message) = &status {
            engine = engine.push(text(crate::i18n::t_str(message)).size(size::CALLOUT).style(style::secondary_text));
        }
        engine = engine.push(
            button(text(if status == EngineStatus::Ready { t("Reinstall") } else { t("Install") }).size(size::CALLOUT))
                .style(style::secondary_button)
                .on_press_maybe((!busy && self.snapshot.current.is_none()).then_some(on(SettingsMessage::Install))),
        );
        let mut models = Column::new().spacing(space::SM);
        for preset in SeparationPreset::ALL {
            let missing = preset.download_size(&self.models_present);
            let value: Element<'a, Message> = if missing == 0 {
                text(format!("✓ {}", t("Ready"))).style(text::success).into()
            } else {
                text(crate::tr!("{size} to download", size = crate::detail::bytes(missing)))
                    .style(style::secondary_text)
                    .into()
            };
            models = models.push(labeled(t(preset.display_name()), value));
        }
        models = models.push(labeled(t("Space used"), text(size_text(state.models_size)).into()));
        let mut actions = row![
            button(text(t("Show Folder")).size(size::CALLOUT))
                .style(style::secondary_button)
                .on_press(on(SettingsMessage::ShowModels)),
            button(text(t("Delete Models…")).size(size::CALLOUT)).style(style::danger_button).on_press_maybe(
                (state.models_size.unwrap_or(0) > 0 && self.snapshot.current.is_none())
                    .then_some(on(SettingsMessage::DeleteModels))
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        if state.asking_delete_models {
            actions = actions.push(text(t("They download again at the next separation.")).size(size::CALLOUT)).push(
                button(text(t("Delete")).size(size::CALLOUT))
                    .style(style::danger_button)
                    .on_press(on(SettingsMessage::ConfirmDeleteModels)),
            );
        }
        models = models.push(actions);
        column![
            group(
                Some(t("Separation Engine")),
                engine.into(),
                Some(t("Python, PyTorch, and audio-separator (about 1 to 3 GB), installed with uv.")),
            ),
            group(Some(t("Models")), models.into(), Some(t("Each model downloads the first time a preset needs it."))),
            self.youtube_settings(state),
        ]
        .spacing(space::LG)
        .into()
    }

    fn youtube_settings<'a>(&'a self, state: &'a SettingsState) -> Element<'a, Message> {
        let on = Message::Settings;
        let browsers: Vec<BrowserChoice> = CookieBrowser::available().into_iter().map(BrowserChoice).collect();
        let version = match &state.downloader_version {
            Some(version) => format!("yt-dlp {version}"),
            None => t("Installed at the first download").to_owned(),
        };
        let mut update = row![
            button(text(t("Update Downloader")).size(size::CALLOUT)).style(style::secondary_button).on_press_maybe(
                (!state.updating_downloader && self.engine.looks_installed())
                    .then_some(on(SettingsMessage::UpdateDownloader))
            )
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        if state.updating_downloader {
            update = update.push(text(t("Updating…")).size(size::CALLOUT).style(style::secondary_text));
        }
        let mut content = column![
            labeled(
                t("YouTube account (optional)"),
                pick_list(browsers, Some(BrowserChoice(self.settings.youtube_browser)), |choice| {
                    Message::Settings(SettingsMessage::YouTubeBrowser(choice))
                })
                .style(style::popup)
                .into()
            ),
            labeled(
                t("Downloader"),
                row![
                    text(version).style(style::secondary_text),
                    iced::widget::tooltip(
                        button(text("?").size(size::CALLOUT))
                            .style(style::toggle_button(state.downloader_help))
                            .padding([0.0, space::SM])
                            .on_press(on(SettingsMessage::DownloaderHelp)),
                        container(text(t("What is the downloader?")).size(size::CALLOUT))
                            .padding(space::SM)
                            .style(style::tooltip),
                        iced::widget::tooltip::Position::Top,
                    ),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center)
                .into()
            ),
            update,
        ]
        .spacing(space::SM);
        if state.downloader_help {
            content = content.push(
                container(
                    column![
                        text(t("The Downloader")).font(style::semibold()),
                        text(t(
                            "The downloader is yt-dlp, a free and open-source program that gets the audio of a song from YouTube. Separatron installs it in its engine the first time you import from YouTube."
                        ))
                        .size(size::CALLOUT),
                        text(t(
                            "YouTube often changes how its site works. Each time, downloads can fail until yt-dlp learns the change, usually within a few days. That is why it needs updating."
                        ))
                        .size(size::CALLOUT),
                        text(t(
                            "Separatron updates it on its own once a day before a download, and again when a download fails. Click Update Downloader if a download fails with a message that YouTube changed something."
                        ))
                        .size(size::CALLOUT),
                    ]
                    .spacing(space::SM),
                )
                .padding(space::MD)
                .width(Length::Fill)
                .style(style::tooltip),
            );
        }
        if let Some(error) = &state.downloader_error {
            content = content.push(text(error.as_str()).size(size::CALLOUT).style(style::secondary_text));
        }
        let note = match self.settings.youtube_browser {
            CookieBrowser::Chrome if cfg!(windows) => t(
                "Only for YouTube Premium quality and songs that need an account: choose the browser where you’re signed in to YouTube. On Windows, Chrome keeps its session locked: Firefox works best. Without an account, songs download in the best quality YouTube offers everyone.",
            ),
            CookieBrowser::Safari => t(
                "Only for YouTube Premium quality and songs that need an account: choose the browser where you’re signed in to YouTube. To read Safari’s session, give Separatron Full Disk Access in System Settings > Privacy & Security. Without it, songs download without the account.",
            ),
            _ => t(
                "Only for YouTube Premium quality and songs that need an account: choose the browser where you’re signed in to YouTube. Without an account, songs download in the best quality YouTube offers everyone.",
            ),
        };
        group(Some(t("YouTube")), content.into(), Some(note))
    }

    fn appearance_settings(&self) -> Element<'_, Message> {
        let mut swatches = row![].spacing(space::SM).align_y(Alignment::Center);
        for accent in &ACCENTS {
            let chosen = self.settings.accent == accent.id;
            let fill = accent.color.map(rgb);
            let swatch = container(Space::new().width(20).height(20)).style(move |theme: &Theme| {
                let palette = theme.extended_palette();
                container::Style {
                    background: Some(fill.unwrap_or(style::SYSTEM_BLUE.0).into()),
                    border: iced::Border {
                        color: if chosen { palette.background.base.text } else { Color::TRANSPARENT },
                        width: 2.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }
            });
            swatches = swatches.push(iced::widget::tooltip(
                button(swatch)
                    .padding(0)
                    .style(button::text)
                    .on_press(Message::Settings(SettingsMessage::Accent(accent.id))),
                container(text(t(accent.name)).size(size::CALLOUT)).padding(space::SM).style(style::tooltip),
                iced::widget::tooltip::Position::Bottom,
            ));
        }
        let name = ACCENTS
            .iter()
            .find(|accent| accent.id == self.settings.accent)
            .map_or(t("System"), |accent| t(accent.name));
        column![group(
            None,
            column![
                labeled(
                    t("Appearance"),
                    pick_list(Appearance::ALL, Some(self.settings.appearance), |appearance| {
                        Message::Settings(SettingsMessage::Appearance(appearance))
                    })
                    .style(style::popup)
                    .into()
                ),
                labeled(
                    t("Accent color"),
                    column![swatches, text(name).size(size::CAPTION).style(style::secondary_text)]
                        .spacing(space::XS)
                        .align_x(Alignment::End)
                        .into()
                ),
            ]
            .spacing(space::MD)
            .into(),
            Some(t("System follows the light or dark mode of your computer.")),
        ),]
        .into()
    }
}

fn size_text(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "…".to_owned(), |bytes| crate::detail::bytes(bytes as i64))
}

/// A label on the left, its control on the right.
fn labeled<'a>(label: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
    row![text(label).width(Length::Fill), control].spacing(space::MD).align_y(Alignment::Center).into()
}

/// A section of a Form: its header, its box, and a note under it.
fn group<'a>(header: Option<&'a str>, content: Element<'a, Message>, footer: Option<&'a str>) -> Element<'a, Message> {
    let mut column = Column::new().spacing(space::XS);
    if let Some(header) = header {
        column = column.push(text(header).size(size::CALLOUT).font(style::semibold()));
    }
    column = column.push(container(content).padding(space::MD).width(Length::Fill).style(style::group));
    if let Some(footer) = footer {
        column = column.push(text(footer).size(size::CAPTION).style(style::secondary_text));
    }
    column.into()
}
