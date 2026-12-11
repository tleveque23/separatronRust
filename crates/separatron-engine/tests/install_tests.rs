//! What the engine installs on each system, and where.

use separatron_engine::{Arch, EnginePaths, InstallPlan, NvidiaGpu, Platform, Target};
use std::path::{Path, PathBuf};

const LINUX: Target = Target { platform: Platform::Linux, arch: Arch::X86_64 };
const WINDOWS: Target = Target { platform: Platform::Windows, arch: Arch::X86_64 };
const MAC: Target = Target { platform: Platform::MacOs, arch: Arch::Aarch64 };

#[test]
fn onnx_runtime_uses_cuda_only_with_an_nvidia_card() {
    assert_eq!(InstallPlan::new(LINUX, true).packages[0], "audio-separator[gpu]");
    assert_eq!(InstallPlan::new(LINUX, false).packages[0], "audio-separator[cpu]");
    assert_eq!(InstallPlan::new(WINDOWS, true).packages[0], "audio-separator[gpu]");
    assert_eq!(InstallPlan::new(MAC, true).packages[0], "audio-separator[cpu]");
}

#[test]
fn uv_picks_the_pytorch_build_on_windows_and_linux() {
    assert_eq!(InstallPlan::new(LINUX, false).torch_backend, Some("auto"));
    assert_eq!(InstallPlan::new(WINDOWS, false).torch_backend, Some("auto"));
    assert_eq!(InstallPlan::new(MAC, false).torch_backend, None);
}

#[test]
fn nvidia_smi_answers_are_read() {
    let mx150 = NvidiaGpu { compute_capability: Some((6, 1)), memory_mib: Some(2048) };
    assert_eq!(NvidiaGpu::parse("6.1, 2048\n"), Some(mx150));
    assert_eq!(
        NvidiaGpu::parse("8.6, 12288\r\n7.5, 4096\r\n"),
        Some(NvidiaGpu { compute_capability: Some((8, 6)), memory_mib: Some(12288) })
    );
    // A driver too old for compute_cap.
    assert_eq!(NvidiaGpu::parse("[N/A], 8192"), Some(NvidiaGpu { compute_capability: None, memory_mib: Some(8192) }));
    assert_eq!(NvidiaGpu::parse(""), None);
    assert_eq!(NvidiaGpu::parse("Field \"compute_cap\" is not a valid field to query."), None);
}

#[test]
fn old_nvidia_cards_get_a_pytorch_build_that_runs_on_them() {
    let card =
        |major, minor, memory| Some(NvidiaGpu { compute_capability: Some((major, minor)), memory_mib: Some(memory) });
    // Recent cards: uv's choice, the newest CUDA build.
    let rtx = InstallPlan::new(WINDOWS, true).for_gpu(WINDOWS, card(8, 6, 12288));
    assert_eq!(rtx, InstallPlan::new(WINDOWS, true));
    // Pascal with enough memory (GTX 1070): the CUDA 12.6 build, which still has code for it.
    let pascal = InstallPlan::new(WINDOWS, true).for_gpu(WINDOWS, card(6, 1, 8192));
    assert_eq!(pascal.torch_backend, Some("cu126"));
    assert_eq!(pascal.packages[0], "audio-separator[gpu]");
    assert_eq!(InstallPlan::new(LINUX, true).for_gpu(LINUX, card(7, 0, 16384)).torch_backend, Some("cu126"));
    // An MX150 (2 GB) or a Kepler card: the processor.
    for small in [card(6, 1, 2048), card(3, 5, 4096)] {
        let plan = InstallPlan::new(WINDOWS, true).for_gpu(WINDOWS, small);
        assert_eq!(plan.torch_backend, Some("cpu"));
        assert_eq!(plan.packages[0], "audio-separator[cpu]");
    }
    // A card nvidia-smi can't describe, and the Mac: unchanged.
    assert_eq!(InstallPlan::new(LINUX, true).for_gpu(LINUX, None), InstallPlan::new(LINUX, true));
    assert_eq!(InstallPlan::new(MAC, false).for_gpu(MAC, card(6, 1, 2048)), InstallPlan::new(MAC, false));
}

#[test]
fn diffq_comes_as_a_wheel_on_every_system() {
    let linux = InstallPlan::new(LINUX, false);
    assert!(linux.packages.contains(&"diffq-fixed".to_owned()));
    assert_eq!(linux.overrides_text(), "diffq ; sys_platform == 'never'\n");
    let windows = InstallPlan::new(WINDOWS, false);
    assert!(windows.overrides.is_empty());
    assert!(!windows.packages.iter().any(|package| package.starts_with("diffq")));
    let mac = InstallPlan::new(MAC, false);
    assert!(mac.packages.iter().any(|package| package.contains("macosx_11_0_arm64.whl")));
}

#[test]
fn every_system_gets_the_workers_packages() {
    for target in [LINUX, WINDOWS, MAC] {
        let plan = InstallPlan::new(target, false);
        for name in ["audioread", "lv-chordia @", "stable-ts==", "beat-this==", "imageio-ffmpeg"] {
            assert!(plan.packages.iter().any(|package| package.starts_with(name)), "{name} on {target:?}");
        }
    }
}

