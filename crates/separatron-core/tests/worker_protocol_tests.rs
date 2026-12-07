use separatron_core::*;
use std::path::Path;
use uuid::Uuid;

#[test]
fn parses_events() {
    assert_eq!(
        WorkerEvent::parse(r#"{"event":"step","index":1,"count":4,"model":"m.ckpt"}"#),
        Some(WorkerEvent::Step { index: 1, count: 4, model: "m.ckpt".into(), on_cpu: false })
    );
    assert_eq!(
        WorkerEvent::parse(r#"{"event":"step","index":1,"count":4,"model":"m.ckpt","device":"cpu"}"#),
        Some(WorkerEvent::Step { index: 1, count: 4, model: "m.ckpt".into(), on_cpu: true })
    );
    assert_eq!(WorkerEvent::parse(r#"{"event":"progress","fraction":1.7}"#), Some(WorkerEvent::Progress(1.0)));
    assert_eq!(
        WorkerEvent::parse(r#"{"event":"stem","kind":"kick","path":"/s/kick.flac"}"#),
        Some(WorkerEvent::Stem { kind: StemKind::Kick, path: "/s/kick.flac".into() })
    );
    assert_eq!(WorkerEvent::parse(r#"{"event":"done","seconds":12.5}"#), Some(WorkerEvent::Done { seconds: 12.5 }));
    assert_eq!(
        WorkerEvent::parse(r#"{"event":"error","message":"boom"}"#),
        Some(WorkerEvent::Failed { message: "boom".into() })
    );
}

#[test]
fn ignores_noise() {
    assert_eq!(WorkerEvent::parse("INFO loading model"), None);
    assert_eq!(WorkerEvent::parse(r#"{"event":"stem","kind":"banjo","path":"/x"}"#), None);
    assert_eq!(WorkerEvent::parse("{not json"), None);
}

#[test]
fn job_lists_every_step_and_keeps_final_stems() {
    let folder = SongFolder::new(Path::new("/lib"), Uuid::new_v4());
    let job = WorkerJob::new(Path::new("/lib/a.mp3"), &folder, Path::new("/models"), SeparationPreset::Maximum);
    assert_eq!(job.steps.len(), 4);
    assert_eq!(job.steps[0].input, None);
    assert_eq!(job.steps[3].input.as_deref(), Some("drums"));
    assert_eq!(job.steps[3].stems["hh"], "hihat");
    assert_eq!(job.keep.len(), 12);
    assert_eq!(Path::new(&job.stems_dir), folder.stems());
    let json = serde_json::to_string(&job).unwrap();
    // The keys the Python worker reads.
    for key in ["\"workDir\"", "\"stemsDir\"", "\"modelDir\"", "\"keep\"", "\"steps\""] {
        assert!(json.contains(key), "{key} missing");
    }
    assert_eq!(serde_json::from_str::<WorkerJob>(&json).unwrap(), job);
}

#[test]
fn progress_covers_all_steps() {
    let mut progress = SeparationProgress::default();
    let preset = SeparationPreset::Maximum;
    progress.apply(&WorkerEvent::Step { index: 2, count: 4, model: String::new(), on_cpu: false }, preset);
    progress.apply(&WorkerEvent::Progress(0.5), preset);
    assert_eq!(progress.fraction(), 0.625);
    assert_eq!(progress.label, "Step 3 of 4: instruments");
    progress.apply(&WorkerEvent::Done { seconds: 1.0 }, preset);
    assert_eq!(progress.fraction(), 1.0);
}

#[test]
fn failure_keeps_the_cause_without_progress_bars() {
    let tail = "100%|██████████| 120/120 [05:20<00:00,  2.42s/it]
  0%|          | 0/42 [00:00<?, ?it/s]validateComputeFunctionArguments:1043: failed assertion `missing Buffer binding'
/x/resource_tracker.py:254: UserWarning: resource_tracker: There appear to be 1 leaked semaphore objects
  warnings.warn('resource_tracker: There appear to be %d '";
    assert_eq!(
        WorkerFailure::readable(tail),
        "validateComputeFunctionArguments:1043: failed assertion `missing Buffer binding'"
    );
    assert_eq!(
        WorkerFailure::readable(" 12%|█   | 5/40 [00:01<00:07,  4.1it/s]\r"),
        "The separation engine stopped without a message."
    );
}

#[test]
fn cpu_retry_says_why() {
    let mut progress = SeparationProgress::default();
    progress
        .apply(&WorkerEvent::Step { index: 0, count: 1, model: String::new(), on_cpu: true }, SeparationPreset::Fast);
    assert_eq!(progress.label, "Step 1 of 1: 6 tracks, on the CPU because the GPU failed (slower)");
}
