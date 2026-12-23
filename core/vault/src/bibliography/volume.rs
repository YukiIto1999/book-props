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

fn number(word: &str) -> Option<Cow<'_, str>> {
    let inner = word.trim_end_matches(['巻', '編']);
    if matches!(inner, "上" | "中" | "下" | "前" | "後") {
        return Some(inner.into());
    }
    if let Some((prefix, suffix)) = inner.split_once(' ')
        && prefix.eq_ignore_ascii_case("part")
        && !suffix.contains(' ')
    {
        return number(suffix).map(|n| format!("part {n}").into());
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
    if let Some(i) = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十"]
        .iter()
        .position(|&v| v == digits)
    {
        return Some((i + 1).to_string().into());
    }
    match digits {
        "壱" | "壹" => Some("1".into()),
        "弐" | "貳" => Some("2".into()),
        "参" | "參" => Some("3".into()),
        _ => roman(digits).map(|n| n.to_string().into()),
    }
}

pub(crate) fn canonical(value: &str) -> Cow<'_, str> {
    if let Some(n) = number(value.trim_matches(['(', ')', '[', ']', '〈', '〉'])) {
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
        let mark = locate(work);
        // NDL also supplies "2 (部編名)" as a single volume field.
        let composite = volume.and_then(|v| v.strip_suffix(')')?.split_once(" ("));
        let explicit = present(composite.map(|(v, _)| v).or(volume));
        // Some catalogues use the volume slot for an edition statement. Keep
        // it in the displayed title, but not in the volume identity.
        let edition = explicit.as_deref().is_some_and(is_edition);
        let volume = explicit.or_else(|| mark.as_ref().map(|m| m.value.to_owned()));
        let part_title = present(part.or(composite.map(|(_, p)| p)))
            .or_else(|| detected_part(work, mark.as_ref()).map(str::to_owned))
            .filter(|part| Some(part) != volume.as_ref());
        if let Some(value) = &volume
            && mark.is_none()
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
            volume: if edition { None } else { volume },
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
    let mark = locate(work);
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
        if mark.is_none() && number(v.trim_matches(['[', ']', '(', ')'])).is_none() {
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
