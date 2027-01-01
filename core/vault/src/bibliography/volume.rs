//! A heading keeps the source spelling for display. Only the comparison key
//! equates volume notations. Never interpret edition labels or series numbers.
use std::borrow::Cow;
use unicode_normalization::UnicodeNormalization;

use super::{present, text::SEPARATOR, tidy_title};
use crate::identity::title_key;

pub(super) struct Heading {
    pub title: String,
    pub volume: Option<String>,
    pub part_title: Option<String>,
}

fn roman(text: &str) -> Option<u32> {
    if text.is_empty() || !text.chars().all(|c| "IVXⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩⅪⅫ".contains(c))
    {
        return None;
    }
    let folded: String = text.nfkc().collect();
    let mut rest = folded.as_str();
    let mut n = 0;
    for (one, five, ten, scale) in [("X", "L", "C", 10), ("I", "V", "X", 1)] {
        if let Some(tail) = rest.strip_prefix(one).and_then(|s| s.strip_prefix(ten)) {
            n += scale * 9;
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix(one).and_then(|s| s.strip_prefix(five)) {
            n += scale * 4;
            rest = tail;
        } else {
            if let Some(tail) = rest.strip_prefix(five) {
                n += scale * 5;
                rest = tail;
            }
            for _ in 0..3 {
                let Some(tail) = rest.strip_prefix(one) else {
                    break;
                };
                n += scale;
                rest = tail;
            }
        }
    }
    rest.is_empty().then_some(n)
}

fn kanji_digit(text: &str) -> Option<u32> {
    const DIGITS: [&str; 10] = [
        "〇",
        "一壱壹",
        "二弐貳",
        "三参參",
        "四肆",
        "五伍",
        "六陸",
        "七漆",
        "八捌",
        "九玖",
    ];
    let mut chars = text.chars();
    let digit = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    (0..)
        .zip(DIGITS)
        .find_map(|(value, forms)| forms.contains(digit).then_some(value))
}

/// The number written in kanji below a hundred, as `三`, `二十一` or `弐`.
pub(crate) fn kanji_number(text: &str) -> Option<u32> {
    let Some((tens, ones)) = text.split_once(['十', '拾']) else {
        return kanji_digit(text);
    };
    let tens = if tens.is_empty() {
        1
    } else {
        kanji_digit(tens)?
    };
    let ones = if ones.is_empty() {
        0
    } else {
        kanji_digit(ones)?
    };
    Some(tens * 10 + ones)
}

/// The pairs that can enclose a volume.
const BRACKETS: [(char, char); 5] = [
    ('(', ')'),
    ('[', ']'),
    ('〈', '〉'),
    ('【', '】'),
    ('《', '》'),
];

/// The text without the pair of brackets that encloses all of it, if one does.
fn bare(text: &str) -> &str {
    BRACKETS
        .iter()
        .find_map(|&(open, close)| text.strip_prefix(open)?.strip_suffix(close))
        .unwrap_or(text)
}

/// What may follow the number of a volume.
const COUNTERS: [char; 3] = ['巻', '編', '篇'];

/// The volume that a word states, however it is written: `3` for `第三巻`, `#3` or `Ⅲ`.
pub(crate) fn number(word: &str) -> Option<Cow<'_, str>> {
    let inner = word.trim_end_matches(COUNTERS);
    if matches!(inner, "上" | "中" | "下" | "前" | "後") {
        return Some(inner.into());
    }
    if let Some((prefix, suffix)) = inner.split_once(' ')
        && prefix.eq_ignore_ascii_case("part")
        && !suffix.contains(' ')
    {
        return number(suffix);
    }
    if let Some((prefix, suffix)) = word.split_at_checked(4)
        && prefix.eq_ignore_ascii_case("book")
    {
        let rest = suffix.trim_start();
        let digits = rest.trim_end_matches(['前', '後', '編']).trim_end();
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return Some(format!("book{digits}{}", rest[digits.len()..].trim_start()).into());
        }
    }
    let digits = inner
        .strip_prefix(['第', '#'])
        .or_else(|| {
            let (prefix, rest) = inner.split_at_checked(4)?;
            prefix
                .eq_ignore_ascii_case("vol.")
                .then(|| rest.trim_start())
        })
        .unwrap_or(inner);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        let value = digits.trim_start_matches('0');
        return Some(if value.is_empty() { "0" } else { value }.into());
    }
    // Alone, `陸` and `漆` are the land and lacquer: `陸編` beside `海編` is no volume 6.
    if matches!(digits, "陸" | "漆") {
        return None;
    }
    kanji_number(digits)
        .or_else(|| roman(digits))
        .map(|n| n.to_string().into())
}

