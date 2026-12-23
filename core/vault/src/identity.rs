//! Identity evidence: ISBNs, normalized titles and authors, and edition labels.

use std::borrow::Cow;

use unicode_normalization::UnicodeNormalization;

use crate::bibliography::{author_keys, supporting, tidy, tidy_title};
use crate::model::{AuthorRole, Edition, EditionIdentifier, IdentifierKind};

/// A label or other short text compared without width, case, or spacing differences.
pub(crate) fn normalized(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut space = false;
    for character in tidy(text).nfkc().flat_map(char::to_lowercase) {
        if character.is_whitespace() {
            space = true;
            continue;
        }
        if space && !result.is_empty() {
            result.push(' ');
        }
        result.push(character);
        space = false;
    }
    result
}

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
];

const BRACKETS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('【', '】'), ('〔', '〕')];

/// The entire token must name an edition, not a volume, subtitle or part of a word.
fn edition_word(word: &str) -> bool {
    edition_number(word).is_some() || EDITION_WORDS.contains(&word)
}

/// Brackets delimit a complete edition statement even without a space on either side of it.
fn split_edition(word: &str) -> (&str, Option<&str>) {
    if edition_word(word) {
        return ("", Some(word));
    }
    for (open, close) in BRACKETS {
        if let Some((label, rest)) = word.strip_prefix(open).and_then(|s| s.split_once(close))
            && edition_word(label)
        {
            return (rest, Some(label));
        }
        if let Some((rest, label)) = word.strip_suffix(close).and_then(|s| s.rsplit_once(open))
            && edition_word(label)
        {
            return (rest, Some(label));
        }
    }
    (word, None)
}

/// The key and the recorded edition must interpret exactly the same title fragments.
fn title_parts(tidied: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    tidied.split(' ').enumerate().map(|(index, word)| {
        split_edition(if index == 0 {
            word
        } else {
            word.trim_start_matches([':', '-'])
        })
    })
}

fn title_characters(text: &str) -> impl Iterator<Item = char> {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|character| {
            !matches!(character, '—' | '―' | '─' | '━') && !character.is_whitespace()
        })
}

/// An ASIN can accompany a listing with a brand and model around the title. This
/// affects candidate suggestions only, never the title key or the edition.
pub(crate) fn listing_words<'a>(
    text: &str,
    mut identifiers: impl Iterator<Item = &'a EditionIdentifier>,
) -> Option<String> {
    if !identifiers.any(|id| id.kind == IdentifierKind::AmazonAsin) {
        return None;
    }
    let mut words = String::with_capacity(text.len());
    for (word, _) in title_parts(&tidy_title(text)) {
        for ch in title_characters(word) {
            // A brand, a quoted title and a model number can touch. Keep the delimiters
            // as tokens: parentheses inside a title, e.g. (上), must still match literally.
            if "()[]{}【】〔〕「」『』〈〉《》“”‘’\"|/、,;:".contains(ch) {
                words.push(' ');
                words.push(ch);
                words.push(' ');
            } else {
                words.push(ch);
            }
        }
        words.push(' ');
    }
    Some(words)
}

/// The key a title names its book by: the title in the stored spelling without width, case, or
/// spaces, without subtitle separators or dashes, and without the words that only name an edition.
/// Stores and the National Diet Library space and split one title differently, and some write the
/// edition into it; every other word, such as a volume `(上)` or a sister book's `[発展編]`, still
/// tells books apart.
pub(crate) fn title_key(text: &str) -> String {
    let tidied = tidy_title(text);
    // Paired waves around a subtitle delimit it; an internal wave in a range is significant.
    let stem = tidied.strip_suffix(['～', '〜', '~']).and_then(|s| {
        let (main, subtitle) = s.rsplit_once(['～', '〜', '~'])?;
        (!main.trim().is_empty() && main.ends_with(' ') && !subtitle.is_empty())
            .then_some((main, subtitle))
    });
    let (main, subtitle) = stem.unwrap_or((&tidied, ""));
    title_parts(main)
        .chain(title_parts(subtitle))
        .flat_map(|(word, _)| title_characters(word))
        .collect()
}

/// The edition a title in the stored spelling names with a word of its own, such as the `第3版` a
/// store writes into the title.
pub(crate) fn title_edition(tidied: &str) -> Option<String> {
    title_parts(tidied)
        .find_map(|(_, label)| label)
        .map(str::to_owned)
}

