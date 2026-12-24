//! Where the engine lives on each system, and the layout of its Python environment.
//!
//!   <support>/runtime/venv     Python 3.12 + audio-separator (PyTorch, CUDA or CPU)
//!   <support>/runtime/python   Python itself, downloaded by uv
//!   <support>/runtime/cache    uv's downloads
//!   <support>/models           model files, downloaded on first use
//!
//! `<support>` is `%LOCALAPPDATA%\Separatron` on Windows, `~/.local/share/separatron`
//! on Linux, and `~/Library/Application Support/Separatron` on macOS (the Swift app's folder).

use std::path::{Path, PathBuf};

/// The system the engine runs on. A value, so the rules can be tested for every system on any one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
    Other,
}

/// The system and processor the app was built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub platform: Platform,
    pub arch: Arch,
}

impl Target {
    pub fn current() -> Self {
        let platform = if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        };
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            Arch::Other
        };
        Self { platform, arch }
    }

    /// The suffix of programs: `.exe` on Windows.
    pub fn exe(self, name: &str) -> String {
        match self.platform {
            Platform::Windows => format!("{name}.exe"),
            _ => name.to_owned(),
        }
    }

    /// The separator of folders in `PATH`.
    pub fn path_separator(self) -> &'static str {
        match self.platform {
            Platform::Windows => ";",
            _ => ":",
        }
    }
}

/// The app's data folder, shared by the engine, the models, and (later) the library.
pub fn support_root() -> PathBuf {
    let name = if cfg!(target_os = "linux") { "separatron" } else { "Separatron" };
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join(name)
}

/// True for a folder in the temporary folder: the system's (`$TMPDIR`, `%TEMP%`), or `/tmp`
/// on macOS and Linux, where the system's is often another one.
pub fn is_temporary(path: &Path) -> bool {
    // Reject any `..` component so lexical traversal like `/tmp/../../Users/...` cannot bypass the check.
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return false;
    }
    let mut roots = vec![std::env::temp_dir()];
    if cfg!(unix) {
        roots.extend(["/tmp", "/private/tmp"].map(PathBuf::from));
    }
    roots.iter().any(|root| path.starts_with(root))
}

/// The engine's folders: the runtime (Python and its packages) and the models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnginePaths {
    pub target: Target,
    pub runtime: PathBuf,
    pub models: PathBuf,
}

impl EnginePaths {
    pub fn new(target: Target, runtime: PathBuf, models: PathBuf) -> Self {
        Self { target, runtime, models }
    }

    /// The real folders. `SEPARATRON_RUNTIME=<folder in the temporary folder>` tests a
    /// first install without touching the shared runtime, like `APP_RUNTIME` in the Swift app.
    pub fn standard() -> Self {
        let support = support_root();
        let runtime = std::env::var_os("SEPARATRON_RUNTIME")
            .map(PathBuf::from)
            .filter(|path| is_temporary(path))
            .unwrap_or_else(|| support.join("runtime"));
        Self::new(Target::current(), runtime, support.join("models"))
    }

    pub fn venv(&self) -> PathBuf {
        self.runtime.join("venv")
    }

    /// Where the venv keeps its programs: `Scripts` on Windows, `bin` elsewhere.
    pub fn venv_bin(&self) -> PathBuf {
        match self.target.platform {
            Platform::Windows => self.venv().join("Scripts"),
            _ => self.venv().join("bin"),
        }
    }

    pub fn python(&self) -> PathBuf {
        self.venv_bin().join(self.target.exe("python"))
    }

    /// FFmpeg, where every library of the engine looks for it (on `PATH`).
    pub fn ffmpeg(&self) -> PathBuf {
        self.venv_bin().join(self.target.exe("ffmpeg"))
    }

    /// The folders that may hold the venv's packages: `Lib/site-packages` on Windows,
    /// `lib/python3.x/site-packages` elsewhere.
    pub fn site_packages(&self) -> Vec<PathBuf> {
        match self.target.platform {
            Platform::Windows => vec![self.venv().join("Lib").join("site-packages")],
            _ => {
                let lib = self.venv().join("lib");
                let mut found: Vec<PathBuf> = std::fs::read_dir(&lib)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().starts_with("python"))
                    .map(|entry| entry.path().join("site-packages"))
                    .collect();
                found.sort();
                found
            }
        }
    }

    /// uv keeps Python and its downloads with the runtime, not in the home folder.
    pub fn python_install_dir(&self) -> PathBuf {
        self.runtime.join("python")
    }

    /// The version (`3.12.<patch>`) of the newest Python 3.12 that uv installed, in a real
    /// `cpython-3.12.<patch>-…` folder. None when there is none.
    pub fn installed_python(&self) -> Option<String> {
        let prefix = format!("cpython-{}.", crate::install::PYTHON_VERSION);
        let mut found: Vec<u32> = std::fs::read_dir(self.python_install_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let patch: u32 = name.strip_prefix(&prefix)?.split('-').next()?.parse().ok()?;
                let real_folder = std::fs::symlink_metadata(entry.path()).is_ok_and(|metadata| metadata.is_dir());
                let program = match self.target.platform {
                    Platform::Windows => entry.path().join("python.exe"),
                    _ => entry.path().join("bin").join(format!("python{}", crate::install::PYTHON_VERSION)),
                };
                (real_folder && is_executable(&program)).then_some(patch)
            })
            .collect();
        found.sort();
        found.pop().map(|patch| format!("{}.{patch}", crate::install::PYTHON_VERSION))
    }

    /// Removes uv's minor version links (`cpython-3.12-…`, junctions on Windows), so that nothing
    /// goes through them: see `InstallPlan::venv_arguments`. Real folders stay.
    pub fn remove_minor_version_links(&self) {
        let name = format!("cpython-{}-", crate::install::PYTHON_VERSION);
        for entry in std::fs::read_dir(self.python_install_dir()).into_iter().flatten().flatten() {
            let is_link =
                std::fs::symlink_metadata(entry.path()).is_ok_and(|metadata| metadata.file_type().is_symlink());
            if is_link && entry.file_name().to_string_lossy().starts_with(&name) {
                // A junction or a directory link is removed as a folder on Windows, a link as a file elsewhere.
                let _ = std::fs::remove_dir(entry.path()).or_else(|_| std::fs::remove_file(entry.path()));
            }
        }
    }

    pub fn uv_cache(&self) -> PathBuf {
        self.runtime.join("cache")
    }

    /// The file that removes packages from audio-separator's list (`uv pip install --overrides`).
    pub fn overrides_file(&self) -> PathBuf {
        self.runtime.join("overrides.txt")
    }

    /// The PyTorch build the venv was made with (`uv pip install --torch-backend`): a plan that
    /// asks another one makes the venv again, since uv keeps a PyTorch already there.
    pub fn torch_backend_file(&self) -> PathBuf {
        self.runtime.join("torch-backend.txt")
    }
}

/// True when the file exists and can be run.
pub fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else { return false };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
