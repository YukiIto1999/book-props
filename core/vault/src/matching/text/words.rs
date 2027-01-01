//! The words of a title and the numbers they write.
use super::support::supported_at;
use super::{SEPARATORS, kept, key};
use crate::bibliography::volume_number;
use std::borrow::Cow;

/// Words a title ends a word with to say what the book is to its series: a book that binds
/// others, as `総集編`, `上下合本` or `3冊セット`, or a companion to another, as `サプリメント` or
/// `解答集`. Titles that differ in them name different books, whatever else they share.
pub(in crate::matching) const KINDS: &[&str] = &[
    "総集編",
    "再録集",
    "合本",
    "合本版",
    "全集",
    "選集",
    "セット",
    "サプリメント",
    "リプレイ",
    "シナリオ集",
    "問題集",
    "解答集",
    "ワークブック",
];

/// The number a Roman numeral writes. A single `i`, `v` or `x` is a numeral only in a Japanese
/// title, as `線形代数I`: in an English title it is a word.
pub(in crate::matching) fn roman(word: &str, japanese: bool) -> Option<usize> {
    const NUMERALS: [&str; 15] = [
        "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv",
        "xv",
    ];
    if word.len() == 1 && !japanese {
        return None;
    }
    NUMERALS.iter().position(|n| *n == word).map(|n| n + 1)
}

/// Digits without leading zeros.
pub(in crate::matching) fn digits(text: &str) -> String {
    let number = text.trim_start_matches('0');
    if number.is_empty() { "0" } else { number }.to_owned()
}

/// Characters after a number that make it a place in a series, as `2巻`, `3号` or `2025年`.
const ORDINALS: &str = "巻号集弾部編篇章年月期版話";

/// The numbers in a text that count something, as `215問` or `10ページ`: they describe the
/// content rather than tell one book of a series from another. A number after `第`, after a
/// Latin word, as `Part7`, ending a range, as `1-4`, or before a word such as `巻` places the
/// book in its series. A number of discs counts even after the name of the medium, as `CD2枚付`.
pub(in crate::matching) fn counts(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let start = at;
        while chars.get(at).is_some_and(char::is_ascii_digit) {
            at += 1;
        }
        let before = start.checked_sub(1).map(|at| chars[at]);
        let ranged =
            start >= 2 && chars[start - 2].is_ascii_digit() && before.is_some_and(|c| !kept(c));
        let discs = chars.get(at).is_some_and(|c| *c == '枚');
        let placed =
            ranged || before.is_some_and(|c| c == '第' || c.is_ascii_alphabetic() && !discs);
        let counter = chars
            .get(at)
            .is_some_and(|c| c.is_alphabetic() && !c.is_ascii() && !ORDINALS.contains(*c));
        if counter && !placed {
            found.push(digits(&chars[start..at].iter().collect::<String>()));
        }
    }
    found
}

/// A volume written as a word of its own: what a heading reads as one, or a word that only the
/// folded text of a listing spells, as `issue3`, `xii` or `続編`.
pub(in crate::matching) fn volume_word(text: &str, japanese: bool) -> Option<String> {
    let word = key(text);
    // A range, as `2018〜2023`, names several numbers, not one volume.
    let runs = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .count();
    if word.is_empty() || runs > 1 {
        return None;
    }
    if let Some(number) = ["volume", "vol", "issue", "part"]
        .iter()
        .find_map(|prefix| word.strip_prefix(prefix))
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(digits(number));
    }
    if let Some(number) = roman(word.strip_prefix("part").unwrap_or(&word), japanese) {
        return Some(number.to_string());
    }
    let named = match word.as_str() {
        "続" | "続編" | "続篇" => "続",
        "続々" | "続続" | "続々編" => "続々",
        "上下" | "上下巻" | "上中下" | "上中下巻" => "上下",
        _ => return volume_number(&word).map(Cow::into_owned),
    };
    Some(named.to_owned())
}

/// A volume and its half written as one word, as a catalogue writes `第1巻上`.
pub(in crate::matching) fn halved(text: &str, japanese: bool) -> Option<(String, &'static str)> {
    let word = key(text);
    ["上", "中", "下"].into_iter().find_map(|half| {
        let volume = word.strip_suffix(half)?;
        volume
            .ends_with('巻')
            .then(|| volume_word(volume, japanese))?
            .map(|number| (number, half))
    })
}

/// The words of a text split at spaces and separators, each with whether a single Latin letter in
/// it may be a Roman numeral. In a Japanese title it is one, as in `線形代数I` or `Part I`, unless
/// a Latin word follows: then it is the pronoun of an English phrase, as in `I love cinema`.
pub(in crate::matching) fn raw_words(text: &str, japanese: bool) -> Vec<(&str, bool)> {
    let raws: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || SEPARATORS.contains(c))
        .filter(|raw| !raw.is_empty())
        .collect();
    raws.iter()
        .enumerate()
        .map(|(at, raw)| {
            let phrase = raws.get(at + 1).is_some_and(|next| {
                next.bytes().take(2).all(|b| b.is_ascii_alphabetic())
                    && roman(&key(next), false).is_none()
            });
            (*raw, japanese && !phrase)
        })
        .collect()
}

