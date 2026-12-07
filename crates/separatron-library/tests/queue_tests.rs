//! The engine's queue with the real library behind it: what a separation saves.

use separatron_core::{SeparationPreset, SeparationState, StemKind, WorkerEvent, WorkerJob};
use separatron_engine::{Engine, EngineError, ProcessOutput, QueueOptions, WorkerScript, start_queue};
use separatron_library::{Library, Song};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Makes every track the job keeps, at once.
struct InstantEngine;

impl Engine for InstantEngine {
    fn is_ready(&self) -> bool {
        true
    }

    async fn ensure_ready(&self, _cancel: &CancellationToken) -> Result<(), EngineError> {
        Ok(())
    }

    async fn run_script(
        &self,
        script: WorkerScript,
        input: Vec<u8>,
        mut on_event: impl FnMut(WorkerEvent) + Send,
        _cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        assert_eq!(script, WorkerScript::Separation);
        let job: WorkerJob = serde_json::from_slice(&input).unwrap();
        for kind in job.keep.iter().filter_map(|raw| StemKind::from_raw(raw)) {
            on_event(WorkerEvent::Stem { kind, path: "x".to_owned() });
        }
        on_event(WorkerEvent::Done { seconds: 7.5 });
        Ok(ProcessOutput { code: Some(0), error_tail: String::new() })
    }

    fn models_dir(&self) -> PathBuf {
        PathBuf::from("models")
    }
}

#[tokio::test]
async fn a_separation_saves_its_tracks_and_state_in_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let library = Arc::new(Library::open_in_memory(dir.path()).unwrap());
    let mut song = Song::new("Take Five");
    song.source_extension = "mp3".to_owned();
    library.add_song(&song).unwrap();
    // Left queued by a crash: goes back to not separated.
    library.set_state(song.id, SeparationState::Queued, None).unwrap();

    let queue = start_queue(Arc::new(InstantEngine), Arc::clone(&library), QueueOptions::default());
    queue.reset_interrupted();
    queue.separate(song.id, SeparationPreset::Fast);
    let mut snapshot = queue.subscribe();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if library.song(song.id).unwrap().unwrap().state == SeparationState::Separated {
                break;
            }
            let _ = snapshot.changed().await;
        }
    })
    .await
    .expect("the separation ends");

    let saved = library.song(song.id).unwrap().unwrap();
    assert_eq!(saved.preset, Some(SeparationPreset::Fast));
    assert_eq!(saved.processing_seconds, Some(7.5));
    assert_eq!(saved.last_error, None);
    let kinds: Vec<StemKind> = library.stems(song.id).unwrap().iter().filter_map(|stem| stem.kind()).collect();
    let mut expected = SeparationPreset::Fast.final_stems();
    expected.sort_by_key(|kind| kind.sort_index());
    assert_eq!(kinds, expected);
}
