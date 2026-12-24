//! Separates songs one at a time (the GPU is shared), in the order asked, then finds
//! chords and lyrics, one job at a time too. Port of the Swift app's `SeparationQueue`.
//!
//! The queue runs as its own task. The app sends it orders through a `QueueHandle`
//! and follows a `QueueSnapshot` (what runs, what waits, the progress). Songs are
//! read and saved through `SongStore`, so the queue doesn't depend on the database.

use crate::process::ProcessOutput;
use crate::runtime::{EngineError, EngineRuntime, EngineStatus, WorkerScript};
use separatron_core::{
    ChordJob, ChordPosition, ChordRules, ChordSpan, FoundLyrics, GuitarSplit, GuitarSplitResult, LRCLib, LyricsDraft,
    LyricsEdit, LyricsFile, LyricsJob, LyricsLayout, LyricsPart, LyricsSource, SeparationPreset, SeparationProgress,
    SeparationState, SongFolder, SongGuitarChords, StemKind, TempoJob, WorkerEvent, WorkerFailure, WorkerJob,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// What the queue needs of the engine. `EngineRuntime` is the real one; tests use a fake.
pub trait Engine: Send + Sync + 'static {
    fn is_ready(&self) -> bool;

    fn ensure_ready(&self, cancel: &CancellationToken) -> impl Future<Output = Result<(), EngineError>> + Send;

    fn run_script(
        &self,
        script: WorkerScript,
        input: Vec<u8>,
        on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<ProcessOutput, EngineError>> + Send;

    /// Where the models are downloaded.
    fn models_dir(&self) -> PathBuf;

    /// The lyrics of a song on LRCLIB, when they may be looked up. None by default (tests).
    fn find_lyrics_online(
        &self,
        _title: &str,
        _artist: &str,
        _duration: f64,
    ) -> impl Future<Output = Option<FoundLyrics>> + Send {
        async { None }
    }
}

impl Engine for EngineRuntime {
    fn is_ready(&self) -> bool {
        self.status() == EngineStatus::Ready
    }

    fn ensure_ready(&self, cancel: &CancellationToken) -> impl Future<Output = Result<(), EngineError>> + Send {
        EngineRuntime::ensure_ready(self, cancel)
    }

    fn run_script(
        &self,
        script: WorkerScript,
        input: Vec<u8>,
        on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<ProcessOutput, EngineError>> + Send {
        EngineRuntime::run_script(self, script, input, on_event, cancel)
    }

    fn models_dir(&self) -> PathBuf {
        self.paths().models.clone()
    }

    fn find_lyrics_online(
        &self,
        title: &str,
        artist: &str,
        duration: f64,
    ) -> impl Future<Output = Option<FoundLyrics>> + Send {
        let (title, artist) = (title.to_owned(), artist.to_owned());
        async move { crate::lrclib::find(&title, &artist, duration).await }
    }
}

/// What the queue reads of a song.
#[derive(Debug, Clone, PartialEq)]
pub struct SongInfo {
    pub id: Uuid,
    pub folder: SongFolder,
    /// The extension of the original file (`mp3`, `flac`…).
    pub source_extension: String,
    pub preset: Option<SeparationPreset>,
    pub state: SeparationState,
    /// The song's tracks, in order.
    pub stems: Vec<StemKind>,
    pub title: String,
    pub artist: String,
    pub duration: f64,
}

/// The library, as the queue sees it. The database implements it (step 3 of the plan).
pub trait SongStore: Send + Sync + 'static {
    /// None once the song was deleted.
    fn song(&self, id: Uuid) -> Option<SongInfo>;
    fn song_ids(&self) -> Vec<Uuid>;
    fn set_preset(&self, id: Uuid, preset: SeparationPreset);
    /// Sets the state and the error shown for it (`None` clears it).
    fn set_state(&self, id: Uuid, state: SeparationState, error: Option<String>);
    /// New tracks after a separation: replaces the old ones, keeps how long it took.
    fn replace_stems(&self, id: Uuid, stems: Vec<StemKind>, seconds: f64);
    /// The guitar track split: these parts take its place, with its mixer settings.
    fn split_guitar(&self, id: Uuid, parts: Vec<StemKind>);
}

/// What is found in a separated song after the separation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Analysis {
    Tempo,
    Chords,
    Lyrics,
    /// The guitar track split into acoustic and electric, when the person asks.
    Guitars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AnalysisJob {
    pub kind: Analysis,
    pub id: Uuid,
}

/// Choices from Settings that change what the queue does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueOptions {
    /// Chords are found after each separation (the Show Chords option).
    pub finds_chords_after_separating: bool,
    /// Lyrics may be looked up on LRCLIB (Settings > General).
    pub searches_lyrics_online: bool,
}

impl Default for QueueOptions {
    fn default() -> Self {
        Self { finds_chords_after_separating: false, searches_lyrics_online: true }
    }
}

