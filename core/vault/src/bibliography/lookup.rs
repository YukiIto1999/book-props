//! Lookups a write leaves for the National Diet Library: what the write left in each field the
//! library's record may replace, and the revision once the record arrives. A field the user
//! changed after the write no longer holds what the write left, so the record does not replace it.

use serde::{Deserialize, Serialize};

use super::alternate::{self, Answer, Settled};
use super::title::{self, BookHeading};
use super::{Described, describe, roles};
use crate::model::{
    BibliographyRequest, BibliographyRevision, Book, Edition, EditionText, EditionWrite,
    EnrichmentPlan, LookupAnswer, NewBook, Predecessor, SeriesEntry,
};
use crate::text::date_key;
use book_props_statement::{Person, edition_label, edition_parts};

/// What a write left in one field the record may replace; no value when it left the field blank.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "field",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Written {
    Title(BookHeading),
    Authors {
        people: Vec<Person>,
    },
    Publisher {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    Label {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    Series {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    Issuers {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        value: Vec<String>,
    },
    PublishedMonth {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
}

/// One lookup a book waits for: the ISBN to look up, the edition it fills, and what was written.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lookup {
    isbn: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edition_id: Option<String>,
    written: Vec<Written>,
}

/// The lookups a stored record names; an unreadable record names none.
fn decode(text: &str) -> Vec<Lookup> {
    serde_json::from_str(text).unwrap_or_default()
}

/// An answer can speak for the book only while the same edition still holds that ISBN.
fn live_lookups(book: &Book) -> Vec<Lookup> {
    let mut lookups = book
        .pending_lookup
        .as_deref()
        .map(decode)
        .unwrap_or_default();
    lookups.retain(|lookup| {
        book.archived_at.is_none()
            && lookup
                .edition_id
                .as_deref()
                .and_then(|id| book.edition(id))
                .is_some_and(|edition| {
                    edition.archived_at.is_none() && edition.isbns.contains(&lookup.isbn)
                })
    });
    lookups
}

/// The edition a write leaves, and the stored edition it updates when it is not new.
pub(crate) struct WrittenEdition<'a> {
    pub(crate) edition: &'a EditionWrite,
    pub(crate) stored: Option<&'a Edition>,
}

fn series_of<'a>(series: &'a [SeriesEntry], isbn: &str) -> Option<&'a str> {
    series
        .iter()
        .find(|entry| entry.isbn == isbn)
        .map(|entry| entry.name.as_str())
}

fn blank(value: Option<&String>) -> bool {
    value.is_none_or(|value| value.trim().is_empty())
}

/// A field of an updated edition counts when the write filled it or left it blank.
fn updated(written: Option<&String>, stored: Option<&String>) -> Option<Option<String>> {
    match written {
        Some(value) => Some(Some(value.clone())),
        None if blank(stored) => Some(None),
        None => None,
    }
}

/// The fields of an edition the record may replace. The issuers and the month come after the
/// publisher, as they follow the publisher the record gives, and only with another field: they
/// alone are no reason to look the edition up.
fn edition_fields(isbn: &str, written: &WrittenEdition<'_>) -> Vec<Written> {
    let edition = written.edition;
    let series = series_of(&edition.series, isbn).map(str::to_owned);
    let Some(stored) = written.stored else {
        return vec![
            Written::Publisher {
                value: edition.publisher.clone(),
            },
            Written::Label {
                value: edition.label.clone(),
            },
            Written::Series { value: series },
            Written::Issuers {
                value: edition.issuers.clone(),
            },
            Written::PublishedMonth {
                value: edition.published_month.clone(),
            },
        ];
    };
    let publisher = updated(
        edition.publisher.as_ref(),
        stored.details.publisher.as_ref(),
    )
    .map(|value| Written::Publisher { value });
    let label = updated(edition.label.as_ref(), stored.label.as_ref())
        .map(|value| Written::Label { value });
    let series = series_of(&stored.series, isbn)
        .is_none()
        .then_some(Written::Series { value: series });
    let mut fields: Vec<Written> = [publisher, label, series].into_iter().flatten().collect();
    if fields.is_empty() {
        return fields;
    }
    if !edition.issuers.is_empty() || stored.details.issuers.is_empty() {
        fields.push(Written::Issuers {
            value: edition.issuers.clone(),
        });
    }
    if let Some(value) = updated(
        edition.published_month.as_ref(),
        stored.details.published_month.as_ref(),
    ) {
        fields.push(Written::PublishedMonth { value });
    }
    fields
}

