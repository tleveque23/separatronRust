//! The headstock drawn under the tuner's gauge: its outline, and where each string and its button go. From
//! FretBinder's `TunerHeadstockView.swift`. Port of `TunerHeadstock.swift`. Places are fractions of the
//! drawing's size, from its top left corner.

use crate::tuner_headstock_paths as paths;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TunerHeadstock {
    #[default]
    Acoustic,
    Classical,
    Electric,
    Ukulele,
}

/// A place: x to the right, y down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadstockPlace {
    pub x: f64,
    pub y: f64,
}

const fn at(x: f64, y: f64) -> HeadstockPlace {
    HeadstockPlace { x, y }
}

/// A step of the outline, in points of `size`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeadstockStep {
    Move(HeadstockPlace),
    Line(HeadstockPlace),
    Curve(HeadstockPlace, HeadstockPlace, HeadstockPlace),
    Close,
}

impl TunerHeadstock {
    pub const ALL: [TunerHeadstock; 4] = [Self::Acoustic, Self::Classical, Self::Electric, Self::Ukulele];
    /// The ones a person chooses from; the ukulele has its own.
    pub const GUITARS: [TunerHeadstock; 3] = [Self::Acoustic, Self::Classical, Self::Electric];

    /// In English; the app translates it.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Acoustic => "Acoustic Guitar",
            Self::Classical => "Classical Guitar",
            Self::Electric => "Electric Guitar",
            Self::Ukulele => "Ukulele",
        }
    }

    /// The drawing's width and height.
    pub fn size(self) -> (f64, f64) {
        match self {
            Self::Acoustic => (53.0, 93.0),
            Self::Classical => (38.0, 92.0),
            Self::Electric => (41.0, 93.0),
            Self::Ukulele => (67.0, 92.0),
        }
    }

    pub fn aspect_ratio(self) -> f64 {
        self.size().0 / self.size().1
    }

    pub fn strings(self) -> usize {
        if self == Self::Ukulele { 4 } else { 6 }
    }

    /// How far the drawing sits right of the middle, in points: the electric one has all its buttons on the left.
    pub fn shift(self) -> f64 {
        if self == Self::Electric { 38.0 } else { 0.0 }
    }

    /// Where a string crosses the nut.
    pub fn nut(self, string: usize) -> HeadstockPlace {
        let (first, last, y) = match self {
            Self::Acoustic => (0.3302, 0.6660, 82.539 / 93.0),
            Self::Classical => (0.2895, 0.6842, 81.586 / 92.0),
            Self::Electric => (0.3220, 0.6780, 81.996 / 93.0),
            Self::Ukulele => (0.3701, 0.6239, 81.529 / 92.0),
        };
        let from_last = self.strings() as f64 - string as f64;
        at(first + from_last * (last - first) / (self.strings() - 1) as f64, y)
    }

    /// Where a string goes around its post.
    pub fn post(self, string: usize) -> HeadstockPlace {
        place(string, self.posts())
    }

    /// The middle of a string's button, beside its key.
    pub fn button(self, string: usize) -> HeadstockPlace {
        place(string, self.buttons())
    }

    /// From string 1.
    fn posts(self) -> &'static [HeadstockPlace] {
        match self {
            Self::Acoustic => {
                const {
                    &[
                        at(0.7312, 0.6081),
                        at(0.7125, 0.4228),
                        at(0.7361, 0.2354),
                        at(0.2609, 0.2354),
                        at(0.2845, 0.4228),
                        at(0.2658, 0.6081),
                    ]
                }
            }
            Self::Classical => {
                const {
                    &[
                        at(0.6825, 0.6399),
                        at(0.6655, 0.4109),
                        at(0.6583, 0.2228),
                        at(0.3400, 0.2228),
                        at(0.3328, 0.4109),
                        at(0.3158, 0.6399),
                    ]
                }
            }
            Self::Electric => {
                const {
                    &[
                        at(0.6488, 0.1377),
                        at(0.5782, 0.2483),
                        at(0.5055, 0.3570),
                        at(0.4379, 0.4633),
                        at(0.3682, 0.5690),
                        at(0.2947, 0.6757),
                    ]
                }
            }
            // The outer strings go to the keys nearest the nut.
            Self::Ukulele => {
                const { &[at(0.6322, 0.5791), at(0.6322, 0.2225), at(0.3630, 0.2225), at(0.3630, 0.5791)] }
            }
        }
    }

    /// From string 1.
    fn buttons(self) -> &'static [HeadstockPlace] {
        match self {
            Self::Acoustic => {
                const {
                    &[
                        at(1.15, 0.6081),
                        at(1.15, 0.4228),
                        at(1.15, 0.2354),
                        at(-0.15, 0.2354),
                        at(-0.15, 0.4228),
                        at(-0.15, 0.6081),
                    ]
                }
            }
            Self::Classical => {
                const {
                    &[
                        at(1.21, 0.6399),
                        at(1.21, 0.4109),
                        at(1.21, 0.2228),
                        at(-0.21, 0.2228),
                        at(-0.21, 0.4109),
                        at(-0.21, 0.6399),
                    ]
                }
            }
            Self::Electric => {
                const {
                    &[
                        at(0.11, 0.090),
                        at(0.04, 0.190),
                        at(-0.03, 0.292),
                        at(-0.10, 0.392),
                        at(-0.17, 0.490),
                        at(-0.23, 0.582),
                    ]
                }
            }
            Self::Ukulele => const { &[at(1.13, 0.5791), at(1.13, 0.2225), at(-0.13, 0.2225), at(-0.13, 0.5791)] },
        }
    }

    /// The height at which the drawing and its buttons fit in a room, for buttons this wide.
    pub fn height(self, width: f64, height: f64, button_width: f64) -> f64 {
        let xs = self.buttons().iter().map(|place| place.x);
        let left = xs.clone().fold(0.0, f64::min);
        let right = xs.fold(1.0, f64::max);
        let half = width / 2.0 - 4.0 - button_width / 2.0;
        let shift = self.shift();
        let by_width = ((half + shift) / (0.5 - left)).min((half - shift) / (right - 0.5)) / self.aspect_ratio();
        (height * 0.94).min(520.0).min(by_width).max(120.0)
    }

    /// The outline and the nut.
    pub fn outline(self) -> Vec<HeadstockStep> {
        let path = match self {
            Self::Acoustic => paths::ACOUSTIC,
            Self::Classical => paths::CLASSICAL,
            Self::Electric => paths::ELECTRIC,
            Self::Ukulele => paths::UKULELE,
        };
        path.split_inclusive(|c: char| c.is_ascii_alphabetic())
            .scan(' ', |command, part| {
                // Each part is the numbers of the command before it, then the next command.
                let numbers = part.trim_end_matches(|c: char| c.is_ascii_alphabetic());
                let step = step(*command, numbers);
                *command = part.chars().last().filter(char::is_ascii_alphabetic).unwrap_or(' ');
                Some((step, *command))
            })
            .flat_map(|(step, next)| [step, (next == 'Z').then_some(HeadstockStep::Close)])
            .flatten()
            .collect()
    }
}

fn place(string: usize, places: &[HeadstockPlace]) -> HeadstockPlace {
    places[string.clamp(1, places.len()) - 1]
}

fn step(command: char, numbers: &str) -> Option<HeadstockStep> {
    let values: Vec<f64> = numbers.split_whitespace().filter_map(|value| value.parse().ok()).collect();
    match (command, values.as_slice()) {
        ('M', &[x, y]) => Some(HeadstockStep::Move(at(x, y))),
        ('L', &[x, y]) => Some(HeadstockStep::Line(at(x, y))),
        ('C', &[ax, ay, bx, by, x, y]) => Some(HeadstockStep::Curve(at(ax, ay), at(bx, by), at(x, y))),
        _ => None,
    }
}
