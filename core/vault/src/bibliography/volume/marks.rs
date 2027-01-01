//! Read marks at the top level only. Parentheses around a series, an
//! edition, or a bonus can themselves contain numbers and parentheses.
use super::{BRACKETS, Mark, SEPARATOR, ambiguous, number};
use crate::identity::{COLLECTIONS, title_edition};

const SERIES_WORDS: &[&str] = &["文庫", "新書", "シリーズ", "ブックス", "叢書"];

fn series(text: &str) -> bool {
    SERIES_WORDS
        .iter()
        .chain(&["別冊", "公式テキスト", "シナリオ集"])
        .any(|word| text.contains(word))
}

// These endings only identify a separate phrase before a code. Inside a
// title, words like コミックス say nothing about a following volume.
fn imprint(word: &str) -> bool {
    COLLECTIONS
        .iter()
        .chain(&[
            "シリーズ",
            "コミックス",
            "ノベルス",
            "ノベルズ",
            "ノベル",
            "KC",
        ])
        .any(|suffix| word.ends_with(suffix))
}

/// Before the catalogue answers, a separate imprint and code are not enough
/// to remove text, but neither is the code evidence of a volume. Require a
/// work before the imprint: `自然解体新書 2` still names volume 2.
pub(super) fn work_text(title: &str) -> &str {
    let Some((head, code)) = title.rsplit_once(' ') else {
        return title;
    };
    if !code.ends_with(|c: char| c.is_ascii_digit())
        || !(code.bytes().all(|b| b.is_ascii_digit()) || code.contains('-'))
    {
        return title;
    }
    let head = head.strip_suffix(';').unwrap_or(head).trim_end();
    let Some((work, name)) = head.rsplit_once(' ') else {
        return title;
    };
    if !work.ends_with(" :") && imprint(name) {
        work
    } else {
        title
    }
}

fn bracketed<'a>(before: &'a str, tail: &'a str, end: char) -> Option<Mark<'a>> {
    let (value, after) = tail.split_once(end)?;
    if number(value).is_none() || ambiguous(value, "") {
        return None;
    }
    // A catalogue puts the part that a volume holds right after its number, as
    // `失われた時を求めて 10(第5篇)`.
    if value.starts_with('第')
        && value.ends_with(['編', '篇'])
        && before.rsplit_once(' ').is_some_and(|(_, number)| {
            !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return None;
    }
    // A number printed between a subtitle and its named collection is a
    // collection number, unlike a volume marker on the main title.
    if before.contains(SEPARATOR) && value.bytes().all(|c| c.is_ascii_digit()) && series(after) {
        return None;
    }
    Some(Mark {
        before,
        value,
        after,
    })
}

fn attached<'a>(before: &'a str, tail: &'a str) -> Option<Mark<'a>> {
    // A short suffix on a Japanese name can introduce a part title. Do not
    // split model numbers, years, or a bare number embedded in a word.
    if !before.ends_with(|c| matches!(c,'ァ'..='ヿ'|'一'..='龯')) {
        return None;
    }
    let end = tail
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(tail.len());
    let (value, after) = tail.split_at(end);
    if end > 2
        || (!after.starts_with([' ', '('])
            && !(after.is_empty() && before.ends_with("ルールブック")))
        || series(before)
    {
        return None;
    }
    Some(Mark {
        before,
        value,
        after,
    })
}

fn book_section<'a>(title: &'a str, before: &'a str) -> Option<Mark<'a>> {
    let (stem, digits) = before.rsplit_once(' ')?;
    let (head, prefix) = stem.rsplit_once(' ')?;
    if !prefix.eq_ignore_ascii_case("book") || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let rest = &title[head.len() + 1..];
    let (value, after) = rest.split_once(SEPARATOR).unwrap_or((rest, ""));
    Some(Mark {
        before: head,
        value,
        after,
    })
}

fn prefix(s: &str) -> bool {
    s.eq_ignore_ascii_case("vol.") || s.eq_ignore_ascii_case("part")
}

fn token<'a>(before: &'a str, tail: &'a str) -> Option<Mark<'a>> {
    if before.rsplit(' ').next().is_some_and(prefix) {
        return None;
    }
    let tail = tail.trim_start();
    let first = tail.find([' ', '(']).unwrap_or(tail.len());
    let end = if prefix(&tail[..first]) && tail[first..].starts_with(' ') {
        let next = &tail[first + 1..];
        first + 1 + next.find([' ', '(']).unwrap_or(next.len())
    } else {
        first
    };
    let (value, after) = tail.split_at(end);
    if ambiguous(value, after.trim_start()) || number(value).is_none() {
        return None;
    }
    if value.bytes().all(|b| b.is_ascii_digit())
        && before
            .rsplit_once(SEPARATOR)
            .is_some_and(|(_, sub)| series(sub))
    {
        return None;
    }
    Some(Mark {
        before,
        value,
        after,
    })
}

fn candidate(title: &str, at: usize, c: char) -> Option<Mark<'_>> {
    let (before, tail) = title.split_at(at);
    if c.is_ascii_digit() {
        return attached(before, tail);
    }
    if c == ' '
        && matches!(tail.split_whitespace().next(), Some("前編" | "後編"))
        && let Some(section) = book_section(title, before)
    {
        return Some(section);
    }
    if matches!(c, 'v' | 'V') && !tail.get(..4).is_some_and(prefix) {
        return None;
    }
    if matches!(c, ' ' | '第' | 'Ⅰ'..='Ⅻ' | 'v' | 'V') {
        token(before, tail)
    } else {
        None
    }
}