/// The lookups a book waits for after a write: those it waited for before, with this write's
/// lookup in place of an earlier one for the same ISBN and edition. `None` when nothing the write
/// left may be replaced.
pub(crate) fn pending_lookup(
    target: Option<&Book>,
    isbn: &str,
    new_book: Option<(&NewBook, Vec<Person>)>,
    edition: Option<&WrittenEdition<'_>>,
) -> Option<String> {
    let mut written = Vec::new();
    if let Some((book, people)) = new_book {
        written.push(Written::Title(BookHeading {
            title: book.title.clone(),
            volume: book.volume.clone(),
            part_title: book.part_title.clone(),
        }));
        written.push(Written::Authors { people });
    }
    if let Some(edition) = edition {
        written.extend(edition_fields(isbn, edition));
    }
    if written.is_empty() {
        return None;
    }
    let edition_id = edition.map(|edition| edition.edition.id.clone());
    let mut lookups = target.map(live_lookups).unwrap_or_default();
    lookups.retain(|lookup| lookup.isbn != isbn || lookup.edition_id != edition_id);
    lookups.push(Lookup {
        isbn: isbn.to_owned(),
        edition_id,
        written,
    });
    serde_json::to_string(&lookups).ok()
}

fn edition_text<'r>(revision: &'r mut BibliographyRevision, id: &str) -> &'r mut EditionText {
    let index = match revision.editions.iter().position(|text| text.id == id) {
        Some(index) => index,
        None => {
            revision.editions.push(EditionText {
                id: id.to_owned(),
                ..EditionText::default()
            });
            revision.editions.len() - 1
        }
    };
    &mut revision.editions[index]
}

/// A lookup may replace a statement it wrote; a review only fills a missing one.
pub(super) enum Statement {
    Replace,
    Fill,
}

/// The catalogue describes the edition, but may omit works added to this particular product.
pub(super) fn revised_label(
    current: Option<&str>,
    found: &str,
    policy: Statement,
) -> Option<String> {
    let (stored, material) = edition_parts(current.unwrap_or_default());
    let (record, added) = edition_parts(found);
    let statement = match policy {
        Statement::Replace => record.or(stored),
        Statement::Fill => stored.or(record),
    };
    let supplement = if material.is_empty() { added } else { material };
    if statement == stored && supplement == material {
        return None;
    }
    edition_label(statement, supplement)
}

fn unchanged(current: Option<&str>, written: Option<&str>) -> bool {
    current.filter(|value| !value.trim().is_empty()) == written
}

/// The value to write when the field still holds what was written and the record says otherwise.
fn replacement(
    current: Option<&str>,
    written: Option<&str>,
    found: Option<&str>,
) -> Option<String> {
    found
        .filter(|&value| Some(value) != current && unchanged(current, written))
        .map(str::to_owned)
}

/// The title the write left, with the volume and part a record of the same book adds to it.
fn revise_title(
    book: &Book,
    field: &Written,
    found: &Described,
    revision: &mut BibliographyRevision,
) {
    if let Written::Title(written) = field
        && book.title == written.title
        && !found.title.is_empty()
    {
        let prior = revision.title.take();
        title::reconcile(
            book,
            written,
            prior.as_deref().unwrap_or(&written.title),
            Some(found),
            revision,
        );
    }
}

