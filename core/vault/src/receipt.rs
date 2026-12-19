//! Purchase keys, applied-purchase receipts, and how long each is honoured.

use crate::model::{
    Action, Admission, Book, ExpiryRequest, PurchaseKey, Receipt, ReceiptExpiry, ReconcileRequest,
    Reconciliation,
};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How long after issuing a purchase key the browser may send or retry it.
const RETRY_WINDOW_MS: i64 = DAY_MS;
/// How long a receipt stays after it was applied: past the retry window, with a margin.
const RECEIPT_RETENTION_MS: i64 = 7 * RETRY_WINDOW_MS;
/// The largest integer a JavaScript number holds exactly.
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// Whether the operation may start: a purchase needs a well-formed key issued within the retry
/// window.
#[must_use]
pub fn admits(request: &Admission) -> bool {
    request.action != Action::Purchase
        || request
            .purchase
            .as_ref()
            .is_some_and(|key| valid_key(key, request.now))
}

fn valid_key(key: &PurchaseKey, now: i64) -> bool {
    let Some(issued_at) = key.issued_at else {
        return false;
    };
    let age = now as f64 - issued_at;
    is_uuid(&key.client_id)
        && is_uuid(&key.request_id)
        && issued_at.fract() == 0.0
        && issued_at.abs() <= MAX_SAFE_INTEGER
        && (0.0..=RETRY_WINDOW_MS as f64).contains(&age)
}

/// A lowercase RFC 9562 UUID of versions 1 to 8.
fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, &byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            14 => (b'1'..=b'8').contains(&byte),
            19 => matches!(byte, b'8' | b'9' | b'a' | b'b'),
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        })
}

/// The receipt stays on the book changed by the purchase. Follow the edition instead, keeping
/// the historical result if the edition no longer exists. Ambiguous holders cannot be replayed.
fn replay_book<'a>(books: &'a [Book], receipt: &'a Receipt) -> Option<&'a str> {
    let mut moves = books.iter().filter_map(|book| {
        let marker = book.pending_move.as_ref()?;
        (marker.edition_id == receipt.edition_id).then_some((&book.id, &marker.destination_id))
    });
    let mut holders = books
        .iter()
        .filter(|book| book.has_edition(&receipt.edition_id));
    // As on the shelf, the source (or its backup) holds the edition until the marker clears.
    if let Some((source, destination)) = moves.next() {
        if moves.next().is_some()
            || holders.any(|book| &book.id != source && &book.id != destination)
        {
            return None;
        }
        return Some(source);
    }
    let book_id = holders.next().map_or(&receipt.book_id, |book| &book.id);
    holders.next().is_none().then_some(book_id)
}

/// A known key must never fall through to a new purchase, even if its result is ambiguous.
pub(crate) fn replay(books: &[Book], purchase: &PurchaseKey, input_hash: &str) -> Reconciliation {
    let mut receipts = books
        .iter()
        .flat_map(|book| &book.applied_purchases)
        .filter(|receipt| {
            receipt.client_id == purchase.client_id && receipt.request_id == purchase.request_id
        });
    let Some(receipt) = receipts.next() else {
        return Reconciliation::Unknown;
    };
    if receipt.input_hash != input_hash || receipts.next().is_some() {
        return Reconciliation::Conflict;
    }
    let Some(book_id) = replay_book(books, receipt) else {
        return Reconciliation::Conflict;
    };
    Reconciliation::Replayed {
        book_id: book_id.to_owned(),
        edition_id: receipt.edition_id.clone(),
    }
}

/// Whether the catalog already applied the purchase.
#[must_use]
pub fn reconcile(request: &ReconcileRequest) -> Reconciliation {
    replay(&request.books, &request.purchase, &request.input_hash)
}

/// Which receipts are past the retention period. A receipt whose time the runtime could not read
/// is kept.
#[must_use]
pub fn expired_receipts(request: &ExpiryRequest) -> ReceiptExpiry {
    let before = (request.now - RECEIPT_RETENTION_MS) as f64;
    ReceiptExpiry {
        expired: request
            .applied_at_ms
            .iter()
            .map(|applied_at| applied_at.is_some_and(|at| at < before))
            .collect(),
    }
}
