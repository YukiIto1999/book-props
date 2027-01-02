//! Matching a product to a stored book and edition, and deciding the state change.

mod choice;
mod codes;
mod credits;
mod edition;
mod heading;
mod linkage;
mod locate;
mod names;
mod publisher;
mod resolution;
mod text;
mod update;

use crate::identity::normalized;
use crate::model::MatchReason as R;
use crate::model::{Action, CatalogRequest, Decision, Details, Outcome, Ownership, Product};
use choice::{creates_book, insufficient_evidence, note_candidates};
use codes::Codes;
use edition::Evidence;
use heading::product_key;
use locate::{corroborated, locate_book, sparse};

/// Evaluates catalog evidence and decides the state change without performing Vault I/O. The
/// product is compared and written in the stored spelling.
#[must_use]
pub fn inspect(request: &CatalogRequest) -> Outcome {
    evaluate(request, &request.product.normalized())
}

/// Evaluates catalog evidence for a product already in the stored spelling.
pub(crate) fn evaluate(request: &CatalogRequest, product: &Product) -> Outcome {
    let codes = match Codes::new(&product.isbns, &product.identifiers) {
        Ok(codes) => codes,
        Err(invalid) => return Outcome::undetermined(invalid),
    };
    let references = match Codes::references(&product.work_isbns, &product.work_references) {
        Ok(references) => references,
        Err(invalid) => return Outcome::undetermined(invalid),
    };
    let inspect_only = request.action == Action::Inspect;
    let mut reasons = Vec::new();
    let book = match locate_book(
        &request.books,
        product,
        &codes,
        &references,
        request.selection.as_ref(),
        request.action,
        &mut reasons,
    ) {
        Ok(book) => book,
        Err(reason) => return unsettled(request, product, &codes, reason, reasons),
    };
    let Some((book, route)) = book else {
        return unknown_book(request, product, codes, references);
    };
    if book.archived_at.is_some() {
        return Outcome::undetermined(Decision::ConflictingEvidence);
    }
    let label = product
        .label
        .as_deref()
        .map(normalized)
        .filter(|value| !value.is_empty());
    Evidence {
        request,
        product,
        book,
        route,
        codes,
        references,
        label,
        stated: linkage::product_label(product),
        inspect_only,
    }
    .outcome(reasons)
}

/// The outcome when no book is settled. A title alone narrows the books but lets the user pick any
/// of them; either way, the user learns whether a book the product may be is owned or wanted.
fn unsettled(
    request: &CatalogRequest,
    product: &Product,
    codes: &Codes,
    reason: Decision,
    reasons: Vec<R>,
) -> Outcome {
    let mut outcome = Outcome {
        reasons,
        ..Outcome::undetermined(Decision::None)
    };
    let Decision::ChooseBook { book_ids, .. } = &reason else {
        outcome.decision = reason;
        return outcome;
    };
    note_candidates(
        &mut outcome,
        request
            .books
            .iter()
            .filter(|book| book_ids.contains(&book.id)),
    );
    outcome.decision = if sparse(product, codes, &product_key(product)) {
        insufficient_evidence(&request.books, request.action)
    } else {
        reason
    };
    outcome
}

impl Details {
    /// Prefer a full date. The length of the key retains its precision.
    fn publication_date(&self) -> Option<String> {
        self.published_on
            .as_deref()
            .and_then(crate::text::date_key)
            .or_else(|| {
                self.published_month
                    .as_ref()
                    .filter(|month| crate::text::valid_month(month))
                    .cloned()
            })
    }

    fn publishers(&self) -> impl Iterator<Item = &str> {
        self.publisher
            .iter()
            .chain(&self.issuers)
            .map(String::as_str)
    }
}

/// A new book starts with the edition the user wants or owns, even without an ISBN.
fn unknown_book(
    request: &CatalogRequest,
    product: &Product,
    codes: Codes,
    references: Codes,
) -> Outcome {
    let action = request.action;
    let decision = match action {
        _ if !creates_book(action) => Decision::None,
        _ if product.title.trim().is_empty() => insufficient_evidence(&request.books, action),
        // An archived format cannot identify an active book, but a corroborated link to it
        // still rules out creating a second book, even after the user picked "new".
        _ if request.books.iter().any(|book| {
            book.editions.iter().any(|edition| {
                (book.archived_at.is_some() || edition.archived_at.is_some())
                    && codes.related(&references, edition)
            }) && corroborated(book, product, &product_key(product))
        }) =>
        {
            return Outcome::undetermined(Decision::ConflictingEvidence);
        }
        _ => Decision::CreateBook,
    };
    Outcome {
        ownership: Ownership::Unowned,
        isbns: codes.isbns,
        identifiers: codes.identifiers,
        work_references: references.into_references(),
        ..Outcome::undetermined(decision)
    }
}