pub(crate) fn canonical(value: &str) -> Cow<'_, str> {
    if let Some(n) = number(bare(value)) {
        return n;
    }
    // A year range or a year and its terms may be punctuated differently.
    if value.contains('年')
        || value.split_once(['〜', '-', '~']).is_some_and(|(a, b)| {
            a.len() == 4 && b.len() == 4 && a.bytes().chain(b.bytes()).all(|b| b.is_ascii_digit())
        })
    {
        return value
            .chars()
            .filter(|c| !matches!(c, ' ' | '・' | '〈' | '〉'))
            .map(|c| if matches!(c, '〜' | '~') { '-' } else { c })
            .collect::<String>()
            .into();
    }
    value.into()
}

struct Mark<'a> {
    before: &'a str,
    value: &'a str,
    after: &'a str,
}

// A bare token inside a name can be a version or an initial, not a volume.
fn ambiguous(value: &str, after: &str) -> bool {
    (value.len() >= 4 && value.bytes().all(|b| b.is_ascii_digit()))
        || (!after.is_empty()
            && !after.starts_with([':', '('])
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || b"IVX".contains(&b))
            && crate::identity::title_edition(after).is_none())
}

mod marks;
use marks::{detected_part, locate, work_text};

/// The mark that states the volume of the field, if there is one. Another number, as in
/// `Windows 11` beside the volume `上`, belongs to the title.
fn own_mark<'a>(title: &'a str, volume: Option<&str>) -> Option<Mark<'a>> {
    locate(title).filter(|mark| volume.is_none_or(|v| canonical(v) == canonical(mark.value)))
}

// A catalogue field can identify a volume that the free-text parser cannot
// infer. Keep that spelling in place, without treating digits in 1Q84 as a mark.
fn includes_volume(title: &str, volume: &str) -> bool {
    !volume.is_empty()
        && title.match_indices(volume).any(|(at, _)| {
            let left = &title[..at];
            let right = &title[at + volume.len()..];
            !(volume.starts_with(|c: char| c.is_ascii_alphanumeric())
                && left.ends_with(|c: char| c.is_ascii_alphanumeric())
                || volume.ends_with(|c: char| c.is_ascii_alphanumeric())
                    && right.starts_with(|c: char| c.is_ascii_alphanumeric()))
        })
}

pub(super) fn is_edition(value: &str) -> bool {
    crate::identity::title_edition(value).is_some()
        || value
            .strip_suffix("年版")
            .is_some_and(|year| year.len() == 4 && year.bytes().all(|c| c.is_ascii_digit()))
}

impl Heading {
    pub fn new(mut title: String, volume: Option<&str>, part: Option<&str>) -> Self {
        let work = work_text(&title);
        // NDL also supplies "2 (部編名)" as a single volume field.
        let composite = volume.and_then(|v| v.strip_suffix(')')?.split_once(" ("));
        let stated = present(composite.map(|(v, _)| v).or(volume));
        // Some catalogues use the volume slot for an edition statement. Keep
        // it in the displayed title, but not in the volume identity.
        let edition = stated.as_deref().is_some_and(is_edition);
        let volume = stated.as_deref().filter(|_| !edition);
        let mark = own_mark(work, volume);
        let volume = volume
            .or_else(|| mark.as_ref().map(|m| m.value))
            .map(str::to_owned);
        let part_title = present(part.or(composite.map(|(_, p)| p)))
            .or_else(|| detected_part(work, mark.as_ref()).map(str::to_owned))
            .filter(|part| Some(part) != volume.as_ref());
        if let Some(value) = &stated
            && (edition || mark.is_none())
            && !includes_volume(&title, value)
            && !title.is_empty()
        {
            title.push(' ');
            if matches!(value.as_str(), "上" | "中" | "下" | "前" | "後") {
                title.push('(');
                title.push_str(value);
                title.push(')');
            } else {
                title.push_str(value);
            }
        }
        if let Some(value) = &part_title
            && !title.contains(value)
            && !title.is_empty()
        {
            title.push_str(SEPARATOR);
            title.push_str(value);
        }
        Self {
            title,
            volume,
            part_title,
        }
    }
}

fn append_volume(key: &mut String, value: &str) {
    key.push('(');
    key.push_str(&canonical(value));
    key.push(')');
}

/// Put the volume at the same boundary even if one title places it after
/// the subtitle. Legacy notes without structured fields use the same parser.
pub(crate) fn heading_key(title: &str, volume: Option<&str>, part: Option<&str>) -> String {
    let tidied = tidy_title(title);
    let work = work_text(&tidied);
    let mark = own_mark(work, volume);
    let mut key = if let Some(m) = &mark {
        let mut stem = title_key(m.before);
        if !m.after.is_empty() {
            stem.push_str(&title_key(m.after.trim_start().trim_start_matches(':')));
        }
        stem
    } else {
        title_key(work)
    };
    if let Some(part) = part {
        let suffix = title_key(part);
        if !key.contains(&suffix) {
            key.push_str(&suffix);
        }
    }
    if let Some(v) = volume.or_else(|| mark.as_ref().map(|m| m.value))
        && (mark.is_some() || !includes_volume(&tidied, v))
    {
        if mark.is_none() && number(bare(v)).is_none() {
            // Named volumes (e.g. 入門編) read like ordinary words on a
            // store page, even when a catalogue puts them in its volume field.
            if let Some(inner) = locate(v) {
                key.push_str(&title_key(inner.before));
                key.push_str(&title_key(inner.after));
                append_volume(&mut key, inner.value);
            } else {
                key.push_str(&title_key(v));
            }
        } else {
            append_volume(&mut key, v);
        }
    }
    if work.len() != tidied.len() {
        key.push_str(&title_key(&tidied[work.len()..]));
    }
    key
}

