//! The engine runtime without Python: its checks, FFmpeg, and the workers' scripts.

use separatron_engine::{EngineError, EnginePaths, EngineRuntime, EngineStatus, Target, WorkerScript};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

fn runtime(root: &std::path::Path, worker_dir: PathBuf) -> EngineRuntime {
    let paths = EnginePaths::new(Target::current(), root.join("runtime"), root.join("models"));
    EngineRuntime::new(paths, worker_dir)
}

#[tokio::test]
async fn an_empty_runtime_is_missing() {
    let root = tempfile::tempdir().unwrap();
    let engine = runtime(root.path(), root.path().to_path_buf());
    assert_eq!(engine.status(), EngineStatus::Unknown);
    assert!(!engine.looks_installed());
    assert!(!engine.check(&CancellationToken::new()).await.unwrap());
    assert_eq!(engine.status(), EngineStatus::Missing);
}

#[tokio::test]
async fn installing_without_uv_says_how_to_get_it() {
    let root = tempfile::tempdir().unwrap();
    let engine = runtime(root.path(), root.path().to_path_buf()).with_uv(None);
    let error = engine.ensure_ready(&CancellationToken::new()).await.unwrap_err();
    assert!(matches!(error, EngineError::ToolMissing { tool: "uv", .. }));
    assert!(matches!(engine.status(), EngineStatus::Failed(_)));
}

#[tokio::test]
async fn a_missing_script_is_an_error() {
    let root = tempfile::tempdir().unwrap();
    let engine = runtime(root.path(), root.path().join("nowhere"));
    let result = engine.run_script(WorkerScript::Chords, Vec::new(), |_| {}, &CancellationToken::new()).await;
    assert!(matches!(result, Err(EngineError::WorkerMissing(path)) if path.ends_with("separatron_chords.py")));
}

#[tokio::test]
async fn the_downloader_is_installed_with_uv() {
    let root = tempfile::tempdir().unwrap();
    let engine = runtime(root.path(), root.path().to_path_buf()).with_uv(None);
    let cancel = CancellationToken::new();
    assert_eq!(engine.downloader_version(&cancel).await, None);
    assert_eq!(engine.downloader_updated(), None);
    let error = engine.ensure_downloader(&cancel).await.unwrap_err();
    assert!(matches!(error, EngineError::ToolMissing { tool: "uv", .. }));
}

#[test]
fn the_workers_are_found_in_the_repository() {
    let folder = separatron_engine::runtime::locate_worker_dir();
    for script in [
        WorkerScript::Separation,
        WorkerScript::Chords,
        WorkerScript::Lyrics,
        WorkerScript::Tempo,
        WorkerScript::Download,
    ] {
        assert!(folder.join(script.file_name()).is_file(), "{}", script.file_name());
    }
}

#[test]
fn the_environment_puts_the_venv_first() {
    let root = tempfile::tempdir().unwrap();
    let engine = runtime(root.path(), root.path().to_path_buf());
    let environment = engine.environment();
    let path = &environment.iter().find(|(key, _)| key == "PATH").unwrap().1;
    let first = std::env::split_paths(path).next().unwrap();
    assert_eq!(first, engine.paths().venv_bin());
    assert!(environment.iter().any(|(key, value)| key == "PYTHONUNBUFFERED" && value == "1"));
    assert!(
        environment
            .iter()
            .any(|(key, value)| key == "UV_PYTHON_INSTALL_DIR" && *value == engine.paths().python_install_dir())
    );
}

#[cfg(unix)]
#[test]
fn ffmpeg_is_linked_from_imageio_ffmpeg() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let engine = runtime(root.path(), root.path().to_path_buf());
    assert!(!engine.link_ffmpeg());
    let binaries = engine.paths().venv().join("lib/python3.12/site-packages/imageio_ffmpeg/binaries");
    std::fs::create_dir_all(&binaries).unwrap();
    std::fs::create_dir_all(engine.paths().venv_bin()).unwrap();
    let binary = binaries.join("ffmpeg-linux-x86_64-v7.0.2");
    std::fs::write(&binary, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(binaries.join("README.md"), "").unwrap();
    assert!(engine.link_ffmpeg());
    assert_eq!(std::fs::read_link(engine.paths().ffmpeg()).unwrap(), binary);
    // Again: the old link is replaced.
    assert!(engine.link_ffmpeg());
}
