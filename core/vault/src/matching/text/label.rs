//! What states an edition: its number, its year or the words of its revision.
use super::years::yearly;
use book_props_statement::{edition_number, names_revision, with_extra, wording};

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

/// Whether a word only states an edition, as `第3版`, `新装版`, or a numbered edition and its
/// revision, as `第4版補訂版`.
pub(in crate::matching) fn statement(word: &str) -> bool {
    wording(word).is_some()
        || with_extra(word)
        || ordinal(word).is_some()
        || yearly(word).is_some()
        || word.match_indices('版').any(|(at, mark)| {
            let (edition, revision) = word.split_at(at + mark.len());
            wording(revision).is_some() && ordinal(edition).is_some()
        })
}

/// The word without an edition statement it ends with, and the statement. Only a whole word states
/// one that begins with a bare `新` or `改`, which may end another word, as in `最新版`, or one
/// without `版`, which may be what the title is about, as in `診療報酬改訂`.
pub(in crate::matching) fn split_statement(word: &str) -> (&str, Option<&str>) {
    if statement(word) {
        return ("", Some(word));
    }
    let apart = |tail: &str| {
        let after = tail.strip_prefix(['新', '改']);
        tail.ends_with('版') && !after.is_some_and(|rest| rest == "版" || wording(rest).is_some())
    };
    word.char_indices()
        .skip(1)
        .map(|(at, _)| word.split_at(at))
        .find(|(_, tail)| statement(tail) && (wording(tail).is_none() || apart(tail)))
        .map_or((word, None), |(head, tail)| (head, Some(tail)))
}
