//! Folding, tokenization and readings shared by titles, credits and publication data.
use crate::identity::COLLECTIONS;
use book_props_statement::{current_form, edition_number, is_hyphen, names_revision};
use unicode_normalization::UnicodeNormalization;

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

/// The text without width, case, accents or old character forms.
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
/// `海魔夜航ーレヴィアタンズ・ナイト` for `海魔夜航―レヴィアタンズ・ナイト`. None lengthens `ン`
/// either: there it stands for a hyphen, as in `セブンーイレブン`. Between other katakana a hyphen
/// reads as the mark instead, as an earlier version stored `ナヴィエ-ストークス方程式` with one.
pub(super) fn title_text(text: &str) -> String {
    let katakana = |c: char| matches!(c, 'ァ'..='ヺ');
    let kanji = |c: char| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '々');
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
        } else if before.ends_with(kanji) {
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
pub(super) fn inline_edition(text: &str) -> Option<&str> {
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
pub(super) fn kept(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '+' | '#')
}

pub(super) fn key(text: &str) -> String {
    text.chars().filter(|c| kept(*c)).collect()
}

pub(super) fn length(text: &str) -> usize {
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
pub(super) const SEPARATORS: &str = ":;/|()[]【】〔〕〈〉《》―—─━〜~-‐‑–";

/// The number a Roman numeral writes. A single `i`, `v` or `x` is a numeral only in a Japanese
/// title, as `線形代数I`: in an English title it is a word.
pub(super) fn roman(word: &str, japanese: bool) -> Option<usize> {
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
pub(super) fn digits(text: &str) -> String {
    let number = text.trim_start_matches('0');
    if number.is_empty() { "0" } else { number }.to_owned()
}

/// Characters after a number that make it a place in a series, as `2巻`, `3号` or `2025年`.
const ORDINALS: &str = "巻号集弾部編篇章年月期版話";

/// The numbers in a text that count something, as `215問` or `10ページ`: they describe the
/// content rather than tell one book of a series from another. A number after `第`, after a
/// Latin word, as `Part7`, ending a range, as `1-4`, or before a word such as `巻` places the
/// book in its series. A number of discs counts even after the name of the medium, as `CD2枚付`.
pub(super) fn counts(text: &str) -> Vec<String> {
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
pub(super) fn volume_word(text: &str, japanese: bool) -> Option<String> {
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
    if let Some(number) = kanji_number(&word) {
        return Some(number);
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
pub(super) fn halved(text: &str, japanese: bool) -> Option<(String, &'static str)> {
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
pub(super) fn ordinal(label: &str) -> Option<u32> {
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
pub(super) fn label_year(label: &str) -> Option<i32> {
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
pub(super) fn yearly(word: &str) -> Option<(i32, &str)> {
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
pub(super) fn season(label: &str) -> Option<&str> {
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
pub(super) fn same_statement(left: &str, right: &str) -> bool {
    if let (Some(left), Some(right)) = (ordinal(left), ordinal(right)) {
        return left == right;
    }
    if let (Some(left), Some(right)) = (yearly(left), yearly(right)) {
        return left == right;
    }
    left == right && names_revision(left)
}

/// A special edition may name its extra content inside a bracketed note.
pub(super) fn with_extra(word: &str) -> bool {
    word.ends_with("付き特装版") || word.ends_with("付特装版")
}

/// Whether a word only states an edition, as `第3版`, `新装版`, or a numbered edition and its
/// revision, as `第4版補訂版`.
pub(super) fn statement(word: &str) -> bool {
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
pub(super) fn split_statement(word: &str) -> (&str, Option<&str>) {
    if statement(word) {
        return ("", Some(word));
    }
    word.char_indices()
        .skip(1)
        .map(|(at, _)| word.split_at(at))
        .find(|(_, tail)| *tail != "新版" && statement(tail))
        .map_or((word, None), |(head, tail)| (head, Some(tail)))
}

/// Whether a folded word names a collection a publisher files books under, with or without the
/// code of the book in it, as `北学芸文庫` or `北ライブラリー123`. `コミックス` is left out: after a
/// title it may name an adaptation.
pub(super) fn collection(word: &str) -> bool {
    COLLECTIONS.iter().any(|kind| {
        word.rsplit_once(kind).is_some_and(|(name, code)| {
            !name.is_empty() && (code.is_empty() || code.ends_with(|c: char| c.is_ascii_digit()))
        })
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
pub(super) fn year_volume(note: &str) -> bool {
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
    years.len() <= 2
        && years.iter().all(year)
        && ["", "版", "度", "度版", "上半期", "下半期"].contains(&suffix)
}

/// The title without bracketed notes at either end, such as a store's series, imprint, format or
/// remark. A note that only holds a volume or a range of volumes stays in the title.
pub(super) fn strip_notes<'a>(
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

/// The words of a text split at spaces and separators, each with whether a single Latin letter in
/// it may be a Roman numeral. In a Japanese title it is one, as in `線形代数I` or `Part I`, unless
/// a Latin word follows: then it is the pronoun of an English phrase, as in `I love cinema`.
pub(super) fn raw_words(text: &str, japanese: bool) -> Vec<(&str, bool)> {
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
pub(super) fn segments(body: &str) -> Vec<&str> {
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
pub(super) fn digit_runs(word: &str, numbers: &mut Vec<String>) {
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
pub(super) fn spelled(words: &[String], text: &str) -> bool {
    spelling(words, text).is_some()
}

/// The index after the first run of consecutive words that spells the text exactly.
pub(super) fn spelling(words: &[String], text: &str) -> Option<usize> {
    (0..words.len()).find_map(|start| spelled_from(words, start, text))
}

/// The index after the words from `start` on that spell the text exactly.
pub(super) fn spelled_from(words: &[String], start: usize, text: &str) -> Option<usize> {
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
pub(super) fn split_word(raw: &str, japanese: bool, words: &mut Vec<String>) {
    match volume_word(raw, japanese) {
        Some(number) => words.push(number),
        None => split_scripts(raw, japanese, words),
    }
}

/// Splits a word where Latin letters or digits meet another script and where a mark separates
/// two numbers, as `5&6`, and writes a Roman numeral standing alone as digits.
pub(super) fn split_scripts(word: &str, japanese: bool, words: &mut Vec<String>) {
    pieces(word, |range| words.push(piece(&word[range], japanese)));
}

/// The key of a piece of a word, with a Roman numeral standing alone written as digits.
pub(super) fn piece(text: &str, japanese: bool) -> String {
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
pub(super) fn pieces(word: &str, mut found: impl FnMut(std::ops::Range<usize>)) {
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
pub(super) fn spans(text: &str, mut each: impl FnMut(usize, &str)) {
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if c.is_whitespace() || SEPARATORS.contains(c) {
            each(start, &text[start..at]);
            start = at + c.len_utf8();
        }
    }
    each(start, &text[start..]);
}

/// The consonants Latin letters sound, in classes kana share: `FAIRY TAIL` sounds `frtr`, as
/// `フェアリーテイル` does. Vowels are left out, as kana adds them where English has none, and so
/// is an `r` that closes a vowel before a consonant or the end of a word, as kana lengthens the
/// vowel instead: `STAR LIGHT` sounds `strt`, as `スターライト` does.
pub(super) fn latin_sound(text: &str) -> Vec<char> {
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
pub(super) fn kana_sound(text: &str) -> Vec<char> {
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
pub(super) fn alike(left: &[char], right: &[char]) -> f64 {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Script {
    Latin,
    Kana,
    Kanji,
}

pub(super) fn script(key: &str) -> Script {
    let kanji = |c: char| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '々');
    if key.chars().any(kanji) {
        Script::Kanji
    } else if key.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}')) {
        Script::Kana
    } else {
        Script::Latin
    }
}

/// Where the statement of what a book supports begins in the end of its title, as `CBT対応` in
/// `ITパスポートCBT対応` or `11/Pro/XS/X対応` after `超絶便利なテクニック125`: the systems or models
/// it names in Latin letters and digits, right before `対応`. A catalogue gives it as a subtitle,
/// or leaves it out; its numbers name models, never volumes.
pub(super) fn supported_at(text: &str) -> Option<usize> {
    support(text)
        .map(|(start, _)| start)
        .filter(|&start| !key(&text[..start]).is_empty())
}

/// Whether a part of a title only states what the book supports, as [`supported_at`] tells.
pub(super) fn supports(part: &str) -> bool {
    support(part).is_some_and(|(start, _)| key(&part[..start]).is_empty())
}

/// The keys of the systems or models the statement of what a book supports names at the end of
/// a text, as `14`, `plus` and `promax` in `14/Plus/Pro Max対応`.
pub(super) fn support_names(text: &str) -> Vec<String> {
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
pub(super) fn retargets(left: &str, right: &str) -> bool {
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

/// Words a title ends a word with to say what the book is to its series: a book that binds
/// others, as `総集編`, `上下合本` or `3冊セット`, or a companion to another, as `サプリメント` or
/// `解答集`. Titles that differ in them name different books, whatever else they share.
pub(super) const KINDS: &[&str] = &[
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

pub(super) fn count(items: usize) -> f64 {
    f64::from(u32::try_from(items).unwrap_or(u32::MAX))
}
