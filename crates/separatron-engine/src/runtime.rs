//! The Python runtime that runs the models, port of the Swift app's `EngineRuntime`.
//!
//! uv installs Python 3.12 and the workers' packages into the runtime folder
//! (`paths.rs`); FFmpeg comes with them (imageio-ffmpeg). Nothing else needs to be
//! installed first but uv, which the installers put next to the app.

use crate::install::{CHECK_IMPORTS, InstallPlan, NvidiaGpu};
use crate::paths::{EnginePaths, Platform, Target, is_executable};
use crate::process::{self, Command, ProcessOutput, RunError};
use separatron_core::{ChordJob, DownloadEvent, DownloadJob, DownloaderUpdates, LyricsJob, WorkerEvent, WorkerJob};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// Where the engine is, for Settings and the progress of a first separation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineStatus {
    Unknown,
    Checking,
    Missing,
    Installing,
    Ready,
    Failed(String),
}

impl EngineStatus {
    pub fn display_name(&self) -> &'static str {
        match self {
            EngineStatus::Unknown | EngineStatus::Checking => "Checking…",
            EngineStatus::Missing => "Not Installed",
            EngineStatus::Installing => "Installing…",
            EngineStatus::Ready => "Ready",
            EngineStatus::Failed(_) => "Error",
        }
    }
}

#[derive(Debug)]
pub enum EngineError {
    ToolMissing {
        tool: &'static str,
        install: &'static str,
    },
    InstallFailed(String),
    /// The script is not with the app.
    WorkerMissing(PathBuf),
    Run(RunError),
    /// What a worker said went wrong, ready to show.
    Worker(String),
    Cancelled,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::ToolMissing { tool, install } => {
                write!(f, "{tool} can’t be found. Install it with: {install}")
            }
            EngineError::InstallFailed(detail) => write!(f, "The engine installation failed.\n{detail}"),
            EngineError::WorkerMissing(path) => {
                write!(f, "The separation script is missing from the app ({}). Install the app again.", path.display())
            }
            EngineError::Run(error) => write!(f, "{error}"),
            EngineError::Worker(message) => write!(f, "{message}"),
            EngineError::Cancelled => write!(f, "Cancelled"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<RunError> for EngineError {
    fn from(error: RunError) -> Self {
        match error {
            RunError::Cancelled => EngineError::Cancelled,
            other => EngineError::Run(other),
        }
    }
}

/// The Python workers, in `worker/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerScript {
    /// `separatron_worker.py`: separates a song (`WorkerJob`).
    Separation,
    /// `separatron_chords.py`: finds the chords (`ChordJob`).
    Chords,
    /// `separatron_lyrics.py`: finds and times the lyrics (`LyricsJob`).
    Lyrics,
    /// `separatron_beats.py`: finds the beats and the tempo (`TempoJob`).
    Tempo,
    /// `separatron_download.py`: downloads a song from YouTube (`DownloadJob`).
    Download,
}

impl WorkerScript {
    pub fn file_name(self) -> &'static str {
        match self {
            WorkerScript::Separation => "separatron_worker.py",
            WorkerScript::Chords => "separatron_chords.py",
            WorkerScript::Lyrics => "separatron_lyrics.py",
            WorkerScript::Tempo => "separatron_beats.py",
            WorkerScript::Download => "separatron_download.py",
        }
    }
}

/// The installer to suggest when uv is missing.
fn uv_install_hint(target: Target) -> &'static str {
    match target.platform {
        Platform::Windows => "winget install --id=astral-sh.uv -e",
        Platform::MacOs => "brew install uv",
        Platform::Linux => "curl -LsSf https://astral.sh/uv/install.sh | sh",
    }
}

pub struct EngineRuntime {
    paths: EnginePaths,
    worker_dir: PathBuf,
    uv: Option<PathBuf>,
    /// `nvidia-smi`, when an NVIDIA driver is installed.
    nvidia_smi: Option<PathBuf>,
    status: watch::Sender<EngineStatus>,
    /// One check or install at a time.
    busy: tokio::sync::Mutex<()>,
}

impl EngineRuntime {
    /// The engine in the app's data folder, with the workers found next to the app.
    pub fn standard() -> Self {
        Self::new(EnginePaths::standard(), locate_worker_dir())
    }

