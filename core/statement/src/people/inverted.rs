//! Names written around a comma, as `Thomas, David`, in the order and with the marks a book prints.

use crate::text::{is_hangul, is_japanese, is_katakana, tidy};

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

/// The words that end the time a person lived in, when a heading knows no year.
const AGES: [&str; 7] = ["時代", "前期", "中期", "後期", "初期", "末期", "頃"];

/// Whether a part of a catalogue heading tells when the person lived, as `1951-`, `552-479B. C`,
/// `pub. 1888` or `平安中期`.
#[must_use]
pub fn is_lifetime(part: &str) -> bool {
    part.contains(|character: char| character.is_ascii_digit())
        || AGES.iter().any(|age| part.ends_with(age))
}

/// The given name in the part of a catalogue heading behind the family name: none when that part
/// tells when the person lived. The comma before the years may be missing, as in
/// `武田, 友紀 1983-`.
fn given_name(part: &str) -> Option<&str> {
    let Some(year) = part.find(|character: char| character.is_ascii_digit()) else {
        return (!is_lifetime(part)).then_some(part);
    };
    let (name, _) = part[..year].rsplit_once(' ')?;
    // The abbreviations before a year, as in `pub. 1888`, name nobody.
    (!name.starts_with(|character: char| character.is_ascii_lowercase())).then_some(name)
}

/// A part of a catalogue heading without the remark in brackets behind it: a place, a year or the
/// fuller form of the name, as in `石山寺 (大津市)` or `Mark (W. Mark)`.
fn unremarked(part: &str) -> &str {
    part.strip_suffix(')')
        .and_then(|part| part.rsplit_once('('))
        .map(|(name, _)| name.trim_end())
        .filter(|name| !name.is_empty())
        .unwrap_or(part)
}

/// Whether the letters of a name are those of a foreign one, which has the given name first. A
/// Japanese, Chinese or Korean name may be written in katakana too, but without the marks and
/// initials inside its parts that `ロバート・C.` has.
fn foreign(family: &str, given: &str) -> bool {
    let mut letters = family.chars().chain(given.chars());
    if transcribed(family, given) {
        !letters.all(is_katakana)
    } else {
        !letters.any(|character| is_japanese(character) || is_hangul(character))
    }
}

/// The name of a catalogue heading, as `Family, Given (fuller form), 1951-` of the National Diet
/// Library, without what tells the person from others of the name: years, a title or a place.
/// Other catalogues also part a Japanese name with a slash, as in `大和/和紀`. A catalogue turns
/// foreign names around, which its letters do not always tell, as in `クリスティ, アガサ` beside
/// `フクイ, サチヨ`; the order in which the book prints the name decides, where `printed` knows it.
pub(super) fn from_catalogue(heading: &str, printed: impl Fn(&str) -> bool) -> String {
    let (suffixes, parts) = parted(heading);
    let mut parts = parts.into_iter().map(unremarked);
    let family = parts.next().unwrap_or_default();
    let name = match parts.next().and_then(given_name) {
        Some(given) => {
            let kept = format!("{family} {given}");
            let turned = turned(family, given);
            if !printed(&kept) && (foreign(family, given) || printed(&turned)) {
                turned
            } else {
                kept
            }
        }
        None if family.chars().all(|c| c == '/' || is_japanese(c)) => family.replace('/', " "),
        None => family.to_owned(),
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
