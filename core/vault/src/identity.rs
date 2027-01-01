//! Identity evidence: ISBNs, normalized titles and authors, and edition labels.

use std::borrow::Cow;

use crate::bibliography::{same_heading, tidy_title};
use crate::model::{Edition, EditionIdentifier, IdentifierKind};
use book_props_statement::{comparable, tidy};

/// The words that end the name of a collection a publisher files books under.
pub(crate) const COLLECTIONS: &[&str] = &[
    "文庫",
    "新書",
    "選書",
    "叢書",
    "双書",
    "ブックス",
    "ライブラリー",
    "ライブラリ",
];

/// A label or other short text compared without width, case, or spacing differences.
pub(crate) fn normalized(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut space = false;
    for character in comparable(&tidy(text)) {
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

/// The key and the recorded edition must interpret exactly the same title fragments.
fn title_parts(tidied: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    tidied.split(' ').enumerate().flat_map(|(index, word)| {
        book_props_statement::title_parts(if index == 0 {
            word
        } else {
            word.trim_start_matches([':', '-'])
        })
    })
}

fn title_characters(text: &str) -> impl Iterator<Item = char> {
    comparable(text).filter(|character| {
        !matches!(character, '—' | '―' | '─' | '━') && !character.is_whitespace()
    })
}

/// The name of an Amazon listing, which may put a brand and a model around the title: its words
/// run together as in a key, and where each begins or ends. This affects candidate suggestions
/// only, never the title key or the edition.
pub(crate) struct Listing {
    text: String,
    bounds: Vec<usize>,
}

impl Listing {
    pub(crate) fn of<'a>(
        title: &str,
        mut identifiers: impl Iterator<Item = &'a EditionIdentifier>,
    ) -> Option<Self> {
        if !identifiers.any(|id| id.kind == IdentifierKind::AmazonAsin) {
            return None;
        }
        let mut text = String::with_capacity(title.len());
        let mut bounds = vec![0];
        for (word, _) in title_parts(&tidy_title(title)) {
            for ch in title_characters(word) {
                // A brand, a quoted title and a model number can touch. Keep the delimiters
                // as words: parentheses inside a title, e.g. (上), must still match literally.
                let delimits = "()[]{}【】〔〕「」『』〈〉《》“”‘’\"|/、,;:".contains(ch);
                if delimits {
                    bounds.push(text.len());
                }
                text.push(ch);
                if delimits {
                    bounds.push(text.len());
                }
            }
            bounds.push(text.len());
        }
        bounds.dedup();
        Some(Self { text, bounds })
    }

    /// Whether some of the words in a row are the complete title of the key. This is only
    /// evidence for asking the user, never for identifying a book or changing an edition.
    pub(crate) fn contains(&self, key: &str) -> bool {
        // A volume or model number alone isn't an embedded book title.
        let Some(first) = key
            .chars()
            .next()
            .filter(|_| !key.chars().all(char::is_numeric))
        else {
            return false;
        };
        self.bounds.iter().enumerate().any(|(index, &start)| {
            self.text[start..].starts_with(first)
                && self.bounds[index + 1..]
                    .iter()
                    .any(|&end| same_heading(&self.text[start..end], key))
        })
    }
}

/// The key a title names its book by: the title in the stored spelling without width, case, or
/// spaces, without subtitle separators or dashes, with a hyphen after katakana as the long vowel
/// mark an earlier version stored for it, and without the words that only name an edition.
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

/// Whether identifiers of the kind name one edition, as an EAN or an ASIN does; magazine and
/// legacy book codes do not.
pub(crate) const fn names_edition(kind: IdentifierKind) -> bool {
    matches!(kind, IdentifierKind::Ean | IdentifierKind::AmazonAsin)
}

/// Whether stored work references are each a canonical EAN or ASIN and none repeats, as a stored
/// edition holds them. A reference may still name the edition's own key or the key of another
/// reference, as an older note wrote them; a write drops it.
pub(crate) fn valid_work_references(references: &[EditionIdentifier]) -> bool {
    references
        .iter()
        .all(|reference| names_edition(reference.kind))
        && valid_identifiers(references)
}

/// The work references an edition writes, in order: each whose key neither the edition's own
/// ISBNs and identifiers nor an earlier reference names. An ISBN-10 ASIN and the EAN of its
/// ISBN-13 name one key.
pub(crate) fn kept_references(
    isbns: &[String],
    identifiers: &[EditionIdentifier],
    references: impl IntoIterator<Item = EditionIdentifier>,
) -> Vec<EditionIdentifier> {
    let mut kept: Vec<EditionIdentifier> = Vec::new();
    for reference in references {
        let fresh = identifier_key(&reference).is_some_and(|key| {
            !identity_keys(isbns, identifiers).any(|own| own == key)
                && !kept
                    .iter()
                    .filter_map(identifier_key)
                    .any(|other| other == key)
        });
        if fresh {
            kept.push(reference);
        }
    }
    kept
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

#[cfg(test)]
mod tests {
    use super::{isbn13, normalized, title_key};

    #[test]
    fn a_label_keeps_one_space_between_its_words() {
        assert_eq!(normalized(" Ｓecond　  Edition "), "second edition");
    }

    #[test]
    fn a_title_key_drops_dashes_and_edition_words_but_keeps_other_words_ending_in_ban() {
        assert_eq!(title_key("―入門"), title_key("入門"));
        assert_eq!(title_key("現代の 出版"), "現代の出版");
        assert_eq!(title_key("現代の 第2版"), "現代の");
        assert_eq!(title_key("現代の 〜出版〜"), "現代の出版");
    }

    #[test]
    fn a_title_key_reads_a_hyphen_after_katakana_as_the_long_vowel_mark() {
        for (title, stored) in [
            (
                "ナヴィエ-ストークス方程式の数理",
                "ナヴィエーストークス方程式の数理",
            ),
            ("SERVAMP‐サーヴァンプ‐ 1", "SERVAMP‐サーヴァンプー 1"),
            ("SUG★R -シュガー- 1", "SUG★R -シュガーー 1"),
        ] {
            assert_eq!(title_key(title), title_key(stored));
        }
        assert_eq!(title_key("K-カウントダウン- 1"), "k-カウントダウンー1");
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
}