/// What the queue is doing, for the views.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QueueSnapshot {
    /// The song being separated.
    pub current: Option<Uuid>,
    pub waiting: Vec<Uuid>,
    pub progress: SeparationProgress,
    pub analysis_current: Option<AnalysisJob>,
    pub analysis_waiting: Vec<AnalysisJob>,
    /// Why finding the chords or the lyrics failed, per song, until it is tried again.
    pub chord_errors: HashMap<Uuid, String>,
    pub lyrics_errors: HashMap<Uuid, String>,
    pub tempo_errors: HashMap<Uuid, String>,
    /// Goes up each time a song's beats are written, so the views read them again.
    pub tempo_version: u64,
    /// Go up each time a chords or lyrics file is written, so the views read it again.
    pub chords_version: u64,
    pub lyrics_version: u64,
    /// What the lyrics job is doing now, for its progress.
    pub lyrics_stage: String,
    /// Why splitting the guitars failed, per song, until it is tried again.
    pub guitar_errors: HashMap<Uuid, String>,
    /// The songs whose split found one sort of guitar only: their guitar track stays.
    pub single_guitars: HashMap<Uuid, Option<StemKind>>,
    /// Goes up each time a guitar track was split, or found to need no split.
    pub guitars_version: u64,
    /// What the split is doing now ("Downloading the model…"), empty while the model runs.
    pub guitar_stage: String,
    /// How far the chords or lyrics job that runs is in its step, 0...1; `None` until it says.
    pub analysis_progress: Option<f64>,
}

impl QueueSnapshot {
    /// True while the song is waiting or being separated.
    pub fn is_busy(&self, id: Uuid) -> bool {
        self.current == Some(id) || self.waiting.contains(&id)
    }

    pub fn is_finding_chords(&self, id: Uuid) -> bool {
        self.is_analyzing(id, Analysis::Chords)
    }

    pub fn is_finding_lyrics(&self, id: Uuid) -> bool {
        self.is_analyzing(id, Analysis::Lyrics)
    }

    pub fn is_finding_tempo(&self, id: Uuid) -> bool {
        self.is_analyzing(id, Analysis::Tempo)
    }

    pub fn is_splitting_guitars(&self, id: Uuid) -> bool {
        self.is_analyzing(id, Analysis::Guitars)
    }

    /// True when this analysis of the song is the one running now.
    pub fn is_running(&self, kind: Analysis, id: Uuid) -> bool {
        self.analysis_current == Some(AnalysisJob { kind, id })
    }

    /// True when nothing runs or waits.
    pub fn is_idle(&self) -> bool {
        self.current.is_none()
            && self.waiting.is_empty()
            && self.analysis_current.is_none()
            && self.analysis_waiting.is_empty()
    }

    fn is_analyzing(&self, id: Uuid, kind: Analysis) -> bool {
        let job = AnalysisJob { kind, id };
        self.analysis_current == Some(job) || self.analysis_waiting.contains(&job)
    }
}

enum Order {
    Separate(Uuid, SeparationPreset),
    Cancel(Uuid),
    FindChords(Uuid),
    FindLyrics(Uuid),
    FindTempo(Uuid),
    SplitGuitars(Uuid),
    CancelGuitars(Uuid),
    Options(QueueOptions),
    ResetInterrupted,
    SaveEdit(Uuid, Box<LyricsDraft>),
    SaveChords(Uuid, Option<Vec<ChordSpan>>, Option<ChordPosition>),
    Revert(Uuid, Vec<LyricsPart>),
}

/// Sends orders to the queue and follows it. Cheap to clone. The queue stops,
/// with its running job, when the last handle is dropped.
#[derive(Clone)]
pub struct QueueHandle {
    orders: mpsc::UnboundedSender<Order>,
    snapshot: watch::Receiver<QueueSnapshot>,
}

impl QueueHandle {
    /// Queues a song. Its old tracks stay until the new ones are ready.
    pub fn separate(&self, id: Uuid, preset: SeparationPreset) {
        let _ = self.orders.send(Order::Separate(id, preset));
    }

    /// Stops a running separation or analysis, or takes the song out of the queue.
    pub fn cancel(&self, id: Uuid) {
        let _ = self.orders.send(Order::Cancel(id));
    }

    /// Finds the chords of a separated song again, after the separations waiting.
    pub fn find_chords(&self, id: Uuid) {
        let _ = self.orders.send(Order::FindChords(id));
    }

    /// Finds the lyrics of a separated song (again), after the separations waiting.
    pub fn find_tempo(&self, id: Uuid) {
        let _ = self.orders.send(Order::FindTempo(id));
    }

    pub fn find_lyrics(&self, id: Uuid) {
        let _ = self.orders.send(Order::FindLyrics(id));
    }

    /// Splits the song's guitar track into acoustic and electric, after the separations waiting.
    pub fn split_guitars(&self, id: Uuid) {
        let _ = self.orders.send(Order::SplitGuitars(id));
    }

    /// Stops splitting the song's guitars, and nothing else of the song.
    pub fn cancel_guitars(&self, id: Uuid) {
        let _ = self.orders.send(Order::CancelGuitars(id));
    }

