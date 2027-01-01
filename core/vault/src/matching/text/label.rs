//! What states an edition: its number, its year or the words of its revision.
use book_props_statement::{edition_number, names_revision};

/// The inline ordinal in `The 3rd Edition` or `The3rd Edition`. Keep the words in the
/// heading: a game and its supplements may all carry the same edition statement.
pub(in crate::matching) fn inline_edition(text: &str) -> Option<&str> {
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
pub(in crate::matching) fn ordinal(label: &str) -> Option<u32> {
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
pub(in crate::matching) fn label_year(label: &str) -> Option<i32> {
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
pub(in crate::matching) fn yearly(word: &str) -> Option<(i32, &str)> {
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
pub(in crate::matching) fn season(label: &str) -> Option<&str> {
    yearly(label)
        .map(|(_, season)| season)
        .filter(|season| !season.is_empty())
}

/// A range of years an annual book covers, as `2022〜2023年版` or `令和09-10年度`, is one word:
/// join it with a figure dash, which neither parts words nor begins a subtitle.
pub(super) fn joined_years(text: String) -> String {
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
pub(in crate::matching) fn same_statement(left: &str, right: &str) -> bool {
    if let (Some(left), Some(right)) = (ordinal(left), ordinal(right)) {
        return left == right;
    }
    if let (Some(left), Some(right)) = (yearly(left), yearly(right)) {
        return left == right;
    }
    left == right && names_revision(left)
}

/// A special edition may name its extra content inside a bracketed note.
pub(in crate::matching) fn with_extra(word: &str) -> bool {
    word.ends_with("付き特装版") || word.ends_with("付特装版")
}

/// Whether a word only states an edition, as `第3版`, `新装版`, or a numbered edition and its
/// revision, as `第4版補訂版`.
pub(in crate::matching) fn statement(word: &str) -> bool {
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
pub(in crate::matching) fn split_statement(word: &str) -> (&str, Option<&str>) {
    if statement(word) {
        return ("", Some(word));
    }
    word.char_indices()
        .skip(1)
        .map(|(at, _)| word.split_at(at))
        .find(|(_, tail)| *tail != "新版" && statement(tail))
        .map_or((word, None), |(head, tail)| (head, Some(tail)))
}

/// Whether a folded note states only the year an annual book covers, as `令和09年`, `2027年版`,
/// `令和09-10年度` or `令和9年(2027)`: a catalogue records it as the volume.
pub(in crate::matching) fn year_volume(note: &str) -> bool {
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