    pub fn new(paths: EnginePaths, worker_dir: PathBuf) -> Self {
        let uv = find_program(paths.target, "uv", &extra_uv_folders());
        let nvidia_smi = find_program(paths.target, "nvidia-smi", &nvidia_folders());
        Self {
            paths,
            worker_dir,
            uv,
            nvidia_smi,
            status: watch::Sender::new(EngineStatus::Unknown),
            busy: tokio::sync::Mutex::new(()),
        }
    }

    /// Uses this uv instead of the one found.
    pub fn with_uv(mut self, uv: Option<PathBuf>) -> Self {
        self.uv = uv;
        self
    }

    pub fn paths(&self) -> &EnginePaths {
        &self.paths
    }

    pub fn worker_dir(&self) -> &Path {
        &self.worker_dir
    }

    pub fn status(&self) -> EngineStatus {
        self.status.borrow().clone()
    }

    /// Follows the status, for the UI.
    pub fn subscribe(&self) -> watch::Receiver<EngineStatus> {
        self.status.subscribe()
    }

    /// True when an NVIDIA driver was found: the models run on CUDA.
    pub fn has_nvidia_gpu(&self) -> bool {
        self.nvidia_smi.is_some()
    }

    /// The NVIDIA card, as `nvidia-smi` describes it. `None` without a driver or an answer.
    pub fn nvidia_gpu(&self) -> Option<NvidiaGpu> {
        let nvidia_smi = self.nvidia_smi.as_ref()?;
        let mut command = std::process::Command::new(nvidia_smi);
        command.args(NvidiaGpu::query_arguments()).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let output = command.output().ok()?;
        NvidiaGpu::parse(&String::from_utf8_lossy(&output.stdout))
    }

    /// True when the Python environment exists. A quick look, not a full check.
    pub fn looks_installed(&self) -> bool {
        is_executable(&self.paths.python())
    }

    /// The packages this computer gets.
    pub fn install_plan(&self) -> InstallPlan {
        let gpu = self.nvidia_gpu();
        InstallPlan::new(self.paths.target, self.has_nvidia_gpu())
            .for_gpu(self.paths.target, gpu)
            .with_local_wheels(self.paths.target, &self.worker_dir.join("wheels"))
    }

    /// The venv's programs first (python, ffmpeg), then the system's.
    pub fn environment(&self) -> Vec<(OsString, OsString)> {
        let mut path = OsString::from(self.paths.venv_bin());
        if let Some(system) = std::env::var_os("PATH").filter(|value| !value.is_empty()) {
            path.push(self.paths.target.path_separator());
            path.push(system);
        }
        vec![
            ("PATH".into(), path),
            ("PYTHONUNBUFFERED".into(), "1".into()),
            ("PYTHONIOENCODING".into(), "utf-8".into()),
            ("PYTHONUTF8".into(), "1".into()),
            ("UV_PYTHON_INSTALL_DIR".into(), self.paths.python_install_dir().into()),
            ("UV_CACHE_DIR".into(), self.paths.uv_cache().into()),
        ]
    }

    fn command(&self, program: impl Into<PathBuf>) -> Command {
        let mut command = Command::new(program);
        command.environment = self.environment();
        command
    }

    /// Checks the runtime, installs it when missing. Quick once it is ready.
    pub async fn ensure_ready(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        let _busy = self.busy.lock().await;
        if self.status() == EngineStatus::Ready {
            return Ok(());
        }
        if self.check_now(cancel).await? {
            return Ok(());
        }
        self.install_now(cancel).await
    }

    /// True when Python, the workers' packages, and FFmpeg are all there.
    pub async fn check(&self, cancel: &CancellationToken) -> Result<bool, EngineError> {
        let _busy = self.busy.lock().await;
        self.check_now(cancel).await
    }

