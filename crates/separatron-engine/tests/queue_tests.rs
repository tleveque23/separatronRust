//! The queue with a fake engine and a library in memory: order, cancel, failures, analyses.

use separatron_core::{GuitarSplit, SeparationPreset, SeparationState, SongFolder, StemKind, WorkerEvent};
use separatron_engine::{
    Analysis, Engine, EngineError, ProcessOutput, QueueHandle, QueueOptions, QueueSnapshot, SongInfo, SongStore,
    WorkerScript, start_queue,
};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// What the fake worker does for one run.
#[derive(Clone)]
enum Behavior {
    /// Prints these lines, writes the job's `output` file when asked, and exits with this code.
    Run { lines: Vec<String>, writes_output: bool, code: i32, stderr: String },
    /// Waits until it is cancelled.
    Hang,
    /// Prints these lines, then waits until it is cancelled.
    PrintThenHang(Vec<String>),
    /// Writes the parts of the guitar track and their levels.
    SplitGuitars([f64; 4]),
}

fn separation_lines(preset: SeparationPreset, seconds: f64) -> Behavior {
    let mut lines = vec![r#"{"event":"step","index":0,"count":1,"model":"m"}"#.to_owned()];
    lines.push(r#"{"event":"progress","fraction":0.5}"#.to_owned());
    for kind in preset.final_stems() {
        lines.push(format!(r#"{{"event":"stem","kind":"{}","path":"x"}}"#, kind.raw_value()));
    }
    lines.push(format!(r#"{{"event":"done","seconds":{seconds}}}"#));
    Behavior::Run { lines, writes_output: false, code: 0, stderr: String::new() }
}

fn analysis_ok() -> Behavior {
    Behavior::Run {
        lines: vec![r#"{"event":"done","seconds":1}"#.to_owned()],
        writes_output: true,
        code: 0,
        stderr: String::new(),
    }
}

#[derive(Default)]
struct FakeEngine {
    ready: AtomicBool,
    installs: AtomicUsize,
    behaviors: Mutex<HashMap<&'static str, VecDeque<Behavior>>>,
    runs: Mutex<Vec<(WorkerScript, serde_json::Value)>>,
    started: tokio::sync::Notify,
}

fn key(script: WorkerScript) -> &'static str {
    script.file_name()
}

impl FakeEngine {
    fn ready() -> Self {
        let engine = Self::default();
        engine.ready.store(true, Ordering::SeqCst);
        engine
    }

    /// The next split of a guitar track leaves these levels: guitar, acoustic, electric, remainder.
    fn then_guitars(&self, levels: [f64; 4]) {
        self.then(WorkerScript::Separation, Behavior::SplitGuitars(levels));
    }

    fn then(&self, script: WorkerScript, behavior: Behavior) {
        self.behaviors.lock().unwrap().entry(key(script)).or_default().push_back(behavior);
    }

    fn runs(&self, script: WorkerScript) -> Vec<serde_json::Value> {
        self.runs.lock().unwrap().iter().filter(|(s, _)| *s == script).map(|(_, job)| job.clone()).collect()
    }
}

impl Engine for FakeEngine {
    fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    async fn ensure_ready(&self, _cancel: &CancellationToken) -> Result<(), EngineError> {
        self.installs.fetch_add(1, Ordering::SeqCst);
        self.ready.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn run_script(
        &self,
        script: WorkerScript,
        input: Vec<u8>,
        mut on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        let job: serde_json::Value = serde_json::from_slice(&input).unwrap();
        self.runs.lock().unwrap().push((script, job.clone()));
        let behavior = self.behaviors.lock().unwrap().get_mut(key(script)).and_then(VecDeque::pop_front);
        self.started.notify_one();
        match behavior.unwrap_or_else(analysis_ok) {
            Behavior::Hang => {
                cancel.cancelled().await;
                Err(EngineError::Cancelled)
            }
            Behavior::PrintThenHang(lines) => {
                for line in lines {
                    if let Some(event) = WorkerEvent::parse(&line) {
                        on_event(event);
                    }
                }
                cancel.cancelled().await;
                Err(EngineError::Cancelled)
            }
            Behavior::SplitGuitars([guitar, acoustic, electric, rest]) => {
                let stems = PathBuf::from(job["stemsDir"].as_str().unwrap());
                for part in GuitarSplit::PARTS {
                    std::fs::write(stems.join(format!("{}.flac", part.raw_value())), "").unwrap();
                }
                let levels = serde_json::json!({ "loudest": {
                    "guitar": guitar, "acousticGuitar": acoustic, "electricGuitar": electric, "otherGuitar": rest,
                } });
                std::fs::write(job["levels"].as_str().unwrap(), levels.to_string()).unwrap();
                Ok(ProcessOutput { code: Some(0), error_tail: String::new() })
            }
            Behavior::Run { lines, writes_output, code, stderr } => {
                for line in lines {
                    if let Some(event) = WorkerEvent::parse(&line) {
                        on_event(event);
                    }
                }
                if writes_output && let Some(output) = job["output"].as_str() {
                    std::fs::write(output, "[]").unwrap();
                }
                Ok(ProcessOutput { code: Some(code), error_tail: stderr })
            }
        }
    }

    fn models_dir(&self) -> PathBuf {
        PathBuf::from("/models")
    }
}

#[derive(Default)]
struct MemoryStore {
    songs: Mutex<HashMap<Uuid, SongInfo>>,
    errors: Mutex<HashMap<Uuid, String>>,
    seconds: Mutex<HashMap<Uuid, f64>>,
}

impl MemoryStore {
    fn add(&self, root: &Path, stems: &[StemKind]) -> Uuid {
        let id = Uuid::new_v4();
        let folder = SongFolder::new(root, id);
        std::fs::create_dir_all(folder.stems()).unwrap();
        let state = if stems.is_empty() { SeparationState::NotSeparated } else { SeparationState::Separated };
        let song = SongInfo {
            id,
            folder,
            source_extension: "mp3".to_owned(),
            preset: None,
            state,
            stems: stems.to_vec(),
            title: "Take Five".to_owned(),
            artist: "Dave Brubeck".to_owned(),
            duration: 324.0,
        };
        self.songs.lock().unwrap().insert(id, song);
        id
    }

    fn get(&self, id: Uuid) -> SongInfo {
        self.songs.lock().unwrap()[&id].clone()
    }

    fn delete(&self, id: Uuid) {
        self.songs.lock().unwrap().remove(&id);
    }

    fn set_raw_state(&self, id: Uuid, state: SeparationState) {
        self.songs.lock().unwrap().get_mut(&id).unwrap().state = state;
    }
}

impl SongStore for MemoryStore {
    fn song(&self, id: Uuid) -> Option<SongInfo> {
        self.songs.lock().unwrap().get(&id).cloned()
    }

    fn song_ids(&self) -> Vec<Uuid> {
        self.songs.lock().unwrap().keys().copied().collect()
    }

    fn set_preset(&self, id: Uuid, preset: SeparationPreset) {
        if let Some(song) = self.songs.lock().unwrap().get_mut(&id) {
            song.preset = Some(preset);
        }
    }

    fn set_state(&self, id: Uuid, state: SeparationState, error: Option<String>) {
        if let Some(song) = self.songs.lock().unwrap().get_mut(&id) {
            song.state = state;
        }
        let mut errors = self.errors.lock().unwrap();
        match error {
            Some(message) => errors.insert(id, message),
            None => errors.remove(&id),
        };
    }

    fn replace_stems(&self, id: Uuid, stems: Vec<StemKind>, seconds: f64) {
        if let Some(song) = self.songs.lock().unwrap().get_mut(&id) {
            song.stems = stems;
        }
        self.seconds.lock().unwrap().insert(id, seconds);
    }

    fn split_guitar(&self, id: Uuid, parts: Vec<StemKind>) {
        if let Some(song) = self.songs.lock().unwrap().get_mut(&id) {
            song.stems.retain(|kind| *kind != StemKind::Guitar);
            song.stems.extend(parts);
        }
    }
}

struct Setup {
    root: tempfile::TempDir,
    engine: Arc<FakeEngine>,
    store: Arc<MemoryStore>,
    queue: QueueHandle,
}

fn setup(engine: FakeEngine, options: QueueOptions) -> Setup {
    let engine = Arc::new(engine);
    let store = Arc::new(MemoryStore::default());
    let queue = start_queue(Arc::clone(&engine), Arc::clone(&store), options);
    Setup { root: tempfile::tempdir().unwrap(), engine, store, queue }
}

/// Waits until the queue shows what `test` looks for.
async fn until(queue: &QueueHandle, test: impl Fn(&QueueSnapshot) -> bool) -> QueueSnapshot {
    let mut receiver = queue.subscribe();
    let found = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let snapshot = receiver.borrow_and_update().clone();
            if test(&snapshot) {
                return snapshot;
            }
            receiver.changed().await.expect("the queue runs");
        }
    })
    .await;
    found.unwrap_or_else(|_| panic!("the queue never got there: {:?}", queue.snapshot()))
}

const STANDARD: SeparationPreset = SeparationPreset::Standard;

#[tokio::test]
async fn separates_a_song_and_keeps_its_new_tracks() {
    let s = setup(FakeEngine::default(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, separation_lines(STANDARD, 12.5));
    let id = s.store.add(s.root.path(), &[]);
    let folder = s.store.get(id).folder;
    std::fs::write(folder.stems().join("old.flac"), "").unwrap();
    std::fs::write(folder.stem(StemKind::Vocals), "").unwrap();
    std::fs::write(folder.chords(), "[]").unwrap();
    std::fs::write(folder.lyrics_original(), "{}").unwrap();

    s.queue.separate(id, STANDARD);
    let snapshot = until(&s.queue, |q| q.is_idle() && q.chords_version > 0).await;

    let song = s.store.get(id);
    assert_eq!(song.state, SeparationState::Separated);
    assert_eq!(song.preset, Some(STANDARD));
    let mut expected = STANDARD.final_stems();
    expected.sort_by_key(|kind| kind.sort_index());
    assert_eq!(song.stems, expected);
    assert_eq!(s.store.seconds.lock().unwrap()[&id], 12.5);
    assert_eq!(s.engine.installs.load(Ordering::SeqCst), 1, "the engine is prepared first");
    assert!(!folder.stems().join("old.flac").exists(), "files of an older preset go");
    assert!(folder.stem(StemKind::Vocals).exists());
    assert!(!folder.chords().exists() && !folder.lyrics_original().exists(), "new tracks, new chords and lyrics");
    assert_eq!((snapshot.chords_version, snapshot.lyrics_version), (1, 1));
    assert_eq!(snapshot.progress.label, "Done");

    let job = &s.engine.runs(WorkerScript::Separation)[0];
    assert_eq!(job["input"], folder.original("mp3").to_string_lossy().as_ref());
    assert_eq!(job["modelDir"], "/models");
}

#[tokio::test]
async fn separates_one_song_at_a_time_in_order() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, Behavior::Hang);
    s.engine.then(WorkerScript::Separation, separation_lines(STANDARD, 1.0));
    let first = s.store.add(s.root.path(), &[]);
    let second = s.store.add(s.root.path(), &[]);

    s.queue.separate(first, STANDARD);
    s.queue.separate(second, STANDARD);
    s.queue.separate(second, STANDARD); // twice: queued once
    let snapshot = until(&s.queue, |q| q.current == Some(first) && q.waiting == [second]).await;
    assert!(snapshot.is_busy(first) && snapshot.is_busy(second));
    assert_eq!(s.store.get(first).state, SeparationState::Separating);
    assert_eq!(s.store.get(second).state, SeparationState::Queued);

    s.queue.cancel(first);
    until(&s.queue, |q| q.is_idle() && q.chords_version == 1).await;
    assert_eq!(s.store.get(first).state, SeparationState::NotSeparated, "a cancelled song goes back");
    assert_eq!(s.store.get(second).state, SeparationState::Separated);
    assert_eq!(s.engine.runs(WorkerScript::Separation).len(), 2);
}

#[tokio::test]
async fn cancelling_a_waiting_song_takes_it_out() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, Behavior::Hang);
    let running = s.store.add(s.root.path(), &[]);
    let waiting = s.store.add(s.root.path(), &[StemKind::Vocals, StemKind::Instrumental]);

    s.queue.separate(running, STANDARD);
    s.queue.separate(waiting, STANDARD);
    until(&s.queue, |q| q.waiting == [waiting]).await;
    s.queue.cancel(waiting);
    until(&s.queue, |q| q.waiting.is_empty()).await;
    assert_eq!(s.store.get(waiting).state, SeparationState::Separated, "it keeps its old tracks");
    s.queue.cancel(running);
    until(&s.queue, QueueSnapshot::is_idle).await;
    assert_eq!(s.engine.runs(WorkerScript::Separation).len(), 1);
}

#[tokio::test]
async fn a_failed_separation_says_why() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let stderr = "  50%|#####     | 5/10 [00:01<00:01]\nRuntimeError: CUDA out of memory".to_owned();
    s.engine.then(WorkerScript::Separation, Behavior::Run { lines: vec![], writes_output: false, code: 1, stderr });
    s.engine.then(
        WorkerScript::Separation,
        Behavior::Run {
            lines: vec![r#"{"event":"error","message":"The model m failed."}"#.to_owned()],
            writes_output: false,
            code: 1,
            stderr: String::new(),
        },
    );
    let crashed = s.store.add(s.root.path(), &[]);
    let said = s.store.add(s.root.path(), &[]);
    s.queue.separate(crashed, STANDARD);
    s.queue.separate(said, STANDARD);
    until(&s.queue, |q| q.is_idle() && s.engine.runs(WorkerScript::Separation).len() == 2).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(s.store.get(crashed).state, SeparationState::Failed);
    assert_eq!(s.store.errors.lock().unwrap()[&crashed], "RuntimeError: CUDA out of memory");
    assert_eq!(s.store.errors.lock().unwrap()[&said], "The model m failed.");
}

#[tokio::test]
async fn missing_tracks_are_a_failure() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, separation_lines(SeparationPreset::Fast, 1.0));
    let id = s.store.add(s.root.path(), &[]);
    s.queue.separate(id, SeparationPreset::Maximum);
    until(&s.queue, |q| q.is_idle() && q.current.is_none() && s.store.get(id).state == SeparationState::Failed).await;
}

