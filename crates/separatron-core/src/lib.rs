//! Separatron's rules and data logic, with no UI.
//!
//! A port of `SeparatronKit` from the Swift app. Every module keeps the
//! names and behavior of its Swift file, so the two can be read side by side.
//! Text shown to people is in English here; the app translates it.

// Guards like `!(end > start)` are on purpose: they also refuse NaN, as the Swift guards do.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
// The SoundCraft session is one large `json!`.
#![recursion_limit = "256"]

pub mod chord_grid;
pub mod chord_grid_pdf;
pub mod chords;
pub mod count_in;
pub mod daw_project;
pub mod download;
pub mod export;
pub mod guitar_chord_edit;
pub mod guitar_chords;
pub mod guitar_split;
pub mod key_rules;
pub mod level_meter;
pub mod library;
pub mod lyrics;
pub mod lyrics_docx;
pub mod lyrics_edit;
pub mod lyrics_sheet;
pub mod mix_rules;
pub mod peaks;
pub mod playback_speed;
pub mod preset;
pub mod sections;
pub mod stem_kind;
pub mod tempo;
pub mod text;
pub mod timeline;
pub mod tuner_engine;
pub mod tuner_headstock;
mod tuner_headstock_paths;
pub mod tuner_pitch;
pub mod tuner_tuning;
pub mod worker_protocol;

pub use chord_grid::{
    ChordGridBar, ChordGridBlock, ChordGridCell, ChordGridGeometry, ChordGridMetrics, ChordGridRules, GridLabel,
    GridRect, GridRow,
};
pub use chord_grid_pdf::{ChordGridPdf, ChordGridPdfPiece};
pub use chords::{ChordJob, ChordRules, ChordScale, ChordSpan};
pub use count_in::{CountIn, CountInClick};
pub use daw_project::{
    AudacityBlock, AudacityChannel, AudacityDocument, AudacityFormat, AudacityVersion, BinaryXml, DawLabel, DawProject,
    DawTrack, SoundCraftSession, SoundCraftSource,
};
pub use download::{CookieBrowser, DownloadEvent, DownloadFailure, DownloadJob, DownloaderUpdates, MediaLink};
pub use export::{ExportFormat, ExportKind, ExportNaming};
pub use guitar_chord_edit::{
    ChordEdit, ChordPicker, ChordPosition, CustomGuitarChord, GuitarChordEditor, GuitarChordLibrary, GuitarPosition,
    PositionOrigin, SongGuitarChords,
};
pub use guitar_chords::{ChordDiagramStrip, GuitarChord, GuitarChords};
pub use guitar_split::{GuitarSplit, GuitarSplitResult};
pub use key_rules::KeyRules;
pub use level_meter::{LevelMeterRules, LevelZone, MeterChannel};
pub use library::{
    LibraryRules, ReleaseNote, SongFolder, SongSortField, SongSortKey, SongSortRules, UpdateRules, WhatsNewRules,
};
pub use lyrics::{
    FoundLyrics, LRCLib, LRCLibResult, LineTime, LyricCell, LyricLine, LyricRow, LyricWord, LyricsFile, LyricsJob,
    LyricsLayout, LyricsPart, LyricsSource,
};
pub use lyrics_docx::{DocxRow, LyricsDocx, LyricsDocxOptions};
pub use lyrics_edit::{ChordId, ChordPlace, DraftChord, DraftLine, LineId, LyricsDraft, LyricsEdit};
pub use lyrics_sheet::{LyricsSheet, SheetBlock, SheetChord};
pub use mix_rules::MixRules;
pub use peaks::{Peaks, PeaksBuilder};
pub use playback_speed::PlaybackSpeed;
pub use preset::{SeparationPreset, SeparationState, SeparationStep};
pub use sections::{SectionKind, SectionRules, SectionsFile, SongSection};
pub use stem_kind::StemKind;
pub use tempo::{Beat, BeatsFile, LoopRegion, MetronomeSound, TempoJob, TempoRules};
pub use timeline::TimelineWindow;
pub use tuner_engine::{TunerAdvice, TunerEngine, TunerNeedle, TunerNeedleSpring};
pub use tuner_headstock::{HeadstockPlace, HeadstockStep, TunerHeadstock};
pub use tuner_pitch::{TunerChime, TunerFilter, TunerListener, TunerPitch, TunerReading};
pub use tuner_tuning::{InstrumentTuning, TunerInstrument, TunerString};
pub use worker_protocol::{SeparationProgress, WorkerEvent, WorkerFailure, WorkerJob, WorkerStep};
