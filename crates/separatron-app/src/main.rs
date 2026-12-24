//! Separatron, the desktop app: the library (songs and playlists) on the left, the song's player and
//! tracks on the right. Port of the Mac app's `ContentView` and `AppModel`.

// No console window behind the app on Windows (release builds; the workers run without one too).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod chord_diagrams;
mod chord_grid;
mod chord_lane;
mod chord_picker;
mod context_menu;
mod detail;
mod dialogs;
mod editor_lines;
mod export_sheet;
mod files;
mod fr;
mod grid_pdf;
mod help;
mod i18n;
mod icons;
mod level_meter;
mod lyrics_editor;
mod lyrics_pdf;
mod lyrics_view;
mod menu;
mod mixer;
mod pdf_sheet;
mod reset_slider;
mod settings;
mod sidebar;
mod song_list;
mod style;
mod tuner;
mod waveform;
mod youtube_sheet;

use crate::i18n::t;
use dialogs::{Dialog, ImportState};
use export_sheet::{ExportMessage, ExportState};
use files::ImportDraft;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{column, container, row, rule, stack, text, text_editor};
use iced::{Element, Length, Size, Subscription, Task, event, window};
use lyrics_editor::{Editing, EditorMessage};
use lyrics_view::{DetailMode, SongTexts};
use mixer::{Mixer, MixerMessage, MixerRequest, SKIP_SECONDS, TempoStatus, TrackGroup};
use pdf_sheet::PdfMessage;
use separatron_core::{
    AudacityVersion, ExportFormat, GuitarSplit, GuitarSplitResult, LibraryRules, SeparationPreset, SeparationState,
    StemKind, UpdateRules, WhatsNewRules,
};
use separatron_engine::EngineRuntime;
use separatron_engine::queue::{self, Analysis, QueueHandle, QueueOptions, QueueSnapshot};
use separatron_library::{DeletedSong, Library, LibraryLocation, Playlist, Song};
use settings::{Settings, SettingsMessage};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use uuid::Uuid;

/// The runtime of the separation queue and of the file work.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime"))
}

/// The queue, for its subscription.
static QUEUE: OnceLock<QueueHandle> = OnceLock::new();

fn main() -> iced::Result {
    let location = LibraryLocation::standard();
    let root = location.root.clone();
    let result = iced::application(move || Separatron::new(location.clone()), Separatron::update, Separatron::view)
        .title("Separatron")
        .subscription(Separatron::subscription)
        .theme(Separatron::theme)
        .settings(iced::Settings {
            default_font: style::FONT,
            default_text_size: style::BODY.into(),
            ..Default::default()
        })
        .font(icons::FONT_BYTES)
        .font(style::FONT_FACES[0])
        .font(style::FONT_FACES[1])
        .font(style::FONT_FACES[2])
        .font(style::FONT_FACES[3])
        .window(window::Settings {
            size: screenshot_window().unwrap_or(Size::new(1440.0, 880.0)),
            icon: window_icon(),
            platform_specific: platform_window(),
            ..Default::default()
        })
        .run();
    // The engine's tools stop with the app; deleted songs go to the trash.
    separatron_engine::process::terminate_all();
    files::empty_deleted(&root);
    result
}

/// With a test library, `SEPARATRON_WINDOW=1360x1000` sets the window's size, for the README's screenshots.
fn screenshot_window() -> Option<Size> {
    std::env::var_os("SEPARATRON_LIBRARY").filter(|value| !value.is_empty())?;
    let size = std::env::var("SEPARATRON_WINDOW").ok()?;
    let (width, height) = size.split_once('x')?;
    Some(Size::new(width.parse().ok()?, height.parse().ok()?))
}

/// On Linux, the window's app id matches `separatron.desktop`, so the dock shows its icon and name.
fn platform_window() -> window::settings::PlatformSpecific {
    #[cfg(target_os = "linux")]
    {
        window::settings::PlatformSpecific { application_id: "separatron".into(), ..Default::default() }
    }
    #[cfg(not(target_os = "linux"))]
    {
        window::settings::PlatformSpecific::default()
    }
}

/// The window's icon on Windows and Linux (a Mac app shows its bundle's icon in the Dock):
/// the Mac app's icon, flat, from `icon/separatron.svg`.
fn window_icon() -> Option<window::Icon> {
    window::icon::from_file_data(include_bytes!("../icon/separatron-256.png"), None).ok()
}

/// The app, or why its library could not be opened.
enum Separatron {
    Ready(Box<App>),
    Failed(String),
}

/// The pages of the sidebar: the library filters, then the playlists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    All,
    Recent,
    Playlist(Uuid),
}

pub struct App {
    library: Arc<Library>,
    engine: Arc<EngineRuntime>,
    queue: QueueHandle,
    snapshot: QueueSnapshot,
    /// Every song, newest first.
    songs: Vec<Song>,
    playlists: Vec<Playlist>,
    /// The songs of each playlist, in order.
    playlist_songs: HashMap<Uuid, Vec<Uuid>>,
    page: Page,
    search: String,
    selection: Option<Uuid>,
    mixer: Mixer,
    tuner: tuner::Tuner,
    show_inspector: bool,
    /// The inspector's fields for the selected song.
    title_draft: String,
    artist_draft: String,
    notes: text_editor::Content,
    dialog: Option<Dialog>,
    /// The playlist whose name is being edited, and the name so far.
    renaming: Option<(Uuid, String)>,
    /// The last song deleted, until Undo or the next deletion.
    deleted: Option<DeletedSong>,
    /// Files being copied in.
    importing: usize,
    default_preset: SeparationPreset,
    /// The preset chosen on the page of a song that has no tracks yet.
    separate_preset: Option<SeparationPreset>,
    /// Model files already downloaded, for the first-use note.
    models_present: BTreeSet<String>,
    /// Files dropped on the window, imported together once they stop coming.
    dropped: Vec<PathBuf>,
    drop_hover: bool,
    /// Something went wrong that the person should know.
    error: Option<String>,
    /// The song's page shows its tracks or its lyrics.
    detail_mode: DetailMode,
    /// The chord lane under the tracks and under the lyrics.
    show_chords: bool,
    /// The guitar chord diagrams under the tracks, only with the chords shown, and their height.
    show_chord_diagrams: bool,
    chord_diagrams_height: f32,
    /// The chords and lyrics of the selected song.
    texts: SongTexts,
    /// The chord grid of the selected song, its section menu, and where it is scrolled.
    grid: chord_grid::GridState,
    /// The lyrics' visible height and content height, once scrolled.
    lyrics_viewport: Option<(f32, f32)>,
    /// The row of the lyrics last scrolled to.
    followed_row: Option<usize>,
    /// The first line on screen in the lyrics, counted from the first sung line: the editor opens there.
    lyrics_top: Option<(Uuid, usize)>,
    /// The first line on screen in the editor: the lyrics come back there.
    editor_top: Option<(Uuid, usize)>,
    /// Chords and lyrics already asked for this session, so a failure isn't retried on its own.
    asked: HashSet<(Analysis, Uuid)>,
    /// The format of the last export.
    export_format: ExportFormat,
    /// The Audacity project of the last export.
    audacity_version: AudacityVersion,
    /// The chords and lyrics go in Audacity and SoundCraft projects.
    export_labels: bool,
    /// How the lyrics are put on paper.
    pdf_options: lyrics_pdf::PdfOptions,
    /// How the chord grid is put on paper.
    grid_pdf_options: grid_pdf::GridPdfOptions,
    /// With a test library, `SEPARATRON_SHOW=grid-pdf` opens Export Chord Grid as PDF once the grid is made
    /// (`export-audacity` opens Export with Audacity chosen, for screenshots).
    show_grid_pdf: bool,
    /// The lyrics and chords being edited.
    editing: Option<Editing>,
    /// The songs whose split failed or found one sort of guitar only, once the person was told.
    told_guitars: HashSet<Uuid>,
    /// What is kept between launches, as it is now.
    settings: Settings,
    /// The settings as last written to the file.
    saved_settings: Settings,
    settings_file: PathBuf,
    /// Light or dark, as the system is now.
    system_mode: iced::theme::Mode,
    /// The menu open in the menu bar.
    open_menu: Option<menu::MenuId>,
    /// The menu open under a toolbar button.
    toolbar_menu: Option<detail::ToolbarMenu>,
    /// The track controls over the lyrics.
    show_track_controls: bool,
    /// The library column on the left.
    show_sidebar: bool,
    /// The menu open under a button over the song list.
    list_menu: Option<song_list::ListMenu>,
    /// What the songs are sorted by, everywhere but Recent (View > Sort By).
    song_sort: separatron_core::SongSortField,
    song_sort_ascending: bool,
    /// The person's own guitar positions (`guitar-chords.json` beside the songs), and how many times
    /// they changed, so the diagrams are drawn again.
    guitar_library: separatron_core::GuitarChordLibrary,
    guitar_library_version: u64,
}

