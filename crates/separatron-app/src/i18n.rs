//! The app in English or French. English is the source: `t("Delete…")` gives the French when the
//! app is in French, else the text as written. `tr!` does the same with named values to fill in:
//! `tr!("Delete “{title}”?", title = song.title)`. The French is in `fr.rs`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static FRENCH: AtomicBool = AtomicBool::new(false);

/// The language chosen in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// The system's language, when it is French, else English.
    #[default]
    System,
    English,
    French,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::System, Language::English, Language::French];

    /// True when the app shows French with this choice.
    pub fn is_french(self) -> bool {
        match self {
            Language::System => sys_locale::get_locales().next().is_some_and(|locale| locale.starts_with("fr")),
            Language::English => false,
            Language::French => true,
        }
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Language::System => t("System"),
            // Each language in its own words.
            Language::English => "English",
            Language::French => "Français",
        })
    }
}

/// Shows the app in this language from now on.
pub fn set_language(language: Language) {
    FRENCH.store(language.is_french(), Ordering::Relaxed);
}

pub fn is_french() -> bool {
    FRENCH.load(Ordering::Relaxed)
}

fn french() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| crate::fr::FRENCH.iter().copied().collect())
}

/// The text in the app's language.
pub fn t(english: &'static str) -> &'static str {
    if is_french() { french().get(english).copied().unwrap_or(english) } else { english }
}

/// A text that may come from the core or the engine (a preset, a state, a stage), in the app's language.
pub fn t_str(english: &str) -> String {
    if is_french()
        && let Some(french) = french().get(english)
    {
        return (*french).to_owned();
    }
    english.to_owned()
}

/// The label of a separation's progress: "Step 1 of 2: vocals and instrumental", and the others.
pub fn progress_label(english: &str) -> String {
    if !is_french() {
        return english.to_owned();
    }
    let (main, cpu) = match english.strip_suffix(", on the CPU because the GPU failed (slower)") {
        Some(main) => (main, true),
        None => (english, false),
    };
    let mut out = match main.strip_prefix("Step ").and_then(|rest| rest.split_once(": ")) {
        Some((numbers, what)) => match numbers.split_once(" of ") {
            Some((index, count)) => format!("Étape {index} sur {count} : {}", t_str(what)),
            None => t_str(main),
        },
        None => t_str(main),
    };
    if cpu {
        out.push_str(", sur le processeur car le GPU a échoué (plus lent)");
    }
    out
}

/// A pan position from `MixRules::pan_description`: "Center", "Left 30%", "Right 30%".
pub fn pan_label(english: &str) -> String {
    if !is_french() {
        return english.to_owned();
    }
    if let Some(percent) = english.strip_prefix("Left ") {
        return format!("Gauche {}", percent.replace('%', " %"));
    }
    if let Some(percent) = english.strip_prefix("Right ") {
        return format!("Droite {}", percent.replace('%', " %"));
    }
    t_str(english)
}

/// `t`, then each `{name}` filled in.
#[macro_export]
macro_rules! tr {
    ($text:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        #[allow(unused_mut)]
        let mut out = $crate::i18n::t($text).to_owned();
        $( out = out.replace(concat!("{", stringify!($name), "}"), &$value.to_string()); )*
        out
    }};
}

#[cfg(test)]
mod tests {
    use separatron_core::{ExportFormat, ExportKind, SeparationPreset, SeparationState, StemKind};
    use separatron_engine::EngineStatus;

    fn has_french(english: &str) -> bool {
        crate::fr::FRENCH.iter().any(|(key, _)| *key == english)
    }

    #[test]
    fn every_text_of_the_app_has_its_french() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let source = std::fs::read_to_string(entry.path()).unwrap();
            for opening in ["t(\"", "tr!(\""] {
                for (start, _) in source.match_indices(opening) {
                    let before = source[..start].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &source[start + opening.len()..];
                    let Some(end) = rest.find('"') else { continue };
                    let english = &rest[..end];
                    if !["+", "…"].contains(&english) && !english.contains('\\') && !has_french(english) {
                        missing.push(english.to_owned());
                    }
                }
            }
        }
        let mut core: Vec<&str> = Vec::new();
        for preset in SeparationPreset::ALL {
            core.extend([preset.display_name(), preset.summary()]);
            core.extend(preset.steps().iter().map(|step| step.label));
        }
        core.extend(SeparationState::ALL.map(SeparationState::display_name));
        core.extend(StemKind::ALL.map(StemKind::display_name));
        core.extend(ExportFormat::ALL.map(ExportFormat::display_name));
        core.extend([ExportKind::Tracks.display_name(), ExportKind::Mix.display_name()]);
        for status in [EngineStatus::Checking, EngineStatus::Missing, EngineStatus::Installing, EngineStatus::Ready] {
            core.push(status.display_name());
        }
        missing.extend(core.into_iter().filter(|english| !has_french(english)).map(str::to_owned));
        assert!(missing.is_empty(), "no French for {missing:#?}");
    }

    #[test]
    fn every_french_text_fills_the_same_values() {
        let names = |text: &str| {
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_owned()))
                .collect();
            found.sort();
            found
        };
        for (english, french) in crate::fr::FRENCH {
            assert_eq!(names(english), names(french), "{english} → {french}");
        }
        let mut seen = std::collections::HashSet::new();
        for (english, _) in crate::fr::FRENCH {
            assert!(seen.insert(english), "twice: {english}");
        }
    }
}
