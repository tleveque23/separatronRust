//! File > Import from YouTube (Ctrl+Shift+O), port of the Mac app's `YouTubeImport.swift`: a song
//! link, downloaded in the best audio YouTube sends (yt-dlp, `separatron_download.py`), then
//! imported and separated like a file.

use crate::dialogs::{buttons, sheet};
use crate::files::{self, ImportDraft};
use crate::i18n::{t, t_str};
use crate::style::{self, size, space};
use crate::{App, Dialog, Message, blocking};
use iced::widget::{column, progress_bar, row, text, text_input};
use iced::{Alignment, Element, Length, Task};
use separatron_core::{
    DownloadEvent, DownloadFailure, DownloadJob, LibraryRules, MediaLink, SeparationPreset, WorkerFailure,
};
use separatron_engine::{EngineError, EngineRuntime, EngineStatus};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Where the download is.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Editing,
    /// Installing or updating the engine or the downloader (an English text, translated when shown).
    Preparing(&'static str),
    Downloading(f64),
    Converting,
    Importing,
    /// What went wrong, already in the app's language.
    Failed(String),
}

impl Phase {
    fn is_working(&self) -> bool {
        !matches!(self, Phase::Editing | Phase::Failed(_))
    }
}

pub struct YouTubeState {
    pub link: String,
    pub preset: SeparationPreset,
    pub phase: Phase,
    /// The song's title and artist, once YouTube gave them.
    pub title: String,
    pub artist: String,
    /// Said once the song is in (downloaded without the account).
    notice: Option<String>,
    cancel: CancellationToken,
}

impl YouTubeState {
    /// Stops the download, when the sheet closes.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

#[derive(Debug, Clone)]
pub enum YouTubeMessage {
    Open,
    /// The clipboard's text, read when the sheet opens.
    Clipboard(Option<String>),
    Link(String),
    Preset(SeparationPreset),
    Start,
    Update(Update),
}

/// What the download sends back while it runs.
#[derive(Debug, Clone)]
pub enum Update {
    Phase(Phase),
    Info {
        title: String,
        artist: String,
    },
    /// Downloaded without the account: the browser's session couldn't be read.
    WithoutAccount,
    /// The file downloaded, and the folder to remove once it is imported.
    Done {
        file: PathBuf,
        folder: PathBuf,
    },
    /// The reason, when the worker gave one, and the details.
    Failed(Option<DownloadFailure>, String),
}

fn preset_message(preset: SeparationPreset) -> Message {
    Message::YouTube(YouTubeMessage::Preset(preset))
}

/// The explanation in the app's language, then yt-dlp's own words.
fn describe(failure: Option<DownloadFailure>, detail: &str) -> String {
    let detail: String = detail.trim().chars().take(400).collect();
    match failure {
        Some(failure) if detail.is_empty() => t_str(failure.explanation()),
        Some(failure) => format!("{}\n\n{detail}", t_str(failure.explanation())),
        None if detail.is_empty() => t_str(DownloadFailure::Other.explanation()),
        None => detail,
    }
}

impl App {
    pub(crate) fn handle_youtube(&mut self, message: YouTubeMessage) -> Task<Message> {
        if let YouTubeMessage::Open = message {
            if self.dialog.is_some() {
                return Task::none();
            }
            self.dialog = Some(Dialog::YouTube(Box::new(YouTubeState {
                link: String::new(),
                preset: self.default_preset,
                phase: Phase::Editing,
                title: String::new(),
                artist: String::new(),
                notice: None,
                cancel: CancellationToken::new(),
            })));
            return iced::clipboard::read().map(|text| Message::YouTube(YouTubeMessage::Clipboard(text)));
        }
        let Some(Dialog::YouTube(state)) = &mut self.dialog else { return Task::none() };
        match message {
            YouTubeMessage::Open => {}
            YouTubeMessage::Clipboard(text) => {
                if let Some(text) = text
                    && state.link.is_empty()
                    && MediaLink::youtube(&text).is_some()
                {
                    state.link = text.trim().to_owned();
                }
            }
            YouTubeMessage::Link(link) => {
                state.link = link;
                if let Phase::Failed(_) = state.phase {
                    state.phase = Phase::Editing;
                }
            }
            YouTubeMessage::Preset(preset) => {
                if !state.phase.is_working() {
                    state.preset = preset;
                }
            }
            YouTubeMessage::Start => {
                if state.phase.is_working() {
                    return Task::none();
                }
                let Some(url) = MediaLink::youtube(&state.link) else {
                    state.phase = Phase::Failed(if MediaLink::is_playlist_only(&state.link) {
                        t("This link is a playlist or an album. Paste the link of one song (Share > Copy Link on a song).")
                            .to_owned()
                    } else {
                        t_str(DownloadFailure::Invalid.explanation())
                    });
                    return Task::none();
                };
                state.phase = Phase::Preparing("Preparing…");
                state.notice = None;
                state.cancel = CancellationToken::new();
                let job = DownloadJob::new(&url, &download_folder(), self.settings.youtube_browser);
                return download(Arc::clone(&self.engine), job, state.cancel.clone());
            }
            YouTubeMessage::Update(update) => match update {
                Update::Phase(phase) => state.phase = phase,
                Update::Info { title, artist } => {
                    state.title = title;
                    state.artist = artist;
                }
                Update::WithoutAccount => state.notice = Some(t_str(DownloadFailure::WITHOUT_ACCOUNT)),
                Update::Failed(failure, detail) => state.phase = Phase::Failed(describe(failure, &detail)),
                Update::Done { file, folder } => {
                    let file = rename(&file, &state.title);
                    let title = if state.title.trim().is_empty() {
                        LibraryRules::title_from_file_name(
                            &file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
                        )
                    } else {
                        state.title.clone()
                    };
                    let draft = ImportDraft { path: file, title, artist: state.artist.clone() };
                    let preset = state.preset;
                    if let Some(notice) = state.notice.take() {
                        self.error = Some(notice);
                    }
                    self.dialog = None;
                    self.importing += 1;
                    let library = Arc::clone(&self.library);
                    let playlist = self.selected_playlist().map(|playlist| playlist.id);
                    return Task::perform(
                        blocking(move || {
                            let result = files::import(&library, &[draft], Some(preset));
                            let _ = std::fs::remove_dir_all(&folder);
                            result
                        }),
                        move |result| {
                            let (added, failures) = result.unwrap_or_default();
                            Message::Imported { added, failures, preset, playlist }
                        },
                    );
                }
            },
        }
        Task::none()
    }

