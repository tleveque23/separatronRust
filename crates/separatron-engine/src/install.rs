//! What the engine installs on each system, as plain values the tests check.
//!
//! The Swift app ran on Apple Silicon only (PyTorch on MPS). Here PyTorch comes from
//! the index that fits the graphics card: uv picks it (`--torch-backend auto`: CUDA
//! with an NVIDIA driver, else the CPU build), and ONNX Runtime has its CUDA build
//! when an NVIDIA card is there.

use crate::paths::{Arch, Platform, Target};
use std::path::Path;

/// lv-chordia finds the chords (MIT, Jiang et al., ISMIR 2019), pinned to a tested commit.
/// It comes as a GitHub archive, so installing it needs no git.
const LV_CHORDIA: &str =
    "lv-chordia @ https://github.com/openmirlab/lv-chordia/archive/91f77c5f829cf5839b7a28af84728153eebd7a53.zip";

/// diffq (for Demucs) is only source code with C on PyPI for Python 3.12. On Apple
/// Silicon the Swift app's wheel, built once, means no compiler.
const DIFFQ_MAC_ARM64: &str = "diffq @ https://raw.githubusercontent.com/tleveque23/separatron/8aecd8bf911a9fa9840c9f80615549af6bc15ac3/Worker/wheels/diffq-0.2.4-cp312-cp312-macosx_11_0_arm64.whl";

/// The Python modules the workers import: the engine is ready when they all load.
pub const CHECK_IMPORTS: &str = "import audio_separator.separator, audioread, lv_chordia, stable_whisper";

/// The Python version of the runtime, the same on every computer (one of uv's own).
pub const PYTHON_VERSION: &str = "3.12";

/// The packages to install, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    pub packages: Vec<String>,
    /// Requirements of other packages to replace, written to the overrides file.
    pub overrides: Vec<String>,
    /// `uv pip install --torch-backend`, when uv picks the PyTorch build.
    pub torch_backend: Option<&'static str>,
}

impl InstallPlan {
    /// `nvidia` is true when an NVIDIA driver is installed (`nvidia-smi` is found).
    pub fn new(target: Target, nvidia: bool) -> Self {
        let mut packages = Vec::new();
        // audioread is missing from audio-separator's own list.
        let onnx = if nvidia && target.platform != Platform::MacOs { "gpu" } else { "cpu" };
        packages.push(format!("audio-separator[{onnx}]"));
        packages.push("audioread".to_owned());
        let mut overrides = Vec::new();
        match (target.platform, target.arch) {
            (Platform::MacOs, Arch::Aarch64) => packages.push(DIFFQ_MAC_ARM64.to_owned()),
            // audio-separator asks for diffq, which has no wheel for Python 3.12 on Linux:
            // diffq-fixed has one and brings the same `diffq` module.
            (Platform::Linux, Arch::X86_64) => {
                overrides.push("diffq ; sys_platform == 'never'".to_owned());
                packages.push("diffq-fixed".to_owned());
            }
            // Windows: audio-separator already asks for diffq-fixed, which has a wheel.
            // Other systems build diffq from source, which needs a C compiler.
            _ => {}
        }
        packages.push(LV_CHORDIA.to_owned());
        // stable-ts times the lyrics with Whisper (both MIT).
        packages.push("stable-ts==2.19.1".to_owned());
        // imageio-ffmpeg brings an FFmpeg binary, linked into the venv's programs.
        packages.push("imageio-ffmpeg".to_owned());
        let torch_backend = match target.platform {
            Platform::MacOs => None,
            Platform::Windows | Platform::Linux => Some("auto"),
        };
        Self { packages, overrides, torch_backend }
    }

    /// Linux on ARM: diffq has no wheel there, so the packages bring one built for it
    /// (`worker/wheels/diffq-…-manylinux_…_aarch64.whl`, by `packaging/linux/build_diffq_wheel.sh`),
    /// which spares people a C compiler. Without it, uv builds diffq from source.
    pub fn with_local_wheels(mut self, target: Target, wheels: &Path) -> Self {
        if target.platform != Platform::Linux {
            return self;
        }
        let Arch::Aarch64 = target.arch else { return self };
        let tag = "aarch64";
        let wheel = std::fs::read_dir(wheels)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                name.starts_with("diffq-") && name.contains("cp312") && name.ends_with(&format!("{tag}.whl"))
            })
            .max();
        if let Some(wheel) = wheel {
            self.packages.insert(2, format!("diffq @ file://{}", wheel.display()));
        }
        self
    }

    /// The arguments of `uv` that install the runtime's Python (in `UV_PYTHON_INSTALL_DIR`).
    pub fn python_install_arguments() -> Vec<String> {
        vec!["python".to_owned(), "install".to_owned(), PYTHON_VERSION.to_owned()]
    }

    /// The arguments of `uv` that create the venv with the Python just installed, asked by its
    /// exact version (`3.12.<patch>`): the venv then uses that Python's own folder, never uv's
    /// minor version link (`cpython-3.12-…`, a junction on Windows). Windows refuses to go through
    /// a junction a user made in a process with RedirectionGuard on (an installer, and the app it
    /// opens at the end), and uv failed there with os error 448.
    pub fn venv_arguments(venv: &Path, python_version: &str) -> Vec<String> {
        vec![
            "venv".to_owned(),
            "--managed-python".to_owned(),
            "--no-python-downloads".to_owned(),
            "--python".to_owned(),
            python_version.to_owned(),
            venv.to_string_lossy().into_owned(),
        ]
    }

    /// The arguments of `uv` that install the packages into the venv's Python.
    pub fn install_arguments(&self, python: &Path, overrides_file: &Path) -> Vec<String> {
        let mut arguments = vec!["pip".to_owned(), "install".to_owned(), "--python".to_owned()];
        arguments.push(python.to_string_lossy().into_owned());
        if let Some(backend) = self.torch_backend {
            arguments.push("--torch-backend".to_owned());
            arguments.push(backend.to_owned());
        }
        if !self.overrides.is_empty() {
            arguments.push("--overrides".to_owned());
            arguments.push(overrides_file.to_string_lossy().into_owned());
        }
        arguments.extend(self.packages.iter().cloned());
        arguments
    }

    /// The contents of the overrides file.
    pub fn overrides_text(&self) -> String {
        self.overrides.iter().map(|line| format!("{line}\n")).collect()
    }
}
