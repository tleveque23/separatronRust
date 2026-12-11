//! The song's player: the transport bar (start, play, loop, position, volume, speed, zoom) and the
//! track lanes (on/off, solo, volume, pan, waveform), with the drum parts under a Drums group.
//! Port of the Mac app's `TransportBar`, `StemList`, `StemRow` and `DrumGroupRow`.

use crate::i18n::t;
use crate::icons;
use crate::style::{self, size, space};
use crate::waveform::{Lane, LaneEvent, Ruler, View};
use iced::widget::{
    Space, button, canvas, column, container, mouse_area, pick_list, row, rule, scrollable, slider, text, toggler,
    tooltip,
};
use iced::{Alignment, Element, Length, Subscription, Task};
use separatron_audio::{Player, PlayerState, TrackSource};
use separatron_core::{MixRules, Peaks, PlaybackSpeed, SeparationState, StemKind, TimelineWindow};
use separatron_library::{Library, Song, Stem};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// How far the skip keys move.
pub const SKIP_SECONDS: f64 = 5.0;
/// The header of a lane: switch, solo, name, volume, pan. The ruler starts after it, so times line up.
pub const HEADER_WIDTH: f32 = 408.0;
const LABEL_WIDTH: f32 = 136.0;
const LANE_HEIGHT: f32 = 48.0;
/// How far the drum parts' names move in under the Drums group.
const DRUM_INDENT: f32 = 24.0;
/// The speeds of the speed menu.
/// The play button's diameter.
pub const PLAY_SIZE: f32 = 32.0;
pub const TRACK_CONTROLS_WIDTH: f32 = 360.0;
const SPEEDS: [f64; 7] = [0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5];

#[derive(Debug, Clone)]
pub enum MixerMessage {
    TogglePlayback,
    ReturnToStart,
    Skip(f64),
    ToggleLoop,
    /// The position slider moves; the player seeks when it is let go.
    PositionSlid(f64),
    PositionReleased,
    Slower,
    Faster,
    NormalSpeed,
    Speed(SpeedChoice),
    MasterVolume(f64),
    ZoomIn,
    ZoomOut,
    Lane(LaneEvent),
    TrackOn(StemKind, bool),
    Volume(StemKind, f64),
    Pan(StemKind, f64),
    CenterPan(StemKind),
    /// A slider was let go: save the track.
    SaveTrack(StemKind),
    Solo(Vec<StemKind>),
    AllOn,
    AllOff,
    DrumsOn(bool),
    ToggleDrums,
    SelectStem(StemKind),
    PeaksLoaded(Uuid, StemKind, Option<Arc<Peaks>>),
    /// Move the playhead to a time (a chord, a line of the lyrics).
    SeekTo(f64),
    Tick,
}

/// A speed in the speed menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedChoice(f64);

impl std::fmt::Display for SpeedChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&PlaybackSpeed::label(self.0))
    }
}

/// What the loaded audio depends on: another song, state, or set of tracks loads again.
#[derive(Debug, Clone, PartialEq)]
struct LoadKey {
    id: Uuid,
    state: SeparationState,
    stems: Vec<String>,
}

pub struct Mixer {
    player: Player,
    state: PlayerState,
    loaded: Option<LoadKey>,
    /// The song's tracks with their mixer settings, in order; empty when it plays its original file.
    stems: Vec<Stem>,
    peaks: HashMap<StemKind, Arc<Peaks>>,
    /// Peaks that could not be read: the lane stays empty instead of loading forever.
    unreadable: HashSet<StemKind>,
    missing: Vec<String>,
    timeline: TimelineWindow,
    pub drums_expanded: bool,
    /// The track the M and S keys act on.
    pub selected_stem: Option<StemKind>,
    /// While a lane is dragged: whether to play again after.
    resume_after_scrub: Option<bool>,
    /// The position slider while it is dragged.
    scrub: Option<f64>,
    /// The song's length from the library, until the player knows it.
    fallback_duration: f64,
}