#[test]
fn install_arguments() {
    let plan = InstallPlan::new(LINUX, false);
    let arguments = plan.install_arguments(Path::new("/r/venv/bin/python"), Path::new("/r/overrides.txt"));
    assert_eq!(
        &arguments[..7],
        ["pip", "install", "--python", "/r/venv/bin/python", "--torch-backend", "auto", "--overrides"]
    );
    assert_eq!(arguments[7], "/r/overrides.txt");
    assert_eq!(arguments[8], "audio-separator[cpu]");
    let windows = InstallPlan::new(WINDOWS, false).install_arguments(Path::new("p"), Path::new("o"));
    assert!(!windows.contains(&"--overrides".to_owned()));
    assert_eq!(
        InstallPlan::venv_arguments(Path::new("/r/venv"), "3.12.16"),
        ["venv", "--managed-python", "--no-python-downloads", "--python", "3.12.16", "/r/venv"]
    );
    assert_eq!(InstallPlan::python_install_arguments(), ["python", "install", "3.12"]);
}

#[test]
fn venv_layout_per_system() {
    let linux = EnginePaths::new(LINUX, PathBuf::from("/r"), PathBuf::from("/m"));
    assert_eq!(linux.python(), Path::new("/r/venv/bin/python"));
    assert_eq!(linux.ffmpeg(), Path::new("/r/venv/bin/ffmpeg"));
    assert_eq!(linux.python_install_dir(), Path::new("/r/python"));
    assert_eq!(linux.uv_cache(), Path::new("/r/cache"));
    let windows = EnginePaths::new(WINDOWS, PathBuf::from("r"), PathBuf::from("m"));
    assert_eq!(windows.python(), Path::new("r").join("venv").join("Scripts").join("python.exe"));
    assert_eq!(windows.ffmpeg(), Path::new("r").join("venv").join("Scripts").join("ffmpeg.exe"));
    assert_eq!(windows.site_packages(), [Path::new("r").join("venv").join("Lib").join("site-packages")]);
    assert_eq!(WINDOWS.path_separator(), ";");
    assert_eq!(LINUX.path_separator(), ":");
}

#[test]
fn site_packages_found_under_lib() {
    let root = tempfile::tempdir().unwrap();
    let paths = EnginePaths::new(LINUX, root.path().to_path_buf(), root.path().join("models"));
    std::fs::create_dir_all(paths.venv().join("lib").join("python3.12").join("site-packages")).unwrap();
    assert_eq!(paths.site_packages(), [paths.venv().join("lib").join("python3.12").join("site-packages")]);
}

#[test]
fn a_runtime_in_the_temporary_folder_is_taken_for_tests() {
    use separatron_engine::paths::is_temporary;
    assert!(is_temporary(&std::env::temp_dir().join("sep")));
    if cfg!(unix) {
        assert!(is_temporary(std::path::Path::new("/tmp/sep")));
        assert!(!is_temporary(std::path::Path::new("/home/sep")));
    }
}

#[test]
fn the_venv_uses_the_newest_installed_python_not_the_minor_version_link() {
    let root = tempfile::tempdir().unwrap();
    let paths = EnginePaths::new(Target::current(), root.path().to_path_buf(), root.path().join("models"));
    assert_eq!(paths.installed_python(), None);
    let program = |folder: &Path| match Target::current().platform {
        Platform::Windows => folder.join("python.exe"),
        _ => folder.join("bin").join("python3.12"),
    };
    for name in ["cpython-3.12.4-test", "cpython-3.12.16-test", "cpython-3.11.9-test"] {
        let file = program(&paths.python_install_dir().join(name));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        paths.python_install_dir().join("cpython-3.12.16-test"),
        paths.python_install_dir().join("cpython-3.12-test"),
    )
    .unwrap();
    assert_eq!(paths.installed_python().as_deref(), Some("3.12.16"));
    paths.remove_minor_version_links();
    let mut left: Vec<String> = std::fs::read_dir(paths.python_install_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["cpython-3.11.9-test", "cpython-3.12.16-test", "cpython-3.12.4-test"]);
}

#[test]
fn linux_on_arm_installs_the_diffq_wheel_that_comes_with_the_app() {
    const LINUX_ARM: Target = Target { platform: Platform::Linux, arch: Arch::Aarch64 };
    let wheels = tempfile::tempdir().unwrap();
    let without = InstallPlan::new(LINUX_ARM, false).with_local_wheels(LINUX_ARM, wheels.path());
    assert!(!without.packages.iter().any(|package| package.starts_with("diffq")));
    let wheel = wheels.path().join("diffq-0.2.4-cp312-cp312-manylinux_2_28_aarch64.whl");
    std::fs::write(&wheel, "").unwrap();
    let with = InstallPlan::new(LINUX_ARM, false).with_local_wheels(LINUX_ARM, wheels.path());
    assert!(with.packages.contains(&format!("diffq @ file://{}", wheel.display())));
    assert!(with.overrides.is_empty());
    // x86_64 has diffq-fixed from PyPI.
    assert_eq!(InstallPlan::new(LINUX, false).with_local_wheels(LINUX, wheels.path()), InstallPlan::new(LINUX, false));
}
