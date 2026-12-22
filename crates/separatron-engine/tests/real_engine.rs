//! The real engine: installs Python and the packages with uv (a few GB), then
//! separates a song with the Fast preset, and splits its guitar track. Ignored by `cargo test`; run it with
//!
//!   SEPARATRON_TEST_RUNTIME=/tmp/sep-runtime [SEPARATRON_TEST_AUDIO=song.mp3] \
//!     cargo test -p separatron-engine --test real_engine -- --ignored --nocapture
//!
//! With SEPARATRON_TEST_YOUTUBE=<song link>, it also installs yt-dlp and downloads that song.

use separatron_core::{GuitarSplit, SeparationPreset, SongFolder, WorkerEvent, WorkerJob};
use separatron_engine::{EnginePaths, EngineRuntime, EngineStatus, Target};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[tokio::test]
#[ignore = "downloads Python, PyTorch, and a model"]
async fn installs_the_engine_and_separates_a_song() {
    let root = PathBuf::from(std::env::var_os("SEPARATRON_TEST_RUNTIME").expect("SEPARATRON_TEST_RUNTIME"));
    let paths = EnginePaths::new(Target::current(), root.join("runtime"), root.join("models"));
    let engine = EngineRuntime::new(paths, separatron_engine::runtime::locate_worker_dir());
    println!("NVIDIA: {}, plan: {:?}", engine.has_nvidia_gpu(), engine.install_plan());
    let cancel = CancellationToken::new();
    if let Err(error) = engine.ensure_ready(&cancel).await {
        panic!("{error}");
    }
    assert_eq!(engine.status(), EngineStatus::Ready);

    if let Ok(link) = std::env::var("SEPARATRON_TEST_YOUTUBE") {
        let url = separatron_core::MediaLink::youtube(&link).expect("a YouTube song link");
        if let Err(error) = engine.ensure_downloader(&cancel).await {
            panic!("{error}");
        }
        println!("yt-dlp {:?}", engine.downloader_version(&cancel).await);
        let out = root.join("download");
        let _ = std::fs::remove_dir_all(&out);
        let job = separatron_core::DownloadJob::new(&url, &out, separatron_core::CookieBrowser::None);
        let mut done = None;
        let output = engine
            .run_download(
                &job,
                |event| {
                    println!("{event:?}");
                    if let separatron_core::DownloadEvent::Done { path } = event {
                        done = Some(PathBuf::from(path));
                    }
                },
                &cancel,
            )
            .await
            .unwrap();
        assert!(output.success(), "{}", output.error_tail);
        assert!(done.is_some_and(|path| path.is_file()));
    }

    let Some(audio) = std::env::var_os("SEPARATRON_TEST_AUDIO").map(PathBuf::from) else { return };
    let extension = audio.extension().unwrap().to_string_lossy().into_owned();
    let folder = SongFolder::new(&root.join("library"), uuid::Uuid::new_v4());
    std::fs::create_dir_all(&folder.path).unwrap();
    std::fs::copy(&audio, folder.original(&extension)).unwrap();
    let preset = SeparationPreset::Fast;
    let job = WorkerJob::new(&folder.original(&extension), &folder, &engine.paths().models, preset);
    let mut stems = Vec::new();
    let output = engine
        .run_worker(
            &job,
            |event| {
                println!("{event:?}");
                if let WorkerEvent::Stem { kind, .. } = event {
                    stems.push(kind);
                }
            },
            &cancel,
        )
        .await
        .unwrap();
    assert!(output.success(), "{}", output.error_tail);
    for kind in preset.final_stems() {
        assert!(stems.contains(&kind) && folder.stem(kind).is_file(), "{kind:?}");
    }

    // Then its guitar track, with the real model (106 MB): the parts, and the levels written last.
    let job = WorkerJob::guitars(&folder, &engine.paths().models);
    let output = engine.run_worker(&job, |event| println!("{event:?}"), &cancel).await.unwrap();
    assert!(output.success(), "{}", output.error_tail);
    let split = GuitarSplit::saved(&folder).expect("the parts and their levels");
    println!("{split:?}");
}