    async fn check_now(&self, cancel: &CancellationToken) -> Result<bool, EngineError> {
        self.status.send_replace(EngineStatus::Checking);
        if !is_executable(&self.paths.python()) || !is_executable(&self.paths.ffmpeg()) {
            self.status.send_replace(EngineStatus::Missing);
            return Ok(false);
        }
        let command = self.command(self.paths.python()).args(["-c", CHECK_IMPORTS]);
        match process::run(&command, |_| {}, cancel).await {
            Ok(output) => {
                let ready = output.success();
                self.status.send_replace(if ready { EngineStatus::Ready } else { EngineStatus::Missing });
                Ok(ready)
            }
            Err(RunError::Cancelled) => {
                self.status.send_replace(EngineStatus::Unknown);
                Err(EngineError::Cancelled)
            }
            Err(_) => {
                self.status.send_replace(EngineStatus::Missing);
                Ok(false)
            }
        }
    }

    /// Creates the Python environment with uv and installs the packages (a few GB with CUDA).
    /// An existing environment first only gets what it lacks.
    pub async fn install(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        let _busy = self.busy.lock().await;
        self.install_now(cancel).await
    }

    async fn install_now(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        self.status.send_replace(EngineStatus::Installing);
        let result = self.install_steps(cancel).await;
        match &result {
            Ok(()) => {}
            Err(EngineError::Cancelled) => {
                self.status.send_replace(EngineStatus::Missing);
            }
            Err(error) => {
                self.status.send_replace(EngineStatus::Failed(error.to_string()));
            }
        }
        result
    }