/// Whether two author lists name the same writers, whatever the order, the spelling of each name,
/// or the roles written with them; people whose role only names help, such as `協力`, are left out.
pub(crate) fn same_authors(
    stored: (&[String], &[AuthorRole]),
    source: (&[String], &[AuthorRole]),
) -> bool {
    writer_keys(stored.0, stored.1) == writer_keys(source.0, source.1)
}

pub(crate) fn writer_keys(names: &[String], roles: &[AuthorRole]) -> Vec<String> {
    if roles.is_empty() {
        return author_keys(names);
    }
    author_keys(&writers(names, roles).cloned().collect::<Vec<_>>())
}

fn writers<'a>(names: &'a [String], roles: &'a [AuthorRole]) -> impl Iterator<Item = &'a String> {
    names.iter().filter(|name| {
        !roles
            .iter()
            .any(|role| role.name == **name && supporting(&role.role))
    })
}

/// A contributor excluded from author comparison cannot establish authorship on their own.
pub(crate) fn has_author(names: &[String], roles: &[AuthorRole]) -> bool {
    writers(names, roles).any(|name| !name.trim().is_empty())
}

/// Canonical ISBN-13s of the inputs without duplicates, or the first input that is not an ISBN.
pub(crate) fn canonical_isbns(values: &[String]) -> Result<Vec<String>, &str> {
    let mut isbns = Vec::with_capacity(values.len());
    for source in values {
        let isbn = isbn13(source).ok_or(source.as_str())?;
        if !isbns.contains(&isbn) {
            isbns.push(isbn);
        }
    }
    Ok(isbns)
}

/// The ISBNs are already canonical ISBN-13s without duplicates, as a stored edition holds them.
pub(crate) fn canonical(values: &[String]) -> bool {
    canonical_isbns(values).is_ok_and(|isbns| isbns == values)
}

/// ISBN symbols with hyphens and whitespace removed, upper-cased; `None` if not an ISBN shape.
fn isbn_symbols(text: &str) -> Option<([u8; 13], usize)> {
    let mut bytes = [0; 13];
    let mut size = 0;
    for symbol in text.chars().filter(|c| *c != '-' && !c.is_whitespace()) {
        if size == bytes.len() || !(symbol.is_ascii_digit() || matches!(symbol, 'X' | 'x')) {
            return None;
        }
        bytes[size] = symbol.to_ascii_uppercase() as u8;
        size += 1;
    }
    Some((bytes, size))
}

/// Checks an ISBN-10 and rewrites it in place as the first 12 digits of its ISBN-13.
fn widen_isbn10(bytes: &mut [u8; 13]) -> Option<()> {
    let (digits, check) = bytes[..10].split_at(9);
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let last = if check[0] == b'X' {
        10
    } else {
        u32::from(check[0] - b'0')
    };
    let sum = digits
        .iter()
        .zip((2..=10).rev())
        .map(|(digit, weight)| u32::from(digit - b'0') * weight)
        .sum::<u32>();
    if (sum + last) % 11 != 0 {
        return None;
    }
    bytes.copy_within(0..9, 3);
    bytes[..3].copy_from_slice(b"978");
    bytes[12] = b'0';
    Some(())
}

fn isbn13_check(digits: &[u8]) -> u8 {
    let sum = digits
        .iter()
        .zip([1u32, 3].into_iter().cycle())
        .map(|(digit, weight)| u32::from(digit - b'0') * weight)
        .sum::<u32>();
    b'0' + ((10 - sum % 10) % 10) as u8
}

pub(crate) fn isbn13(text: &str) -> Option<String> {
    let (mut bytes, size) = isbn_symbols(text)?;
    if size == 10 {
        widen_isbn10(&mut bytes)?;
    } else if size != 13
        || !bytes.iter().all(u8::is_ascii_digit)
        || !matches!(&bytes[..3], b"978" | b"979")
    {
        return None;
    }
    let check = isbn13_check(&bytes[..12]);
    if size == 13 && bytes[12] != check {
        return None;
    }
    bytes[12] = check;
    String::from_utf8(bytes.to_vec()).ok()
}

/// The check digit a GTIN takes after its other digits: weights 3 and 1 alternate from the right.
fn gtin_check(digits: &[u8]) -> u8 {
    let sum = digits
        .iter()
        .rev()
        .zip([3u32, 1].into_iter().cycle())
        .map(|(digit, weight)| u32::from(digit - b'0') * weight)
        .sum::<u32>();
    b'0' + ((10 - sum % 10) % 10) as u8
}

