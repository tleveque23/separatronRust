//! Export a song's tracks (one file each, in a new folder) or its current mix. Port of the Mac
//! app's `ExportSheet`.

use crate::dialogs::{buttons, sheet};
use crate::i18n::t;
use crate::style::{self, size, space};
use crate::{App, Message, blocking};
use iced::widget::{Column, button, checkbox, column, pick_list, progress_bar, row, space as gap, text};
use iced::{Element, Length, Task};
use separatron_audio::{Exporter, TrackSource};
use separatron_core::{ExportFormat, ExportKind, ExportNaming, MixRules, StemKind};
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
        !self.snapshot.is_busy(song) && !self.export_tracks(song).is_empty()
    }

    pub(crate) fn handle_export(&mut self, message: ExportMessage) -> Task<Message> {
        let Some(crate::Dialog::Export(state)) = &mut self.dialog else { return Task::none() };
        match message {
            ExportMessage::Kind(kind) => state.kind = kind,
            ExportMessage::Format(choice) => self.export_format = choice.0,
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
                    ExportKind::Tracks => {
                        let pick = dialog.set_title(crate::tr!(
                            "Choose where to create the folder “{folder}”",
                            folder = ExportNaming::folder(&title)
                        ));
                        Task::perform(async move { pick.pick_folder().await.map(|f| f.path().to_owned()) }, |path| {
                            Message::Export(ExportMessage::Chosen(path))
                        })
                    }
                    ExportKind::Mix => {
                        let save = dialog.set_file_name(ExportNaming::mix_file(&title, self.export_format));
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
        let folder = self.library.folder(song.id);
        let tracks = self.export_tracks(song.id);
        let format = self.export_format;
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
                        for (index, (kind, stem)) in chosen.iter().enumerate() {
                            if cancel.load(Ordering::Relaxed) {
                                let _ = std::fs::remove_dir_all(&target);
                                return Err(String::new());
                            }
                            progress(index as f64 / chosen.len() as f64);
                            let file = target.join(ExportNaming::track_file(
                                &title,
                                &crate::i18n::t_str(stem.title()),
                                format,
                            ));
                            Exporter::convert(&folder.stem(*kind), &file, format, Some(&ffmpeg), &cancel)
                                .map_err(|error| error.to_string())?;
                        }
                        Ok(target)
                    })
                }
                ExportKind::Mix => {
                    let sources: Vec<TrackSource> = tracks
                        .iter()
                        .map(|(kind, stem)| TrackSource {
                            name: stem.title().to_owned(),
                            path: folder.stem(*kind),
                            gain: MixRules::gain(stem.volume, stem.is_muted) as f32,
                            pan: stem.pan as f32,
                        })
                        .collect();
                    Exporter::render_mix(&sources, &destination, format, Some(&ffmpeg), &cancel, progress)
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
        let kind_button = |kind: ExportKind| {
            button(text(t(kind.display_name())).size(size::CALLOUT))
                .style(style::segment(state.kind == kind, kind == ExportKind::Tracks, kind == ExportKind::Mix))
                .on_press_maybe(on(ExportMessage::Kind(kind)))
        };
        let mut content = column![
            text(crate::tr!("Export “{title}”", title = title)).size(size::HEADLINE),
            row![kind_button(ExportKind::Tracks), kind_button(ExportKind::Mix)],
            row![
                text(t("Format")).width(80),
                pick_list(
                    ExportFormat::ALL.map(FormatChoice).to_vec(),
                    Some(FormatChoice(self.export_format)),
                    |choice| Message::Export(ExportMessage::Format(choice))
                )
                .style(style::popup)
            ]
            .spacing(space::MD)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(space::LG);
        let ready = match state.kind {
            ExportKind::Tracks => {
                let header = row![
                    text(t("Tracks")).style(style::secondary_text),
                    gap().width(Length::Fill),
                    button(text(if state.excluded.is_empty() { t("None") } else { t("All") }).size(size::CALLOUT))
                        .style(button::text)
                        .padding(0)
                        .on_press_maybe(on(ExportMessage::AllOrNone)),
                ];
                let list = tracks.clone().into_iter().fold(Column::new().spacing(space::SM), |list, (kind, stem)| {
                    list.push(
                        checkbox(!state.excluded.contains(&kind))
                            .label(crate::i18n::t_str(stem.title()))
                            .on_toggle_maybe(
                                (!working).then_some(move |on| Message::Export(ExportMessage::Track(kind, on))),
                            ),
                    )
                });
                content = content.push(
                    column![header, list, footnote(t("One file per track, in a new folder."))].spacing(space::SM),
                );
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