/// The authors of a book the write left without any, as a record of the same book names them.
fn revise_authors(
    book: &Book,
    field: &Written,
    found: &Described,
    revision: &mut BibliographyRevision,
) {
    if let Written::Authors { people } = field
        && people.is_empty()
        && book.authors.is_empty()
        && revision.authors.is_none()
        && !found.people.is_empty()
    {
        revision.authors = Some(
            found
                .people
                .iter()
                .map(|person| person.name.clone())
                .collect(),
        );
        revision.author_roles = Some(roles(&found.people));
    }
}

fn revise_edition(
    edition: &Edition,
    isbn: &str,
    field: &Written,
    found: &Described,
    revision: &mut BibliographyRevision,
) {
    match field {
        Written::Publisher { value } => {
            let current = edition.details.publisher.as_deref();
            if let Some(publisher) =
                replacement(current, value.as_deref(), found.publisher.as_deref())
            {
                edition_text(revision, &edition.id).publisher = Some(publisher);
            }
        }
        Written::Label { value } => {
            let current = edition.label.as_deref();
            if let Some(record) = found.label.as_deref()
                && unchanged(current, value.as_deref())
                && let Some(label) = revised_label(current, record, Statement::Replace)
            {
                edition_text(revision, &edition.id).label = Some(label);
            }
        }
        Written::Series { value } => {
            let current = series_of(&edition.series, isbn);
            if let Some(name) = replacement(current, value.as_deref(), found.series.as_deref()) {
                let mut series: Vec<SeriesEntry> = edition
                    .series
                    .iter()
                    .filter(|entry| entry.isbn != isbn)
                    .cloned()
                    .collect();
                series.push(SeriesEntry {
                    isbn: isbn.to_owned(),
                    name,
                });
                edition_text(revision, &edition.id).series = Some(series);
            }
        }
        Written::Issuers { value } => {
            let current = &edition.details.issuers;
            let publisher = revision
                .editions
                .iter()
                .find(|text| text.id == edition.id)
                .and_then(|text| text.publisher.as_deref())
                .or(edition.details.publisher.as_deref())
                .map(str::trim);
            if current == value
                && !found.issuers.is_empty()
                && found.issuers != *current
                && publisher.is_some()
                && publisher == found.publisher.as_deref()
            {
                edition_text(revision, &edition.id).issuers = Some(found.issuers.clone());
            }
        }
        Written::PublishedMonth { value } => {
            let dated = edition
                .details
                .published_on
                .as_deref()
                .and_then(date_key)
                .is_some();
            if !dated
                && let Some(month) = replacement(
                    edition.details.published_month.as_deref(),
                    value.as_deref(),
                    found.published_month.as_deref(),
                )
            {
                edition_text(revision, &edition.id).published_month = Some(month);
            }
        }
        _ => {}
    }
}

/// Only attach a direct citation to the live ISBN that supplied it. Never replace an existing
/// link on a background pass, or silently split formats the owner keeps in the same edition.
pub(super) fn add_predecessors<'a>(
    book: &Book,
    answers: impl IntoIterator<Item = &'a LookupAnswer>,
    revision: &mut BibliographyRevision,
) {
    if book.archived_at.is_some() {
        return;
    }
    for answer in answers {
        let Some(previous) = &answer.previous_isbn else {
            continue;
        };
        let Some(edition) = book
            .editions
            .iter()
            .find(|edition| edition.archived_at.is_none() && edition.isbns.contains(&answer.isbn))
        else {
            continue;
        };
        if edition.has_key(previous)
            || crate::identity::isbn13(previous).as_ref() != Some(previous)
            || edition
                .predecessors
                .iter()
                .any(|link| link.isbn == answer.isbn)
        {
            continue;
        }
        let links = edition_text(revision, &edition.id)
            .predecessors
            .get_or_insert_with(|| edition.predecessors.clone());
        links.push(Predecessor {
            isbn: answer.isbn.clone(),
            previous: previous.clone(),
        });
    }
}