fn digits(value: &str, lengths: &[usize]) -> bool {
    lengths.contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// A legacy book code as printed: classification, title, and publisher, four digits, four to six,
/// and four, joined by hyphens.
fn legacy_book(value: &str) -> bool {
    let mut parts = value.split('-');
    let shape = [&[4][..], &[4, 5, 6], &[4]];
    shape
        .iter()
        .all(|lengths| parts.next().is_some_and(|part| digits(part, lengths)))
        && parts.next().is_none()
}

/// An EAN that names no edition: a store's own code starting with 2, or the second barcode of a
/// Japanese book, starting with 191 or 192, which carries only its classification and price.
fn names_no_edition(ean: &str) -> bool {
    ean.starts_with('2') || ean.len() == 13 && (ean.starts_with("191") || ean.starts_with("192"))
}

/// Whether the value is the canonical form of an identifier of its kind.
pub(crate) fn canonical_identifier(identifier: &EditionIdentifier) -> bool {
    let value = identifier.value.as_str();
    match identifier.kind {
        IdentifierKind::Ean => {
            let bytes = value.as_bytes();
            digits(value, &[8, 13])
                && !names_no_edition(value)
                && bytes
                    .split_last()
                    .is_some_and(|(check, rest)| *check == gtin_check(rest))
        }
        IdentifierKind::AmazonAsin => {
            value.len() == 10
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase())
        }
        IdentifierKind::Magazine => digits(value, &[5, 7]),
        IdentifierKind::LegacyBook => legacy_book(value),
    }
}

/// Whether each identifier is canonical and none repeats, as a stored edition holds them.
pub(crate) fn valid_identifiers(identifiers: &[EditionIdentifier]) -> bool {
    identifiers.iter().enumerate().all(|(index, identifier)| {
        canonical_identifier(identifier) && !identifiers[..index].contains(identifier)
    })
}

/// The canonical form of an identifier as a store or a person writes it: codes without hyphens
/// or spaces, an ASIN in upper case, a legacy book code trimmed; `None` if not of its kind.
fn normalize_identifier(identifier: &EditionIdentifier) -> Option<EditionIdentifier> {
    let value = match identifier.kind {
        IdentifierKind::Ean | IdentifierKind::Magazine => identifier
            .value
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .collect(),
        IdentifierKind::AmazonAsin => identifier.value.trim().to_ascii_uppercase(),
        IdentifierKind::LegacyBook => identifier.value.trim().to_owned(),
    };
    let normalized = EditionIdentifier {
        kind: identifier.kind,
        value,
    };
    canonical_identifier(&normalized).then_some(normalized)
}

/// Canonical identifiers of the inputs without duplicates, or the first input not of its kind.
pub(crate) fn normalize_identifiers(
    identifiers: &[EditionIdentifier],
) -> Result<Vec<EditionIdentifier>, &EditionIdentifier> {
    let mut normalized: Vec<EditionIdentifier> = Vec::with_capacity(identifiers.len());
    for source in identifiers {
        let identifier = normalize_identifier(source).ok_or(source)?;
        if !normalized.contains(&identifier) {
            normalized.push(identifier);
        }
    }
    Ok(normalized)
}

/// The key an identifier names an edition by, compared with ISBN-13s: an EAN as written, which is
/// the ISBN-13 itself when it starts with 978 or 979, and an ASIN that is an ISBN-10 as its
/// ISBN-13. Magazine and legacy book codes name no single edition.
pub(crate) fn identifier_key(identifier: &EditionIdentifier) -> Option<Cow<'_, str>> {
    match identifier.kind {
        IdentifierKind::Ean => Some(Cow::Borrowed(&identifier.value)),
        IdentifierKind::AmazonAsin => Some(
            isbn13(&identifier.value).map_or(Cow::Borrowed(identifier.value.as_str()), Cow::Owned),
        ),
        IdentifierKind::Magazine | IdentifierKind::LegacyBook => None,
    }
}

/// The keys of the ISBNs and identifiers that each name one edition.
pub(crate) fn identity_keys<'a>(
    isbns: &'a [String],
    identifiers: &'a [EditionIdentifier],
) -> impl Iterator<Item = Cow<'a, str>> {
    isbns
        .iter()
        .map(|isbn| Cow::Borrowed(isbn.as_str()))
        .chain(identifiers.iter().filter_map(identifier_key))
}

/// Only for validated identity keys: ISBN-10 has already been widened, and
/// every 13-digit key has a valid check digit, regardless of its source.
pub(crate) fn is_isbn_key(key: &str) -> bool {
    key.len() == 13 && (key.starts_with("978") || key.starts_with("979"))
}