#[tokio::test]
async fn chords_are_found_after_separating_when_asked() {
    let options = QueueOptions { finds_chords_after_separating: true, ..QueueOptions::default() };
    let s = setup(FakeEngine::ready(), options);
    s.engine.then(WorkerScript::Separation, separation_lines(STANDARD, 1.0));
    let id = s.store.add(s.root.path(), &[]);
    s.queue.separate(id, STANDARD);
    until(&s.queue, |q| q.is_idle() && q.chords_version == 2).await;
    let folder = s.store.get(id).folder;
    assert!(folder.chords().is_file());
    let job = &s.engine.runs(WorkerScript::Chords)[0];
    assert_eq!(job["output"], folder.chords().to_string_lossy().as_ref());
    let inputs: Vec<&str> = job["inputs"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert!(!inputs.is_empty());
    assert!(inputs.iter().all(|input| !input.contains("vocals") && !input.contains("drums")), "{inputs:?}");
}

#[tokio::test]
async fn the_tempo_is_found_after_every_separation_and_again_when_asked() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, separation_lines(STANDARD, 1.0));
    let id = s.store.add(s.root.path(), &[]);
    s.queue.separate(id, STANDARD);
    until(&s.queue, |q| q.is_idle() && q.tempo_version == 1).await;
    let song = s.store.get(id);
    assert!(song.folder.beats().is_file());
    let job = &s.engine.runs(WorkerScript::Tempo)[0];
    assert_eq!(job["output"], song.folder.beats().to_string_lossy().as_ref());
    assert_eq!(job["input"], song.folder.original(&song.source_extension).to_string_lossy().as_ref());
    assert_eq!(job["modelDir"], "/models");
    s.engine.then(
        WorkerScript::Tempo,
        Behavior::Run {
            lines: vec![r#"{"event":"error","message":"No beats."}"#.into()],
            writes_output: false,
            code: 1,
            stderr: String::new(),
        },
    );
    s.queue.find_tempo(id);
    let snapshot = until(&s.queue, |q| q.is_idle() && q.tempo_version == 2).await;
    assert_eq!(snapshot.tempo_errors[&id], "No beats.");
    assert_eq!(s.engine.runs(WorkerScript::Tempo).len(), 2);
}

