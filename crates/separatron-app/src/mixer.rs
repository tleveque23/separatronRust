//! The song's player: the transport bar (start, play, loop, position, volume, speed, zoom) and the
//! track lanes (on/off, solo, volume, pan, waveform), with the drum parts under a Drums group.
//! Under them, the metronome as a track; in the bar, the song's tempo, which opens the tempo panel. At the
//! right of the lanes, the level meter (`level_meter.rs`), fed from the player about 30 times a second.
//! Port of the Mac app's `TransportBar`, `StemList`, `StemRow`, `DrumGroupRow`, `MetronomeRow` and `TempoPopover`.

use crate::context_menu::{Item, context_menu};
use crate::i18n::t;
use crate::icons;
use crate::level_meter::{self, LevelMeter};
use crate::reset_slider::reset_slider;
use crate::style::{self, size, space};
use crate::waveform::{Beats, Lane, LaneEvent, LoopSpan, Overlay, Ruler, View};
use iced::widget::{
    Space, button, canvas, checkbox, column, container, mouse_area, pick_list, responsive, row, rule, scrollable,
    slider, text, text_input, toggler, tooltip,
};
use iced::{Alignment, Element, Length, Subscription, Task};
use separatron_audio::{Player, PlayerState, TrackSource};
use separatron_core::{
    BeatsFile, CountIn, LoopRegion, MeterChannel, MetronomeSound, MixRules, Peaks, PlaybackSpeed, SeparationState,
    SongFolder, StemKind, TempoRules, TimelineWindow,
};
use separatron_library::{Library, Song, Stem};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// How far the skip keys move.
pub const SKIP_SECONDS: f64 = 5.0;
/// The header of a lane: switch, solo, name, volume, pan. The ruler starts after it, so times line up.
pub const HEADER_WIDTH: f32 = 408.0;
const LABEL_WIDTH: f32 = 136.0;
const LANE_HEIGHT: f32 = 48.0;
/// How far the drum parts' names move in under the Drums group.
const GROUP_INDENT: f32 = 24.0;
/// The speeds of the speed menu.
/// The play button's diameter.
pub const PLAY_SIZE: f32 = 32.0;
pub const TRACK_CONTROLS_WIDTH: f32 = 360.0;
const SPEEDS: [f64; 7] = [0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5];
/// The metronome's lane, lower than a track's.
const BEAT_LANE_HEIGHT: f32 = 32.0;
/// The time ruler: tall enough to grab the loop on it.
const RULER_HEIGHT: f32 = 28.0;
/// The tempo panel's width.
pub const TEMPO_PANEL_WIDTH: f32 = 256.0;
/// The id of the tempo field, focused when the panel opens from the menu.
pub const TEMPO_FIELD: &str = "tempo-field";

/// An icon button in the bar.
const ICON_BUTTON: f32 = icons::SIZE + 14.0;
const SPEED_WIDTH: f32 = 76.0;
/// The tempo in its button: "299.5 BPM" fits.
const TEMPO_LABEL_WIDTH: f32 = 72.0;
const MASTER_SLIDER_WIDTH: f32 = 96.0;
/// The master volume's slider when the bar is short of room, without its percentage.
const SHORT_MASTER_SLIDER_WIDTH: f32 = 48.0;
const MASTER_LABEL_WIDTH: f32 = 44.0;
/// A time: the position, and the song's length.
const TIME_WIDTH: f32 = 48.0;
/// The loop's checkbox with its label (in French, the longest).
const LOOP_WIDTH: f32 = 116.0;
/// The count-in with its label (in French, the longest) or its icon, and its menu's button.
const COUNT_IN_WIDTH: f32 = 112.0;
const COUNT_IN_ICON_WIDTH: f32 = ICON_BUTTON + space::XS + 22.0;
const COUNT_IN_MENU_WIDTH: f32 = 184.0;
/// The circle of the number counted.
const COUNT_NUMBER_SIZE: f32 = 200.0;

/// What the transport bar shows in the room it has. The position slider takes what is left, so the rest gives
/// way in steps: the volume gets short, then the loop is an icon, then the count-in too, then what the Playback and View menus
/// also have (slower, faster, normal speed, zoom) and the song's length go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarForm {
    zoom: bool,
    long_volume: bool,
    loop_label: bool,
    count_label: bool,
    speed_buttons: bool,
    length: bool,
}

impl BarForm {
    /// The form for a page this wide; `zoom` when the page has something to zoom.
    pub fn fit(page_width: f32, zoom: bool) -> Self {
        let full =
            Self { zoom, long_volume: true, loop_label: true, count_label: true, speed_buttons: true, length: true };
        let short_volume = Self { long_volume: false, ..full };
        let loop_icon = Self { loop_label: false, ..short_volume };
        let icon = Self { count_label: false, ..loop_icon };
        let few_buttons = Self { zoom: false, speed_buttons: false, ..icon };
        let least = Self { length: false, ..few_buttons };
        [(full, 120.0), (short_volume, 64.0), (loop_icon, 64.0), (icon, 64.0), (few_buttons, 64.0)]
            .into_iter()
            .find(|(form, slider)| form.slider_width(page_width) >= *slider)
            .map_or(least, |(form, _)| form)
    }

    /// What is left for the position slider.
    fn slider_width(self, page_width: f32) -> f32 {
        let times = if self.length { 2.0 * (TIME_WIDTH + space::SM) } else { TIME_WIDTH + space::SM };
        let looping = if self.loop_label { LOOP_WIDTH } else { ICON_BUTTON };
        let left = ICON_BUTTON + looping + PLAY_SIZE + 3.0 * space::SM + times;
        let count = if self.count_label { COUNT_IN_WIDTH } else { COUNT_IN_ICON_WIDTH };
        page_width - space::LG - left - space::SM - count - self.count_in_right()
    }

    /// From the right edge of the count-in's button to the page's: the volume, the speed, the tempo, the zoom.
    pub fn count_in_right(self) -> f32 {
        let divider = 1.0 + 2.0 * space::SM;
        let volume = 16.0
            + space::SM
            + if self.long_volume {
                MASTER_SLIDER_WIDTH + space::SM + MASTER_LABEL_WIDTH
            } else {
                SHORT_MASTER_SLIDER_WIDTH
            };
        let speed = SPEED_WIDTH + if self.speed_buttons { 3.0 * (ICON_BUTTON + space::SM) } else { 0.0 };
        let tempo = 16.0 + space::XS + TEMPO_LABEL_WIDTH + 2.0 * space::SM;
        divider + volume + divider + speed + divider + tempo + self.tempo_right()
    }

    /// From the right edge of the tempo button to the page's.
    pub fn tempo_right(self) -> f32 {
        space::LG + if self.zoom { 1.0 + 3.0 * space::SM + 2.0 * ICON_BUTTON } else { 0.0 }
    }
}

fn bars_label(bars: usize) -> &'static str {
    if bars == 1 { t("1 Bar") } else { t("2 Bars") }
}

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
    /// A group's switch, and its chevron.
    GroupOn(TrackGroup, bool),
    ToggleGroup(TrackGroup),
    /// Splits the guitar track into acoustic and electric, or joins them again.
    SplitGuitars,
    CancelGuitars,
    JoinGuitars,
    /// Names this track.
    Rename(StemKind),
    /// Puts these tracks back in their group (true), or takes them out.
    SetGrouped(Vec<StemKind>, bool),
    SelectStem(StemKind),
    PeaksLoaded(Uuid, StemKind, Option<Arc<Peaks>>),
    /// Move the playhead to a time (a chord, a line of the lyrics).
    SeekTo(f64),
    Tick,
    /// A click on the meter's red light: off.
    ClearOver,
    MetronomeOn(bool),
    ToggleMetronome,
    MetronomeVolume(f64),
    MetronomeSound(SoundChoice),
    /// The tempo panel opens or closes.
    ToggleTempo,
    CloseTempo,
    TempoTyped(String),
    TempoSubmitted,
    /// A tempo to set (clamped), or `None`: back to the one found.
    SetTempo(Option<f64>),
    /// The tempo set one BPM up or down.
    StepTempo(f64),
    HalfTempo,
    DoubleTempo,
    Tap,
    FindTempo,
    /// I and O: the loop starts (true) or ends here.
    LoopEdge(bool),
    ClearLoop,
    /// The count before the song: its switch, one bar or two, its volume, and the menu beside its checkbox.
    CountInOn(bool),
    ToggleCountIn,
    CountInBars(usize),
    CountInVolume(f64),
    CountInMenu(bool),
    /// Something chosen in that menu: it closes.
    CountInChoose(Box<MixerMessage>),
    /// A loop chosen elsewhere (dragged over the chord grid): it plays.
    SetLoop(f64, f64),
}

/// What the app does for the mixer: the song's tempo is kept in the library, and found by the queue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MixerRequest {
    None,
    SetTempo(Uuid, Option<f64>),
    FindTempo(Uuid),
    SplitGuitars(Uuid),
    CancelGuitars(Uuid),
    JoinGuitars(Uuid),
    Rename(Uuid, StemKind),
}