    pub(crate) fn youtube_sheet<'a>(&'a self, state: &'a YouTubeState) -> Element<'a, Message> {
        let working = state.phase.is_working();
        let mut field = text_input("https://music.youtube.com/watch?v=…", &state.link)
            .style(style::field)
            .padding([space::XS, space::SM])
            .width(Length::Fill);
        if !working {
            field = field
                .on_input(|link| Message::YouTube(YouTubeMessage::Link(link)))
                .on_submit(Message::YouTube(YouTubeMessage::Start));
        }
        let song = [state.title.as_str(), state.artist.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let status: Option<Element<'a, Message>> = match &state.phase {
            Phase::Editing => None,
            Phase::Preparing(label) => Some(text(t(label)).size(size::CALLOUT).into()),
            Phase::Downloading(fraction) => {
                let label = if song.is_empty() {
                    t("Downloading…").to_owned()
                } else {
                    crate::tr!("Downloading “{song}”…", song = song)
                };
                Some(
                    column![
                        row![
                            text(label).size(size::CALLOUT).width(Length::Fill),
                            text(format!("{:.0} %", fraction * 100.0)).size(size::CALLOUT).style(style::secondary_text),
                        ]
                        .spacing(space::SM),
                        progress_bar(0.0..=1.0, *fraction as f32).girth(6),
                    ]
                    .spacing(space::XS)
                    .into(),
                )
            }
            Phase::Converting => Some(text(t("Converting to FLAC (no quality lost)…")).size(size::CALLOUT).into()),
            Phase::Importing => Some(text(t("Adding to the library…")).size(size::CALLOUT).into()),
            Phase::Failed(message) => {
                Some(text(format!("⚠ {message}")).size(size::CALLOUT).style(style::secondary_text).into())
            }
        };
        let failed = matches!(state.phase, Phase::Failed(_));
        let label = if failed { t("Try Again") } else { t("Download and Separate") };
        let start = (!working && !state.link.trim().is_empty()).then_some(Message::YouTube(YouTubeMessage::Start));
        let mut content = column![
            text(t("Import from YouTube")).size(size::HEADLINE),
            column![
                field,
                text(t(
                    "Paste the link of a song on YouTube Music or YouTube. Separatron downloads the best audio YouTube offers. For your personal use only, as YouTube’s terms require."
                ))
                .size(size::CAPTION)
                .style(style::secondary_text),
            ]
            .spacing(space::XS),
            text(t("Separation")).size(size::CALLOUT),
            crate::detail::preset_picker(state.preset, preset_message),
            self.preset_footnote(state.preset, Alignment::Start),
        ]
        .spacing(space::MD);
        if let Some(status) = status {
            content = content.push(status);
        }
        content = content.push(buttons(Some((t("Cancel"), Message::CloseDialog)), (label, start)));
        sheet(content.into())
    }
}

/// A new folder in the temporary folder for one download.
fn download_folder() -> PathBuf {
    std::env::temp_dir().join(format!("Separatron-download-{}", uuid::Uuid::new_v4()))
}

/// Names the file after the song, so the library shows where it came from.
fn rename(file: &Path, title: &str) -> PathBuf {
    let safe: String =
        title
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .take(120)
            .collect();
    let safe = safe.trim().trim_end_matches('.');
    if safe.is_empty() {
        return file.to_path_buf();
    }
    let mut target = file.with_file_name(safe);
    if let Some(extension) = file.extension() {
        target.set_extension(extension);
    }
    if std::fs::rename(file, &target).is_ok() { target } else { file.to_path_buf() }
}

/// Prepares the engine and the downloader, downloads once, and once more after an update when YouTube
/// changed. Its progress comes back as messages.
fn download(engine: Arc<EngineRuntime>, job: DownloadJob, cancel: CancellationToken) -> Task<Message> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    crate::runtime().spawn(async move {
        let send = |update: Update| {
            let _ = sender.send(update);
        };
        let folder = PathBuf::from(&job.output_dir);
        let result = run(&engine, &job, &cancel, &send).await;
        match result {
            _ if cancel.is_cancelled() => {
                let _ = std::fs::remove_dir_all(&folder);
            }
            Ok(file) => send(Update::Done { file, folder }),
            Err(update) => {
                let _ = std::fs::remove_dir_all(&folder);
                send(update);
            }
        }
    });
    let stream = iced::futures::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|update| (update, receiver))
    });
    Task::run(stream, |update| Message::YouTube(YouTubeMessage::Update(update)))
}

