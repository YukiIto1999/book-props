//! A store page and a saved book must read the same words as the same edition.
//! The statement and extra works are independent evidence. Only the human-readable
//! book label joins them; the same spelling goes to either generation of the Vault.

/// The words of a title that only name an edition, as the requirements count editions of one book.
const EDITION_WORDS: &[&str] = &[
    "新装合本版",
    "新版",
    "改訂版",
    "改訂新版",
    "増補版",
    "増補改訂版",
    "改訂増補版",
    "新装版",
    "新装改訂版",
    "特装版",
];

/// The entire token must name an edition, not a volume, subtitle or part of a word.
fn edition_word(word: &str) -> bool {
    if !word.ends_with('版') {
        return false;
    }
    statement_number(word).is_some()
        || EDITION_WORDS.contains(&word)
        || word.ends_with("付き特装版")
        || word.ends_with("付特装版")
}

const BRACKETS: [(char, char); 6] = [
    ('(', ')'),
    ('[', ']'),
    ('【', '】'),
    ('〔', '〕'),
    ('（', '）'),
    ('［', '］'),
];

/// Split a word into title text and whole edition statements. A bracket can delimit an
/// edition even between two parts of a title, as in `入門【第2版】実践編`.
pub fn title_parts(mut word: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    let mut pending = None;
    std::iter::from_fn(move || {
        if let Some(label) = pending.take() {
            return Some(("", Some(label)));
        }
        if word.is_empty() {
            return None;
        }
        if edition_word(word) {
            return Some(("", Some(std::mem::take(&mut word))));
        }
        for (at, ch) in word.char_indices() {
            let Some(&(_, close)) = BRACKETS.iter().find(|&&(open, _)| open == ch) else {
                continue;
            };
            if let Some((label, rest)) = word[at + ch.len_utf8()..].split_once(close)
                && edition_word(label)
            {
                let before = &word[..at];
                word = rest;
                if before.is_empty() {
                    return Some(("", Some(label)));
                }
                pending = Some(label);
                return Some((before, None));
            }
        }
        Some((std::mem::take(&mut word), None))
    })
}

/// The ending of every word that names material added to an edition, as `あとがき追加収録`.
pub(crate) const ADDED: &str = "追加収録";

/// What a label states: the edition and the material added to it, as `新装版` and
/// `描き下ろし漫画追加収録` in `新装版 描き下ろし漫画追加収録`. A store page may state both or
/// either alone; each word of added material follows the statement, after a space.
#[must_use]
pub fn edition_parts(label: &str) -> (Option<&str>, &str) {
    let label = label.trim();
    let mut statement = label;
    while statement.ends_with(ADDED) {
        statement = statement
            .rsplit_once(char::is_whitespace)
            .map_or("", |(head, _)| head.trim_end());
    }
    let added = label[statement.len()..].trim_start();
    ((!statement.is_empty()).then_some(statement), added)
}

/// The on-page spelling of independent edition and content facts.
#[must_use]
pub fn edition_label(statement: Option<&str>, material: &str) -> Option<String> {
    match (statement, material) {
        (None, "") => None,
        (Some(name), "") => Some(name.to_owned()),
        (None, added) => Some(added.to_owned()),
        (Some(name), added) => Some(format!("{name} {added}")),
    }
}

/// Whether two runs of added material name the same words, in any order.
fn same_material(left: &str, right: &str) -> bool {
    let within = |part: &str, whole: &str| {
        part.split_whitespace()
            .all(|word| whole.split_whitespace().any(|other| other == word))
    };
    within(left, right) && within(right, left)
}

/// The number an edition statement gives: `初版`, `第3版`, `改訂第3版`, `三版`, or in English
/// `2nd edition` or `the second edition`. Material added to the edition, as in
/// `第3版 あとがき追加収録`, leaves the number of its statement.
#[must_use]
pub fn edition_number(label: &str) -> Option<u32> {
    edition_parts(label).0.and_then(statement_number)
}

fn statement_number(label: &str) -> Option<u32> {
    if label == "初版" {
        return Some(1);
    }
    if let Some(number) = english_edition(label) {
        return Some(number);
    }
    let label = label.strip_prefix("改訂").unwrap_or(label).trim_start();
    let number = label
        .strip_prefix('第')
        .unwrap_or(label)
        .strip_suffix('版')?
        .trim();
    if number.starts_with(|ch: char| ch.is_ascii_digit() || matches!(ch, '０'..='９')) {
        return number
            .chars()
            .try_fold(0u32, |value, ch| {
                let digit = match ch {
                    '０'..='９' => u32::from(ch) - u32::from('０'),
                    _ => ch.to_digit(10)?,
                };
                value.checked_mul(10)?.checked_add(digit)
            })
            .filter(|n| *n > 0);
    }
    let digit = |s: &str| {
        ["一", "二", "三", "四", "五", "六", "七", "八", "九"]
            .iter()
            .position(|&d| d == s)
            .map(|n| n as u32 + 1)
    };
    if let Some((tens, ones)) = number.split_once('十') {
        let tens = if tens.is_empty() { 1 } else { digit(tens)? };
        let ones = if ones.is_empty() { 0 } else { digit(ones)? };
        Some(tens * 10 + ones)
    } else {
        digit(number)
    }
}