/// The product's identifiers a written edition takes: those it lacks, without an EAN that only
/// repeats one of its ISBNs.
pub(crate) fn added_identifiers(
    source: &[EditionIdentifier],
    stored: &[EditionIdentifier],
    isbns: &[String],
) -> Vec<EditionIdentifier> {
    source
        .iter()
        .filter(|identifier| {
            !stored.contains(identifier)
                && !(identifier.kind == IdentifierKind::Ean && isbns.contains(&identifier.value))
        })
        .cloned()
        .collect()
}

impl Edition {
    /// The keys of the ISBNs and identifiers that name this edition.
    pub(crate) fn keys(&self) -> impl Iterator<Item = Cow<'_, str>> {
        identity_keys(&self.isbns, &self.identifiers)
    }

    /// Whether one of the ISBNs or identifiers that name this edition has the key.
    pub(crate) fn has_key(&self, key: &str) -> bool {
        self.keys().any(|known| known == key)
    }
}

/// The number an edition statement gives: `初版`, `第3版`, `改訂第3版`, `三版`, or in English
/// `2nd edition` or `the second edition`.
pub(crate) fn edition_number(label: &str) -> Option<u32> {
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
    if number.bytes().all(|digit| digit.is_ascii_digit()) {
        return number.parse().ok().filter(|n| *n > 0);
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

pub(crate) fn same_label(left: &str, right: &str) -> bool {
    // A Japanese listing may omit the language qualifier. Preserve every
    // other qualifier, including other languages and special editions.
    let number = |s: &str| edition_number(s.strip_suffix(" 日本語版").unwrap_or(s));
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
        .find_map(|revision| edition_number(label.strip_suffix(revision)?.trim_end()))
}

/// Whether a label names an edition after the first: a number above one, a word such as `新版`,
/// or a numbered edition and its revision, as `第4版補訂版`.
pub(crate) fn names_revision(label: &str) -> bool {
    // A publication year qualifies a revision; it does not number it.
    let label = label
        .strip_suffix("年)")
        .and_then(|s| s.rsplit_once('('))
        .filter(|(_, year)| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
        .map_or(label, |(name, _)| name.trim_end());
    label.ends_with("追加収録")
        || edition_number(label).is_some_and(|number| number > 1)
        || REVISIONS.contains(&label)
        || revised_number(label).is_some()
}

/// Whether two labels surely name different editions: two different numbers, a revision of one
/// numbered edition and another, as `第4版補訂版` and `第5版`, the first edition and one after
/// it, or an edition and its revision, as `第4版` and `第4版補訂版`. Two revisions without
/// numbers, such as `新版` and `改訂版`, may be one.
pub(crate) fn distinct_editions(left: &str, right: &str) -> bool {
    let first = edition_number(left);
    let second = edition_number(right);
    let numbered = |label: &str| edition_number(label).or_else(|| revised_number(label));
    let revises = |earlier: &str, later: &str| {
        later
            .strip_prefix(earlier)
            .is_some_and(|rest| names_revision(rest.trim_start()))
    };
    matches!((numbered(left), numbered(right)), (Some(a), Some(b)) if a != b)
        || (first == Some(1) || left == "改訂前") && names_revision(right)
        || (second == Some(1) || right == "改訂前") && names_revision(left)
        || revises(left, right)
        || revises(right, left)
}

#[cfg(test)]
mod tests {
    use super::{distinct_editions, isbn13, names_revision, normalized, same_label, title_key};

    #[test]
    fn a_label_keeps_one_space_between_its_words() {
        assert_eq!(normalized(" Ｓecond　  Edition "), "second edition");
    }

    #[test]
    fn a_title_key_drops_dashes_and_edition_words_but_keeps_other_words_ending_in_ban() {
        assert_eq!(title_key("―入門"), title_key("入門"));
        assert_eq!(title_key("現代の 出版"), "現代の出版");
        assert_eq!(title_key("現代の 第2版"), "現代の");
    }

    #[test]
    fn only_ten_or_thirteen_digit_isbns_with_a_book_prefix_are_isbns() {
        assert_eq!(isbn13("9780262033848").as_deref(), Some("9780262033848"));
        assert_eq!(isbn13("978026203384"), None);
        assert_eq!(isbn13("97802620338480"), None);
        // 977 is the ISSN prefix: the check digit fits, but the number names a periodical.
        assert_eq!(isbn13("9770000000003"), None);
        assert_eq!(
            isbn13("978X262033848"),
            None,
            "X stands only for a check digit of ten"
        );
    }

    #[test]
    fn an_edition_numbered_zero_is_compared_as_written() {
        assert!(!same_label("第0版", "第00版"));
        assert!(same_label("第2版", "第02版"));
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
}