async fn run(
    engine: &EngineRuntime,
    job: &DownloadJob,
    cancel: &CancellationToken,
    send: &(impl Fn(Update) + Sync),
) -> Result<PathBuf, Update> {
    let failed = |error: EngineError| Update::Failed(None, t_str(&error.to_string()));
    if engine.status() != EngineStatus::Ready {
        send(Update::Phase(Phase::Preparing("Preparing the engine…")));
        engine.ensure_ready(cancel).await.map_err(failed)?;
    }
    send(Update::Phase(Phase::Preparing("Preparing the downloader…")));
    engine.ensure_downloader(cancel).await.map_err(failed)?;
    match download_once(engine, job, cancel, send).await? {
        Ok(file) => Ok(file),
        // YouTube changes often: a newer yt-dlp may know how to read it.
        Err((failure, message)) if failure.may_be_fixed_by_update() => {
            send(Update::Phase(Phase::Preparing("Updating the downloader…")));
            if engine.update_downloader(cancel).await.is_err() {
                return Err(Update::Failed(Some(failure), message));
            }
            match download_once(engine, job, cancel, send).await? {
                Ok(file) => Ok(file),
                Err((failure, message)) => Err(Update::Failed(Some(failure), message)),
            }
        }
        Err((failure, message)) => Err(Update::Failed(Some(failure), message)),
    }
}

type Outcome = Result<PathBuf, (DownloadFailure, String)>;

async fn download_once(
    engine: &EngineRuntime,
    job: &DownloadJob,
    cancel: &CancellationToken,
    send: &(impl Fn(Update) + Sync),
) -> Result<Outcome, Update> {
    send(Update::Phase(Phase::Downloading(0.0)));
    let mut done = None;
    let mut failed = None;
    let output = engine
        .run_download(
            job,
            |event| match event {
                DownloadEvent::Info { title, artist, .. } => send(Update::Info { title, artist }),
                DownloadEvent::Progress(fraction) => send(Update::Phase(Phase::Downloading(fraction))),
                DownloadEvent::Converting => send(Update::Phase(Phase::Converting)),
                DownloadEvent::Notice { .. } => send(Update::WithoutAccount),
                DownloadEvent::Done { path } => done = Some(PathBuf::from(path)),
                DownloadEvent::Failed { failure, message } => failed = Some((failure, message)),
            },
            cancel,
        )
        .await
        .map_err(|error| Update::Failed(None, t_str(&error.to_string())))?;
    if let Some(failed) = failed {
        return Ok(Err(failed));
    }
    match done {
        Some(file) if output.success() && file.is_file() => Ok(Ok(file)),
        _ => Ok(Err((DownloadFailure::Other, WorkerFailure::readable(&output.error_tail)))),
    }
}