impl Mixer {
    pub fn new(output: Option<String>) -> Self {
        let mut player = Player::new();
        player.set_output_device(output);
        let state = player.state();
        Self {
            player,
            state,
            loaded: None,
            stems: Vec::new(),
            peaks: HashMap::new(),
            unreadable: HashSet::new(),
            missing: Vec::new(),
            timeline: TimelineWindow::default(),
            drums_expanded: true,
            selected_stem: None,
            resume_after_scrub: None,
            scrub: None,
            fallback_duration: 0.0,
        }
    }

    pub fn subscription(&self) -> Subscription<MixerMessage> {
        if self.state.is_playing {
            iced::time::every(Duration::from_millis(33)).map(|_| MixerMessage::Tick)
        } else {
            Subscription::none()
        }
    }

    /// The song playing, if any.
    pub fn song(&self) -> Option<Uuid> {
        self.loaded.as_ref().map(|key| key.id)
    }

    /// Loads the song's tracks (or its original file) when the song, its state, or its tracks changed.
    /// Returns the reading of the waveforms.
    pub fn show(&mut self, song: Option<&Song>, library: &Library) -> Task<MixerMessage> {
        let Some(song) = song else {
            if self.loaded.take().is_some() {
                self.player.load(&[]);
                self.stems.clear();
                self.missing.clear();
                self.state = self.player.state();
            }
            return Task::none();
        };
        self.fallback_duration = song.duration;
        let stems = if song.state == SeparationState::Separated {
            library.stems(song.id).unwrap_or_default()
        } else {
            Vec::new()
        };
        let key =
            LoadKey { id: song.id, state: song.state, stems: stems.iter().map(|stem| stem.kind_raw.clone()).collect() };
        if self.loaded.as_ref() == Some(&key) {
            return Task::none();
        }
        let new_song = self.loaded.as_ref().is_none_or(|old| old.id != key.id);
        if new_song {
            self.selected_stem = None;
        }
        if new_song || self.loaded.as_ref().is_some_and(|old| old.stems != key.stems) {
            self.timeline.show_all();
        }
        self.loaded = Some(key);
        self.stems.clear();
        self.peaks.clear();
        self.unreadable.clear();
        let folder = library.folder(song.id);
        let mut sources = Vec::new();
        let mut reads = Vec::new();
        for stem in stems {
            let Some(kind) = stem.kind() else { continue };
            sources.push(TrackSource {
                name: stem.title().to_owned(),
                path: folder.stem(kind),
                gain: MixRules::gain(stem.volume, stem.is_muted) as f32,
                pan: stem.pan as f32,
            });
            let (audio, cache, id) = (folder.stem(kind), folder.peaks_of(kind), song.id);
            reads.push(Task::perform(
                async move {
                    crate::runtime()
                        .spawn_blocking(move || {
                            separatron_audio::load_or_build_peaks(&audio, &cache).ok().map(Arc::new)
                        })
                        .await
                        .ok()
                        .flatten()
                },
                move |peaks| MixerMessage::PeaksLoaded(id, kind, peaks),
            ));
            self.stems.push(stem);
        }
        if sources.is_empty() {
            let name =
                if song.source_file_name.is_empty() { song.title.clone() } else { song.source_file_name.clone() };
            sources.push(TrackSource { name, path: folder.original(&song.source_extension), gain: 1.0, pan: 0.0 });
        }
        self.missing = self.player.load(&sources);
        self.state = self.player.state();
        Task::batch(reads)
    }

    /// Lets go of the song's files (before it is deleted or separated again).
    /// Plays through this output, or the system's default.
    pub fn set_output_device(&mut self, name: Option<String>) {
        self.player.set_output_device(name);
    }

    pub fn unload(&mut self) {
        self.loaded = None;
        self.stems.clear();
        self.peaks.clear();
        self.player.load(&[]);
        self.state = self.player.state();
    }

    pub fn position(&self) -> f64 {
        self.state.position
    }

    pub fn is_playing(&self) -> bool {
        self.state.is_playing
    }

    pub fn has_tracks(&self) -> bool {
        self.player.has_tracks()
    }