pub(super) fn locate(title: &str) -> Option<Mark<'_>> {
    let mut depth = 0usize;
    for (at, c) in title.char_indices().rev() {
        if at == 0 {
            break;
        }
        if BRACKETS.iter().any(|&(_, close)| c == close) {
            depth += 1;
            continue;
        }
        let found = if let Some(&(_, end)) = BRACKETS.iter().find(|&&(open, _)| c == open) {
            depth = depth.saturating_sub(1);
            if depth > 0 {
                continue;
            }
            bracketed(&title[..at], &title[at + c.len_utf8()..], end)
        } else if depth == 0 {
            candidate(title, at, c)
        } else {
            None
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn collection_note(text: &str) -> bool {
    series(text)
        || text.trim_end_matches(')').split_whitespace().any(|word| {
            word.split_once('-').is_some_and(|(a, b)| {
                !a.is_empty()
                    && !b.is_empty()
                    && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())
            })
        })
}

fn tail_part<'a>(mark: &Mark<'a>) -> Option<&'a str> {
    let tail = mark.after.trim().trim_start_matches(':').trim();
    if tail.is_empty() {
        // A closing wave marks the end of a subtitle before the volume.
        let (_, sub) = mark.before.rsplit_once(SEPARATOR)?;
        return sub.trim().strip_suffix('〜').filter(|s| !s.is_empty());
    }
    // A store may repeat after the volume the series it files the book under, as
    // `修道女フィデルマ 憐れみをなす者〈上〉修道女フィデルマ`: no part of the volume.
    if tail.starts_with(['(', '[', '【'])
        || title_edition(tail).is_some()
        || !tail.chars().any(char::is_alphanumeric)
        || mark.before.split_whitespace().any(|word| word == tail)
    {
        return None;
    }
    if let Some((part, annotation)) = tail.split_once(" (")
        && collection_note(annotation)
    {
        return mark.after.trim_start().starts_with(':').then_some(part);
    }
    Some(tail)
}

pub(super) fn detected_part<'a>(title: &'a str, mark: Option<&Mark<'a>>) -> Option<&'a str> {
    if let Some(part) = mark.and_then(tail_part) {
        return Some(part);
    }
    let last = if let Some((_, rest)) = title.rsplit_once('《') {
        rest.split_once('》')?.0
    } else {
        title.rsplit_once(' ')?.1
    };
    (last.ends_with('編')
        && !last.ends_with("改訂編")
        && !last.ends_with("総集編")
        && number(last).is_none())
    .then_some(last)
}