    async fn install_steps(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        let target = self.paths.target;
        let Some(uv) = self.uv.clone() else {
            return Err(EngineError::ToolMissing { tool: "uv", install: uv_install_hint(target) });
        };
        let plan = self.install_plan();
        std::fs::create_dir_all(&self.paths.runtime).map_err(|error| EngineError::InstallFailed(error.to_string()))?;
        std::fs::write(self.paths.overrides_file(), plan.overrides_text())
            .map_err(|error| EngineError::InstallFailed(error.to_string()))?;
        let add = plan.install_arguments(&self.paths.python(), &self.paths.overrides_file());
        let backend = plan.torch_backend.unwrap_or("none");
        // A venv made before this file was written got uv's choice, or none on a Mac.
        let default_backend = InstallPlan::new(target, false).torch_backend.unwrap_or("none");
        let installed_backend = std::fs::read_to_string(self.paths.torch_backend_file())
            .map(|text| text.trim().to_owned())
            .unwrap_or_else(|_| default_backend.to_owned());

        if is_executable(&self.paths.python()) && installed_backend == backend {
            let output = process::run(&self.command(&uv).args(&add), |_| {}, cancel).await?;
            if output.success() && self.link_ffmpeg() && self.check_now(cancel).await? {
                return Ok(());
            }
            self.status.send_replace(EngineStatus::Installing);
        }

        // Python first. uv then makes its minor version link, which fails on Windows in a
        // process with RedirectionGuard on (see `venv_arguments`) once Python is in place:
        // the venv doesn't need the link, so it goes.
        let output =
            process::run(&self.command(&uv).args(InstallPlan::python_install_arguments()), |_| {}, cancel).await?;
        let Some(python) = self.paths.installed_python() else {
            return Err(EngineError::InstallFailed(last_chars(&output.error_tail, 600)));
        };
        self.paths.remove_minor_version_links();
        let venv = self.paths.venv();
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(venv)).await;
        for arguments in [InstallPlan::venv_arguments(&self.paths.venv(), &python), add] {
            let output = process::run(&self.command(&uv).args(&arguments), |_| {}, cancel).await?;
            if !output.success() {
                return Err(EngineError::InstallFailed(last_chars(&output.error_tail, 600)));
            }
        }
        if !self.link_ffmpeg() {
            return Err(EngineError::InstallFailed("FFmpeg can’t be found in the engine.".to_owned()));
        }
        if !self.check_now(cancel).await? {
            return Err(EngineError::InstallFailed("audio-separator doesn’t load.".to_owned()));
        }
        let _ = std::fs::write(self.paths.torch_backend_file(), backend);
        Ok(())
    }

    /// Puts the FFmpeg of imageio-ffmpeg in the venv's programs, where every library
    /// of the engine looks for it (on `PATH`): a link, or a copy on Windows. False when it is missing.
    pub fn link_ffmpeg(&self) -> bool {
        let binary = self
            .paths
            .site_packages()
            .into_iter()
            .map(|folder| folder.join("imageio_ffmpeg").join("binaries"))
            .flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
            .map(|entry| entry.path())
            .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("ffmpeg-")))
            .find(|path| is_executable(path));
        let Some(binary) = binary else { return false };
        let ffmpeg = self.paths.ffmpeg();
        let _ = std::fs::remove_file(&ffmpeg);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&binary, &ffmpeg).is_ok()
        }
        #[cfg(not(unix))]
        {
            // Links need a privilege on Windows: a hard link, else a copy.
            std::fs::hard_link(&binary, &ffmpeg).is_ok() || std::fs::copy(&binary, &ffmpeg).is_ok()
        }
    }

    /// The yt-dlp version installed, or `None` when yt-dlp or Deno is missing.
    pub async fn downloader_version(&self, cancel: &CancellationToken) -> Option<String> {
        if !is_executable(&self.paths.python()) {
            return None;
        }
        let mut version = None;
        let command = self.command(self.paths.python()).args(["-c", DOWNLOADER_CHECK]);
        let output = process::run(
            &command,
            |line| {
                if !line.trim().is_empty() {
                    version = Some(line.trim().to_owned());
                }
            },
            cancel,
        )
        .await
        .ok()?;
        if output.success() { version } else { None }
    }

    /// When yt-dlp was last updated, in seconds since 1970.
    pub fn downloader_updated(&self) -> Option<f64> {
        std::fs::read_to_string(self.paths.runtime.join(DOWNLOADER_UPDATED_FILE)).ok()?.trim().parse().ok()
    }

    /// Installs yt-dlp when it is missing, else updates it once a day. An update that fails keeps
    /// the version there.
    pub async fn ensure_downloader(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        let _busy = self.busy.lock().await;
        if self.downloader_version(cancel).await.is_none() {
            return self.update_downloader_locked(cancel).await;
        }
        if DownloaderUpdates::is_due(self.downloader_updated(), now()) {
            match self.update_downloader_locked(cancel).await {
                Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
                _ => return Ok(()),
            }
        }
        Ok(())
    }

    /// Installs or updates yt-dlp and Deno to their latest release (YouTube changes often).
    pub async fn update_downloader(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        let _busy = self.busy.lock().await;
        self.update_downloader_locked(cancel).await
    }

    async fn update_downloader_locked(&self, cancel: &CancellationToken) -> Result<(), EngineError> {
        let Some(uv) = self.uv.clone() else {
            return Err(EngineError::ToolMissing { tool: "uv", install: uv_install_hint(self.paths.target) });
        };
        let mut arguments = vec!["pip".to_owned(), "install".to_owned(), "--upgrade".to_owned(), "--python".to_owned()];
        arguments.push(self.paths.python().to_string_lossy().into_owned());
        arguments.extend(DOWNLOADER_PACKAGES.iter().map(|package| (*package).to_owned()));
        let output = process::run(&self.command(&uv).args(&arguments), |_| {}, cancel).await?;
        if !output.success() {
            return Err(EngineError::InstallFailed(last_chars(&output.error_tail, 600)));
        }
        let _ = std::fs::write(self.paths.runtime.join(DOWNLOADER_UPDATED_FILE), now().to_string());
        Ok(())
    }

    /// Downloads one song from YouTube. `on_event` gets each event, in order.
    pub async fn run_download(
        &self,
        job: &DownloadJob,
        mut on_event: impl FnMut(DownloadEvent) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        let input = serde_json::to_vec(job).expect("a job is JSON");
        self.run_lines(
            WorkerScript::Download,
            input,
            |line| {
                if let Some(event) = DownloadEvent::parse(line) {
                    on_event(event);
                }
            },
            cancel,
        )
        .await
    }

    /// Runs one separation. `on_event` gets each event, in order.
    pub async fn run_worker(
        &self,
        job: &WorkerJob,
        on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        let input = serde_json::to_vec(job).expect("a job is JSON");
        self.run_script(WorkerScript::Separation, input, on_event, cancel).await
    }

    /// Finds the chords of a song. Same events as a separation.
    pub async fn run_chords(
        &self,
        job: &ChordJob,
        on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        let input = serde_json::to_vec(job).expect("a job is JSON");
        self.run_script(WorkerScript::Chords, input, on_event, cancel).await
    }

    /// Finds the lyrics of a song. Same events as a separation.
    pub async fn run_lyrics(
        &self,
        job: &LyricsJob,
        on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        let input = serde_json::to_vec(job).expect("a job is JSON");
        self.run_script(WorkerScript::Lyrics, input, on_event, cancel).await
    }

    /// Runs a worker script with the job on stdin, and parses its stdout lines.
    pub async fn run_script(
        &self,
        script: WorkerScript,
        input: Vec<u8>,
        mut on_event: impl FnMut(WorkerEvent) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        self.run_lines(
            script,
            input,
            |line| {
                if let Some(event) = WorkerEvent::parse(line) {
                    on_event(event);
                }
            },
            cancel,
        )
        .await
    }

    /// Runs a worker script with the job on stdin; `on_line` gets each stdout line.
    async fn run_lines(
        &self,
        script: WorkerScript,
        input: Vec<u8>,
        on_line: impl FnMut(&str) + Send,
        cancel: &CancellationToken,
    ) -> Result<ProcessOutput, EngineError> {
        let path = self.worker_dir.join(script.file_name());
        if !path.is_file() {
            return Err(EngineError::WorkerMissing(path));
        }
        let command =
            self.command(self.paths.python()).args([OsString::from("-u"), path.into_os_string()]).input(input);
        let output = process::run(&command, on_line, cancel).await?;
        Ok(output)
    }
}

