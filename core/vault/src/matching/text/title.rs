//! A title in one spelling, and the notes a store puts around it.
use super::label::{joined_years, split_statement, year_volume};
use super::words::{spans, volume_word};
use super::{BRACKETS, SEPARATORS, collection, folded, is_kanji, key, length, opening};
use crate::bibliography::kanji_number;
use crate::identity::COLLECTIONS;
use book_props_statement::is_hyphen;
use std::ops::Range;

/// A long vowel mark between the endpoints of a date range is a dash, not part of the unit.
/// Leave it alone in words (including names containing digits).
///
/// A long vowel mark that ends a katakana word is optional, as `コンピュータ` and `コンピューター`
/// spell one word, and a store may write the dash closing `-エピローグ-` as one. Drop it unless
/// katakana follows, past any space: a listing may space words the catalogue runs together.
///
/// No word lengthens a kanji: the mark after one stands for the dash the catalogue writes, as
/// `海魔夜航ーレヴィアタンズ・ナイト` for `海魔夜航―レヴィアタンズ・ナイト`. None lengthens `ン`
/// either: there it stands for a hyphen, as in `セブンーイレブン`. Between other katakana a hyphen
/// reads as the mark instead, as an earlier version stored `ナヴィエ-ストークス方程式` with one.
pub(in crate::matching) fn title_text(text: &str) -> String {
    let katakana = |c: char| matches!(c, 'ァ'..='ヺ');
    let mut text = joined_years(era_digits(without_readings(&folded(text))));
    // Brackets around a half-year after the year are not a removable
    // store note: both halves carry the same year.
    if text.contains("半期") {
        for half in ["上半期", "下半期"] {
            for (open, close) in [('〈', '〉'), ('【', '】'), ('(', ')'), ('[', ']')] {
                if let Some(at) = text.find(&format!("年{open}{half}{close}")) {
                    let start = at + '年'.len_utf8();
                    text.replace_range(
                        start..start + open.len_utf8() + half.len() + close.len_utf8(),
                        half,
                    );
                }
            }
        }
    }
    let mut start = 0;
    while let Some((at, mark)) = text[start..]
        .char_indices()
        .find(|&(_, c)| c == 'ー' || is_hyphen(c))
    {
        let at = start + at;
        let end = at + mark.len_utf8();
        let (before, after) = (&text[..at], &text[end..]);
        let on = after.trim_start().starts_with(katakana);
        let read = if is_hyphen(mark) {
            (on && before.ends_with(|c| katakana(c) && c != 'ン')).then_some("ー")
        } else if after.starts_with(|c: char| c.is_ascii_digit())
            && before
                .strip_suffix(['年', '月', '日'])
                .is_some_and(|before| before.ends_with(|c: char| c.is_ascii_digit()))
        {
            Some("–")
        } else if before.ends_with(is_kanji) {
            Some("―")
        } else if before.ends_with('ン') {
            Some("-")
        } else if before.ends_with(katakana) && !on {
            Some("")
        } else {
            None
        };
        start = end;
        if let Some(read) = read {
            text.replace_range(at..end, read);
            start = at + read.len();
        }
    }
    text
}

