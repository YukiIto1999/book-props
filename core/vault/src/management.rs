//! Which management commands the stored books accept, and the change each one writes.

use crate::identity::{kept_references, valid_identifiers, valid_work_references};
use crate::model::{
    Book, BookOptions, BookStep, CustomField, Edition, EditionOptions, ManagementCommand,
    ManagementPlan, ManagementRequest, MoveCopy, MoveStage, OptionsRequest, Reading,
    RestoreRequest, RestoreTargets, StepRequest,
};
use crate::moving;
use crate::text::calendar_date;

/// Decides what a management command leads to, from the books read with it.
///
/// A command for a book that is not there conflicts. Resuming or cancelling needs a move recorded
/// on the book; any other command waits while some move has not settled.
#[must_use]
pub fn plan_management(request: &ManagementRequest) -> ManagementPlan {
    let books = &request.books;
    let Some(source) = books
        .iter()
        .find(|book| book.id == request.command.book_id())
    else {
        return ManagementPlan::Conflict;
    };
    match &request.command {
        ManagementCommand::RecoverMove { .. } if source.moving() => ManagementPlan::Move {
            stages: vec![MoveStage::Resume],
        },
        ManagementCommand::RecoverMove { .. } => ManagementPlan::Conflict,
        ManagementCommand::CancelMove { .. } => moving::cancel(books, source),
        _ if books.iter().any(Book::moving) => ManagementPlan::Pending,
        ManagementCommand::Move {
            edition_id,
            destination_id,
            ..
        } => moving::start(books, source, edition_id, destination_id),
        command => step(request, source, command).map_or(ManagementPlan::Conflict, |step| {
            ManagementPlan::Write { step }
        }),
    }
}

fn step(
    request: &ManagementRequest,
    source: &Book,
    command: &ManagementCommand,
) -> Option<BookStep> {
    let books = &request.books;
    match command {
        ManagementCommand::AddEdition { value, .. } => add_edition(books, source, value),
        ManagementCommand::EditEdition {
            baseline, value, ..
        } => edit_edition(books, source, baseline, value),
        ManagementCommand::UpdateCustomField {
            baseline, value, ..
        } => (source.archived_at.is_none() && (baseline.is_some() || value.is_some())).then(|| {
            BookStep::UpdateCustomField {
                baseline: baseline.clone(),
                value: value.clone(),
            }
        }),
        ManagementCommand::SetReading {
            baseline, value, ..
        } => set_reading(source, baseline, value),
        ManagementCommand::Archive { edition_id, .. } => {
            archive(source, edition_id.as_deref(), Some(&request.stamp))
        }
        ManagementCommand::Restore { edition_id, .. } => {
            if source.editions.iter().any(|edition| {
                edition_id.as_ref().is_none_or(|id| id == &edition.id)
                    && !edition.placement(books).permits(&source.id)
            }) {
                return None;
            }
            archive(source, edition_id.as_deref(), None)
        }
        ManagementCommand::RestoreMoveCopy { edition_id, .. } => {
            restore_copy(books, source, edition_id, request.copy.as_ref())
        }
        ManagementCommand::Move { .. }
        | ManagementCommand::RecoverMove { .. }
        | ManagementCommand::CancelMove { .. } => None,
    }
}

/// Another edition of the book shares an ISBN, EAN or ASIN with the edition, as a key.
pub(crate) fn collides(book: &Book, edition: &Edition) -> bool {
    book.editions
        .iter()
        .any(|other| other.id != edition.id && other.keys().any(|key| edition.has_key(&key)))
}

/// The book holds the edition, or another edition with one of its keys.
fn clashes(book: &Book, edition: &Edition) -> bool {
    book.has_edition(&edition.id) || collides(book, edition)
}

/// Neither archived nor part of an unsettled move.
const fn open(book: &Book) -> bool {
    book.archived_at.is_none() && !book.moving()
}

/// The edition as written: its work references without those its own ISBNs and identifiers name,
/// and each format once, as a purchase writes them.
fn written(value: &Edition) -> Box<Edition> {
    let mut edition = Box::new(value.clone());
    let references = std::mem::take(&mut edition.work_references);
    edition.work_references = kept_references(&edition.isbns, &edition.identifiers, references);
    edition
}

