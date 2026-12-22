//! The tuner's instruments and tunings, from FretBinder's `InstrumentTuning.swift`. Port of `TunerTuning.swift`.

/// The instruments the tuner tunes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunerInstrument {
    Guitar,
    Ukulele,
}

/// One string of a tuning, with the pitch it is tuned to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TunerString {
    /// 1 is the highest string, up to 6 (guitar) or 4 (ukulele).
    pub number: usize,
    /// "E", "F♯", "B♭".
    pub note: &'static str,
    pub octave: i32,
    /// In Hz, with A4 at 440.
    pub frequency: f64,
}

impl TunerString {
    /// The same string of the same pitch.
    pub fn is(&self, other: &TunerString) -> bool {
        (self.number, self.note, self.octave) == (other.number, other.note, other.octave)
    }
}

/// A tuning of the guitar or the ukulele.
#[derive(Debug, PartialEq)]
pub struct InstrumentTuning {
    /// Kept in the settings.
    pub id: &'static str,
    pub instrument: TunerInstrument,
    /// In English; the app translates it.
    pub name: &'static str,
    /// The notes, lowest string first: "EADGBE". Empty when the name says them.
    pub notes: &'static str,
    /// From string 6 (or 4) to string 1.
    pub strings: &'static [TunerString],
}

const fn string(number: usize, note: &'static str, octave: i32, frequency: f64) -> TunerString {
    TunerString { number, note, octave, frequency }
}

impl InstrumentTuning {
    /// The string whose pitch is nearest to a frequency, in cents.
    pub fn closest_string(&self, frequency: f64) -> Option<TunerString> {
        if !(frequency > 20.0) {
            return None;
        }
        let distance = |string: &TunerString| (string.frequency / frequency).log2().abs();
        self.strings.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).copied()
    }

    /// The guitar's 12, the standard one first.
    pub fn guitar() -> &'static [InstrumentTuning] {
        &ALL[..GUITARS]
    }

    pub fn ukulele() -> &'static [InstrumentTuning] {
        &ALL[GUITARS..]
    }

    pub fn all() -> &'static [InstrumentTuning] {
        &ALL
    }

    pub fn standard() -> &'static InstrumentTuning {
        &ALL[0]
    }

    /// The tuning with this id, the guitar's standard one without it.
    pub fn named(id: &str) -> &'static InstrumentTuning {
        ALL.iter().find(|tuning| tuning.id == id).unwrap_or(Self::standard())
    }
}

const GUITARS: usize = 12;

