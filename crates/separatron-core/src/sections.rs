//! The sections of a song (Verse, Chorus…): guessed from its lyrics, set and changed by the person,
//! shown as the chord grid's labels. Port of `Sections.swift`.

use crate::chord_grid::{ChordGridBar, ChordGridRules};
use crate::lyrics::LyricLine;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// What a part of a song is: its label in the chord grid, and its color there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionKind {
    Intro,
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Solo,
    Instrumental,
    Outro,
    Other,
}

impl SectionKind {
    pub const ALL: [SectionKind; 9] = [
        SectionKind::Intro,
        SectionKind::Verse,
        SectionKind::PreChorus,
        SectionKind::Chorus,
        SectionKind::Bridge,
        SectionKind::Solo,
        SectionKind::Instrumental,
        SectionKind::Outro,
        SectionKind::Other,
    ];

    /// In English; the app translates it.
    pub fn title(self) -> &'static str {
        match self {
            SectionKind::Intro => "Intro",
            SectionKind::Verse => "Verse",
            SectionKind::PreChorus => "Pre-Chorus",
            SectionKind::Chorus => "Chorus",
            SectionKind::Bridge => "Bridge",
            SectionKind::Solo => "Solo",
            SectionKind::Instrumental => "Instrumental",
            SectionKind::Outro => "Outro",
            SectionKind::Other => "Section",
        }
    }
}

/// A part of a song, from `start` (seconds) to the next one. `name`, when the person gave one, replaces
/// the kind's title ("Verse 2").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongSection {
    pub start: f64,
    pub kind: SectionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl SongSection {
    pub fn new(start: f64, kind: SectionKind) -> Self {
        Self { start, kind, name: None }
    }

    pub fn named(start: f64, kind: SectionKind, name: &str) -> Self {
        Self { start, kind, name: Some(name.to_string()) }
    }
}

/// `<song>/sections.json`: the sections the person set or changed. Without it the grid shows the ones
/// guessed (`SectionRules::guess`). The Mac app reads and writes the same file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SectionsFile {
    pub sections: Vec<SongSection>,
}

struct Stanza {
    start: f64,
    end: f64,
    words: Vec<String>,
}

pub struct SectionRules;

impl SectionRules {
    /// A stanza this short (in words) is not compared with the others.
    const FEWEST_WORDS: usize = 3;
    /// Two stanzas sharing this much of their words are the same part (a chorus sung again).
    const SAME_WORDS: f64 = 0.5;
    /// The most bars verses in a row are merged into.
    const LONGEST_VERSE: usize = 16;

    // File

    pub fn load(path: &Path) -> Option<Vec<SongSection>> {
        let data = std::fs::read(path).ok()?;
        let file: SectionsFile = serde_json::from_slice(&data).ok()?;
        Some(Self::sorted(file.sections))
    }

    pub fn save(sections: &[SongSection], path: &Path) -> std::io::Result<()> {
        let file = SectionsFile { sections: Self::sorted(sections.to_vec()) };
        let data = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
        crate::library::write_atomically(path, &data)
    }

    pub fn sorted(mut sections: Vec<SongSection>) -> Vec<SongSection> {
        // Stable: two at the same time keep their order.
        sections.sort_by(|a, b| a.start.total_cmp(&b.start));
        sections
    }

    // Titles

    /// What each section's label says, its kind's title from `title`: its name, else its kind, numbered
    /// when the kind comes back ("Verse 1", "Verse 2", "Intro").
    pub fn titles_with(sections: &[SongSection], title: impl Fn(SectionKind) -> String) -> Vec<String> {
        let named = |section: &SongSection| {
            section.name.as_ref().map(|name| name.trim().to_string()).filter(|name| !name.is_empty())
        };
        let mut total: HashMap<SectionKind, usize> = HashMap::new();
        for section in sections.iter().filter(|section| named(section).is_none()) {
            *total.entry(section.kind).or_default() += 1;
        }
        let mut seen: HashMap<SectionKind, usize> = HashMap::new();
        sections
            .iter()
            .map(|section| {
                if let Some(name) = named(section) {
                    return name;
                }
                let count = seen.entry(section.kind).or_default();
                *count += 1;
                if total.get(&section.kind).copied().unwrap_or(0) > 1 {
                    format!("{} {}", title(section.kind), count)
                } else {
                    title(section.kind)
                }
            })
            .collect()
    }

