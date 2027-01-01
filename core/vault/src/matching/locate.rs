//! Which stored book a product is.
use super::choice::{creates_book, insufficient_evidence, unarchived_ids};
use super::codes::{Codes, cites};
use super::credits::same_writers;
use super::heading::{
    Spelling, alternatives, contradictory_volume, product_key, same_title, stored_key,
};
use super::names::{Name, names};
use super::{linkage, resolution};
use crate::bibliography::same_heading;
use crate::identity::is_isbn_key;
use crate::model::{Action, Book, Decision, MatchReason as R, Product, Selection};

/// Only a corroborated format link can identify a related edition. The
/// statistical comparison is confined to an unnumbered inspection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    Direct,
    Format,
    Bibliography(linkage::Basis),
}

pub(super) fn locate_book<'a>(
    books: &'a [Book],
    product: &Product,
    codes: &Codes,
    references: &Codes,
    selection: Option<&Selection>,
    action: Action,
    reasons: &mut Vec<R>,
) -> Result<Option<(&'a Book, Route)>, Decision> {
    let inspect_only = action == Action::Inspect;
    let title = product_key(product);
    let people = names(&product.people());
    let named = !title.is_empty() && people.iter().any(Name::tells);
    if selection.is_none() && sparse(product, codes, &title) && (!inspect_only || title.is_empty())
    {
        // A title alone settles no book for a write, yet `unsettled` still notes the books it names.
        let titled = unarchived_ids(books.iter().filter(|book| {
            !title.is_empty()
                && (same_title(book, product, &title, &stored_key(book)).is_some()
                    || alternatives(book).any(|spelling| same_heading(&spelling.key(), &title)))
        }));
        return Err(if titled.is_empty() {
            insufficient_evidence(books, action)
        } else {
            Decision::ChooseBook {
                book_ids: titled,
                new_book: creates_book(action),
            }
        });
    }
    let visible_books = || {
        books
            .iter()
            .filter(|book| !inspect_only || book.archived_at.is_none())
    };
    let mut identified = visible_books().filter(|book| {
        book.editions
            .iter()
            .any(|edition| codes.identify(edition) || cites(edition, |key| codes.names(key)))
    });
    if let Some(selection) = selection {
        if identified.any(|book| book.id != selection.book_id) {
            return Err(Decision::ConflictingEvidence);
        }
        if selection.book_id == "new" {
            return Ok(None);
        }
        reasons.push(R::Selection);
        return visible_books()
            .find(|book| book.id == selection.book_id)
            .map(|book| Some((book, Route::Direct)))
            .ok_or(Decision::ConflictingEvidence);
    }
    let named_books = || {
        visible_books().filter(|book| {
            named
                && !book.authors.is_empty()
                && same_title(book, product, &title, &stored_key(book)).is_some()
                && same_writers(&Spelling::primary(book).people(), &people)
        })
    };
    let contradicts_title = |book: &Book| {
        let mut names = named_books();
        names
            .next()
            .is_some_and(|first| first.id != book.id && !names.any(|other| other.id == book.id))
            && !alternatives(book).any(|spelling| spelling.names(&title, &people))
    };
    if let Some(book) = identified.next() {
        if identified.next().is_some()
            || contradicts_title(book)
            || contradictory_volume(&stored_key(book), &title)
        {
            return Err(Decision::ConflictingEvidence);
        }
        reasons.push(if book.editions.iter().any(|e| codes.identify(e)) {
            R::Identifier
        } else {
            R::Predecessor
        });
        return Ok(Some((book, Route::Direct)));
    }
    // Look in both directions, never through another work or an archived edition.
    if !title.is_empty() && (!references.keys.is_empty() || !codes.keys.is_empty()) {
        let mut related = visible_books().filter(|book| {
            book.archived_at.is_none()
                && book.editions.iter().any(|edition| {
                    edition.archived_at.is_none() && codes.related(references, edition)
                })
        });
        if let Some(book) = related.next() {
            if related.next().is_some()
                || contradicts_title(book)
                || !corroborated(book, product, &title)
            {
                return Err(Decision::ConflictingEvidence);
            }
            reasons.push(R::WorkReference);
            return Ok(Some((book, Route::Format)));
        }
    }
    // Nothing on the product names an edition: only the bibliographic fields can link it.
    if inspect_only && codes.keys.is_empty() && references.keys.is_empty() {
        return inferred(books, product, codes, references, action, reasons);
    }
    // No direct or cited work matched. A separate ISBN advertised for this work
    // makes a title-only link to an unrelated numbered record unsafe (a catalogue
    // may have omitted a volume). The reference list is not exhaustive either.
    let unmatched_reference = references
        .keys
        .iter()
        .any(|k| is_isbn_key(k) && !codes.names(k));
    // A title can rule out the entire catalogue without identifying a book: `unsettled` then lets
    // the user pick any.
    if let Some(book) = resolution::resolve(
        books,
        product,
        &title,
        action,
        unmatched_reference,
        codes.keys.iter().any(|key| is_isbn_key(key)),
        reasons,
    )? {
        return Ok(Some((book, Route::Direct)));
    }
    if !inspect_only && !named && codes.keys.is_empty() {
        return Err(insufficient_evidence(books, action));
    }
    match inferred(books, product, codes, references, action, reasons)? {
        // An inference shows a book on inspection; a write leaves the same book to the user.
        Some((book, _)) if !inspect_only => Err(Decision::ChooseBook {
            book_ids: vec![book.id.clone()],
            new_book: creates_book(action),
        }),
        found => Ok(found),
    }
}

/// The book that only the bibliographic fields suggest, once no number and no title with its
/// writers names one.
fn inferred<'a>(
    books: &'a [Book],
    product: &Product,
    codes: &Codes,
    references: &Codes,
    action: Action,
    reasons: &mut Vec<R>,
) -> Result<Option<(&'a Book, Route)>, Decision> {
    if codes.keys.is_empty() && references.keys.is_empty() {
        return linkage::locate(books, product, action, reasons)
            .map(|found| found.map(|(book, basis)| (book, Route::Bibliography(basis))));
    }
    if let Some(book) = resolution::collected(books, product, reasons) {
        return Ok(Some((book, Route::Direct)));
    }
    if references.keys.is_empty() && codes.keys.iter().any(|key| is_isbn_key(key)) {
        return linkage::revision(books, product, action, reasons)
            .map(|found| found.map(|book| (book, Route::Direct)));
    }
    Ok(None)
}

/// Nothing but a title names the product: no writer, no code, and no publisher with a date.
pub(super) fn sparse(product: &Product, codes: &Codes, title: &str) -> bool {
    let named = !title.is_empty() && names(&product.people()).iter().any(Name::tells);
    let publication = !title.is_empty()
        && product.details.publishers().next().is_some()
        && product.details.publication_date().is_some();
    !named && codes.keys.is_empty() && !publication
}

/// A format selector may group different volumes. Check the heading
/// independently, even when the reference and the writer both agree.
pub(super) fn corroborated(book: &Book, product: &Product, title: &str) -> bool {
    let stored = stored_key(book);
    !stored.is_empty()
        && !contradictory_volume(&stored, title)
        && (linkage::supports_reference(product, title, book) || {
            let people = names(&product.people());
            alternatives(book).any(|spelling| spelling.names(title, &people))
        })
}
