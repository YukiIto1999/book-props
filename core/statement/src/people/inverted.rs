//! Names written around a comma, as `Thomas, David`, in the order and with the marks a book prints.

use crate::text::{is_japanese, is_katakana, tidy};

/// Whether the parts write a foreign name as Japanese text does: in katakana, with at most
/// initials in Latin letters, as `マーチン` and `ロバート・C.`.
fn transcribed(first: &str, second: &str) -> bool {
    let transcribes = |character: char| {
        is_katakana(character)
            || character.is_ascii_uppercase()
            || matches!(character, '・' | '=' | '.' | ' ')
    };
    first.chars().any(is_katakana) && first.chars().chain(second.chars()).all(transcribes)
}

/// The two parts turned around: `David Thomas`, `マイケル・ポランニー` or `J.K.ローリング`.
fn turned(first: &str, second: &str) -> String {
    if !transcribed(first, second) {
        return format!("{second} {first}");
    }
    // Initials need no `・` after their dot, and one after a `・` no dot, as in
    // `ロバート・C・マーチン`.
    let second = match second.strip_suffix('.') {
        Some(initial) if initial.chars().rev().nth(1) == Some('・') => initial,
        _ => second,
    };
    let mark = if second.ends_with('.') { "" } else { "・" };
    format!("{second}{mark}{first}")
}

/// Whether a part of a catalogue heading is the years the person lived in, as `1951-`.
fn is_life_dates(part: &str) -> bool {
    part.contains(|character: char| character.is_ascii_digit())
        && part
            .chars()
            .all(|character| character.is_ascii_digit() || matches!(character, '-' | '?' | ' '))
}

/// The name of a catalogue heading, as `Family, Given (fuller form), 1951-` of the National Diet
/// Library. The catalogue turns foreign names around, which a book prints with the given name
/// first.
pub(super) fn from_catalogue(heading: &str) -> String {
    let (suffixes, parts) = parted(heading);
    let mut parts = parts.into_iter().filter(|part| !is_life_dates(part));
    let family = parts.next().unwrap_or_default();
    let Some(given) = parts.next() else {
        return closed(family.to_owned(), suffixes);
    };
    let given = given.split_once(" (").map_or(given, |(name, _)| name);
    let name = if transcribed(family, given) {
        turned(family, given)
    } else if family.chars().chain(given.chars()).any(is_japanese) {
        format!("{family} {given}")
    } else {
        parts.fold(turned(family, given), |name, part| format!("{name} {part}"))
    };
    closed(name, suffixes)
}

/// What stays behind the whole name wherever a source writes it, as `Jr.` of `Martin,Jr.,Bill`.
fn is_suffix(part: &str) -> bool {
    let bare = part.strip_suffix('.').unwrap_or(part);
    matches!(
        bare,
        "Jr" | "Sr" | "II" | "III" | "IV" | "2nd" | "3rd" | "4th" | "Inc" | "Ltd" | "LLC"
    ) || matches!(bare.as_bytes(), [b'0'..=b'9'])
}

/// The parts between the commas of a name: those that stay behind the whole of it, and the rest.
fn parted(name: &str) -> (Vec<&str>, Vec<&str>) {
    name.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .partition(|part| is_suffix(part))
}

/// The name of a store that turns every name around, a Japanese one too, as `Thomas,David` or
/// `雅章, 村上`. One that is not two parts and what stays behind them is as the store writes it.
pub(crate) fn from_listing(name: &str) -> String {
    let tidied = tidy(name);
    let (suffixes, parts) = parted(&tidied);
    let [first, second] = parts.as_slice() else {
        return tidied;
    };
    closed(turned(first, second), suffixes)
}

/// The name with what stays behind it, as `Bill Martin Jr.`.
fn closed(mut name: String, suffixes: Vec<&str>) -> String {
    for suffix in suffixes {
        name.push(' ');
        name.push_str(suffix);
    }
    name
}