/// A new edition needs an unarchived book, canonical identifiers, and work references that each
/// name another format, and no book may hold it or one of its keys.
fn add_edition(books: &[Book], source: &Book, value: &Edition) -> Option<BookStep> {
    let refused = source.archived_at.is_some()
        || value.wanted && (value.owned || source.wanted)
        || value.archived_at.is_some()
        || !valid_identifiers(&value.identifiers)
        || !valid_work_references(&value.work_references)
        || books.iter().any(|book| book.has_edition(&value.id))
        || !value.placement(books).permits(&source.id);
    (!refused).then(|| BookStep::AddEdition {
        edition: written(value),
    })
}

/// An edit keeps the edition's id and archive, gives it no key another edition has, and writes
/// identifiers only in canonical form; identifiers it leaves as they were may stay as stored.
/// Its work references must each name another format, as stored ones do once read.
fn edit_edition(
    books: &[Book],
    source: &Book,
    baseline: &Edition,
    value: &Edition,
) -> Option<BookStep> {
    let refused = source.archived_at.is_some()
        || value.wanted && (value.owned || baseline.owned || source.wanted && !baseline.wanted)
        || baseline.id != value.id
        || baseline.archived_at != value.archived_at
        || value.identifiers != baseline.identifiers && !valid_identifiers(&value.identifiers)
        || !valid_work_references(&value.work_references)
        || books
            .iter()
            .any(|book| book.id != source.id && book.has_edition(&value.id))
        || !value.placement(books).permits(&source.id);
    (!refused).then(|| BookStep::EditEdition {
        baseline: Box::new(baseline.clone()),
        edition: written(value),
    })
}

/// A reading change needs an unarchived book. A finish day it writes must be a real date written
/// as `YYYY-MM-DD`; a day it leaves as read may be anything the user wrote by hand.
fn set_reading(source: &Book, baseline: &Reading, value: &Reading) -> Option<BookStep> {
    let day = value.finished_on.as_deref();
    let malformed = value.finished_on != baseline.finished_on
        && day.is_some_and(|day| calendar_date(day).as_deref() != Some(day));
    (source.archived_at.is_none() && !malformed).then(|| BookStep::SetReading {
        baseline: baseline.clone(),
        value: value.clone(),
    })
}

/// Archiving keeps an earlier archive time; restoring clears it. An edition of an archived book
/// stays as it is.
fn archive(source: &Book, edition_id: Option<&str>, stamp: Option<&str>) -> Option<BookStep> {
    let before = match edition_id {
        Some(_) if source.archived_at.is_some() => return None,
        Some(id) => source.edition(id)?.archived_at.clone(),
        None => source.archived_at.clone(),
    };
    let archived_at = stamp.map(|now| before.clone().unwrap_or_else(|| now.to_owned()));
    Some(BookStep::SetArchivedAt {
        edition_id: edition_id.map(str::to_owned),
        before,
        archived_at,
    })
}

/// A saved copy goes back only to an unarchived book of its move.
fn takes_back(book: &Book, source_id: &str, destination_id: &str) -> bool {
    (book.id == source_id || book.id == destination_id) && book.archived_at.is_none()
}

/// A saved copy goes back to either book of its move, into an unarchived book, while no book
/// holds the edition or one of its ISBNs.
fn restore_copy(
    books: &[Book],
    source: &Book,
    edition_id: &str,
    copy: Option<&MoveCopy>,
) -> Option<BookStep> {
    let copy = copy.filter(|copy| takes_back(source, &copy.source_id, &copy.destination_id))?;
    let edition = &copy.edition;
    let refused = edition.id != edition_id
        || edition.archived_at.is_some()
        || books
            .iter()
            .any(|book| book.moving() || book.has_edition(edition_id))
        || !edition.placement(books).permits(&source.id);
    (!refused).then(|| BookStep::RestoreEdition {
        edition: Box::new(edition.clone()),
    })
}

/// The books each saved copy may go back to: its source, then its destination, while present and
/// unarchived.
#[must_use]
pub fn restore_targets(request: &RestoreRequest) -> RestoreTargets {
    let targets = request
        .copies
        .iter()
        .map(|copy| {
            [&copy.source_id, &copy.destination_id]
                .into_iter()
                .filter(|id| {
                    request.books.iter().any(|book| {
                        book.id == **id && takes_back(book, &copy.source_id, &copy.destination_id)
                    })
                })
                .cloned()
                .collect()
        })
        .collect();
    RestoreTargets { targets }
}