/// The number an English statement in lower case gives, as `2nd edition` or `the second edition`.
fn english_edition(label: &str) -> Option<u32> {
    const ORDINALS: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ];
    let mut words = label.split_whitespace().peekable();
    words.next_if_eq(&"the");
    let ordinal = words.next()?;
    if words.next() != Some("edition") || words.next().is_some() {
        return None;
    }
    if let Some(at) = ORDINALS.iter().position(|word| *word == ordinal) {
        return u32::try_from(at + 1).ok();
    }
    let number = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| ordinal.strip_suffix(suffix))?;
    (!number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit()))
        .then(|| number.parse().ok())
        .flatten()
        .filter(|number| *number > 0)
}

/// Whether two labels name one edition: the same statement with the same added material.
#[must_use]
pub fn same_label(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    let (left_statement, left_added) = edition_parts(left);
    let (right_statement, right_added) = edition_parts(right);
    same_material(left_added, right_added)
        && match (left_statement, right_statement) {
            (Some(left), Some(right)) => same_statement(left, right),
            (None, None) => true,
            _ => false,
        }
}

pub(crate) fn same_statement(left: &str, right: &str) -> bool {
    // A Japanese listing may omit the language qualifier. Preserve every
    // other qualifier, including other languages and special editions.
    let number = |s: &str| statement_number(s.strip_suffix(" 日本語版").unwrap_or(s));
    left == right || number(left).is_some_and(|n| number(right) == Some(n))
}

/// Words that revise an edition without numbering it.
const REVISIONS: [&str; 8] = [
    "新版",
    "改訂新版",
    "改訂版",
    "増補改訂版",
    "改訂増補版",
    "増補版",
    "新装改訂版",
    "補訂版",
];

/// The number of the edition a statement revises, as 4 for `第4版補訂版`.
fn revised_number(label: &str) -> Option<u32> {
    REVISIONS
        .iter()
        .find_map(|revision| statement_number(label.strip_suffix(revision)?.trim_end()))
}

/// Whether a label names an edition after the first: added material, a number above one, a word
/// such as `新版`, or a numbered edition and its revision, as `第4版補訂版`.
#[must_use]
pub fn names_revision(label: &str) -> bool {
    let (statement, added) = edition_parts(label);
    !added.is_empty() || statement.is_some_and(revision_statement)
}

