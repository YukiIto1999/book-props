//! Dates and edition statements, compared one edition at a time.
use super::differ;
use super::text::{
    SEPARATORS, folded, key, label_year, ordinal, same_statement, season, split_statement,
};
use crate::model::Edition;
use book_props_statement::{
    distinct_editions, edition_parts, names_revision, same_label, special_edition, with_extra,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum When {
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
    pub(super) const fn points(self) -> i32 {
        match self {
            Self::Unknown | Self::Far | Self::Apart | Self::Near => 0,
            Self::Adjacent | Self::Year => 1,
            Self::Month => 2,
            Self::Day => 3,
        }
    }

    /// The dates rule the edition out.
    pub(super) const fn conflict(self) -> bool {
        matches!(self, Self::Far)
    }

    /// The dates set the books apart.
    pub(super) const fn distant(self) -> bool {
        matches!(self, Self::Far | Self::Apart)
    }

    /// The dates agree to the year or closer.
    pub(super) const fn dated(self) -> bool {
        matches!(self, Self::Year | Self::Month | Self::Day)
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

/// Month index for either `YYYY-MM` or `YYYY-MM-DD`.
fn months(date: &str) -> Option<i32> {
    Some(year(date)? * 12 + date.get(5..7)?.parse::<i32>().ok()?)
}

/// How the product's date agrees with the edition's date, or with the year of its label.
pub(super) fn when(date: Option<&str>, edition: &Edition) -> When {
    let Some(date) = date else {
        return When::Unknown;
    };
    let edition_year = || {
        edition
            .label
            .as_deref()
            .map(folded)
            .and_then(|label| label_year(&label))
    };
    if let Some(stored) = edition.details.publication_date() {
        return if stored == date && date.len() == 10 {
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
                // A catalogue month must not erase agreement with the year
                // explicitly stated on this edition. It is not a month match.
                Some(_)
                    if edition.details.published_month.is_some()
                        && year(date) == year(&stored)
                        && edition_year() == year(date) =>
                {
                    When::Year
                }
                Some(apart) if apart < 24 => When::Apart,
                Some(_) => When::Far,
            }
        };
    }
    edition_year()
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

/// Whether two edition labels state one edition, by its number, its year or its words.
pub(super) fn labels_agree(product: &str, stored: &str) -> bool {
    same_statement(product, stored) || same_label(product, stored)
}

/// Whether one side states an edition after the first, as `第2版` or `新装版`, that the other does
/// not state. A label that only tells the format, as `文庫`, states none.
pub(super) fn later_edition(product: Option<&str>, stored: Option<&str>) -> bool {
    let later = |label: Option<&str>| {
        label.is_some_and(|label| {
            names_revision(label)
                || label.split_whitespace().any(|word| {
                    split_statement(word)
                        .1
                        .is_some_and(|stated| ordinal(stated) != Some(1))
                })
        })
    };
    (later(product) || later(stored))
        && !product
            .zip(stored)
            .is_some_and(|(product, stored)| labels_agree(product, stored))
}

/// Whether two edition labels name different editions: different languages, numbers or years,
/// the first edition and a revision, or material added to one of them. The language, number and
/// year come from the statement, before the material added to it.
pub(super) fn labels_conflict(product: Option<&str>, stored: Option<&str>) -> bool {
    let product_statement = product.and_then(|label| edition_parts(label).0);
    let stored_statement = stored.and_then(|label| edition_parts(label).0);
    let missing_extra = |one: Option<&str>, other: Option<&str>| {
        one.is_some_and(with_extra) && !other.is_some_and(special_edition)
    };
    if missing_extra(product_statement, stored_statement)
        || missing_extra(stored_statement, product_statement)
        || foreign_language(product_statement) != foreign_language(stored_statement)
    {
        return true;
    }
    let (Some(product), Some(stored)) = (product, stored) else {
        return false;
    };
    distinct_editions(product, stored)
        || product_statement
            .zip(stored_statement)
            .is_some_and(|(product, stored)| {
                differ(ordinal(product), ordinal(stored))
                    || differ(label_year(product), label_year(stored))
                    || differ(season(product), season(stored))
            })
}