#[tokio::test]
async fn analyses_wait_for_the_separations() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, Behavior::Hang);
    let separating = s.store.add(s.root.path(), &[]);
    let separated = s.store.add(s.root.path(), &[StemKind::Vocals, StemKind::Instrumental]);
    s.queue.separate(separating, STANDARD);
    until(&s.queue, |q| q.current == Some(separating)).await;
    s.engine.started.notified().await;
    s.queue.find_chords(separated);
    let snapshot = until(&s.queue, |q| q.is_finding_chords(separated)).await;
    assert!(!snapshot.is_running(Analysis::Chords, separated));
    assert!(s.engine.runs(WorkerScript::Chords).is_empty());
    s.queue.cancel(separating);
    until(&s.queue, |q| q.is_idle() && q.chords_version == 1).await;
    assert_eq!(s.engine.runs(WorkerScript::Chords).len(), 1);
    // The original mix when there is no harmonic track but the instrumental.
    assert!(s.store.get(separated).folder.chords().is_file());
}

#[tokio::test]
async fn chords_and_lyrics_need_a_separated_song() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let id = s.store.add(s.root.path(), &[]);
    s.queue.find_chords(id);
    s.queue.find_lyrics(id);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(s.queue.snapshot().is_idle());
    assert!(s.engine.runs.lock().unwrap().is_empty());
}