/// What finishing the lookups of a book leads to: the ISBNs still to fetch, or the revision that
/// replaces each field still holding what its write left with the library's record, gives a book
/// without an NDC number the first one a record states, and removes the record of the lookups.
/// The title the write left keeps its spelling and gains only the volume and part it lacks, and
/// the record names the authors only when the write left none; the record's spelling of each
/// looked-up ISBN is kept beside its edition where it differs from the book's. The record's
/// issuers go only beside the publisher they were read with, and its month never to an edition
/// with a day of publication. An ISBN the library has no record for leaves its fields as written.
/// A record that names another volume or part than the book, once the other records have added
/// theirs, gives nothing: the first such record is reported as the conflict, and the ISBN keeps
/// no spelling of the book.
#[must_use]
pub fn plan_enrichment(request: &BibliographyRequest) -> EnrichmentPlan {
    let book = &request.book;
    if book.pending_lookup.is_none() || book.moving() {
        return EnrichmentPlan::None;
    }
    let lookups = live_lookups(book);
    let mut missing: Vec<String> = Vec::new();
    for lookup in &lookups {
        let answered = request
            .answers
            .iter()
            .any(|answer| answer.isbn == lookup.isbn);
        if !answered && !missing.contains(&lookup.isbn) {
            missing.push(lookup.isbn.clone());
        }
    }
    if !missing.is_empty() {
        return EnrichmentPlan::Lookup { isbns: missing };
    }
    let mut revision = BibliographyRevision {
        ends_lookups: true,
        ..BibliographyRevision::default()
    };
    let records: Vec<(&Lookup, Described)> = lookups
        .iter()
        .filter_map(|lookup| {
            let answer = request
                .answers
                .iter()
                .find(|answer| answer.isbn == lookup.isbn)?;
            Some((lookup, describe(answer.record.as_ref()?)))
        })
        .collect();
    for (lookup, found) in &records {
        if !BookHeading::new(book, &revision).contradicted_by(found) {
            for field in &lookup.written {
                revise_title(book, field, found, &mut revision);
            }
        }
    }
    let heading = BookHeading::new(book, &revision);
    let (spoken, contradicting): (Vec<_>, Vec<_>) = records
        .into_iter()
        .partition(|(_, found)| !heading.contradicted_by(found));
    revision.title_conflict = contradicting
        .first()
        .map(|(_, found)| title::conflict(found));
    for (lookup, found) in &spoken {
        let edition = lookup.edition_id.as_deref().and_then(|id| book.edition(id));
        for field in &lookup.written {
            revise_authors(book, field, found, &mut revision);
            if let Some(edition) = edition {
                revise_edition(edition, &lookup.isbn, field, found, &mut revision);
            }
        }
        if revision.classification.is_none() && book.unclassified() {
            revision.classification.clone_from(&found.classification);
        }
    }
    let settled = Settled::new(book, &revision);
    for edition in book
        .editions
        .iter()
        .filter(|edition| edition.archived_at.is_none())
    {
        let of_edition = |lookup: &Lookup, isbn: &str| {
            lookup.isbn == isbn && lookup.edition_id.as_deref() == Some(edition.id.as_str())
        };
        let answer = |isbn: &str| {
            if let Some((_, found)) = spoken.iter().find(|(lookup, _)| of_edition(lookup, isbn)) {
                Answer::Speaks(found)
            } else if contradicting
                .iter()
                .any(|(lookup, _)| of_edition(lookup, isbn))
            {
                Answer::Contradicts
            } else {
                Answer::Silent
            }
        };
        if let Some(alternates) = alternate::revised(edition, answer, &settled) {
            edition_text(&mut revision, &edition.id).alternates = Some(alternates);
        }
    }
    let current = request.answers.iter().filter(|answer| {
        lookups.iter().any(|lookup| lookup.isbn == answer.isbn)
            && !contradicting
                .iter()
                .any(|(lookup, _)| lookup.isbn == answer.isbn)
    });
    add_predecessors(book, current, &mut revision);
    EnrichmentPlan::Write {
        revision: Box::new(revision),
    }
}
