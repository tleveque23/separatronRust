use crate::guitar_split::GuitarSplit;
use crate::library::SongFolder;
use crate::preset::SeparationPreset;
use crate::stem_kind::StemKind;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

/// One model run in a `WorkerJob`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerStep {
    /// Track kind to read, or `None` for the original mix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    pub model: String,
    /// Model stem name (lowercased) to track kind. Stems not listed are dropped.
    pub stems: BTreeMap<String, String>,
}

/// What the app sends to `separatron_worker.py` (as JSON on stdin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerJob {
    pub input: String,
    pub work_dir: String,
    pub stems_dir: String,
    pub model_dir: String,
    pub steps: Vec<WorkerStep>,
    /// Track kinds copied to `stems_dir` at the end.
    pub keep: Vec<String>,
    /// Where the levels of the tracks are written (`GuitarSplit`), only when the guitars are split.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<String>,
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl WorkerJob {
    pub fn new(input: &Path, folder: &SongFolder, model_dir: &Path, preset: SeparationPreset) -> Self {
        Self {
            input: path_text(input),
            work_dir: path_text(&folder.work()),
            stems_dir: path_text(&folder.stems()),
            model_dir: path_text(model_dir),
            steps: preset
                .steps()
                .into_iter()
                .map(|step| WorkerStep {
                    input: step.input.map(|kind| kind.raw_value().to_owned()),
                    model: step.model.to_owned(),
                    stems: step
                        .model_stems
                        .iter()
                        .map(|(stem, kind)| ((*stem).to_owned(), kind.raw_value().to_owned()))
                        .collect(),
                })
                .collect(),
            keep: preset.final_stems().into_iter().map(|kind| kind.raw_value().to_owned()).collect(),
            levels: None,
        }
    }

    /// Splits the song's guitar track into its parts. The guitar track itself stays.
    pub fn guitars(folder: &SongFolder, model_dir: &Path) -> Self {
        Self {
            input: path_text(&folder.stem(StemKind::Guitar)),
            work_dir: path_text(&folder.work()),
            stems_dir: path_text(&folder.stems()),
            model_dir: path_text(model_dir),
            steps: vec![WorkerStep {
                input: None,
                model: GuitarSplit::MODEL.to_owned(),
                stems: GuitarSplit::MODEL_STEMS
                    .iter()
                    .map(|(stem, kind)| ((*stem).to_owned(), kind.raw_value().to_owned()))
                    .collect(),
            }],
            keep: GuitarSplit::PARTS.iter().map(|kind| kind.raw_value().to_owned()).collect(),
            levels: Some(path_text(&folder.guitar_split())),
        }
    }
}

/// One line the worker prints on stdout.
#[derive(Debug, Clone, PartialEq)]
pub enum WorkerEvent {
    /// A step starts. `index` counts from 0. `on_cpu` when it starts again
    /// on the processor after a GPU crash.
    Step {
        index: usize,
        count: usize,
        model: String,
        on_cpu: bool,
    },
    /// Progress inside the current step, 0...1.
    Progress(f64),
    /// A model file is being downloaded.
    Downloading {
        model: String,
    },
    /// A final track is ready.
    Stem {
        kind: StemKind,
        path: String,
    },
    Done {
        seconds: f64,
    },
    Failed {
        message: String,
    },
}

#[derive(Deserialize)]
struct Line {
    event: String,
    index: Option<usize>,
    count: Option<usize>,
    model: Option<String>,
    fraction: Option<f64>,
    kind: Option<String>,
    path: Option<String>,
    seconds: Option<f64>,
    message: Option<String>,
    device: Option<String>,
}