#[tokio::test]
async fn lyrics_need_a_vocals_track() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let id = s.store.add(s.root.path(), &[StemKind::Drums, StemKind::Bass]);
    s.queue.find_lyrics(id);
    let snapshot = until(&s.queue, |q| q.lyrics_errors.contains_key(&id)).await;
    assert_eq!(snapshot.lyrics_errors[&id], "This song has no vocals track.");
    assert_eq!(snapshot.lyrics_stage, "");
}

#[tokio::test]
async fn lyrics_are_heard_in_the_lead_vocals() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let id = s.store.add(s.root.path(), &[StemKind::LeadVocals, StemKind::BackingVocals, StemKind::Instrumental]);
    let folder = s.store.get(id).folder;
    std::fs::write(folder.lyrics_original(), "{}").unwrap();
    s.queue.find_lyrics(id);
    until(&s.queue, |q| q.is_idle() && q.lyrics_version == 1).await;
    let job = &s.engine.runs(WorkerScript::Lyrics)[0];
    assert_eq!(job["vocals"], folder.stem(StemKind::LeadVocals).to_string_lossy().as_ref());
    assert!(job.get("text").is_none(), "no text found online: transcribe");
    assert!(folder.lyrics().is_file());
    assert!(!folder.lyrics_original().exists(), "what was found is the original now");
    assert!(s.queue.snapshot().lyrics_errors.is_empty());
}