/// Tracks shown under one row that folds: the parts of the drum kit, or of a split guitar track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackGroup {
    Drums,
    Guitars,
}

/// A line of the mixer, in the order it shows them.
enum MixerRow<'a> {
    Group(TrackGroup),
    /// A track, and the group it is under.
    Track(&'a Stem, StemKind, Option<TrackGroup>),
}

impl TrackGroup {
    /// The kind whose name is the group's: the track these come from.
    fn whole(self) -> StemKind {
        match self {
            TrackGroup::Drums => StemKind::Drums,
            TrackGroup::Guitars => StemKind::Guitar,
        }
    }

    /// The group this track is under now: none once the person took it out.
    fn holding(stem: &Stem) -> Option<TrackGroup> {
        stem.kind().filter(|_| !stem.is_ungrouped).and_then(TrackGroup::of)
    }

    /// The group this kind of track belongs to, whether it is out of it or not.
    fn of(kind: StemKind) -> Option<TrackGroup> {
        if kind.is_drum_part() {
            Some(TrackGroup::Drums)
        } else if kind.is_guitar_part() {
            Some(TrackGroup::Guitars)
        } else {
            None
        }
    }
}

/// What the queue does about the song's guitar track, for its row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GuitarStatus {
    /// The split waits or runs.
    pub splitting: bool,
    pub running: bool,
    pub progress: Option<f64>,
    /// What it does before the model runs ("Downloading the model…").
    pub stage: String,
    /// The guitars can be split or joined now.
    pub can_change: bool,
}

/// The name shown for a track: the person's, else its own in the app's language.
pub fn track_name(stem: &Stem) -> String {
    match (&stem.name, stem.kind()) {
        (Some(name), _) => name.clone(),
        (None, Some(kind)) => crate::i18n::t_str(kind.display_name()),
        (None, None) => stem.title().to_owned(),
    }
}

/// The same in the mixer, where the group's row says the rest: "Acoustic" under Guitars.
fn mixer_name(stem: &Stem) -> String {
    match (&stem.name, stem.kind()) {
        // Out of its group, its whole name: "Acoustic Guitar".
        (None, Some(kind)) if !stem.is_ungrouped => crate::i18n::t_str(kind.mixer_name()),
        _ => track_name(stem),
    }
}

/// A sound in the metronome's sound menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundChoice(pub MetronomeSound);

impl std::fmt::Display for SoundChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::i18n::t_str(self.0.display_name()))
    }
}

/// What the queue does about the song's tempo, for the panel and the metronome's lane.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TempoStatus {
    /// Waiting or running.
    pub finding: bool,
    pub running: bool,
    pub progress: Option<f64>,
    pub error: Option<String>,
    /// Find Tempo can be asked (a separated song not already busy).
    pub can_find: bool,
}

