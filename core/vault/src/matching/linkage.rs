//! Linking a product without any identifier to a stored book, on inspection only.
//!
//! Compare the work before comparing editions. A conflicting volume, part or writer cannot be
//! outweighed by a publisher or a date shared across a series. Rank the remaining books using
//! the best reading of the listing against each book; two readings of one book never compete.
//! Only corroborated, unambiguous matches can name a book. Nothing here authorizes a write.

mod forms;

use std::cmp::Ordering;

use unicode_normalization::UnicodeNormalization;

use super::resolution::similar;
use super::{EditionMatch, Evidence, creates_book, unarchived_ids};
use crate::bibliography::supporting;
use crate::identity::{distinct_editions, edition_number, names_revision};
use crate::model::{Action, AuthorRole, Book, Decision, Edition, MatchReason as R, Product};
use crate::text::date_key;

/// Rank competing readings, not editions. L2 logistic fit (λ=1, 801 ISBN-verified
/// listings, monotone signs, grouped by heading for five-fold validation). Neither
/// a title nor an identifier is a model input. The score alone never names a book.
const WEIGHTS: [f64; FEATURES] = [
    2.325, 1.520, 2.347, 0.840, 2.856, 2.209, 2.503, -1.581, 0.732, -0.977, 1.892, 3.592, -4.469,
    1.494,
];
const BIAS: f64 = -7.707;
/// A close second book prevents a decision even when both scores are high.
const MARGIN: f64 = 1.5;
const OFFER: f64 = -0.5;
/// The share of character pairs that offers a book whose title only respells the listing.
const ALIKE: f64 = 0.75;
/// The characters a listing keeps before it can be told as a title cut short rather than the
/// heading a series shares.
const CUT: usize = 16;
/// The points an edition needs to be named, and its lead over the next edition.
const EDITION: i32 = 2;

/// Whether the product carries no code of its own or of its work.
pub(super) fn applies(product: &Product) -> bool {
    product.isbns.is_empty()
        && product.identifiers.is_empty()
        && product.work_isbns.is_empty()
        && product.work_references.is_empty()
}

/// The text without width, case, accents or old character forms.
fn folded(text: &str) -> String {
    let folded = text
        .chars()
        // A spacing diaeresis before a letter is an accent, not a word break.
        .filter(|&c| c != '¨')
        .nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .nfkc()
        .flat_map(char::to_lowercase)
        .map(forms::current)
        .collect();
    without_circles(folded)
}

/// A long vowel mark between the endpoints of a date range is a dash, not part of the unit.
/// Leave it alone in words (including names containing digits).
///
/// A long vowel mark that ends a katakana word is optional, as `コンピュータ` and `コンピューター`
/// spell one word, and a store may write the dash closing `-エピローグ-` as one. Drop it unless
/// katakana follows, past any space: a listing may space words the catalogue runs together.
///
/// No word lengthens a kanji: the mark after one stands for the dash the catalogue writes, as
/// `海魔夜航ーレヴィアタンズ・ナイト` for `海魔夜航―レヴィアタンズ・ナイト`.
fn title_text(text: &str) -> String {
    let katakana = |c: char| matches!(c, 'ァ'..='ヺ');
    let kanji = |c: char| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '々');
    let mut text = joined_years(era_digits(without_readings(&folded(text))));
    let mut start = 0;
    while let Some(at) = text[start..].find('ー') {
        let at = start + at;
        let end = at + 'ー'.len_utf8();
        if text[end..].starts_with(|c: char| c.is_ascii_digit())
            && text[..at]
                .strip_suffix(['年', '月', '日'])
                .is_some_and(|before| before.ends_with(|c: char| c.is_ascii_digit()))
        {
            text.replace_range(at..end, "–");
            start = at + '–'.len_utf8();
        } else if text[..at].ends_with(kanji) {
            text.replace_range(at..end, "―");
            start = at + '―'.len_utf8();
        } else if text[..at].ends_with(katakana)
            && !text[end..]
                .trim_start()
                .starts_with(|c: char| katakana(c) || c == 'ー')
        {
            text.replace_range(at..end, "");
            start = at;
        } else {
            start = end;
        }
    }
    text
}