impl WorkerEvent {
    /// Parses one stdout line. `None` for anything that is not an event.
    pub fn parse(line: &str) -> Option<WorkerEvent> {
        if !line.starts_with('{') {
            return None;
        }
        let raw: Line = serde_json::from_str(line).ok()?;
        Some(match raw.event.as_str() {
            "step" => WorkerEvent::Step {
                index: raw.index?,
                count: raw.count?,
                model: raw.model.unwrap_or_default(),
                on_cpu: raw.device.as_deref() == Some("cpu"),
            },
            "progress" => WorkerEvent::Progress(raw.fraction?.clamp(0.0, 1.0)),
            "downloading" => WorkerEvent::Downloading { model: raw.model.unwrap_or_default() },
            "stem" => WorkerEvent::Stem { kind: StemKind::from_raw(raw.kind.as_deref()?)?, path: raw.path? },
            "done" => WorkerEvent::Done { seconds: raw.seconds.unwrap_or(0.0) },
            "error" => WorkerEvent::Failed { message: raw.message.unwrap_or_else(|| "Unknown error".to_owned()) },
            _ => return None,
        })
    }
}

/// Where a running separation is, for the progress bar.
#[derive(Debug, Clone, PartialEq)]
pub struct SeparationProgress {
    pub step_index: usize,
    pub step_count: usize,
    pub step_fraction: f64,
    pub label: String,
}

impl Default for SeparationProgress {
    fn default() -> Self {
        Self { step_index: 0, step_count: 1, step_fraction: 0.0, label: "Preparing…".to_owned() }
    }
}

impl SeparationProgress {
    /// 0...1 over all steps.
    pub fn fraction(&self) -> f64 {
        if self.step_count == 0 {
            return 0.0;
        }
        ((self.step_index as f64 + self.step_fraction) / self.step_count as f64).min(1.0)
    }

    pub fn apply(&mut self, event: &WorkerEvent, preset: SeparationPreset) {
        match event {
            WorkerEvent::Step { index, count, on_cpu, .. } => {
                self.step_index = *index;
                self.step_count = *count;
                self.step_fraction = 0.0;
                let steps = preset.steps();
                self.label = match steps.get(*index) {
                    Some(step) => format!("Step {} of {count}: {}", index + 1, step.label),
                    None => format!("Step {} of {count}", index + 1),
                };
                if *on_cpu {
                    self.label.push_str(", on the CPU because the GPU failed (slower)");
                }
            }
            WorkerEvent::Progress(value) => self.step_fraction = *value,
            WorkerEvent::Downloading { .. } => self.label = "Downloading the model…".to_owned(),
            WorkerEvent::Done { .. } => {
                self.step_index = self.step_count;
                self.step_fraction = 0.0;
                self.label = "Done".to_owned();
            }
            WorkerEvent::Stem { .. } | WorkerEvent::Failed { .. } => {}
        }
    }
}

/// Turns the end of the worker's stderr into a message people can read:
/// no progress bars, no Python warnings, the last lines that name an error.
pub struct WorkerFailure;

static PROGRESS_BAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*\d+%\|[^|]*\|\s*\d+/\d+\s*\[[^\]]*\]").expect("valid regex"));

impl WorkerFailure {
    pub fn readable(tail: &str) -> String {
        const NOISE: [&str; 4] = ["UserWarning", "warnings.warn", "resource_tracker", "leaked semaphore"];
        const KEYS: [&str; 6] = ["Error", "error", "assertion", "Exception", "Killed", "failed"];
        let lines: Vec<String> = tail
            .replace('\r', "\n")
            .split('\n')
            .map(|line| PROGRESS_BAR.replace_all(line, "").trim().to_owned())
            .filter(|line| !line.is_empty() && !NOISE.iter().any(|noise| line.contains(noise)))
            .collect();
        let useful: Vec<&String> = lines.iter().filter(|line| KEYS.iter().any(|key| line.contains(key))).collect();
        let chosen: Vec<&String> = if useful.is_empty() { lines.iter().collect() } else { useful };
        let tail = &chosen[chosen.len().saturating_sub(3)..];
        if tail.is_empty() {
            "The separation engine stopped without a message.".to_owned()
        } else {
            tail.iter().map(|line| line.as_str()).collect::<Vec<_>>().join("\n")
        }
    }
}