/// The tempo of the song loaded: the beats found, the tempo set, and what they were read for.
#[derive(Default)]
struct Tempo {
    song: Option<Uuid>,
    /// Song, tempo set, beats version, length: the beats are read again and the grid made again when it changes.
    key: Option<(Uuid, Option<u64>, u64, u64)>,
    found: Option<BeatsFile>,
    found_tempo: Option<f64>,
    /// The tempo the person set, `None` to follow the one found.
    set: Option<f64>,
    status: TempoStatus,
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

/// What a drag of the playhead goes back to when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resume {
    Paused,
    Playing,
    /// The count was running: it starts again from the new place.
    Counting,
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
    pub guitars_expanded: bool,
    /// The name given to the guitar track, for the group once it is split.
    guitar_name: Option<String>,
    /// The name given to the drums, for the group of their parts.
    drums_name: Option<String>,
    pub guitars: GuitarStatus,
    /// The track the M and S keys act on.
    pub selected_stem: Option<StemKind>,
    /// While a lane is dragged: whether to play again after.
    resume_after_scrub: Option<Resume>,
    /// The position slider while it is dragged.
    scrub: Option<f64>,
    /// The song's length from the library, until the player knows it.
    fallback_duration: f64,
    tempo: Tempo,
    pub tempo_open: bool,
    pub count_in_open: bool,
    tempo_text: String,
    /// When Tap was clicked, in seconds since `epoch`.
    taps: Vec<f64>,
    epoch: Instant,
    /// The Loop button's tip, which names the part looped.
    loop_tip: String,
    /// The level meter's two channels, and when they were last updated, in seconds since `epoch`.
    meter: [MeterChannel; 2],
    meter_time: f64,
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
            guitars_expanded: true,
            guitar_name: None,
            drums_name: None,
            guitars: GuitarStatus::default(),
            selected_stem: None,
            resume_after_scrub: None,
            scrub: None,
            fallback_duration: 0.0,
            tempo: Tempo::default(),
            tempo_open: false,
            count_in_open: false,
            tempo_text: String::new(),
            taps: Vec::new(),
            epoch: Instant::now(),
            loop_tip: String::new(),
            meter: [MeterChannel::default(); 2],
            meter_time: 0.0,
        }
    }

    pub fn subscription(&self) -> Subscription<MixerMessage> {
        // After a pause, the meter keeps falling to silence.
        let meter_moving = self.meter.iter().any(|channel| !channel.is_quiet(self.meter_time));
        if self.state.is_playing || meter_moving {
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
        // Before the tracks are loaded, which starts them in this key.
        self.player.set_key(song.key_shift);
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
        // The same song with other tracks (its guitars split or joined): it plays on from where it is.
        let playing_on =
            self.loaded.as_ref().is_some_and(|old| !new_song && old.state == key.state && !old.stems.is_empty()).then(
                || {
                    let state = self.player.state();
                    (state.position, state.is_playing, self.player.loop_region(), self.player.is_looping())
                },
            );
        if self.selected_stem.is_some_and(|kind| !key.stems.iter().any(|raw| raw == kind.raw_value())) {
            self.selected_stem = None;
        }
        self.read_group_names(song.id, library);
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
                keeps_pitch: kind.keeps_pitch(),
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
            sources.push(TrackSource {
                name,
                path: folder.original(&song.source_extension),
                gain: 1.0,
                pan: 0.0,
                keeps_pitch: false,
            });
        }
        self.missing = self.player.load(&sources);
        if let Some((position, was_playing, region, looping)) = playing_on {
            self.player.set_loop_region(region);
            self.player.set_looping(looping);
            self.player.seek(position);
            if was_playing {
                self.player.play();
            }
        }
        self.state = self.player.state();
        // The player forgot the beats: they are given again.
        self.tempo.key = None;
        if new_song {
            self.tempo_open = false;
            self.taps.clear();
        }
        Task::batch(reads)
    }

    /// Moves the song loaded to another key, while it plays too.
    pub fn set_key(&mut self, semitones: i32) {
        self.player.set_key(semitones);
    }

    /// Lets go of the song's files (before it is deleted or separated again).
    /// Plays through this output, or the system's default.
    pub fn set_output_device(&mut self, name: Option<String>) {
        self.player.set_output_device(name);
    }

    pub fn unload(&mut self) {
        self.loaded = None;
        self.tempo.key = None;
        self.stems.clear();
        self.peaks.clear();
        self.player.load(&[]);
        self.state = self.player.state();
    }

    pub fn position(&self) -> f64 {
        self.state.position
    }

    /// Pauses the song (the tuner opens).
    pub fn pause(&mut self) {
        self.player.pause();
        self.state = self.player.state();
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

    pub fn update(&mut self, message: MixerMessage, library: &Library) -> MixerRequest {
        let duration = self.duration();
        let mut request = MixerRequest::None;
        match message {
            MixerMessage::TogglePlayback => self.player.toggle_playback(),
            MixerMessage::ReturnToStart => self.player.return_to_start(),
            MixerMessage::Skip(seconds) => self.player.skip(seconds),
            MixerMessage::ToggleLoop => {
                let looping = !self.player.is_looping();
                self.player.set_looping(looping);
            }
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
            MixerMessage::GroupOn(group, on) => self.set_all(Some(group), on, library),
            MixerMessage::ToggleGroup(group) => {
                match group {
                    TrackGroup::Drums => self.drums_expanded = !self.drums_expanded,
                    TrackGroup::Guitars => self.guitars_expanded = !self.guitars_expanded,
                }
                self.unselect_hidden();
            }
            MixerMessage::SplitGuitars => {
                if let Some(id) = self.song().filter(|_| self.can_split_guitars()) {
                    request = MixerRequest::SplitGuitars(id);
                }
            }
            MixerMessage::CancelGuitars => {
                if let Some(id) = self.song() {
                    request = MixerRequest::CancelGuitars(id);
                }
            }
            MixerMessage::JoinGuitars => {
                if let Some(id) = self.song().filter(|_| self.can_join_guitars()) {
                    request = MixerRequest::JoinGuitars(id);
                }
            }
            MixerMessage::Rename(kind) => {
                if let Some(id) = self.song() {
                    request = MixerRequest::Rename(id, kind);
                }
            }
            MixerMessage::SetGrouped(kinds, grouped) => {
                if let Some(id) = self.song()
                    && library.set_ungrouped(id, &kinds, !grouped).is_ok()
                {
                    for stem in
                        self.stems.iter_mut().filter(|stem| stem.kind().is_some_and(|kind| kinds.contains(&kind)))
                    {
                        stem.is_ungrouped = !grouped;
                    }
                    self.unselect_hidden();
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
            MixerMessage::Tick => {
                let now = self.epoch.elapsed().as_secs_f64();
                let (left, right) = self.player.take_levels();
                self.meter[0].update(f64::from(left), now);
                self.meter[1].update(f64::from(right), now);
                self.meter_time = now;
            }
            MixerMessage::ClearOver => self.meter.iter_mut().for_each(MeterChannel::clear_over),
            MixerMessage::MetronomeOn(on) => self.player.set_metronome_on(on),
            MixerMessage::ToggleMetronome => self.player.set_metronome_on(!self.player.metronome_on()),
            MixerMessage::MetronomeVolume(volume) => self.player.set_metronome_volume(volume),
            MixerMessage::MetronomeSound(SoundChoice(sound)) => self.player.set_metronome_sound(sound),
            MixerMessage::ToggleTempo => {
                self.tempo_open = !self.tempo_open && self.loaded.is_some();
                self.count_in_open = false;
                self.tempo_text = self.tempo().map(TempoRules::label).unwrap_or_default();
            }
            MixerMessage::CloseTempo => self.tempo_open = false,
            MixerMessage::TempoTyped(text) => self.tempo_text = text,
            MixerMessage::TempoSubmitted => match TempoRules::parse(&self.tempo_text) {
                Some(bpm) => request = self.set_tempo(Some(bpm)),
                None => self.tempo_text = self.tempo().map(TempoRules::label).unwrap_or_default(),
            },
            MixerMessage::SetTempo(bpm) => request = self.set_tempo(bpm),
            MixerMessage::StepTempo(step) => {
                let bpm = self.tempo().map_or(120.0, |tempo| (tempo + step).round());
                request = self.set_tempo(Some(bpm));
            }
            MixerMessage::HalfTempo => {
                if let Some(tempo) = self.tempo().filter(|tempo| tempo / 2.0 >= TempoRules::MIN) {
                    request = self.set_tempo(Some(tempo / 2.0));
                }
            }
            MixerMessage::DoubleTempo => {
                if let Some(tempo) = self.tempo().filter(|tempo| tempo * 2.0 <= TempoRules::MAX) {
                    request = self.set_tempo(Some(tempo * 2.0));
                }
            }
            MixerMessage::Tap => {
                self.taps.push(self.epoch.elapsed().as_secs_f64());
                let excess = self.taps.len().saturating_sub(8);
                self.taps.drain(..excess);
                if let Some(bpm) = TempoRules::tapped(&self.taps) {
                    request = self.set_tempo(Some(bpm));
                }
            }
            MixerMessage::FindTempo => {
                if let Some(id) = self.song()
                    && self.tempo.status.can_find
                    && !self.tempo.status.finding
                {
                    request = MixerRequest::FindTempo(id);
                }
            }
            MixerMessage::LoopEdge(start) => self.set_loop_edge(start),
            MixerMessage::ClearLoop => self.player.set_loop_region(None),
            MixerMessage::CountInOn(on) => self.player.set_count_in_on(on),
            MixerMessage::ToggleCountIn => self.player.set_count_in_on(!self.player.count_in_on()),
            MixerMessage::CountInBars(bars) => self.player.set_count_in_bars(bars),
            MixerMessage::CountInVolume(volume) => self.player.set_count_in_volume(volume),
            MixerMessage::CountInMenu(open) => {
                self.count_in_open = open && self.player.has_tracks();
                self.tempo_open = false;
            }
            MixerMessage::CountInChoose(message) => {
                self.count_in_open = false;
                return self.update(*message, library);
            }
            MixerMessage::SetLoop(start, end) => {
                if let Some(region) = LoopRegion::new(start, end, self.duration()) {
                    self.player.set_loop_region(Some(region));
                    self.player.set_looping(true);
                }
            }
        }
        self.state = self.player.state();
        if self.state.is_playing && self.resume_after_scrub.is_none() {
            self.timeline.follow(self.state.position, self.duration());
        }
        self.loop_tip = match self.player.loop_region() {
            Some(region) => crate::tr!("Loop {part} (Ctrl/⌘ L)", part = region.label()),
            None => t("Loop the song (Ctrl/⌘ L). Drag on the time ruler to loop a part.").to_owned(),
        };
        request
    }

    /// The song's tempo: the one set, else the one found.
    pub fn tempo(&self) -> Option<f64> {
        self.tempo.set.or(self.tempo.found_tempo)
    }

    /// True when the person set the tempo (not the one found).
    pub fn tempo_is_set(&self) -> bool {
        self.tempo.set.is_some()
    }

    /// Asks the app to keep a tempo; the one found, set again, is not a change: the clicks keep following the band.
    fn set_tempo(&mut self, bpm: Option<f64>) -> MixerRequest {
        let Some(id) = self.song() else { return MixerRequest::None };
        let value = bpm.map(|bpm| TempoRules::clamp(bpm.clamp(TempoRules::MIN, TempoRules::MAX)));
        let value = if value.is_some() && value == self.tempo.found_tempo { None } else { value };
        if let Some(value) = value.or(self.tempo.found_tempo) {
            self.tempo_text = TempoRules::label(value);
        }
        MixerRequest::SetTempo(id, value)
    }

    /// Reads the song's beats and gives the metronome its beats, when the song, its tempo, or its beats changed.
    /// Called after every update with what the queue does about it.
    pub fn refresh_tempo(
        &mut self,
        song: Option<&Song>,
        folder: Option<&SongFolder>,
        version: u64,
        status: TempoStatus,
    ) {
        self.tempo.status = status;
        let Some(song) = song.filter(|song| self.song() == Some(song.id)) else {
            self.tempo = Tempo { status: std::mem::take(&mut self.tempo.status), ..Tempo::default() };
            self.tempo_open = false;
            self.count_in_open = false;
            return;
        };
        let duration = self.duration().max(song.duration);
        let key = (song.id, song.bpm.map(f64::to_bits), version, duration.to_bits());
        if self.tempo.key == Some(key) {
            return;
        }
        let read_again =
            self.tempo.key.is_none_or(|old| old.0 != key.0 || old.2 != key.2) || self.tempo.song != Some(song.id);
        self.tempo.key = Some(key);
        self.tempo.song = Some(song.id);
        if read_again {
            self.tempo.found = folder.and_then(|folder| TempoRules::load(&folder.beats()));
            self.tempo.found_tempo = self.tempo.found.as_ref().and_then(TempoRules::found_bpm);
        }
        self.tempo.set = song.bpm;
        let grid = TempoRules::grid(self.tempo.found.as_ref(), song.bpm, duration);
        self.player.set_metronome_beats(grid);
        self.tempo_text = self.tempo().map(TempoRules::label).unwrap_or_default();
    }

    /// I and O: the loop starts or ends at the playhead, and Loop turns on.
    fn set_loop_edge(&mut self, start: bool) {
        let duration = self.duration();
        if !self.player.has_tracks() || duration <= 0.0 {
            return;
        }
        let here = self.player.position();
        let current = self.player.loop_region().or_else(|| LoopRegion::new(0.0, duration, duration));
        let other = if start {
            current.map_or(duration, |loop_| loop_.end())
        } else {
            current.map_or(0.0, |loop_| loop_.start())
        };
        // An edge past the other one: the loop starts or ends here, to the end or from the start.
        let region = if start {
            LoopRegion::new(here, if here < other { other } else { duration }, duration)
        } else {
            LoopRegion::new(if here > other { other } else { 0.0 }, here, duration)
        };
        if let Some(region) = region {
            self.player.set_loop_region(Some(region));
            self.player.set_looping(true);
        }
    }

    /// The metronome's beats, which the chord grid shows too.
    pub fn beats(&self) -> &[separatron_core::Beat] {
        self.player.metronome_beats()
    }

    pub fn loop_region(&self) -> Option<LoopRegion> {
        self.player.loop_region()
    }

    pub fn metronome_on(&self) -> bool {
        self.player.metronome_on()
    }

    pub fn metronome_volume(&self) -> f64 {
        self.player.metronome_volume()
    }

    pub fn metronome_sound(&self) -> MetronomeSound {
        self.player.metronome_sound()
    }

    /// The metronome as the settings keep it, at launch.
    pub fn set_metronome(&mut self, on: bool, volume: f64, sound: MetronomeSound) {
        self.player.set_metronome_on(on);
        self.player.set_metronome_volume(volume);
        self.player.set_metronome_sound(sound);
    }

    pub fn count_in_on(&self) -> bool {
        self.player.count_in_on()
    }

    pub fn count_in_bars(&self) -> usize {
        self.player.count_in_bars()
    }

    pub fn count_in_volume(&self) -> f64 {
        self.player.count_in_volume()
    }

    /// The count before the song as the settings keep it, at launch.
    pub fn set_count_in(&mut self, on: bool, bars: usize, volume: f64) {
        self.player.set_count_in_on(on);
        self.player.set_count_in_bars(bars);
        self.player.set_count_in_volume(volume);
    }

    /// Song > Find Tempo can be asked.
    pub fn can_find_tempo(&self) -> bool {
        self.tempo.status.can_find && !self.tempo.status.finding
    }

    fn lane(&mut self, event: LaneEvent, duration: f64) {
        match event {
            LaneEvent::ScrubStarted(fraction) => {
                let state = self.player.state();
                self.resume_after_scrub = Some(match (state.is_playing, state.is_counting) {
                    (false, _) => Resume::Paused,
                    (true, false) => Resume::Playing,
                    (true, true) => Resume::Counting,
                });
                self.player.pause();
                self.player.seek(self.timeline.time_at_fraction(fraction, duration));
            }
            LaneEvent::Scrubbed(fraction) => self.player.seek(self.timeline.time_at_fraction(fraction, duration)),
            LaneEvent::ScrubEnded => {
                if let Some(resume) = self.resume_after_scrub.take().filter(|resume| *resume != Resume::Paused) {
                    self.player.resume(resume == Resume::Counting);
                }
            }
            LaneEvent::Pan(fraction) => self.timeline.pan(fraction * self.timeline.length(duration), duration),
            LaneEvent::Zoom(factor, fraction) => {
                let anchor = self.timeline.time_at_fraction(fraction, duration);
                self.zoom(factor, Some(anchor));
            }
            LaneEvent::Clicked(fraction) => {
                if self.player.has_tracks() {
                    self.player.seek(self.timeline.time_at_fraction(fraction, duration));
                }
            }
            LaneEvent::LoopDragged { anchor, edge, here, free } => {
                if !self.player.has_tracks() || duration <= 0.0 {
                    return;
                }
                let beats = self.player.metronome_beats();
                // On the nearest beat unless Alt is held; an edge of the loop stays where it is.
                let time = |fraction: f64, snaps: bool| {
                    let time = self.timeline.time_at_fraction(fraction, duration);
                    if snaps { TempoRules::snap(time, beats) } else { time }
                };
                let from = time(anchor, !edge && !free);
                let to = time(here, !free);
                // The edge held: its exact time, not a fraction that rounding moves.
                let from = match (edge, self.player.loop_region()) {
                    (true, Some(region)) => {
                        if (region.start() - from).abs() <= (region.end() - from).abs() {
                            region.start()
                        } else {
                            region.end()
                        }
                    }
                    _ => from,
                };
                if let Some(region) = LoopRegion::new(from, to, duration) {
                    self.player.set_loop_region(Some(region));
                }
            }
            LaneEvent::LoopMoved { start, free } => {
                let Some(region) = self.player.loop_region() else { return };
                if !self.player.has_tracks() || duration <= 0.0 {
                    return;
                }
                let length = region.length();
                let wanted = self.timeline.time_at_fraction(start, duration);
                let snapped = if free { wanted } else { TempoRules::snap(wanted, self.player.metronome_beats()) };
                let from = snapped.clamp(0.0, (duration - length).max(0.0));
                if let Some(moved) = LoopRegion::new(from, from + length, duration) {
                    self.player.set_loop_region(Some(moved));
                }
            }
            LaneEvent::LoopEnded => {
                if self.player.loop_region().is_some() {
                    self.player.set_looping(true);
                }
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

    /// The song's tracks under this group's row.
    fn parts(&self, group: TrackGroup) -> Vec<StemKind> {
        self.stems.iter().filter(|stem| TrackGroup::holding(stem) == Some(group)).filter_map(Stem::kind).collect()
    }

    /// The tracks taken out of this group.
    fn parts_out(&self, group: TrackGroup) -> Vec<StemKind> {
        let out = self.stems.iter().filter(|stem| stem.is_ungrouped).filter_map(Stem::kind);
        out.filter(|kind| TrackGroup::of(*kind) == Some(group)).collect()
    }

    pub fn has_group(&self, group: TrackGroup) -> bool {
        !self.parts(group).is_empty()
    }

    /// The lines of the mixer: a group's row, its tracks unless it is folded, then those taken out of it.
    fn rows(&self) -> Vec<MixerRow<'_>> {
        let mut rows = Vec::new();
        let mut done = Vec::new();
        for stem in &self.stems {
            let Some(kind) = stem.kind() else { continue };
            let Some(group) = TrackGroup::of(kind) else {
                rows.push(MixerRow::Track(stem, kind, None));
                continue;
            };
            if done.contains(&group) {
                continue;
            }
            done.push(group);
            let family = || self.stems.iter().filter_map(|stem| stem.kind().map(|kind| (stem, kind)));
            if self.has_group(group) {
                rows.push(MixerRow::Group(group));
                if self.is_expanded(group) {
                    let inside = family().filter(|(stem, _)| TrackGroup::holding(stem) == Some(group));
                    rows.extend(inside.map(|(stem, kind)| MixerRow::Track(stem, kind, Some(group))));
                }
            }
            let outside = family().filter(|(stem, kind)| stem.is_ungrouped && TrackGroup::of(*kind) == Some(group));
            rows.extend(outside.map(|(stem, kind)| MixerRow::Track(stem, kind, None)));
        }
        rows
    }

    /// The tracks on screen, in order.
    fn shown_kinds(&self) -> Vec<StemKind> {
        let track = |row| if let MixerRow::Track(_, kind, _) = row { Some(kind) } else { None };
        self.rows().into_iter().filter_map(track).collect()
    }

    /// A hidden track can't stay chosen.
    fn unselect_hidden(&mut self) {
        if self.selected_stem.is_some_and(|kind| !self.shown_kinds().contains(&kind)) {
            self.selected_stem = None;
        }
    }

    /// Whether the chosen track can go out of its group (true) or back in it (false).
    pub fn selected_grouping(&self) -> Option<bool> {
        let kind = self.selected_stem.filter(|kind| TrackGroup::of(*kind).is_some())?;
        self.stems.iter().find(|stem| stem.kind() == Some(kind)).map(|stem| !stem.is_ungrouped)
    }

    /// Track > Take Track Out of Group, or Put Track Back in Group.
    pub fn grouping_action(&self) -> Option<MixerMessage> {
        let grouped = self.selected_grouping()?;
        Some(MixerMessage::SetGrouped(vec![self.selected_stem?], !grouped))
    }

    /// The menu of a right click on a track.
    fn track_menu(&self, stem: &Stem, kind: StemKind) -> Vec<Item<MixerMessage>> {
        let mut items = vec![Item::new(t("Rename Track…"), MixerMessage::Rename(kind))];
        if let Some(group) = TrackGroup::of(kind) {
            let name = self.group_name(group);
            let label = if stem.is_ungrouped {
                crate::tr!("Put Back in “{group}”", group = name)
            } else {
                crate::tr!("Take Out of “{group}”", group = name)
            };
            items.push(Item::new(label, MixerMessage::SetGrouped(vec![kind], stem.is_ungrouped)));
        }
        if kind == StemKind::Guitar && self.can_split_guitars() {
            items.push(Item::new(t("Split the Guitars…"), MixerMessage::SplitGuitars));
        }
        if kind.is_guitar_part() && self.can_join_guitars() {
            items.push(Item::new(t("Join the Guitars"), MixerMessage::JoinGuitars));
        }
        items
    }

    /// The menu of a right click on a group's row.
    fn group_menu(&self, group: TrackGroup) -> Vec<Item<MixerMessage>> {
        let mut items = vec![Item::new(t("Rename Group…"), MixerMessage::Rename(group.whole()))];
        let out = self.parts_out(group);
        if !out.is_empty() {
            items.push(Item::new(t("Put All Tracks Back"), MixerMessage::SetGrouped(out, true)));
        }
        if group == TrackGroup::Guitars && self.can_join_guitars() {
            items.push(Item::new(t("Join the Guitars"), MixerMessage::JoinGuitars));
        }
        items
    }

    fn is_expanded(&self, group: TrackGroup) -> bool {
        match group {
            TrackGroup::Drums => self.drums_expanded,
            TrackGroup::Guitars => self.guitars_expanded,
        }
    }

    fn group_name(&self, group: TrackGroup) -> String {
        let (given, own) = self.group_names(group);
        given.clone().unwrap_or_else(|| own.to_owned())
    }

    /// The name the person gave the group, and its own.
    fn group_names(&self, group: TrackGroup) -> (&Option<String>, &'static str) {
        match group {
            TrackGroup::Drums => (&self.drums_name, t("Drums")),
            TrackGroup::Guitars => (&self.guitar_name, t("Guitars")),
        }
    }

    /// The group this kind names, when the song has the group's parts in place of that track.
    fn group_named(&self, kind: StemKind) -> Option<TrackGroup> {
        let group = [TrackGroup::Drums, TrackGroup::Guitars].into_iter().find(|group| group.whole() == kind)?;
        self.all_kinds().into_iter().any(|kind| TrackGroup::of(kind) == Some(group)).then_some(group)
    }

    pub fn names_group(&self, kind: StemKind) -> bool {
        self.group_named(kind).is_some()
    }

    pub fn has_split_guitars(&self) -> bool {
        self.all_kinds().into_iter().any(StemKind::is_guitar_part)
    }

    pub fn can_split_guitars(&self) -> bool {
        self.guitars.can_change && !self.guitars.splitting && self.all_kinds().contains(&StemKind::Guitar)
    }

    pub fn can_join_guitars(&self) -> bool {
        self.guitars.can_change && self.has_split_guitars()
    }

    /// What Track > Split the Guitars does now: split, or join again.
    pub fn guitar_action(&self) -> Option<MixerMessage> {
        if self.can_join_guitars() {
            Some(MixerMessage::JoinGuitars)
        } else {
            self.can_split_guitars().then_some(MixerMessage::SplitGuitars)
        }
    }

    /// The name a track shows, and the name it has when the person gives it none.
    pub fn names_of(&self, kind: StemKind) -> Option<(String, String)> {
        let own = crate::i18n::t_str(kind.display_name());
        if let Some(group) = self.group_named(kind) {
            let (given, own) = self.group_names(group);
            return Some((given.clone().unwrap_or_default(), own.to_owned()));
        }
        let stem = self.stems.iter().find(|stem| stem.kind() == Some(kind))?;
        Some((stem.name.clone().unwrap_or_default(), own))
    }

    /// The track's new name, read from the library: the audio isn't loaded again for it.
    pub fn read_names(&mut self, library: &Library) {
        let Some(id) = self.song() else { return };
        for stem in library.stems(id).unwrap_or_default() {
            if let Some(shown) = self.stems.iter_mut().find(|shown| shown.kind_raw == stem.kind_raw) {
                shown.name = stem.name;
            }
        }
        self.read_group_names(id, library);
    }

    fn read_group_names(&mut self, id: Uuid, library: &Library) {
        self.guitar_name = library.track_name(id, StemKind::Guitar).unwrap_or_default();
        self.drums_name = library.track_name(id, StemKind::Drums).unwrap_or_default();
    }

    /// Turns every track (or every track of a group) on or off.
    fn set_all(&mut self, group: Option<TrackGroup>, on: bool, library: &Library) {
        let kinds = group.map_or_else(|| self.all_kinds(), |group| self.parts(group));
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
        let kinds = self.shown_kinds();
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

    /// Master volume up or down by a tenth, up to 200 %.
    pub fn nudge_volume(&mut self, delta: f64) {
        let volume = ((self.player.master_volume() + delta) * 10.0).round() / 10.0;
        self.player.set_master_volume(volume.clamp(0.0, MixRules::MAX_MASTER_VOLUME));
    }

    /// The master volume, 0...2.
    pub fn master_volume(&self) -> f64 {
        self.player.master_volume()
    }

    fn view_window(&self) -> View {
        let duration = self.duration();
        let start = self.timeline.start();
        let end = start + self.timeline.length(duration);
        let fraction = self.timeline.fraction_of(self.state.position, duration);
        let playhead = (self.player.has_tracks() && (0.0..=1.0).contains(&fraction)).then_some(fraction);
        let loop_span = self.player.loop_region().filter(|_| duration > 0.0).map(|region| LoopSpan {
            start: self.timeline.fraction_of(region.start(), duration),
            end: self.timeline.fraction_of(region.end(), duration),
            active: self.player.is_looping(),
        });
        View { start, end, playhead, loop_span }
    }

    // MARK: Views

    /// The bar above the tracks.
    pub fn transport(&self) -> Element<'_, MixerMessage> {
        self.transport_bar(true)
    }

    /// The bar over the tracks or the lyrics: the lyrics have no zoom.
    pub fn transport_bar(&self, zoom: bool) -> Element<'_, MixerMessage> {
        let bar =
            responsive(move |available| self.transport_controls(BarForm::fit(available.width + 2.0 * space::LG, zoom)));
        let mut content = column![container(bar).height(PLAY_SIZE + space::XS)].spacing(space::XS);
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

    fn transport_controls(&self, form: BarForm) -> Element<'_, MixerMessage> {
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
        let mut bar = row![
            icons::button(icons::SKIP_BACK, t("Go to start (Ctrl/⌘ ←)"), on(MixerMessage::ReturnToStart)),
            icons::play(
                self.state.is_playing,
                PLAY_SIZE,
                if self.state.is_playing { t("Pause (Space)") } else { t("Play (Space)") },
                icons::TipPosition::Bottom,
                on(MixerMessage::TogglePlayback)
            ),
            self.loop_control(form.loop_label),
            text(MixRules::timecode(shown)).width(TIME_WIDTH).align_x(Alignment::End),
            position,
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center)
        .height(PLAY_SIZE + space::XS);
        if form.length {
            bar = bar.push(text(MixRules::timecode(duration)).width(TIME_WIDTH).style(style::secondary_text));
        }
        bar = bar
            .push(self.count_in(form.count_label))
            .push(divider())
            .push(self.volume_control(form.long_volume))
            .push(divider());
        let speed = pick_list(speeds, Some(SpeedChoice(rate)), MixerMessage::Speed)
            .text_size(size::CALLOUT)
            .width(SPEED_WIDTH)
            .style(style::menu);
        bar = if form.speed_buttons {
            bar.push(icons::button(
                icons::TURTLE,
                t("Slower (Ctrl/⌘ [)"),
                (enabled && rate > PlaybackSpeed::MIN).then_some(MixerMessage::Slower),
            ))
            .push(speed)
            .push(icons::button(
                icons::RABBIT,
                t("Faster (Ctrl/⌘ ])"),
                (enabled && rate < PlaybackSpeed::MAX).then_some(MixerMessage::Faster),
            ))
            .push(icons::button(
                icons::RESET,
                t("Back to normal speed (Ctrl/⌘ 0)"),
                (enabled && rate != PlaybackSpeed::NORMAL).then_some(MixerMessage::NormalSpeed),
            ))
        } else {
            bar.push(speed)
        };
        bar = bar.push(divider()).push(self.tempo_button());
        if form.zoom {
            bar = bar
                .push(divider())
                .push(icons::button(
                    icons::ZOOM_OUT,
                    t("Zoom out (Ctrl/⌘ −)"),
                    (enabled && self.timeline.zoom() > 1.0).then_some(MixerMessage::ZoomOut),
                ))
                .push(icons::button(
                    icons::ZOOM_IN,
                    t("Zoom in (Ctrl/⌘ +)"),
                    (enabled && self.timeline.zoom() < TimelineWindow::MAX_ZOOM).then_some(MixerMessage::ZoomIn),
                ));
        }
        bar.into()
    }

    /// Loop toggle: a labeled checkbox in normal widths, or a repeat icon when the bar is narrow.
    fn loop_control(&self, label: bool) -> Element<'_, MixerMessage> {
        let enabled = self.player.has_tracks();
        let on = self.player.is_looping();
        let tip = if self.loop_tip.is_empty() { t("Loop (Ctrl/⌘ L)") } else { &self.loop_tip };
        if !label {
            icons::toggle(icons::REPEAT, tip, on, enabled.then_some(MixerMessage::ToggleLoop))
        } else {
            icons::tip_over(
                checkbox(on)
                    .label(t("Loop"))
                    .text_wrapping(text::Wrapping::None)
                    .on_toggle_maybe(enabled.then_some(|_| MixerMessage::ToggleLoop)),
                tip,
                icons::TipPosition::Bottom,
            )
        }
    }

    /// Context menu shown on right-click over the time ruler / loop header.
    fn loop_menu(&self) -> Vec<Item<MixerMessage>> {
        let mut items = vec![Item::new(
            if self.player.is_looping() { t("Turn Loop Off") } else { t("Loop") },
            MixerMessage::ToggleLoop,
        )];
        if self.player.loop_region().is_some() {
            items.push(Item::new(t("Clear Loop"), MixerMessage::ClearLoop));
        }
        items
    }

    /// The count before the song: its checkbox, or an icon like Loop's in a narrow window, then the button of
    /// its menu.
    fn count_in(&self, label: bool) -> Element<'_, MixerMessage> {
        let enabled = self.player.has_tracks();
        let on = self.player.count_in_on();
        let tip = t("Count 4, 3, 2, 1 before the song starts (Ctrl/⌘ Alt Shift B)");
        let switch = if !label {
            icons::toggle(icons::CLOCK, tip, on, enabled.then_some(MixerMessage::ToggleCountIn))
        } else {
            icons::tip_over(
                checkbox(on)
                    .label(t("Count-In"))
                    .text_wrapping(text::Wrapping::None)
                    .on_toggle_maybe(enabled.then_some(MixerMessage::CountInOn)),
                tip,
                icons::TipPosition::Bottom,
            )
        };
        let open = self.count_in_open;
        let menu = button(icons::icon(icons::CHEVRON_DOWN, 14.0))
            .style(move |theme: &iced::Theme, status| {
                let mut style = style::toolbar(theme, status);
                if open {
                    style.background = Some(theme.extended_palette().background.strong.color.scale_alpha(0.6).into());
                }
                style
            })
            .padding([5.0, space::XS])
            .on_press_maybe(enabled.then_some(MixerMessage::CountInMenu(!open)));
        row![switch, icons::tip_over(menu, t("Count-In Options"), icons::TipPosition::Bottom)]
            .spacing(space::XS)
            .align_y(Alignment::Center)
            .into()
    }

    /// The menu beside the checkbox: how many bars are counted, and how loud.
    pub fn count_in_menu(&self) -> Element<'_, MixerMessage> {
        let title = |label: &'static str| {
            container(text(label).size(size::CALLOUT).style(style::secondary_text)).padding([space::XS, space::SM])
        };
        let item = |label: String, chosen: bool, message: MixerMessage| {
            let line = row![
                icons::icon(if chosen { icons::CHECK } else { ' ' }, 14.0),
                text(label).size(size::CALLOUT).wrapping(text::Wrapping::None)
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center);
            button(line)
                .width(Length::Fill)
                .padding([space::XS, space::SM])
                .style(crate::menu::item_style)
                .on_press(MixerMessage::CountInChoose(Box::new(message)))
        };
        let mut list = column![title(t("Count-In Length"))].width(COUNT_IN_MENU_WIDTH).spacing(2);
        for bars in CountIn::BAR_CHOICES {
            let chosen = self.player.count_in_bars() == bars;
            list = list.push(item(bars_label(bars).to_owned(), chosen, MixerMessage::CountInBars(bars)));
        }
        list =
            list.push(container(rule::horizontal(1)).padding([space::XS, space::SM])).push(title(t("Count-In Volume")));
        // The slider under the tempo has the volumes between: the nearest one is checked.
        let volume = self.player.count_in_volume();
        let nearest =
            CountIn::VOLUME_CHOICES.into_iter().min_by(|a, b| (a - volume).abs().total_cmp(&(b - volume).abs()));
        for choice in CountIn::VOLUME_CHOICES {
            let label = crate::tr!("{percent}%", percent = format!("{:.0}", choice * 100.0));
            list = list.push(item(label, nearest == Some(choice), MixerMessage::CountInVolume(choice)));
        }
        container(list).padding(space::XS).style(style::popover).into()
    }

    /// The number counted now, large, to put over the page; `None` when it isn't counting. It takes no click.
    pub fn count_number(&self) -> Option<Element<'_, MixerMessage>> {
        let number = self.state.count?;
        let circle = container(text(number.to_string()).size(136).line_height(1.0).font(style::bold()).style(
            move |theme: &iced::Theme| text::Style {
                color: Some(if number == 1 { style::accent_text(theme) } else { theme.palette().text }),
            },
        ))
        .center(COUNT_NUMBER_SIZE)
        .style(style::count_number);
        Some(container(circle).center(Length::Fill).into())
    }

    /// The song's tempo ("120 BPM"), in the accent color when the person set it: a click opens the tempo panel.
    fn tempo_button(&self) -> Element<'_, MixerMessage> {
        let label: Element<'_, MixerMessage> = match self.tempo() {
            Some(tempo) => text(format!("{} BPM", TempoRules::label(tempo))).wrapping(text::Wrapping::None).into(),
            None if self.tempo.status.finding => text("… BPM").style(style::secondary_text).into(),
            None => text("– BPM").into(),
        };
        let set = self.tempo_is_set();
        // Always as wide, whatever the tempo: the bar doesn't move, and the count-in's menu opens under its button.
        let label = container(label).width(TEMPO_LABEL_WIDTH);
        let content = row![icons::icon(icons::METRONOME, 16.0), label].spacing(space::XS).align_y(Alignment::Center);
        let button = button(content)
            .style(move |theme: &iced::Theme, status| {
                let mut style = style::toolbar(theme, status);
                if set {
                    style.text_color = theme.palette().primary;
                }
                if self.tempo_open {
                    style.background = Some(theme.extended_palette().background.strong.color.scale_alpha(0.6).into());
                }
                style
            })
            .padding([4.0, space::SM])
            .on_press_maybe(self.loaded.is_some().then_some(MixerMessage::ToggleTempo));
        icons::tip_over(
            button,
            t("Tempo in beats per minute: click to set it (Ctrl/⌘ Shift B)"),
            icons::TipPosition::Bottom,
        )
    }

    /// Sets the song's tempo: typed, a BPM up or down, halved or doubled, tapped, or back to the one found.
    pub fn tempo_panel(&self) -> Element<'_, MixerMessage> {
        let tempo = self.tempo();
        let status = &self.tempo.status;
        let small = |label: &'static str, message: Option<MixerMessage>| {
            button(text(label).size(size::CALLOUT))
                .style(button::secondary)
                .padding([2.0, space::SM])
                .on_press_maybe(message)
        };
        let field = row![
            text_input("", &self.tempo_text)
                .id(TEMPO_FIELD)
                .on_input(MixerMessage::TempoTyped)
                .on_submit(MixerMessage::TempoSubmitted)
                .align_x(Alignment::End)
                .size(size::CALLOUT)
                .width(72),
            text("BPM").size(size::CALLOUT).style(style::secondary_text),
            Space::new().width(Length::Fill),
            icons::tip_over(
                small("−", tempo.is_some_and(|tempo| tempo > TempoRules::MIN).then_some(MixerMessage::StepTempo(-1.0))),
                t("One BPM slower"),
                icons::TipPosition::Bottom
            ),
            icons::tip_over(
                small("+", tempo.is_none_or(|tempo| tempo < TempoRules::MAX).then_some(MixerMessage::StepTempo(1.0))),
                t("One BPM faster"),
                icons::TipPosition::Bottom
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let changes = row![
            icons::tip_over(
                small(
                    t("Half"),
                    tempo.is_some_and(|tempo| tempo / 2.0 >= TempoRules::MIN).then_some(MixerMessage::HalfTempo)
                ),
                t("Half the tempo"),
                icons::TipPosition::Bottom
            ),
            icons::tip_over(
                small(
                    t("Double"),
                    tempo.is_some_and(|tempo| tempo * 2.0 <= TempoRules::MAX).then_some(MixerMessage::DoubleTempo)
                ),
                t("Double the tempo"),
                icons::TipPosition::Bottom
            ),
            icons::tip_over(
                small(t("Tap"), Some(MixerMessage::Tap)),
                t("Click on each beat, a few times, to set the tempo"),
                icons::TipPosition::Bottom
            ),
        ]
        .spacing(space::SM);
        let mut panel = column![field, changes].spacing(space::MD);
        let rate = self.player.rate();
        if rate != PlaybackSpeed::NORMAL
            && let Some(tempo) = tempo
        {
            panel = panel.push(
                text(crate::tr!(
                    "At {speed}: {tempo} BPM",
                    speed = PlaybackSpeed::label(rate),
                    tempo = TempoRules::label(tempo * rate)
                ))
                .size(size::CALLOUT)
                .style(style::secondary_text),
            );
        }
        panel = panel.push(rule::horizontal(1));
        let footer: Element<'_, MixerMessage> = if status.finding {
            let label = if status.running { t("Finding the tempo…") } else { t("Waiting to find the tempo…") };
            crate::lyrics_view::analysis_progress(
                label.to_owned(),
                status.progress.filter(|_| status.running),
                Length::Fill,
            )
        } else if let Some(error) = &status.error {
            column![
                text(format!("⚠ {}", crate::i18n::t_str(error))).size(size::CALLOUT).style(style::secondary_text),
                small(t("Try Again"), status.can_find.then_some(MixerMessage::FindTempo)),
            ]
            .spacing(space::SM)
            .into()
        } else if let Some(found) = self.tempo.found_tempo {
            row![
                text(crate::tr!("Found: {tempo} BPM", tempo = TempoRules::label(found)))
                    .size(size::CALLOUT)
                    .style(style::secondary_text)
                    .width(Length::Fill),
                icons::tip_over(
                    small(t("Use"), self.tempo_is_set().then_some(MixerMessage::SetTempo(None))),
                    t("Go back to the tempo found, with the beats as the band plays them"),
                    icons::TipPosition::Bottom
                ),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .into()
        } else {
            icons::tip_over(
                small(t("Find Tempo"), self.can_find_tempo().then_some(MixerMessage::FindTempo)),
                t("Find the tempo and the beats in the song (Ctrl/⌘ Alt B)"),
                icons::TipPosition::Bottom,
            )
        };
        panel = panel.push(footer).push(rule::horizontal(1)).push(self.count_in_panel());
        container(panel.width(TEMPO_PANEL_WIDTH - 2.0 * space::MD)).padding(space::MD).style(style::popover).into()
    }

    /// The count-in in the tempo panel: its checkbox, one bar or two, its volume.
    fn count_in_panel(&self) -> Element<'_, MixerMessage> {
        let on = self.player.count_in_on();
        let mut bars = row![];
        for count in CountIn::BAR_CHOICES {
            let chosen = self.player.count_in_bars() == count;
            bars = bars.push(
                button(text(bars_label(count)).size(size::CALLOUT).width(Length::Fill).align_x(Alignment::Center))
                    .style(style::segment(chosen, count == 1, count == 2))
                    .padding([space::XS, space::SM])
                    .width(Length::Fill)
                    .on_press_maybe(on.then_some(MixerMessage::CountInBars(count))),
            );
        }
        let volume = self.player.count_in_volume();
        let controls = row![
            icons::icon(if volume > 0.0 { icons::VOLUME } else { icons::VOLUME_OFF }, 16.0)
                .style(style::secondary_text),
            icons::tip_over(
                slider(0.0..=1.0, volume, MixerMessage::CountInVolume).style(style::slider).step(0.01),
                t("Count-In Volume"),
                icons::TipPosition::Bottom
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let mut panel =
            column![checkbox(on).label(t("Count-In")).on_toggle(MixerMessage::CountInOn)].spacing(space::MD);
        if on {
            panel = panel.push(bars).push(controls);
        }
        panel.into()
    }

    /// The speaker and the master volume, with its percentage when there is room.
    pub fn volume_control(&self, long: bool) -> Element<'_, MixerMessage> {
        let volume = self.player.master_volume();
        let controls = row![
            icons::icon(if volume > 0.0 { icons::VOLUME } else { icons::VOLUME_OFF }, 16.0)
                .style(style::secondary_text),
            tooltip(
                // A double-click puts it back at 100 %, marked above and below the rail.
                reset_slider(
                    slider(0.0..=MixRules::MAX_MASTER_VOLUME, volume, MixerMessage::MasterVolume)
                        .style(style::slider)
                        .step(0.01)
                        .width(if long { MASTER_SLIDER_WIDTH } else { SHORT_MASTER_SLIDER_WIDTH }),
                    MixerMessage::MasterVolume(1.0),
                )
                .mark((1.0 / MixRules::MAX_MASTER_VOLUME) as f32),
                container(
                    text(t("Master volume, up to 200% (double-click for 100%). Above 100% it amplifies: keep the meter out of the red."))
                        .size(size::CALLOUT)
                )
                .padding(space::SM)
                .max_width(280)
                .style(style::tooltip),
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        if !long {
            return controls.into();
        }
        controls
            .push(
                text(crate::tr!("{percent}%", percent = format!("{:.0}", volume * 100.0)))
                    .size(size::CALLOUT)
                    // Always one line, "200 %" in French included.
                    .wrapping(text::Wrapping::None)
                    .width(MASTER_LABEL_WIDTH)
                    .style(style::secondary_text),
            )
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
        for line in self.rows() {
            let (stem, kind, group) = match line {
                MixerRow::Track(stem, kind, group) => (stem, kind, group),
                MixerRow::Group(group) => {
                    let expanded = self.is_expanded(group);
                    let parts = self.parts(group);
                    let any_on = self.is_group_on(group);
                    let chevron = icons::icon(if expanded { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, 14.0);
                    let line = row![
                        toggler(any_on)
                            .style(style::switch)
                            .on_toggle(move |on| MixerMessage::GroupOn(group, on))
                            .size(16),
                        solo_button(self.is_solo(&parts), parts),
                        button(
                            row![text(self.group_name(group)), chevron].spacing(space::SM).align_y(Alignment::Center)
                        )
                        .style(style::toolbar)
                        .padding(0)
                        .on_press(MixerMessage::ToggleGroup(group)),
                        Space::new().width(Length::Fill),
                    ]
                    .spacing(space::MD)
                    .align_y(Alignment::Center);
                    list = list.push(context_menu(line, self.group_menu(group)));
                    continue;
                }
            };
            let audible = !stem.is_muted;
            let indent = if group.is_some() { GROUP_INDENT } else { 0.0 };
            let line = row![
                toggler(audible).style(style::switch).on_toggle(move |on| MixerMessage::TrackOn(kind, on)).size(16),
                solo_button(self.is_solo(&[kind]), vec![kind]),
                container(text(mixer_name(stem)).wrapping(text::Wrapping::None).style(move |theme: &iced::Theme| {
                    let color = theme.palette().text;
                    text::Style { color: Some(if audible { color } else { color.scale_alpha(0.45) }) }
                }))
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
            .align_y(Alignment::Center);
            list = list.push(context_menu(line, self.track_menu(stem, kind)));
        }
        list.into()
    }

    /// The lanes under a time ruler.
    /// The ruler and the tracks' lanes, scrolling. The level meter goes at their right, and the chord
    /// diagrams under them (`detail.rs`).
    pub fn lane_list(&self) -> Element<'_, MixerMessage> {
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
            context_menu(
                canvas(Ruler { view: window, on_event: MixerMessage::Lane }).width(Length::Fill).height(RULER_HEIGHT),
                self.loop_menu(),
            ),
        ]
        .spacing(space::MD)
        .align_y(Alignment::End);
        let mut list = column![container(header).padding([0.0, space::XS])].spacing(space::XS);
        for line in self.rows() {
            list = list.push(match line {
                MixerRow::Group(group) => context_menu(self.group_row(group, window), self.group_menu(group)),
                MixerRow::Track(stem, kind, _) => {
                    context_menu(self.stem_row(stem, kind, window), self.track_menu(stem, kind))
                }
            });
        }
        if self.player.has_tracks() {
            list = list.push(self.metronome_row(window));
        }
        // The loop and the playhead, drawn once over the ruler and every lane, without gaps between them.
        let lanes_left = space::XS + HEADER_WIDTH + space::MD;
        let overlay = container(canvas(Overlay { view: window }).width(Length::Fill).height(Length::Fill))
            .padding(iced::Padding::default().left(lanes_left).right(space::XS))
            .width(Length::Fill)
            .height(Length::Fill);
        let lanes = scrollable(container(iced::widget::stack![list, overlay]).padding([space::MD, space::LG]))
            .style(style::scrollbar)
            .height(Length::Fill)
            .width(Length::Fill);
        lanes.into()
    }

    /// The level meter's column, at the right of the lanes: it stays there while the lanes scroll.
    pub fn level_meter(&self) -> Element<'_, MixerMessage> {
        let meter =
            canvas(LevelMeter { channels: self.meter, now: self.meter_time, on_clear: MixerMessage::ClearOver })
                .width(level_meter::WIDTH)
                .height(Length::Fill);
        tooltip(
            container(meter).padding(iced::Padding::from([space::MD, space::SM]).top(space::MD + RULER_HEIGHT - 8.0)),
            container(
                text(t("Level of what you hear. Red is too loud: the sound is squeezed, lower the volume. Click the red light to turn it off."))
                    .size(size::CALLOUT),
            )
            .padding(space::SM)
            .max_width(260)
            .style(style::tooltip),
            tooltip::Position::Left,
        )
        .into()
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
        let indent = if TrackGroup::holding(stem).is_some() { GROUP_INDENT } else { 0.0 };
        let name = mouse_area(
            container(text(mixer_name(stem)).wrapping(text::Wrapping::None).style(move |theme: &iced::Theme| {
                let color = theme.palette().text;
                text::Style { color: Some(if audible { color } else { color.scale_alpha(0.45) }) }
            }))
            .padding(iced::Padding::default().left(indent))
            .width(Length::Fill)
            .clip(true),
        )
        .on_press(MixerMessage::SelectStem(kind))
        .on_double_click(MixerMessage::Rename(kind))
        .interaction(iced::mouse::Interaction::Pointer);
        let mut label = row![name].width(LABEL_WIDTH).align_y(Alignment::Center);
        if kind == StemKind::Guitar && self.can_split_guitars() {
            label = label.push(guitar_button(
                icons::SPLIT,
                t("Split the acoustic and electric guitars (Ctrl/⌘ Alt/⌥ Shift G)"),
                MixerMessage::SplitGuitars,
            ));
        }
        let header = row![
            toggler(audible).style(style::switch).on_toggle(move |on| MixerMessage::TrackOn(kind, on)).size(16),
            solo_button(self.is_solo(&[kind]), vec![kind]),
            label,
            slider(0.0..=1.0, stem.volume, move |volume| MixerMessage::Volume(kind, volume))
                .style(style::slider)
                .step(0.01)
                .on_release(MixerMessage::SaveTrack(kind))
                .width(96),
            tooltip(
                reset_slider(
                    slider(-1.0..=1.0, stem.pan, move |pan| MixerMessage::Pan(kind, pan))
                        .style(style::slider)
                        .step(0.01)
                        .on_release(MixerMessage::SaveTrack(kind))
                        .width(48),
                    MixerMessage::CenterPan(kind),
                ),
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
        let lane = if kind == StemKind::Guitar { self.guitar_progress() } else { None };
        let lane = lane.unwrap_or_else(|| self.lane_view(&[kind], window, !audible));
        let content = row![header, lane].spacing(space::MD).align_y(Alignment::Center);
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

    /// The metronome as a track under the others: its switch, volume, and sound, and the beats it clicks
    /// on in its lane. Without beats, what finding them is doing.
    fn metronome_row(&self, window: View) -> Element<'_, MixerMessage> {
        let on = self.player.metronome_on();
        let name = row![icons::icon(icons::METRONOME, 16.0), text(t("Metronome")).wrapping(text::Wrapping::None)]
            .spacing(space::SM)
            .align_y(Alignment::Center);
        let header = row![
            icons::tip_over(
                toggler(on).on_toggle(MixerMessage::MetronomeOn).size(16),
                t("Turn the metronome on or off (Ctrl/⌘ B)"),
                icons::TipPosition::Top
            ),
            // Where the other tracks have their S button.
            Space::new().width(24),
            container(name).width(LABEL_WIDTH).clip(true).style(move |theme: &iced::Theme| {
                let color = theme.palette().text;
                container::Style {
                    text_color: Some(if on { color } else { color.scale_alpha(0.45) }),
                    ..Default::default()
                }
            }),
            slider(0.0..=1.0, self.player.metronome_volume(), MixerMessage::MetronomeVolume).step(0.01).width(96),
            pick_list(
                MetronomeSound::ALL.map(SoundChoice).to_vec(),
                Some(SoundChoice(self.player.metronome_sound())),
                MixerMessage::MetronomeSound
            )
            .text_size(size::CALLOUT)
            .width(Length::Fill)
            .style(style::menu),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center)
        .width(HEADER_WIDTH);
        let beats = self.player.metronome_beats();
        let lane: Element<'_, MixerMessage> = if beats.is_empty() {
            let status = &self.tempo.status;
            let content: Element<'_, MixerMessage> = if status.finding {
                let label = if status.running { t("Finding the tempo…") } else { t("Waiting to find the tempo…") };
                crate::lyrics_view::analysis_progress(
                    label.to_owned(),
                    status.progress.filter(|_| status.running),
                    Length::Fixed(160.0),
                )
            } else if let Some(error) = &status.error {
                row![
                    text(format!("⚠ {}", crate::i18n::t_str(error)))
                        .size(size::CALLOUT)
                        .style(style::secondary_text)
                        .wrapping(text::Wrapping::None),
                    lane_button(t("Try Again"), status.can_find.then_some(MixerMessage::FindTempo)),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center)
                .into()
            } else {
                lane_button(t("Find Tempo"), self.can_find_tempo().then_some(MixerMessage::FindTempo))
            };
            container(content)
                .center(Length::Fill)
                .height(BEAT_LANE_HEIGHT)
                .clip(true)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(theme.extended_palette().background.strong.color.scale_alpha(0.35).into()),
                    border: iced::Border { radius: style::radius::SMALL.into(), ..Default::default() },
                    ..Default::default()
                })
                .into()
        } else {
            let length = (window.end - window.start).max(1e-6);
            let shown = TempoRules::beats_between(window.start, window.end, beats)
                .iter()
                .map(|beat| (((beat.time - window.start) / length) as f32, beat.is_downbeat))
                .collect();
            canvas(Beats { beats: shown, dimmed: !on, on_event: MixerMessage::Lane })
                .width(Length::Fill)
                .height(BEAT_LANE_HEIGHT)
                .into()
        };
        container(row![header, lane].spacing(space::MD).align_y(Alignment::Center))
            .padding([space::XS, space::XS])
            .into()
    }

    fn is_group_on(&self, group: TrackGroup) -> bool {
        self.stems.iter().any(|stem| TrackGroup::holding(stem) == Some(group) && !stem.is_muted)
    }

    /// The guitar track's lane while it is split: how far it is, and Cancel.
    fn guitar_progress(&self) -> Option<Element<'_, MixerMessage>> {
        let status = &self.guitars;
        if !status.splitting {
            return None;
        }
        let label = if !status.running {
            t("Waiting to split the guitars…").to_owned()
        } else if status.stage.is_empty() {
            t("Splitting the guitars…").to_owned()
        } else {
            crate::i18n::t_str(&status.stage)
        };
        let content = row![
            crate::lyrics_view::analysis_progress(
                label,
                status.progress.filter(|_| status.running),
                Length::Fixed(160.0),
            ),
            lane_button(t("Cancel"), Some(MixerMessage::CancelGuitars)),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center);
        Some(
            container(content)
                .center(Length::Fill)
                .height(LANE_HEIGHT)
                .clip(true)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(theme.extended_palette().background.strong.color.scale_alpha(0.35).into()),
                    border: iced::Border { radius: style::radius::SMALL.into(), ..Default::default() },
                    ..Default::default()
                })
                .into(),
        )
    }

    /// The row above a group's tracks (the drum parts, the split guitars): a switch for all of them, and a
    /// chevron that shows or hides them. Folded, its lane shows the tracks that are on, drawn over each other.
    fn group_row(&self, group: TrackGroup, window: View) -> Element<'_, MixerMessage> {
        let parts = self.parts(group);
        let expanded = self.is_expanded(group);
        let chevron = icons::icon(if expanded { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, 14.0);
        let name = text(self.group_name(group)).wrapping(text::Wrapping::None);
        let folder = button(container(row![chevron, name].spacing(space::SM).align_y(Alignment::Center)).clip(true))
            .style(style::toolbar)
            .padding(0)
            .width(Length::Fill)
            .on_press(MixerMessage::ToggleGroup(group));
        let mut label = row![folder].width(LABEL_WIDTH).align_y(Alignment::Center);
        if group == TrackGroup::Guitars && self.can_join_guitars() {
            label = label.push(guitar_button(
                icons::MERGE,
                t("Join the guitars: back to one Guitar track (Ctrl/⌘ Alt/⌥ Shift G)"),
                MixerMessage::JoinGuitars,
            ));
        }
        let count = match parts.len() {
            1 => t("1 track").to_owned(),
            count => crate::tr!("{count} tracks", count = count),
        };
        let header = row![
            toggler(self.is_group_on(group))
                .style(style::switch)
                .on_toggle(move |on| MixerMessage::GroupOn(group, on))
                .size(16),
            solo_button(self.is_solo(&parts), parts.clone()),
            label,
            text(count).size(size::CALLOUT).style(style::secondary_text),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center)
        .width(HEADER_WIDTH);
        let lane: Element<'_, MixerMessage> = if expanded {
            Space::new().width(Length::Fill).height(LANE_HEIGHT).into()
        } else {
            let on: Vec<StemKind> = self
                .stems
                .iter()
                .filter(|stem| !stem.is_muted && TrackGroup::holding(stem) == Some(group))
                .filter_map(Stem::kind)
                .collect();
            self.lane_view(&on, window, false)
        };
        container(row![header, lane].spacing(space::MD).align_y(Alignment::Center))
            .padding([space::XS, space::XS])
            .into()
    }
}

