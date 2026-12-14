//! Text helpers that match Swift's `String` behavior: counts in characters
//! (grapheme clusters), words split on whitespace, case and accent folding.

use std::cmp::Ordering;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;

/// Characters as people see them, like Swift's `String.count`.
pub fn char_count(text: &str) -> usize {
    text.graphemes(true).count()
}

/// The first `count` characters.
pub fn prefix(text: &str, count: usize) -> &str {
    match text.grapheme_indices(true).nth(count) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

/// Splits at a place counted in characters, clamped to the text.
pub fn split_at_chars(text: &str, offset: usize) -> (&str, &str) {
    let head = prefix(text, offset);
    (head, &text[head.len()..])
}

/// The words of a text, split on any whitespace, without empty ones.
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// Lowercased, without accents: "Céline" → "celine".
pub fn fold(text: &str) -> String {
    text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

/// True when `needle` is in `haystack`, case and accents ignored.
pub fn contains_folded(haystack: &str, needle: &str) -> bool {
    fold(haystack).contains(&fold(needle))
}

/// True when `text` starts with `start`, case and accents ignored.
pub fn starts_with_folded(text: &str, start: &str) -> bool {
    fold(text).starts_with(&fold(start))
}

/// An order for names as people expect it, like Swift's `localizedStandardCompare`: case and accents
/// ignored, numbers by their value ("Song 2" before "Song 10"), then as written.
pub fn standard_compare(a: &str, b: &str) -> Ordering {
    numeric_compare(&fold(a), &fold(b)).then_with(|| a.cmp(b))
}

/// `a` against `b`, a run of digits against a run of digits by its value.
fn numeric_compare(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let run = |chars: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = chars.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (x, y) = (run(&mut a), run(&mut b));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
        }
    }
}