    pub fn timeline(&self) -> TimelineWindow {
        self.timeline
    }

    pub fn duration(&self) -> f64 {
        if self.state.duration > 0.0 { self.state.duration } else { self.fallback_duration }
    }

    pub fn update(&mut self, message: MixerMessage, library: &Library) {
        let duration = self.duration();
        match message {
            MixerMessage::TogglePlayback => self.player.toggle_playback(),
            MixerMessage::ReturnToStart => self.player.return_to_start(),
            MixerMessage::Skip(seconds) => self.player.skip(seconds),
            MixerMessage::ToggleLoop => self.player.set_looping(!self.player.is_looping()),
            MixerMessage::PositionSlid(seconds) => self.scrub = Some(seconds),
            MixerMessage::PositionReleased => {
                if let Some(seconds) = self.scrub.take() {
                    self.player.seek(seconds);
                }
            }
            MixerMessage::Slower => self.player.set_rate(PlaybackSpeed::slower(self.player.rate())),
            MixerMessage::Faster => self.player.set_rate(PlaybackSpeed::faster(self.player.rate())),
            MixerMessage::NormalSpeed => self.player.set_rate(PlaybackSpeed::NORMAL),
            MixerMessage::Speed(SpeedChoice(rate)) => self.player.set_rate(rate),
            MixerMessage::MasterVolume(volume) => self.player.set_master_volume(volume),
            MixerMessage::ZoomIn => self.zoom(2.0, None),
            MixerMessage::ZoomOut => self.zoom(0.5, None),
            MixerMessage::Lane(event) => self.lane(event, duration),
            MixerMessage::TrackOn(kind, on) => {
                self.edit(kind, |stem| stem.is_muted = !on);
                self.save(&[kind], library);
            }
            MixerMessage::Volume(kind, volume) => self.edit(kind, |stem| stem.volume = volume),
            MixerMessage::Pan(kind, pan) => {
                // Snaps to the center.
                self.edit(kind, |stem| stem.pan = if pan.abs() < 0.04 { 0.0 } else { pan });
            }
            MixerMessage::CenterPan(kind) => {
                self.edit(kind, |stem| stem.pan = 0.0);
                self.save(&[kind], library);
            }
            MixerMessage::SaveTrack(kind) => self.save(&[kind], library),
            MixerMessage::Solo(kinds) => self.solo(&kinds, library),
            MixerMessage::AllOn => self.set_all(None, true, library),
            MixerMessage::AllOff => self.set_all(None, false, library),
            MixerMessage::DrumsOn(on) => self.set_all(Some(true), on, library),
            MixerMessage::ToggleDrums => {
                self.drums_expanded = !self.drums_expanded;
                // A hidden track can't stay chosen.
                if !self.drums_expanded && self.selected_stem.is_some_and(StemKind::is_drum_part) {
                    self.selected_stem = None;
                }
            }
            MixerMessage::SelectStem(kind) => self.selected_stem = Some(kind),
            MixerMessage::PeaksLoaded(id, kind, peaks) => {
                if self.song() == Some(id) {
                    match peaks {
                        Some(peaks) => {
                            self.peaks.insert(kind, peaks);
                        }
                        None => {
                            self.unreadable.insert(kind);
                        }
                    }
                }
            }
            MixerMessage::SeekTo(seconds) => self.player.seek(seconds),
            MixerMessage::Tick => {}
        }
        self.state = self.player.state();
        if self.state.is_playing && self.resume_after_scrub.is_none() {
            self.timeline.follow(self.state.position, self.duration());
        }
    }

    fn lane(&mut self, event: LaneEvent, duration: f64) {
        match event {
            LaneEvent::ScrubStarted(fraction) => {
                self.resume_after_scrub = Some(self.player.is_playing());
                self.player.pause();
                self.player.seek(self.timeline.time_at_fraction(fraction, duration));
            }
            LaneEvent::Scrubbed(fraction) => self.player.seek(self.timeline.time_at_fraction(fraction, duration)),
            LaneEvent::ScrubEnded => {
                if self.resume_after_scrub.take() == Some(true) {
                    self.player.play();
                }
            }
            LaneEvent::Pan(fraction) => self.timeline.pan(fraction * self.timeline.length(duration), duration),
            LaneEvent::Zoom(factor, fraction) => {
                let anchor = self.timeline.time_at_fraction(fraction, duration);
                self.zoom(factor, Some(anchor));
            }
        }
    }

