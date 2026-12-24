//! Export a song's tracks (one file each, in a new folder), its current mix, or a project for
//! Audacity or SoundCraft. Port of the Mac app's `ExportSheet`.

use crate::dialogs::{buttons, sheet};
use crate::i18n::t;
use crate::mixer::track_name;
use crate::style::{self, size, space};
use crate::{App, Message, blocking};
use iced::widget::{Column, button, checkbox, column, pick_list, progress_bar, row, space as gap, text};
use iced::{Element, Length, Task};
use separatron_audio::{DawExporter, Exporter, TrackSource};
use separatron_core::{
    AudacityVersion, ChordRules, DawProject, DawTrack, ExportFormat, ExportKind, ExportNaming, KeyRules, LyricsFile,
    MixRules, SongFolder, StemKind, TempoRules,
};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

/// The export sheet of a song.
pub struct ExportState {
    pub song: Uuid,
    pub kind: ExportKind,
    /// The tracks left out, by kind.
    pub excluded: BTreeSet<StemKind>,
    /// The files in the key the song is played in, when it isn't its own.
    pub applies_key: bool,
    /// 0...1 while the files are written.
    pub progress: Option<f64>,
    pub error: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl ExportState {
    pub fn new(song: Uuid) -> Self {
        Self {
            song,
            kind: ExportKind::Tracks,
            excluded: BTreeSet::new(),
            applies_key: true,
            progress: None,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Stops the files being written.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone)]
pub enum ExportMessage {
    Kind(ExportKind),
    Format(FormatChoice),
    Version(VersionChoice),
    Labels(bool),
    ApplyKey(bool),
    Track(StemKind, bool),
    AllOrNone,
    Start,
    Chosen(Option<PathBuf>),
    Progress(f64),
    Finished(Result<PathBuf, String>),
}

/// A format in the pick list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatChoice(pub ExportFormat);

impl std::fmt::Display for FormatChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t(self.0.display_name()))
    }
}

/// An Audacity version in the pick list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionChoice(pub AudacityVersion);

impl std::fmt::Display for VersionChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t(self.0.display_name()))
    }
}

/// The kinds, in the order of the buttons.
const KINDS: [ExportKind; 4] = [ExportKind::Tracks, ExportKind::Mix, ExportKind::Audacity, ExportKind::SoundCraft];

/// What an Audacity or SoundCraft project holds besides the audio: the song's title and tempo, its
/// chords (as the app shows them, with the capo, `key` semitones from the song's own key) and its lyrics.
fn daw_project(
    song: &separatron_library::Song,
    folder: &SongFolder,
    tracks: &[&(StemKind, separatron_library::Stem)],
    labels: bool,
    key: i32,
) -> DawProject {
    let bpm = song.bpm.or_else(|| TempoRules::load(&folder.beats()).and_then(|file| TempoRules::bpm(&file.beats)));
    let chords = if labels { ChordRules::load(&folder.chords()).unwrap_or_default() } else { Vec::new() };
    let lyrics =
        if labels { LyricsFile::load(&folder.lyrics()).map(|file| file.lines).unwrap_or_default() } else { Vec::new() };
    let names = ExportNaming::unique(&tracks.iter().map(|(_, stem)| track_name(stem)).collect::<Vec<_>>());
    DawProject {
        title: song.title.clone(),
        sample_rate: 0,
        bpm,
        tracks: tracks
            .iter()
            .zip(names)
            .map(|((kind, stem), name)| DawTrack {
                name,
                kind: *kind,
                volume: stem.volume,
                pan: stem.pan,
                muted: stem.is_muted,
            })
            .collect(),
        chords: DawProject::chord_labels(&chords, song.capo - key),
        lyrics: DawProject::lyric_labels(&lyrics),
        label_tracks: [t("Chords").to_owned(), t("Lyrics").to_owned()],
    }
}

