//! Planning a change to the catalog for a product: replayed purchases, the revision the user
//! confirmed, and the book or edition to write.

use crate::bibliography::{WrittenEdition, pending_lookup};
use crate::identity::{added_identifiers, kept_references};
use crate::matching::evaluate;
use crate::model::{
    Action, Book, BookWrite, ChangePlan, ChangeRequest, Decision, Edition, EditionIdentifier,
    EditionPatch, EditionWrite, NewBook, Outcome, Product, ReceiptWrite, Reconciliation,
    SeriesEntry, WritePlan,
};
use crate::receipt::replay;
use crate::text::trim;

/// Decides what one read of the catalog leads to.
///
/// Without `expected` this is the first read: a replayed purchase answers at once, then a pending
/// edition move makes the catalog unavailable, and an outcome that writes nothing is observed or
/// needs input. With `expected`, a later read writes only when its revision still equals the one
/// planned on the first read; a pending move comes before a replay there, as the first read
/// already found no replay.
#[must_use]
pub fn plan_change(request: &ChangeRequest) -> ChangePlan {
    let books = &request.catalog.books;
    let product = request.catalog.product.normalized();
    let pending = books.iter().any(Book::moving);
    if pending && request.expected.is_some() {
        return ChangePlan::Unavailable;
    }
    if let Some(plan) = replay_plan(request) {
        return plan;
    }
    if pending {
        return ChangePlan::Unavailable;
    }
    let outcome = evaluate(&request.catalog, &product);
    let Some(revision) = revision(request.catalog.action, &outcome) else {
        return if request.expected.is_some() {
            ChangePlan::Conflict
        } else if request.catalog.action == Action::Inspect
            || matches!(outcome.decision, Decision::None)
        {
            ChangePlan::Observed { outcome }
        } else {
            ChangePlan::NeedsInput { outcome }
        };
    };
    if request
        .expected
        .as_ref()
        .is_some_and(|expected| *expected != revision)
    {
        return ChangePlan::Conflict;
    }
    write_plan(request, &product, outcome, revision)
}

fn replay_plan(request: &ChangeRequest) -> Option<ChangePlan> {
    match replay(
        &request.catalog.books,
        request.purchase.as_ref()?,
        request.input_hash.as_deref()?,
    ) {
        Reconciliation::Replayed {
            book_id,
            edition_id,
        } => Some(ChangePlan::Replayed {
            book_id,
            edition_id,
        }),
        Reconciliation::Conflict => Some(ChangePlan::Conflict),
        Reconciliation::Unknown => None,
    }
}

/// A write must still target the same edition in the same state, and must remove exactly
/// the wishes planned on the first read. Unrelated editions and bibliography can change.
fn revision(action: Action, outcome: &Outcome) -> Option<String> {
    let (kind, cleared) = match &outcome.decision {
        Decision::CreateBook => ("createBook", &[][..]),
        Decision::AddEdition => ("addEdition", &[][..]),
        Decision::ClearUnspecifiedWish => ("clearUnspecifiedWish", &[][..]),
        Decision::Update { cleared_wishes, .. } => ("update", cleared_wishes.as_slice()),
        _ => return None,
    };
    let legacy = clears_unspecified(action).then_some(outcome.unspecified_wish);
    let owned = matches!(outcome.ownership, crate::model::Ownership::SameEdition);
    Some(
        serde_json::json!([
            kind,
            outcome.book_id,
            outcome.edition_id,
            owned,
            outcome.wanted,
            legacy,
            cleared
        ])
        .to_string(),
    )
}

/// A purchase satisfies an unspecified wish. Choosing a specific edition replaces it.
/// Recording an existing possession or dropping a different wish does neither.
const fn clears_unspecified(action: Action) -> bool {
    matches!(
        action,
        Action::Purchase | Action::SetWish | Action::ClearUnspecifiedWish
    )
}

