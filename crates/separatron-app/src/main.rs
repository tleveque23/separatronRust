//! Separatron, the desktop app. For now: one window with the separation
//! presets, the state of the separation engine, the library, and a player for
//! its songs, to check the build on Windows, Linux, and macOS.

mod player_panel;

use iced::widget::{button, column, container, radio, row, rule, scrollable, text};
use iced::{Element, Length, Size, Subscription, Task};
use player_panel::{PlayerMessage, PlayerPanel};
use separatron_core::{SeparationPreset, StemKind};
use separatron_engine::{EngineRuntime, EngineStatus};
use separatron_library::{Library, LibraryLocation};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

fn main() -> iced::Result {
    let result = iced::application(Separatron::new, Separatron::update, Separatron::view)
        .title("Separatron")
        .subscription(Separatron::subscription)
        .window_size(Size::new(860.0, 760.0))
        .run();
    // The engine's tools stop with the app.
    separatron_engine::process::terminate_all();
    result
}

struct Separatron {
    preset: SeparationPreset,
    engine: Arc<EngineRuntime>,
    /// Stops the install when the window closes.
    cancel: CancellationToken,
    /// What the last install said, when it failed.
    engine_error: Option<String>,
    installing: bool,
    /// The song library, or why it could not be opened.
    library: Result<Library, String>,
    library_location: LibraryLocation,
    player: PlayerPanel,
}

#[derive(Debug, Clone)]
enum Message {
    PresetChosen(SeparationPreset),
    EngineChecked,
    InstallEngine,
    EngineInstalled(Result<(), String>),
    Player(PlayerMessage),
}

impl Separatron {
    fn new() -> (Self, Task<Message>) {
        let engine = Arc::new(EngineRuntime::standard());
        let cancel = CancellationToken::new();
        let check = {
            let engine = Arc::clone(&engine);
            let cancel = cancel.clone();
            Task::perform(async move { engine.check(&cancel).await }, |_| Message::EngineChecked)
        };
        let library_location = LibraryLocation::standard();
        let library = Library::open(&library_location).map_err(|error| error.to_string());
        let player = PlayerPanel::new(library.as_ref().ok());
        let app = Self {
            preset: SeparationPreset::Standard,
            engine,
            cancel,
            engine_error: None,
            installing: false,
            library,
            library_location,
            player,
        };
        (app, check)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PresetChosen(preset) => self.preset = preset,
            Message::EngineChecked => {}
            Message::InstallEngine => {
                self.engine_error = None;
                self.installing = true;
                let engine = Arc::clone(&self.engine);
                let cancel = self.cancel.clone();
                return Task::perform(
                    async move { engine.ensure_ready(&cancel).await.map_err(|error| error.to_string()) },
                    Message::EngineInstalled,
                );
            }
            Message::EngineInstalled(result) => {
                self.installing = false;
                self.engine_error = result.err();
            }
            Message::Player(message) => {
                if let Ok(library) = &self.library {
                    self.player.update(message, library);
                }
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        self.player.subscription().map(Message::Player)
    }

    fn view(&self) -> Element<'_, Message> {
        let presets = SeparationPreset::ALL.into_iter().fold(column![].spacing(8), |list, preset| {
            list.push(radio(preset.display_name(), preset, Some(self.preset), Message::PresetChosen))
        });
        let tracks: Vec<&str> = self.preset.final_stems().into_iter().map(StemKind::display_name).collect();
        let status = if self.installing { EngineStatus::Installing } else { self.engine.status() };
        let device = if self.engine.has_nvidia_gpu() {
            "NVIDIA GPU (CUDA)"
        } else if cfg!(target_os = "macos") {
            "Apple GPU (Metal)"
        } else {
            "CPU"
        };
        let mut engine = row![text(format!("Separation engine: {}", status.display_name()))]
            .spacing(16)
            .align_y(iced::Alignment::Center);
        if matches!(status, EngineStatus::Missing | EngineStatus::Failed(_)) {
            engine = engine.push(button("Install the Engine").on_press(Message::InstallEngine));
        }
        let mut content = column![
            text("Separatron").size(28),
            text("Separation preset").size(16),
            presets,
            text(self.preset.summary()),
            text(format!("Tracks: {}", tracks.join(", "))),
            engine,
            text(format!("Models run on: {device}")),
            text(self.library_summary()),
        ]
        .spacing(16);
        if let Some(error) = &self.engine_error {
            content = content.push(text(error.clone()));
        }
        if let Ok(library) = &self.library {
            content = content.push(rule::horizontal(1)).push(self.player.view(library).map(Message::Player));
        }
        let content = content.max_width(760);
        scrollable(container(content).padding(24).width(Length::Fill)).height(Length::Fill).into()
    }
}

impl Separatron {
    /// How many songs and playlists the library holds, and where it is.
    fn library_summary(&self) -> String {
        let place = self.library_location.database.display();
        match &self.library {
            Ok(library) => {
                let songs = library.songs().map(|songs| songs.len()).unwrap_or(0);
                let playlists = library.playlists().map(|lists| lists.len()).unwrap_or(0);
                format!(
                    "Library: {}, {} ({place})",
                    count(songs, "song", "songs"),
                    count(playlists, "playlist", "playlists")
                )
            }
            Err(error) => format!("Library: {error} ({place})"),
        }
    }
}

/// "1 song", "3 songs".
fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

impl Drop for Separatron {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