#[tokio::test]
async fn finding_chords_or_lyrics_says_how_far_it_is() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Chords, Behavior::PrintThenHang(vec![r#"{"event":"progress","fraction":0.4}"#.into()]));
    s.engine.then(
        WorkerScript::Lyrics,
        Behavior::PrintThenHang(vec![
            r#"{"event":"step","index":0,"count":1,"model":"align"}"#.into(),
            r#"{"event":"progress","fraction":0.25}"#.into(),
        ]),
    );
    let id = s.store.add(s.root.path(), &[StemKind::Vocals, StemKind::Instrumental]);
    s.queue.find_chords(id);
    let snapshot = until(&s.queue, |q| q.analysis_progress == Some(0.4)).await;
    assert!(snapshot.is_running(Analysis::Chords, id));
    s.queue.cancel(id);
    until(&s.queue, |q| q.is_idle() && q.analysis_progress.is_none()).await;
    s.queue.find_lyrics(id);
    let snapshot = until(&s.queue, |q| q.analysis_progress == Some(0.25)).await;
    assert_eq!(snapshot.lyrics_stage, "Lining the lyrics up with the vocals…");
    s.queue.cancel(id);
    let snapshot = until(&s.queue, |q| q.is_idle()).await;
    assert_eq!(snapshot.analysis_progress, None);
}

#[tokio::test]
async fn cancelling_an_analysis_stops_it() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Chords, Behavior::Hang);
    let id = s.store.add(s.root.path(), &[StemKind::Vocals, StemKind::Instrumental]);
    s.queue.find_chords(id);
    until(&s.queue, |q| q.is_running(Analysis::Chords, id)).await;
    s.queue.cancel(id);
    let snapshot = until(&s.queue, |q| q.is_idle()).await;
    assert!(snapshot.chord_errors.is_empty(), "a cancel is not an error");
}