static ALL: [InstrumentTuning; 16] = [
    InstrumentTuning {
        id: "guitar_standard",
        instrument: TunerInstrument::Guitar,
        name: "Standard",
        notes: "EADGBE",
        strings: &[
            string(6, "E", 2, 82.4069),
            string(5, "A", 2, 110.0),
            string(4, "D", 3, 146.8324),
            string(3, "G", 3, 195.9977),
            string(2, "B", 3, 246.9417),
            string(1, "E", 4, 329.6276),
        ],
    },
    InstrumentTuning {
        id: "guitar_drop_d",
        instrument: TunerInstrument::Guitar,
        name: "Drop D",
        notes: "DADGBE",
        strings: &[
            string(6, "D", 2, 73.4162),
            string(5, "A", 2, 110.0),
            string(4, "D", 3, 146.8324),
            string(3, "G", 3, 195.9977),
            string(2, "B", 3, 246.9417),
            string(1, "E", 4, 329.6276),
        ],
    },
    InstrumentTuning {
        id: "guitar_double_drop_d",
        instrument: TunerInstrument::Guitar,
        name: "Double Drop D",
        notes: "DADGBD",
        strings: &[
            string(6, "D", 2, 73.4162),
            string(5, "A", 2, 110.0),
            string(4, "D", 3, 146.8324),
            string(3, "G", 3, 195.9977),
            string(2, "B", 3, 246.9417),
            string(1, "D", 4, 293.6648),
        ],
    },
    InstrumentTuning {
        id: "guitar_dadgad",
        instrument: TunerInstrument::Guitar,
        name: "DADGAD",
        notes: "",
        strings: &[
            string(6, "D", 2, 73.4162),
            string(5, "A", 2, 110.0),
            string(4, "D", 3, 146.8324),
            string(3, "G", 3, 195.9977),
            string(2, "A", 3, 220.0),
            string(1, "D", 4, 293.6648),
        ],
    },
    InstrumentTuning {
        id: "guitar_open_d",
        instrument: TunerInstrument::Guitar,
        name: "Open D",
        notes: "DADF♯AD",
        strings: &[
            string(6, "D", 2, 73.4162),
            string(5, "A", 2, 110.0),
            string(4, "D", 3, 146.8324),
            string(3, "F♯", 3, 184.9972),
            string(2, "A", 3, 220.0),
            string(1, "D", 4, 293.6648),
        ],
    },
    InstrumentTuning {
        id: "guitar_open_g",
        instrument: TunerInstrument::Guitar,
        name: "Open G",
        notes: "DGDGBD",
        strings: &[
            string(6, "D", 2, 73.4162),
            string(5, "G", 2, 97.9989),
            string(4, "D", 3, 146.8324),
            string(3, "G", 3, 195.9977),
            string(2, "B", 3, 246.9417),
            string(1, "D", 4, 293.6648),
        ],
    },
    InstrumentTuning {
        id: "guitar_open_e",
        instrument: TunerInstrument::Guitar,
        name: "Open E",
        notes: "EBEG♯BE",
        strings: &[
            string(6, "E", 2, 82.4069),
            string(5, "B", 2, 123.4708),
            string(4, "E", 3, 164.8138),
            string(3, "G♯", 3, 207.6523),
            string(2, "B", 3, 246.9417),
            string(1, "E", 4, 329.6276),
        ],
    },
    InstrumentTuning {
        id: "guitar_open_a",
        instrument: TunerInstrument::Guitar,
        name: "Open A",
        notes: "EAEAC♯E",
        strings: &[
            string(6, "E", 2, 82.4069),
            string(5, "A", 2, 110.0),
            string(4, "E", 3, 164.8138),
            string(3, "A", 3, 220.0),
            string(2, "C♯", 4, 277.1826),
            string(1, "E", 4, 329.6276),
        ],
    },
    InstrumentTuning {
        id: "guitar_half_step_down",
        instrument: TunerInstrument::Guitar,
        name: "Half Step Down",
        notes: "E♭A♭D♭G♭B♭E♭",
        strings: &[
            string(6, "E♭", 2, 77.7817),
            string(5, "A♭", 2, 103.8262),
            string(4, "D♭", 3, 138.5913),
            string(3, "G♭", 3, 184.9972),
            string(2, "B♭", 3, 233.0819),
            string(1, "E♭", 4, 311.1270),
        ],
    },
    InstrumentTuning {
        id: "guitar_full_step_down",
        instrument: TunerInstrument::Guitar,
        name: "Full Step Down",
        notes: "DGCFAD",
        strings: &[
            string(6, "D", 2, 73.4162),
            string(5, "G", 2, 97.9989),
            string(4, "C", 3, 130.8128),
            string(3, "F", 3, 174.6141),
            string(2, "A", 3, 220.0),
            string(1, "D", 4, 293.6648),
        ],
    },
    InstrumentTuning {
        id: "guitar_drop_c",
        instrument: TunerInstrument::Guitar,
        name: "Drop C",
        notes: "CGCFAD",
        strings: &[
            string(6, "C", 2, 65.4064),
            string(5, "G", 2, 97.9989),
            string(4, "C", 3, 130.8128),
            string(3, "F", 3, 174.6141),
            string(2, "A", 3, 220.0),
            string(1, "D", 4, 293.6648),
        ],
    },
    InstrumentTuning {
        id: "guitar_open_c",
        instrument: TunerInstrument::Guitar,
        name: "Open C",
        notes: "CGCGCE",
        strings: &[
            string(6, "C", 2, 65.4064),
            string(5, "G", 2, 97.9989),
            string(4, "C", 3, 130.8128),
            string(3, "G", 3, 195.9977),
            string(2, "C", 4, 261.6256),
            string(1, "E", 4, 329.6276),
        ],
    },
    InstrumentTuning {
        id: "ukulele_standard",
        instrument: TunerInstrument::Ukulele,
        name: "Standard (High G)",
        notes: "GCEA",
        strings: &[
            string(4, "G", 4, 391.9954),
            string(3, "C", 4, 261.6256),
            string(2, "E", 4, 329.6276),
            string(1, "A", 4, 440.0),
        ],
    },
    InstrumentTuning {
        id: "ukulele_low_g",
        instrument: TunerInstrument::Ukulele,
        name: "Low G",
        notes: "GCEA",
        strings: &[
            string(4, "G", 3, 195.9977),
            string(3, "C", 4, 261.6256),
            string(2, "E", 4, 329.6276),
            string(1, "A", 4, 440.0),
        ],
    },
    InstrumentTuning {
        id: "ukulele_d_tuning",
        instrument: TunerInstrument::Ukulele,
        name: "D Tuning (Canadian)",
        notes: "ADF♯B",
        strings: &[
            string(4, "A", 4, 440.0),
            string(3, "D", 4, 293.6648),
            string(2, "F♯", 4, 369.9944),
            string(1, "B", 4, 493.8833),
        ],
    },
    InstrumentTuning {
        id: "ukulele_baritone",
        instrument: TunerInstrument::Ukulele,
        name: "Baritone",
        notes: "DGBE",
        strings: &[
            string(4, "D", 3, 146.8324),
            string(3, "G", 3, 195.9977),
            string(2, "B", 3, 246.9417),
            string(1, "E", 4, 329.6276),
        ],
    },
];