/// yt-dlp downloads songs from YouTube, with its YouTube scripts (the default extra) and Deno to run
/// YouTube's player code. Installed in the engine's environment at the first download.
pub const DOWNLOADER_PACKAGES: [&str; 2] = ["yt-dlp[default]", "deno"];
const DOWNLOADER_CHECK: &str = "import yt_dlp, deno; print(yt_dlp.version.__version__)";
const DOWNLOADER_UPDATED_FILE: &str = "downloader-updated";

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_secs_f64()).unwrap_or(0.0)
}

fn last_chars(text: &str, count: usize) -> String {
    let total = text.chars().count();
    text.chars().skip(total.saturating_sub(count)).collect()
}

/// Folders searched for uv after the app's own folder and `PATH`: where uv's installer puts it.
fn extra_uv_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(home) = dirs::home_dir() {
        folders.push(home.join(".local").join("bin"));
        folders.push(home.join(".cargo").join("bin"));
    }
    if cfg!(target_os = "macos") {
        folders.push(PathBuf::from("/opt/homebrew/bin"));
        folders.push(PathBuf::from("/usr/local/bin"));
    }
    folders
}

fn nvidia_folders() -> Vec<PathBuf> {
    if cfg!(windows) { vec![PathBuf::from(r"C:\Windows\System32")] } else { Vec::new() }
}

/// The program next to the app first (the installers put uv there), then on `PATH`, then in `extra`.
pub fn find_program(target: Target, name: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    let file = target.exe(name);
    let beside_app = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let on_path =
        std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect::<Vec<_>>()).unwrap_or_default();
    beside_app
        .into_iter()
        .chain(on_path)
        .chain(extra.iter().cloned())
        .map(|folder| folder.join(&file))
        .find(|path| is_executable(path))
}

/// The Python workers: `SEPARATRON_WORKER_DIR`, else `worker/` next to the app, else
/// `../Resources/worker` (the Mac app bundle), else `../share/separatron/worker` (Linux packages),
/// else the repository's `worker/` (cargo run).
pub fn locate_worker_dir() -> PathBuf {
    if let Some(folder) = std::env::var_os("SEPARATRON_WORKER_DIR") {
        return PathBuf::from(folder);
    }
    let mut candidates = Vec::new();
    if let Some(app) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        candidates.push(app.join("worker"));
        candidates.push(app.join("..").join("Resources").join("worker"));
        candidates.push(app.join("..").join("share").join("separatron").join("worker"));
    }
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("worker");
    candidates.push(repository.clone());
    candidates
        .into_iter()
        .find(|folder| folder.join(WorkerScript::Separation.file_name()).is_file())
        .unwrap_or(repository)
}