    /// Zooms around `anchor`, else around the playhead when it is in view, else around the middle.
    fn zoom(&mut self, factor: f64, anchor: Option<f64>) {
        let duration = self.duration();
        let anchor = anchor.unwrap_or_else(|| {
            let visible = self.timeline.fraction_of(self.state.position, duration);
            if (0.0..=1.0).contains(&visible) {
                self.state.position
            } else {
                self.timeline.time_at_fraction(0.5, duration)
            }
        });
        self.timeline.zoom_by(factor, anchor, duration);
    }

    fn edit(&mut self, kind: StemKind, change: impl FnOnce(&mut Stem)) {
        if let Some(index) = self.stems.iter().position(|stem| stem.kind() == Some(kind)) {
            change(&mut self.stems[index]);
            let stem = &self.stems[index];
            self.player.set_track(index, stem.volume, stem.pan, stem.is_muted);
        }
    }

    fn save(&self, kinds: &[StemKind], library: &Library) {
        let Some(id) = self.song() else { return };
        for stem in self.stems.iter().filter(|stem| stem.kind().is_some_and(|kind| kinds.contains(&kind))) {
            // The mixer still works when saving fails; the next change tries again.
            let _ = library.update_stem(id, stem);
        }
    }

    fn all_kinds(&self) -> Vec<StemKind> {
        self.stems.iter().filter_map(Stem::kind).collect()
    }

    fn drum_parts(&self) -> Vec<StemKind> {
        self.all_kinds().into_iter().filter(|kind| kind.is_drum_part()).collect()
    }

    /// Turns every track (or every drum part) on or off.
    fn set_all(&mut self, drums_only: Option<bool>, on: bool, library: &Library) {
        let kinds = if drums_only.is_some() { self.drum_parts() } else { self.all_kinds() };
        for kind in &kinds {
            self.edit(*kind, |stem| stem.is_muted = !on);
        }
        self.save(&kinds, library);
    }

    /// Solo: these tracks on and every other off; when they already are the only ones on, every track on.
    fn solo(&mut self, kinds: &[StemKind], library: &Library) {
        let all = self.all_kinds();
        let solo = self.is_solo(kinds);
        for kind in &all {
            let on = solo || kinds.contains(kind);
            self.edit(*kind, |stem| stem.is_muted = !on);
        }
        self.save(&all, library);
    }

    fn is_solo(&self, kinds: &[StemKind]) -> bool {
        !kinds.is_empty()
            && kinds.len() < self.stems.len()
            && self.stems.iter().all(|stem| stem.is_muted != stem.kind().is_some_and(|kind| kinds.contains(&kind)))
    }

    /// The M key: the chosen track on or off.
    pub fn toggle_selected(&mut self, library: &Library) {
        if let Some(kind) = self.selected_stem
            && let Some(stem) = self.stems.iter().find(|stem| stem.kind() == Some(kind))
        {
            let on = stem.is_muted;
            self.update(MixerMessage::TrackOn(kind, on), library);
        }
    }

    /// The S key: solo the chosen track.
    pub fn solo_selected(&mut self, library: &Library) {
        if let Some(kind) = self.selected_stem {
            self.update(MixerMessage::Solo(vec![kind]), library);
        }
    }

    /// The up and down keys: the track above or below. Starts at the first one.
    pub fn move_selection(&mut self, offset: isize) {
        let kinds: Vec<StemKind> =
            self.all_kinds().into_iter().filter(|kind| self.drums_expanded || !kind.is_drum_part()).collect();
        if kinds.is_empty() {
            return;
        }
        let index = match self.selected_stem.and_then(|kind| kinds.iter().position(|k| *k == kind)) {
            Some(index) => (index as isize + offset).clamp(0, kinds.len() as isize - 1) as usize,
            None if offset < 0 => kinds.len() - 1,
            None => 0,
        };
        self.selected_stem = Some(kinds[index]);
    }

