//! Folding, tokenization and readings shared by titles, credits and publication data.
mod label;
mod sound;
mod support;
mod title;
mod words;
mod years;

use crate::identity::COLLECTIONS;
use book_props_statement::current_form;
use unicode_normalization::UnicodeNormalization;
use years::in_one_notation;

pub(super) use label::{inline_edition, ordinal, same_statement, split_statement, statement};
pub(super) use sound::{alike, continental_sound, kana_sound, latin_sound};
pub(super) use support::{retargets, support_names, supported_at, supports};
pub(super) use title::{Shelved, shelved, strip_notes, title_text};
pub(super) use words::{
    KINDS, counts, digit_runs, digits, halved, piece, pieces, raw_words, roman, segments, spans,
    spelled, spelled_from, spelling, split_scripts, split_word, volume_word,
};
pub(super) use years::{label_year, season, year_volume, yearly};

// A single interior spelling edit can suggest a long title, never identify it.
// Keep the edges, digits and part markers intact even when the authors agree.
pub(super) fn similar(a: &str, b: &str) -> bool {
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    if common < 2 {
        return false;
    }
    let mut left = a.chars();
    let mut right = b.chars();
    let _ = left.nth(common - 1);
    let _ = right.nth(common - 1);
    let (before_left, before_right) = (left.as_str(), right.as_str());
    let (Some(x), Some(y)) = (left.next(), right.next()) else {
        return false;
    };
    let editable = |c: char| {
        c.is_alphabetic()
            && !c.is_numeric()
            && !"上中下前後続新改増補巻編一二三四五六七八九十百千零壱弐参ivxlcdm".contains(c)
    };
    let tail =
        |l: &str, r: &str| l == r && l.chars().count() >= 2.max(7usize.saturating_sub(common));
    let (l, r) = (left.as_str(), right.as_str());
    editable(x) && editable(y) && tail(l, r)
        || editable(x) && tail(l, before_right)
        || editable(y) && tail(before_left, r)
}

/// The text without width, case, accents or old character forms, and with its years in one
/// notation.
pub(super) fn folded(text: &str) -> String {
    let folded = text
        .chars()
        // A spacing diaeresis before a letter is an accent, not a word break.
        .filter(|&c| c != '¨')
        .nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .nfkc()
        .flat_map(char::to_lowercase)
        .map(current_form)
        .collect();
    in_one_notation(without_circles(folded))
}

/// The text with each kanji printed in a circle as the kanji alone. A catalogue spells one as
/// `マル` before the kanji, as `マル超` or `マル秘`, where a store prints the kanji, or `㊙`, which
/// folds to `秘`. A katakana word may end in `マル`, as `アニマル王国`: only a `マル` that no
/// katakana precedes names a circle.
fn without_circles(text: String) -> String {
    let katakana = |c: char| matches!(c, 'ァ'..='ヺ' | 'ー');
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find("マル") {
        let after = &rest[at + "マル".len()..];
        out.push_str(&rest[..at]);
        if out.ends_with(katakana) || !after.starts_with(is_kanji) {
            out.push_str("マル");
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The characters a key keeps: letters and digits of every script, and the marks of `C++`
/// and `C#`.
pub(super) fn kept(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '+' | '#')
}

pub(super) fn key(text: &str) -> String {
    text.chars().filter(|c| kept(*c)).collect()
}

pub(super) fn length(text: &str) -> usize {
    text.chars().count()
}

pub(super) fn count(items: usize) -> f64 {
    f64::from(u32::try_from(items).unwrap_or(u32::MAX))
}

const BRACKETS: [(char, char); 6] = [
    ('(', ')'),
    ('【', '】'),
    ('[', ']'),
    ('〔', '〕'),
    ('〈', '〉'),
    ('《', '》'),
];

/// Characters that separate the words of a title. Middle dots, commas and quotes stay inside a
/// word: they join the words of one phrase.
pub(super) const SEPARATORS: &str = ":;/|()[]【】〔〕〈〉《》―—─━〜~-‐‑–";

/// The index of the bracket that opens the group closing the text.
fn opening(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

/// The collection a publisher files books under that a folded word names, without the code of the
/// book that may follow, as `北学芸文庫` in `北学芸文庫123`. `コミックス` is left out: after a title it
/// may name an adaptation.
pub(super) fn collection(word: &str) -> Option<&str> {
    COLLECTIONS.iter().find_map(|kind| {
        let (name, code) = word.rsplit_once(kind)?;
        let filed =
            !name.is_empty() && (code.is_empty() || code.ends_with(|c: char| c.is_ascii_digit()));
        filed.then(|| &word[..word.len() - code.len()])
    })
}

/// Whether a folded word of a listing says what the goods are rather than names them: what comes
/// with them, the language, the printing, the state or the kind.
pub(super) fn describes_goods(word: &str) -> bool {
    [
        "付き",
        "付",
        "入り",
        "入",
        "同梱",
        "セット",
        "語",
        "語訳",
        "対応",
        "版",
        "刷",
        "品",
        "開封",
        "無料",
        "ゲーム",
        "トーク",
        "書籍",
        "本",
        "カバー",
        "製",
    ]
    .iter()
    .any(|kind| word.ends_with(kind))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Bunko,
    Shinsho,
    Tankobon,
}

pub(super) fn format(text: &str) -> Option<Format> {
    if text.contains("文庫") {
        Some(Format::Bunko)
    } else if text.contains("新書") {
        Some(Format::Shinsho)
    } else if text.contains("単行本") {
        Some(Format::Tankobon)
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Script {
    Latin,
    Kana,
    Kanji,
}

pub(super) const fn is_kanji(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '々')
}

pub(super) fn script(key: &str) -> Script {
    if key.chars().any(is_kanji) {
        Script::Kanji
    } else if key.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}')) {
        Script::Kana
    } else {
        Script::Latin
    }
}
