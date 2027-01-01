//! The spelling the National Diet Library's record of each live ISBN gives a book where it differs
//! from the stored text. The stored title and authors stay as the user keeps them; the record's
//! spelling is kept beside them, per ISBN, so that a listing written that way still matches.

use super::title::{BookHeading, conflicts, record_heading};
use super::volume::{Heading, heading_key, same_heading};
use super::{Described, roles, with_roles};
use crate::model::{Alternate, BibliographyRevision, Book, Edition};
use book_props_statement::{Person, name_key};

/// The text a book has once a revision is written.
pub(super) struct Settled {
    pub(super) heading: BookHeading,
    people: Vec<Person>,
}

impl Settled {
    pub(super) fn new(book: &Book, revision: &BibliographyRevision) -> Self {
        let people = revision.authors.as_ref().map_or_else(
            || with_roles(&book.authors, &book.author_roles),
            |authors| {
                with_roles(
                    authors,
                    revision.author_roles.as_deref().unwrap_or_default(),
                )
            },
        );
        Self {
            heading: BookHeading::new(book, revision),
            people,
        }
    }
}

/// What the library says of one ISBN: nothing, a record of the book, or a record of another
/// volume or part, which speaks for none of the book's text.
#[derive(Clone, Copy)]
pub(super) enum Answer<'d> {
    Silent,
    Speaks(&'d Described),
    Contradicts,
}

fn key(heading: &Heading) -> String {
    heading_key(
        &heading.title,
        heading.volume.as_deref(),
        heading.part_title.as_deref(),
    )
}

/// The people of an author list as compared: each name's key with its role, in any order.
fn group(people: &[Person]) -> Vec<(String, Option<&str>)> {
    let mut keys: Vec<(String, Option<&str>)> = people
        .iter()
        .map(|person| (name_key(&person.name), person.role.as_deref()))
        .collect();
    keys.sort_unstable();
    keys
}

fn says_anything(alternate: Alternate) -> Option<Alternate> {
    (alternate.title.is_some() || !alternate.authors.is_empty()).then_some(alternate)
}

/// How a record writes the book where it differs from the settled text. No title when the record
/// names another volume or part; a volume or part only when it differs from the book's.
fn fresh(isbn: &str, record: &Described, settled: &Settled) -> Option<Alternate> {
    let mut alternate = Alternate {
        isbn: isbn.to_owned(),
        ..Alternate::default()
    };
    let stored = settled.heading.of(Some(record));
    if let Some(heading) = record_heading(&stored, record)
        && !same_heading(&key(&heading), &key(&stored))
    {
        alternate.volume = heading
            .volume
            .filter(|value| Some(value) != stored.volume.as_ref());
        alternate.part_title = heading
            .part_title
            .filter(|value| Some(value) != stored.part_title.as_ref());
        alternate.title = Some(heading.title);
    }
    if !record.people.is_empty() && group(&record.people) != group(&settled.people) {
        alternate.authors = record
            .people
            .iter()
            .map(|person| person.name.clone())
            .collect();
        alternate.author_roles = roles(&record.people);
    }
    says_anything(alternate)
}

/// A spelling kept from an earlier record, without what the settled text now says the same way.
/// A spelling whose title names another volume or part than the book now does came from another
/// book's record, authors and all, and goes whole.
fn kept(alternate: &Alternate, settled: &Settled) -> Option<Alternate> {
    let mut remaining = alternate.clone();
    let stored = settled.heading.of(None);
    if let Some(title) = &alternate.title {
        let own = Heading::new(title.clone(), alternate.volume.as_deref(), None);
        if conflicts(
            &stored,
            own.volume.as_deref(),
            alternate.part_title.as_deref(),
        ) {
            return None;
        }
        let heading = Heading::new(
            title.clone(),
            alternate.volume.as_deref().or(stored.volume.as_deref()),
            alternate
                .part_title
                .as_deref()
                .or(stored.part_title.as_deref()),
        );
        if same_heading(&key(&heading), &key(&stored)) {
            remaining.title = None;
            remaining.volume = None;
            remaining.part_title = None;
        }
    }
    let people = with_roles(&alternate.authors, &alternate.author_roles);
    if group(&people) == group(&settled.people) {
        remaining.authors.clear();
        remaining.author_roles.clear();
    }
    says_anything(remaining)
}

/// The spellings of a live edition once a revision is written: for each of its ISBNs, the one
/// its record gives now, or the one kept from before when no record came. An ISBN the edition no
/// longer holds, or whose record describes another volume or part, keeps none. `None` when they
/// stay as stored.
pub(super) fn revised<'d>(
    edition: &Edition,
    answer: impl Fn(&str) -> Answer<'d>,
    settled: &Settled,
) -> Option<Vec<Alternate>> {
    let alternates: Vec<Alternate> = edition
        .isbns
        .iter()
        .filter_map(|isbn| match answer(isbn) {
            Answer::Speaks(found) => fresh(isbn, found, settled),
            Answer::Contradicts => None,
            Answer::Silent => edition
                .alternates
                .iter()
                .find(|alternate| alternate.isbn == *isbn)
                .and_then(|alternate| kept(alternate, settled)),
        })
        .collect();
    (alternates != edition.alternates).then_some(alternates)
}
