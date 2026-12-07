//! Separatron, the desktop app. For now: one window with the separation
//! presets, to check the build on Windows, Linux, and macOS.

use iced::widget::{column, container, radio, text};
use iced::{Element, Length, Size, Task};
use separatron_core::{SeparationPreset, StemKind};

fn main() -> iced::Result {
    iced::application(Separatron::new, Separatron::update, Separatron::view)
        .title("Separatron")
        .window_size(Size::new(720.0, 480.0))
        .run()
}

struct Separatron {
    preset: SeparationPreset,
}

#[derive(Debug, Clone, Copy)]
enum Message {
    PresetChosen(SeparationPreset),
}

impl Separatron {
    fn new() -> (Self, Task<Message>) {
        (Self { preset: SeparationPreset::Standard }, Task::none())
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PresetChosen(preset) => self.preset = preset,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let presets = SeparationPreset::ALL.into_iter().fold(column![].spacing(8), |list, preset| {
            list.push(radio(preset.display_name(), preset, Some(self.preset), Message::PresetChosen))
        });
        let tracks: Vec<&str> = self.preset.final_stems().into_iter().map(StemKind::display_name).collect();
        let content = column![
            text("Separatron").size(28),
            text("Separation preset").size(16),
            presets,
            text(self.preset.summary()),
            text(format!("Tracks: {}", tracks.join(", "))),
        ]
        .spacing(16)
        .max_width(560);
        container(content).padding(24).width(Length::Fill).height(Length::Fill).into()
    }
}