/// The parts of a title separated by a colon, a dash or a wave dash: the title proper, then its
/// subtitles.
pub(in crate::matching) fn segments(body: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = body.char_indices().collect();
    let space = |n: usize| chars.get(n).is_some_and(|(_, c)| c.is_whitespace());
    let mut parts = Vec::new();
    let mut start = 0;
    for (n, &(at, c)) in chars.iter().enumerate() {
        let spaced = n > 0 && space(n - 1) && space(n + 1);
        if ":―—─━〜~".contains(c) || matches!(c, '-' | '‐' | '–') && spaced {
            parts.push(&body[start..at]);
            start = at + c.len_utf8();
        }
    }
    let last = &body[start..];
    match supported_at(last) {
        Some(at) => parts.extend([&last[..at], &last[at..]]),
        None => parts.push(last),
    }
    parts
}

/// The numbers inside a word, without leading zeros. Digits between two single Latin letters
/// abbreviate a phrase, as `a2i` or `B2B`, and number nothing; with longer words around them they
/// still do, as `iPhone5s`, `RPG2E` or `The2nd`.
pub(in crate::matching) fn digit_runs(word: &str, numbers: &mut Vec<String>) {
    fn single(mut letters: impl Iterator<Item = char>) -> bool {
        letters.next().is_some_and(|c| c.is_ascii_alphabetic())
            && !letters.next().is_some_and(|c| c.is_ascii_alphanumeric())
    }
    let mut from = 0;
    while let Some(start) = word[from..].find(|c: char| c.is_ascii_digit()) {
        let start = from + start;
        let end = word[start..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(word.len(), |end| start + end);
        if !(single(word[..start].chars().rev()) && single(word[end..].chars())) {
            numbers.push(digits(&word[start..end]));
        }
        from = end;
    }
}

/// Whether consecutive words spell the text exactly.
pub(in crate::matching) fn spelled(words: &[String], text: &str) -> bool {
    spelling(words, text).is_some()
}

/// The index after the first run of consecutive words that spells the text exactly.
pub(in crate::matching) fn spelling(words: &[String], text: &str) -> Option<usize> {
    (0..words.len()).find_map(|start| spelled_from(words, start, text))
}

/// The index after the words from `start` on that spell the text exactly.
pub(in crate::matching) fn spelled_from(
    words: &[String],
    start: usize,
    text: &str,
) -> Option<usize> {
    if text.is_empty() {
        return None;
    }
    let mut rest = text;
    for (at, word) in words.iter().enumerate().skip(start) {
        match rest.strip_prefix(word.as_str()) {
            Some("") => return Some(at + 1),
            Some(next) => rest = next,
            None => return None,
        }
    }
    None
}

/// Writes a volume as its number, as the title does, and splits any other word as
/// [`split_scripts`] does: a part field spells `前編` as the title `前` does.
pub(in crate::matching) fn split_word(raw: &str, japanese: bool, words: &mut Vec<String>) {
    match volume_word(raw, japanese) {
        Some(number) => words.push(number),
        None => split_scripts(raw, japanese, words),
    }
}

/// Splits a word where Latin letters or digits meet another script and where a mark separates
/// two numbers, as `5&6`, and writes a Roman numeral standing alone as digits.
pub(in crate::matching) fn split_scripts(word: &str, japanese: bool, words: &mut Vec<String>) {
    pieces(word, |range| words.push(piece(&word[range], japanese)));
}

/// The key of a piece of a word, with a Roman numeral standing alone written as digits.
pub(in crate::matching) fn piece(text: &str, japanese: bool) -> String {
    // The catalogue may attach a zero-padded volume to a Japanese title
    // where a store prints it separately. Do not rewrite decimal versions.
    if text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit()) {
        return digits(text);
    }
    let word = key(text);
    if (word.starts_with("vol") || word.starts_with("part"))
        && let Some(number) = volume_word(text, japanese)
    {
        return number;
    }
    roman(&word, japanese).map_or(word, |n| n.to_string())
}

/// The byte ranges of the pieces [`split_scripts`] splits a word into. Marks inside a piece, as
/// the point of the version `2.5`, are left out of its key. A kind a word ends with, as
/// `シノビガミリプレイ`, is a piece of its own, as a title may write it apart.
pub(in crate::matching) fn pieces(word: &str, mut found: impl FnMut(std::ops::Range<usize>)) {
    let mut each = |range: std::ops::Range<usize>| {
        let text = &word[range.clone()];
        match KINDS
            .iter()
            .find(|kind| text.len() > kind.len() && text.ends_with(**kind))
        {
            Some(kind) => {
                let at = range.end - kind.len();
                found(range.start..at);
                found(at..range.end);
            }
            None => found(range),
        }
    };
    let mut start = None;
    let mut end = 0;
    let mut latin = None;
    let mut digit = false;
    let mut gap = false;
    for (at, c) in word.char_indices() {
        if !kept(c) {
            gap |= c != '.';
            continue;
        }
        // A point joins the parts of one number, as the version `2.5`.
        let numbers = gap && c.is_ascii_digit() && digit;
        if (numbers || latin.is_some_and(|was| was != c.is_ascii()))
            && let Some(start) = start.take()
        {
            each(start..end);
        }
        gap = false;
        latin = Some(c.is_ascii());
        digit = c.is_ascii_digit();
        start.get_or_insert(at);
        end = at + c.len_utf8();
    }
    if let Some(start) = start {
        each(start..end);
    }
}

/// Each word of a text separated by spaces or punctuation, with the byte where it starts.
pub(in crate::matching) fn spans(text: &str, mut each: impl FnMut(usize, &str)) {
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if c.is_whitespace() || SEPARATORS.contains(c) {
            each(start, &text[start..at]);
            start = at + c.len_utf8();
        }
    }
    each(start, &text[start..]);
}