fn revision_statement(label: &str) -> bool {
    // A publication year qualifies a revision; it does not number it.
    let label = label
        .strip_suffix("年)")
        .and_then(|s| s.rsplit_once('('))
        .filter(|(_, year)| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
        .map_or(label, |(name, _)| name.trim_end());
    statement_number(label).is_some_and(|number| number > 1)
        || REVISIONS.contains(&label)
        || revised_number(label).is_some()
}

/// Whether two labels surely name different editions: statements that do, one statement with
/// added material on one side only, as `新装版` and `新装版 描き下ろし漫画追加収録`, or the first
/// edition as published and any edition with added material. Different material added to one
/// statement may still be one edition described twice, and material stated without a statement
/// may have been added to any edition but the first.
#[must_use]
pub fn distinct_editions(left: &str, right: &str) -> bool {
    let (left_statement, left_added) = edition_parts(left);
    let (right_statement, right_added) = edition_parts(right);
    let stated = match (left_statement, right_statement) {
        (Some(left), Some(right)) => {
            distinct_statements(left, right)
                || left_added.is_empty() != right_added.is_empty() && same_statement(left, right)
        }
        _ => false,
    };
    let earliest = |statement: Option<&str>, added: &str, other: &str| {
        added.is_empty()
            && !other.is_empty()
            && statement
                .is_some_and(|label| statement_number(label) == Some(1) || label == "改訂前")
    };
    stated
        || earliest(left_statement, left_added, right_added)
        || earliest(right_statement, right_added, left_added)
}

/// Whether two edition statements surely name different editions: two different numbers, a
/// revision of one numbered edition and another, as `第4版補訂版` and `第5版`, the first edition
/// and one after it, or an edition and its revision, as `第4版` and `第4版補訂版`. Two revisions
/// without numbers, such as `新版` and `改訂版`, may be one.
fn distinct_statements(left: &str, right: &str) -> bool {
    let first = statement_number(left);
    let second = statement_number(right);
    let numbered = |label: &str| statement_number(label).or_else(|| revised_number(label));
    let revises = |earlier: &str, later: &str| {
        later
            .strip_prefix(earlier)
            .is_some_and(|rest| revision_statement(rest.trim_start()))
    };
    matches!((numbered(left), numbered(right)), (Some(a), Some(b)) if a != b)
        || (first == Some(1) || left == "改訂前") && revision_statement(right)
        || (second == Some(1) || right == "改訂前") && revision_statement(left)
        || revises(left, right)
        || revises(right, left)
}

#[cfg(test)]
mod tests {
    use super::{distinct_editions, edition_number, edition_parts, names_revision, same_label};

    #[test]
    fn an_edition_numbered_zero_is_compared_as_written() {
        assert!(!same_label("第0版", "第00版"));
        assert!(!same_label("0th edition", "00th edition"));
        assert!(same_label("第2版", "第02版"));
        assert!(same_label("第２版", "第2版"));
    }

    #[test]
    fn a_revision_is_a_number_above_one_or_a_revision_word() {
        assert!(names_revision("第2版"));
        assert!(names_revision("第3版"));
        assert!(names_revision("新版"));
        assert!(!names_revision("第1版"));
        assert!(!names_revision("初版"));
    }

    #[test]
    fn an_english_statement_numbers_an_edition_as_a_japanese_one_does() {
        assert!(same_label("2nd edition", "第2版"));
        assert!(same_label("the second edition", "第2版"));
        assert!(names_revision("the 2nd edition"));
        assert!(!names_revision("first edition"));
        assert!(distinct_editions("first edition", "第2版"));
        assert!(!names_revision("2nd"));
        assert!(!names_revision("2nd edition revised"));
    }

    #[test]
    fn editions_differ_by_number_or_as_the_first_and_a_revision() {
        assert!(distinct_editions("第2版", "第3版"));
        assert!(distinct_editions("初版", "新版"));
        assert!(distinct_editions("改訂版", "第1版"));
        assert!(!distinct_editions("第2版", "第02版"));
        assert!(!distinct_editions("第2版", "新版"));
        assert!(!distinct_editions("新版", "改訂版"));
    }

    #[test]
    fn the_revision_of_a_numbered_edition_differs_from_every_other_edition() {
        assert!(names_revision("第4版補訂版"));
        assert!(distinct_editions("第4版補訂版", "第5版"));
        assert!(distinct_editions("第3版", "第4版増補改訂版"));
        assert!(distinct_editions("第4版補訂版", "第4版"));
        assert!(distinct_editions("初版", "第1版補訂版"));
        assert!(!distinct_editions("第4版補訂版", "第4版補訂版"));
    }

    #[test]
    fn added_material_follows_the_statement_and_keeps_its_number_and_year() {
        assert_eq!(
            edition_parts("新装版 描き下ろし漫画追加収録"),
            (Some("新装版"), "描き下ろし漫画追加収録")
        );
        assert_eq!(
            edition_parts("改訂版(2020年) あとがき追加収録 描き下ろし漫画追加収録"),
            (
                Some("改訂版(2020年)"),
                "あとがき追加収録 描き下ろし漫画追加収録"
            )
        );
        assert_eq!(
            edition_parts("描き下ろし漫画追加収録"),
            (None, "描き下ろし漫画追加収録")
        );
        assert_eq!(edition_parts("新装版"), (Some("新装版"), ""));
        assert_eq!(edition_number("第3版 あとがき追加収録"), Some(3));
        assert_eq!(edition_number("あとがき追加収録"), None);
        assert!(names_revision("改訂版(2020年) あとがき追加収録"));
    }

    #[test]
    fn a_label_is_the_same_only_with_the_same_statement_and_material() {
        assert!(same_label(
            "第2版 あとがき追加収録",
            "第02版 あとがき追加収録"
        ));
        assert!(same_label(
            "あとがき追加収録 描き下ろし漫画追加収録",
            "描き下ろし漫画追加収録 あとがき追加収録"
        ));
        assert!(!same_label("新装版 描き下ろし漫画追加収録", "新装版"));
        assert!(!same_label("第2版 あとがき追加収録", "第2版"));
        assert!(!same_label(
            "新装版 描き下ろし漫画追加収録",
            "描き下ろし漫画追加収録"
        ));
        assert!(!same_label(
            "あとがき追加収録",
            "あとがき追加収録 描き下ろし漫画追加収録"
        ));
    }

    #[test]
    fn the_same_statement_with_material_added_on_one_side_only_names_another_edition() {
        assert!(distinct_editions("新装版 描き下ろし漫画追加収録", "新装版"));
        assert!(distinct_editions("第2版", "第02版 あとがき追加収録"));
        assert!(distinct_editions("初版", "新装版 描き下ろし漫画追加収録"));
        assert!(distinct_editions(
            "第2版 あとがき追加収録",
            "第3版 あとがき追加収録"
        ));
        assert!(distinct_editions("第2版 あとがき追加収録", "第3版"));
        assert!(!distinct_editions(
            "新装版 描き下ろし漫画追加収録",
            "新装版 描き下ろし漫画追加収録"
        ));
        // One edition may be described with other material, and material without a statement
        // may belong to any edition after the first.
        assert!(!distinct_editions(
            "新装版 あとがき追加収録",
            "新装版 描き下ろし漫画追加収録"
        ));
        assert!(!distinct_editions(
            "初版 あとがき追加収録",
            "初版 描き下ろし漫画追加収録"
        ));
        assert!(!distinct_editions("描き下ろし漫画追加収録", "新装版"));
        assert!(!distinct_editions("第2版 あとがき追加収録", "新版"));
    }
}