/// The text with each era year written in digits, as a store writes `令和九年` and `平成元年`:
/// `令和9年` and `平成1年`.
fn era_digits(text: String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = ["令和", "平成", "昭和"]
        .iter()
        .filter_map(|era| rest.find(era).map(|at| at + era.len()))
        .min()
    {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((year, after)) = rest.split_once('年')
            && let Some(number) = if year == "元" {
                Some(1)
            } else {
                kanji_number(year)
            }
        {
            out.push_str(&number.to_string());
            out.push('年');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The title without readings in kana that a store or catalogue puts in brackets after kanji, as
/// `無終(むじゅう)編`, or after Latin letters, as `IT (アイティ) パスポート`. A reading keeps the
/// hyphen of what it reads, as `cafe-sweets(カフェ-スイーツ)`.
fn without_readings(text: &str) -> String {
    let kana = |c: char| matches!(c, '\u{3041}'..='\u{30ff}') || is_hyphen(c);
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('(') {
        let (before, inner) = (&rest[..at], &rest[at + 1..]);
        plain.push_str(before);
        let reading = inner.split_once(')').filter(|(reading, _)| {
            !reading.is_empty()
                && reading.chars().all(kana)
                && (before.ends_with(is_kanji)
                    || before
                        .trim_end()
                        .ends_with(|c: char| c.is_ascii_alphabetic()))
        });
        match reading {
            Some((_, after)) => rest = after,
            None => {
                plain.push('(');
                rest = inner;
            }
        }
    }
    plain.push_str(rest);
    plain
}

/// A title and the collection its words name.
pub(in crate::matching) struct Shelved<'t> {
    /// The key of the name of the collection.
    pub(in crate::matching) name: String,
    /// The name with the code of the book in it, as `新潮文庫 た-2-5`.
    pub(in crate::matching) note: &'t str,
    /// The title without them.
    pub(in crate::matching) rest: String,
}

/// The title and the collection that its words name after the work, as `新潮文庫` in
/// `人間失格 新潮文庫 た-2-5` or `北文庫` in `物語 (北文庫) 2`. A note at either end is no word.
pub(in crate::matching) fn shelved(text: &str) -> Option<Shelved<'_>> {
    // Few titles name one: tell so before reading the words.
    if !COLLECTIONS.iter().any(|kind| text.contains(kind)) {
        return None;
    }
    let body = strip_notes(text, &mut Vec::new(), true);
    let (at, note) = collected_note(body).or_else(|| {
        let at = last_collection(body)?;
        Some((at.clone(), &body[at]))
    })?;
    if key(&body[..at.start]).is_empty() {
        return None;
    }
    let from = body.as_ptr().addr() - text.as_ptr().addr();
    Some(Shelved {
        name: collection(&key(note))?.to_owned(),
        note,
        rest: format!("{}{}", &text[..from + at.start], &text[from + at.end..]),
    })
}

/// Where brackets between the words of a title hold the name of a collection, and what they hold.
fn collected_note(body: &str) -> Option<(Range<usize>, &str)> {
    BRACKETS.iter().find_map(|&(open, close)| {
        body.match_indices(open).find_map(|(at, mark)| {
            let start = at + mark.len();
            let (note, _) = body[start..].split_once(close)?;
            collection(&key(note))?;
            Some((at..start + note.len() + close.len_utf8(), note))
        })
    })
}

/// Where the name of a collection ends the title as a word of its own, with the code of the book
/// in it. Only the edition may follow.
fn last_collection(body: &str) -> Option<Range<usize>> {
    let mut words = Vec::new();
    spans(body, |start, word| {
        if !key(word).is_empty() {
            words.push(start..start + word.len());
        }
    });
    while words
        .last()
        .is_some_and(|at| key(split_statement(&body[at.clone()]).0).is_empty())
    {
        words.pop();
    }
    let end = words.last()?.end;
    // A code ends in a number, which a letter may precede, as `た` in `た-2-5`.
    let mut number = false;
    let mut coded = |word: &str| {
        let letter = number && length(word) == 1;
        number = word.ends_with(|c: char| c.is_ascii_digit());
        number || letter
    };
    let (start, filed) = words.iter().rev().find_map(|at| {
        let word = key(&body[at.clone()]);
        let filed = collection(&word).is_some();
        (filed || !coded(&word)).then_some((at.start, filed))
    })?;
    // A number outside the brackets that hold the name is a volume, as in `物語 (北文庫 上) 2`.
    let bracketed = body[start..end].contains(|c: char| {
        BRACKETS
            .iter()
            .any(|&(open, close)| c == open || c == close)
    });
    (filed && !bracketed).then_some(start..end)
}

/// Whether a note holds only a volume or a range of volumes, as `Vol.1〜136`, or, in a Japanese
/// title, opens with the volume it names a part of, as `下(た〜わ・索引)`.
fn volumes(note: &str, japanese: bool) -> bool {
    let mut parts = note
        .split(['〜', '~', '-', '‐', '–'])
        .filter(|part| !key(part).is_empty())
        .peekable();
    let first = || {
        note.split(|c: char| c.is_whitespace() || SEPARATORS.contains(c))
            .find(|word| !key(word).is_empty())
            .and_then(|word| volume_word(word, japanese))
    };
    parts.peek().is_some() && parts.all(|part| volume_word(part, japanese).is_some())
        || japanese && first().is_some()
        || year_volume(note.trim())
}

/// The title without bracketed notes at either end, such as a store's series, imprint, format or
/// remark. A note that only holds a volume or a range of volumes stays in the title.
pub(in crate::matching) fn strip_notes<'a>(
    mut text: &'a str,
    notes: &mut Vec<&'a str>,
    japanese: bool,
) -> &'a str {
    'strip: loop {
        text = text.trim();
        for (open, close) in BRACKETS {
            if let Some(inner) = text.strip_prefix(open)
                && let Some((note, rest)) = inner.split_once(close)
                && !key(rest).is_empty()
                && !volumes(note, japanese)
            {
                notes.push(note);
                text = rest;
                continue 'strip;
            }
            if let Some(inner) = text.strip_suffix(close)
                && let Some(at) = opening(text, open, close)
                && !key(&text[..at]).is_empty()
                && !volumes(&inner[at + open.len_utf8()..], japanese)
            {
                notes.push(&inner[at + open.len_utf8()..]);
                text = &text[..at];
                continue 'strip;
            }
        }
        return text;
    }
}