#[tokio::test]
async fn a_song_deleted_while_separating_is_left_alone() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, Behavior::Hang);
    let id = s.store.add(s.root.path(), &[]);
    s.queue.separate(id, STANDARD);
    until(&s.queue, |q| q.current == Some(id)).await;
    s.store.delete(id);
    s.queue.cancel(id);
    until(&s.queue, QueueSnapshot::is_idle).await;
    assert!(s.store.song(id).is_none());
}

#[tokio::test]
async fn interrupted_songs_go_back_to_their_last_state() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let queued = s.store.add(s.root.path(), &[]);
    let separating = s.store.add(s.root.path(), &[StemKind::Vocals, StemKind::Instrumental]);
    let failed = s.store.add(s.root.path(), &[]);
    s.store.set_raw_state(queued, SeparationState::Queued);
    s.store.set_raw_state(separating, SeparationState::Separating);
    s.store.set_raw_state(failed, SeparationState::Failed);
    s.queue.reset_interrupted();
    s.queue.find_chords(Uuid::new_v4()); // a round trip: the order before it is done
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(s.store.get(queued).state, SeparationState::NotSeparated);
    assert_eq!(s.store.get(separating).state, SeparationState::Separated);
    assert_eq!(s.store.get(failed).state, SeparationState::Failed);
}