#[derive(Debug, Clone)]
pub enum Message {
    Snapshot(Box<QueueSnapshot>),
    Page(Page),
    Search(String),
    Select(Uuid),
    Mixer(MixerMessage),
    Tuner(tuner::TunerMessage),
    // Import
    ChooseFiles,
    FilesChosen(Vec<PathBuf>),
    DraftsMade(Vec<ImportDraft>, Vec<String>),
    DraftTitle(usize, String),
    DraftArtist(usize, String),
    ImportPreset(SeparationPreset),
    ConfirmImport,
    Imported {
        added: Vec<Uuid>,
        failures: Vec<String>,
        preset: SeparationPreset,
        playlist: Option<Uuid>,
    },
    FileHovered,
    FilesHoveredLeft,
    FileDropped(PathBuf),
    DropsSettled,
    // Separation
    Separate(Uuid, SeparationPreset),
    SeparateWith(detail::PresetChoice),
    ChoosePreset(SeparationPreset),
    CancelSeparation(Uuid),
    // The song
    ToggleInspector,
    TitleEdited(String),
    TitleSubmitted,
    ArtistEdited(String),
    NotesEdited(text_editor::Action),
    RequestDelete(Uuid),
    ConfirmDelete(Uuid),
    Undo,
    DismissUndo,
    // Playlists
    NewPlaylist,
    StartRename(Uuid),
    RenameEdited(String),
    RenameSubmitted,
    RequestDeletePlaylist(Uuid),
    ConfirmDeletePlaylist(Uuid),
    AddToPlaylist(detail::PlaylistChoice),
    RemoveFromPlaylist(Uuid, Uuid),
    OpenAddSongs(Uuid),
    AddSongsToggled(Uuid, bool),
    ConfirmAddSongs,
    CloseDialog,
    DismissError,
    ShowDetail(DetailMode),
    ToggleChords,
    ToggleChordDiagrams,
    /// The top edge of the chord diagrams dragged: their new height.
    ResizeChordDiagrams(f32),
    /// The drag ended: the height is kept.
    ChordDiagramsResized,
    /// Puts the capo of a song on a fret (0 takes it off).
    SetCapo(Uuid, i32),
    /// Splits the song's guitar track, after its explanation.
    ConfirmSplitGuitars(Uuid),
    /// Splits it though one sort of guitar only was found.
    SplitGuitarsAnyway(Uuid),
    /// Track > Rename Track: the name being typed, then kept.
    TrackNameEdited(String),
    ConfirmTrackName,
    /// Song > Raise Capo (+1), Lower Capo (-1).
    MoveCapo(i32),
    /// Moves a song this many semitones from its own key (0 brings it back).
    SetKey(Uuid, i32),
    /// Song > Raise Key (+1), Lower Key (-1).
    MoveKey(i32),
    FindChords(Uuid),
    /// Find Chords Again, after its warning.
    ConfirmFindChords(Uuid),
    /// Change Chord.
    Picker(chord_picker::PickerMessage),
    FindLyrics(Uuid),
    LyricsScrolled(iced::widget::scrollable::Viewport),
    /// The chord grid.
    Grid(chord_grid::GridMessage),
    /// The window's size, for the chord grid's width.
    WindowResized(Size),
    Key(keyboard::Event),
    OpenExport(Uuid),
    Export(ExportMessage),
    OpenPdf(Uuid),
    /// File > Export Chord Grid as PDF.
    OpenGridPdf(Uuid),
    Pdf(PdfMessage),
    Editor(EditorMessage),
    Settings(SettingsMessage),
    /// File > Import from YouTube.
    YouTube(youtube_sheet::YouTubeMessage),
    Menu(menu::MenuMessage),
    /// Opens a toolbar menu, or closes it with `None`.
    ToolbarMenu(Option<detail::ToolbarMenu>),
    /// Opens a menu over the song list, or closes it with `None`.
    ListMenu(Option<song_list::ListMenu>),
    /// An item of the menu over the song list: it closes, then this happens.
    ListChoose(Box<Message>),
    /// Sorts the lists by this field, in the order it starts in; the same field keeps its order.
    SortSongs(separatron_core::SongSortField),
    SortAscending(bool),
    /// A toolbar menu's item: the menu closes, then this happens.
    ToolbarChoose(Box<Message>),
    ToggleTrackControls,
    ToggleSidebar,
    Quit,
    FocusSearch,
    ShowInFolder(Uuid),
    Louder,
    Softer,
    /// The track above or below.
    MoveTrack(isize),
    /// The chosen track on or off, or alone.
    ToggleTrack,
    SoloTrack,
    SystemTheme(iced::theme::Mode),
    /// Work done that changes nothing on screen.
    Nothing,
    /// The latest release on GitHub, checked at launch.
    ReleaseFound(Option<separatron_engine::updates::Release>),
    /// Opens a release's page, to download it.
    OpenRelease(String),
    /// Help > Separatron Help or Keyboard Shortcuts.
    OpenHelp(help::HelpPage),
    /// A link in the help, in the browser.
    OpenLink(String),
}

impl Separatron {
    fn new(location: LibraryLocation) -> (Self, Task<Message>) {
        match Library::open(&location) {
            Ok(library) => {
                let (app, task) = App::new(Arc::new(library));
                (Self::Ready(Box::new(app)), task)
            }
            Err(error) => (
                Self::Failed(crate::tr!(
                    "The library can’t be opened: {error} ({file})",
                    error = error,
                    file = location.database.display()
                )),
                Task::none(),
            ),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match self {
            Self::Ready(app) => app.update(message),
            Self::Failed(_) => Task::none(),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        match self {
            Self::Ready(app) => app.view(),
            Self::Failed(error) => iced::widget::center(text(error.clone())).padding(style::space::SECTION).into(),
        }
    }

    fn theme(&self) -> Option<iced::Theme> {
        match self {
            Self::Ready(app) => app.settings.theme(app.system_mode),
            Self::Failed(_) => None,
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        match self {
            Self::Ready(app) => app.subscription(),
            Self::Failed(_) => Subscription::none(),
        }
    }
}

fn snapshots() -> impl iced::futures::Stream<Item = Message> {
    let receiver = QUEUE.get().map(QueueHandle::subscribe);
    iced::futures::stream::unfold(receiver, |receiver| async move {
        let mut receiver = receiver?;
        receiver.changed().await.ok()?;
        let snapshot = receiver.borrow_and_update().clone();
        Some((Message::Snapshot(Box::new(snapshot)), Some(receiver)))
    })
}

fn window_event(event: iced::Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered),
        iced::Event::Window(window::Event::FilesHoveredLeft) => Some(Message::FilesHoveredLeft),
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        iced::Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(size)),
        iced::Event::Window(window::Event::Opened { size, .. }) => Some(Message::WindowResized(size)),
        _ => None,
    }
}

/// Runs file work off the window's thread.
fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> impl Future<Output = Option<T>> {
    let handle = runtime().spawn_blocking(work);
    async move { handle.await.ok() }
}

/// Validates that a URL uses http(s) with no control characters or whitespace before opening it externally.
fn open_url(page: String) -> Task<Message> {
    let valid = (page.starts_with("https://") || page.starts_with("http://"))
        && !page.chars().any(|c| c.is_control() || c.is_whitespace());
    if !valid {
        return Task::none();
    }
    Task::perform(blocking(move || open::that_detached(page)), |_| Message::Nothing)
}

/// At launch, the latest release on GitHub, in the background. Not with a test library
/// (`SEPARATRON_LIBRARY`), so screenshots and tests never show it.
fn check_for_update() -> Task<Message> {
    if std::env::var_os("SEPARATRON_LIBRARY").is_some_and(|value| !value.is_empty()) {
        return Task::none();
    }
    let handle = runtime().spawn(separatron_engine::updates::latest(i18n::is_french()));
    Task::perform(async move { handle.await.ok().flatten() }, Message::ReleaseFound)
}