    /// Saves an edit of the lyrics and chords, after a copy of each file as found.
    pub fn save_edit(&self, id: Uuid, draft: LyricsDraft) {
        let _ = self.orders.send(Order::SaveEdit(id, Box::new(draft)));
    }

    /// Saves a chord changed from its diagram (the song's chords, after a copy as found),
    /// the position chosen for it, or both.
    pub fn save_chords(&self, id: Uuid, spans: Option<Vec<ChordSpan>>, position: Option<ChordPosition>) {
        let _ = self.orders.send(Order::SaveChords(id, spans, position));
    }

    /// Puts back the words, the chords, or both, as they were found before any edit.
    pub fn revert(&self, id: Uuid, parts: Vec<LyricsPart>) {
        let _ = self.orders.send(Order::Revert(id, parts));
    }

    pub fn set_options(&self, options: QueueOptions) {
        let _ = self.orders.send(Order::Options(options));
    }

    /// Songs left queued or running by a quit or a crash go back to their last state.
    pub fn reset_interrupted(&self) {
        let _ = self.orders.send(Order::ResetInterrupted);
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        self.snapshot.borrow().clone()
    }

    /// Follows the queue: `changed().await` returns at each change.
    pub fn subscribe(&self) -> watch::Receiver<QueueSnapshot> {
        self.snapshot.clone()
    }
}

/// What a job tells the queue while it runs, and when it ends.
enum Report {
    Event(WorkerEvent),
    Label(String),
    LyricsStage(String),
    GuitarStage(String),
    AnalysisProgress(Option<f64>),
    Separated(Uuid, SeparationOutcome),
    Analyzed(AnalysisJob, AnalysisOutcome),
}

enum SeparationOutcome {
    Done { made: Vec<StemKind>, seconds: f64 },
    Cancelled,
    Failed(String),
}

enum AnalysisOutcome {
    Done,
    Cancelled,
    Failed(String),
}

/// Starts the queue on the current tokio runtime.
pub fn start<E: Engine, S: SongStore>(engine: Arc<E>, store: Arc<S>, options: QueueOptions) -> QueueHandle {
    let (orders, order_receiver) = mpsc::unbounded_channel();
    let (snapshot_sender, snapshot) = watch::channel(QueueSnapshot::default());
    let (reports, report_receiver) = mpsc::unbounded_channel();
    let queue = Queue {
        engine,
        store,
        options,
        state: QueueSnapshot::default(),
        waiting: VecDeque::new(),
        analysis_waiting: VecDeque::new(),
        separation_cancel: None,
        analysis_cancel: None,
        preset: None,
        stopping: false,
        reports,
        snapshot: snapshot_sender,
    };
    tokio::spawn(queue.run(order_receiver, report_receiver));
    QueueHandle { orders, snapshot }
}

struct Queue<E, S> {
    engine: Arc<E>,
    store: Arc<S>,
    options: QueueOptions,
    state: QueueSnapshot,
    waiting: VecDeque<Uuid>,
    analysis_waiting: VecDeque<AnalysisJob>,
    separation_cancel: Option<CancellationToken>,
    analysis_cancel: Option<CancellationToken>,
    /// The preset of the separation running, for its progress.
    preset: Option<SeparationPreset>,
    /// True once every handle is gone: nothing new starts.
    stopping: bool,
    reports: mpsc::UnboundedSender<Report>,
    snapshot: watch::Sender<QueueSnapshot>,
}

impl<E: Engine, S: SongStore> Queue<E, S> {
    async fn run(mut self, mut orders: mpsc::UnboundedReceiver<Order>, mut reports: mpsc::UnboundedReceiver<Report>) {
        loop {
            tokio::select! {
                order = orders.recv() => match order {
                    Some(order) => self.order(order),
                    None => break,
                },
                Some(report) = reports.recv() => self.report(report),
            }
            self.publish();
        }
        // Every handle is gone: the app quits. Songs waiting go back to their last
        // state, and the running jobs stop their tools before the task ends.
        self.stopping = true;
        for id in std::mem::take(&mut self.waiting) {
            if let Some(song) = self.store.song(id) {
                self.store.set_state(id, last_state(&song), None);
            }
        }
        self.analysis_waiting.clear();
        for token in [&self.separation_cancel, &self.analysis_cancel].into_iter().flatten() {
            token.cancel();
        }
        while self.separation_cancel.is_some() || self.analysis_cancel.is_some() {
            match reports.recv().await {
                Some(report) => self.report(report),
                None => break,
            }
        }
    }

    fn publish(&mut self) {
        self.state.waiting = self.waiting.iter().copied().collect();
        self.state.analysis_waiting = self.analysis_waiting.iter().copied().collect();
        let state = &self.state;
        self.snapshot.send_if_modified(|shown| {
            if shown == state {
                false
            } else {
                *shown = state.clone();
                true
            }
        });
    }

    fn is_busy(&self, id: Uuid) -> bool {
        self.state.current == Some(id) || self.waiting.contains(&id)
    }