    /// The titles in English.
    pub fn titles(sections: &[SongSection]) -> Vec<String> {
        Self::titles_with(sections, |kind| kind.title().to_string())
    }

    // Changing

    /// The section a bar is in: the last one starting on it or before. `None` before the first.
    pub fn section_containing_bar(bar: usize, sections: &[SongSection], bars: &[ChordGridBar]) -> Option<usize> {
        let starts = ChordGridRules::section_bars(sections, bars);
        starts
            .into_iter()
            .filter(|(start, _)| *start <= bar)
            .max_by_key(|(start, _)| *start)
            .map(|(_, section)| section)
    }

    /// True when a section starts on the bar.
    pub fn starts_at_bar(bar: usize, sections: &[SongSection], bars: &[ChordGridBar]) -> bool {
        ChordGridRules::section_bars(sections, bars).contains_key(&bar)
    }

    /// A section of `kind` from the bar on. One already starting there becomes that kind.
    pub fn starting(
        kind: SectionKind,
        bar: usize,
        sections: &[SongSection],
        bars: &[ChordGridBar],
    ) -> Vec<SongSection> {
        let Some(found) = bars.get(bar) else { return sections.to_vec() };
        let mut result = sections.to_vec();
        if let Some(&index) = ChordGridRules::section_bars(sections, bars).get(&bar) {
            result[index].kind = kind;
            result[index].name = None;
            return result;
        }
        result.push(SongSection::new(found.start(), kind));
        Self::sorted(result)
    }

    /// The section at `index` becomes `kind`; a name given to it goes.
    pub fn changing(index: usize, kind: SectionKind, sections: &[SongSection]) -> Vec<SongSection> {
        let mut result = sections.to_vec();
        if let Some(section) = result.get_mut(index) {
            section.kind = kind;
            section.name = None;
        }
        result
    }

    /// Gives the section at `index` a name; an empty one goes back to its kind's title.
    pub fn renaming(index: usize, name: &str, sections: &[SongSection]) -> Vec<SongSection> {
        let mut result = sections.to_vec();
        if let Some(section) = result.get_mut(index) {
            let trimmed = name.trim();
            section.name = (!trimmed.is_empty()).then(|| trimmed.to_string());
        }
        result
    }

    /// Split Section Here: a section from `bar`, of the kind of the one it was in (Section before the first);
    /// nothing changes on a bar a section already starts on.
    pub fn splitting(bar: usize, sections: &[SongSection], bars: &[ChordGridBar]) -> Vec<SongSection> {
        if bars.get(bar).is_none() || Self::starts_at_bar(bar, sections, bars) {
            return sections.to_vec();
        }
        let kind =
            Self::section_containing_bar(bar, sections, bars).map_or(SectionKind::Other, |index| sections[index].kind);
        let mut result = sections.to_vec();
        result.push(SongSection::new(bars[bar].start(), kind));
        Self::sorted(result)
    }

    /// Merge with Previous: the section at `index` joins the one before, which keeps its kind and name.
    pub fn merging_with_previous(index: usize, sections: &[SongSection]) -> Vec<SongSection> {
        if index == 0 {
            return sections.to_vec();
        }
        Self::removing(index, sections)
    }

    /// Merge with Next: the section after `index` joins it.
    pub fn merging_with_next(index: usize, sections: &[SongSection]) -> Vec<SongSection> {
        Self::removing(index + 1, sections)
    }

    /// The bars a section's start can be dragged to: after the start of the one before, before the start of the
    /// one after.
    pub fn movable_bars(index: usize, sections: &[SongSection], bars: &[ChordGridBar]) -> Option<(usize, usize)> {
        let start_of =
            |index: usize| sections.get(index).and_then(|section| ChordGridRules::nearest_bar(section.start, bars));
        start_of(index)?;
        let low = index.checked_sub(1).and_then(start_of).map_or(0, |bar| bar + 1);
        let high = start_of(index + 1).map_or(bars.len(), |bar| bar).checked_sub(1)?;
        (low <= high).then_some((low, high))
    }