/// The text with each kanji printed in a circle as the kanji alone. A catalogue spells one as
/// `マル` before the kanji, as `マル超` or `マル秘`, where a store prints the kanji, or `㊙`, which
/// folds to `秘`. A katakana word may end in `マル`, as `アニマル王国`: only a `マル` that no
/// katakana precedes names a circle.
fn without_circles(text: String) -> String {
    let katakana = |c: char| matches!(c, 'ァ'..='ヺ' | 'ー');
    let kanji = |c: char| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}');
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find("マル") {
        let after = &rest[at + "マル".len()..];
        out.push_str(&rest[..at]);
        if out.ends_with(katakana) || !after.starts_with(kanji) {
            out.push_str("マル");
        }
        rest = after;
    }
    out.push_str(rest);
    out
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
                Some("1".to_owned())
            } else {
                kanji_number(year)
            }
        {
            out.push_str(&number);
            out.push('年');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The inline ordinal in `The 3rd Edition` or `The3rd Edition`. Keep the words in the
/// heading: a game and its supplements may all carry the same edition statement.
fn inline_edition(text: &str) -> Option<&str> {
    text.match_indices("edition").find_map(|(at, word)| {
        let end = at + word.len();
        if text[end..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        let before = text[..at].trim_end();
        let token = before.rsplit(|c: char| !c.is_ascii_alphanumeric()).next()?;
        let ordinal = token.strip_prefix("the").unwrap_or(token);
        let label = &text[before.len() - ordinal.len()..end];
        edition_number(label).map(|_| label)
    })
}

/// The characters a key keeps: letters and digits of every script, and the marks of `C++`
/// and `C#`.
fn kept(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '+' | '#')
}

fn key(text: &str) -> String {
    text.chars().filter(|c| kept(*c)).collect()
}

fn length(text: &str) -> usize {
    text.chars().count()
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
const SEPARATORS: &str = ":;/|()[]【】〔〕〈〉《》―—─━〜~-‐‑–";

/// The number a Roman numeral writes. A single `i`, `v` or `x` is a numeral only in a Japanese
/// title, as `線形代数I`: in an English title it is a word.
fn roman(word: &str, japanese: bool) -> Option<usize> {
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
fn digits(text: &str) -> String {
    let number = text.trim_start_matches('0');
    if number.is_empty() { "0" } else { number }.to_owned()
}

/// Characters after a number that make it a place in a series, as `2巻`, `3号` or `2025年`.
const ORDINALS: &str = "巻号集弾部編篇章年月期版話";

/// The numbers in a text that count something, as `215問` or `10ページ`: they describe the
/// content rather than tell one book of a series from another. A number after `第`, after a
/// Latin word, as `Part7`, ending a range, as `1-4`, or before a word such as `巻` places the
/// book in its series. A number of discs counts even after the name of the medium, as `CD2枚付`.
fn counts(text: &str) -> Vec<String> {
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

/// The formal numerals, as `壱` and `弐`, written as the common ones.
const FORMAL: &[(char, char)] = &[
    ('壱', '一'),
    ('壹', '一'),
    ('弐', '二'),
    ('貳', '二'),
    ('参', '三'),
    ('參', '三'),
    ('肆', '四'),
    ('伍', '五'),
    ('陸', '六'),
    ('漆', '七'),
    ('捌', '八'),
    ('玖', '九'),
    ('拾', '十'),
];

fn formal(c: char) -> Option<char> {
    FORMAL
        .iter()
        .find(|(old, _)| *old == c)
        .map(|&(_, new)| new)
}

/// The number written in kanji below a hundred, as `三`, `二十一` or `弐`.
fn kanji_number(text: &str) -> Option<String> {
    const DIGITS: &str = "〇一二三四五六七八九";
    let digit = |c: char| DIGITS.chars().position(|d| d == formal(c).unwrap_or(c));
    let chars: Vec<char> = text.chars().collect();
    let value = match chars.iter().position(|c| formal(*c).unwrap_or(*c) == '十') {
        None if chars.len() == 1 => digit(chars[0])?,
        None => return None,
        Some(at) => {
            let tens = match &chars[..at] {
                [] => 1,
                [one] => digit(*one)?,
                _ => return None,
            };
            let ones = match &chars[at + 1..] {
                [] => 0,
                [one] => digit(*one)?,
                _ => return None,
            };
            tens * 10 + ones
        }
    };
    Some(value.to_string())
}

/// A volume written as a word of its own: a number, `上`, `後編` or `第3巻`.
fn volume_word(text: &str, japanese: bool) -> Option<String> {
    let word = key(text);
    // A range, as `2018〜2023`, names several numbers, not one volume.
    let runs = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .count();
    if word.is_empty() || runs > 1 {
        return None;
    }
    if word.bytes().all(|b| b.is_ascii_digit()) {
        return Some(digits(&word));
    }
    if let Some(number) = roman(&word, japanese) {
        return Some(number.to_string());
    }
    if let Some(part) = word.strip_prefix("part")
        && let Some(n) = roman(part, japanese)
    {
        return Some(n.to_string());
    }
    if let Some(number) = ["volume", "vol", "issue", "part"]
        .iter()
        .find_map(|prefix| word.strip_prefix(prefix))
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(digits(number));
    }
    let named = match word.as_str() {
        "続" | "続編" | "続篇" => Some("続"),
        "続々" | "続続" | "続々編" => Some("続々"),
        "上" | "上巻" => Some("上"),
        "中" | "中巻" => Some("中"),
        "下" | "下巻" => Some("下"),
        "前" | "前編" | "前篇" => Some("前"),
        "後" | "後編" | "後篇" => Some("後"),
        "上下" | "上下巻" | "上中下" | "上中下巻" => Some("上下"),
        _ => None,
    };
    if let Some(named) = named {
        return Some(named.to_owned());
    }
    // A formal numeral only ever writes a number.
    if word.chars().all(|c| formal(c).is_some()) {
        return kanji_number(&word);
    }
    let number = word
        .strip_prefix('第')
        .unwrap_or(&word)
        .strip_suffix('巻')?;
    if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
        Some(digits(number))
    } else {
        kanji_number(number)
    }
}

/// A volume and its half written as one word, as a catalogue writes `第1巻上`.
fn halved(text: &str, japanese: bool) -> Option<(String, &'static str)> {
    let word = key(text);
    ["上", "中", "下"].into_iter().find_map(|half| {
        let volume = word.strip_suffix(half)?;
        volume
            .ends_with('巻')
            .then(|| volume_word(volume, japanese))?
            .map(|number| (number, half))
    })
}

/// Words that state an edition without a number.
const STATEMENTS: &[&str] = &[
    "新装合本版",
    "パワーアップ版",
    "決定版",
    "完全版",
    "復刻版",
    "増補新版",
    "増補改訂新版",
    "増補改訂版",
    "改訂増補版",
    "増補改訂",
    "改訂増補",
    "新装改訂版",
    "改訂新版",
    "補訂版",
    "新装版",
    "増補版",
    "改訂版",
    "新版",
];

/// The label without a trailing publication year, as `3訂版(2014年)`.
fn without_year(label: &str) -> &str {
    label
        .strip_suffix("年)")
        .and_then(|rest| rest.rsplit_once('('))
        .filter(|(_, year)| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
        .map_or(label, |(name, _)| name.trim_end())
}

/// The number an edition statement gives: `第3版`, `改訂第3版`, `三訂版` or `初版`. A translation
/// may number the edition of the original it follows, as `原書第5版`.
fn ordinal(label: &str) -> Option<u32> {
    let label = without_year(label.trim());
    let label = ["原書", "原著"]
        .iter()
        .find_map(|original| label.strip_prefix(original))
        .unwrap_or(label);
    edition_number(label).or_else(|| {
        let number = label.strip_suffix("訂版")?;
        edition_number(&format!("第{number}版"))
    })
}

/// The eras a year may be counted in, with the Western year before the first.
const ERAS: [(&str, i32); 3] = [("令和", 2018), ("平成", 1988), ("昭和", 1925)];

/// The marks between the first and the last year of a range, the figure dash among them, which
/// [`joined_years`] puts there.
const RANGE: [char; 6] = ['‒', '〜', '~', '-', '‐', '–'];

/// The text without the digits it ends with, and those digits.
fn trailing_digits(text: &str) -> (&str, &str) {
    text.split_at(text.trim_end_matches(|c: char| c.is_ascii_digit()).len())
}

/// The year a label dates its edition by, as `2014年版`, `単行本(2000年)` or `令和8年度`. A range
/// of years, as `2022〜2023年版` or `2022〜23年版`, is dated by its last year.
fn label_year(label: &str) -> Option<i32> {
    label.match_indices('年').find_map(|(at, _)| {
        let (head, run) = trailing_digits(&label[..at]);
        let number: i32 = run.parse().ok()?;
        // The year that opens a range comes before the one that ends it.
        let opening = head.strip_suffix(RANGE).map(trailing_digits);
        let before = opening.map_or(head, |(before, _)| before);
        if let Some((_, base)) = ERAS.iter().find(|(era, _)| before.ends_with(era)) {
            return (run.len() <= 2).then_some(base + number);
        }
        match run.len() {
            4 => Some(number),
            2 => opening
                .filter(|(_, first)| first.len() == 4)
                .and_then(|(_, first)| first[..2].parse::<i32>().ok())
                .map(|century| century * 100 + number),
            _ => None,
        }
    })
}

/// The year a word that only states the years an annual book covers ends in, and the part of the
/// year it names: 2027 for `2026〜2027年版` and `2027年度`, and 2024 with `秋期` for
/// `令和6年度秋期`. A bare year, as `1984年`, can be a title.
fn yearly(word: &str) -> Option<(i32, &str)> {
    let rest = ERAS
        .iter()
        .find_map(|(era, _)| word.strip_prefix(era))
        .unwrap_or(word);
    let (years, suffix) = rest.split_once('年')?;
    let numeric = |run: &str| !run.is_empty() && run.bytes().all(|b| b.is_ascii_digit());
    if !years.split(RANGE).all(numeric) || years.split(RANGE).count() > 2 {
        return None;
    }
    let season = ["版", "度版", "度"]
        .iter()
        .find_map(|kind| suffix.strip_prefix(kind))?;
    if !["", "春期", "秋期", "上期", "下期"].contains(&season) {
        return None;
    }
    label_year(word).map(|year| (year, season))
}

/// The part of the year an annual book covers, as `秋期`.
fn season(label: &str) -> Option<&str> {
    yearly(label)
        .map(|(_, season)| season)
        .filter(|season| !season.is_empty())
}

/// A range of years an annual book covers, as `2022〜2023年版` or `令和09-10年度`, is one word:
/// join it with a figure dash, which neither parts words nor begins a subtitle.
fn joined_years(text: String) -> String {
    let ranged: Vec<(usize, usize)> = text
        .char_indices()
        .filter(|&(_, c)| c != '‒' && RANGE.contains(&c))
        .filter(|&(at, c)| {
            let (head, first) = trailing_digits(&text[..at]);
            let after = &text[at + c.len_utf8()..];
            let last = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let era = ERAS.iter().any(|(era, _)| head.ends_with(era));
            let fits = if era {
                (1..=2).contains(&first.len()) && (1..=2).contains(&last)
            } else {
                first.len() == 4 && matches!(last, 2 | 4)
            };
            fits && after[last..].starts_with('年')
        })
        .map(|(at, c)| (at, c.len_utf8()))
        .collect();
    if ranged.is_empty() {
        return text;
    }
    let mut joined = String::with_capacity(text.len() + 2 * ranged.len());
    let mut copied = 0;
    for (at, width) in ranged {
        joined.push_str(&text[copied..at]);
        joined.push('‒');
        copied = at + width;
    }
    joined.push_str(&text[copied..]);
    joined
}

/// Whether two labels state the same edition: the same number, the same years or the same
/// revision word.
fn same_statement(left: &str, right: &str) -> bool {
    if let (Some(left), Some(right)) = (ordinal(left), ordinal(right)) {
        return left == right;
    }
    if let (Some(left), Some(right)) = (yearly(left), yearly(right)) {
        return left == right;
    }
    left == right && names_revision(left)
}

/// A special edition may name its extra content inside a bracketed note.
fn with_extra(word: &str) -> bool {
    word.ends_with("付き特装版") || word.ends_with("付特装版")
}

/// Whether a word only states an edition, as `第3版`, `新装版`, or a numbered edition and its
/// revision, as `第4版補訂版`.
fn statement(word: &str) -> bool {
    word == "特装版"
        || with_extra(word)
        || STATEMENTS.contains(&word)
        || ordinal(word).is_some()
        || yearly(word).is_some()
        || STATEMENTS.iter().any(|revision| {
            word.strip_suffix(revision)
                .is_some_and(|edition| ordinal(edition).is_some())
        })
}

/// The word without an edition statement it ends with, and the statement. A bare `新版` may end
/// another word, as in `最新版`, so only a whole word states it.
fn split_statement(word: &str) -> (&str, Option<&str>) {
    if statement(word) {
        return ("", Some(word));
    }
    word.char_indices()
        .skip(1)
        .map(|(at, _)| word.split_at(at))
        .find(|(_, tail)| *tail != "新版" && statement(tail))
        .map_or((word, None), |(head, tail)| (head, Some(tail)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Bunko,
    Shinsho,
    Tankobon,
}

fn format(text: &str) -> Option<Format> {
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

/// The title without readings in kana that a store or catalogue puts in brackets after kanji, as
/// `無終(むじゅう)編`, or after Latin letters, as `IT (アイティ) パスポート`.
fn without_readings(text: &str) -> String {
    let kana = |c: char| matches!(c, '\u{3041}'..='\u{30ff}');
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('(') {
        let (before, inner) = (&rest[..at], &rest[at + 1..]);
        plain.push_str(before);
        let reading = inner.split_once(')').filter(|(reading, _)| {
            !reading.is_empty()
                && reading.chars().all(kana)
                && (before
                    .chars()
                    .next_back()
                    .is_some_and(|c| script(&c.to_string()) == Script::Kanji)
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

/// Whether a folded note states only the year an annual book covers, as `令和09年`, `2027年版`,
/// `令和09-10年度` or `令和9年(2027)`: a catalogue records it as the volume.
fn year_volume(note: &str) -> bool {
    let (era, rest) = ["令和", "平成", "昭和"]
        .iter()
        .find_map(|era| note.strip_prefix(era))
        .map_or((false, note), |rest| (true, rest));
    let Some((years, suffix)) = rest.split_once('年') else {
        return false;
    };
    let years: Vec<&str> = years.split(['-', '–', '〜', '~']).collect();
    let year = |run: &&str| {
        run.bytes().all(|b| b.is_ascii_digit())
            && if era {
                (1..=2).contains(&run.len())
            } else {
                run.len() == 4
            }
    };
    // An era year may give the Western year after it.
    let suffix = suffix
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
        .filter(|(_, western)| {
            era && western.len() == 4 && western.bytes().all(|b| b.is_ascii_digit())
        })
        .map_or(suffix, |(rest, _)| rest.trim_end());
    years.len() <= 2 && years.iter().all(year) && ["", "版", "度", "度版"].contains(&suffix)
}

/// The title without bracketed notes at either end, such as a store's series, imprint, format or
/// remark. A note that only holds a volume or a range of volumes stays in the title.
fn strip_notes<'a>(mut text: &'a str, notes: &mut Vec<&'a str>, japanese: bool) -> &'a str {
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

/// The words of a text split at spaces and separators, each with whether a single Latin letter in
/// it may be a Roman numeral. In a Japanese title it is one, as in `線形代数I` or `Part I`, unless
/// a Latin word follows: then it is the pronoun of an English phrase, as in `I love cinema`.
fn raw_words(text: &str, japanese: bool) -> Vec<(&str, bool)> {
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
fn segments(body: &str) -> Vec<&str> {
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
fn digit_runs(word: &str, numbers: &mut Vec<String>) {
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

/// Where the statement of what a book supports begins in the end of its title, as `CBT対応` in
/// `ITパスポートCBT対応` or `11/Pro/XS/X対応` after `超絶便利なテクニック125`: the systems or models
/// it names in Latin letters and digits, right before `対応`. A catalogue gives it as a subtitle,
/// or leaves it out; its numbers name models, never volumes.
fn supported_at(text: &str) -> Option<usize> {
    support(text)
        .map(|(start, _)| start)
        .filter(|&start| !key(&text[..start]).is_empty())
}

/// Whether a part of a title only states what the book supports, as [`supported_at`] tells.
fn supports(part: &str) -> bool {
    support(part).is_some_and(|(start, _)| key(&part[..start]).is_empty())
}

/// The keys of the systems or models the statement of what a book supports names at the end of
/// a text, as `14`, `plus` and `promax` in `14/Plus/Pro Max対応`.
fn support_names(text: &str) -> Vec<String> {
    support(text).map_or_else(Vec::new, |(start, end)| {
        text[start..end]
            .split(['/', ',', '&', '+'])
            .map(key)
            .filter(|name| !name.is_empty())
            .collect()
    })
}

/// Whether two keys end by stating what the book supports and name different things right
/// before it, as `ドコモ完全対応` and `au完全対応`: books of one series, each for its own system.
fn retargets(left: &str, right: &str) -> bool {
    let common = left
        .chars()
        .rev()
        .zip(right.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    let ending = &left[left.len() - common..];
    if ending != "対応" && ending != "完全対応" {
        return false;
    }
    // The run of one script before the statement names the system.
    let class = |c: char| {
        if c.is_ascii_alphanumeric() {
            0
        } else if ('\u{30A0}'..='\u{30FF}').contains(&c) {
            1
        } else if ('\u{3040}'..='\u{309F}').contains(&c) {
            2
        } else {
            3
        }
    };
    let name = |key: &str| -> String {
        let head = &key[..key.len() - common];
        let Some(last) = head.chars().next_back() else {
            return String::new();
        };
        let start = head
            .char_indices()
            .rev()
            .take_while(|&(_, c)| class(c) == class(last))
            .last()
            .map_or(head.len(), |(at, _)| at);
        head[start..].to_owned()
    };
    let (mine, theirs) = (name(left), name(right));
    !mine.is_empty() && !theirs.is_empty() && !left.contains(&theirs) && !right.contains(&mine)
}

/// Where the Latin letters and digits before the `対応` that ends a text begin and end, before
/// any bracketed edition statement after it, as `〈2012年版〉`.
fn support(text: &str) -> Option<(usize, usize)> {
    let mut text = text.trim_end();
    for (open, close) in BRACKETS {
        if let Some(inner) = text.strip_suffix(close)
            && let Some(at) = opening(text, open, close)
            && statement(inner[at + open.len_utf8()..].trim())
        {
            text = text[..at].trim_end();
        }
    }
    let end = text.strip_suffix("対応")?.len();
    let named = |c: char| c.is_ascii_alphanumeric() || " /.+-&".contains(c);
    let mut start = text[..end].trim_end_matches(named).len();
    // A number run into the word before counts what that word names, as `テクニック125`; one
    // after a dash begins the statement, as `―14/Plus対応`.
    let glued = text[..start].ends_with(|c: char| !c.is_whitespace() && !"―—─━〜~‐–".contains(c));
    if glued {
        let token = text[start..end]
            .find([' ', '/'])
            .map_or(end, |at| start + at);
        if text[start..token].bytes().all(|b| b.is_ascii_digit()) {
            start = token;
        }
    }
    text[start..end]
        .bytes()
        .any(|b| b.is_ascii_alphanumeric())
        .then_some((start, end))
}

/// A word or number the other title must state to name the same book.
enum Need {
    /// A volume number, which must stand as a word of its own: `1Q84` is not volume 1.
    Word(String),
    /// A volume or part named by words, as `実践編`, which the other title must contain, in its
    /// words or in a note.
    Text(String),
}

impl Need {
    fn met(&self, other: &Title) -> bool {
        match self {
            Self::Word(word) => other.words.contains(word),
            Self::Text(text) => {
                other.key.contains(text.as_str()) || other.full_key.contains(text.as_str())
            }
        }
    }
}

/// A word that names a part of a work, as `発展編`: a part is a volume by another name.
fn part_name(text: &str) -> bool {
    let word = key(text);
    length(&word) >= 2 && (word.ends_with('編') || word.ends_with('篇'))
}

/// The name of a numbered series, the numbers that place a book in it and the marks between
/// them, as `技術文庫 124`, `技術文庫 ; 123` or `ドラゴンブック 7-29`. A series numbered in two
/// ways writes each way with its own marks, as `7-11` and `114,115`.
fn series_code(text: &str) -> Option<SeriesCode> {
    let at = text.find(|c: char| c.is_ascii_digit())?;
    let name = key(&text[..at]);
    let mut numbers = Vec::new();
    digit_runs(&text[at..], &mut numbers);
    let marks = text[at..]
        .chars()
        .skip_while(char::is_ascii_digit)
        .take_while(|c| !c.is_whitespace())
        .filter(|c| !c.is_ascii_digit())
        .collect();
    (!name.is_empty()).then_some(SeriesCode {
        name,
        numbers,
        marks,
    })
}

#[derive(Clone)]
struct SeriesCode {
    name: String,
    numbers: Vec<String>,
    /// The marks between the numbers of the code, as `-` in `7-29`.
    marks: String,
}

/// A title split into the words it is compared by.
struct Title {
    /// The keys of its words: separated by punctuation or spaces, and wherever Latin letters or
    /// digits meet another script.
    words: Vec<String>,
    /// The words split at every mark as well, as `春期・秋期` into `春期` and `秋期`, sorted: titles
    /// with the same atoms say the same thing in another order.
    atoms: Vec<String>,
    /// The words of the whole title, notes included, in order, and their key.
    full: Vec<String>,
    full_key: String,
    key: String,
    /// The character pairs of the key, and of the whole title with its notes, as [`grams`]
    /// gives them.
    grams: Vec<(char, char)>,
    full_grams: Vec<(char, char)>,
    /// Where each subtitle begins. A companion suffix qualifies its own section only.
    parts: Vec<usize>,
    /// The words that continue the one before them with no space or mark between, where Latin
    /// letters or digits meet another script.
    glued: Vec<usize>,
    /// Name of the volume, separate from the title of the work, and its words.
    part: String,
    part_words: Vec<String>,
    /// The volumes the title states as words of their own, as `第2巻`, `(2)` or `下`, and in the
    /// volume field.
    volumes: Vec<String>,
    /// Every number and volume the title states.
    numbers: Vec<String>,
    /// The numbers that tell this book from another volume, year or version: those of the title
    /// proper, of a word that is only a volume, and of the volume and part fields. A number
    /// inside a subtitle describes the content, as `208問`.
    binding: Vec<String>,
    /// The edition the title states, as `第3版`.
    label: Option<String>,
    /// A subtitle states the edition, as `: the 2nd edition`: the title proper alone names
    /// another edition.
    edition_subtitle: bool,
    format: Option<Format>,
    /// The key of the title proper, the words before the first subtitle, with the volume and
    /// part: the words a catalogue keeps when it drops subtitles. The name of a numbered volume
    /// is left out, as a store may list `資料事典 第17巻 索引` as `資料事典 (17)`.
    proper: String,
    /// The keys of the bracketed notes that name something, as a series or a part, rather than
    /// a format or an edition.
    notes: Vec<String>,
    /// The key of every note with the numbers it states, as `[Part5&6 文法]`: a store may put
    /// part of the title in brackets.
    noted: Vec<(String, Vec<String>)>,
    /// The volume and the named parts: a title that names one part names no other part, nor
    /// the whole work.
    required: Vec<Need>,
    /// The numbered series the notes name.
    codes: Vec<SeriesCode>,
    /// Each word of the whole title, notes included, that numbers follow, with those numbers, as
    /// `part` with `5` and `6` in `[Part5&6 文法]`. Edition statements number nothing.
    labelled: Vec<(String, Vec<String>)>,
    /// The words that say what the book is to its series, in the order of [`KINDS`].
    kinds: Vec<&'static str>,
    /// The kinds the title proper or a note states. A subtitle may only describe the book, as
    /// `歪曲の舞踏: 永い後日談のネクロニカ ESPサプリメント`.
    named_kinds: Vec<&'static str>,
    /// The listing was cut short inside a name the edition states, and the words left are those
    /// before it: what came between them and the name, as the volume, is unknown.
    cut: bool,
    /// The keys of the words the title puts in round brackets between its own, as `お姫様` in
    /// `勇者の婚約者（お姫様）をうっかり`: a gloss a listing may leave out.
    asides: Vec<String>,
    /// What the book supports, as `java` for `Java対応`, by the statement that ends a segment of
    /// the title, the part or a note, as [`support_names`] gives it.
    support: Vec<String>,
}

/// Words a title ends a word with to say what the book is to its series: a book that binds
/// others, as `総集編`, `上下合本` or `3冊セット`, or a companion to another, as `サプリメント` or
/// `解答集`. Titles that differ in them name different books, whatever else they share.
const KINDS: &[&str] = &[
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

impl Title {
    fn new(title: &str, volume: Option<&str>, part: Option<&str>) -> Self {
        let text = title_text(title);
        let japanese = !key(&text).is_ascii();
        let mut notes = Vec::new();
        let body = strip_notes(&text, &mut notes, japanese);
        // A note in angle brackets names a part of the work, as `パラノイア〈インターナルセキュリティ〉`,
        // where another bracket may hold the store's series. One with a number states the years
        // or the volume instead, as `〈令和09-10年〉`, which the other title may write otherwise.
        let angled = |note: &str| {
            text[..note.as_ptr().addr() - text.as_ptr().addr()].ends_with('〈')
                && !note.chars().any(|c| c.is_ascii_digit())
                && !statement(note.trim())
                && format(note).is_none()
        };
        let mut collected = Collected {
            required: notes
                .iter()
                .filter(|note| {
                    (part_name(note) || angled(note)) && volume_word(note, japanese).is_none()
                })
                .map(|note| Need::Text(key(note)))
                .collect(),
            label: notes
                .iter()
                .map(|note| note.trim())
                .find(|note| statement(note))
                .or_else(|| inline_edition(body))
                .map(str::to_owned),
            japanese,
            ..Collected::default()
        };
        let codes = notes.iter().filter_map(|note| series_code(note)).collect();
        collected.support = notes.iter().flat_map(|note| support_names(note)).collect();
        collected.body(body);
        let mut form = notes.iter().find_map(|note| format(note));
        let mut named = Vec::new();
        for (extra, is_part) in [(volume, false), (part, true)] {
            let Some(extra) = extra else {
                continue;
            };
            let extra = title_text(extra);
            let mut remarks = Vec::new();
            let extra = strip_notes(&extra, &mut remarks, japanese);
            form = form.or_else(|| remarks.iter().find_map(|note| format(note)));
            if let Some(added) = collected.extra(extra, is_part)
                && is_part
            {
                named = added;
            }
        }
        let Collected {
            words,
            mut atoms,
            mut numbers,
            mut binding,
            mut volumes,
            mut proper_words,
            parts,
            glued,
            required,
            label,
            edition_subtitle,
            support,
            ..
        } = collected;
        let place = (!named.is_empty())
            .then(|| {
                (0..proper_words.len())
                    .rev()
                    .find(|&at| proper_words[at..].starts_with(&named))
            })
            .flatten();
        if (volume.is_some() || !binding.is_empty())
            && let Some(at) = place
        {
            proper_words.drain(at..at + named.len());
        }
        let noted = notes
            .iter()
            .map(|note| {
                let mut found = Vec::new();
                let mut stated = Vec::new();
                split_scripts(note, japanese, &mut found);
                for word in &found {
                    digit_runs(word, &mut stated);
                }
                (found.concat(), stated)
            })
            .collect();
        let notes: Vec<String> = notes
            .iter()
            .filter(|note| !statement(note.trim()) && format(note).is_none())
            .map(|note| key(note))
            .filter(|note| !note.is_empty())
            .collect();
        let asides = body
            .match_indices('(')
            .filter_map(|(at, _)| body[at + 1..].split_once(')'))
            .map(|(aside, _)| key(aside))
            .filter(|aside| !aside.is_empty())
            .collect();
        let mut full = Vec::new();
        let mut labelled: Vec<(String, Vec<String>)> = Vec::new();
        let mut naming: Option<usize> = None;
        for (raw, japanese) in raw_words(&text, japanese) {
            let start = full.len();
            split_word(raw, japanese, &mut full);
            if split_statement(raw).1.is_some() {
                naming = None;
                continue;
            }
            for at in start..full.len() {
                let word = &full[at];
                if word.is_empty() {
                    continue;
                }
                if !word.bytes().all(|b| b.is_ascii_digit()) {
                    naming = Some(at);
                    continue;
                }
                let Some(name) = naming.map(|at| &full[at]) else {
                    continue;
                };
                let number = digits(word);
                match labelled.iter_mut().find(|(other, _)| other == name) {
                    Some((_, numbers)) if numbers.contains(&number) => {}
                    Some((_, numbers)) => numbers.push(number),
                    None => labelled.push((name.clone(), vec![number])),
                }
            }
        }
        atoms.sort_unstable();
        let stated = |words: &[String]| -> Vec<&'static str> {
            KINDS
                .iter()
                .copied()
                .filter(|marker| {
                    words
                        .iter()
                        .chain(&notes)
                        .any(|word| word.ends_with(marker))
                })
                .collect()
        };
        let kinds = stated(&words);
        let named_kinds = stated(&proper_words);
        numbers.extend_from_slice(&binding);
        numbers.sort_unstable();
        numbers.dedup();
        binding.sort_unstable();
        binding.dedup();
        volumes.sort_unstable();
        volumes.dedup();
        let key = words.concat();
        let proper = proper_words.concat();
        let full_key = full.concat();
        Self {
            grams: grams(&key),
            full_grams: grams(&full_key),
            full_key,
            parts,
            glued,
            part: named.concat(),
            part_words: named,
            volumes,
            key,
            words,
            atoms,
            full,
            numbers,
            binding,
            label,
            edition_subtitle,
            format: form,
            proper,
            notes,
            noted,
            required,
            codes,
            labelled,
            kinds,
            named_kinds,
            cut: false,
            asides,
            support,
        }
    }
}

/// The words [`Title::new`] collects from a title and the volume and part a store gives apart.
#[derive(Default)]
struct Collected {
    words: Vec<String>,
    atoms: Vec<String>,
    numbers: Vec<String>,
    binding: Vec<String>,
    volumes: Vec<String>,
    proper_words: Vec<String>,
    parts: Vec<usize>,
    glued: Vec<usize>,
    required: Vec<Need>,
    label: Option<String>,
    edition_subtitle: bool,
    support: Vec<String>,
    japanese: bool,
}

impl Collected {
    /// Adds the words of the title without its notes, part by part. A subtitle that states an
    /// edition in English, as `: the 2nd edition`, keeps its words but also gives the label.
    fn body(&mut self, body: &str) {
        let mut proper = true;
        for segment in segments(body) {
            if !self.words.is_empty() && edition_number(segment.trim()).is_some() {
                self.edition_subtitle = true;
                self.label.get_or_insert_with(|| segment.trim().to_owned());
            }
            self.parts.push(self.words.len());
            self.support.extend(support_names(segment));
            let mut counted = counts(segment);
            let raws = raw_words(segment, self.japanese);
            if !self.words.is_empty() && supports(segment) {
                for &(raw, japanese) in &raws {
                    if split_statement(raw).1.is_some() {
                        self.word(raw, japanese, false, &mut counted);
                    } else {
                        self.plain(raw, japanese, self.words.len(), false, &mut counted);
                    }
                }
                proper = false;
                continue;
            }
            let latin = |raw: &str| raw.len() >= 2 && raw.bytes().all(|b| b.is_ascii_alphabetic());
            for (at, &(raw, japanese)) in raws.iter().enumerate() {
                // Between English words of a subtitle a number counts what follows, as `100
                // Years` in `A Visual Encyclopedia of 100 Years`: it numbers no volume.
                let counting = !proper
                    && raw.bytes().all(|b| b.is_ascii_digit())
                    && at.checked_sub(1).is_some_and(|before| {
                        let before = raws[before].0;
                        latin(before)
                            && !["volume", "vol", "issue", "part", "no"]
                                .contains(&key(before).as_str())
                    })
                    && raws.get(at + 1).is_some_and(|&(after, _)| latin(after));
                if counting {
                    self.plain(raw, japanese, self.words.len(), proper, &mut counted);
                } else {
                    self.word(raw, japanese, proper, &mut counted);
                }
            }
            proper &= self.words.is_empty();
        }
    }

    /// Adds one word of the title. `japanese` tells whether a single letter of the word may be a
    /// Roman numeral, `proper` whether the word is in the title proper, and `counted` holds the
    /// numbers its part counts things with, as `3冊`.
    fn word(&mut self, raw: &str, japanese: bool, proper: bool, counted: &mut Vec<String>) {
        // Without a word break before an extra, its name can include the
        // title itself. Do not drop that title as an edition statement.
        let (rest, found) = if self.words.is_empty() && with_extra(raw) {
            (raw, Some(raw))
        } else {
            split_statement(raw)
        };
        if let Some(found) = found
            && self.label.is_none()
        {
            self.label = Some(found.to_owned());
        }
        // `Vol.` before a number only says that a volume follows.
        if matches!(key(rest).as_str(), "vol" | "volume" | "part") {
            return;
        }
        let start = self.words.len();
        // A volume is one word however it is written, as `第2巻`, `Vol.2` or `(2)`.
        if let Some(number) = volume_word(rest, japanese) {
            self.volume(number, proper);
        } else if let Some((number, half)) = halved(rest, japanese) {
            self.volume(number, proper);
            self.volume(half.to_owned(), proper);
        } else {
            self.plain(rest, japanese, start, proper, counted);
        }
        if proper {
            self.proper_words.extend_from_slice(&self.words[start..]);
        }
    }

    /// Adds a volume the title states as a word of its own.
    fn volume(&mut self, number: String, proper: bool) {
        self.atoms.push(number.clone());
        self.words.push(number.clone());
        // A store writes `: 0` after a title that has no volume.
        if proper || number != "0" {
            self.volumes.push(number.clone());
            self.binding.push(number);
        }
    }

    /// Adds a word that is not a volume, whose pieces start at `start` in `words`.
    fn plain(
        &mut self,
        rest: &str,
        japanese: bool,
        start: usize,
        proper: bool,
        counted: &mut Vec<String>,
    ) {
        // A subtitle may be left out, so only the title proper names a part.
        if proper && part_name(rest) {
            self.required.push(Need::Text(key(rest)));
        }
        split_scripts(rest, japanese, &mut self.words);
        self.glued.extend(start + 1..self.words.len());
        for piece in rest.split(|c: char| !kept(c)) {
            split_scripts(piece, japanese, &mut self.atoms);
        }
        let found = self.numbers.len();
        for word in &self.words[start..] {
            digit_runs(word, &mut self.numbers);
        }
        if !proper {
            return;
        }
        for number in &self.numbers[found..] {
            match counted.iter().position(|count| count == number) {
                Some(at) => {
                    counted.swap_remove(at);
                }
                None => self.binding.push(number.clone()),
            }
        }
    }

    /// Adds the volume or part a store gives apart from the title, unless the title already
    /// spells it, and returns its words. A store gives volume `0` to a title that has no volume,
    /// which adds nothing.
    fn extra(&mut self, extra: &str, is_part: bool) -> Option<Vec<String>> {
        // A catalogue may record the edition an annual book dates by, as `2027年版`, as its
        // volume, which a listing states as the edition.
        let whole = extra.trim();
        if !is_part && !whole.contains(char::is_whitespace) && statement(whole) {
            self.label.get_or_insert_with(|| whole.to_owned());
            return None;
        }
        // What the book supports, as `14/Plus対応` after the subtitle a store gives as the part,
        // names no part.
        let extra = if is_part {
            self.support.extend(support_names(extra));
            if supports(extra) {
                return None;
            }
            supported_at(extra).map_or(extra, |at| &extra[..at])
        } else {
            extra
        };
        let numbers = volume_numbers(extra, self.japanese);
        if !is_part && matches!(numbers.as_slice(), [only] if only == "0") {
            return None;
        }
        let mut added = Vec::new();
        if numbers.is_empty() {
            for raw in extra.split(|c: char| c.is_whitespace() || SEPARATORS.contains(c)) {
                split_word(raw, self.japanese, &mut added);
            }
        } else {
            added.clone_from(&numbers);
        }
        let joined = added.concat();
        if !is_part {
            self.require(&numbers, &joined);
        }
        // A volume named by a word, as `悪`, may end the series name, as `シノビガミ悪`.
        let glued = || {
            numbers.is_empty()
                && self
                    .words
                    .iter()
                    .any(|word| word.len() > joined.len() && word.ends_with(joined.as_str()))
        };
        if added.is_empty() || glued() {
            return Some(added);
        }
        if spelled(&self.words, &joined) {
            // A catalogue heading spells the volume after the subtitle; it still names the
            // volume of the title proper.
            if !numbers.is_empty() && !is_part && !spelled(&self.proper_words, &joined) {
                self.proper_words.extend_from_slice(&added);
            }
            return Some(added);
        }
        if numbers.is_empty() {
            for word in &added {
                digit_runs(word, &mut self.binding);
            }
        } else {
            self.binding.extend_from_slice(&numbers);
        }
        self.proper_words.extend_from_slice(&added);
        self.atoms.extend_from_slice(&added);
        self.words.extend_from_slice(&added);
        Some(added)
    }

    /// Records what the volume a store gives apart from the title asks of the other title: each
    /// number it states, or else its words.
    fn require(&mut self, numbers: &[String], joined: &str) {
        if numbers.is_empty() {
            if !joined.is_empty() {
                self.required.push(Need::Text(joined.to_owned()));
            }
            return;
        }
        for number in numbers {
            self.volumes.push(number.clone());
            self.required.push(Need::Word(number.clone()));
        }
    }
}

/// The numbers a volume a store gives apart from the title states, if it states one. A catalogue
/// can append the issue year to a serial number, e.g. Issue01(2022), or give the half of a volume
/// after it, as `第1巻上`, which the title spells as two words.
fn volume_numbers(extra: &str, japanese: bool) -> Vec<String> {
    volume_word(extra, japanese)
        .or_else(|| {
            let (issue, year) = extra.strip_suffix(')')?.rsplit_once('(')?;
            (issue.starts_with("issue")
                && year.len() == 4
                && year.bytes().all(|b| b.is_ascii_digit()))
            .then(|| volume_word(issue, japanese))?
        })
        .map(|number| vec![number])
        .or_else(|| halved(extra, japanese).map(|(number, half)| vec![number, half.to_owned()]))
        .unwrap_or_default()
}

impl Title {
    /// Whether every kind the title names is one the other title states somewhere, or a word of
    /// its own before the end of the other title, which this title holds whole: a catalogue may
    /// drop the kind after the series name, as `リプレイ` from
    /// `ソード・ワールド2.5リプレイ … 冒険者たちの幻獣戦線`.
    fn kinds_within(&self, other: &Self) -> bool {
        let held = || {
            other
                .words
                .iter()
                .all(|word| self.full_key.contains(word.as_str()))
        };
        self.named_kinds.iter().all(|kind| {
            other.kinds.contains(kind)
                || other.words.last().is_some_and(|last| {
                    self.words
                        .iter()
                        .position(|word| word == kind)
                        .is_some_and(|at| self.words[at + 1..].contains(last))
                        && held()
                })
        })
    }

    /// A kind following a complete title names a companion of that book. A kind after
    /// just the series name may instead be omitted by the catalogue.
    fn companion(&self, other: &Self) -> bool {
        self.words.iter().enumerate().any(|(at, word)| {
            if !KINDS.contains(&word.as_str()) || other.kinds.contains(&word.as_str()) {
                return false;
            }
            let start = self
                .parts
                .iter()
                .rev()
                .find(|&&start| start <= at)
                .copied()
                .unwrap_or(0);
            spelled(&self.words[start..at], &other.key)
        })
    }

    /// Whether this title is words of its own, as the label a store files a book under, followed
    /// by the start of the stored title: its title proper of two words or more, or the title cut
    /// to a fixed width, as `花とゆめコミックススペシャル 魔導書令嬢 〈1〉 - 伝説の魔導書を修復したら最強の精霊が味方になりまし`
    /// for `魔導書令嬢 : 伝説の魔導書を修復したら最強の精霊が味方になりました 1`. Where each puts
    /// its volume does not matter.
    fn after_label(&self, stored: &Self) -> bool {
        let unnumbered = |title: &Self, words: &[String]| -> String {
            words
                .iter()
                .filter(|word| !title.volumes.contains(word))
                .map(String::as_str)
                .collect()
        };
        let whole = unnumbered(stored, &stored.words);
        (1..self.words.len()).any(|lead| {
            let rest = unnumbered(self, &self.words[lead..]);
            self.words[..lead]
                .iter()
                .all(|word| word.chars().any(char::is_alphabetic) && !stored.full.contains(word))
                // A one-word title needs another word or the same edition, as `2022～2023年版`.
                && (rest == stored.proper
                    && (self.words.len() - lead >= 2
                        || self.label.is_some() && self.label == stored.label)
                    || length(&rest) >= CUT && whole.len() > rest.len() && whole.starts_with(&rest))
        })
    }

    /// Whether this title holds every telling word of the other, wherever it puts them and
    /// whatever it inserts, as `ナイトウィザード The 2nd Edition ファンブック スターダスト・ティアーズ`
    /// holds `ナイトウィザード スターダスト・ティアーズ`. A run of Latin words it lacks is held by a
    /// kana word of this title that reads it, as `パワー・オブ・ラブ` reads `POWER of LOVE`; half
    /// the consonants are not a reading, as `サプリメント` is none of `STAR LIGHT`.
    fn holds_words(&self, other: &Self) -> bool {
        let reads = |run: &str| {
            let sound = latin_sound(run);
            self.words.iter().any(|word| {
                word.chars().all(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
                    && alike(&sound, &kana_sound(word)) >= 0.7
            })
        };
        let mut run = String::new();
        for word in telling(&other.words) {
            if self.full_key.contains(word.as_str()) {
                if !run.is_empty() && !reads(&run) {
                    return false;
                }
                run.clear();
            } else if word.bytes().all(|b| b.is_ascii_alphanumeric())
                && word.bytes().any(|b| b.is_ascii_alphabetic())
            {
                if !run.is_empty() {
                    run.push(' ');
                }
                run.push_str(word);
            } else {
                return false;
            }
        }
        run.is_empty() || reads(&run)
    }

    /// A store may attach a Roman volume to a Latin heading. Only split it at a known
    /// heading, with both the catalogue's number and its distinctive part title present.
    fn joined_volume(&self, stored: &Self) -> bool {
        if !self.binding.is_empty() || stored.part.is_empty() || !self.key.ends_with(&stored.part) {
            return false;
        }
        let [volume] = stored.volumes.as_slice() else {
            return false;
        };
        let Some(head) = stored.proper.strip_suffix(volume) else {
            return false;
        };
        !head.is_empty()
            && head.is_ascii()
            && self.words.first().is_some_and(|word| {
                word.strip_prefix(head)
                    .and_then(|suffix| roman(suffix, true))
                    .is_some_and(|n| volume.parse() == Ok(n))
            })
    }

    /// Whether the title states no number, gives the whole heading of the stored title, which
    /// adds only a volume to it, and runs on past the heading with words of its own, as
    /// `姉さま河岸見世相談処 未練づくし` for `姉さま河岸見世相談処. [2]`: a store may name a volume
    /// by its part title where the catalogue numbers it. Another volume may bear that name as
    /// well, so this only offers the book.
    fn titles_volume(&self, stored: &Self) -> bool {
        let [volume] = stored.volumes.as_slice() else {
            return false;
        };
        self.numbers.is_empty()
            && stored.part.is_empty()
            && stored
                .key
                .strip_suffix(volume.as_str())
                .is_some_and(|head| {
                    !head.is_empty() && !self.key.ends_with(head) && spelled(&self.words, head)
                })
    }

    /// A heading may put the work in parentheses after its part title. It must name
    /// both, and any volume number in the note must agree.
    fn names_part(&self, other: &Self) -> bool {
        if other.part.is_empty() || self.key != other.part || !self.binding.is_empty() {
            return false;
        }
        let work: String = other
            .words
            .iter()
            .filter(|word| !other.volumes.contains(word))
            .map(String::as_str)
            .collect();
        let work = work.strip_suffix(&other.part).unwrap_or(&work);
        !work.is_empty()
            && self.noted.iter().any(|(note, stated)| {
                note.contains(work) && stated.iter().all(|n| other.volumes.contains(n))
            })
    }

    /// Whether the title gives the other whole and ends with a section of words the other lacks
    /// and every number it states, as `アイダ王女の小さな月―魔法の国ザンス〈21〉` for
    /// `アイダ王女の小さな月`: the name and number of a series a store adds, when the other title
    /// states no number at all, not a volume of the work.
    fn numbers_in_series(&self, other: &Self) -> bool {
        if self.binding.is_empty() || !other.numbers.is_empty() {
            return false;
        }
        (0..self.words.len())
            .filter_map(|start| spelled_from(&self.words, start, &other.key))
            .any(|end| {
                let rest = &self.words[end..];
                self.parts.contains(&end)
                    && rest.last().is_some_and(|last| self.binding.contains(last))
                    && self.binding.iter().all(|number| rest.contains(number))
                    && rest.iter().all(|word| {
                        self.binding.contains(word)
                            || tells(word) && !other.full_key.contains(word.as_str())
                    })
                    && rest.iter().any(|word| !self.binding.contains(word))
            })
    }

    /// Whether every telling word of the title proper is one the other title holds: the words
    /// the title adds stand in its subtitles, which a catalogue may leave out or move.
    fn proper_within(&self, other: &Self) -> bool {
        let end = self
            .parts
            .iter()
            .copied()
            .find(|&start| start > 0)
            .unwrap_or(self.words.len());
        telling(&self.words[..end]).all(|word| other.full_key.contains(word.as_str()))
    }

    /// The other heading must occur as whole words. A numbered volume can omit its
    /// part title, but an added name such as `上級ルールブック` identifies a sibling.
    fn heading(&self, other: &Self) -> Heading {
        // A name glued inside a phrase on both sides, as `JavaScript` in
        // `PythonとJavaScriptではじめる`, is a word of that phrase, not a heading.
        let standing = (0..self.words.len()).find_map(|start| {
            spelled_from(&self.words, start, &other.key)
                .filter(|end| !(self.glued.contains(&start) && self.glued.contains(end)))
        });
        let Some(end) = standing else {
            return if !other.part.is_empty() && other.proper == self.key {
                Heading::Complete
            } else {
                Heading::Absent
            };
        };
        let next = self
            .parts
            .iter()
            .copied()
            .find(|&start| start >= end)
            .unwrap_or(self.words.len());
        if self.words[end..next].iter().any(|word| {
            !CORE.contains(&word.as_str()) && CORE.iter().any(|core| word.ends_with(core))
        }) {
            Heading::Sibling
        } else {
            Heading::Complete
        }
    }

    /// The store cut the subtitle short, not the title proper. A complete
    /// subtitle followed by a second one in the catalogue is also a prefix.
    fn clips_subtitle(&self, stored: &Self, body: Overlap) -> bool {
        !stored.proper.is_empty()
            && !stored.edition_subtitle
            && self.key.len() > stored.proper.len()
            && self.key.len() < stored.key.len()
            && self.key.starts_with(&stored.proper)
            && stored.key.starts_with(&self.key)
            && (body.dice >= ALIKE || spelled(&stored.words, &self.key))
    }

    /// The title ends inside a word of the stored one, as a store cuts a long title to a fixed
    /// width.
    fn cut_within(&self, stored: &Self) -> bool {
        stored.key.len() > self.key.len()
            && stored.key.starts_with(&self.key)
            && self.words.last().is_some_and(|last| {
                !stored.words.contains(last)
                    && stored
                        .words
                        .iter()
                        .any(|word| word.len() > last.len() && word.starts_with(last.as_str()))
            })
    }

    /// A store may cut a long heading to fit and print the volume separately,
    /// before or after the subtitle. Compare the whole prefix, not a shared
    /// series name or a matching number somewhere inside a word. What a store
    /// prints after the volume may be the subtitle the catalogue puts before it.
    /// The stored title may open with a note the store prints as words, as
    /// `《最強ステータス》を引き継いで`, and gloss a word in brackets the store leaves out, as
    /// `婚約者（お姫様）`. Before a long title cut so, the store may set a label of Latin words the
    /// stored title lacks, as `HAREM`.
    fn clips_volume(&self, stored: &Self) -> bool {
        let [volume] = self.volumes.as_slice() else {
            return false;
        };
        if stored.volumes != self.volumes || !stored.part.is_empty() {
            return false;
        }
        let without = |words: &[String]| -> Option<String> {
            let at = words.iter().position(|word| word == volume)?;
            Some(
                words[..at]
                    .iter()
                    .chain(&words[at + 1..])
                    .map(String::as_str)
                    .collect(),
            )
        };
        let wholes: Vec<String> = [&stored.words, &stored.full]
            .into_iter()
            .filter_map(|words| without(words))
            .flat_map(|whole| {
                let unglossed = stored.asides.iter().fold(whole.clone(), |whole, aside| {
                    whole.replacen(aside.as_str(), "", 1)
                });
                [whole, unglossed]
            })
            .collect();
        let label = |word: &String| {
            word.len() >= 3
                && word.bytes().all(|b| b.is_ascii_alphabetic())
                && !stored.full.contains(word)
        };
        (0..self.words.len())
            .take_while(|&lead| self.words[..lead].iter().all(label))
            .any(|lead| {
                without(&self.words[lead..]).is_some_and(|prefix| {
                    !prefix.is_empty()
                        && (lead == 0 || length(&prefix) >= CUT)
                        && wholes
                            .iter()
                            .any(|whole| whole.len() > prefix.len() && whole.starts_with(&prefix))
                })
            })
    }

    /// An extra word in the middle of the title proper can name a different
    /// work even when both the series and the part at the end match. A number
    /// may be attached to that word in one listing and spaced in the other.
    fn inserts_word(&self, other: &Self, listing: bool) -> bool {
        if self.proper.len() <= other.proper.len() || self.proper.ends_with(&other.proper) {
            return false;
        }
        let gap = self.proper.len() - other.proper.len();
        let mut at = 0;
        for word in &self.words {
            if at >= other.proper.len() || !self.proper[at..].starts_with(word) {
                break;
            }
            if at != 0
                && let Some((extra, rest)) = word.split_at_checked(gap)
                // A store may insert a category between two words. A modifier
                // attached to the name itself changes it, in either direction: a
                // catalogue title that prefixes a word of the listing, as
                // `機械学習クックブック` for `クックブック`, names another book.
                && ((!listing
                    && (rest.is_empty()
                        || rest.starts_with(|c: char| c.is_ascii_digit())
                        || other.words.iter().any(|w| w == rest)))
                    || !rest.is_empty() && self.atoms.iter().any(|w| w == rest)
                        && other.words.iter().any(|w| w == rest))
                && tells(extra)
                && !KINDS.contains(&extra)
                && !other.full_key.contains(extra)
                && self.proper[at + gap..] == other.proper[at..]
            {
                return true;
            }
            if !other.proper[at..].starts_with(word) {
                break;
            }
            at += word.len();
        }
        false
    }

    /// Whether this title names a model by a Latin word right after its number that the other
    /// title leaves out before the same next word, as `iPhone 6s Plus 基本&活用ワザ` for
    /// `iPhone 6s基本&活用ワザ`: another model, which a store does not add to a title.
    fn extends_model(&self, other: &Self) -> bool {
        let model = |word: &str| {
            word.bytes().all(|b| b.is_ascii_alphanumeric())
                && word.bytes().any(|b| b.is_ascii_digit())
        };
        self.words.windows(3).any(|run| {
            let [number, name, next] = run else {
                return false;
            };
            model(number)
                && name.bytes().all(|b| b.is_ascii_alphabetic())
                && !next.is_ascii()
                && !other.full.contains(name)
                && other
                    .words
                    .windows(2)
                    .any(|pair| pair[0] == *number && pair[1] == *next)
        })
    }

    /// A shared edition statement is not a subtitle identifying the book.
    /// A name inserted between the heading and that statement names another work.
    fn expands_edition_heading(&self, other: &Self) -> bool {
        other.edition_subtitle
            && !other.proper.is_empty()
            && self
                .key
                .strip_prefix(&other.proper)
                .zip(other.key.strip_prefix(&other.proper))
                .is_some_and(|(rest, suffix)| {
                    !suffix.is_empty() && rest.len() > suffix.len() && rest.ends_with(suffix)
                })
    }

    /// A series may change just the subject between a common heading and
    /// a boilerplate ending such as the exam year. A store may also repeat
    /// the series before that heading. Align the words around the subject,
    /// not their positions from the start of the listing.
    fn replaces_subject(&self, other: &Self) -> bool {
        let (Some((end, mine)), Some((last, theirs))) =
            (self.words.split_last(), other.words.split_last())
        else {
            return false;
        };
        if !self.key.ends_with(last) && !other.key.ends_with(end) {
            return false;
        }
        let unique = |word: &str, title: &Self| {
            tells(word) && word.chars().nth(1).is_some() && !title.full_key.contains(word)
        };
        mine.windows(2).any(|pair| {
            unique(&pair[1], other)
                && theirs.windows(2).any(|words| {
                    // A different script can be an alternate spelling of
                    // the following name, not a replacement for a subject.
                    words[0] == pair[0]
                        && words[1].is_ascii() == pair[1].is_ascii()
                        && unique(&words[1], self)
                        && replaces(&pair[1..], &words[1..], [&[], &[]])
                })
        })
    }

    /// The same words, in any order.
    fn same_words(&self, other: &Self) -> bool {
        self.key == other.key || self.key.len() == other.key.len() && self.atoms == other.atoms
    }

    /// Whether the title states the number, in its words or in a note the other title writes as
    /// its own words.
    fn explains(&self, number: &str, other: &Self) -> bool {
        self.numbers
            .binary_search_by(|n| n.as_str().cmp(number))
            .is_ok()
            || self.noted.iter().any(|(note, stated)| {
                !note.is_empty()
                    && other.key.contains(note.as_str())
                    && stated.iter().any(|n| n == number)
            })
    }

    /// Neither title names something in a note that the other names differently, as
    /// `〈インターナルセキュリティ〉` and `〈ハイプログラマーズ〉`.
    fn notes_agree(&self, other: &Self) -> bool {
        self.notes.is_empty()
            || other.notes.is_empty()
            || self.notes.iter().any(|mine| {
                other
                    .notes
                    .iter()
                    .any(|theirs| mine.contains(theirs.as_str()) || theirs.contains(mine.as_str()))
            })
    }
}

/// Whether consecutive words spell the text exactly.
fn spelled(words: &[String], text: &str) -> bool {
    spelling(words, text).is_some()
}

/// The index after the first run of consecutive words that spells the text exactly.
fn spelling(words: &[String], text: &str) -> Option<usize> {
    (0..words.len()).find_map(|start| spelled_from(words, start, text))
}

/// The index after the words from `start` on that spell the text exactly.
fn spelled_from(words: &[String], start: usize, text: &str) -> Option<usize> {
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
fn split_word(raw: &str, japanese: bool, words: &mut Vec<String>) {
    match volume_word(raw, japanese) {
        Some(number) => words.push(number),
        None => split_scripts(raw, japanese, words),
    }
}

/// Splits a word where Latin letters or digits meet another script and where a mark separates
/// two numbers, as `5&6`, and writes a Roman numeral standing alone as digits.
fn split_scripts(word: &str, japanese: bool, words: &mut Vec<String>) {
    pieces(word, |range| words.push(piece(&word[range], japanese)));
}

/// The key of a piece of a word, with a Roman numeral standing alone written as digits.
fn piece(text: &str, japanese: bool) -> String {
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
fn pieces(word: &str, mut found: impl FnMut(std::ops::Range<usize>)) {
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
fn spans(text: &str, mut each: impl FnMut(usize, &str)) {
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if c.is_whitespace() || SEPARATORS.contains(c) {
            each(start, &text[start..at]);
            start = at + c.len_utf8();
        }
    }
    each(start, &text[start..]);
}

/// One title writes every letter in Latin and the other writes none in Latin: the titles cannot
/// be compared, as an English title for a Japanese one.
fn foreign(product: &Title, stored: &Title) -> bool {
    let latin = |key: &str| key.is_ascii() && key.bytes().any(|b| b.is_ascii_alphabetic());
    let none = |key: &str| !key.chars().any(|c| c.is_ascii_alphabetic());
    latin(&product.key) && none(&stored.key) || none(&product.key) && latin(&stored.key)
}

/// The pairs of adjacent characters of a key, sorted. A key of one character pairs with itself,
/// so that a title of one character, as `鳥`, can be compared.
fn grams(key: &str) -> Vec<(char, char)> {
    let chars: Vec<char> = key.chars().collect();
    let mut grams: Vec<(char, char)> = match chars.as_slice() {
        [one] => vec![(*one, *one)],
        _ => chars.windows(2).map(|pair| (pair[0], pair[1])).collect(),
    };
    grams.sort_unstable();
    grams
}

/// Whether each title keeps a run of two or more characters that the other lacks once the runs
/// they share, in any order, are matched longest first, or a word of one letter or digit in
/// neither kana nor kanji that is no number the other states. A sibling in a series replaces the
/// words that name the book, as `上級ルールブック` for `基本ルールブック`, `Φ` for `Δ` or `DX` for
/// `Ⅰ`; a listing of the same book adds, drops, moves or cuts words, respells a single character
/// inside a word, as `デ-タ` for `データ`, ends a word otherwise, as `版` for `対応`, or writes a
/// number in other figures. Each side comes with the numbers it states.
fn replaces(left: &[String], right: &[String], numbers: [&[String]; 2]) -> bool {
    // The characters of the words, and whether a word begins or ends before each position.
    let spell = |words: &[String]| {
        let mut chars = Vec::new();
        let mut bounds = vec![true];
        for word in words {
            chars.extend(word.chars());
            bounds.resize(chars.len(), false);
            bounds.push(true);
        }
        (chars, bounds)
    };
    let (left, left_bounds) = spell(left);
    let (right, right_bounds) = spell(right);
    let mut left_used = vec![false; left.len()];
    let mut right_used = vec![false; right.len()];
    loop {
        let (mut length, mut from, mut to) = (0, 0, 0);
        for at in 0..left.len() {
            for other in 0..right.len() {
                let run = (0..)
                    .take_while(|&n| {
                        at + n < left.len()
                            && other + n < right.len()
                            && !left_used[at + n]
                            && !right_used[other + n]
                            && left[at + n] == right[other + n]
                    })
                    .count();
                if run > length {
                    (length, from, to) = (run, at, other);
                }
            }
        }
        if length < 2 {
            break;
        }
        left_used[from..from + length].fill(true);
        right_used[to..to + length].fill(true);
    }
    let lacks = |chars: &[char], used: &[bool], bounds: &[bool], stated: &[String]| {
        let mut at = 0;
        while at < used.len() {
            let end = (at..used.len())
                .find(|&n| used[n] != used[at])
                .unwrap_or(used.len());
            let word = || {
                let letter = chars[at];
                bounds[at]
                    && bounds[end]
                    && letter.is_alphanumeric()
                    && script(letter.encode_utf8(&mut [0; 4])) == Script::Latin
                    && !stated.iter().any(|number| {
                        let mut figures = number.chars();
                        figures.next() == Some(chars[at]) && figures.next().is_none()
                    })
            };
            if !used[at] && (end - at >= 2 || word()) {
                return true;
            }
            at = end;
        }
        false
    };
    lacks(&left, &left_used, &left_bounds, numbers[1])
        && lacks(&right, &right_used, &right_bounds, numbers[0])
}

/// How much two titles share: the share of the character pairs both hold, and the share of each
/// title's pairs the other holds, which is whole when the other title contains it.
#[derive(Clone, Copy, Default)]
struct Overlap {
    dice: f64,
    left: f64,
    right: f64,
}

impl Overlap {
    fn of(left: &[(char, char)], right: &[(char, char)]) -> Self {
        if left.is_empty() || right.is_empty() {
            return Self::default();
        }
        let (mut at, mut other, mut shared) = (0, 0, 0u32);
        while at < left.len() && other < right.len() {
            match left[at].cmp(&right[other]) {
                Ordering::Less => at += 1,
                Ordering::Greater => other += 1,
                Ordering::Equal => {
                    shared += 1;
                    at += 1;
                    other += 1;
                }
            }
        }
        let shared = f64::from(shared);
        Self {
            dice: 2.0 * shared / count(left.len() + right.len()),
            left: shared / count(left.len()),
            right: shared / count(right.len()),
        }
    }
}

fn count(items: usize) -> f64 {
    f64::from(u32::try_from(items).unwrap_or(u32::MAX))
}

/// Words a part ends with to say that the book accompanies a volume rather than names it, besides
/// the [`KINDS`] of book.
const COMPANIONS: &[&str] = &[
    "別冊",
    "別巻",
    "付録",
    "外伝",
    "番外編",
    "増刊",
    "特別編",
    "副読本",
    "ガイドブック",
];

/// Whether a word says what the book is to a volume, as [`COMPANIONS`] and [`KINDS`] list.
fn accompanies(word: &str) -> bool {
    COMPANIONS
        .iter()
        .chain(KINDS)
        .any(|kind| word.ends_with(kind))
}

/// A catalogue may name a core manual by the game alone. A shared manual
/// designation says nothing about which game or revision it belongs to.
const CORE: &[&str] = &[
    "基本ルールブック",
    "公式ルールブック",
    "ルールブック",
    "基本ルール",
];

/// Whether a word tells titles apart: not a number, which [`Numbers`] compares, nor a word that
/// names a core book.
fn tells(word: &str) -> bool {
    !word.bytes().all(|b| b.is_ascii_digit()) && !CORE.contains(&word)
}

/// The words of a title that [tell](tells) it apart.
fn telling(words: &[String]) -> impl Iterator<Item = &String> {
    words.iter().filter(|word| tells(word))
}

/// The share of the characters of the telling words that the other title holds anywhere, notes
/// included. Words cut differently on each side, as `学研の図鑑` inside `新ポケット版学研の図鑑`,
/// still count. A volume is a number however it is written, as `下` for `2`: the numbers
/// compare it.
fn word_cover(title: &Title, other: &str) -> f64 {
    let (mut found, mut total) = (0, 0);
    for word in telling(&title.words).filter(|word| !title.volumes.contains(word)) {
        let size = length(word);
        total += size;
        if other.contains(word.as_str()) {
            found += size;
        }
    }
    if total == 0 {
        0.0
    } else {
        count(found) / count(total)
    }
}

/// A long shared ending distinguishes two books even when a catalogue inserts a series
/// or a second spelling between work and subtitle. A number alone is not such an ending, nor the
/// end of a word on both sides: `アイテムガイド` and `エネミーガイド` share no ending.
fn ending(left: &Title, right: &Title) -> f64 {
    // The same kind of manual exists for unrelated works, often from
    // the same writing team and publisher.
    if left.words.first() != right.words.first()
        && CORE
            .iter()
            .any(|kind| left.key.ends_with(kind) && right.key.ends_with(kind))
    {
        return 0.0;
    }
    let common = left
        .key
        .chars()
        .rev()
        .zip(right.key.chars().rev())
        .take_while(|(a, b)| a == b)
        .count();
    // Titles that share no telling word before a shared ending are books of one series, as the
    // anthologies `赤い猫 ミステリ短篇傑作選` and `あるフィルムの背景 ミステリ短篇傑作選`.
    fn lead(title: &Title, common: usize) -> &[String] {
        let mut size = 0;
        let ending = title
            .words
            .iter()
            .rev()
            .take_while(|word| {
                size += length(word);
                size <= common
            })
            .count();
        &title.words[..title.words.len() - ending]
    }
    let (left_lead, right_lead) = (lead(left, common), lead(right, common));
    let apart = |lead: &[String], other: &[String]| {
        let other = other.concat();
        telling(lead).next().is_some() && !telling(lead).any(|word| other.contains(word.as_str()))
    };
    if apart(left_lead, right_lead) && apart(right_lead, left_lead) {
        return 0.0;
    }
    // The longest shared ending that starts a word of the title.
    let whole = |title: &Title| {
        title
            .words
            .iter()
            .rev()
            .scan(0, |size, word| {
                *size += length(word);
                Some(*size)
            })
            .take_while(|&size| size <= common)
            .last()
            .unwrap_or(0)
    };
    let shared = whole(left).max(whole(right));
    let letters = left
        .key
        .chars()
        .rev()
        .take(shared)
        .filter(|c| c.is_alphabetic())
        .take(6)
        .count();
    count(letters) / 6.0
}

/// The consonants Latin letters sound, in classes kana share: `FAIRY TAIL` sounds `frtr`, as
/// `フェアリーテイル` does. Vowels are left out, as kana adds them where English has none, and so
/// is an `r` that closes a vowel before a consonant or the end of a word, as kana lengthens the
/// vowel instead: `STAR LIGHT` sounds `strt`, as `スターライト` does.
fn latin_sound(text: &str) -> Vec<char> {
    let vowel = |c: Option<char>| matches!(c, Some('a' | 'e' | 'i' | 'o' | 'u' | 'y'));
    // Anything but a letter ends a word.
    let letters: Vec<char> = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let mut sound = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        let next = letters.get(at + 1).copied();
        let (class, used) = match (letters[at], next) {
            (' ', _) => (None, 1),
            ('r', next) if at > 0 && vowel(Some(letters[at - 1])) && !vowel(next) => (None, 1),
            ('t', Some('h')) | ('s', Some('h')) => (Some('s'), 2),
            ('p', Some('h')) => (Some('f'), 2),
            ('c', Some('h')) => (Some('c'), 2),
            ('c', Some('k')) => (Some('k'), 2),
            ('g', Some('h')) => (None, 2),
            ('c', Some('e' | 'i' | 'y')) => (Some('s'), 1),
            ('c' | 'q' | 'k', _) => (Some('k'), 1),
            ('x', _) => {
                sound.push('k');
                (Some('s'), 1)
            }
            ('l', _) => (Some('r'), 1),
            ('v', _) => (Some('b'), 1),
            ('z', _) => (Some('s'), 1),
            ('a' | 'e' | 'i' | 'o' | 'u' | 'y', _) => (None, 1),
            (c, _) => (Some(c), 1),
        };
        if let Some(class) = class
            && sound.last() != Some(&class)
        {
            sound.push(class);
        }
        at += used;
    }
    sound
}

/// The consonants kana sound, in the classes of [`latin_sound`]. `ン` before `m`, `b` or `p`
/// sounds `m`, as in `ジャンプ` for `JUMP`.
fn kana_sound(text: &str) -> Vec<char> {
    // Hiragana sound as the katakana 0x60 above them.
    let katakana = |c: char| match c {
        '\u{3041}'..='\u{3096}' => char::from_u32(u32::from(c) + 0x60).unwrap_or(c),
        _ => c,
    };
    let mut sound = Vec::new();
    let mut chars = text.chars().map(katakana).peekable();
    while let Some(c) = chars.next() {
        let class = match c {
            'ン' if chars
                .peek()
                .is_some_and(|&next| matches!(kana_class(next), Some('m' | 'b' | 'p'))) =>
            {
                'm'
            }
            c => match kana_class(c) {
                Some(class) => class,
                None => continue,
            },
        };
        if sound.last() != Some(&class) {
            sound.push(class);
        }
    }
    sound
}

/// The consonant class of one katakana, if it sounds one.
fn kana_class(c: char) -> Option<char> {
    let class = match c {
        'カ' | 'キ' | 'ク' | 'ケ' | 'コ' => 'k',
        'ガ' | 'ギ' | 'グ' | 'ゲ' | 'ゴ' => 'g',
        'サ' | 'シ' | 'ス' | 'セ' | 'ソ' | 'ザ' | 'ズ' | 'ゼ' | 'ゾ' | 'ヅ' => 's',
        'ジ' | 'ヂ' => 'j',
        'タ' | 'テ' | 'ト' | 'ツ' => 't',
        'チ' => 'c',
        'ダ' | 'デ' | 'ド' => 'd',
        'ナ' | 'ニ' | 'ヌ' | 'ネ' | 'ノ' | 'ン' => 'n',
        'ハ' | 'ヒ' | 'ヘ' | 'ホ' => 'h',
        'フ' => 'f',
        'バ' | 'ビ' | 'ブ' | 'ベ' | 'ボ' | 'ヴ' => 'b',
        'パ' | 'ピ' | 'プ' | 'ペ' | 'ポ' => 'p',
        'マ' | 'ミ' | 'ム' | 'メ' | 'モ' => 'm',
        'ラ' | 'リ' | 'ル' | 'レ' | 'ロ' => 'r',
        'ワ' => 'w',
        _ => return None,
    };
    Some(class)
}

/// How alike two sounds are: one less the share of the longer that edits change. Sounds of
/// fewer than three consonants are too short to tell.
fn alike(left: &[char], right: &[char]) -> f64 {
    let longest = left.len().max(right.len());
    if left.len().min(right.len()) < 3 {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in right.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(a != b))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    1.0 - count(row[right.len()]) / count(longest)
}

/// How alike the words one title holds alone sound in Latin letters to the words the other
/// holds alone in kana, as `MERC STORIA` and `メルクストーリア`. A word of the other title inside
/// one of these words is not held alone, as `ゲームブック` in `フェアリーテイルゲームブック`
/// beside `FAIRY TAIL ゲームブック`. Zero unless one side holds only Latin letters and digits
/// alone and the other kana and no Latin letter.
fn sounds_alike(product: &Title, stored: &Title) -> f64 {
    let rest = |title: &Title, other: &Title| -> String {
        let mut rest = String::new();
        for word in telling(&title.words).filter(|word| !other.full_key.contains(word.as_str())) {
            let mut word = std::borrow::Cow::Borrowed(word.as_str());
            for shared in telling(&other.words).filter(|shared| length(shared) >= 2) {
                if word.contains(shared.as_str()) {
                    word = word.replace(shared.as_str(), "").into();
                }
            }
            rest.push_str(&word);
        }
        rest
    };
    let latin = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric());
    let kana = |text: &str| {
        text.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
            && !text.chars().any(|c| c.is_ascii_alphabetic())
    };
    let (mine, theirs) = (rest(product, stored), rest(stored, product));
    if latin(&mine) && kana(&theirs) {
        alike(&latin_sound(&mine), &kana_sound(&theirs))
    } else if kana(&mine) && latin(&theirs) {
        alike(&kana_sound(&mine), &latin_sound(&theirs))
    } else {
        0.0
    }
}

/// How the numbers that place each book in its series, its volume, year or version, agree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Numbers {
    /// Neither title states such a number.
    Unstated,
    /// Each title states every such number of the other.
    Same,
    /// Only one title states a number, that of the first volume: a store may list the first
    /// volume without its number, as it came out before the next.
    First,
    /// Only one title states a number.
    OneSide,
    /// Each title states a number the other does not.
    Different,
}

fn numbers(product: &Title, stored: &Title) -> Numbers {
    // The same word numbered differently, as `Part 5&6` and `Part 7`.
    let renumbered = product.labelled.iter().any(|(name, mine)| {
        stored
            .labelled
            .iter()
            .any(|(other, theirs)| other == name && !mine.iter().any(|n| theirs.contains(n)))
    });
    if renumbered {
        return Numbers::Different;
    }
    let unexplained = |title: &Title, other: &Title| -> Vec<String> {
        // A store may name a numbered volume by its part title alone, as `包丁さんのうわさ
        // カワタレドキの儀式` for its second volume.
        let named = !title.part.is_empty() && spelled(&other.words, &title.part);
        title
            .binding
            .iter()
            .filter(|number| {
                !other.explains(number, title) && !(named && title.volumes.contains(number))
            })
            .cloned()
            .collect()
    };
    // A core manual is the first book of its game: a title that states no number but names one
    // the other title lacks is not the volume the other numbers otherwise, as
    // `幻奏戦記Ru/Li/Lu/Ra 基本ルールブック` for `幻奏戦記Ru/Li/Lu/Ra Ⅱ`.
    let core = |title: &Title, other: &Title| {
        title.binding.is_empty()
            && title
                .words
                .iter()
                .any(|word| CORE.contains(&word.as_str()) && !other.words.contains(word))
    };
    match (
        unexplained(product, stored).as_slice(),
        unexplained(stored, product).as_slice(),
    ) {
        ([], []) if product.binding.is_empty() && stored.binding.is_empty() => Numbers::Unstated,
        ([], []) => Numbers::Same,
        ([_, ..], [_, ..]) => Numbers::Different,
        ([first], []) | ([], [first]) if first == "1" => Numbers::First,
        ([_, ..], []) if core(stored, product) => Numbers::Different,
        ([], [_, ..]) if core(product, stored) => Numbers::Different,
        _ => Numbers::OneSide,
    }
}

/// How the volumes each title states as words of their own agree, if both state one.
fn same_volume(product: &Title, stored: &Title) -> Option<bool> {
    (!product.volumes.is_empty() && !stored.volumes.is_empty()).then(|| {
        product
            .volumes
            .iter()
            .any(|volume| stored.volumes.contains(volume))
    })
}

/// Explicit fields are stronger than a coincidental match inside the title. When a numbered
/// volume is given by number alone, on either side, its part may be absent, but not replaced. A
/// catalogue may leave out the name of a volume, as `同志国開戦` for `アジア発世界大戦 1`, but a
/// part only the listing gives that says what the book is to the volume names another book, as
/// `別冊`, and so does one that names a special edition, as `小冊子付き特装版`.
fn incompatible(product: &Title, stored: &Title, numbers: Numbers, volumes: Option<bool>) -> bool {
    let missing = |title: &Title, other: &Title, catalogued: bool| {
        // The same words name the same book, unless each names a part in a note that the other
        // lacks, as `パラノイア〈ハイプログラマーズ〉` for `パラノイア〈インターナルセキュリティ〉`.
        if title.key == other.key
            && title.binding == other.binding
            && (other.required.is_empty() || title.required.iter().all(|need| need.met(other)))
        {
            return false;
        }
        let omission = volumes == Some(true)
            && !title.part.is_empty()
            && other.key == title.proper
            && (catalogued
                || other.part.is_empty()
                    && !title
                        .part_words
                        .iter()
                        .any(|word| accompanies(word) || word.ends_with("特装版")));
        // A store cuts a long listing to a fixed width, inside a word of the part if need be, as
        // `初めてのWebGL 2 JavaScriptで開発するリアルタイム3Dアプ` for the part
        // `JavaScriptで開発するリアルタイム3Dアプリケーション`.
        let cut = catalogued
            && length(&other.key) >= CUT
            && other.cut_within(title)
            && title
                .key
                .find(title.part.as_str())
                .is_some_and(|at| at < other.key.len());
        // The other title may give the part in its volume field, order its words otherwise, or
        // leave out the name of the work it restates, as `SCP` for `インセインSCP` in `インセイン 3`.
        let named = !title.part.is_empty()
            && (other.full_key.contains(&title.part)
                || other.key.contains(&title.part)
                || title
                    .part_words
                    .iter()
                    .all(|word| spelled(&other.full, word) || spelled(&other.words, word)));
        // The part may restate the subtitle the other title gives the same volume with words of
        // its own, as `A Visual Encyclopedia of 100 Years Music Cover Graphic Design issue` for
        // `Music Cover Graphic Design issue`: it extends that subtitle rather than replace it.
        let extended = !title.part.is_empty()
            && !other.proper.is_empty()
            && title.proper == other.proper
            && other
                .key
                .strip_prefix(other.proper.as_str())
                .is_some_and(|subtitle| !subtitle.is_empty() && title.part.contains(subtitle));
        if !title.part.is_empty() && !omission && !named && !cut && !extended {
            return true;
        }
        title.required.iter().any(|need| {
            if need.met(other) {
                return false;
            }
            match need {
                Need::Text(text) => {
                    // A part may interrupt a compound volume, e.g. BOOK 1 (April–June) 前編.
                    let interleaved = named && other.key.replace(&title.part, "").contains(text);
                    let collection = volumes == Some(true)
                        && !title.kinds.is_empty()
                        && title.kinds == other.kinds
                        && title.full_key == other.full_key;
                    !(interleaved || collection || omission && text == &title.part)
                }
                Need::Word(word) => {
                    // An unnumbered first issue may share a version number with its
                    // successors, and the first part of a shared volume may go unnumbered, as
                    // `上` for `上 1`. Never take a digit embedded in another word for it.
                    let first = numbers == Numbers::First
                        && word == "1"
                        && (other.volumes.is_empty() || volumes == Some(true));
                    // A title that states no number at all is unpaired, not another volume.
                    let unnumbered = numbers == Numbers::OneSide && other.numbers.is_empty();
                    !first && !named && !unnumbered
                }
            }
        })
    };
    product.key.is_empty()
        || stored.key.is_empty()
        || numbers == Numbers::Different
        || volumes == Some(false)
        || missing(product, stored, false)
        || missing(stored, product, true)
        || product.companion(stored)
        || stored.companion(product)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Heading {
    Absent,
    Complete,
    Sibling,
}

/// How the title of the product agrees with the title of a stored book.
#[derive(Clone, Copy)]
struct TitleSignals {
    /// The titles without their notes.
    body: Overlap,
    /// The titles with their notes, as a store puts the series in brackets.
    full: Overlap,
    /// The titles share most character pairs and each replaces words of the other: siblings in
    /// a series, as [`replaces`] tells. Only titles alike enough to be offered on their
    /// characters are compared.
    replaced: bool,
    /// The share of each title's telling words that the other whole title holds.
    words: [f64; 2],
    ending: f64,
    sound: f64,
    named_part: bool,
    abridged: bool,
    /// The listing spells the stored title, whatever it adds.
    covers: bool,
    /// The listing spells the catalogue heading, without adding a sibling's name.
    heading: bool,
    /// The listing adds a name of its own to the title proper of the stored title, as a later
    /// volume of a series does: `姉さま河岸見世相談処 未練づくし` after `姉さま河岸見世相談処`. Only
    /// the publication date tells it from the book.
    lengthened: bool,
    /// The listing names the volume by words of its own where the stored title numbers it, as
    /// [`Title::titles_volume`] tells.
    titled_volume: bool,
    /// The catalogue heading begins with the whole listing and adds no sibling's name: a store
    /// may list the title without its subtitle.
    extended: bool,
    /// The listing [holds](Title::holds_words) every telling word of the stored title, though
    /// it reorders them or inserts words of its own, as a store inserts the game's edition and
    /// the kind of book between the game and the book's own name. Besides its first word, the
    /// stored title has a word of its own, which no other book's title holds but another volume
    /// of it: `RPG` after the game's name names no book.
    gapped: bool,
    /// The listing puts words of its own, as the label a store files the book under, before the
    /// start of the stored title, and states the same volume if any.
    prefixed: bool,
    /// Each title holds every telling word of the other, in any order, but for words of a
    /// subtitle, and most of the other's words, as `歪曲の舞踏: 永い後日談のネクロニカ` for
    /// `永い後日談のネクロニカ 歪曲の舞踏`. A series name alone is held by every book of the
    /// series, but adds the book's own name to its title proper.
    held: bool,
    /// The words absent from the listing only repeat the title in Latin script.
    parallel: bool,
    /// The only common heading is shared with other books in the series.
    series_only: bool,
    /// A distinct name occurs within the heading on only one side.
    inserted: bool,
    /// Only the listing calls this the core manual. That can be a new book.
    manual: bool,
    conflict: bool,
    /// The same words, in any order.
    exact: bool,
    /// The titles differ in one letter inside a long title, as a misprint does: the same writers
    /// make it a book to offer, never one to name.
    respelled: bool,
    /// The listing is the start of a long stored title cut short, as a store cuts a title to a
    /// fixed width, inside a word if need be. The words cut off, the volume among them, are
    /// unknown: the book is one to offer, never one to name.
    truncated: bool,
    /// The listing prints the volume apart and cuts the rest of a long stored title short, more
    /// than a store abridges a subtitle: the same volume, which the writers and the publisher can
    /// still identify.
    clipped: bool,
    /// The same title proper.
    same_proper: bool,
    foreign: bool,
    numbers: Numbers,
    /// An explicit volume appears on just one side without a corresponding part.
    unpaired: bool,
    /// The listing is the whole stored title but its volume, a number other than the first: a
    /// store may list the first volume without its number, but not a later one, as
    /// `幻奏戦記Ru/Li/Lu/Ra` for `幻奏戦記Ru/Li/Lu/Ra Ⅱ`.
    unnumbered_later: bool,
    /// The product numbers the book in a series it names after the stored title, which states
    /// no number, as [`Title::numbers_in_series`] tells.
    serial: bool,
    /// Both titles state volumes, and they share one.
    volumes: Option<bool>,
    /// The product names a kind of book, as `リプレイ`, that the stored title does not state, and
    /// the other way.
    kinds: [bool; 2],
    /// Both titles have notes and the notes name different things.
    notes: bool,
    /// The listing states what the book supports, as `Java対応`, and the stored title names none
    /// of it, or another, as `au完全対応` for `ドコモ完全対応`. A catalogue may leave the statement
    /// out, but the same title may name a book for another system, as `Kotlin対応`; a title that
    /// names the model, as `スゴいiPhone14` for `14/Plus対応`, tells which book it is.
    unsupported: bool,
}

impl TitleSignals {
    fn new(
        product: &Title,
        stored: &Title,
        shared: impl Fn(&str) -> bool,
        own: impl Fn(&str) -> bool,
    ) -> Self {
        let named_part = product.names_part(stored)
            || stored.names_part(product)
            || product.joined_volume(stored);
        let exact = product.same_words(stored);
        let same_proper = !product.proper.is_empty() && product.proper == stored.proper;
        let body = Overlap::of(&product.grams, &stored.grams);
        // A listing may leave out subtitles, but not one that states the edition.
        let manual = product
            .key
            .strip_prefix(&stored.key)
            .is_some_and(|suffix| CORE.contains(&suffix));
        let abridged = same_proper
            && (product.key == product.proper && !stored.edition_subtitle
                || stored.key == stored.proper && !product.edition_subtitle)
            || product.clips_subtitle(stored, body)
            || body.dice >= ALIKE && product.clips_volume(stored)
            || manual;
        let (listed, reverse) = if exact {
            (Heading::Absent, Heading::Absent)
        } else {
            (product.heading(stored), stored.heading(product))
        };
        let covers = listed == Heading::Complete;
        let common = covers && shared(&stored.key);
        let heading = covers && !common;
        let extended = reverse == Heading::Complete
            && stored
                .words
                .first()
                .is_some_and(|first| product.key.starts_with(first.as_str()));
        let words = [
            word_cover(product, &stored.full_key),
            word_cover(stored, &product.full_key),
        ];
        let held = words[0].max(words[1]) >= 1.0
            && words[0].min(words[1]) >= 0.5
            && (words[0] >= 1.0 || product.proper_within(stored))
            && (words[1] >= 1.0 || stored.proper_within(product));
        // A Latin title that does not sound like the kana one is another title, as
        // `POWER of LOVE` after `ナイトウィザード`.
        let parallel = reverse == Heading::Complete && !product.key.is_ascii() && {
            let added: Vec<&str> = telling(&stored.words)
                .map(String::as_str)
                .filter(|w| !product.key.contains(w))
                .collect();
            let spoken = kana_sound(&product.key);
            // A translation repeats a Latin word of the listing, as `TRPG` in
            // `TRPGのデザイン Guide to TRPG Graphic Design`.
            let repeated = spelling(&stored.words, &product.key).is_some_and(|end| {
                stored.words[end..].iter().any(|word| {
                    word.bytes().any(|b| b.is_ascii_alphabetic()) && product.words.contains(word)
                })
            });
            added
                .iter()
                .all(|w| w.is_ascii() && w.bytes().any(|b| b.is_ascii_alphabetic()))
                && (added.is_empty()
                    || spoken.len() < 3
                    || repeated
                    || alike(&latin_sound(&added.concat()), &spoken) >= 0.5)
        };
        let mut numbers = numbers(product, stored);
        // A store may name a later volume by words where the stored title numbers it: those words
        // replace no name of the book. Words in place of the first name a sibling, as `DX`.
        let titled_volume = product.titles_volume(stored);
        let replaced = (!titled_volume || numbers == Numbers::First)
            && body.dice >= ALIKE
            && replaces(
                &product.words,
                &stored.words,
                [&product.numbers, &stored.numbers],
            );
        // A listing cut short inside a word of the stored title has lost what followed, its
        // number too: that it states none does not make it the first issue. Nor does a title
        // that names a sibling where the other numbers the volume, as `DX` for `Ⅰ`.
        if numbers == Numbers::First
            && (product.binding.is_empty() && product.cut_within(stored)
                || replaced && (product.volumes.is_empty() || stored.volumes.is_empty()))
        {
            numbers = Numbers::OneSide;
        }
        let volumes = same_volume(product, stored);
        let conflict = !named_part
            && (listed == Heading::Sibling
                || reverse == Heading::Sibling
                || product.expands_edition_heading(stored)
                || stored.expands_edition_heading(product)
                || !exact && product.replaces_subject(stored)
                || incompatible(product, stored, numbers, volumes));
        let unpaired = numbers == Numbers::OneSide
            && !named_part
            && product.part.is_empty()
            && stored.part.is_empty()
            && product.volumes.is_empty() != stored.volumes.is_empty();
        let unnumbered_later = unpaired
            && match stored.volumes.as_slice() {
                [volume] => stored.key.strip_suffix(volume.as_str()) == Some(&product.key),
                _ => false,
            };
        let serial = numbers == Numbers::OneSide && product.numbers_in_series(stored);
        // A subtitle follows a complete heading. An extension of the title
        // proper under a recurring heading is instead another book's name.
        let extends = |long: &Title, short: &Title| {
            !short.key.is_empty()
                && long.proper.strip_prefix(&short.key).is_some_and(|rest| {
                    tells(rest)
                        && !short.full_key.contains(rest)
                        && !long.volumes.iter().any(|volume| volume == rest)
                })
        };
        let series_only = !conflict
            && !exact
            && !named_part
            && !abridged
            && !parallel
            && (extends(product, stored) && (common || !covers && shared(&stored.key))
                || extends(stored, product) && shared(&product.key));
        Self {
            body,
            full: Overlap::of(&product.full_grams, &stored.full_grams),
            replaced,
            words,
            ending: ending(product, stored),
            sound: sounds_alike(product, stored),
            named_part,
            abridged,
            covers,
            heading,
            // A store may set its label before the title and repeat it after, or count what comes
            // with the book, as `CD2枚付`: neither names a book.
            lengthened: heading
                && !stored.key.is_empty()
                && product.proper.find(&stored.key).is_some_and(|at| {
                    let rest = &product.proper[at + stored.key.len()..];
                    tells(rest)
                        && !stored.full_key.contains(rest)
                        && !product.proper[..at].contains(rest)
                        && counts(rest).is_empty()
                        && !product.volumes.iter().any(|volume| volume == rest)
                }),
            titled_volume,
            extended,
            held,
            parallel,
            series_only,
            inserted: !exact
                && !conflict
                && (stored.inserts_word(product, false)
                    || product.inserts_word(stored, true)
                    || product.extends_model(stored)
                    || stored.extends_model(product)),
            manual,
            unpaired,
            unnumbered_later,
            serial,
            conflict,
            exact,
            respelled: !exact && similar(&product.key, &stored.key),
            truncated: !exact
                && product.volumes.is_empty()
                && product.part.is_empty()
                && (product.cut && stored.key.starts_with(product.key.as_str())
                    || !abridged
                        && !extended
                        && length(&product.key) >= CUT
                        // The cut may fall inside an edition statement the stored title spells
                        // out.
                        && [&stored.key, &stored.full_key].into_iter().any(|whole| {
                            whole.strip_prefix(product.key.as_str()).is_some_and(|rest| {
                                tells(rest) && !stored.volumes.iter().any(|volume| volume == rest)
                            })
                        })),
            clipped: !exact
                && !abridged
                && length(&product.key) >= CUT
                && product.clips_volume(stored),
            same_proper,
            foreign: foreign(product, stored),
            numbers,
            volumes,
            kinds: [!product.kinds_within(stored), !stored.kinds_within(product)],
            notes: !product.notes_agree(stored),
            unsupported: !product.support.is_empty()
                && stored.support.is_empty()
                && !product
                    .support
                    .iter()
                    .any(|name| stored.full.contains(name) || stored.numbers.contains(name))
                || retargets(&product.key, &stored.key),
            gapped: !exact
                && product.holds_words(stored)
                && telling(&stored.words).skip(1).any(|word| own(word)),
            prefixed: !exact
                && volumes != Some(false)
                && product.volumes.is_empty() == stored.volumes.is_empty()
                && product.after_label(stored),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Latin,
    Kana,
    Kanji,
}

fn script(key: &str) -> Script {
    let kanji = |c: char| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '々');
    if key.chars().any(kanji) {
        Script::Kanji
    } else if key.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}')) {
        Script::Kana
    } else {
        Script::Latin
    }
}

/// What a person credited on a book did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Wrote the book: no role is written with the name.
    Writer,
    /// Translated, edited or illustrated it.
    Credited,
    /// Only helped, as a supervisor: stores list such people and catalogues often leave them out.
    Supporting,
}

#[derive(Clone)]
struct Name {
    key: String,
    /// The Latin words of the name, sorted, for names written in either order.
    words: Vec<String>,
    /// The original spelling in brackets, or the natural order of an inverted name.
    alternate: Option<String>,
    /// How a name in katakana or Latin letters sounds.
    spoken: Option<Spoken>,
    script: Script,
    role: Role,
}

/// A name in katakana or Latin letters as [`kana_sound`] and [`latin_sound`] give it.
#[derive(Clone)]
struct Spoken {
    /// Each word, as a name in katakana parted by `・` may give its words in either order.
    words: Vec<Vec<char>>,
    /// The whole name, as katakana may run its words together: a Latin name in the order
    /// written and with its last word first, as a Japanese listing puts the family name first.
    whole: Vec<Vec<char>>,
}

fn names(list: &[String], roles: &[AuthorRole]) -> Vec<Name> {
    list.iter()
        .filter_map(|name| {
            let role = match roles.iter().find(|role| role.name == *name) {
                None => Role::Writer,
                Some(role) if supporting(&role.role) => Role::Supporting,
                Some(_) => Role::Credited,
            };
            let folded = folded(name);
            // Bookshops sometimes give an editorial credit inline instead of a role.
            let role = if role == Role::Writer
                && (folded.ends_with('編')
                    || folded.ends_with("(editor)")
                    || folded.ends_with("(編集)"))
            {
                Role::Credited
            } else {
                role
            };
            // A remark after the name, as `(原名)` or `(その他)`, is not part of it.
            let text = folded
                .find(['(', '['])
                .map(|at| &folded[..at])
                .filter(|name| !key(name).is_empty())
                .unwrap_or(&folded);
            // A catalogue appends the years of birth and death, as `1930-` in
            // `Ewers,H.G,1930-`.
            let text = text
                .rsplit_once(',')
                .filter(|(name, years)| !key(name).is_empty() && life_years(years))
                .map_or(text, |(name, _)| name);
            // Historical glyphs of 一, 二 and 三 also occur in given names.
            let name_key: String = text
                .chars()
                .filter(|c| kept(*c))
                .map(|c| match c {
                    '弌' => '一',
                    '弍' => '二',
                    '弎' => '三',
                    _ => c,
                })
                .collect();
            if name_key.is_empty() || matches!(name_key.as_str(), "ほか" | "他" | "その他" | "etal")
            {
                return None;
            }
            let mut words: Vec<String> = text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic()))
                .map(str::to_owned)
                .collect();
            words.sort_unstable();
            words.dedup();
            let alternate = text
                .strip_suffix('〉')
                .and_then(|s| s.rsplit_once('〈'))
                .map(|(_, name)| name)
                .filter(|name| name.is_ascii() && name.contains([',', ' ']))
                .map(key)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    // A catalogue may join all the names without spaces.
                    // Only a comma gives a reliable boundary for inversion.
                    let (family, given) = text.split_once(',')?;
                    if !text.is_ascii() || given.contains(',') || words.len() < 2 {
                        return None;
                    }
                    Some(
                        given
                            .chars()
                            .chain(family.chars())
                            .filter(|c| kept(*c))
                            .collect(),
                    )
                });
            let script = script(&name_key);
            let parts = text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|part| !part.is_empty());
            let spoken = match script {
                // A foreign name in katakana, with initials in Latin letters at most, as
                // `H・P・ラヴクラフト`; not a group, as `グループSNE`.
                Script::Kana => {
                    let katakana =
                        |part: &str| part.chars().all(|c| matches!(c, '\u{30a0}'..='\u{30ff}'));
                    let initial = |part: &str| part.len() == 1 && part.is_ascii();
                    let words: Vec<&str> = parts.filter(|part| !initial(part)).collect();
                    words.iter().all(|word| katakana(word)).then(|| Spoken {
                        whole: vec![kana_sound(&words.concat())],
                        words: words.iter().map(|word| kana_sound(word)).collect(),
                    })
                }
                Script::Latin => {
                    let mut order: Vec<&str> = parts
                        .filter(|word| {
                            word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic())
                        })
                        .collect();
                    (!order.is_empty()).then(|| {
                        let words = order.iter().map(|word| latin_sound(word)).collect();
                        let written = latin_sound(&order.join(" "));
                        order.rotate_right(1);
                        Spoken {
                            words,
                            whole: vec![written, latin_sound(&order.join(" "))],
                        }
                    })
                }
                Script::Kanji => None,
            };
            Some(Name {
                script,
                key: name_key,
                words,
                alternate,
                spoken,
                role,
            })
        })
        .collect()
}

/// Years of birth and death, as `1930-` or `1805-1859`.
fn life_years(text: &str) -> bool {
    text.trim().split_once('-').is_some_and(|(born, died)| {
        let year = |text: &str| text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit());
        year(born) && (died.is_empty() || year(died))
    })
}

/// Whether two names spell one person or group: the same key, one Japanese name inside the
/// other (a group with its member, an editor with the editing department), or the same Latin
/// words with or without a middle name.
fn same_name(left: &Name, right: &Name) -> bool {
    if left.key == right.key
        || left.alternate.as_ref() == Some(&right.key)
        || right.alternate.as_ref() == Some(&left.key)
    {
        return true;
    }
    let (short, long) = if length(&left.key) <= length(&right.key) {
        (left, right)
    } else {
        (right, left)
    };
    if !short.key.is_ascii() && length(&short.key) >= 3 && long.key.contains(&short.key) {
        return true;
    }
    short.words.len() >= 2 && short.words.iter().all(|word| long.words.contains(word))
        || sounded(left, right) == Some(true)
}

/// Whether a name in katakana sounds like one in Latin letters, as `フラナガン，デイビッド` like
/// `David Flanagan` and `H・P・ラヴクラフト` like `Howard Phillips Lovecraft`: alike when the
/// whole names sound alike or each word of the katakana sounds like a word of the Latin name,
/// unlike when neither the whole names nor a word long enough to tell sound even half alike,
/// unknown otherwise or when either name is too short to tell. A word too short to tell, as
/// `アッシャー`, leaves the name unknown: a given name like `デイヴィッド` is shared by many.
fn sounded(left: &Name, right: &Name) -> Option<bool> {
    let (kana, latin) = match (left.script, right.script) {
        (Script::Kana, Script::Latin) => (left.spoken.as_ref()?, right.spoken.as_ref()?),
        (Script::Latin, Script::Kana) => (right.spoken.as_ref()?, left.spoken.as_ref()?),
        _ => return None,
    };
    let best = |sound: &Vec<char>, others: &[Vec<char>]| {
        others
            .iter()
            .map(|other| alike(sound, other))
            .fold(0.0, f64::max)
    };
    let whole = kana
        .whole
        .iter()
        .map(|sound| best(sound, &latin.whole))
        .fold(0.0, f64::max);
    let told = |sounds: &[Vec<char>]| sounds.iter().any(|sound| sound.len() >= 3);
    let words = || {
        kana.words
            .iter()
            .map(|sound| (sound.len() >= 3).then(|| best(sound, &latin.words)))
    };
    if whole >= 0.75 || !kana.words.is_empty() && words().all(|share| share >= Some(0.75)) {
        Some(true)
    } else if told(&kana.whole)
        && told(&latin.whole)
        && whole < 0.5
        && words().flatten().all(|share| share < 0.5)
    {
        Some(false)
    } else {
        None
    }
}

/// Two names in kanji that start with the same family name of two characters.
fn same_surname(left: &Name, right: &Name) -> bool {
    let start = |name: &Name| -> Option<[char; 2]> {
        let mut chars = name.key.chars();
        let pair = [chars.next()?, chars.next()?];
        (chars.next().is_some() && pair.iter().all(|c| script(&c.to_string()) == Script::Kanji))
            .then_some(pair)
    };
    start(left).is_some_and(|pair| start(right) == Some(pair))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Credit {
    /// Writers in one script on both sides, and nobody shared: another book.
    Conflict,
    /// People in other roles in one script on both sides, and nobody shared.
    Clash,
    Missing,
    /// No name on one side can be compared with a name on the other, or the product names only
    /// people who helped.
    Unknown,
    /// Nobody is credited on either side, as for a game or a magazine.
    Anonymous,
    Surname,
    Partial,
    /// Every writer the stored book names, or everybody when it names no writer.
    Same,
}

fn credit(product: &[Name], stored: &[Name]) -> Credit {
    if product.is_empty() && stored.is_empty() {
        return Credit::Anonymous;
    }
    if product.is_empty() || stored.is_empty() {
        return Credit::Missing;
    }
    let named = |name: &Name| product.iter().any(|other| same_name(name, other));
    let writers: Vec<&Name> = stored
        .iter()
        .filter(|name| name.role != Role::Supporting)
        .collect();
    if writers.iter().all(|name| named(name)) && stored.iter().any(named) {
        return Credit::Same;
    }
    if stored.iter().any(named) {
        return Credit::Partial;
    }
    if product
        .iter()
        .any(|name| stored.iter().any(|other| same_surname(name, other)))
    {
        return Credit::Surname;
    }
    // A translator and a writer can be listed in the same script without contradicting
    // one another. Compare like roles only. A name the other side writes in a script that can
    // spell it otherwise may be the person it lacks, in whatever role: a name in kanji in
    // hiragana alone, as `いまい まさこ` (原作) for `今井 雅子` in a picture book, a name in katakana
    // in Latin letters, as a catalogue gives the original name of a foreign writer.
    let hiragana = |name: &Name| {
        name.key
            .chars()
            .all(|c| matches!(c, '\u{3041}'..='\u{309f}'))
    };
    // A name in katakana that sounds unlike one in Latin letters is another person.
    let spells = |name: &Name, other: &Name| {
        name.script == Script::Kanji && hiragana(other)
            || name.script == Script::Kana
                && !hiragana(name)
                && other.script == Script::Latin
                && sounded(name, other) != Some(false)
    };
    let reads = |left: &Name, right: &Name| spells(left, right) || spells(right, left);
    let clash = |role| {
        product.iter().filter(|name| name.role == role).any(|name| {
            stored.iter().any(|other| {
                other.role == role
                    && (name.script == other.script || sounded(name, other).is_some())
            }) && !stored.iter().any(|other| reads(name, other))
        })
    };
    if clash(Role::Writer) {
        Credit::Conflict
    } else if clash(Role::Credited) {
        Credit::Clash
    } else {
        Credit::Unknown
    }
}

/// The names a publisher entry gives, without bracketed remarks, company forms or a final `社`.
fn imprints(text: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut depth = 0usize;
    for c in folded(text).chars() {
        match c {
            '(' | '【' | '[' | '〔' => depth += 1,
            ')' | '】' | ']' | '〕' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split(['/', ':'])
        .map(|part| {
            let mut name = key(part);
            for form in ["株式会社", "有限会社", "合同会社"] {
                name = name.replace(form, "");
            }
            match name.strip_suffix('社') {
                Some(stem) if length(stem) >= 2 => stem.to_owned(),
                _ => name,
            }
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// Publishers known under an earlier or a merged name, by their names as [`imprints`] gives
/// them. A stored edition keeps the name its catalogue record gave at the time, while a store
/// lists the current one.
const LINEAGES: &[&[&str]] = &[
    &[
        "kadokawa",
        "角川書店",
        "角川学芸出版",
        "角川グループパブリッシング",
        "角川マガジンズ",
        "アスキーメディアワークス",
        "メディアワークス",
        "アスキー",
        "エンターブレイン",
        "メディアファクトリー",
        "富士見書房",
        "中経出版",
    ],
    &["nhk出版", "日本放送出版協会", "日本放送協会"],
    // Merged into インプレス in July 2014.
    &[
        "インプレス",
        "インプレスジャパン",
        "インプレスコミュニケーションズ",
        "インプレスビジネスメディア",
        "impresswatch",
    ],
    &["マイナビ出版", "マイナビ", "毎日コミュニケーションズ"],
    &[
        "学研プラス",
        "学研教育出版",
        "学研パブリッシング",
        "学研マーケティング",
        "学研",
        "学習研究",
        "gakken",
    ],
    &[
        "sbクリエイティブ",
        "ソフトバンククリエイティブ",
        "ソフトバンクパブリッシング",
    ],
    &["日経bp", "日本経済新聞出版", "日本経済新聞"],
    &["スクウェアエニックス", "エニックス"],
    &["宝島", "jicc出版局"],
    &["ベネッセコーポレーション", "福武書店"],
    &[
        "cccメディアハウス",
        "阪急コミュニケーションズ",
        "tbsブリタニカ",
    ],
];

fn lineage(name: &str) -> Option<usize> {
    LINEAGES.iter().position(|names| names.contains(&name))
}

/// One publisher name is the other, starts it, as `マイナビ` and `マイナビ出版`, or belongs to the
/// same lineage.
fn same_imprint(left: &str, right: &str) -> bool {
    let (short, long) = if length(left) <= length(right) {
        (left, right)
    } else {
        (right, left)
    };
    long.starts_with(short) && (short == long || length(short) >= 2)
        || lineage(left).is_some_and(|group| lineage(right) == Some(group))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Imprint {
    Different,
    Missing,
    Same,
}

impl Imprint {
    const fn points(self) -> i32 {
        match self {
            Self::Different => -1,
            Self::Missing => 0,
            Self::Same => 2,
        }
    }
}

fn imprint(product: &[String], edition: &Edition) -> Imprint {
    if product.is_empty() {
        return Imprint::Missing;
    }
    let mut stored = edition
        .details
        .publisher
        .as_deref()
        .map(imprints)
        .unwrap_or_default();
    // An edition may credit a distributor alongside its publishing house.
    if let Some(label) = edition.label.as_deref()
        && label.contains("発売")
        && let Some((_, distributor)) = folded(label).rsplit_once('(')
        && let Some(name) = distributor.strip_suffix("発売)")
    {
        stored.extend(imprints(name));
    }
    if stored.is_empty() {
        return Imprint::Missing;
    }
    if product
        .iter()
        .any(|name| stored.iter().any(|other| same_imprint(name, other)))
    {
        Imprint::Same
    } else if product.iter().any(|name| {
        stored
            .iter()
            .any(|other| name.is_ascii() == other.is_ascii())
    }) {
        Imprint::Different
    } else {
        // `O'Reilly Japan` and `オライリー・ジャパン` cannot be compared.
        Imprint::Missing
    }
}

/// The registrant of a canonical Japanese ISBN-13. Japan ISBN Agency,
/// ISBN 利用の手引き 2025 年版, 出版者記号. The title digits are not part of it.
fn registrant(isbn: &str) -> Option<&str> {
    let digits = isbn.strip_prefix("9784")?;
    let width = match digits.get(..2)?.parse::<u8>().ok()? {
        0..=19 => 2,
        20..=69 => 3,
        70..=84 => 4,
        85..=89 => 5,
        90..=94 => 6,
        _ => 7,
    };
    digits.get(..width)
}

/// Reconcile a distributor-only credit after identifying the work. Require
/// either a joint credit, or an explicit distributor and a unique publishing
/// house on independent records within the same registrant.
fn joint_imprint(books: &[Book], edition: &Edition, product: &[String]) -> bool {
    let Some(publisher) = edition.details.publisher.as_deref() else {
        return false;
    };
    let [isbn] = edition.isbns.as_slice() else {
        return false;
    };
    let Some(code) = registrant(isbn) else {
        return false;
    };
    let stored = imprints(publisher);
    let mut distributor = false;
    let mut house = false;
    let mut ambiguous = false;
    for other in books
        .iter()
        .filter(|book| book.archived_at.is_none())
        .flat_map(|book| &book.editions)
        .filter(|other| other.archived_at.is_none())
    {
        if !matches!(other.isbns.as_slice(), [id] if id != isbn && registrant(id) == Some(code)) {
            continue;
        }
        let Some(field) = other.details.publisher.as_deref() else {
            continue;
        };
        let names = imprints(field);
        let listed = names.iter().any(|name| product.contains(name));
        let recorded = names.iter().any(|name| stored.contains(name));
        if names.len() == 2 && listed && recorded {
            return true;
        }
        if field.contains("発売") {
            distributor |= recorded;
        } else if !recorded && !names.is_empty() {
            house |= listed;
            ambiguous |= !listed || names.len() != 1;
        }
    }
    distributor && house && !ambiguous
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    Unknown,
    /// Two years or more apart: another edition or printing.
    Far,
    /// More than a month and less than two years apart. A store and a catalogue mostly date one
    /// edition within a month, by its release and by its colophon, but a store may date it by
    /// another printing, so the gap alone does not tell another edition.
    Apart,
    /// A year apart, and one side states only the year.
    Near,
    /// A month apart.
    Adjacent,
    /// The same year, and one side states only the year, in its label or as the first of
    /// January, which a store gives for a release it dates by the year alone.
    Year,
    Month,
    Day,
}

impl When {
    const fn points(self) -> i32 {
        match self {
            Self::Unknown | Self::Far | Self::Apart | Self::Near => 0,
            Self::Adjacent | Self::Year => 1,
            Self::Month => 2,
            Self::Day => 3,
        }
    }

    /// The dates rule the edition out.
    const fn conflict(self) -> bool {
        matches!(self, Self::Far)
    }
}

fn year(date: &str) -> Option<i32> {
    date.get(..4)?.parse().ok()
}

fn years(product: i32, stored: i32) -> When {
    match (product - stored).abs() {
        0 => When::Year,
        1 => When::Near,
        _ => When::Far,
    }
}

/// The months from the start of the era to the month a `YYYY-MM-DD` date names.
fn months(date: &str) -> Option<i32> {
    Some(year(date)? * 12 + date.get(5..7)?.parse::<i32>().ok()?)
}

/// How the product's date agrees with the edition's date, or with the year of its label.
fn when(date: Option<&str>, edition: &Edition) -> When {
    let Some(date) = date else {
        return When::Unknown;
    };
    if let Some(stored) = edition.details.published_on.as_deref().and_then(date_key) {
        return if stored == date {
            When::Day
        } else {
            match months(date)
                .zip(months(&stored))
                .map(|(a, b)| (a - b).abs())
            {
                None => When::Unknown,
                Some(0) => When::Month,
                Some(1) => When::Adjacent,
                Some(_)
                    if (date.ends_with("-01-01") || stored.ends_with("-01-01"))
                        && year(date) == year(&stored) =>
                {
                    When::Year
                }
                Some(apart) if apart < 24 => When::Apart,
                Some(_) => When::Far,
            }
        };
    }
    edition
        .label
        .as_deref()
        .map(folded)
        .and_then(|label| label_year(&label))
        .zip(year(date))
        .map_or(When::Unknown, |(stored, product)| years(product, stored))
}

/// The language other than Japanese a label names, as `英語版`. A label that names none is in
/// Japanese.
fn foreign_language(label: Option<&str>) -> Option<String> {
    let (head, _) = label?.split_once("語版")?;
    let name = key(head
        .rsplit(|c: char| c.is_whitespace() || SEPARATORS.contains(c))
        .next()?);
    (!name.is_empty() && name != "日本").then_some(name)
}

/// Whether two edition labels name different editions: different languages, numbers or years,
/// or the first edition and a revision.
fn labels_conflict(product: Option<&str>, stored: Option<&str>) -> bool {
    let missing_extra = |one: Option<&str>, other: Option<&str>| {
        one.is_some_and(with_extra) && !other.is_some_and(|label| label.ends_with("特装版"))
    };
    if missing_extra(product, stored)
        || missing_extra(stored, product)
        || foreign_language(product) != foreign_language(stored)
    {
        return true;
    }
    let (Some(product), Some(stored)) = (product, stored) else {
        return false;
    };
    differ(ordinal(product), ordinal(stored))
        || differ(label_year(product), label_year(stored))
        || differ(season(product), season(stored))
        || distinct_editions(product, stored)
}

/// The words of a series name or an edition label, split at spaces and separators.
fn name_words(name: &str, japanese: bool, words: &mut Vec<String>) {
    for raw in name.split(|c: char| c.is_whitespace() || SEPARATORS.contains(c)) {
        split_scripts(raw, japanese, words);
    }
}

/// The series names and edition labels of the editions of a book, which a listing may put into
/// its title.
struct Stated {
    /// Their words.
    words: Vec<String>,
    /// The sounds of the names in Latin letters.
    spoken: Vec<Vec<char>>,
    /// The names that end in Latin letters: the key of the head and the sound of the end.
    ending: Vec<(String, Vec<char>)>,
    /// The numbers the series give the book.
    placed: Vec<String>,
}

impl Stated {
    fn of(book: &Book, japanese: bool) -> Self {
        let mut stated = Self {
            words: Vec::new(),
            spoken: Vec::new(),
            ending: Vec::new(),
            placed: Vec::new(),
        };
        for edition in book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
        {
            let names = edition.series.iter().map(|series| folded(&series.name));
            for text in names.chain(edition.label.as_deref().map(folded)) {
                for name in text.split(". ").flat_map(|name| name.split(" = ")) {
                    stated.add(name, japanese);
                }
            }
        }
        stated
    }

    fn add(&mut self, entry: &str, japanese: bool) {
        let (name, number) = entry.split_once(" ; ").unwrap_or((entry, ""));
        digit_runs(number, &mut self.placed);
        if name.is_ascii() {
            let sound = latin_sound(name);
            if sound.len() >= 3 {
                self.spoken.push(sound);
            }
        } else if let Some(at) = name
            .rfind(|c: char| !c.is_ascii())
            .and_then(|at| name[at..].chars().next().map(|c| at + c.len_utf8()))
        {
            let (head, tail) = name.split_at(at);
            let sound = latin_sound(tail);
            if sound.len() >= 3 {
                self.ending.push((key(head), sound));
            }
        }
        let start = self.words.len();
        name_words(name, japanese, &mut self.words);
        // A listing may run the words of a name together, as `momobook` for `momo book`.
        if self.words.len() - start > 1 {
            let joined = self.words[start..].concat();
            self.words.push(joined);
        }
    }

    /// Whether a word of the listing belongs to a name: a word of one, an ordinal edition run
    /// together, as `the2nd`, or the Latin end of a name written in kana.
    fn names(&self, word: &str) -> bool {
        self.words.iter().any(|name| name == word)
            || word.strip_prefix("the").is_some_and(|ordinal| {
                ordinal.starts_with(|c: char| c.is_ascii_digit())
                    && self
                        .words
                        .windows(2)
                        .any(|w| w[0] == "the" && w[1] == ordinal)
            })
            || self.ending.iter().any(|(head, sound)| {
                word.strip_prefix(head.as_str()).is_some_and(|rest| {
                    !rest.is_empty()
                        && rest.chars().all(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
                        && kana_sound(rest) == *sound
                })
            })
    }
}

/// What the product page states besides the title.
struct Page<'p> {
    /// The product title, folded, and its volume and part.
    text: String,
    volume: Option<&'p str>,
    part: Option<&'p str>,
    japanese: bool,
    names: Vec<Name>,
    imprints: Vec<String>,
    date: Option<String>,
    /// The edition the product states, folded.
    label: Option<String>,
    /// The numbered series the title notes and the product state.
    codes: Vec<SeriesCode>,
}

impl<'p> Page<'p> {
    fn new(product: &'p Product, title: &Title) -> Self {
        let text = title_text(&product.title);
        let mut codes = title.codes.clone();
        codes.extend(
            product
                .series
                .as_deref()
                .and_then(|series| series_code(&folded(series))),
        );
        Self {
            japanese: !key(&text).is_ascii(),
            text,
            volume: product.volume.as_deref(),
            part: product.part_title.as_deref(),
            names: names(&product.authors, &product.roles),
            imprints: product
                .details
                .publisher
                .as_deref()
                .map(imprints)
                .unwrap_or_default(),
            date: product.details.published_on.as_deref().and_then(date_key),
            label: product
                .label
                .as_deref()
                .map(folded)
                .or_else(|| title.label.clone()),
            codes,
        }
    }

    /// Whether the product names a number in a series in which the book has another number,
    /// written the same way: a series may number its books in two ways, as `7-29` and `174`.
    fn other_number(&self, book: &Book) -> bool {
        let stored: Vec<SeriesCode> = book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .flat_map(|edition| &edition.series)
            .filter_map(|series| series_code(&folded(&series.name)))
            .collect();
        self.codes.iter().any(|mine| {
            let mut alike = stored
                .iter()
                .filter(|theirs| {
                    theirs.name == mine.name
                        && theirs.numbers.len() == mine.numbers.len()
                        && theirs.marks == mine.marks
                })
                .peekable();
            alike.peek().is_some() && alike.all(|theirs| theirs.numbers != mine.numbers)
        })
    }

    /// How the product's publisher agrees with the edition's. A product without a publisher may
    /// name its maker in the title, as a store lists a game.
    fn imprint(&self, title: &Title, edition: &Edition) -> Imprint {
        if !self.imprints.is_empty() {
            return imprint(&self.imprints, edition);
        }
        let named = edition
            .details
            .publisher
            .as_deref()
            .map(imprints)
            .unwrap_or_default()
            .iter()
            .any(|name| title.words.contains(name));
        if named {
            Imprint::Same
        } else {
            Imprint::Missing
        }
    }

    /// The product title without the words that the book's series or edition label state and
    /// its own title leaves out: a store may put the series or the edition into the title, as
    /// `ソード・ワールド2.5サプリメント バトルマスタリー` for `バトルマスタリー` of the series
    /// `ソード・ワールド2.5サプリメント`. The number that places the book in a series, after
    /// ` ; `, is not part of the series name, but goes with it right after it, as `2` in
    /// `アリアンロッド・リプレイ・ルージュ2` for the series `アリアンロッド・リプレイ・ルージュ ; 2`.
    /// A series the catalogue names in Latin letters the store may write in kana, as
    /// `ヤングアニマルコミックス` for `YOUNG ANIMAL COMICS`: kana that sound every consonant of
    /// the name, in order, name it too. So may the Latin end of a name, as `花とゆめコミックス`
    /// for `花とゆめcomics`.
    fn without_series(&self, book: &Book, stored: &Title) -> Option<Title> {
        let names = Stated::of(book, self.japanese);
        let stated = &names.words;
        if stated.is_empty() {
            return None;
        }
        // A note keeps its words: it names the series with the number it gives the book.
        let body = strip_notes(&self.text, &mut Vec::new(), self.japanese);
        let begin = body.as_ptr().addr() - self.text.as_ptr().addr();
        let within = begin..begin + body.len();
        let mut found = Vec::new();
        spans(&self.text, |start, raw| {
            pieces(raw, |range| {
                found.push(start + range.start..start + range.end)
            });
        });
        let read = self.spoken_series(&found, &names.spoken, stored);
        // A listing cut short may end in the first letters of a name, as `いろんな栢くんを覗き見!小冊子`
        // for the label `いろんな栢くんを覗き見!小冊子付き特装版`.
        let end = self.text.trim_end().len();
        let cut = |word: &str| {
            length(word) >= 4
                && stated
                    .iter()
                    .any(|name| name.len() > word.len() && name.starts_with(word))
        };
        let mut reduced = String::with_capacity(self.text.len());
        let mut copied = 0;
        let mut clipped = false;
        // Whether the last word was one of the series name that the reading drops.
        let mut after = false;
        // The number the reading drops with the series.
        let mut number = None;
        for (at, range) in found.into_iter().enumerate() {
            let word = piece(&self.text[range.clone()], self.japanese);
            let dropped = if !within.contains(&range.start) {
                false
            } else if read.contains(&at) {
                true
            } else if range.end == end && !stated.contains(&word) && cut(&word) {
                clipped = !stored.full.contains(&word);
                clipped
            } else if names.names(&word) {
                !stored.full.contains(&word)
            } else {
                let placing = after
                    && names.placed.contains(&digits(&word))
                    && !stored.numbers.contains(&word);
                if placing {
                    number = Some(digits(&word));
                }
                placing
            };
            if dropped {
                reduced.push_str(&self.text[copied..range.start]);
                reduced.push(' ');
                copied = range.end;
            }
            after = dropped;
        }
        if reduced.is_empty() {
            return None;
        }
        reduced.push_str(&self.text[copied..]);
        // A volume read from that number goes with it.
        let volume = self
            .volume
            .filter(|volume| number.is_none() || volume_word(volume, self.japanese) != number);
        // A part read from the words after the volume goes with them, as the edition
        // `小冊子付き特装版` after `12`.
        let part = self.part.filter(|part| {
            let mut kept = false;
            let text = title_text(part);
            spans(
                strip_notes(&text, &mut Vec::new(), self.japanese),
                |_, raw| {
                    pieces(raw, |range| {
                        let word = piece(&raw[range], self.japanese);
                        kept |= !stated.contains(&word) || stored.full.contains(&word);
                    });
                },
            );
            kept
        });
        let mut title = Title::new(&reduced, volume, part);
        title.cut = clipped;
        Some(title)
    }

    /// The label of the edition whose first letters end the listing, as a store cuts the label
    /// `いろんな栢くんを覗き見!小冊子付き特装版` to `いろんな栢くんを覗き見!小冊子`: the edition the
    /// listing states, when the labels that begin so are one.
    fn clipped_label(&self, editions: &[&Edition]) -> Option<String> {
        let end = self.text.trim_end().len();
        let mut last = None;
        spans(&self.text, |start, raw| {
            pieces(raw, |range| {
                if start + range.end == end {
                    last = Some(piece(&raw[range], self.japanese));
                }
            });
        });
        let word = last.filter(|word| length(word) >= 4)?;
        let mut labels = editions
            .iter()
            .filter_map(|edition| edition.label.as_deref().map(folded))
            .filter(|label| {
                let mut words = Vec::new();
                name_words(label, self.japanese, &mut words);
                words
                    .iter()
                    .any(|name| name.len() > word.len() && name.starts_with(word.as_str()))
            });
        let label = labels.next()?;
        labels.all(|other| other == label).then_some(label)
    }

    /// The indexes of the pieces of the title, at the byte ranges `found`, that spell a series
    /// name in kana: consecutive pieces of kana alone whose consonants are those of one of the
    /// `spoken` names, and that the stored title does not hold.
    fn spoken_series(
        &self,
        found: &[std::ops::Range<usize>],
        spoken: &[Vec<char>],
        stored: &Title,
    ) -> Vec<usize> {
        let mut read = Vec::new();
        if spoken.is_empty() {
            return read;
        }
        let kana = |range: &std::ops::Range<usize>| {
            self.text[range.clone()]
                .chars()
                .all(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
        };
        let mut first = 0;
        while first < found.len() {
            let mut text = String::new();
            let mut last = None;
            for (at, range) in found.iter().enumerate().skip(first) {
                if !kana(range) || stored.full.contains(&key(&self.text[range.clone()])) {
                    break;
                }
                text.push_str(&self.text[range.clone()]);
                if spoken.contains(&kana_sound(&text)) {
                    last = Some(at);
                }
            }
            match last {
                Some(last) => {
                    read.extend(first..=last);
                    first = last + 1;
                }
                None => first += 1,
            }
        }
        read
    }

    /// What the product and the book share, for each reading of the product title and each
    /// edition of the book that the product's label allows: only such an edition tells when and
    /// by whom the book appeared.
    fn signals(&self, title: &Title, book: &Book, books: &[Book]) -> Vec<Signals> {
        let parse =
            |text: &str| Title::new(text, book.volume.as_deref(), book.part_title.as_deref());
        // In catalogue notation `日本語書名 = English title : 副題` the
        // parallel title is optional. Drop it only if everything else,
        // including the subtitle and volume, exactly matches the listing.
        let primary = book.title.split_once(" = ").and_then(|(name, rest)| {
            let (translation, subtitle) = rest.split_at(rest.find(" : ").unwrap_or(rest.len()));
            if name.is_ascii()
                || !translation.is_ascii()
                || translation.bytes().any(|c| c.is_ascii_digit())
            {
                return None;
            }
            let primary = parse(&format!("{name}{subtitle}"));
            // The listing may put the series before it, as `外国法入門双書 アメリカ憲法入門`,
            // or the label of another format, as `中公文庫 アスリーツ` for the hardcover
            // `アスリーツ = ATHLETES`.
            (title.same_words(&primary)
                || title.key.ends_with(primary.key.as_str())
                    && title.words.ends_with(&primary.words)
                || self
                    .without_series(book, &primary)
                    .is_some_and(|reading| reading.same_words(&primary)))
            .then_some(primary)
        });
        let mut stored = primary.unwrap_or_else(|| parse(&book.title));
        // A listing that names the series of the book in a note states the number the series
        // gives it there, if at all, as `ドレッドダンジョン (アリアンロッドシナリオ集)` for
        // `アリアンロッドRPG シナリオ集3 ドレッドダンジョン` of `アリアンロッドシナリオ集 ; 3`.
        for series in book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .flat_map(|edition| &edition.series)
        {
            let entry = folded(&series.name);
            let (names, number) = entry.split_once(" ; ").unwrap_or((&entry, ""));
            let mut placed = Vec::new();
            digit_runs(number, &mut placed);
            let named = names.split(". ").any(|name| {
                let name = key(name);
                !name.is_empty()
                    && title.notes.iter().any(|note| {
                        note.strip_prefix(name.as_str())
                            .is_some_and(|rest| rest.is_empty() || placed.contains(&digits(rest)))
                    })
            });
            if named {
                stored.binding.retain(|n| !placed.contains(n));
            }
        }
        let reduced = self.without_series(book, &stored);
        // With several books under the same heading a suffix can be the name
        // of another book, not a descriptive subtitle.
        let shared = |heading: &str| {
            books.iter().any(|other| {
                other.id != book.id
                    && other.archived_at.is_none()
                    && key(&title_text(&other.title)).starts_with(heading)
            })
        };
        let own = |word: &str| {
            !books.iter().any(|other| {
                other.id != book.id
                    && other.archived_at.is_none()
                    && key(&title_text(&other.title)).contains(word)
                    && !telling(
                        &Title::new(
                            &other.title,
                            other.volume.as_deref(),
                            other.part_title.as_deref(),
                        )
                        .words,
                    )
                    .eq(telling(&stored.words))
            })
        };
        let authors = names(&book.authors, &book.author_roles);
        let credit = match credit(&self.names, &authors) {
            // A body that publishes the book may stand as its writer, as an association for the
            // book its committee wrote: names that only repeat a publisher credit nobody.
            Credit::Conflict | Credit::Clash => {
                let publishers: Vec<String> = book
                    .editions
                    .iter()
                    .filter(|edition| edition.archived_at.is_none())
                    .filter_map(|edition| edition.details.publisher.as_deref())
                    .flat_map(imprints)
                    .chain(self.imprints.iter().cloned())
                    .collect();
                let people = |list: &[Name]| -> Vec<Name> {
                    list.iter()
                        .filter(|name| {
                            !imprints(&name.key)
                                .iter()
                                .any(|body| publishers.contains(body))
                        })
                        .cloned()
                        .collect()
                };
                credit(&people(&self.names), &people(&authors))
            }
            other => other,
        };
        // Writers nobody shares make another book, unless the listing names the several writers
        // an anthology collects and the record the one person who edited it.
        let anthology = self.names.len() >= 3 && authors.len() == 1;
        if self.other_number(book) || credit == Credit::Conflict && !anthology {
            return Vec::new();
        }
        let joint = authors
            .iter()
            .filter(|author| self.names.iter().any(|n| same_name(n, author)))
            .take(2)
            .count()
            == 2;
        let embedded = stored.label.as_deref().filter(|_| {
            book.editions
                .iter()
                .filter(|e| e.archived_at.is_none())
                .nth(1)
                .is_none()
        });
        let mut publications = book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .filter_map(|edition| {
                let label = edition.label.as_deref().map(folded);
                let label = label.as_deref().or(embedded);
                (!labels_conflict(self.label.as_deref(), label)).then(|| {
                    (
                        self.imprint(title, edition),
                        when(self.date.as_deref(), edition),
                        Some(edition),
                        self.label
                            .as_deref()
                            .zip(label)
                            .is_some_and(|(mine, theirs)| same_statement(mine, theirs)),
                    )
                })
            })
            .collect::<Vec<_>>();
        let different_edition =
            publications.is_empty() && book.editions.iter().any(|e| e.archived_at.is_none());
        if publications.is_empty() {
            // No edition can be the product, yet the publisher still vouches for another year's
            // edition of an annual the catalogue records as a book of its own.
            let annual = |label: Option<&str>| label.is_some_and(|label| yearly(label).is_some());
            let imprint = book
                .editions
                .iter()
                .filter(|edition| edition.archived_at.is_none())
                .filter(|edition| {
                    annual(self.label.as_deref())
                        && annual(edition.label.as_deref().map(folded).as_deref().or(embedded))
                })
                .map(|edition| self.imprint(title, edition))
                .max_by_key(|imprint| imprint.points())
                .unwrap_or(Imprint::Missing);
            publications.push((imprint, When::Unknown, None, false));
        }
        [Some(title), reduced.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|reading| {
                let title = TitleSignals::new(reading, &stored, shared, own);
                publications
                    .iter()
                    .map(move |&(imprint, when, edition, numbered)| {
                        let mut title = title;
                        if title.manual
                            && let Some(edition) = edition
                        {
                            title.manual =
                                !edition.label.as_deref().is_some_and(|label| {
                                    CORE.iter().any(|kind| label.contains(kind))
                                }) && !edition.series.iter().any(|series| {
                                    let series = key(&folded(&series.name));
                                    !series.is_empty() && reading.notes.contains(&series)
                                });
                        }
                        Signals {
                            title,
                            different_edition,
                            credit,
                            joint,
                            imprint,
                            when,
                            numbered,
                        }
                    })
            })
            .collect()
    }

    /// The book with the reading of the product and the edition that fit it best.
    fn candidate<'a>(
        &self,
        title: &Title,
        book: &'a Book,
        books: &[Book],
    ) -> Option<Candidate<'a>> {
        let mut best: Option<Candidate<'a>> = None;
        for signals in self
            .signals(title, book, books)
            .into_iter()
            .filter(Signals::related)
        {
            let score = signals.score();
            // A reading too weak even to offer cannot displace a valid reading of
            // this book, or close the margin on a different book.
            if best.as_ref().is_none_or(|top| score > top.score)
                && (signals.offer(score) || signals.identifies())
            {
                best = Some(Candidate {
                    book,
                    signals,
                    score,
                });
            }
        }
        best
    }
}

/// What the product and one stored book share, field by field.
#[derive(Clone, Copy)]
struct Signals {
    title: TitleSignals,
    /// No active edition can have the product's revision or language.
    different_edition: bool,
    credit: Credit,
    joint: bool,
    imprint: Imprint,
    when: When,
    /// The product states the edition number this edition, or the title of its book, states.
    numbered: bool,
}

/// The number of values [`Signals::features`] gives.
const FEATURES: usize = 14;

impl Signals {
    /// Publication data can corroborate a match, never invent one.
    fn related(&self) -> bool {
        let t = &self.title;
        // A store may number a book in its series that the record leaves unnumbered: the same
        // words by the same writer, or the title followed by the series the store names, can
        // still be the book, unless the dates set them apart as the next volume, or the record
        // numbers a later volume the listing only leaves its number out of.
        let renumbered = !matches!(self.when, When::Far | When::Apart)
            && !t.unnumbered_later
            && (t.words[0].min(t.words[1]) >= 1.0
                && (matches!(self.credit, Credit::Same | Credit::Partial) || self.vouched())
                || t.serial && self.vouched());
        let open = t.abridged || renumbered || t.truncated || t.clipped || t.titled_volume;
        if t.conflict || t.unpaired && !open {
            return false;
        }
        // The writers of an anthology and its editor only ask about the book of the whole title
        // from the same publisher.
        if self.credit == Credit::Conflict {
            return t.exact
                && !t.notes
                && self.imprint == Imprint::Same
                && !matches!(self.when, When::Far | When::Apart);
        }
        if t.respelled && self.credit == Credit::Same {
            return !t.notes || !matches!(self.when, When::Far | When::Apart);
        }
        if self.resubtitled() {
            return self.kindred();
        }
        if t.exact || t.named_part {
            return !t.notes || !matches!(self.when, When::Far | When::Apart);
        }
        // A number on just one side together with different words distinguishes
        // volumes or versions. A missing number on an otherwise complete title
        // can still warrant a choice.
        if t.numbers == Numbers::OneSide
            && t.volumes != Some(true)
            && !open
            && !(t.ending >= 0.5 && t.words[1] >= 1.0)
        {
            return false;
        }
        // A later printing can have the same title. A different title and
        // distant publication together are not a near miss to offer.
        if matches!(self.when, When::Far | When::Apart)
            && !(t.parallel || t.sound >= 0.7 || t.abridged && t.held)
        {
            return false;
        }
        if (t.series_only || t.inserted)
            && !matches!(self.when, When::Day | When::Month | When::Year)
            && t.volumes != Some(true)
            && t.sound < 0.7
        {
            return false;
        }
        t.abridged
            || t.full.left.max(t.full.right) >= 0.25
            || t.words[0].max(t.words[1]) >= 0.25
            || t.sound >= 0.5
            || t.foreign && self.credit == Credit::Same
    }

    fn features(&self) -> [f64; FEATURES] {
        let flag = |on: bool| f64::from(u8::from(on));
        let t = &self.title;
        let dated = matches!(self.when, When::Day | When::Month | When::Year);
        let publisher = self.imprint == Imprint::Same;
        let complete = t.words[0].max(t.words[1]) >= 1.0;
        let anchor = t.ending >= 0.5 && (t.words[1] >= 1.0 || t.words[0].min(t.words[1]) >= 0.4);
        [
            t.full.dice,
            t.words[0].min(t.words[1]),
            flag(complete),
            flag(t.exact || t.named_part),
            flag(t.abridged || t.heading || t.parallel),
            flag(anchor),
            flag(t.sound >= 0.7),
            flag(t.numbers == Numbers::OneSide && !t.named_part),
            flag(t.volumes == Some(true)),
            flag(t.notes),
            flag(publisher),
            flag(dated),
            flag(matches!(self.when, When::Far | When::Apart)),
            flag(self.joint && dated && publisher && t.foreign),
        ]
    }

    /// Positive evidence must identify both the work and, within a series, its
    /// distinguishing part. A date can confirm a spelling change, never a sibling.
    fn identifies(&self) -> bool {
        let t = &self.title;
        let dated = matches!(self.when, When::Day | When::Month | When::Year);
        let publisher = self.imprint == Imprint::Same;
        let credited = matches!(self.credit, Credit::Same | Credit::Partial);
        if t.notes
            || t.respelled
            || t.truncated
            || t.inserted
            || t.unsupported
            || self.resubtitled()
            || self.credit == Credit::Conflict
            || (t.manual || self.credit == Credit::Clash) && !dated
        {
            return false;
        }
        if t.exact || t.named_part {
            // Without writers to compare, the edition number both state names the book.
            return credited
                || publisher
                || dated
                || self.credit == Credit::Anonymous
                || self.numbered && matches!(self.credit, Credit::Missing | Credit::Unknown);
        }
        // A number only one title states, other than the first, tells a volume, year or version
        // from the book that states none, unless both state the same volume besides.
        if t.numbers == Numbers::OneSide && t.volumes != Some(true)
            || self.different_edition
            || matches!(self.when, When::Far | When::Apart)
        {
            return false;
        }
        if t.foreign {
            return publisher && (t.sound >= 0.7 || dated && self.joint);
        }
        if !credited && !publisher && !dated {
            return false;
        }
        // A game or a magazine credits nobody: its listing names it within the maker's words.
        if t.lengthened
            && self.credit != Credit::Anonymous
            && !matches!(self.when, When::Day | When::Month)
        {
            return false;
        }
        if t.abridged || t.clipped || t.heading || t.parallel {
            return true;
        }
        if !publisher && !dated {
            return false;
        }
        let complete = t.words[0].max(t.words[1]) >= 1.0;
        let ending = t.ending >= 0.5 && (t.words[1] >= 1.0 || t.words[0].min(t.words[1]) >= 0.4);
        let matched = t.words[0].min(t.words[1]) >= 1.0;
        if dated && (complete || t.body.dice >= 0.8 || t.words[0].min(t.words[1]) >= 0.65) {
            return true;
        }
        if t.kinds.contains(&true) && t.volumes != Some(true) {
            return false;
        }
        // The heading and the book-specific words can trade places with the subtitle.
        // With a confirmed volume, a store may insert a description before its number.
        let numbered = t.volumes == Some(true) && t.words[1] >= 1.0 && t.body.dice >= ALIKE;
        credited && (matched || ending || t.sound >= 0.7 || publisher && (t.held || numbered))
    }

    /// The writers and the publisher agree, or the publisher alone when a side names nobody.
    fn vouched(&self) -> bool {
        self.imprint == Imprint::Same
            && matches!(
                self.credit,
                Credit::Same | Credit::Partial | Credit::Missing | Credit::Anonymous
            )
    }

    /// The titles share the title proper and differ in what follows it.
    fn resubtitled(&self) -> bool {
        let t = &self.title;
        t.same_proper && !t.abridged && !t.exact && t.words[0].max(t.words[1]) < 1.0
    }

    /// A store may give a book another subtitle than its record: the same title proper from the
    /// same publisher, by writers they share or where a side names none, is a book to ask about,
    /// never one to name, as a sibling under the title proper may be the book the listing names.
    fn kindred(&self) -> bool {
        self.resubtitled() && self.vouched() && !matches!(self.when, When::Far | When::Apart)
    }

    fn offer(&self, score: f64) -> bool {
        let t = &self.title;
        let credited = matches!(self.credit, Credit::Same | Credit::Partial);
        self.kindred()
            || t.exact
            || t.named_part
            || t.respelled && self.credit == Credit::Same
            || (t.truncated || t.clipped) && self.credit != Credit::Clash
            // A store may list a book by its title proper alone, whoever it credits.
            || t.abridged && self.credit != Credit::Clash
            || (t.covers || (t.held || t.extended) && credited) && t.numbers != Numbers::OneSide
            // So does a book the store numbers in a series it adds.
            || t.serial && self.vouched()
            // The writers and the publisher make a book whose every word the listing holds one to
            // ask about. A number the listing adds before the end, as the game's edition, does
            // not set it apart.
            || t.gapped
                && credited
                && self.imprint == Imprint::Same
                && (t.numbers != Numbers::OneSide || t.ending >= 0.5)
            // So do they a book whose title follows the label a store files it under, as do
            // writers that share the book between them.
            || t.prefixed && (self.vouched() || credited && self.joint)
            // Another publisher's book whose title only resembles the listing is another book.
            || t.body.dice >= ALIKE && !t.replaced && self.imprint != Imprint::Different
            || t.foreign
                && self.credit == Credit::Same
                && self.imprint == Imprint::Same
                && matches!(self.when, When::Day | When::Month)
            || score >= OFFER
    }

    /// The log-odds that the product is the book.
    fn score(&self) -> f64 {
        self.features()
            .iter()
            .zip(WEIGHTS)
            .fold(BIAS, |sum, (value, weight)| sum + value * weight)
    }
}

/// A stored book the product may be, with what they share and how likely it is the book.
struct Candidate<'a> {
    book: &'a Book,
    signals: Signals,
    score: f64,
}

impl Candidate<'_> {
    fn explain(&self, reasons: &mut Vec<R>) {
        let title = &self.signals.title;
        if title.exact {
            reasons.push(R::Title);
        } else if title.named_part || title.abridged || title.heading || title.parallel {
            reasons.push(R::ListingTitle);
        } else if title.body.dice.max(title.full.dice) >= 0.5 {
            reasons.push(R::SimilarTitle);
        }
        match self.signals.credit {
            Credit::Same => reasons.push(R::Authors),
            Credit::Partial | Credit::Surname => reasons.push(R::PartialAuthors),
            _ => {}
        }
        explain_publication(self.signals.imprint, self.signals.when, reasons);
    }
}

fn explain_publication(imprint: Imprint, when: When, reasons: &mut Vec<R>) {
    let mut add = |reason: R| {
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    };
    if imprint == Imprint::Same {
        add(R::Publisher);
    }
    match when {
        When::Day => add(R::SameDay),
        When::Month => add(R::SameMonth),
        _ => {}
    }
}

/// The stored book the product names, the books to offer when none stands out, or none.
pub(super) fn locate<'a>(
    books: &'a [Book],
    product: &Product,
    action: Action,
    reasons: &mut Vec<R>,
) -> Result<Option<&'a Book>, Decision> {
    let title = Title::new(
        &product.title,
        product.volume.as_deref(),
        product.part_title.as_deref(),
    );
    if title.key.is_empty() {
        return Ok(None);
    }
    let page = Page::new(product, &title);
    let mut candidates: Vec<Candidate<'a>> = books
        .iter()
        .filter(|book| book.archived_at.is_none())
        .filter_map(|book| page.candidate(&title, book, books))
        .collect();
    candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    let Some(best) = candidates.first() else {
        return Ok(None);
    };
    let next = candidates
        .get(1)
        .map_or(f64::NEG_INFINITY, |next| next.score);
    // The only book whose title or edition states the edition number the listing states is the
    // book, whatever books that state none score, as a library may file each edition apart.
    let mut numbered = candidates
        .iter()
        .filter(|candidate| candidate.signals.numbered && candidate.signals.identifies());
    // A book none of whose editions can be the product's yields to any book that may be the
    // edition itself, as the year's edition of an annual a library files apart from the others.
    let yields = best.signals.different_edition
        && candidates[1..]
            .iter()
            .any(|candidate| !candidate.signals.different_edition);
    let chosen = match (numbered.next(), numbered.next()) {
        (Some(only), None) => Some(only),
        _ => (best.signals.identifies() && !yields && best.score - next >= MARGIN).then_some(best),
    };
    if let Some(chosen) = chosen {
        chosen.explain(reasons);
        reasons.push(R::InferredBook);
        return Ok(Some(chosen.book));
    }
    if candidates.len() == 1 {
        best.explain(reasons);
    } else {
        reasons.push(R::CompetingBooks);
    }
    Err(Decision::ChooseBook {
        book_ids: unarchived_ids(candidates.iter().map(|candidate| candidate.book)),
        new_book: creates_book(action),
    })
}

/// Both sides state a value and the values differ.
fn differ<T: PartialEq>(left: Option<T>, right: Option<T>) -> bool {
    left.is_some() && right.is_some() && left != right
}

/// How one stored edition fits the product.
struct Fit<'a> {
    edition: &'a Edition,
    /// A different edition number or year, dates two years or more apart, or another format.
    conflict: bool,
    points: i32,
    imprint: Imprint,
    when: When,
    label: bool,
    /// Both state labels that name no common edition, as `第3版` and `新版`: one may be another
    /// name of the other, but nothing tells that it is. A label within the other, as `増補` in
    /// `増補版` or `特装版` in `小冊子付き特装版`, names the same one.
    unmatched: bool,
    /// The edition's label names a revision.
    revision: bool,
    /// The listing names a revision and the edition states none: its record may leave out the
    /// edition the listing numbers.
    unnumbered: bool,
}

/// The edition of an inferred book the product is, a new one when every edition contradicts it,
/// or none known.
pub(super) fn edition<'a>(
    evidence: &Evidence<'a>,
    active: &[&'a Edition],
    reasons: &mut Vec<R>,
) -> EditionMatch<'a> {
    let product = evidence.product;
    let title = Title::new(
        &product.title,
        product.volume.as_deref(),
        product.part_title.as_deref(),
    );
    let page = Page::new(product, &title);
    let clipped = page
        .label
        .is_none()
        .then(|| page.clipped_label(active))
        .flatten();
    let label = page.label.as_deref().or(clipped.as_deref());
    let number = label.and_then(ordinal);
    // A shared publisher cannot identify a revision when the listing gives
    // neither a revision nor a date, even if it is the only recorded edition.
    let revised = label.is_some_and(names_revision);
    // The book title, or the volume that records the edition, can name a single unlabelled
    // edition, not every edition filed under the same heading.
    let unlabelled = active.len() == 1 && active[0].label.is_none();
    let heading = unlabelled.then(|| Title::new(&evidence.book.title, None, None));
    let embedded = unlabelled
        .then(|| Title::new(&evidence.book.title, evidence.book.volume.as_deref(), None).label)
        .flatten();
    let embedded = embedded.as_deref();
    let fits: Vec<Fit<'a>> = active
        .iter()
        .copied()
        .filter(|edition| evidence.selectable(edition))
        .map(|edition| {
            let explicit = edition.label.as_deref().map(folded);
            let stored = explicit.as_deref().or(embedded);
            let stored_number = stored.and_then(ordinal);
            let stored_format = stored.and_then(format).or_else(|| {
                edition
                    .series
                    .iter()
                    .find_map(|series| format(&folded(&series.name)))
            });
            let named = number.is_some() && number == stored_number;
            // `付` spells `付き`, as `別冊付特装版` for `別冊付き特装版`.
            let unmatched = !named
                && label.zip(stored).is_some_and(|(label, stored)| {
                    let (label, stored) =
                        (label.replace("付き", "付"), stored.replace("付き", "付"));
                    !label.contains(&stored)
                        && !stored.contains(&label)
                        && !same_statement(&label, &stored)
                });
            let when = when(page.date.as_deref(), edition);
            let conflict = labels_conflict(label, stored)
                || differ(title.format, stored_format)
                || when.conflict()
                || embedded.is_none() && evidence.distinct_from(edition);
            let mut imprint = imprint(&page.imprints, edition);
            if !conflict
                && imprint == Imprint::Different
                && active.len() == 1
                && (reasons.contains(&R::Title)
                    || reasons.contains(&R::ListingTitle)
                        && heading.as_ref().is_some_and(|stored| {
                            spelled(&title.words, &stored.key)
                                || title.clips_subtitle(
                                    stored,
                                    Overlap::of(&title.grams, &stored.grams),
                                )
                        }))
                && (reasons.contains(&R::Authors) || reasons.contains(&R::PartialAuthors))
                && joint_imprint(&evidence.request.books, edition, &page.imprints)
            {
                imprint = Imprint::Same;
            }
            Fit {
                edition,
                conflict,
                points: imprint.points() + when.points() + if named { 2 } else { 0 },
                imprint,
                when,
                label: named,
                unmatched,
                revision: stored.is_some_and(names_revision),
                unnumbered: revised && stored.is_none(),
            }
        })
        .collect();
    let mut open: Vec<&Fit<'a>> = fits.iter().filter(|fit| !fit.conflict).collect();
    open.sort_by_key(|fit| std::cmp::Reverse(fit.points));
    // A publisher that differs, as the current name of a renamed one, yields only to the same day.
    // A date months apart, as of another printing, neither names an edition nor rules one out.
    let alone = |fit: &Fit<'_>| {
        open.len() == 1
            && !matches!(fit.when, When::Near | When::Apart)
            && (fit.imprint != Imprint::Different || fit.when == When::Day)
            && (fit.points > 0 || !fit.revision && !revised)
    };
    // Which revision an edition that states none is takes a date to tell.
    if let Some(best) = open.first()
        && (!best.unmatched || best.when == When::Day)
        && (!best.revision || revised || page.date.is_some())
        && (!best.unnumbered || best.when.points() > 0)
        && (alone(best)
            || best.points >= EDITION
                && best.when != When::Apart
                && open
                    .get(1)
                    .is_none_or(|next| best.points - next.points >= EDITION))
    {
        if best.label && !reasons.contains(&R::EditionLabel) {
            reasons.push(R::EditionLabel);
        }
        explain_publication(best.imprint, best.when, reasons);
        reasons.push(R::InferredEdition);
        return EditionMatch::Recorded(best.edition);
    }
    if open.is_empty() {
        reasons.push(R::InferredEdition);
        return EditionMatch::New;
    }
    if open.len() > 1 {
        reasons.push(R::CompetingEditions);
    }
    EditionMatch::Uncertain
}