    fn is_analyzing(&self, job: AnalysisJob) -> bool {
        self.state.analysis_current == Some(job) || self.analysis_waiting.contains(&job)
    }

    fn order(&mut self, order: Order) {
        match order {
            Order::Separate(id, preset) => {
                if self.is_busy(id) || self.store.song(id).is_none() {
                    return;
                }
                self.store.set_preset(id, preset);
                self.store.set_state(id, SeparationState::Queued, None);
                self.waiting.push_back(id);
                self.start_next();
            }
            Order::Cancel(id) => {
                if self.state.analysis_current.is_some_and(|job| job.id == id)
                    && let Some(token) = &self.analysis_cancel
                {
                    token.cancel();
                }
                self.analysis_waiting.retain(|job| job.id != id);
                if self.state.current == Some(id) {
                    if let Some(token) = &self.separation_cancel {
                        token.cancel();
                    }
                } else if let Some(index) = self.waiting.iter().position(|waiting| *waiting == id) {
                    self.waiting.remove(index);
                    if let Some(song) = self.store.song(id) {
                        self.store.set_state(id, last_state(&song), None);
                    }
                }
            }
            Order::FindChords(id) => self.analyze(AnalysisJob { kind: Analysis::Chords, id }),
            Order::FindLyrics(id) => self.analyze(AnalysisJob { kind: Analysis::Lyrics, id }),
            Order::FindTempo(id) => self.analyze(AnalysisJob { kind: Analysis::Tempo, id }),
            Order::SplitGuitars(id) => {
                if self.store.song(id).is_some_and(|song| song.stems.contains(&StemKind::Guitar)) {
                    self.analyze(AnalysisJob { kind: Analysis::Guitars, id });
                }
            }
            Order::CancelGuitars(id) => {
                let job = AnalysisJob { kind: Analysis::Guitars, id };
                if self.state.analysis_current == Some(job)
                    && let Some(token) = &self.analysis_cancel
                {
                    token.cancel();
                }
                self.analysis_waiting.retain(|waiting| *waiting != job);
            }
            Order::Options(options) => self.options = options,
            Order::SaveEdit(id, draft) => {
                if let Some(song) = self.store.song(id) {
                    let (words, chords) = save_edit(&song.folder, *draft);
                    self.state.lyrics_version += u64::from(words);
                    self.state.chords_version += u64::from(chords);
                }
            }
            Order::SaveChords(id, spans, position) => {
                if let Some(song) = self.store.song(id) {
                    let changed = save_chords(&song.folder, spans.as_deref(), position);
                    self.state.chords_version += u64::from(changed);
                }
            }
            Order::Revert(id, parts) => {
                if let Some(song) = self.store.song(id) {
                    let (words, chords) = revert(&song.folder, &parts);
                    self.state.lyrics_version += u64::from(words);
                    self.state.chords_version += u64::from(chords);
                }
            }
            Order::ResetInterrupted => {
                for id in self.store.song_ids() {
                    if self.is_busy(id) {
                        continue;
                    }
                    if let Some(song) = self.store.song(id)
                        && matches!(song.state, SeparationState::Queued | SeparationState::Separating)
                    {
                        self.store.set_state(id, last_state(&song), None);
                    }
                }
            }
        }
    }

    fn analyze(&mut self, job: AnalysisJob) {
        let separated = self.store.song(job.id).is_some_and(|song| song.state == SeparationState::Separated);
        if !separated || self.is_busy(job.id) || self.is_analyzing(job) {
            return;
        }
        match job.kind {
            Analysis::Chords => self.state.chord_errors.remove(&job.id),
            Analysis::Lyrics => self.state.lyrics_errors.remove(&job.id),
            Analysis::Tempo => self.state.tempo_errors.remove(&job.id),
            Analysis::Guitars => {
                self.state.single_guitars.remove(&job.id);
                self.state.guitar_errors.remove(&job.id)
            }
        };
        self.analysis_waiting.push_back(job);
        self.start_next();
    }

    fn report(&mut self, report: Report) {
        match report {
            Report::Event(event) => {
                if let Some(preset) = self.preset {
                    self.state.progress.apply(&event, preset);
                }
            }
            Report::Label(label) => self.state.progress.label = label,
            Report::LyricsStage(stage) => self.state.lyrics_stage = stage,
            Report::GuitarStage(stage) => self.state.guitar_stage = stage,
            Report::AnalysisProgress(fraction) => self.state.analysis_progress = fraction,
            Report::Separated(id, outcome) => {
                self.separated(id, outcome);
                self.state.current = None;
                self.separation_cancel = None;
                self.preset = None;
                self.start_next();
            }
            Report::Analyzed(job, outcome) => {
                if job.kind == Analysis::Guitars && matches!(outcome, AnalysisOutcome::Done) {
                    self.guitars_split(job.id);
                }
                match (job.kind, outcome) {
                    (Analysis::Chords, AnalysisOutcome::Failed(message)) => {
                        self.state.chord_errors.insert(job.id, message);
                    }
                    (Analysis::Lyrics, AnalysisOutcome::Failed(message)) => {
                        self.state.lyrics_errors.insert(job.id, message);
                    }
                    (Analysis::Tempo, AnalysisOutcome::Failed(message)) => {
                        self.state.tempo_errors.insert(job.id, message);
                    }
                    (Analysis::Guitars, AnalysisOutcome::Failed(message)) => {
                        self.state.guitar_errors.insert(job.id, message);
                    }
                    _ => {}
                }
                match job.kind {
                    Analysis::Chords => self.state.chords_version += 1,
                    Analysis::Tempo => self.state.tempo_version += 1,
                    Analysis::Lyrics => {
                        self.state.lyrics_stage.clear();
                        self.state.lyrics_version += 1;
                    }
                    Analysis::Guitars => self.state.guitar_stage.clear(),
                }
                self.state.analysis_current = None;
                self.state.analysis_progress = None;
                self.analysis_cancel = None;
                self.start_next();
            }
        }
    }