/// The volume that a word of a key states, in capitals as a Roman numeral needs. A key has no
/// space in `PART2`.
fn key_number(word: &str) -> Option<Cow<'_, str>> {
    let word = bare(word);
    number(word.strip_prefix("PART").unwrap_or(word))
}

/// Whether two pieces of a key run into one number or one Latin word.
fn joined(before: &str, after: &str) -> bool {
    before
        .chars()
        .next_back()
        .zip(after.chars().next())
        .is_some_and(|(a, b)| {
            a.is_ascii_digit() && b.is_ascii_digit()
                || a.is_ascii_alphabetic() && b.is_ascii_alphabetic()
        })
}

/// Whether the second key has the volume of the first inside its title, where the source wrote it
/// without spaces or in other brackets: `魔拳の騎士12` or `魔拳の騎士〈12〉` for `魔拳の騎士(12)`,
/// `魔拳の騎士12黄昏` for `魔拳の騎士黄昏(12)`. A bare `上` or `二` before another word is a part
/// of that word, as in `海上の物語` beside `海の物語(上)`.
fn runs_in(marked: &str, plain: &str) -> bool {
    let Some((head, tail)) = marked.rsplit_once(')') else {
        return false;
    };
    let Some((stem, volume)) = head.rsplit_once('(') else {
        return false;
    };
    let Some(plain) = plain.strip_suffix(tail) else {
        return false;
    };
    let Some(size) = plain.len().checked_sub(stem.len()) else {
        return false;
    };
    let mut at = 0;
    for (ours, theirs) in stem.chars().zip(plain.chars()) {
        if ours != theirs {
            return false;
        }
        at += ours.len_utf8();
        let (Some(word), Some(after)) = (plain.get(at..at + size), plain.get(at + size..)) else {
            continue;
        };
        if after == &stem[at..]
            && !joined(word, after)
            && (!after.starts_with(char::is_alphanumeric)
                || word.contains(|c: char| c.is_ascii_digit())
                || word.ends_with(COUNTERS)
                || bare(word) != word)
            && split_volume(&plain[..at + size])
                .is_some_and(|(before, found)| before.len() == at && found == volume)
        {
            return true;
        }
    }
    false
}

/// Whether two keys name one book, wherever their titles put spaces around the volume and however
/// each writes it.
pub(crate) fn same_heading(a: &str, b: &str) -> bool {
    a == b
        || a.chars().next() == b.chars().next()
            && (runs_in(a, b)
                || runs_in(b, a)
                || split_volume(a).is_some_and(|ours| split_volume(b) == Some(ours)))
}

/// The title with a space before the volume that it runs onto the title of the other key, as
/// `魔拳の騎士 下巻` for `魔拳の騎士下巻` beside `魔拳の騎士`, `魔拳の騎士(上)` or `魔拳の騎士黄昏(下)`,
/// and the part, unless that is the word with the volume, as `外伝後編`.
/// A title alone does not tell such a volume from the end of a word, as in `海上`.
pub(crate) fn volume_apart<'a>(
    title: &str,
    part: Option<&'a str>,
    other: &str,
) -> Option<(String, Option<&'a str>)> {
    let title = tidy_title(title);
    let states = |word: &str| key_number(&word.to_ascii_uppercase()).is_some();
    let mut next = 0;
    title.split([' ', '(']).find_map(|word| {
        let start = next;
        next += word.len() + 1;
        let (stem, _) = split_volume(word).filter(|_| !states(word))?;
        let at = start + stem.len();
        let rest = other.strip_prefix(title_key(&title[..at]).as_str())?;
        (rest.is_empty() || rest.starts_with('(') || rest.split(['(', ')']).any(states)).then(
            || {
                (
                    format!("{} {}", &title[..at], &title[at..]),
                    part.filter(|&part| part != word),
                )
            },
        )
    })
}

/// The volume that ends a key, in any notation, and the key before it.
pub(crate) fn split_volume(key: &str) -> Option<(&str, String)> {
    let capitals = key.to_ascii_uppercase();
    capitals.char_indices().skip(1).find_map(|(at, _)| {
        let (stem, word) = capitals.split_at(at);
        let volume = key_number(word).filter(|_| !joined(stem, word))?;
        Some((&key[..at], volume.into_owned()))
    })
}
