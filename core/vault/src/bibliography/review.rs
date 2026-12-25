//! Proposals to bring a stored book's text into the stored spelling, for the user to review: the
//! normalisation every new record gets, and, when fetched, the National Diet Library's record.

use std::collections::{HashMap, HashSet};

use super::alternate::{self, Answer, Settled};
use super::lookup::{Statement, add_predecessors, revised_label};
use super::series::without_series;
use super::title::{self, BookHeading};
use super::{Described, describe, names, present, roles, tidy_title, with_roles};
use crate::model::{
    BibliographyRequest, BibliographyRevision, Book, Edition, EditionText, Person, SeriesEntry,
};
use crate::text::date_key;

/// The people a stored author list names in the stored spelling. A role kept beside the list
/// stays with its name; a role written into an entry is split off it.
fn normalized_people(book: &Book) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    for person in with_roles(&book.authors, &book.author_roles) {
        let kept = person.role;
        for parsed in names::people(&[person.name]) {
            let key = names::name_key(&parsed.name);
            if people
                .iter()
                .any(|known| names::name_key(&known.name) == key)
            {
                continue;
            }
            let role = kept.clone().or(parsed.role);
            people.push(Person {
                name: parsed.name,
                role,
            });
        }
    }
    people
}

/// The editions in the order their records speak for the book: unarchived ones first.
fn speaking_order(book: &Book) -> impl Iterator<Item = &Edition> {
    let active = book
        .editions
        .iter()
        .filter(|edition| edition.archived_at.is_none());
    let archived = book
        .editions
        .iter()
        .filter(|edition| edition.archived_at.is_some());
    active.chain(archived)
}

/// The records of the ISBNs a book holds, in the order they speak for it.
fn spoken<'b, 'r>(
    book: &'b Book,
    records: &'r HashMap<&str, Described>,
) -> impl Iterator<Item = (&'b str, &'r Described)> {
    speaking_order(book)
        .flat_map(|edition| &edition.isbns)
        .filter_map(|isbn| Some((isbn.as_str(), records.get(isbn.as_str())?)))
}

fn first_record<'d>(
    edition: &Edition,
    records: &'d HashMap<&str, Described>,
) -> Option<&'d Described> {
    edition
        .isbns
        .iter()
        .find_map(|isbn| records.get(isbn.as_str()))
}

fn revised_series(edition: &Edition, records: &HashMap<&str, Described>) -> Vec<SeriesEntry> {
    edition
        .isbns
        .iter()
        .filter_map(|isbn| {
            let stated = records
                .get(isbn.as_str())
                .and_then(|found| found.series.clone());
            let kept = edition
                .series
                .iter()
                .find(|entry| entry.isbn == *isbn)
                .and_then(|entry| present(Some(&entry.name)));
            stated.or(kept).map(|name| SeriesEntry {
                isbn: isbn.clone(),
                name,
            })
        })
        .collect()
}

/// The text of an edition in the stored spelling. The record spellings of its ISBNs change only
/// while the book and the edition are live, which `settled` says of the book.
fn revised_edition(
    edition: &Edition,
    records: &HashMap<&str, Described>,
    contradicting: &HashSet<&str>,
    settled: Option<&Settled>,
) -> Option<EditionText> {
    let found = first_record(edition, records);
    let current_publisher = present(edition.details.publisher.as_deref());
    let publisher = found
        .and_then(|found| found.publisher.clone())
        .or_else(|| current_publisher.clone());
    let current_label = present(edition.label.as_deref());
    let label = found
        .and_then(|found| found.label.as_deref())
        .and_then(|record| revised_label(current_label.as_deref(), record, Statement::Fill))
        .or(current_label);
    let series = revised_series(edition, records);
    let issuers = found
        .filter(|found| found.publisher.is_some() && !found.issuers.is_empty())
        .map(|found| &found.issuers)
        .filter(|issuers| **issuers != edition.details.issuers)
        .cloned();
    let dated = edition
        .details
        .published_on
        .as_deref()
        .and_then(date_key)
        .is_some();
    let published_month = found
        .and_then(|found| found.published_month.clone())
        .filter(|_| !dated && present(edition.details.published_month.as_deref()).is_none());
    let text = EditionText {
        id: edition.id.clone(),
        publisher: (publisher.as_deref() != edition.details.publisher.as_deref())
            .then_some(publisher)
            .flatten(),
        issuers,
        published_month,
        label: (label.as_deref() != edition.label.as_deref())
            .then_some(label)
            .flatten(),
        series: (series != edition.series).then_some(series),
        alternates: settled
            .filter(|_| edition.archived_at.is_none())
            .and_then(|settled| {
                let answer = |isbn: &str| match records.get(isbn) {
                    Some(found) => Answer::Speaks(found),
                    None if contradicting.contains(isbn) => Answer::Contradicts,
                    None => Answer::Silent,
                };
                alternate::revised(edition, answer, settled)
            }),
        ..EditionText::default()
    };
    (text
        != EditionText {
            id: edition.id.clone(),
            ..EditionText::default()
        })
    .then_some(text)
}