impl App {
    /// The tracks of the song, in order, with their kinds.
    fn export_tracks(&self, song: Uuid) -> Vec<(StemKind, separatron_library::Stem)> {
        self.library
            .stems(song)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|stem| stem.kind().map(|kind| (kind, stem)))
            .collect()
    }

    pub(crate) fn can_export(&self, song: Uuid) -> bool {
        if self.snapshot.is_busy(song) {
            return false;
        }
        if self.selection == Some(song) {
            return self.mixer.has_tracks();
        }
        self.songs.iter().any(|s| s.id == song && s.state == separatron_core::SeparationState::Separated)
    }

    pub(crate) fn handle_export(&mut self, message: ExportMessage) -> Task<Message> {
        let Some(crate::Dialog::Export(state)) = &mut self.dialog else { return Task::none() };
        match message {
            ExportMessage::Kind(kind) => state.kind = kind,
            ExportMessage::Format(choice) => self.export_format = choice.0,
            ExportMessage::Version(choice) => self.audacity_version = choice.0,
            ExportMessage::Labels(on) => self.export_labels = on,
            ExportMessage::ApplyKey(on) => state.applies_key = on,
            ExportMessage::Track(kind, on) => {
                if on {
                    state.excluded.remove(&kind);
                } else {
                    state.excluded.insert(kind);
                }
            }
            ExportMessage::AllOrNone => {
                let song = state.song;
                let none = state.excluded.is_empty();
                let kinds: BTreeSet<StemKind> = self.export_tracks(song).into_iter().map(|(kind, _)| kind).collect();
                if let Some(crate::Dialog::Export(state)) = &mut self.dialog {
                    state.excluded = if none { kinds } else { BTreeSet::new() };
                }
            }
            ExportMessage::Start => {
                state.error = None;
                let (id, kind) = (state.song, state.kind);
                let Some(song) = self.song(id) else { return Task::none() };
                let title = song.title.clone();
                let dialog = rfd::AsyncFileDialog::new().set_can_create_directories(true);
                let chosen = match kind {
                    ExportKind::Tracks | ExportKind::SoundCraft => {
                        let folder = if kind == ExportKind::Tracks {
                            ExportNaming::folder(&title)
                        } else {
                            ExportNaming::safe(&title)
                        };
                        let pick = dialog
                            .set_title(crate::tr!("Choose where to create the folder “{folder}”", folder = folder));
                        Task::perform(async move { pick.pick_folder().await.map(|f| f.path().to_owned()) }, |path| {
                            Message::Export(ExportMessage::Chosen(path))
                        })
                    }
                    ExportKind::Mix | ExportKind::Audacity => {
                        let name = if kind == ExportKind::Mix {
                            ExportNaming::mix_file(&title, self.export_format)
                        } else {
                            ExportNaming::project_file(&title, self.audacity_version.file_extension())
                        };
                        let save = dialog.set_file_name(name);
                        Task::perform(async move { save.save_file().await.map(|f| f.path().to_owned()) }, |path| {
                            Message::Export(ExportMessage::Chosen(path))
                        })
                    }
                };
                return chosen;
            }
            ExportMessage::Chosen(None) => {}
            ExportMessage::Chosen(Some(path)) => return self.run_export(path),
            ExportMessage::Progress(value) => state.progress = Some(value),
            ExportMessage::Finished(Ok(path)) => {
                self.dialog = None;
                // Shows what was made: the new folder, or the folder of the mix.
                let folder = if path.is_dir() { Some(path) } else { path.parent().map(PathBuf::from) };
                if let Some(folder) = folder {
                    return Task::perform(blocking(move || open::that_detached(folder)), |_| Message::Nothing);
                }
            }
            ExportMessage::Finished(Err(error)) => {
                state.progress = None;
                if !error.is_empty() {
                    state.error = Some(error);
                }
            }
        }
        Task::none()
    }

    /// Writes the files off the window's thread, its progress coming back as messages.
    fn run_export(&mut self, destination: PathBuf) -> Task<Message> {
        let Some(crate::Dialog::Export(state)) = &mut self.dialog else { return Task::none() };
        let Some(song) = self.songs.iter().find(|song| song.id == state.song) else { return Task::none() };
        state.progress = Some(0.0);
        state.cancel = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&state.cancel);
        let (kind, excluded, title) = (state.kind, state.excluded.clone(), song.title.clone());
        let key = if state.applies_key { song.key_shift } else { 0 };
        let song = song.clone();
        let folder = self.library.folder(song.id);
        let tracks = self.export_tracks(song.id);
        let format = self.export_format;
        let (version, labels) = (self.audacity_version, self.export_labels);
        let ffmpeg = self.engine.paths().ffmpeg();
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        crate::runtime().spawn_blocking(move || {
            let progress = |value: f64| {
                let _ = sender.send(ExportMessage::Progress(value));
            };
            let result = match kind {
                ExportKind::Tracks => {
                    let chosen: Vec<_> = tracks.iter().filter(|(kind, _)| !excluded.contains(kind)).collect();
                    let target = Exporter::unique(&ExportNaming::folder(&title), &destination);
                    std::fs::create_dir_all(&target).map_err(|error| error.to_string()).and_then(|()| {
                        let names: Vec<String> = chosen.iter().map(|(_, stem)| track_name(stem)).collect();
                        let names = ExportNaming::unique(&names);
                        for (index, ((kind, _), name)) in chosen.iter().zip(&names).enumerate() {
                            if cancel.load(Ordering::Relaxed) {
                                let _ = std::fs::remove_dir_all(&target);
                                return Err(String::new());
                            }
                            let part = |done: f64| progress((index as f64 + done) / chosen.len() as f64);
                            part(0.0);
                            let file = target.join(ExportNaming::track_file(&title, name, format));
                            let semitones = KeyRules::shift_of(*kind, key);
                            Exporter::convert(
                                &folder.stem(*kind),
                                &file,
                                format,
                                Some(&ffmpeg),
                                semitones,
                                &cancel,
                                part,
                            )
                            .map_err(|error| error.to_string())?;
                        }
                        Ok(target)
                    })
                }
                ExportKind::Audacity | ExportKind::SoundCraft => {
                    let chosen: Vec<_> = tracks.iter().filter(|(kind, _)| !excluded.contains(kind)).collect();
                    let project = daw_project(&song, &folder, &chosen, labels, key);
                    let paths: Vec<PathBuf> = chosen.iter().map(|(kind, _)| folder.stem(*kind)).collect();
                    let result = if kind == ExportKind::Audacity {
                        DawExporter::audacity(&project, &paths, key, &destination, version, &cancel, progress)
                            .map(|()| destination)
                    } else {
                        DawExporter::soundcraft(&project, &paths, key, &destination, &cancel, progress)
                    };
                    result
                        .map_err(|error| if cancel.load(Ordering::Relaxed) { String::new() } else { error.to_string() })
                }
                ExportKind::Mix => {
                    let sources: Vec<TrackSource> = tracks
                        .iter()
                        .map(|(kind, stem)| TrackSource {
                            name: stem.title().to_owned(),
                            path: folder.stem(*kind),
                            gain: MixRules::gain(stem.volume, stem.is_muted) as f32,
                            pan: stem.pan as f32,
                            keeps_pitch: kind.keeps_pitch(),
                        })
                        .collect();
                    Exporter::render_mix(&sources, &destination, format, Some(&ffmpeg), key, &cancel, progress)
                        .map(|()| destination)
                        .map_err(|error| if cancel.load(Ordering::Relaxed) { String::new() } else { error.to_string() })
                }
            };
            let _ = sender.send(ExportMessage::Finished(result));
        });
        let stream = iced::futures::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|message| (message, receiver))
        });
        Task::run(stream, Message::Export)
    }

    pub(crate) fn export_sheet<'a>(&'a self, state: &'a ExportState) -> Element<'a, Message> {
        let title = self.song(state.song).map(|song| song.title.as_str()).unwrap_or("");
        let tracks = self.export_tracks(state.song);
        let working = state.progress.is_some();
        let on = |message: ExportMessage| (!working).then_some(Message::Export(message));
        let kinds = KINDS.iter().enumerate().fold(row![], |kinds, (index, &kind)| {
            kinds.push(
                button(text(t(kind.display_name())).size(size::CALLOUT))
                    .style(style::segment(state.kind == kind, index == 0, index == KINDS.len() - 1))
                    .on_press_maybe(on(ExportMessage::Kind(kind))),
            )
        });
        let format_row = |label: &'a str, picker: Element<'a, Message>| {
            row![text(label).width(80), picker].spacing(space::MD).align_y(iced::Alignment::Center)
        };
        let mut content =
            column![text(crate::tr!("Export “{title}”", title = title)).size(size::HEADLINE), kinds].spacing(space::LG);
        match state.kind {
            ExportKind::Tracks | ExportKind::Mix => {
                content = content.push(format_row(
                    t("Format"),
                    pick_list(
                        ExportFormat::ALL.map(FormatChoice).to_vec(),
                        Some(FormatChoice(self.export_format)),
                        |choice| Message::Export(ExportMessage::Format(choice)),
                    )
                    .style(style::popup)
                    .into(),
                ));
            }
            ExportKind::Audacity => {
                content = content.push(format_row(
                    t("Version"),
                    pick_list(
                        AudacityVersion::ALL.map(VersionChoice).to_vec(),
                        Some(VersionChoice(self.audacity_version)),
                        |choice| Message::Export(ExportMessage::Version(choice)),
                    )
                    .style(style::popup)
                    .into(),
                ));
            }
            ExportKind::SoundCraft => {}
        }
        let ready = match state.kind {
            ExportKind::Tracks | ExportKind::Audacity | ExportKind::SoundCraft => {
                let header = row![
                    text(t("Tracks")).style(style::secondary_text),
                    gap().width(Length::Fill),
                    button(text(if state.excluded.is_empty() { t("None") } else { t("All") }).size(size::CALLOUT))
                        .style(button::text)
                        .padding(0)
                        .on_press_maybe(on(ExportMessage::AllOrNone)),
                ];
                let list = tracks.clone().into_iter().fold(Column::new().spacing(space::SM), |list, (kind, stem)| {
                    list.push(checkbox(!state.excluded.contains(&kind)).label(track_name(&stem)).on_toggle_maybe(
                        (!working).then_some(move |on| Message::Export(ExportMessage::Track(kind, on))),
                    ))
                });
                let mut section = column![header, list].spacing(space::SM);
                if state.kind != ExportKind::Tracks {
                    let label = if state.kind == ExportKind::Audacity {
                        t("Chords and lyrics as label tracks")
                    } else {
                        t("Chords and lyrics as markers")
                    };
                    // Apart from the tracks: it isn't one.
                    section = section.push(gap().height(space::SM)).push(
                        checkbox(self.export_labels)
                            .label(label)
                            .on_toggle_maybe((!working).then_some(|on| Message::Export(ExportMessage::Labels(on)))),
                    );
                }
                section = section.push(footnote(match state.kind {
                    ExportKind::Audacity => t("One project file, a track for each, with the mixer’s volume and pan, and which tracks are on."),
                    ExportKind::SoundCraft => {
                        t("A session in a new folder, the tracks in 32-bit WAV, with the mixer’s volume and pan, and which tracks are on.")
                    }
                    _ => t("One file per track, in a new folder."),
                }));
                content = content.push(section);
                tracks.iter().any(|(kind, _)| !state.excluded.contains(kind))
            }
            ExportKind::Mix => {
                let audible =
                    tracks.iter().filter(|(_, stem)| MixRules::gain(stem.volume, stem.is_muted) > 0.0).count();
                content = content.push(
                    column![
                        text(crate::tr!(
                            "Audible tracks: {audible} of {count}",
                            audible = audible,
                            count = tracks.len()
                        )),
                        footnote(t("One file, as you hear it: volume, pan, and the tracks that are on.")),
                    ]
                    .spacing(space::SM),
                );
                audible > 0
            }
        };
        let key = self.song(state.song).map_or(0, |song| song.key_shift);
        if key != 0 {
            content = content.push(
                column![
                    checkbox(state.applies_key)
                        .label(crate::tr!("Apply the key change ({key})", key = KeyRules::label(key)))
                        .on_toggle_maybe((!working).then_some(|on| Message::Export(ExportMessage::ApplyKey(on)))),
                    footnote(t("The drums keep their pitch.")),
                ]
                .spacing(space::SM),
            );
        }
        let status: Element<'a, Message> = match (&state.progress, &state.error) {
            (Some(progress), _) => progress_bar(0.0..=1.0, *progress as f32).length(200).girth(6).into(),
            (None, Some(error)) => text(format!("⚠ {error}")).style(style::secondary_text).into(),
            (None, None) => gap().into(),
        };
        let start = (ready && !working).then_some(Message::Export(ExportMessage::Start));
        content = content.push(
            row![status, buttons(Some((t("Cancel"), Message::CloseDialog)), (t("Export…"), start))]
                .spacing(space::MD)
                .align_y(iced::Alignment::Center),
        );
        sheet(content.into())
    }
}

fn footnote(label: &str) -> Element<'_, Message> {
    text(label).size(size::CALLOUT).style(style::secondary_text).into()
}