/// Which management commands to offer for a book. A book with an unsettled move can only resume
/// or cancel it, an archived book and an archived edition can only be restored, and an unarchived
/// edition may move only where it keeps each ISBN with the book that cites it.
#[must_use]
pub fn book_options(request: &OptionsRequest) -> BookOptions {
    let books = &request.books;
    let Some(book) = books.iter().find(|book| book.id == request.book_id) else {
        return BookOptions::Missing;
    };
    if book.moving() {
        return BookOptions::Moving;
    }
    if book.archived_at.is_some() {
        return BookOptions::Archived;
    }
    let editions = book
        .editions
        .iter()
        .map(|edition| {
            let archived = edition.archived_at.is_some();
            EditionOptions {
                id: edition.id.clone(),
                archived,
                destinations: if archived {
                    Vec::new()
                } else {
                    let place = edition.placement(books);
                    books
                        .iter()
                        .filter(|other| {
                            other.id != book.id
                                && other.archived_at.is_none()
                                && place.permits(&other.id)
                        })
                        .map(|other| other.id.clone())
                        .collect()
                },
            }
        })
        .collect();
    BookOptions::Open { editions }
}

/// Whether the change may be written to the latest content of its book note.
#[must_use]
pub fn allows_step(request: &StepRequest) -> bool {
    let book = &request.latest;
    match &request.step {
        BookStep::SetArchivedAt {
            edition_id, before, ..
        } => !book.moving() && archive_unchanged(book, edition_id.as_deref(), before.as_ref()),
        BookStep::AddEdition { edition } => {
            open(book) && !(edition.wanted && book.wanted) && !clashes(book, edition)
        }
        BookStep::EditEdition { baseline, edition } => {
            open(book)
                && !(edition.wanted && !baseline.wanted && book.wanted)
                && !collides(book, edition)
                && book.edition(&edition.id) == Some(&**baseline)
        }
        BookStep::UpdateCustomField { baseline, value } => {
            open(book) && fields_unchanged(&book.custom_fields, baseline.as_ref(), value.as_ref())
        }
        BookStep::SetReading { baseline, value } => {
            open(book) && reading_unchanged(book, baseline, value)
        }
        BookStep::RestoreEdition { edition } => open(book) && !clashes(book, edition),
        BookStep::MarkMove => open(book),
        BookStep::CopyEdition { edition } => open(book) && !collides(book, edition),
        BookStep::RecordBackup { marker }
        | BookStep::ClearMove { marker }
        | BookStep::CancelMove { marker } => moving::settles(book, &request.step, marker),
    }
}

/// The archive time is still the one read with the command.
fn archive_unchanged(book: &Book, edition_id: Option<&str>, before: Option<&String>) -> bool {
    let current = match edition_id {
        Some(id) => match book.edition(id) {
            Some(edition) if book.archived_at.is_none() => &edition.archived_at,
            _ => return false,
        },
        None => &book.archived_at,
    };
    current.as_ref() == before
}

/// The field to replace is still as read, and no other field takes the new name.
fn fields_unchanged(
    fields: &[CustomField],
    baseline: Option<&CustomField>,
    value: Option<&CustomField>,
) -> bool {
    let index = baseline.and_then(|old| fields.iter().position(|field| field.name() == old.name()));
    let unchanged = baseline.is_none_or(|old| index.and_then(|at| fields.get(at)) == Some(old));
    let unique = value.is_none_or(|new| {
        !fields
            .iter()
            .enumerate()
            .any(|(at, field)| Some(at) != index && field.name() == new.name())
    });
    unchanged && unique
}

/// Each part the change writes is still as read, so a status or finish day the user set since
/// is never overwritten. A part the change leaves alone may have changed.
fn reading_unchanged(book: &Book, baseline: &Reading, value: &Reading) -> bool {
    let status = value.status == baseline.status || book.reading_status == baseline.status;
    let day = value.finished_on == baseline.finished_on || book.finished_on == baseline.finished_on;
    status && day
}