    /// The parts take the guitar track's place, or, with one sort of guitar only, it stays and the app says so.
    fn guitars_split(&mut self, id: Uuid) {
        let Some(song) = self.store.song(id) else { return };
        match GuitarSplit::saved(&song.folder).map(|split| split.result()) {
            Some(GuitarSplitResult::Split(parts)) => self.store.split_guitar(id, parts),
            Some(GuitarSplitResult::Single(kind)) => {
                self.state.single_guitars.insert(id, kind);
            }
            None => return,
        }
        self.state.guitars_version += 1;
    }

    /// Saves what a separation made. Nothing when the song was deleted meanwhile.
    fn separated(&mut self, id: Uuid, outcome: SeparationOutcome) {
        let Some(song) = self.store.song(id) else { return };
        match outcome {
            SeparationOutcome::Done { made, seconds } => {
                let mut kinds = made;
                kinds.sort_by_key(|kind| kind.sort_index());
                kinds.dedup();
                remove_other_stems(&song.folder, &kinds);
                self.store.replace_stems(id, kinds, seconds);
                self.store.set_state(id, SeparationState::Separated, None);
                // New tracks, new chords and lyrics.
                let folder = &song.folder;
                for file in [
                    folder.chords(),
                    folder.lyrics(),
                    folder.chords_original(),
                    folder.lyrics_original(),
                    folder.guitar_split(),
                ] {
                    let _ = std::fs::remove_file(file);
                }
                self.state.chord_errors.remove(&id);
                self.state.lyrics_errors.remove(&id);
                self.state.guitar_errors.remove(&id);
                self.state.single_guitars.remove(&id);
                self.state.chords_version += 1;
                self.state.lyrics_version += 1;
                // The tempo first: it takes seconds, and the metronome needs it.
                self.state.tempo_errors.remove(&id);
                if !folder.beats().is_file() {
                    self.analysis_waiting.push_back(AnalysisJob { kind: Analysis::Tempo, id });
                }
                if self.options.finds_chords_after_separating {
                    self.analysis_waiting.push_back(AnalysisJob { kind: Analysis::Chords, id });
                }
            }
            SeparationOutcome::Cancelled => self.store.set_state(id, last_state(&song), None),
            SeparationOutcome::Failed(message) => self.store.set_state(id, SeparationState::Failed, Some(message)),
        }
    }

    fn start_next(&mut self) {
        if self.stopping || self.state.current.is_some() || self.state.analysis_current.is_some() {
            return;
        }
        while let Some(id) = self.waiting.pop_front() {
            let Some(song) = self.store.song(id) else { continue };
            let Some(preset) = song.preset else { continue };
            self.start_separation(song, preset);
            return;
        }
        while let Some(job) = self.analysis_waiting.pop_front() {
            let Some(song) = self.store.song(job.id) else { continue };
            if song.state != SeparationState::Separated {
                continue;
            }
            self.start_analysis(job, song);
            return;
        }
    }

    fn start_separation(&mut self, song: SongInfo, preset: SeparationPreset) {
        let id = song.id;
        let cancel = CancellationToken::new();
        self.state.current = Some(id);
        self.state.progress = SeparationProgress::default();
        self.separation_cancel = Some(cancel.clone());
        self.preset = Some(preset);
        self.store.set_state(id, SeparationState::Separating, None);
        let engine = Arc::clone(&self.engine);
        let reports = self.reports.clone();
        tokio::spawn(async move {
            let outcome = separate(&*engine, &song, preset, &reports, &cancel).await;
            let _ = reports.send(Report::Separated(id, outcome));
        });
    }

