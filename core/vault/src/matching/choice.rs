//! What to tell and offer the user when the evidence settles on no book.
use crate::model::{Action, Book, Decision, Outcome};

/// Whether the action may record the product as a book not stored yet.
pub(super) const fn creates_book(action: Action) -> bool {
    matches!(
        action,
        Action::Purchase | Action::RecordOwnership | Action::SetWish
    )
}

/// The ids of the books the user may pick: an archived book takes no product.
pub(super) fn unarchived_ids<'a>(books: impl IntoIterator<Item = &'a Book>) -> Vec<String> {
    books
        .into_iter()
        .filter(|book| book.archived_at.is_none())
        .map(|book| book.id.clone())
        .collect()
}

/// Nothing names the book: the user may pick any unarchived book, or a new one when the action
/// creates books.
pub(super) fn insufficient_evidence(books: &[Book], action: Action) -> Decision {
    Decision::InsufficientEvidence {
        book_ids: unarchived_ids(books),
        new_book: creates_book(action),
    }
}

/// Notes the titles of the books the product may be that are owned or wanted, for an outcome that
/// settles none of them: a user who cannot tell which one the listing is still learns that one is
/// on the shelf or on the list.
pub(super) fn note_candidates<'a>(
    outcome: &mut Outcome,
    books: impl IntoIterator<Item = &'a Book>,
) {
    for book in books {
        let active = || {
            book.editions
                .iter()
                .filter(|edition| edition.archived_at.is_none())
        };
        if active().any(|edition| edition.owned) {
            outcome.other_owned.push(book.title.clone());
        }
        if book.wanted || active().any(|edition| edition.wanted) {
            outcome.other_wanted.push(book.title.clone());
        }
    }
}