impl App {
    fn new(library: Arc<Library>) -> (Self, Task<Message>) {
        let engine = Arc::new(EngineRuntime::standard());
        let settings_file = Settings::file(library.root());
        let settings = Settings::load(&settings_file);
        i18n::set_language(settings.language);
        let queue = {
            let _guard = runtime().enter();
            let options = QueueOptions {
                finds_chords_after_separating: settings.show_chords,
                searches_lyrics_online: settings.lyrics_online,
            };
            queue::start(Arc::clone(&engine), Arc::clone(&library), options)
        };
        queue.reset_interrupted();
        let _ = QUEUE.set(queue.clone());
        // Songs deleted the last time the app ran go to the trash now.
        files::empty_deleted(library.root());
        let check = {
            let engine = Arc::clone(&engine);
            Task::perform(
                async move {
                    let cancel = tokio_util::sync::CancellationToken::new();
                    let handle = runtime().spawn(async move { engine.check(&cancel).await });
                    let _ = handle.await;
                },
                |_| Message::Snapshot(Box::new(QUEUE.get().map(QueueHandle::snapshot).unwrap_or_default())),
            )
        };
        let guitar_library = separatron_core::GuitarChordLibrary::load(
            &library.root().join(separatron_core::GuitarChordLibrary::FILE_NAME),
        );
        let mut app = Self {
            guitar_library,
            guitar_library_version: 0,
            library,
            engine,
            snapshot: queue.snapshot(),
            queue,
            songs: Vec::new(),
            playlists: Vec::new(),
            playlist_songs: HashMap::new(),
            page: Page::All,
            search: String::new(),
            selection: None,
            mixer: Mixer::new(settings.output_device.clone()),
            tuner: tuner::Tuner::new(&settings.tuner),
            show_inspector: false,
            title_draft: String::new(),
            artist_draft: String::new(),
            notes: text_editor::Content::new(),
            dialog: None,
            renaming: None,
            deleted: None,
            importing: 0,
            default_preset: settings.default_preset,
            separate_preset: None,
            models_present: BTreeSet::new(),
            dropped: Vec::new(),
            drop_hover: false,
            error: None,
            detail_mode: settings.detail_mode(),
            show_chords: settings.show_chords,
            show_chord_diagrams: settings.show_chord_diagrams,
            chord_diagrams_height: settings
                .chord_diagrams_height
                .clamp(chord_diagrams::MIN_HEIGHT, chord_diagrams::MAX_HEIGHT),
            texts: SongTexts::default(),
            lyrics_viewport: None,
            followed_row: None,
            lyrics_top: None,
            editor_top: None,
            asked: HashSet::new(),
            export_format: settings.export_format,
            audacity_version: AudacityVersion::from_raw(&settings.audacity_version).unwrap_or(AudacityVersion::Aup3),
            export_labels: settings.export_labels,
            pdf_options: settings.pdf_options(),
            grid_pdf_options: settings.grid_pdf_options(),
            show_grid_pdf: false,
            editing: None,
            told_guitars: HashSet::new(),
            show_sidebar: settings.show_sidebar,
            list_menu: None,
            song_sort: settings.song_sort,
            song_sort_ascending: settings.song_sort_ascending,
            saved_settings: settings.clone(),
            settings,
            settings_file,
            system_mode: iced::theme::Mode::None,
            open_menu: None,
            toolbar_menu: None,
            show_track_controls: false,
            grid: chord_grid::GridState::default(),
        };
        app.mixer.set_metronome(
            app.settings.metronome_on,
            app.settings.metronome_volume,
            separatron_core::MetronomeSound::from_raw(&app.settings.metronome_sound).unwrap_or_default(),
        );
        app.mixer.set_count_in(app.settings.count_in_on, app.settings.count_in_bars, app.settings.count_in_volume);
        app.reload();
        app.read_models();
        app.whats_new_at_launch();
        let shown = app.screenshot_song();
        let mode = iced::system::theme().map(Message::SystemTheme);
        let window_size = window::latest().and_then(window::size).map(Message::WindowResized);
        (app, Task::batch([check, mode, check_for_update(), shown, window_size]))
    }

    /// With a test library, `SEPARATRON_SELECT=<title>` chooses that song and `SEPARATRON_POSITION=<seconds>`
    /// moves the playhead there, so a copy of a real library is shot without touching the screen.
    /// `SEPARATRON_VOLUME=0` sets the master volume, so a test on someone's computer makes no sound.
    fn screenshot_song(&mut self) -> Task<Message> {
        if std::env::var_os("SEPARATRON_LIBRARY").is_none_or(|value| value.is_empty()) {
            return Task::none();
        }
        if let Some(volume) = std::env::var("SEPARATRON_VOLUME").ok().and_then(|value| value.parse().ok()) {
            let _ = self.mixer.update(MixerMessage::MasterVolume(volume), &self.library);
        }
        let Ok(title) = std::env::var("SEPARATRON_SELECT") else { return Task::none() };
        let Some(id) = self.songs.iter().find(|song| song.title == title).map(|song| song.id) else {
            return Task::none();
        };
        let task = self.select(Some(id));
        self.show_grid_pdf = std::env::var("SEPARATRON_SHOW").is_ok_and(|show| show == "grid-pdf");
        // `SEPARATRON_SHOW=export-audacity` opens Export with Audacity chosen.
        if std::env::var("SEPARATRON_SHOW").is_ok_and(|show| show == "export-audacity") && self.can_export(id) {
            let mut state = ExportState::new(id);
            state.kind = separatron_core::ExportKind::Audacity;
            self.dialog = Some(Dialog::Export(state));
        }
        if let Some(seconds) = std::env::var("SEPARATRON_POSITION").ok().and_then(|value| value.parse().ok()) {
            let _ = self.mixer.update(MixerMessage::SeekTo(seconds), &self.library);
        }
        // `count-in-menu` and `tempo` open those; `count-in` plays, counting, in silence.
        let shown: &[MixerMessage] = match std::env::var("SEPARATRON_SHOW").as_deref() {
            Ok("count-in-menu") => &[MixerMessage::CountInMenu(true)],
            Ok("tempo") => &[MixerMessage::ToggleTempo],
            Ok("count-in") => {
                &[MixerMessage::MasterVolume(0.0), MixerMessage::CountInOn(true), MixerMessage::TogglePlayback]
            }
            _ => &[],
        };
        for message in shown {
            let _ = self.mixer.update(message.clone(), &self.library);
        }
        task
    }

    /// At the first launch of a newer version, What's New opens; this version is remembered. Not with a
    /// test library (`SEPARATRON_LIBRARY`), so screenshots and tests never show it: Ctrl+Alt+Shift+N does.
    fn whats_new_at_launch(&mut self) {
        if std::env::var_os("SEPARATRON_LIBRARY").is_some_and(|value| !value.is_empty()) {
            return;
        }
        let installed = env!("CARGO_PKG_VERSION");
        let shows =
            WhatsNewRules::shows_at_launch(self.settings.whats_new_seen.as_deref(), installed, !self.songs.is_empty());
        if self.settings.whats_new_seen.as_deref() != Some(installed) {
            self.settings.whats_new_seen = Some(installed.to_owned());
            let mut saved = self.saved_settings.clone();
            saved.whats_new_seen = Some(installed.to_owned());
            saved.save(&self.settings_file);
            self.saved_settings = saved;
        }
        if shows && self.dialog.is_none() {
            self.dialog = Some(Dialog::Help(help::HelpPage::WhatsNew));
        }
    }

    /// What the queue does on its own, from the settings.
    pub(crate) fn send_queue_options(&self) {
        self.queue.set_options(QueueOptions {
            finds_chords_after_separating: self.show_chords,
            searches_lyrics_online: self.settings.lyrics_online,
        });
    }