    fn start_analysis(&mut self, job: AnalysisJob, song: SongInfo) {
        let cancel = CancellationToken::new();
        self.state.analysis_current = Some(job);
        self.state.analysis_progress = None;
        self.analysis_cancel = Some(cancel.clone());
        let engine = Arc::clone(&self.engine);
        let reports = self.reports.clone();
        let options = self.options;
        tokio::spawn(async move {
            let result = match job.kind {
                Analysis::Tempo => find_tempo(&*engine, &song, &reports, &cancel).await,
                Analysis::Chords => find_chords(&*engine, &song, &reports, &cancel).await,
                Analysis::Lyrics => find_lyrics(&*engine, &song, options, &reports, &cancel).await,
                Analysis::Guitars => split_guitars(&*engine, &song, &reports, &cancel).await,
            };
            let outcome = match result {
                Ok(()) => AnalysisOutcome::Done,
                Err(EngineError::Cancelled) => AnalysisOutcome::Cancelled,
                Err(error) => AnalysisOutcome::Failed(error.to_string()),
            };
            let _ = reports.send(Report::Analyzed(job, outcome));
        });
    }
}

/// The state a song goes back to when its separation stops: separated when it has tracks.
fn last_state(song: &SongInfo) -> SeparationState {
    if song.stems.is_empty() { SeparationState::NotSeparated } else { SeparationState::Separated }
}