    /// The section at `index` starts at `bar` instead, kept between its neighbors.
    pub fn moving(index: usize, bar: usize, sections: &[SongSection], bars: &[ChordGridBar]) -> Vec<SongSection> {
        let Some((low, high)) = Self::movable_bars(index, sections, bars) else { return sections.to_vec() };
        let mut result = sections.to_vec();
        result[index].start = bars[bar.clamp(low, high)].start();
        result
    }

    /// Without the section at `index`: its bars join the one before.
    pub fn removing(index: usize, sections: &[SongSection]) -> Vec<SongSection> {
        let mut result = sections.to_vec();
        if index < result.len() {
            result.remove(index);
        }
        result
    }

    // Guessing

    /// Sections guessed from the lyrics: each stanza (lines between two blank lines, or after a pause of
    /// a bar and a half) is a part. The words sung most often again are the chorus, the other stanzas
    /// verses; a stanza sung once, after two choruses and before another, is the bridge. Bars before the
    /// singing make the intro, after it the outro, and a long gap between two stanzas an instrumental
    /// part. Without lyrics, no sections.
    pub fn guess(lines: &[LyricLine], bars: &[ChordGridBar]) -> Vec<SongSection> {
        if bars.len() < 2 {
            return Vec::new();
        }
        let mut lengths: Vec<f64> = bars.windows(2).map(|pair| pair[1].start() - pair[0].start()).collect();
        lengths.sort_by(f64::total_cmp);
        let bar_length = lengths[lengths.len() / 2];

        // The stanzas.
        let mut stanzas: Vec<Stanza> = Vec::new();
        let mut starts_stanza = true;
        for line in lines {
            if line.words.is_empty() {
                starts_stanza = true;
                continue;
            }
            if let Some(last) = stanzas.last()
                && line.start - last.end > (bar_length * 1.5).max(3.0)
            {
                starts_stanza = true;
            }
            let words: Vec<String> =
                line.words.iter().map(|word| Self::plain(&word.text)).filter(|word| !word.is_empty()).collect();
            match stanzas.last_mut() {
                Some(last) if !starts_stanza => {
                    last.end = last.end.max(line.end);
                    last.words.extend(words);
                }
                _ => {
                    stanzas.push(Stanza { start: line.start, end: line.end, words });
                    starts_stanza = false;
                }
            }
        }
        if stanzas.is_empty() {
            return Vec::new();
        }

        // The same words again: the same part.
        let mut group: Vec<usize> = (0..stanzas.len()).collect();
        fn root(group: &[usize], mut index: usize) -> usize {
            while group[index] != index {
                index = group[index];
            }
            index
        }
        for first in 0..stanzas.len() {
            for second in first + 1..stanzas.len() {
                if Self::similarity(&stanzas[first].words, &stanzas[second].words) >= Self::SAME_WORDS {
                    let (a, b) = (root(&group, first), root(&group, second));
                    group[b] = a;
                }
            }
        }
        let mut groups: Vec<usize> = (0..stanzas.len()).map(|index| root(&group, index)).collect();
        // No words sung again: the same chords again make the same part, unless every stanza has them.
        if groups.iter().enumerate().all(|(index, &id)| id == index) && stanzas.len() >= 3 {
            let chords: Vec<Vec<String>> = stanzas.iter().map(|stanza| Self::chords_of(stanza, bars)).collect();
            let mut by_chords: Vec<usize> = (0..stanzas.len()).collect();
            for first in 0..stanzas.len() {
                for second in first + 1..stanzas.len() {
                    if chords[first].len() >= 2 && chords[first] == chords[second] {
                        let (a, b) = (root(&by_chords, first), root(&by_chords, second));
                        by_chords[b] = a;
                    }
                }
            }
            let found: Vec<usize> = (0..stanzas.len()).map(|index| root(&by_chords, index)).collect();
            if found.iter().any(|&id| id != found[0]) {
                groups = found;
            }
        }
        let mut sizes: HashMap<usize, usize> = HashMap::new();
        for &id in &groups {
            *sizes.entry(id).or_default() += 1;
        }
        // The part sung most often; of two as often, the one heard first later (verses come first).
        let last_of = |id: usize| groups.iter().rposition(|&group| group == id).unwrap_or(0);
        let chorus = sizes
            .iter()
            .filter(|&(_, &size)| size >= 2)
            .max_by_key(|&(&id, &size)| (size, last_of(id)))
            .map(|(&id, _)| id);
        let mut kinds: Vec<SectionKind> = groups
            .iter()
            .map(|&id| if Some(id) == chorus { SectionKind::Chorus } else { SectionKind::Verse })
            .collect();
        let mut choruses = 0;
        for index in 0..kinds.len() {
            if kinds[index] == SectionKind::Chorus {
                choruses += 1;
            } else if choruses >= 2
                && sizes.get(&groups[index]) == Some(&1)
                && kinds.get(index + 1) == Some(&SectionKind::Chorus)
            {
                kinds[index] = SectionKind::Bridge;
            }
        }

        // A chorus sung twice in a row is one chorus.
        let mut parts: Vec<(Stanza, SectionKind)> = Vec::new();
        for (stanza, kind) in stanzas.into_iter().zip(kinds) {
            match parts.last_mut() {
                Some(last) if kind == SectionKind::Chorus && last.1 == SectionKind::Chorus => last.0.end = stanza.end,
                _ => parts.push((stanza, kind)),
            }
        }

        // On the bars.
        let mut sections: Vec<(usize, SectionKind)> = Vec::new();
        let mut starts: Vec<usize> =
            parts.iter().map(|(stanza, _)| ChordGridRules::nearest_bar(stanza.start, bars).unwrap_or(0)).collect();
        if starts[0] >= 2 {
            sections.push((0, SectionKind::Intro));
        } else {
            starts[0] = 0;
        }
        for (index, (stanza, kind)) in parts.iter().enumerate() {
            if sections.last().is_some_and(|last| last.0 >= starts[index]) {
                continue;
            }
            sections.push((starts[index], *kind));
            let after = ChordGridRules::bar_at(stanza.end, bars).unwrap_or(0) + 1;
            if index + 1 < parts.len() {
                if starts[index + 1] >= after + 4 {
                    sections.push((after, SectionKind::Instrumental));
                }
            } else if bars.len() >= after + 2 {
                sections.push((after, SectionKind::Outro));
            }
        }
        // Verses in a row are one verse, as long as it stays under 16 bars: a stanza of four bars is not a part.
        let mut merged: Vec<(usize, SectionKind)> = Vec::new();
        for (index, &(bar, kind)) in sections.iter().enumerate() {
            let end = sections.get(index + 1).map_or(bars.len(), |next| next.0);
            if let Some(&(last_bar, last_kind)) = merged.last()
                && last_kind == SectionKind::Verse
                && kind == SectionKind::Verse
                && end - last_bar <= Self::LONGEST_VERSE
            {
                continue;
            }
            merged.push((bar, kind));
        }
        merged.into_iter().map(|(bar, kind)| SongSection::new(bars[bar].start(), kind)).collect()
    }

    /// The chords of a stanza's bars, each once where it changes.
    fn chords_of(stanza: &Stanza, bars: &[ChordGridBar]) -> Vec<String> {
        let first = ChordGridRules::nearest_bar(stanza.start, bars).unwrap_or(0);
        let last = ChordGridRules::bar_at(stanza.end, bars).unwrap_or(first).max(first);
        let mut chords: Vec<String> = Vec::new();
        for bar in &bars[first..=last.min(bars.len() - 1)] {
            for cell in &bar.cells {
                if let Some(chord) = &cell.chord
                    && chords.last() != Some(chord)
                {
                    chords.push(chord.clone());
                }
            }
        }
        chords
    }

    /// A word without case or punctuation.
    fn plain(word: &str) -> String {
        word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    }

    /// The share of words two stanzas have in common (of all their different words).
    fn similarity(first: &[String], second: &[String]) -> f64 {
        if first.len() < Self::FEWEST_WORDS || second.len() < Self::FEWEST_WORDS {
            return 0.0;
        }
        let a: HashSet<&String> = first.iter().collect();
        let b: HashSet<&String> = second.iter().collect();
        a.intersection(&b).count() as f64 / a.union(&b).count().max(1) as f64
    }
}
