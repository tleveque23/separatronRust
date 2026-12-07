//! A first player for the library's songs: transport, speed, loop, master volume, and the mixer of the
//! tracks. Minimal wiring of `separatron_audio::Player`; the real screens (waveforms, chord lane) come later.

use iced::widget::{button, checkbox, column, pick_list, row, slider, text, toggler};
use iced::{Alignment, Element, Length, Subscription};
use separatron_audio::{Player, PlayerState, TrackSource};
use separatron_core::{MixRules, PlaybackSpeed, SeparationState};
use separatron_library::{Library, Song, Stem};
use std::time::Duration;

/// How far the skip buttons move, like the Mac app's arrow keys.
const SKIP_SECONDS: f64 = 5.0;

/// A song in the list, shown by title and artist.
#[derive(Debug, Clone, PartialEq)]
pub struct SongChoice {
    id: uuid::Uuid,
    label: String,
}

impl std::fmt::Display for SongChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

impl SongChoice {
    fn new(song: &Song) -> Self {
        let label =
            if song.artist.is_empty() { song.title.clone() } else { format!("{} – {}", song.title, song.artist) };
        Self { id: song.id, label }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerMessage {
    SongChosen(SongChoice),
    TogglePlayback,
    ReturnToStart,
    Back,
    Forward,
    Seek(f64),
    Looping(bool),
    Slower,
    Faster,
    NormalSpeed,
    MasterVolume(f64),
    TrackOn(usize, bool),
    Volume(usize, f64),
    Pan(usize, f64),
    Solo(usize),
    /// A slider was let go: save the track's settings.
    SaveTrack(usize),
    Tick,
}

pub struct PlayerPanel {
    player: Player,
    songs: Vec<SongChoice>,
    selected: Option<SongChoice>,
    /// The song's tracks with their mixer settings; empty when it plays its original file.
    stems: Vec<Stem>,
    missing: Vec<String>,
    state: PlayerState,
}

impl PlayerPanel {
    pub fn new(library: Option<&Library>) -> Self {
        let songs = library
            .and_then(|library| library.songs().ok())
            .map(|songs| songs.iter().map(SongChoice::new).collect())
            .unwrap_or_default();
        let player = Player::new();
        let state = player.state();
        Self { player, songs, selected: None, stems: Vec::new(), missing: Vec::new(), state }
    }

    pub fn subscription(&self) -> Subscription<PlayerMessage> {
        if self.state.is_playing {
            iced::time::every(Duration::from_millis(33)).map(|_| PlayerMessage::Tick)
        } else {
            Subscription::none()
        }
    }

    pub fn update(&mut self, message: PlayerMessage, library: &Library) {
        match message {
            PlayerMessage::SongChosen(choice) => self.load(choice, library),
            PlayerMessage::TogglePlayback => self.player.toggle_playback(),
            PlayerMessage::ReturnToStart => self.player.return_to_start(),
            PlayerMessage::Back => self.player.skip(-SKIP_SECONDS),
            PlayerMessage::Forward => self.player.skip(SKIP_SECONDS),
            PlayerMessage::Seek(seconds) => self.player.seek(seconds),
            PlayerMessage::Looping(looping) => self.player.set_looping(looping),
            PlayerMessage::Slower => self.player.set_rate(PlaybackSpeed::slower(self.player.rate())),
            PlayerMessage::Faster => self.player.set_rate(PlaybackSpeed::faster(self.player.rate())),
            PlayerMessage::NormalSpeed => self.player.set_rate(PlaybackSpeed::NORMAL),
            PlayerMessage::MasterVolume(volume) => self.player.set_master_volume(volume),
            PlayerMessage::TrackOn(index, on) => {
                if let Some(stem) = self.stems.get_mut(index) {
                    stem.is_muted = !on;
                }
                self.apply(index);
                self.save(index, library);
            }
            PlayerMessage::Volume(index, volume) => {
                if let Some(stem) = self.stems.get_mut(index) {
                    stem.volume = volume;
                }
                self.apply(index);
            }
            PlayerMessage::Pan(index, pan) => {
                if let Some(stem) = self.stems.get_mut(index) {
                    // Snaps to the center, like the Mac app's pan slider.
                    stem.pan = if pan.abs() < 0.04 { 0.0 } else { pan };
                }
                self.apply(index);
            }
            PlayerMessage::Solo(index) => {
                self.solo(index);
                for index in 0..self.stems.len() {
                    self.apply(index);
                    self.save(index, library);
                }
            }
            PlayerMessage::SaveTrack(index) => self.save(index, library),
            PlayerMessage::Tick => {}
        }
        self.state = self.player.state();
    }

    fn load(&mut self, choice: SongChoice, library: &Library) {
        let song = library.song(choice.id).ok().flatten();
        self.selected = Some(choice);
        self.stems.clear();
        let Some(song) = song else {
            self.missing = self.player.load(&[]);
            return;
        };
        let folder = library.folder(song.id);
        let stems = library.stems(song.id).unwrap_or_default();
        let mut sources = Vec::new();
        if song.state == SeparationState::Separated && !stems.is_empty() {
            for stem in stems {
                let Some(kind) = stem.kind() else { continue };
                sources.push(TrackSource {
                    name: stem.title().to_owned(),
                    path: folder.stem(kind),
                    gain: MixRules::gain(stem.volume, stem.is_muted) as f32,
                    pan: stem.pan as f32,
                });
                self.stems.push(stem);
            }
        } else {
            let name =
                if song.source_file_name.is_empty() { song.title.clone() } else { song.source_file_name.clone() };
            sources.push(TrackSource { name, path: folder.original(&song.source_extension), gain: 1.0, pan: 0.0 });
        }
        self.missing = self.player.load(&sources);
    }

    /// Solo: this track on and every other off; when it already is the only one on, every track on.
    fn solo(&mut self, index: usize) {
        if self.is_solo(index) {
            for stem in &mut self.stems {
                stem.is_muted = false;
            }
        } else {
            for (other, stem) in self.stems.iter_mut().enumerate() {
                stem.is_muted = other != index;
            }
        }
    }

    fn is_solo(&self, index: usize) -> bool {
        self.stems.len() > 1 && self.stems.iter().enumerate().all(|(other, stem)| stem.is_muted != (other == index))
    }

    fn apply(&mut self, index: usize) {
        if let Some(stem) = self.stems.get(index) {
            self.player.set_track(index, stem.volume, stem.pan, stem.is_muted);
        }
    }

    fn save(&self, index: usize, library: &Library) {
        if let (Some(stem), Some(song)) = (self.stems.get(index), &self.selected) {
            // The mixer still works when saving fails; the next change tries again.
            let _ = library.update_stem(song.id, stem);
        }
    }

    pub fn view(&self, _library: &Library) -> Element<'_, PlayerMessage> {
        let mut content = column![
            text("Player").size(16),
            pick_list(self.songs.as_slice(), self.selected.as_ref(), PlayerMessage::SongChosen)
                .placeholder(if self.songs.is_empty() { "No songs in the library" } else { "Choose a song" })
                .width(Length::Fill),
        ]
        .spacing(12);
        if !self.missing.is_empty() {
            let message = if !self.player.has_tracks() {
                "The audio files of this song can’t be found.".to_owned()
            } else {
                format!("Files not found: {}", self.missing.join(", "))
            };
            content = content.push(text(message));
        }
        if let Some(error) = self.player.error() {
            content = content.push(text(error));
        }
        if !self.player.has_tracks() {
            return content.into();
        }
        let state = self.state;
        let play_label = if state.is_playing { "Pause" } else { "Play" };
        let transport = row![
            button("|◀").on_press(PlayerMessage::ReturnToStart),
            button("−5 s").on_press(PlayerMessage::Back),
            button(play_label).on_press(PlayerMessage::TogglePlayback).width(80),
            button("+5 s").on_press(PlayerMessage::Forward),
            text(format!("{} / {}", MixRules::timecode(state.position), MixRules::timecode(state.duration))),
            toggler(self.player.is_looping()).label("Loop").on_toggle(PlayerMessage::Looping),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let position = slider(0.0..=state.duration.max(0.01), state.position, PlayerMessage::Seek).step(0.05);
        let rate = self.player.rate();
        let speed = row![
            text("Speed"),
            button("Slower").on_press_maybe((rate > PlaybackSpeed::MIN).then_some(PlayerMessage::Slower)),
            text(PlaybackSpeed::label(rate)).width(48),
            button("Faster").on_press_maybe((rate < PlaybackSpeed::MAX).then_some(PlayerMessage::Faster)),
            button("100%").on_press_maybe((rate != PlaybackSpeed::NORMAL).then_some(PlayerMessage::NormalSpeed)),
            text("Volume"),
            slider(0.0..=1.0, self.player.master_volume(), PlayerMessage::MasterVolume).step(0.01).width(160),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        content = content.push(transport).push(position).push(speed);
        for (index, stem) in self.stems.iter().enumerate() {
            let solo_label = if self.is_solo(index) { "Solo ●" } else { "Solo" };
            content = content.push(
                row![
                    checkbox(!stem.is_muted).on_toggle(move |on| PlayerMessage::TrackOn(index, on)),
                    text(stem.title().to_owned()).width(120),
                    button(solo_label).on_press(PlayerMessage::Solo(index)).width(72),
                    text("Vol"),
                    slider(0.0..=1.0, stem.volume, move |volume| PlayerMessage::Volume(index, volume))
                        .step(0.01)
                        .on_release(PlayerMessage::SaveTrack(index)),
                    text(MixRules::pan_description(stem.pan)).width(90),
                    slider(-1.0..=1.0, stem.pan, move |pan| PlayerMessage::Pan(index, pan))
                        .step(0.01)
                        .on_release(PlayerMessage::SaveTrack(index))
                        .width(140),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        content.into()
    }
}