/// No files left from an older preset.
fn remove_other_stems(folder: &SongFolder, keep: &[StemKind]) {
    let keep: HashSet<String> = keep.iter().map(|kind| kind.file_name()).collect();
    for entry in std::fs::read_dir(folder.stems()).into_iter().flatten().flatten() {
        if !keep.contains(&*entry.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn readable(message: Option<String>, output: &ProcessOutput) -> String {
    message.unwrap_or_else(|| WorkerFailure::readable(&output.error_tail))
}

async fn separate<E: Engine>(
    engine: &E,
    song: &SongInfo,
    preset: SeparationPreset,
    reports: &mpsc::UnboundedSender<Report>,
    cancel: &CancellationToken,
) -> SeparationOutcome {
    if !engine.is_ready() {
        let _ = reports.send(Report::Label("Preparing the separation engine…".to_owned()));
        match engine.ensure_ready(cancel).await {
            Ok(()) => {}
            Err(EngineError::Cancelled) => return SeparationOutcome::Cancelled,
            Err(error) => return SeparationOutcome::Failed(error.to_string()),
        }
    }
    let folder = &song.folder;
    let job = WorkerJob::new(&folder.original(&song.source_extension), folder, &engine.models_dir(), preset);
    let input = serde_json::to_vec(&job).expect("a job is JSON");
    let mut made = Vec::new();
    let mut seconds = 0.0;
    let mut message = None;
    let result = engine
        .run_script(
            WorkerScript::Separation,
            input,
            |event| {
                match &event {
                    WorkerEvent::Stem { kind, .. } => made.push(*kind),
                    WorkerEvent::Done { seconds: value } => seconds = *value,
                    WorkerEvent::Failed { message: text } => message = Some(text.clone()),
                    _ => {}
                }
                let _ = reports.send(Report::Event(event));
            },
            cancel,
        )
        .await;
    let output = match result {
        Ok(output) => output,
        Err(EngineError::Cancelled) => return SeparationOutcome::Cancelled,
        Err(error) => return SeparationOutcome::Failed(error.to_string()),
    };
    let expected: HashSet<StemKind> = preset.final_stems().into_iter().collect();
    let found: HashSet<StemKind> = made.iter().copied().collect();
    if !output.success() || message.is_some() || found != expected {
        return SeparationOutcome::Failed(readable(message, &output));
    }
    SeparationOutcome::Done { made, seconds }
}

/// Finds every beat of the song in its own file (Beat This!, on the CPU).
async fn find_tempo<E: Engine>(
    engine: &E,
    song: &SongInfo,
    reports: &mpsc::UnboundedSender<Report>,
    cancel: &CancellationToken,
) -> Result<(), EngineError> {
    if !engine.is_ready() {
        engine.ensure_ready(cancel).await?;
    }
    let folder = &song.folder;
    let job = TempoJob::new(&folder.original(&song.source_extension), &engine.models_dir(), &folder.beats());
    let input = serde_json::to_vec(&job).expect("a job is JSON");
    let mut message = None;
    let output = engine
        .run_script(
            WorkerScript::Tempo,
            input,
            |event| match event {
                WorkerEvent::Failed { message: text } => message = Some(text),
                WorkerEvent::Progress(fraction) => {
                    let _ = reports.send(Report::AnalysisProgress(Some(fraction)));
                }
                _ => {}
            },
            cancel,
        )
        .await?;
    if !output.success() || message.is_some() || !folder.beats().is_file() {
        return Err(worker_failure(readable(message, &output)));
    }
    Ok(())
}

/// Splits the guitar track into acoustic, electric and remainder, beside it in the song's tracks.
async fn split_guitars<E: Engine>(
    engine: &E,
    song: &SongInfo,
    reports: &mpsc::UnboundedSender<Report>,
    cancel: &CancellationToken,
) -> Result<(), EngineError> {
    let stage = |text: &str| {
        let _ = reports.send(Report::GuitarStage(text.to_owned()));
    };
    stage("");
    if !engine.is_ready() {
        stage("Preparing the separation engine…");
        engine.ensure_ready(cancel).await?;
        stage("");
    }
    let folder = &song.folder;
    // The levels are written last: an older file would make a failed split look done.
    let _ = std::fs::remove_file(folder.guitar_split());
    let job = WorkerJob::guitars(folder, &engine.models_dir());
    let input = serde_json::to_vec(&job).expect("a job is JSON");
    let mut message = None;
    let output = engine
        .run_script(
            WorkerScript::Separation,
            input,
            |event| match event {
                WorkerEvent::Failed { message: text } => message = Some(text),
                WorkerEvent::Downloading { .. } => stage("Downloading the model…"),
                WorkerEvent::Step { on_cpu, .. } => {
                    stage(if on_cpu { "On the processor (slower)…" } else { "" });
                    let _ = reports.send(Report::AnalysisProgress(None));
                }
                WorkerEvent::Progress(fraction) => {
                    let _ = reports.send(Report::AnalysisProgress(Some(fraction)));
                }
                _ => {}
            },
            cancel,
        )
        .await?;
    if !output.success() || message.is_some() || GuitarSplit::saved(folder).is_none() {
        return Err(worker_failure(readable(message, &output)));
    }
    Ok(())
}

/// Mixes every track but vocals and drums and finds its chords (lv-chordia, on the CPU).
async fn find_chords<E: Engine>(
    engine: &E,
    song: &SongInfo,
    reports: &mpsc::UnboundedSender<Report>,
    cancel: &CancellationToken,
) -> Result<(), EngineError> {
    if !engine.is_ready() {
        engine.ensure_ready(cancel).await?;
    }
    let folder = &song.folder;
    let kinds = ChordRules::harmonic_kinds(&song.stems);
    let inputs: Vec<PathBuf> = if kinds.is_empty() {
        vec![folder.original(&song.source_extension)]
    } else {
        kinds.into_iter().map(|kind| folder.stem(kind)).collect()
    };
    let job = ChordJob::new(&inputs, &folder.chords());
    let input = serde_json::to_vec(&job).expect("a job is JSON");
    let mut message = None;
    let output = engine
        .run_script(
            WorkerScript::Chords,
            input,
            |event| match event {
                WorkerEvent::Failed { message: text } => message = Some(text),
                WorkerEvent::Progress(fraction) => {
                    let _ = reports.send(Report::AnalysisProgress(Some(fraction)));
                }
                _ => {}
            },
            cancel,
        )
        .await?;
    if !output.success() || message.is_some() || !folder.chords().is_file() {
        return Err(worker_failure(readable(message, &output)));
    }
    // After finding the chords again, what was found is the original.
    let _ = std::fs::remove_file(folder.chords_original());
    Ok(())
}

/// Looks the lyrics up on LRCLIB and times each word on the vocals; without them,
/// hears the words in the vocals (stable-ts and Whisper, on the GPU when there is one).
async fn find_lyrics<E: Engine>(
    engine: &E,
    song: &SongInfo,
    options: QueueOptions,
    reports: &mpsc::UnboundedSender<Report>,
    cancel: &CancellationToken,
) -> Result<(), EngineError> {
    let folder = &song.folder;
    let Some(voice) = [StemKind::LeadVocals, StemKind::Vocals].into_iter().find(|kind| song.stems.contains(kind))
    else {
        return Err(worker_failure("This song has no vocals track.".to_owned()));
    };
    let mut found = None;
    if options.searches_lyrics_online {
        let _ = reports.send(Report::LyricsStage("Looking for the lyrics online…".to_owned()));
        found = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(EngineError::Cancelled),
            res = engine.find_lyrics_online(&song.title, &song.artist, song.duration) => res,
        };
    }
    let (text, line_times) = found.map_or((None, None), |found| (Some(found.text), found.line_times));
    if cancel.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    if !engine.is_ready() {
        let _ = reports.send(Report::LyricsStage("Preparing the engine…".to_owned()));
        engine.ensure_ready(cancel).await?;
    }
    let job = LyricsJob::new(
        &folder.stem(voice),
        text.as_deref().map(LRCLib::sung_text),
        line_times,
        &engine.models_dir(),
        &folder.lyrics(),
    );
    let input = serde_json::to_vec(&job).expect("a job is JSON");
    let mut message = None;
    let output = engine
        .run_script(
            WorkerScript::Lyrics,
            input,
            |event| match event {
                WorkerEvent::Failed { message: text } => message = Some(text),
                WorkerEvent::Downloading { .. } => {
                    let _ =
                        reports.send(Report::LyricsStage("Downloading the lyrics model (1.5 GB, once)…".to_owned()));
                }
                WorkerEvent::Progress(fraction) => {
                    let _ = reports.send(Report::AnalysisProgress(Some(fraction)));
                }
                WorkerEvent::Step { model, .. } => {
                    let _ = reports.send(Report::AnalysisProgress(Some(0.0)));
                    let stage = if model == "align" {
                        "Lining the lyrics up with the vocals…"
                    } else {
                        "Listening to the vocals…"
                    };
                    let _ = reports.send(Report::LyricsStage(stage.to_owned()));
                }
                _ => {}
            },
            cancel,
        )
        .await?;
    if !output.success() || message.is_some() || !folder.lyrics().is_file() {
        return Err(worker_failure(readable(message, &output)));
    }
    // The stanzas of the text found online become paragraphs.
    if let Some(text) = &text
        && let Some(mut found) = LyricsFile::load(&folder.lyrics())
        && found.source == LyricsSource::Lrclib
    {
        found.lines = LyricsLayout::paragraphs(text, &found.lines);
        let _ = found.save(&folder.lyrics());
    }
    let _ = std::fs::remove_file(folder.lyrics_original());
    Ok(())
}

/// A worker's message, shown as it is.
fn worker_failure(message: String) -> EngineError {
    if message.is_empty() {
        EngineError::Worker("The separation stopped without a message.".to_owned())
    } else {
        EngineError::Worker(message)
    }
}

/// True when the words or the chords were edited: Revert to Original puts them back.
/// Positions chosen for the guitar diagrams count as an edit of the chords.
pub fn has_original(folder: &SongFolder, part: Option<LyricsPart>) -> bool {
    let words = folder.lyrics_original().exists();
    let chords = folder.chords_original().exists() || folder.guitar().exists();
    match part {
        Some(LyricsPart::Words) => words,
        Some(LyricsPart::Chords) => chords,
        None => words || chords,
    }
}

/// Saves an edit now, without hearing the vocals again: the words keep their times
/// (`LyricsEdit::timed`), the chords stay where they are shown (`LyricsEdit::chords`). A copy
/// of each file as found is kept first, once. Returns whether the words and the chords changed.
pub fn save_edit(folder: &SongFolder, mut draft: LyricsDraft) -> (bool, bool) {
    draft.tidy_blank_lines();
    let mut words = false;
    if draft.is_text_changed()
        && let Some(found) = LyricsFile::load(&folder.lyrics())
    {
        if !folder.lyrics_original().exists()
            && std::fs::copy(folder.lyrics(), folder.lyrics_original()).is_err()
        {
            return (false, false);
        }
        let edited = LyricsFile::new(LyricsSource::Edited, found.language, draft.timed());
        words = edited.save(&folder.lyrics()).is_ok();
    }
    let chords = LyricsEdit::chords(&draft);
    let changed = chords != draft.original && save_edited_chords(folder, &chords);
    (words, changed)
}

/// Saves the chords edited, after a copy of the file as found, once.
fn save_edited_chords(folder: &SongFolder, chords: &[ChordSpan]) -> bool {
    if !folder.chords_original().exists() {
        // No chords before: an empty copy, so Revert takes the chords out.
        let backed_up = if folder.chords().exists() {
            std::fs::copy(folder.chords(), folder.chords_original()).is_ok()
        } else {
            ChordRules::save(&[], &folder.chords_original()).is_ok()
        };
        if !backed_up {
            return false;
        }
    }
    ChordRules::save(chords, &folder.chords()).is_ok()
}

/// Saves a chord changed from its diagram: the song's chords, when they changed, and the
/// position chosen for it (`SongFolder::guitar`). Returns whether anything was saved.
pub fn save_chords(folder: &SongFolder, spans: Option<&[ChordSpan]>, position: Option<ChordPosition>) -> bool {
    let mut changed = false;
    if let Some(spans) = spans
        && ChordRules::load(&folder.chords()).as_deref() != Some(spans)
    {
        changed |= save_edited_chords(folder, spans);
    }
    if let Some(position) = position {
        let mut guitar = SongGuitarChords::load(&folder.guitar());
        guitar.choose(&position.chord, position.shape);
        changed |= guitar.save(&folder.guitar()).is_ok();
    }
    changed
}

/// Puts back the words, the chords, or both, as they were found. Returns what changed.
pub fn revert(folder: &SongFolder, parts: &[LyricsPart]) -> (bool, bool) {
    let mut words = false;
    let mut chords = false;
    if parts.contains(&LyricsPart::Words) && folder.lyrics_original().exists() {
        words = replace_file(&folder.lyrics_original(), &folder.lyrics());
    }
    if parts.contains(&LyricsPart::Chords) && folder.guitar().exists() {
        chords = std::fs::remove_file(folder.guitar()).is_ok();
    }
    if parts.contains(&LyricsPart::Chords) && folder.chords_original().exists() {
        if ChordRules::load(&folder.chords_original()).is_some_and(|spans| !spans.is_empty()) {
            chords |= replace_file(&folder.chords_original(), &folder.chords());
        } else {
            let _ = std::fs::remove_file(folder.chords());
            let _ = std::fs::remove_file(folder.chords_original());
            chords = true;
        }
    }
    (words, chords)
}

fn replace_file(from: &std::path::Path, to: &std::path::Path) -> bool {
    if std::fs::rename(from, to).is_ok() {
        return true;
    }
    // Windows does not overwrite an existing target with `rename`: copy then remove source.
    if std::fs::copy(from, to).is_ok() {
        let _ = std::fs::remove_file(from);
        return true;
    }
    false
}
