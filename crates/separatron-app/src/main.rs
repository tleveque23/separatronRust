//! Separatron, the desktop app. For now: one window with the separation
//! presets and the state of the separation engine, to check the build on
//! Windows, Linux, and macOS.

use iced::widget::{button, column, container, radio, row, text};
use iced::{Element, Length, Size, Task};
use separatron_core::{SeparationPreset, StemKind};
use separatron_engine::{EngineRuntime, EngineStatus};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

fn main() -> iced::Result {
    let result = iced::application(Separatron::new, Separatron::update, Separatron::view)
        .title("Separatron")
        .window_size(Size::new(720.0, 520.0))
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
}

#[derive(Debug, Clone)]
enum Message {
    PresetChosen(SeparationPreset),
    EngineChecked,
    InstallEngine,
    EngineInstalled(Result<(), String>),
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
        (Self { preset: SeparationPreset::Standard, engine, cancel, engine_error: None, installing: false }, check)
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
        }
        Task::none()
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
        ]
        .spacing(16)
        .max_width(560);
        if let Some(error) = &self.engine_error {
            content = content.push(text(error.clone()));
        }
        container(content).padding(24).width(Length::Fill).height(Length::Fill).into()
    }
}

impl Drop for Separatron {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