    /// Saves the settings when something kept between launches changed.
    fn save_settings(&mut self) {
        let mut settings = self.settings.clone();
        settings.default_preset = self.default_preset;
        settings.show_chords = self.show_chords;
        settings.show_chord_diagrams = self.show_chord_diagrams;
        settings.export_format = self.export_format;
        settings.audacity_version = self.audacity_version.file_extension().to_owned();
        settings.export_labels = self.export_labels;
        settings.lyrics_mode = self.detail_mode == DetailMode::Lyrics;
        settings.grid_mode = self.detail_mode == DetailMode::Grid;
        settings.show_sidebar = self.show_sidebar;
        settings.song_sort = self.song_sort;
        settings.song_sort_ascending = self.song_sort_ascending;
        settings.set_pdf_options(&self.pdf_options);
        settings.set_grid_pdf_options(&self.grid_pdf_options);
        settings.metronome_on = self.mixer.metronome_on();
        settings.metronome_volume = self.mixer.metronome_volume();
        settings.metronome_sound = self.mixer.metronome_sound().raw_value().to_owned();
        settings.count_in_on = self.mixer.count_in_on();
        settings.count_in_bars = self.mixer.count_in_bars();
        settings.count_in_volume = self.mixer.count_in_volume();
        // Settings > General and Engine change `self.settings` itself: compared with the file's.
        if settings != self.saved_settings || !self.settings_file.exists() && settings != Settings::default() {
            settings.save(&self.settings_file);
            self.saved_settings = settings.clone();
        }
        self.settings = settings;
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(snapshots),
            self.mixer.subscription().map(Message::Mixer),
            self.tuner.subscription().map(Message::Tuner),
            keyboard::listen().map(Message::Key),
            event::listen_with(window_event),
            iced::system::theme_changes().map(Message::SystemTheme),
        ])
    }

    /// Reads the songs and playlists again.
    fn reload(&mut self) {
        self.songs = self.library.songs().unwrap_or_default();
        self.songs.sort_by(|a, b| b.created_at.total_cmp(&a.created_at));
        self.playlists = self.library.playlists().unwrap_or_default();
        self.playlist_songs = self
            .playlists
            .iter()
            .map(|playlist| {
                let songs = self.library.playlist_songs(playlist.id).unwrap_or_default();
                (playlist.id, songs.iter().map(|song| song.id).collect())
            })
            .collect();
        if let Page::Playlist(id) = self.page
            && !self.playlist_songs.contains_key(&id)
        {
            self.page = Page::All;
        }
        if self.selection.is_some_and(|id| self.song(id).is_none()) {
            let _ = self.select(None);
        }
    }

    fn read_models(&mut self) {
        let dir = self.engine.paths().models.clone();
        self.models_present = std::fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
    }

    pub fn song(&self, id: Uuid) -> Option<&Song> {
        self.songs.iter().find(|song| song.id == id)
    }

    pub fn selected_song(&self) -> Option<&Song> {
        self.selection.and_then(|id| self.song(id))
    }

    pub fn selected_playlist(&self) -> Option<&Playlist> {
        match self.page {
            Page::Playlist(id) => self.playlists.iter().find(|playlist| playlist.id == id),
            _ => None,
        }
    }

    /// The songs of the page, matching the search.
    /// The songs of the page that match the search, in the page's order: Recent the newest first,
    /// the others as View > Sort By says.
    pub fn visible_songs(&self) -> Vec<&Song> {
        let now = separatron_library::now();
        let matches = |song: &&Song| LibraryRules::matches(&self.search, &song.title, &song.artist);
        let mut songs: Vec<&Song> = match self.page {
            Page::All => self.songs.iter().filter(matches).collect(),
            Page::Recent => self.songs.iter().filter(|song| song.is_recent(now)).filter(matches).collect(),
            Page::Playlist(id) => self
                .playlist_songs
                .get(&id)
                .map(|ids| ids.iter().filter_map(|id| self.song(*id)).filter(matches).collect())
                .unwrap_or_default(),
        };
        let (field, ascending) = if self.page == Page::Recent {
            (separatron_core::SongSortField::DateAdded, false)
        } else {
            (self.song_sort, self.song_sort_ascending)
        };
        separatron_core::SongSortRules::sort(&mut songs, field, ascending, |song| separatron_core::SongSortKey {
            title: &song.title,
            artist: &song.artist,
            duration: song.duration,
            created_at: song.created_at,
        });
        songs
    }

    fn page_includes(&self, page: Page, id: Uuid) -> bool {
        match page {
            Page::All => true,
            Page::Recent => self.song(id).is_some_and(|song| song.is_recent(separatron_library::now())),
            Page::Playlist(playlist) => self.playlist_songs.get(&playlist).is_some_and(|ids| ids.contains(&id)),
        }
    }

    /// Chooses a song: its fields in the inspector, its tracks in the player.
    fn select(&mut self, id: Option<Uuid>) -> Task<Message> {
        if self.selection != id {
            self.separate_preset = None;
            self.toolbar_menu = None;
            self.show_track_controls = false;
        }
        self.selection = id;
        let song = self.selected_song().cloned();
        self.title_draft = song.as_ref().map(|song| song.title.clone()).unwrap_or_default();
        self.artist_draft = song.as_ref().map(|song| song.artist.clone()).unwrap_or_default();
        self.notes = text_editor::Content::with_text(song.as_ref().map(|song| song.notes.as_str()).unwrap_or(""));
        self.refresh_player()
    }

    /// Loads the selected song in the player when it, its state, or its tracks changed.
    fn refresh_player(&mut self) -> Task<Message> {
        let song = self.selected_song().cloned();
        let task = self.mixer.show(song.as_ref(), &self.library).map(Message::Mixer);
        // A song saved without its length (an older import) gets the one the player read.
        let duration = self.mixer.duration();
        if let Some(song) = song
            && song.duration <= 0.0
            && duration > 0.0
            && let Some(saved) = self.songs.iter_mut().find(|other| other.id == song.id)
        {
            saved.duration = duration;
            let _ = self.library.update_song(saved);
        }
        task
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let is_tick =
            matches!(message, Message::Mixer(MixerMessage::Tick) | Message::Tuner(crate::tuner::TunerMessage::Tick));
        let task = self.handle(message);
        if is_tick {
            let follow = self.follow_playback();
            return Task::batch([task, follow]);
        }
        // However the tuner was closed, the microphone closes with it.
        if self.tuner.is_open() && !matches!(self.dialog, Some(Dialog::Tuner)) {
            self.tuner.close();
        }
        self.save_settings();
        let follow = self.after_update();
        Task::batch([task, follow])
    }

    /// Lightweight playhead-following run on 30 Hz ticks (no settings clone, no disk `stat()` syscalls).
    fn follow_playback(&mut self) -> Task<Message> {
        match self.detail_mode {
            DetailMode::Grid => self.follow_grid(),
            DetailMode::Lyrics => {
                let row = self.texts.current_row(self.mixer.position());
                if row.is_none() || row == self.followed_row {
                    return Task::none();
                }
                self.followed_row = row;
                let y = self.texts.offset_for(row.unwrap_or(0), self.lyrics_viewport);
                iced::widget::operation::scroll_to(
                    lyrics_view::LYRICS_SCROLL,
                    iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(y) },
                )
            }
            DetailMode::Tracks => Task::none(),
        }
    }

    /// Reads the song's chords and lyrics when they changed, asks for the missing ones the page shows,
    /// and keeps the line sung in view.
    fn after_update(&mut self) -> Task<Message> {
        let song = self.selected_song().cloned();
        let separated =
            song.as_ref().filter(|song| song.state == SeparationState::Separated && !self.snapshot.is_busy(song.id));
        let folder = separated.map(|song| self.library.folder(song.id));
        if self.texts.refresh(
            separated.map(|song| song.id),
            folder,
            (self.snapshot.chords_version, self.snapshot.lyrics_version, self.guitar_library_version),
            separated.map_or(0, Song::chord_offset),
            separated.is_some_and(|song| self.snapshot.is_finding_chords(song.id)),
            &self.guitar_library,
        ) {
            self.followed_row = None;
        }
        self.mixer.guitars = separated.map_or_else(Default::default, |song| mixer::GuitarStatus {
            splitting: self.snapshot.is_splitting_guitars(song.id),
            running: self.snapshot.is_running(Analysis::Guitars, song.id),
            progress: self.snapshot.analysis_progress,
            stage: self.snapshot.guitar_stage.clone(),
            can_change: self.editing.is_none(),
        });
        // A split that failed, or found one sort of guitar only, is said once, when its song is on screen.
        if let Some(id) = separated.map(|song| song.id) {
            let error = self.snapshot.guitar_errors.get(&id);
            let single = self.snapshot.single_guitars.get(&id);
            if error.is_none() && single.is_none() {
                self.told_guitars.remove(&id);
            } else if self.dialog.is_none() && self.told_guitars.insert(id) {
                self.dialog = match (error, single) {
                    (Some(error), _) => Some(Dialog::GuitarsFailed(id, error.clone())),
                    (None, kind) => Some(Dialog::SingleGuitar(id, kind.copied().flatten())),
                };
            }
        }
        let status = separated.map(|song| TempoStatus {
            finding: self.snapshot.is_finding_tempo(song.id),
            running: self.snapshot.is_running(Analysis::Tempo, song.id),
            progress: self.snapshot.analysis_progress,
            error: self.snapshot.tempo_errors.get(&song.id).cloned(),
            can_find: true,
        });
        let beats_folder = separated.map(|song| self.library.folder(song.id));
        self.mixer.refresh_tempo(
            separated,
            beats_folder.as_ref(),
            self.snapshot.tempo_version,
            status.unwrap_or_default(),
        );
        let lines = self.texts.lyrics.as_ref().map_or(&[][..], |file| &file.lines[..]);
        self.grid.refresh(
            separated.map(|song| song.id),
            beats_folder.as_ref(),
            (self.snapshot.chords_version, self.snapshot.lyrics_version),
            separated.map_or(0, Song::chord_offset),
            self.texts.chords.as_deref().map(|spans| spans.as_slice()),
            lines,
            self.mixer.beats(),
        );
        let Some(song) = separated else { return Task::none() };
        let id = song.id;
        let folder = self.library.folder(id);
        let wants_lyrics = self.detail_mode == DetailMode::Lyrics;
        // The grid's sections are guessed from the lyrics.
        let wants_texts = wants_lyrics || self.detail_mode == DetailMode::Grid;
        if (self.show_chords || wants_texts) && !folder.chords().exists() {
            self.ask(Analysis::Chords, id);
        }
        if wants_texts && !folder.lyrics().exists() {
            self.ask(Analysis::Lyrics, id);
        }
        if self.detail_mode == DetailMode::Grid {
            if self.show_grid_pdf && self.dialog.is_none() && self.can_export_grid_pdf(id) {
                self.show_grid_pdf = false;
                return Task::batch([self.follow_grid(), self.open_grid_pdf(id)]);
            }
            return self.follow_grid();
        }
        if !wants_lyrics {
            return Task::none();
        }
        let row = self.texts.current_row(self.mixer.position());
        if row.is_none() || row == self.followed_row {
            return Task::none();
        }
        self.followed_row = row;
        let y = self.texts.offset_for(row.unwrap_or(0), self.lyrics_viewport);
        iced::widget::operation::scroll_to(
            lyrics_view::LYRICS_SCROLL,
            iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(y) },
        )
    }

    /// Asks the queue for a song's chords or lyrics, once a session unless asked again.
    fn ask(&mut self, kind: Analysis, id: Uuid) {
        let failed = match kind {
            Analysis::Chords => self.snapshot.chord_errors.contains_key(&id),
            Analysis::Lyrics => self.snapshot.lyrics_errors.contains_key(&id),
            Analysis::Tempo => self.snapshot.tempo_errors.contains_key(&id),
            Analysis::Guitars => self.snapshot.guitar_errors.contains_key(&id),
        };
        let running = match kind {
            Analysis::Chords => self.snapshot.is_finding_chords(id),
            Analysis::Lyrics => self.snapshot.is_finding_lyrics(id),
            Analysis::Tempo => self.snapshot.is_finding_tempo(id),
            Analysis::Guitars => self.snapshot.is_splitting_guitars(id),
        };
        if failed || running || !self.asked.insert((kind, id)) {
            return;
        }
        match kind {
            Analysis::Chords => self.queue.find_chords(id),
            Analysis::Lyrics => self.queue.find_lyrics(id),
            Analysis::Tempo => self.queue.find_tempo(id),
            Analysis::Guitars => self.queue.split_guitars(id),
        }
    }

    /// Keeps the tempo the person set (`None`: the one found) in the library.
    fn set_tempo(&mut self, id: Uuid, bpm: Option<f64>) {
        if let Err(error) = self.library.set_bpm(id, bpm) {
            self.error = Some(error.to_string());
            return;
        }
        if let Some(song) = self.songs.iter_mut().find(|song| song.id == id) {
            song.bpm = bpm;
        }
    }

    /// Splits the guitar track: at once when it was split before, else after an explanation.
    fn request_split_guitars(&mut self, id: Uuid) -> Task<Message> {
        match GuitarSplit::saved(&self.library.folder(id)).map(|split| split.result()) {
            Some(GuitarSplitResult::Split(parts)) => {
                return self.change_guitars(|library| library.split_guitar(id, &parts));
            }
            Some(GuitarSplitResult::Single(kind)) => self.dialog = Some(Dialog::SingleGuitar(id, kind)),
            None => self.dialog = Some(Dialog::SplitGuitars(id)),
        }
        Task::none()
    }

    /// Changes the guitar tracks in the library, then loads them in the player.
    fn change_guitars(&mut self, change: impl FnOnce(&Library) -> separatron_library::Result<bool>) -> Task<Message> {
        if let Err(error) = change(&self.library) {
            self.error = Some(error.to_string());
            return Task::none();
        }
        self.reload();
        self.refresh_player()
    }

    fn open_track_name(&mut self, song: Uuid, kind: StemKind) -> Task<Message> {
        let Some((name, own_name)) = self.mixer.names_of(kind) else { return Task::none() };
        let is_group = self.mixer.names_group(kind);
        self.dialog = Some(Dialog::RenameTrack { song, kind, name, own_name, is_group });
        iced::widget::operation::focus(dialogs::TRACK_NAME_FIELD)
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        // Leaving the song or its lyrics while editing: an edit without changes just ends; one with
        // changes asks first (Save, Don't Save, Cancel).
        let leaves = match &message {
            Message::Select(id) => self.editing.as_ref().is_some_and(|editing| editing.song != *id),
            Message::ShowDetail(mode) => *mode != DetailMode::Lyrics,
            _ => false,
        };
        if leaves && let Some(editing) = self.editing.as_mut() {
            if editing.is_changed() {
                self.dialog = Some(Dialog::LeaveEdit(Box::new(message)));
                return Task::none();
            }
            self.editing = None;
        }
        match message {
            Message::Snapshot(snapshot) => {
                let finished = self.snapshot.current.is_some() && snapshot.current != self.snapshot.current;
                self.snapshot = *snapshot;
                self.reload();
                if finished {
                    self.read_models();
                }
                return self.refresh_player();
            }
            Message::Page(page) => {
                self.page = page;
                self.renaming = None;
                // A song that isn't on the page isn't chosen any more.
                if let Some(id) = self.selection
                    && !self.page_includes(page, id)
                {
                    return self.select(None);
                }
            }
            Message::Search(search) => self.search = search,
            Message::Select(id) => return self.select(Some(id)),
            Message::Mixer(message) => {
                let opens = matches!(message, MixerMessage::ToggleTempo) && !self.mixer.tempo_open;
                match self.mixer.update(message, &self.library) {
                    MixerRequest::None => {}
                    MixerRequest::SetTempo(id, bpm) => self.set_tempo(id, bpm),
                    MixerRequest::FindTempo(id) => {
                        self.asked.insert((Analysis::Tempo, id));
                        self.queue.find_tempo(id);
                    }
                    MixerRequest::SplitGuitars(id) => return self.request_split_guitars(id),
                    MixerRequest::CancelGuitars(id) => self.queue.cancel_guitars(id),
                    MixerRequest::JoinGuitars(id) => return self.change_guitars(|library| library.join_guitars(id)),
                    MixerRequest::Rename(id, kind) => return self.open_track_name(id, kind),
                }
                if opens && self.mixer.tempo_open {
                    self.toolbar_menu = None;
                    return iced::widget::operation::focus(mixer::TEMPO_FIELD);
                }
            }
            Message::ChooseFiles => {
                return Task::perform(
                    async {
                        let files = rfd::AsyncFileDialog::new()
                            .set_title(t("Import Songs"))
                            .add_filter(t("Audio"), &LibraryRules::AUDIO_EXTENSIONS)
                            .pick_files()
                            .await;
                        files.unwrap_or_default().into_iter().map(|file| file.path().to_owned()).collect()
                    },
                    Message::FilesChosen,
                );
            }
            Message::FilesChosen(paths) => return self.read_drafts(paths),
            Message::DraftsMade(drafts, failures) => {
                if drafts.is_empty() {
                    if !failures.is_empty() {
                        self.dialog = Some(Dialog::failures(failures));
                    }
                } else {
                    self.dialog = Some(Dialog::Import(ImportState { drafts, preset: self.default_preset, failures }));
                }
            }
            Message::DraftTitle(index, title) => {
                if let Some(Dialog::Import(state)) = &mut self.dialog
                    && let Some(draft) = state.drafts.get_mut(index)
                {
                    draft.title = title;
                }
            }
            Message::DraftArtist(index, artist) => {
                if let Some(Dialog::Import(state)) = &mut self.dialog
                    && let Some(draft) = state.drafts.get_mut(index)
                {
                    draft.artist = artist;
                }
            }
            Message::ImportPreset(preset) => {
                if let Some(Dialog::Import(state)) = &mut self.dialog {
                    state.preset = preset;
                }
            }
            Message::ConfirmImport => {
                let Some(Dialog::Import(state)) = self.dialog.take() else { return Task::none() };
                if !state.is_ready() {
                    self.dialog = Some(Dialog::Import(state));
                    return Task::none();
                }
                self.importing += state.drafts.len();
                let library = Arc::clone(&self.library);
                let playlist = self.selected_playlist().map(|playlist| playlist.id);
                let ImportState { drafts, preset, failures: earlier } = state;
                return Task::perform(
                    blocking(move || files::import(&library, &drafts, Some(preset))),
                    move |result| {
                        let (added, mut failures) = result.unwrap_or_default();
                        failures.splice(0..0, earlier.clone());
                        Message::Imported { added, failures, preset, playlist }
                    },
                );
            }
            Message::Imported { added, failures, preset, playlist } => {
                self.importing = self.importing.saturating_sub(added.len() + failures.len());
                if self.importing > 0 && added.is_empty() {
                    self.importing = 0;
                }
                if let Some(playlist) = playlist {
                    let _ = self.library.add_to_playlist(playlist, &added);
                }
                self.reload();
                for id in &added {
                    self.queue.separate(*id, preset);
                }
                if !failures.is_empty() {
                    self.dialog = Some(Dialog::failures(failures));
                }
                if let Some(last) = added.last().copied() {
                    // A new song opens on its tracks, whatever the last song showed.
                    if self.editing.is_none() {
                        self.detail_mode = DetailMode::Tracks;
                        self.followed_row = None;
                    }
                    if !self.page_includes(self.page, last) {
                        self.page = Page::All;
                    }
                    self.search.clear();
                    return self.select(Some(last));
                }
            }
            Message::FileHovered => self.drop_hover = true,
            Message::FilesHoveredLeft => self.drop_hover = false,
            Message::FileDropped(path) => {
                self.drop_hover = false;
                self.dropped.push(path);
                return Task::perform(
                    async {
                        let _ = runtime().spawn(tokio::time::sleep(Duration::from_millis(150))).await;
                    },
                    |_| Message::DropsSettled,
                );
            }
            Message::DropsSettled => {
                if !self.dropped.is_empty() && self.dialog.is_none() {
                    let paths = std::mem::take(&mut self.dropped);
                    return self.read_drafts(paths);
                }
            }
            Message::Separate(id, preset) => self.separate(id, preset),
            Message::SeparateWith(choice) => {
                if let Some(id) = self.selection {
                    self.separate(id, choice.0);
                }
            }
            Message::ChoosePreset(preset) => self.separate_preset = Some(preset),
            Message::CancelSeparation(id) => self.queue.cancel(id),
            Message::ToggleInspector => self.show_inspector = !self.show_inspector,
            Message::TitleEdited(title) => {
                self.title_draft = title;
                self.save_title_and_artist(false);
            }
            Message::TitleSubmitted => self.save_title_and_artist(true),
            Message::ArtistEdited(artist) => {
                self.artist_draft = artist;
                self.save_title_and_artist(false);
            }
            Message::NotesEdited(action) => {
                let edits = action.is_edit();
                self.notes.perform(action);
                if edits && let Some(id) = self.selection {
                    let notes = self.notes.text();
                    let notes = notes.strip_suffix('\n').unwrap_or(&notes);
                    if self.library.set_notes(id, notes).is_ok()
                        && let Some(song) = self.songs.iter_mut().find(|song| song.id == id)
                    {
                        song.notes = notes.to_owned();
                    }
                }
            }
            Message::RequestDelete(id) if !self.settings.confirm_delete => return self.delete(id),
            Message::RequestDelete(id) => self.dialog = Some(Dialog::DeleteSong(id)),
            Message::ConfirmDelete(id) => {
                self.dialog = None;
                return self.delete(id);
            }
            Message::Undo => return self.undo(),
            Message::DismissUndo => {
                self.deleted = None;
                files::empty_deleted(self.library.root());
            }
            Message::NewPlaylist => return self.new_playlist(&[]),
            Message::StartRename(id) => {
                let name =
                    self.playlists.iter().find(|playlist| playlist.id == id).map(|playlist| playlist.name.clone());
                if let Some(name) = name {
                    self.renaming = Some((id, name));
                    return iced::widget::operation::focus(sidebar::RENAME_FIELD);
                }
            }
            Message::RenameEdited(name) => {
                if let Some((_, draft)) = &mut self.renaming {
                    *draft = name;
                }
            }
            Message::RenameSubmitted => {
                if let Some((id, name)) = self.renaming.take() {
                    let _ = self.library.rename_playlist(id, &name);
                    self.reload();
                }
            }
            Message::RequestDeletePlaylist(id) => self.dialog = Some(Dialog::DeletePlaylist(id)),
            Message::ConfirmDeletePlaylist(id) => {
                self.dialog = None;
                let _ = self.library.delete_playlist(id);
                if self.page == Page::Playlist(id) {
                    self.page = Page::All;
                }
                self.reload();
            }
            Message::AddToPlaylist(choice) => {
                let Some(song) = self.selection else { return Task::none() };
                match choice.id {
                    Some(playlist) => {
                        let _ = self.library.add_to_playlist(playlist, &[song]);
                        self.reload();
                    }
                    None => return self.new_playlist(&[song]),
                }
            }
            Message::RemoveFromPlaylist(playlist, song) => {
                let _ = self.library.remove_from_playlist(playlist, song);
                self.reload();
            }
            Message::OpenAddSongs(playlist) => {
                self.dialog = Some(Dialog::AddSongs { playlist, chosen: BTreeSet::new() });
            }
            Message::AddSongsToggled(id, on) => {
                if let Some(Dialog::AddSongs { chosen, .. }) = &mut self.dialog {
                    if on {
                        chosen.insert(id);
                    } else {
                        chosen.remove(&id);
                    }
                }
            }
            Message::ConfirmAddSongs => {
                if let Some(Dialog::AddSongs { playlist, chosen }) = self.dialog.take() {
                    // In the library's order, newest first.
                    let ids: Vec<Uuid> =
                        self.songs.iter().map(|song| song.id).filter(|id| chosen.contains(id)).collect();
                    let _ = self.library.add_to_playlist(playlist, &ids);
                    self.reload();
                }
            }
            Message::CloseDialog => {
                match &self.dialog {
                    Some(Dialog::Export(state)) => state.cancel(),
                    Some(Dialog::YouTube(state)) => state.cancel(),
                    _ => {}
                }
                self.dialog = None;
            }
            Message::ConfirmSplitGuitars(id) => {
                self.dialog = None;
                self.queue.split_guitars(id);
            }
            Message::SplitGuitarsAnyway(id) => {
                self.dialog = None;
                if let Some(split) = GuitarSplit::saved(&self.library.folder(id)) {
                    return self.change_guitars(|library| library.split_guitar(id, &split.parts()));
                }
            }
            Message::TrackNameEdited(name) => {
                if let Some(Dialog::RenameTrack { name: draft, .. }) = &mut self.dialog {
                    *draft = name;
                }
            }
            Message::ConfirmTrackName => {
                if let Some(Dialog::RenameTrack { song, kind, name, .. }) = self.dialog.take() {
                    if let Err(error) = self.library.rename_track(song, kind, &name) {
                        self.error = Some(error.to_string());
                    }
                    self.mixer.read_names(&self.library);
                }
            }
            Message::OpenExport(id) => {
                if self.can_export(id) {
                    self.dialog = Some(Dialog::Export(ExportState::new(id)));
                }
            }
            Message::Export(message) => return self.handle_export(message),
            Message::OpenPdf(id) => return self.open_pdf(id),
            Message::OpenGridPdf(id) => return self.open_grid_pdf(id),
            Message::Pdf(message) => return self.handle_pdf(message),
            Message::Editor(message) => return self.handle_editor(message),
            Message::Settings(message) => return self.handle_settings(message),
            Message::YouTube(message) => return self.handle_youtube(message),
            Message::Tuner(message) => return self.handle_tuner(message),
            Message::Menu(message) => return self.handle_menu(message),
            Message::ToolbarMenu(menu) => {
                self.toolbar_menu = if menu == self.toolbar_menu { None } else { menu };
            }
            Message::ToolbarChoose(message) => {
                self.toolbar_menu = None;
                return self.handle(*message);
            }
            Message::ListMenu(menu) => {
                self.list_menu = if menu == self.list_menu { None } else { menu };
            }
            Message::ListChoose(message) => {
                self.list_menu = None;
                return self.handle(*message);
            }
            Message::SortSongs(field) => {
                if field != self.song_sort {
                    self.song_sort = field;
                    self.song_sort_ascending = field.starts_ascending();
                }
            }
            Message::SortAscending(ascending) => self.song_sort_ascending = ascending,
            Message::ToggleTrackControls => {
                self.show_track_controls = !self.show_track_controls && self.mixer.has_tracks();
            }
            Message::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            Message::Quit => return iced::exit(),
            Message::FocusSearch => return iced::widget::operation::focus(song_list::SEARCH_FIELD),
            Message::ShowInFolder(id) => {
                let folder = self.library.folder(id).path;
                return Task::perform(blocking(move || open::that_detached(folder)), |_| Message::Nothing);
            }
            Message::Louder => self.mixer.nudge_volume(0.1),
            Message::Softer => self.mixer.nudge_volume(-0.1),
            Message::MoveTrack(offset) => self.mixer.move_selection(offset),
            Message::ToggleTrack => self.mixer.toggle_selected(&self.library),
            Message::SoloTrack => self.mixer.solo_selected(&self.library),
            Message::SystemTheme(mode) => self.system_mode = mode,
            Message::Nothing => {}
            Message::ReleaseFound(release) => {
                // Said once, and not over another dialog.
                if let Some(release) = release
                    && UpdateRules::is_newer(&release.tag, env!("CARGO_PKG_VERSION"))
                    && self.dialog.is_none()
                {
                    self.dialog = Some(Dialog::Update(release));
                }
            }
            Message::OpenHelp(page) => {
                self.open_menu = None;
                self.dialog = Some(Dialog::Help(page));
            }
            Message::OpenLink(page) => {
                return open_url(page);
            }
            Message::OpenRelease(page) => {
                self.dialog = None;
                return open_url(page);
            }
            Message::DismissError => self.error = None,
            Message::ShowDetail(mode) => {
                self.detail_mode = mode;
                self.followed_row = None;
                self.grid.menu = None;
            }
            Message::Grid(message) => return self.handle_grid(message),
            Message::WindowResized(size) => self.grid.window = Some(size),
            Message::ToggleChords => {
                self.show_chords = !self.show_chords;
                self.send_queue_options();
            }
            // Only with the chords shown, under which they go (always in the chord grid).
            Message::ToggleChordDiagrams if self.show_chords || self.detail_mode == DetailMode::Grid => {
                self.show_chord_diagrams = !self.show_chord_diagrams
            }
            Message::ToggleChordDiagrams => {}
            Message::ResizeChordDiagrams(height) => self.chord_diagrams_height = height,
            // Saved once the drag ends, not at every move.
            Message::ChordDiagramsResized => self.settings.chord_diagrams_height = self.chord_diagrams_height,
            Message::SetCapo(id, fret) => self.set_capo(id, fret),
            Message::MoveCapo(frets) => self.move_capo(frets),
            Message::SetKey(id, semitones) => self.set_key(id, semitones),
            Message::MoveKey(semitones) => self.move_key(semitones),
            Message::FindChords(id) if self.library.folder(id).chords_original().exists() => {
                self.dialog = Some(Dialog::FindChordsAgain(id));
            }
            Message::FindChords(id) | Message::ConfirmFindChords(id) => {
                if matches!(self.dialog, Some(Dialog::FindChordsAgain(_))) {
                    self.dialog = None;
                }
                self.asked.insert((Analysis::Chords, id));
                self.queue.find_chords(id);
            }
            Message::Picker(message) => return self.handle_picker(message),
            Message::FindLyrics(id) => {
                self.asked.insert((Analysis::Lyrics, id));
                self.queue.find_lyrics(id);
            }
            Message::LyricsScrolled(viewport) => {
                let sizes = (viewport.bounds().height, viewport.content_bounds().height);
                self.lyrics_viewport = Some(sizes);
                let Some(song) = self.selection else { return Task::none() };
                // Back from the editor: the first line it showed goes to the top.
                if let Some((edited, line)) = self.editor_top.take()
                    && edited == song
                    && line > 0
                    && let Some(y) = self.texts.offset_of_line(line, sizes)
                {
                    return iced::widget::operation::scroll_to(
                        lyrics_view::LYRICS_SCROLL,
                        iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(y) },
                    );
                }
                self.lyrics_top = self.texts.line_at(viewport.absolute_offset().y, sizes).map(|line| (song, line));
            }
            Message::Key(event) => return self.key(event),
        }
        Task::none()
    }

    fn read_drafts(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        if paths.is_empty() {
            return Task::none();
        }
        Task::perform(blocking(move || files::make_drafts(&paths)), |result| {
            let (drafts, failures) = result.unwrap_or_default();
            Message::DraftsMade(drafts, failures)
        })
    }

    fn separate(&mut self, id: Uuid, preset: SeparationPreset) {
        if self.snapshot.is_busy(id) {
            return;
        }
        self.queue.separate(id, preset);
    }

    /// Saves the inspector's title and artist. The title is cleaned when the field is submitted, and
    /// never saved empty.
    fn save_title_and_artist(&mut self, submitted: bool) {
        let Some(id) = self.selection else { return };
        if submitted {
            self.title_draft = LibraryRules::clean_title(&self.title_draft);
        }
        let title = LibraryRules::clean_title(&self.title_draft);
        let artist = LibraryRules::clean_text(&self.artist_draft);
        if self.library.edit_song(id, &title, &artist).is_ok()
            && let Some(song) = self.songs.iter_mut().find(|song| song.id == id)
        {
            song.title = title;
            song.artist = artist;
        }
    }

    fn new_playlist(&mut self, songs: &[Uuid]) -> Task<Message> {
        match self.library.new_playlist(t("New Playlist"), songs) {
            Ok(playlist) => {
                self.reload();
                if songs.is_empty() {
                    self.page = Page::Playlist(playlist.id);
                }
                self.renaming = Some((playlist.id, playlist.name));
                iced::widget::operation::focus(sidebar::RENAME_FIELD)
            }
            Err(error) => {
                self.error = Some(crate::tr!("The playlist can’t be made: {error}", error = error));
                Task::none()
            }
        }
    }

    /// Deletes a song: its row, and its folder set aside until Undo or the next deletion.
    fn delete(&mut self, id: Uuid) -> Task<Message> {
        if self.snapshot.is_busy(id) {
            self.queue.cancel(id);
        }
        if self.mixer.song() == Some(id) {
            self.mixer.unload();
        }
        // Only the last deletion can be undone: the one before goes to the trash.
        if self.deleted.take().is_some() {
            files::empty_deleted(self.library.root());
        }
        let next = {
            let visible = self.visible_songs();
            let index = visible.iter().position(|song| song.id == id);
            index
                .and_then(|index| visible.get(index + 1).or_else(|| index.checked_sub(1).and_then(|i| visible.get(i))))
                .map(|song| song.id)
        };
        match self.library.delete_song(id) {
            Ok(deleted) => {
                if let Err(error) = files::set_aside(self.library.root(), id) {
                    self.error = Some(crate::tr!("The song’s files couldn’t be moved: {error}", error = error));
                }
                self.deleted = deleted;
            }
            Err(error) => self.error = Some(crate::tr!("The song can’t be deleted: {error}", error = error)),
        }
        self.reload();
        if self.selection == Some(id) || self.selection.is_none() { self.select(next) } else { Task::none() }
    }

    fn undo(&mut self) -> Task<Message> {
        let Some(deleted) = self.deleted.take() else { return Task::none() };
        let id = deleted.song.id;
        if let Err(error) = files::put_back(self.library.root(), id) {
            self.error = Some(crate::tr!("The song’s files couldn’t be put back: {error}", error = error));
        }
        if let Err(error) = self.library.restore_song(&deleted) {
            self.error = Some(crate::tr!("The song can’t be put back: {error}", error = error));
        }
        self.reload();
        self.select(Some(id))
    }

    /// Keyboard shortcuts. Keys typed in a text field never come here.
    fn key(&mut self, event: keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed { key, modifiers, .. } = event else { return Task::none() };
        if self.open_menu.is_some() {
            self.open_menu = None;
            if key == Key::Named(Named::Escape) {
                return Task::none();
            }
        }
        if modifiers.command() && matches!(key.as_ref(), Key::Character("q" | "Q")) {
            return iced::exit();
        }
        if let Some(Dialog::Pdf(_)) = &self.dialog
            && modifiers.command()
        {
            let zoom = match key.as_ref() {
                Key::Character("=" | "+") => Some(PdfMessage::ZoomIn),
                Key::Character("-") => Some(PdfMessage::ZoomOut),
                Key::Character("0") => Some(PdfMessage::ToggleWholePage),
                _ => None,
            };
            if let Some(zoom) = zoom {
                return self.update(Message::Pdf(zoom));
            }
        }
        if key == Key::Named(Named::Escape)
            && (self.toolbar_menu.is_some()
                || self.grid.menu.is_some()
                || self.list_menu.is_some()
                || self.show_track_controls
                || self.mixer.tempo_open
                || self.mixer.count_in_open)
        {
            self.toolbar_menu = None;
            self.grid.menu = None;
            self.list_menu = None;
            self.show_track_controls = false;
            self.mixer.tempo_open = false;
            self.mixer.count_in_open = false;
            return Task::none();
        }
        // Help, over everything but a menu.
        let help = match key.as_ref() {
            Key::Named(Named::F1) => Some(help::HelpPage::Guide),
            Key::Character("/" | "?") if modifiers.command() => Some(help::HelpPage::Shortcuts),
            // Hidden: no menu shows it (to try the window).
            Key::Character("n" | "N") if modifiers.command() && modifiers.alt() && modifiers.shift() => {
                Some(help::HelpPage::WhatsNew)
            }
            _ => None,
        };
        if let Some(page) = help
            && matches!(self.dialog, None | Some(Dialog::Help(_)))
        {
            return self.update(Message::OpenHelp(page));
        }
        if modifiers.command()
            && modifiers.shift()
            && !modifiers.alt()
            && matches!(key.as_ref(), Key::Character("t" | "T"))
            && matches!(self.dialog, None | Some(Dialog::Tuner))
        {
            return self.update(Message::Tuner(tuner::TunerMessage::Toggle));
        }
        if self.dialog.is_some() {
            let picking = matches!(self.dialog, Some(Dialog::Picker(_)));
            return match key {
                Key::Named(Named::ArrowLeft) if picking => {
                    self.update(Message::Picker(chord_picker::PickerMessage::Step(-1)))
                }
                Key::Named(Named::ArrowRight) if picking => {
                    self.update(Message::Picker(chord_picker::PickerMessage::Step(1)))
                }
                Key::Named(Named::Escape) => self.update(Message::CloseDialog),
                Key::Named(Named::Enter) => match &self.dialog {
                    Some(Dialog::Import(_)) => self.update(Message::ConfirmImport),
                    Some(Dialog::DeleteSong(id)) => self.update(Message::ConfirmDelete(*id)),
                    Some(Dialog::DeletePlaylist(id)) => self.update(Message::ConfirmDeletePlaylist(*id)),
                    Some(Dialog::AddSongs { .. }) => self.update(Message::ConfirmAddSongs),
                    Some(Dialog::Export(state)) if state.progress.is_none() => {
                        self.update(Message::Export(ExportMessage::Start))
                    }
                    Some(Dialog::Export(_)) => Task::none(),
                    Some(Dialog::Pdf(_)) => self.update(Message::Pdf(PdfMessage::Export)),
                    Some(Dialog::LeaveEdit(_)) => self.update(Message::Editor(EditorMessage::Leave { save: true })),
                    Some(Dialog::Revert(_)) => Task::none(),
                    Some(Dialog::Picker(_)) => self.update(Message::Picker(chord_picker::PickerMessage::Save)),
                    Some(Dialog::RenameSection { .. }) => {
                        self.update(Message::Grid(chord_grid::GridMessage::ConfirmRename))
                    }
                    Some(Dialog::RenameTrack { .. }) => self.update(Message::ConfirmTrackName),
                    Some(Dialog::SplitGuitars(id) | Dialog::GuitarsFailed(id, _)) => {
                        self.update(Message::ConfirmSplitGuitars(*id))
                    }
                    Some(Dialog::FindChordsAgain(id)) => self.update(Message::ConfirmFindChords(*id)),
                    Some(Dialog::GuessSections(_)) => self.update(Message::Grid(chord_grid::GridMessage::GuessAgain)),
                    Some(Dialog::Settings(_) | Dialog::Help(_) | Dialog::Tuner) => self.update(Message::CloseDialog),
                    Some(Dialog::YouTube(_)) => self.update(Message::YouTube(youtube_sheet::YouTubeMessage::Start)),
                    Some(Dialog::Update(release)) => self.update(Message::OpenRelease(release.page.clone())),
                    Some(Dialog::Alert { .. } | Dialog::SingleGuitar(..)) | None => self.update(Message::CloseDialog),
                },
                _ => Task::none(),
            };
        }
        let command = modifiers.command();
        if command && modifiers.alt() {
            let song = self.selection.filter(|_| self.editing.is_none());
            let other = match key.as_ref() {
                Key::Character("k" | "K") => song.map(Message::FindChords),
                Key::Character("g" | "G") if modifiers.shift() => self.mixer.guitar_action().map(Message::Mixer),
                Key::Character("j" | "J") if modifiers.shift() && self.editing.is_none() => {
                    self.mixer.grouping_action().map(Message::Mixer)
                }
                Key::Character("n" | "N") if self.editing.is_none() => {
                    self.mixer.selected_stem.map(|kind| Message::Mixer(MixerMessage::Rename(kind)))
                }
                Key::Character("g" | "G") if self.can_change_chord() => {
                    Some(Message::Picker(chord_picker::PickerMessage::Open(None)))
                }
                Key::Character("l" | "L") => song.map(Message::FindLyrics),
                Key::Character("p" | "P") => song.filter(|id| self.can_export_grid_pdf(*id)).map(Message::OpenGridPdf),
                Key::Character("b" | "B") if modifiers.shift() => {
                    self.mixer.has_tracks().then_some(Message::Mixer(MixerMessage::ToggleCountIn))
                }
                Key::Character("b" | "B") if self.mixer.can_find_tempo() => {
                    Some(Message::Mixer(MixerMessage::FindTempo))
                }
                Key::Named(Named::ArrowUp) if song.is_some() && modifiers.shift() => Some(Message::MoveKey(1)),
                Key::Named(Named::ArrowDown) if song.is_some() && modifiers.shift() => Some(Message::MoveKey(-1)),
                // Shift and 0 is ")" on many keyboards.
                Key::Character("0" | ")") if modifiers.shift() => song.map(|id| Message::SetKey(id, 0)),
                Key::Named(Named::ArrowUp) if song.is_some() => Some(Message::MoveCapo(1)),
                Key::Named(Named::ArrowDown) if song.is_some() => Some(Message::MoveCapo(-1)),
                Key::Character("0") => song.map(|id| Message::SetCapo(id, 0)),
                Key::Character("m" | "M") if modifiers.shift() => Some(Message::Mixer(MixerMessage::AllOff)),
                Key::Character("s" | "S") if !modifiers.shift() => Some(Message::ToggleSidebar),
                Key::Named(Named::Delete | Named::Backspace) => match self.page {
                    Page::Playlist(playlist) => song.map(|id| Message::RemoveFromPlaylist(playlist, id)),
                    _ => None,
                },
                _ => None,
            };
            if let Some(message) = other {
                return self.update(message);
            }
            let edit = match key.as_ref() {
                Key::Character("e" | "E") if modifiers.shift() => Some(EditorMessage::RequestRevert),
                Key::Character("e" | "E") => Some(EditorMessage::Start),
                Key::Character(".") => Some(EditorMessage::Cancel),
                Key::Named(Named::ArrowLeft) if self.editing.is_some() => Some(EditorMessage::Step(-1)),
                Key::Named(Named::ArrowRight) if self.editing.is_some() => Some(EditorMessage::Step(1)),
                _ => None,
            };
            if let Some(edit) = edit {
                return self.update(Message::Editor(edit));
            }
        }
        if self.editing.is_some() {
            match key.as_ref() {
                Key::Character("s" | "S") if command => return self.update(Message::Editor(EditorMessage::Save)),
                Key::Named(Named::Escape) => return self.update(Message::Editor(EditorMessage::EndTyping)),
                _ => {}
            }
        }
        let mixer = |message: MixerMessage| Message::Mixer(message);
        let message = match key.as_ref() {
            Key::Named(Named::Space) if !command => Some(mixer(MixerMessage::TogglePlayback)),
            Key::Named(Named::Escape) => {
                self.renaming = None;
                None
            }
            Key::Named(Named::ArrowLeft) if command => Some(mixer(MixerMessage::ReturnToStart)),
            Key::Named(Named::ArrowLeft) => Some(mixer(MixerMessage::Skip(-SKIP_SECONDS))),
            Key::Named(Named::ArrowRight) => Some(mixer(MixerMessage::Skip(SKIP_SECONDS))),
            Key::Named(Named::ArrowUp) if command => Some(Message::Louder),
            Key::Named(Named::ArrowDown) if command => Some(Message::Softer),
            Key::Named(Named::ArrowUp) if modifiers.alt() => Some(Message::MoveTrack(-1)),
            Key::Named(Named::ArrowDown) if modifiers.alt() => Some(Message::MoveTrack(1)),
            Key::Named(Named::ArrowUp | Named::ArrowDown) => {
                let visible: Vec<Uuid> = self.visible_songs().iter().map(|song| song.id).collect();
                let index = self.selection.and_then(|id| visible.iter().position(|other| *other == id));
                let next = match (index, key == Key::Named(Named::ArrowUp)) {
                    (Some(index), true) => index.checked_sub(1),
                    (Some(index), false) => Some((index + 1).min(visible.len().saturating_sub(1))),
                    (None, _) => (!visible.is_empty()).then_some(0),
                };
                next.and_then(|index| visible.get(index).copied()).map(Message::Select)
            }
            Key::Named(Named::Delete | Named::Backspace) => self.selection.map(|id| match self.page {
                // In a playlist, Delete takes the song out of the playlist only.
                Page::Playlist(playlist) => Message::RemoveFromPlaylist(playlist, id),
                _ => Message::RequestDelete(id),
            }),
            Key::Named(Named::Enter) if command => {
                self.selected_song().map(|song| Message::Separate(song.id, song.preset.unwrap_or(self.default_preset)))
            }
            Key::Character(c) if command => match c {
                "o" | "O" if modifiers.shift() => Some(Message::YouTube(youtube_sheet::YouTubeMessage::Open)),
                "o" => Some(Message::ChooseFiles),
                "," => Some(Message::Settings(SettingsMessage::Open)),
                "e" | "E" if !modifiers.shift() && !modifiers.alt() => self.selection.map(Message::OpenExport),
                "e" | "E" if !modifiers.alt() => self.selection.map(Message::OpenPdf),
                "n" => Some(Message::NewPlaylist),
                "i" => Some(Message::ToggleInspector),
                "f" => Some(Message::FocusSearch),
                "a" | "A" if modifiers.shift() => match self.page {
                    Page::Playlist(playlist) => Some(Message::OpenAddSongs(playlist)),
                    _ => None,
                },
                "r" | "R" if modifiers.shift() => self.selection.map(Message::ShowInFolder),
                "d" | "D" if modifiers.shift() => Some(mixer(MixerMessage::ToggleGroup(TrackGroup::Drums))),
                "j" | "J" if modifiers.shift() && self.mixer.has_group(TrackGroup::Guitars) => {
                    Some(mixer(MixerMessage::ToggleGroup(TrackGroup::Guitars)))
                }
                "t" if self.detail_mode != DetailMode::Tracks => Some(Message::ToggleTrackControls),
                "m" | "M" if modifiers.shift() => Some(mixer(MixerMessage::AllOn)),
                "l" | "L" if modifiers.shift() => Some(mixer(MixerMessage::ClearLoop)),
                "l" => Some(mixer(MixerMessage::ToggleLoop)),
                "b" | "B" if modifiers.shift() => Some(mixer(MixerMessage::ToggleTempo)),
                "b" => Some(mixer(MixerMessage::ToggleMetronome)),
                "[" => Some(mixer(MixerMessage::Slower)),
                "]" => Some(mixer(MixerMessage::Faster)),
                "0" => Some(mixer(MixerMessage::NormalSpeed)),
                "=" | "+" => Some(mixer(MixerMessage::ZoomIn)),
                "-" => Some(mixer(MixerMessage::ZoomOut)),
                "." => self.selection.map(Message::CancelSeparation),
                "z" | "Z" if modifiers.shift() => {
                    self.can_redo_sections().then_some(Message::Grid(chord_grid::GridMessage::Redo))
                }
                "z" if self.can_undo_sections() => Some(Message::Grid(chord_grid::GridMessage::Undo)),
                "z" => Some(Message::Undo),
                "1" => Some(Message::ShowDetail(DetailMode::Tracks)),
                "2" => Some(Message::ShowDetail(DetailMode::Lyrics)),
                "3" => Some(Message::ShowDetail(DetailMode::Grid)),
                "k" | "K" if modifiers.shift() => Some(Message::ToggleChords),
                "g" | "G" if modifiers.shift() => Some(Message::ToggleChordDiagrams),
                _ => None,
            },
            Key::Character("m") => Some(Message::ToggleTrack),
            Key::Character("i") => Some(mixer(MixerMessage::LoopEdge(true))),
            Key::Character("o") => Some(mixer(MixerMessage::LoopEdge(false))),
            Key::Character("s") => Some(Message::SoloTrack),
            _ => None,
        };
        message.map_or_else(Task::none, |message| self.update(message))
    }

    fn view(&self) -> Element<'_, Message> {
        let mut columns = row![];
        if self.show_sidebar {
            columns = columns
                .push(container(self.sidebar()).width(style::width::SIDEBAR).height(Length::Fill).style(style::sidebar))
                .push(rule::vertical(1));
        }
        let mut columns = columns.push(row![
            container(self.song_list()).width(style::width::SONG_LIST).height(Length::Fill),
            rule::vertical(1),
            container(self.detail()).width(Length::Fill).height(Length::Fill),
        ]);
        if self.show_inspector {
            columns = columns
                .push(rule::vertical(1))
                .push(container(self.inspector()).width(style::width::INSPECTOR).height(Length::Fill));
        }
        let mut content = column![];
        if let Some(error) = &self.error {
            content = content.push(dialogs::banner(error.clone(), "OK", Message::DismissError));
        }
        let content = column![self.menu_bar(), rule::horizontal(1), content.push(columns)];
        let mut layers = stack![content];
        if let Some(menu) = self.menu_overlay() {
            layers = layers.push(menu);
        }
        if let Some(menu) = self.list_menu_overlay() {
            layers = layers.push(menu);
        }
        if let Some(menu) = self.section_menu_overlay() {
            layers = layers.push(menu);
        }
        if let Some(dialog) = &self.dialog {
            layers = layers.push(self.dialog_view(dialog));
        }
        layers.into()
    }
}

/// "1 song", "3 songs".
pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// "3:07", or "1:02:03" past an hour.
pub fn duration_label(seconds: f64) -> String {
    separatron_core::MixRules::timecode(seconds)
}

/// The state of a song in a word.
pub fn state_label(state: SeparationState) -> &'static str {
    state.display_name()
}
