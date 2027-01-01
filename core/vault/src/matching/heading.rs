//! The headings a work is written under, and whether a product gives one of them.
use super::credits::same_writers;
use super::names::{Name, names};
use crate::bibliography::{before_known_series, credited, heading_key, same_heading, split_volume};
use crate::identity::Listing;
use crate::model::{AuthorRole, Book, Edition, Product};
use std::borrow::Cow;

/// In an ISBD heading the parallel title ends before the subtitle.
/// A trailing volume belongs to both titles. Keep any other distinguishing
/// digits (versions, dates, etc.) unless the main title already states them.
pub(super) fn main_heading(title: &str) -> Cow<'_, str> {
    let Some((main, rest)) = title.split_once(" = ") else {
        return title.into();
    };
    let (parallel, subtitle) = rest.split_at(rest.find(" : ").unwrap_or(rest.len()));
    if main.is_ascii()
        || !parallel.is_ascii()
        || !parallel.bytes().any(|b| b.is_ascii_alphabetic())
        || parallel.contains('=')
        || crate::identity::title_edition(parallel).is_some()
    {
        return title.into();
    }
    let (translation, volume) = parallel
        .rsplit_once(' ')
        .filter(|(_, last)| {
            let digits = last
                .split_at_checked(4)
                .filter(|(prefix, _)| prefix.eq_ignore_ascii_case("vol."))
                .map_or(*last, |(_, number)| number);
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
        })
        .map_or((parallel, ""), |(name, _)| (name, &parallel[name.len()..]));
    let numbers = |c: char| !c.is_ascii_digit();
    if translation
        .split(numbers)
        .any(|n| !n.is_empty() && !main.split(numbers).any(|m| m == n))
    {
        return title.into();
    }
    if volume.is_empty() && subtitle.is_empty() {
        main.into()
    } else {
        format!("{main}{volume}{subtitle}").into()
    }
}

/// One way the work is written. An alternative belongs to a single live ISBN:
/// never borrow the heading of one record and the writers of another.
#[derive(Clone, Copy)]
pub(super) struct Spelling<'a> {
    pub(super) title: &'a str,
    pub(super) volume: Option<&'a str>,
    pub(super) part: Option<&'a str>,
    pub(super) authors: &'a [String],
    pub(super) roles: &'a [AuthorRole],
    pub(super) source: Option<&'a Edition>,
}

impl<'a> Spelling<'a> {
    pub(super) fn primary(book: &'a Book) -> Self {
        Self {
            title: &book.title,
            volume: book.volume.as_deref(),
            part: book.part_title.as_deref(),
            authors: &book.authors,
            roles: &book.author_roles,
            source: None,
        }
    }

    pub(super) fn key(self) -> String {
        heading_key(&main_heading(self.title), self.volume, self.part)
    }

    /// The spelling under the title and the part that [`crate::bibliography::volume_apart`]
    /// reads.
    pub(super) fn apart(self, (title, part): &'a (String, Option<&'a str>)) -> Self {
        Self {
            title,
            part: *part,
            ..self
        }
    }

    pub(super) fn people(self) -> Vec<Name> {
        names(&credited(self.authors, self.roles))
    }

    pub(super) fn names(self, title: &str, people: &[Name]) -> bool {
        same_heading(&self.key(), title) && same_writers(&self.people(), people)
    }
}

pub(super) fn alternatives(book: &Book) -> impl Iterator<Item = Spelling<'_>> {
    let main = Spelling::primary(book);
    book.editions
        .iter()
        .filter(|e| e.archived_at.is_none())
        .flat_map(move |edition| {
            edition
                .alternates
                .iter()
                .filter(|a| edition.isbns.contains(&a.isbn))
                .flat_map(move |a| {
                    let base = Spelling {
                        source: Some(edition),
                        ..main
                    };
                    let heading = Spelling {
                        title: a.title.as_deref().unwrap_or(main.title),
                        volume: main.volume.or(a.volume.as_deref()),
                        part: main.part.or(a.part_title.as_deref()),
                        ..base
                    };
                    let bylined = |spelling| Spelling {
                        authors: &a.authors,
                        roles: &a.author_roles,
                        ..spelling
                    };
                    // A store may use the local title and the library's byline, or vice versa.
                    [
                        a.title.is_some().then_some(heading),
                        (!a.authors.is_empty()).then(|| bylined(base)),
                        (a.title.is_some() && !a.authors.is_empty()).then(|| bylined(heading)),
                    ]
                    .into_iter()
                    .flatten()
                })
        })
}

pub(super) fn stored_key(book: &Book) -> String {
    Spelling::primary(book).key()
}

pub(super) fn product_key(product: &Product) -> String {
    heading_key(
        &main_heading(&product.title),
        product.volume.as_deref(),
        product.part_title.as_deref(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TitleMatch {
    Complete,
    OmittedPart,
}

/// Only this candidate's active editions can explain a series appended to a store title.
pub(super) fn same_title(
    book: &Book,
    product: &Product,
    key: &str,
    stored: &str,
) -> Option<TitleMatch> {
    if same_heading(stored, key) {
        return Some(TitleMatch::Complete);
    }
    // Dropping a catalogue-only part must still leave the same volume.
    let without_part = book
        .volume
        .as_deref()
        .filter(|_| book.part_title.is_some())
        .map(|volume| heading_key(&main_heading(&book.title), Some(volume), None));
    let omits_part = |other: &str| {
        without_part
            .as_deref()
            .is_some_and(|own| same_heading(own, other))
    };
    if product.part_title.is_none() && omits_part(key) {
        return Some(TitleMatch::OmittedPart);
    }
    // A series at the end of the listing leaves the beginning of its title alone.
    if stored.chars().next() != key.chars().next() {
        return None;
    }
    book.editions
        .iter()
        .filter(|edition| edition.archived_at.is_none())
        .flat_map(|edition| &edition.series)
        .filter_map(|series| before_known_series(&product.title, &series.name))
        .find_map(|title| {
            // Normalization may have read the series itself as a part or
            // its code as a volume. Do not put it back into the heading.
            let suffix = &product.title[title.len()..];
            let volume = product
                .volume
                .as_deref()
                .filter(|&v| !suffix.contains(v) || title.contains(v));
            let part = product.part_title.as_deref().filter(|&p| title.contains(p));
            let stripped = heading_key(&main_heading(title), volume, part);
            if same_heading(&stripped, stored) {
                Some(TitleMatch::Complete)
            } else if part.is_none() && omits_part(&stripped) {
                Some(TitleMatch::OmittedPart)
            } else {
                None
            }
        })
}

/// Whether two keys name different volumes under one title.
pub(super) fn contradictory_volume(stored: &str, title: &str) -> bool {
    stored.chars().next() == title.chars().next()
        && matches!(
            (split_volume(stored), split_volume(title)),
            (Some((a, x)), Some((b, y))) if a == b && x != y
        )
}

pub(super) fn listing_of(book: &Book) -> Option<Listing> {
    Listing::of(
        &book.title,
        book.editions
            .iter()
            .filter(|e| e.archived_at.is_none())
            .flat_map(|e| &e.identifiers),
    )
}