    pub fn is_looping(&self) -> bool {
        self.player.is_looping()
    }

    pub fn selected_stem(&self) -> Option<StemKind> {
        self.selected_stem
    }

    /// True when the chosen track is heard.
    pub fn selected_is_on(&self) -> bool {
        self.selected_stem
            .and_then(|kind| self.stems.iter().find(|stem| stem.kind() == Some(kind)))
            .is_some_and(|stem| !stem.is_muted)
    }

    /// Master volume up or down by a tenth.
    pub fn nudge_volume(&mut self, delta: f64) {
        self.player.set_master_volume((self.player.master_volume() + delta).clamp(0.0, 1.0));
    }

    fn view_window(&self) -> View {
        let duration = self.duration();
        let start = self.timeline.start();
        let end = start + self.timeline.length(duration);
        let fraction = self.timeline.fraction_of(self.state.position, duration);
        let playhead = (self.player.has_tracks() && (0.0..=1.0).contains(&fraction)).then_some(fraction);
        View { start, end, playhead }
    }

    // MARK: Views

    /// The bar above the tracks.
    pub fn transport(&self) -> Element<'_, MixerMessage> {
        self.transport_bar(true)
    }

    /// The bar over the tracks or the lyrics: the lyrics have no zoom.
    pub fn transport_bar(&self, zoom: bool) -> Element<'_, MixerMessage> {
        let enabled = self.player.has_tracks();
        let duration = self.duration();
        let shown = self.scrub.unwrap_or(self.state.position);
        let on = |message: MixerMessage| enabled.then_some(message);
        let rate = self.player.rate();
        let position = slider(0.0..=duration.max(0.01), shown, MixerMessage::PositionSlid)
            .style(style::slider)
            .step(0.05)
            .on_release(MixerMessage::PositionReleased);
        let speeds: Vec<SpeedChoice> = SPEEDS.into_iter().map(SpeedChoice).collect();
        let divider = || container(rule::vertical(1)).height(24);
        let bar = row![
            icons::button(icons::SKIP_BACK, t("Go to start (Ctrl/⌘ ←)"), on(MixerMessage::ReturnToStart)),
            icons::play(
                self.state.is_playing,
                PLAY_SIZE,
                if self.state.is_playing { t("Pause (Space)") } else { t("Play (Space)") },
                icons::TipPosition::Bottom,
                on(MixerMessage::TogglePlayback)
            ),
            icons::toggle(icons::REPEAT, t("Loop (Ctrl/⌘ L)"), self.player.is_looping(), on(MixerMessage::ToggleLoop)),
            text(MixRules::timecode(shown)).width(48).align_x(Alignment::End),
            position,
            text(MixRules::timecode(duration)).width(48).style(style::secondary_text),
            divider(),
            self.volume_control(),
            divider(),
            icons::button(
                icons::TURTLE,
                t("Slower (Ctrl/⌘ [)"),
                (enabled && rate > PlaybackSpeed::MIN).then_some(MixerMessage::Slower)
            ),
            pick_list(speeds, Some(SpeedChoice(rate)), MixerMessage::Speed)
                .text_size(size::CALLOUT)
                .width(76)
                .style(style::menu),
            icons::button(
                icons::RABBIT,
                t("Faster (Ctrl/⌘ ])"),
                (enabled && rate < PlaybackSpeed::MAX).then_some(MixerMessage::Faster)
            ),
            icons::button(
                icons::RESET,
                t("Back to normal speed (Ctrl/⌘ 0)"),
                (enabled && rate != PlaybackSpeed::NORMAL).then_some(MixerMessage::NormalSpeed)
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center)
        .height(PLAY_SIZE + space::XS);
        let bar = if zoom {
            bar.push(divider())
                .push(icons::button(
                    icons::ZOOM_OUT,
                    t("Zoom out (Ctrl/⌘ −)"),
                    (enabled && self.timeline.zoom() > 1.0).then_some(MixerMessage::ZoomOut),
                ))
                .push(icons::button(
                    icons::ZOOM_IN,
                    t("Zoom in (Ctrl/⌘ +)"),
                    (enabled && self.timeline.zoom() < TimelineWindow::MAX_ZOOM).then_some(MixerMessage::ZoomIn),
                ))
        } else {
            bar
        };
        let mut content = column![bar].spacing(space::XS);
        if let Some(error) = self.player.error() {
            content = content.push(
                text(format!("⚠ {}", crate::i18n::t_str(&error))).size(size::CALLOUT).style(style::secondary_text),
            );
        }
        if !self.missing.is_empty() {
            let message = if !self.player.has_tracks() {
                t("The audio files of this song can’t be found.").to_owned()
            } else {
                crate::tr!("Files not found: {files}", files = self.missing.join(", "))
            };
            content = content.push(text(format!("⚠ {message}")).size(size::CALLOUT).style(style::secondary_text));
        }
        container(content).padding([space::SM, space::LG]).width(Length::Fill).style(style::bar).into()
    }

    /// The speaker and the master volume.
    pub fn volume_control(&self) -> Element<'_, MixerMessage> {
        let volume = self.player.master_volume();
        row![
            icons::icon(if volume > 0.0 { icons::VOLUME } else { icons::VOLUME_OFF }, 16.0)
                .style(style::secondary_text),
            slider(0.0..=1.0, volume, MixerMessage::MasterVolume).style(style::slider).step(0.01).width(80),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center)
        .into()
    }

    /// Every track with its switch, S, and volume, small enough for a popover: the mixer of the Lyrics page.
    pub fn track_controls(&self) -> Element<'_, MixerMessage> {
        let any_on = self.stems.iter().any(|stem| !stem.is_muted);
        let any_off = self.stems.iter().any(|stem| stem.is_muted);
        let mut list = column![
            row![
                text(t("Tracks")).size(size::HEADLINE).width(Length::Fill),
                small_button(t("All Off"), t("Turn every track off"), any_on.then_some(MixerMessage::AllOff)),
                small_button(t("All On"), t("Turn every track on"), any_off.then_some(MixerMessage::AllOn)),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
            rule::horizontal(1),
        ]
        .spacing(space::SM)
        .width(TRACK_CONTROLS_WIDTH);
        let parts = self.drum_parts();
        let mut drums_shown = false;
        for stem in &self.stems {
            let Some(kind) = stem.kind() else { continue };
            if kind.is_drum_part() {
                if !drums_shown {
                    drums_shown = true;
                    let any_on =
                        self.stems.iter().any(|stem| stem.kind().is_some_and(StemKind::is_drum_part) && !stem.is_muted);
                    let chevron =
                        icons::icon(if self.drums_expanded { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, 14.0);
                    list = list.push(
                        row![
                            toggler(any_on).style(style::switch).on_toggle(MixerMessage::DrumsOn).size(16),
                            solo_button(self.is_solo(&parts), parts.clone()),
                            button(row![text(t("Drums")), chevron].spacing(space::SM).align_y(Alignment::Center))
                                .style(style::toolbar)
                                .padding(0)
                                .on_press(MixerMessage::ToggleDrums),
                        ]
                        .spacing(space::MD)
                        .align_y(Alignment::Center),
                    );
                }
                if !self.drums_expanded {
                    continue;
                }
            }
            let audible = !stem.is_muted;
            let indent = if kind.is_drum_part() { DRUM_INDENT } else { 0.0 };
            list = list.push(
                row![
                    toggler(audible).style(style::switch).on_toggle(move |on| MixerMessage::TrackOn(kind, on)).size(16),
                    solo_button(self.is_solo(&[kind]), vec![kind]),
                    container(text(crate::i18n::t_str(stem.title())).wrapping(text::Wrapping::None).style(
                        move |theme: &iced::Theme| {
                            let color = theme.palette().text;
                            text::Style { color: Some(if audible { color } else { color.scale_alpha(0.45) }) }
                        }
                    ))
                    .padding(iced::Padding::default().left(indent))
                    .width(Length::Fill)
                    .clip(true),
                    slider(0.0..=1.0, stem.volume, move |volume| MixerMessage::Volume(kind, volume))
                        .style(style::slider)
                        .step(0.01)
                        .on_release(MixerMessage::SaveTrack(kind))
                        .width(96),
                ]
                .spacing(space::MD)
                .align_y(Alignment::Center),
            );
        }
        list.into()
    }

    /// The lanes under a time ruler.
    pub fn lanes(&self) -> Element<'_, MixerMessage> {
        let window = self.view_window();
        let any_on = self.stems.iter().any(|stem| !stem.is_muted);
        let any_off = self.stems.iter().any(|stem| stem.is_muted);
        let header = row![
            row![
                small_button(t("All Off"), t("Turn every track off"), any_on.then_some(MixerMessage::AllOff)),
                small_button(t("All On"), t("Turn every track on"), any_off.then_some(MixerMessage::AllOn)),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .width(HEADER_WIDTH),
            canvas(Ruler { view: window, on_event: MixerMessage::Lane }).width(Length::Fill).height(20),
        ]
        .spacing(space::MD)
        .align_y(Alignment::End);
        let mut list = column![container(header).padding([0.0, space::XS])].spacing(space::XS);
        let drum_parts = self.drum_parts();
        let mut drums_shown = false;
        for stem in &self.stems {
            let Some(kind) = stem.kind() else { continue };
            if kind.is_drum_part() {
                if !drums_shown {
                    drums_shown = true;
                    list = list.push(self.drum_group(&drum_parts, window));
                }
                if !self.drums_expanded {
                    continue;
                }
            }
            list = list.push(self.stem_row(stem, kind, window));
        }
        scrollable(container(list).padding([space::MD, space::LG])).style(style::scrollbar).height(Length::Fill).into()
    }

    fn lane_view(&self, kinds: &[StemKind], window: View, dimmed: bool) -> Element<'_, MixerMessage> {
        let layers: Vec<(Arc<Peaks>, iced::Color)> = kinds
            .iter()
            .filter_map(|kind| self.peaks.get(kind).map(|peaks| (Arc::clone(peaks), style::stem_color(*kind))))
            .collect();
        let loading = kinds.iter().any(|kind| !self.peaks.contains_key(kind) && !self.unreadable.contains(kind));
        canvas(Lane { layers, view: window, dimmed, loading, on_event: MixerMessage::Lane })
            .width(Length::Fill)
            .height(LANE_HEIGHT)
            .into()
    }

    fn stem_row(&self, stem: &Stem, kind: StemKind, window: View) -> Element<'_, MixerMessage> {
        let audible = !stem.is_muted;
        let selected = self.selected_stem == Some(kind);
        let indent = if kind.is_drum_part() { DRUM_INDENT } else { 0.0 };
        let name = mouse_area(
            container(text(crate::i18n::t_str(stem.title())).wrapping(text::Wrapping::None).style(
                move |theme: &iced::Theme| {
                    let color = theme.palette().text;
                    text::Style { color: Some(if audible { color } else { color.scale_alpha(0.45) }) }
                },
            ))
            .padding(iced::Padding::default().left(indent))
            .width(LABEL_WIDTH)
            .clip(true),
        )
        .on_press(MixerMessage::SelectStem(kind))
        .interaction(iced::mouse::Interaction::Pointer);
        let header = row![
            toggler(audible).style(style::switch).on_toggle(move |on| MixerMessage::TrackOn(kind, on)).size(16),
            solo_button(self.is_solo(&[kind]), vec![kind]),
            name,
            slider(0.0..=1.0, stem.volume, move |volume| MixerMessage::Volume(kind, volume))
                .style(style::slider)
                .step(0.01)
                .on_release(MixerMessage::SaveTrack(kind))
                .width(96),
            tooltip(
                mouse_area(
                    slider(-1.0..=1.0, stem.pan, move |pan| MixerMessage::Pan(kind, pan))
                        .style(style::slider)
                        .step(0.01)
                        .on_release(MixerMessage::SaveTrack(kind))
                        .width(48)
                )
                .on_double_click(MixerMessage::CenterPan(kind)),
                container(
                    text(crate::tr!(
                        "Pan: {pan} (double-click to center)",
                        pan = crate::i18n::pan_label(&MixRules::pan_description(stem.pan))
                    ))
                    .size(size::CALLOUT)
                )
                .padding(space::SM)
                .style(style::tooltip),
                tooltip::Position::Top,
            ),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center)
        .width(HEADER_WIDTH);
        let content =
            row![header, self.lane_view(&[kind], window, !audible)].spacing(space::MD).align_y(Alignment::Center);
        container(content)
            .padding([space::XS, space::XS])
            .style(move |theme: &iced::Theme| {
                if selected {
                    container::Style {
                        background: Some(theme.extended_palette().primary.base.color.scale_alpha(0.14).into()),
                        border: iced::Border { radius: style::radius::MEDIUM.into(), ..Default::default() },
                        ..Default::default()
                    }
                } else {
                    container::Style::default()
                }
            })
            .into()
    }

    /// The Drums row above the drum parts: a switch for all of them, and a chevron that shows or hides them.
    /// Folded, its lane shows the drum parts that are on, drawn over each other.
    fn drum_group(&self, parts: &[StemKind], window: View) -> Element<'_, MixerMessage> {
        let any_on = self.stems.iter().any(|stem| stem.kind().is_some_and(StemKind::is_drum_part) && !stem.is_muted);
        let chevron = icons::icon(if self.drums_expanded { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, 14.0);
        let folder = button(row![chevron, text(t("Drums"))].spacing(space::SM).align_y(Alignment::Center))
            .style(style::toolbar)
            .padding(0)
            .width(LABEL_WIDTH)
            .on_press(MixerMessage::ToggleDrums);
        let header = row![
            toggler(any_on).style(style::switch).on_toggle(MixerMessage::DrumsOn).size(16),
            solo_button(self.is_solo(parts), parts.to_vec()),
            folder,
            text(crate::tr!("{count} tracks", count = parts.len())).size(size::CALLOUT).style(style::secondary_text),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center)
        .width(HEADER_WIDTH);
        let lane: Element<'_, MixerMessage> = if self.drums_expanded {
            Space::new().width(Length::Fill).height(LANE_HEIGHT).into()
        } else {
            let on: Vec<StemKind> = self
                .stems
                .iter()
                .filter(|stem| !stem.is_muted)
                .filter_map(Stem::kind)
                .filter(|kind| kind.is_drum_part())
                .collect();
            self.lane_view(&on, window, false)
        };
        container(row![header, lane].spacing(space::MD).align_y(Alignment::Center))
            .padding([space::XS, space::XS])
            .into()
    }
}

fn small_button(
    label: &'static str,
    tip: &'static str,
    message: Option<MixerMessage>,
) -> Element<'static, MixerMessage> {
    tooltip(
        button(text(label).size(size::CALLOUT))
            .style(style::tinted_button)
            .padding([2.0, space::SM])
            .on_press_maybe(message),
        container(text(tip).size(size::CALLOUT)).padding(space::SM).style(style::tooltip),
        tooltip::Position::Bottom,
    )
    .into()
}

/// S: only these tracks on. Lit while they are the only ones on; a second click turns every track back on.
fn solo_button(on: bool, kinds: Vec<StemKind>) -> Element<'static, MixerMessage> {
    tooltip(
        button(text("S").size(size::CALLOUT).width(16).align_x(Alignment::Center))
            .style(style::toggle_button(on))
            .padding([2.0, space::XS])
            .on_press(MixerMessage::Solo(kinds)),
        container(text(t("Solo: only this track on, click again for all (S on the chosen track)")).size(size::CALLOUT))
            .padding(space::SM)
            .style(style::tooltip),
        tooltip::Position::Top,
    )
    .into()
}