/// The NDC number for a book that has none: the first one a record states, taking the records in
/// the order they speak for the book.
fn classification(book: &Book, records: &HashMap<&str, Described>) -> Option<String> {
    if !book.unclassified() {
        return None;
    }
    spoken(book, records).find_map(|(_, found)| found.classification.clone())
}

/// The text a stored book would have in the stored spelling. With records, the record of the
/// first ISBN that has one adds the volume and part the title lacks, and names the authors of a
/// book that names none; the stored title and authors keep their spelling, and each live ISBN's
/// record keeps its own spelling of them beside the edition where it differs. Each ISBN's record
/// gives its edition's publisher, the issuers beside it, and series, fills a blank edition
/// statement, and fills a blank month of an edition without a day of publication, and a book
/// without an NDC number gets the first one they state; without one, a title ending in a series
/// stated for one of the book's ISBNs loses that series. Only values that change appear. A record
/// that names another volume or part than the book, once the first record has added its own,
/// gives nothing: the first such record is reported as the conflict, and its ISBN keeps no
/// spelling of the book.
#[must_use]
pub fn plan_review(request: &BibliographyRequest) -> BibliographyRevision {
    let book = &request.book;
    let mut records: HashMap<&str, Described> = request
        .answers
        .iter()
        .filter_map(|answer| Some((answer.isbn.as_str(), describe(answer.record.as_ref()?))))
        .collect();
    let stored = BookHeading::new(book, &BibliographyRevision::default());
    let primary = spoken(book, &records)
        .map(|(_, found)| found)
        .find(|found| !stored.contradicted_by(found));
    let mut people = normalized_people(book);
    let mut revision = BibliographyRevision::default();
    match primary {
        Some(found) if !found.title.is_empty() => {
            title::reconcile(book, &stored, &book.title, Some(found), &mut revision);
        }
        _ => {
            let series: Vec<&str> = book
                .editions
                .iter()
                .flat_map(|edition| edition.series.iter().map(|entry| entry.name.as_str()))
                .chain(
                    records
                        .values()
                        .filter(|found| !stored.contradicted_by(found))
                        .filter_map(|found| found.series.as_deref()),
                )
                .collect();
            let tidied = tidy_title(&book.title);
            let title = without_series(&tidied, &series);
            title::reconcile(book, &stored, title, None, &mut revision);
        }
    }
    if people.is_empty()
        && let Some(found) = primary
    {
        people.clone_from(&found.people);
    }
    let names: Vec<String> = people.iter().map(|person| person.name.clone()).collect();
    let author_roles = roles(&people);
    let authors_change = names != book.authors
        || author_roles != roles(&with_roles(&book.authors, &book.author_roles));
    let mut revision = BibliographyRevision {
        authors: authors_change.then_some(names),
        author_roles: authors_change.then_some(author_roles),
        ..revision
    };
    let settled = Settled::new(book, &revision);
    let contradicted: Vec<&str> = spoken(book, &records)
        .filter(|(_, found)| settled.heading.contradicted_by(found))
        .map(|(isbn, _)| isbn)
        .collect();
    revision.title_conflict = contradicted
        .first()
        .map(|isbn| title::conflict(&records[isbn]));
    let contradicting: HashSet<&str> = contradicted.into_iter().collect();
    records.retain(|isbn, _| !contradicting.contains(isbn));
    revision.classification = classification(book, &records);
    let live = book.archived_at.is_none().then_some(&settled);
    revision.editions = book
        .editions
        .iter()
        .filter_map(|edition| revised_edition(edition, &records, &contradicting, live))
        .collect();
    let admitted = request
        .answers
        .iter()
        .filter(|answer| !contradicting.contains(answer.isbn.as_str()));
    add_predecessors(book, admitted, &mut revision);
    revision
}