/// Whether the action records a product: its NDC number fills a stored book that has none, and the
/// National Diet Library may replace its text later.
const fn records_product(action: Action) -> bool {
    matches!(
        action,
        Action::Purchase | Action::RecordOwnership | Action::SetWish
    )
}

/// The book to create or the change to apply, planned against the books in the request.
fn write_plan(
    request: &ChangeRequest,
    product: &Product,
    outcome: Outcome,
    revision: String,
) -> ChangePlan {
    let action = request.catalog.action;
    let target = outcome
        .book_id
        .as_deref()
        .and_then(|id| request.catalog.books.iter().find(|book| book.id == id));
    let wanted = outcome.unspecified_wish && !clears_unspecified(action);
    let (mut edition, stored, cleared_wishes) = match outcome.decision {
        Decision::CreateBook | Decision::AddEdition => {
            let edition = new_edition(
                product,
                &outcome.isbns,
                &outcome.identifiers,
                &request.new_edition_id,
                action != Action::SetWish,
            );
            (Some(edition), None, Vec::new())
        }
        Decision::Update {
            owned_after,
            wanted_after,
            cleared_wishes,
            edition_patch,
        } => {
            let Some(stored) = target.and_then(|book| book.edition(outcome.edition_id.as_deref()?))
            else {
                return ChangePlan::Conflict;
            };
            let edition =
                updated_edition(stored, owned_after, wanted_after, edition_patch.as_deref());
            (Some(edition), Some(stored), cleared_wishes)
        }
        Decision::ClearUnspecifiedWish => (None, None, Vec::new()),
        _ => return ChangePlan::Conflict,
    };
    let book_id = outcome
        .book_id
        .unwrap_or_else(|| request.new_book_id.clone());
    if let Some(write) = &mut edition {
        let incoming = if records_product(action) {
            outcome.work_references
        } else {
            Vec::new()
        };
        write.merge_references(incoming);
        let books = &request.catalog.books;
        let links = stored.map_or(&[][..], |item| item.predecessors.as_slice());
        if books
            .iter()
            .any(|book| book.has_edition(&write.id) && (stored.is_none() || book.id != book_id))
            || !crate::claims::placement(books, &write.id, &write.isbns, &write.identifiers, links)
                .permits(&book_id)
        {
            return ChangePlan::Conflict;
        }
    }
    let edition_id = edition.as_ref().map(|edition| edition.id.clone());
    let receipt = receipt(request, &book_id, edition_id.as_deref());
    let new_book = if target.is_none() {
        edition
            .as_ref()
            .map(|item| new_book(product, &book_id, item.clone(), receipt.clone()))
    } else {
        None
    };
    let pending_lookup = outcome
        .isbns
        .first()
        .filter(|_| request.lookup && records_product(request.catalog.action))
        .and_then(|isbn| {
            let created = new_book
                .as_ref()
                .map(|book| (book.title.as_str(), product.people()));
            let written = edition
                .as_ref()
                .map(|edition| WrittenEdition { edition, stored });
            pending_lookup(target, isbn, created, written.as_ref())
        });
    let classification = target
        .filter(|book| book.unclassified() && records_product(request.catalog.action))
        .and(product.classification.clone());
    ChangePlan::Write(Box::new(WritePlan {
        revision,
        book_id,
        edition_id,
        change: BookWrite {
            wanted,
            cleared_wishes,
            edition,
            receipt,
            classification,
        },
        new_book,
        pending_lookup,
    }))
}

/// The receipt for a purchase that settles on an edition.
fn receipt(
    request: &ChangeRequest,
    book_id: &str,
    edition_id: Option<&str>,
) -> Option<ReceiptWrite> {
    let purchase = request.purchase.as_ref()?;
    let input_hash = request
        .input_hash
        .as_deref()
        .filter(|hash| !hash.is_empty())?;
    let edition_id = edition_id.filter(|id| !id.is_empty())?;
    Some(ReceiptWrite {
        request_id: purchase.request_id.clone(),
        client_id: purchase.client_id.clone(),
        input_hash: input_hash.to_owned(),
        applied_at_ms: request.now,
        book_id: book_id.to_owned(),
        edition_id: edition_id.to_owned(),
    })
}