/// The small icon button beside the guitar's name: split, or join again.
fn guitar_button(glyph: char, tip: &'static str, message: MixerMessage) -> Element<'static, MixerMessage> {
    icons::tip_over(
        button(icons::icon(glyph, 14.0)).style(style::toolbar).padding(space::XS).on_press(message),
        tip,
        icons::TipPosition::Top,
    )
}

/// A small button in a lane (Find Tempo, Try Again).
fn lane_button(label: &'static str, message: Option<MixerMessage>) -> Element<'static, MixerMessage> {
    button(text(label).size(size::CALLOUT))
        .style(button::secondary)
        .padding([2.0, space::SM])
        .on_press_maybe(message)
        .into()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_gives_way_in_steps_and_keeps_its_slider() {
        // The first window, 1440 wide with the library: the count-in keeps its label, the loop is an icon.
        let first = BarForm::fit(978.0, true);
        assert!(first.count_label && first.speed_buttons && !first.long_volume && !first.loop_label);
        assert!(BarForm::fit(1300.0, true).long_volume && BarForm::fit(1300.0, true).loop_label);
        assert!(!BarForm::fit(900.0, true).count_label);
        for width in (640..1600).map(|width| width as f32) {
            for zoom in [false, true] {
                assert!(BarForm::fit(width, zoom).slider_width(width) >= 40.0, "{width}");
            }
        }
    }
}