#[tokio::test]
async fn dropping_the_last_handle_stops_the_running_job() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then(WorkerScript::Separation, Behavior::Hang);
    let id = s.store.add(s.root.path(), &[]);
    s.queue.separate(id, STANDARD);
    until(&s.queue, |q| q.current == Some(id)).await;
    s.engine.started.notified().await;
    drop(s.queue);
    let store = Arc::clone(&s.store);
    tokio::time::timeout(Duration::from_secs(5), async move {
        while store.get(id).state == SeparationState::Separating {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the job stops");
    assert_eq!(s.store.get(id).state, SeparationState::NotSeparated);
}

const WITH_GUITAR: [StemKind; 3] = [StemKind::Vocals, StemKind::Guitar, StemKind::Other];

#[tokio::test]
async fn splitting_the_guitars_puts_the_parts_in_place_of_the_track() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then_guitars([-20.0, -24.0, -22.0, -25.0]);
    let id = s.store.add(s.root.path(), &WITH_GUITAR);
    s.queue.split_guitars(id);
    let snapshot = until(&s.queue, |q| q.guitars_version == 1 && q.is_idle()).await;
    assert!(!snapshot.is_splitting_guitars(id) && snapshot.single_guitars.is_empty());
    assert_eq!(s.store.get(id).state, SeparationState::Separated, "the song can be played all along");
    assert_eq!(s.store.get(id).stems[2..], GuitarSplit::PARTS);
    let folder = s.store.get(id).folder;
    let job = &s.engine.runs(WorkerScript::Separation)[0];
    assert_eq!(job["input"], folder.stem(StemKind::Guitar).to_string_lossy().as_ref());
    assert_eq!(job["steps"][0]["model"], GuitarSplit::MODEL);
}

#[tokio::test]
async fn one_sort_of_guitar_keeps_the_track_and_says_so() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    s.engine.then_guitars([-20.0, -20.5, -70.0, -40.0]);
    let id = s.store.add(s.root.path(), &WITH_GUITAR);
    s.queue.split_guitars(id);
    let snapshot = until(&s.queue, |q| q.guitars_version == 1).await;
    assert_eq!(snapshot.single_guitars[&id], Some(StemKind::AcousticGuitar));
    assert_eq!(s.store.get(id).stems, WITH_GUITAR);
}

#[tokio::test]
async fn a_failed_split_says_why_and_a_cancelled_one_nothing() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let id = s.store.add(s.root.path(), &WITH_GUITAR);
    // Levels left by an older split don't make a failed one look done.
    std::fs::write(s.store.get(id).folder.guitar_split(), r#"{"loudest":{}}"#).unwrap();
    s.engine.then(
        WorkerScript::Separation,
        Behavior::Run { lines: vec![], writes_output: false, code: 1, stderr: "OSError: no network".to_owned() },
    );
    s.queue.split_guitars(id);
    let snapshot = until(&s.queue, |q| q.guitar_errors.contains_key(&id)).await;
    assert!(snapshot.guitar_errors[&id].contains("no network"));
    assert_eq!(s.store.get(id).stems, WITH_GUITAR);

    let line = r#"{"event":"downloading","model":"m"}"#.to_owned();
    s.engine.then(WorkerScript::Separation, Behavior::PrintThenHang(vec![line]));
    s.queue.split_guitars(id);
    let snapshot = until(&s.queue, |q| q.guitar_stage == "Downloading the model…").await;
    assert!(snapshot.is_splitting_guitars(id) && snapshot.guitar_errors.is_empty(), "trying again clears the error");
    s.queue.cancel_guitars(id);
    let snapshot = until(&s.queue, QueueSnapshot::is_idle).await;
    assert!(snapshot.guitar_errors.is_empty() && snapshot.guitar_stage.is_empty());
    assert_eq!(s.store.get(id).stems, WITH_GUITAR);
}

#[tokio::test]
async fn only_a_guitar_track_is_split_and_a_new_separation_forgets_the_split() {
    let s = setup(FakeEngine::ready(), QueueOptions::default());
    let without = s.store.add(s.root.path(), &[StemKind::Vocals, StemKind::Other]);
    s.queue.split_guitars(without);
    s.engine.then(WorkerScript::Separation, separation_lines(STANDARD, 1.0));
    let id = s.store.add(s.root.path(), &WITH_GUITAR);
    let folder = s.store.get(id).folder;
    std::fs::write(folder.guitar_split(), r#"{"loudest":{}}"#).unwrap();
    std::fs::write(folder.stem(StemKind::AcousticGuitar), "").unwrap();
    s.queue.separate(id, STANDARD);
    until(&s.queue, |q| q.is_idle() && q.chords_version > 0).await;
    assert_eq!(s.engine.runs(WorkerScript::Separation).len(), 1, "no split without a guitar track");
    assert!(!folder.guitar_split().exists() && !folder.stem(StemKind::AcousticGuitar).exists());
}