/// An edition with the product's ISBNs and other identifiers, its non-empty edition facts, and
/// the series it states for those ISBNs. An EAN that repeats one of the ISBNs is not written
/// again. Only an owned edition takes the purchase date and shop: a wish records no purchase.
fn new_edition(
    product: &Product,
    isbns: &[String],
    identifiers: &[EditionIdentifier],
    id: &str,
    owned: bool,
) -> EditionWrite {
    let value = |value: Option<&String>| value.filter(|value| !value.is_empty()).cloned();
    let purchase = |field: Option<&String>| value(field.filter(|_| owned));
    let details = &product.details;
    let series = product.series.as_ref().map_or_else(Vec::new, |name| {
        isbns
            .iter()
            .map(|isbn| SeriesEntry {
                isbn: isbn.clone(),
                name: name.clone(),
            })
            .collect()
    });
    EditionWrite {
        id: id.to_owned(),
        owned,
        wanted: !owned,
        isbns: isbns.to_vec(),
        identifiers: added_identifiers(identifiers, &[], isbns),
        work_references: Vec::new(),
        issuers: details.issuers.clone(),
        published_month: details.published_month.clone(),
        label: value(product.label.as_ref()),
        publisher: value(details.publisher.as_ref()),
        published_on: value(details.published_on.as_ref()),
        cover: value(details.cover.as_ref()),
        purchased_on: purchase(details.purchased_on.as_ref()),
        purchased_from: purchase(details.purchased_from.as_ref()),
        series,
    }
}

fn new_book(
    product: &Product,
    id: &str,
    edition: EditionWrite,
    receipt: Option<ReceiptWrite>,
) -> NewBook {
    NewBook {
        id: id.to_owned(),
        title: trim(&product.title).to_owned(),
        volume: product.volume.clone(),
        part_title: product.part_title.clone(),
        authors: product.authors.clone(),
        wanted: false,
        editions: vec![edition],
        applied_purchases: receipt.into_iter().collect(),
        author_roles: product.roles.clone(),
        classification: product.classification.clone(),
    }
}

impl EditionWrite {
    /// The stored references, then the product's, as a manual edit writes them: a format becomes
    /// an ordinary identifier only when actually recorded, and each format is kept once.
    fn merge_references(&mut self, incoming: Vec<EditionIdentifier>) {
        let references = std::mem::take(&mut self.work_references)
            .into_iter()
            .chain(incoming);
        self.work_references = kept_references(&self.isbns, &self.identifiers, references);
    }
}

/// The stored edition with the new ownership and only the values the product fills in.
fn updated_edition(
    stored: &Edition,
    owned: bool,
    wanted: bool,
    patch: Option<&EditionPatch>,
) -> EditionWrite {
    let mut edition = EditionWrite {
        id: stored.id.clone(),
        owned,
        wanted,
        isbns: stored.isbns.clone(),
        identifiers: stored.identifiers.clone(),
        work_references: stored.work_references.clone(),
        issuers: Vec::new(),
        published_month: None,
        label: None,
        publisher: None,
        published_on: None,
        cover: None,
        purchased_on: None,
        purchased_from: None,
        series: Vec::new(),
    };
    if let Some(patch) = patch {
        edition.isbns.extend(patch.isbns.iter().cloned());
        edition
            .identifiers
            .extend(patch.identifiers.iter().cloned());
        edition.label.clone_from(&patch.label);
        edition.publisher.clone_from(&patch.publisher);
        edition.issuers.clone_from(&patch.issuers);
        edition.published_month.clone_from(&patch.published_month);
        edition.published_on.clone_from(&patch.published_on);
        edition.cover.clone_from(&patch.cover);
        edition.purchased_on.clone_from(&patch.purchased_on);
        edition.purchased_from.clone_from(&patch.purchased_from);
        edition.series.clone_from(&patch.series);
    }
    edition
}
