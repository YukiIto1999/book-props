//! The years a book states, in one notation. An annual is one book a year, whichever calendar,
//! range mark or brackets its year is written with.
use super::BRACKETS;
use crate::bibliography::kanji_number;

/// The eras a year may be counted in, with the Western year before the first.
const ERAS: [(&str, i32); 3] = [("令和", 2018), ("平成", 1988), ("昭和", 1925)];

/// The marks between the first and the last year of a range. [`in_one_notation`] writes the figure
/// dash, which neither parts words nor begins a subtitle.
const RANGE: [char; 6] = ['‒', '〜', '~', '-', '‐', '–'];

/// What an annual writes after its years, as `2024年度版`.
const KIND: [char; 3] = ['年', '度', '版'];

/// The parts of a year that an annual book may cover.
const SEASONS: [&str; 6] = ["春期", "秋期", "上期", "下期", "上半期", "下半期"];

/// The first and the last year of a range, or one year twice.
type Years = (i32, i32);

/// The text with the years it states in one notation: `2024年版` for `令和六年版`,
/// `令和6年(2024年)版` and `2024(令和6)年版`, `2022‒2023年版` for `2022〜23年版`, and
/// `2024年度春期` for `令和6年度【春期】`: the two parts of a year are two books, where a note may
/// only say what a store thinks of one.
pub(super) fn in_one_notation(text: String) -> String {
    if !text.contains('年') {
        return text;
    }
    let text = without_repeated(&text);
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once('年') {
        let Some((head, years)) = ending_years(before) else {
            out.push_str(&rest[..rest.len() - after.len()]);
            rest = after;
            continue;
        };
        let (first, last) = years;
        out.push_str(head);
        out.push_str(&first.to_string());
        if last != first {
            out.push('‒');
            out.push_str(&last.to_string());
        }
        let after = &rest[before.len()..];
        rest = after.trim_start_matches(KIND);
        out.push_str(&after[..after.len() - rest.len()]);
        if let Some((season, next)) = leading_season(rest) {
            out.push_str(season);
            rest = next;
        }
        // The title may follow these at once, as in `令和6年版警察白書`. The long vowel mark there
        // is a dash, which begins a subtitle.
        if rest.starts_with(|c: char| c != 'ー' && c.is_alphanumeric()) {
            out.push(' ');
        }
    }
    out.push_str(rest);
    out
}

/// The text without the brackets that only repeat the years before them, as `(2024年)` in
/// `令和6年(2024年)版` and `(令和6)` in `2024(令和6)年度版`.
fn without_repeated(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('(') {
        out.push_str(&rest[..at]);
        let before = out.trim_end();
        let years = before.trim_end_matches(KIND);
        let repeated = opening_note(&rest[at..]).filter(|&(note, after)| {
            (before.ends_with(KIND) || after.starts_with('年'))
                && ending_years(years).is_some_and(|(_, years)| only_years(note) == Some(years))
        });
        rest = if let Some((_, after)) = repeated {
            after
        } else {
            out.push('(');
            &rest[at + 1..]
        };
    }
    out.push_str(rest);
    out
}

/// What the brackets that open a text hold, and the text after them.
fn opening_note(text: &str) -> Option<(&str, &str)> {
    BRACKETS
        .iter()
        .find_map(|&(open, close)| text.strip_prefix(open)?.split_once(close))
}

/// The years that end a text, in the Western calendar, and the text before them: 2024 for
/// `令和六`, and 2022 and 2023 for `2022〜23`.
fn ending_years(text: &str) -> Option<(&str, Years)> {
    let era = ERAS.iter().find_map(|&(era, base)| {
        let (head, years) = text.rsplit_once(era)?;
        let (first, last) = years.split_once(RANGE).unwrap_or((years, years));
        let western = |year: &str| base.checked_add_unsigned(era_year(year)?);
        Some((head, (western(first)?, western(last)?)))
    });
    era.or_else(|| {
        let (before, last) = trailing_digits(text);
        let (head, first) = before
            .strip_suffix(RANGE)
            .map(trailing_digits)
            .filter(|(_, first)| !first.is_empty())
            .unwrap_or((before, last));
        if first.len() != 4 {
            return None;
        }
        let first: i32 = first.parse().ok()?;
        let last = match last.len() {
            4 => last.parse().ok()?,
            2 => first / 100 * 100 + last.parse::<i32>().ok()?,
            _ => return None,
        };
        Some((head, (first, last)))
    })
}

/// The text without the digits it ends with, and those digits.
fn trailing_digits(text: &str) -> (&str, &str) {
    text.split_at(text.trim_end_matches(|c: char| c.is_ascii_digit()).len())
}

/// The year of an era, as `6`, `06`, `六` or `元`.
fn era_year(text: &str) -> Option<u32> {
    if text == "元" {
        return Some(1);
    }
    kanji_number(text).or_else(|| text.parse().ok())
}

/// The years a text states and nothing else, as `2024年度` or `令和6`.
fn only_years(text: &str) -> Option<Years> {
    ending_years(text.trim_end_matches(KIND))
        .filter(|(head, _)| head.is_empty())
        .map(|(_, years)| years)
}

/// The part of a year that the text after the year opens with, in brackets or as a word, and the
/// text after it. None for two parts, as `〈春期〉〈秋期〉`: they make up the year.
fn leading_season(text: &str) -> Option<(&'static str, &str)> {
    let text = text.trim_start();
    let note = opening_note(text);
    let (season, rest) = SEASONS.into_iter().find_map(|season| {
        note.filter(|(note, _)| *note == season)
            .map(|(_, rest)| rest)
            .or_else(|| {
                text.strip_prefix(season)
                    .filter(|rest| !rest.starts_with(char::is_alphanumeric))
            })
            .map(|rest| (season, rest))
    })?;
    let next = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
    let parts = SEASONS.iter().any(|season| next.starts_with(season));
    (!parts).then_some((season, rest))
}

/// What a folded text says that only states the years an annual book covers: the last of them, the
/// words after `年`, and the part of the year among these.
fn annual(text: &str) -> Option<(i32, &str, &str)> {
    let (years, kind) = text.split_once('年')?;
    let (_, last) = only_years(years)?;
    let season = kind.trim_start_matches(KIND);
    (season.is_empty() || SEASONS.contains(&season)).then_some((last, kind, season))
}

/// The year a folded word that only states the years an annual book covers ends in, and the part of
/// the year it names: 2027 for `2026‒2027年版` and `2027年度`, and 2024 with `秋期` for
/// `2024年度秋期` and `2024年秋期`. A bare year, as `1984年`, can be a title.
pub(in crate::matching) fn yearly(word: &str) -> Option<(i32, &str)> {
    annual(word)
        .filter(|(_, kind, _)| !kind.is_empty())
        .map(|(year, _, season)| (year, season))
}

/// The part of the year an annual book covers, as `秋期`.
pub(in crate::matching) fn season(label: &str) -> Option<&str> {
    yearly(label)
        .map(|(_, season)| season)
        .filter(|season| !season.is_empty())
}

/// Whether a folded note states only the year an annual book covers, as `2027年` or `2027年版`: a
/// catalogue records it as the volume.
pub(in crate::matching) fn year_volume(note: &str) -> bool {
    annual(note.trim()).is_some()
}

/// The year a folded label dates its edition by, as `2014年版` or `単行本(2000年)`. A range of
/// years, as `2022‒2023年版`, is dated by its last year.
pub(in crate::matching) fn label_year(label: &str) -> Option<i32> {
    label
        .match_indices('年')
        .find_map(|(at, _)| ending_years(&label[..at]))
        .map(|(_, (_, last))| last)
}
