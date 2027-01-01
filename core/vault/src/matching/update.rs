//! What an action writes to the recorded edition.
use super::codes::{Codes, cites};
use crate::identity::{added_identifiers, normalized};
use crate::model::{Action, Book, Decision, Edition, EditionPatch, Product, SeriesEntry};
use book_props_statement::edition_number;

pub(super) fn update(
    action: Action,
    product: &Product,
    book: &Book,
    edition: &Edition,
    codes: &Codes,
) -> Decision {
    let takes_ownership = matches!(action, Action::Purchase | Action::RecordOwnership);
    let wants = action == Action::SetWish;
    let adds_classification = product.classification.is_some() && book.unclassified();
    if wants && (edition.owned || edition.wanted && !book.wanted && !adds_classification)
        || action == Action::ClearWish && !edition.wanted
        || action == Action::CancelOwnership && !edition.owned
    {
        return Decision::None;
    }
    let patch = if takes_ownership || wants {
        edition_patch(edition, product, codes, takes_ownership)
    } else {
        None
    };
    let cleared_wishes = if action == Action::Purchase && edition.wanted {
        older_wishes(book, edition, product, codes)
    } else {
        Vec::new()
    };
    Decision::Update {
        owned_after: takes_ownership,
        wanted_after: wants,
        cleared_wishes,
        edition_patch: patch,
    }
}

/// A different edition is not necessarily older. Only a direct citation or two comparable
/// numbers establish order. A contrary citation or number vetoes removal of a wish.
fn older_wishes(book: &Book, bought: &Edition, product: &Product, codes: &Codes) -> Vec<String> {
    let number = |label: &str| edition_number(&normalized(label));
    let purchased = bought
        .label
        .as_deref()
        .and_then(number)
        .or_else(|| product.label.as_deref().and_then(number));
    book.editions
        .iter()
        .filter(|other| other.wanted && other.archived_at.is_none() && other.id != bought.id)
        .filter(|other| {
            if cites(other, |key| bought.has_key(key) || codes.names(key)) {
                return false;
            }
            match (purchased, other.label.as_deref().and_then(number)) {
                (Some(new), Some(old)) => old < new,
                _ => cites(bought, |key| other.has_key(key)),
            }
        })
        .map(|edition| edition.id.clone())
        .collect()
}

/// The source value, trimmed, when the stored value is blank.
fn fill(old: Option<&str>, source: Option<&str>) -> Option<String> {
    old.filter(|value| !value.trim().is_empty())
        .is_none()
        .then_some(source)
        .flatten()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn edition_patch(
    old: &Edition,
    source: &Product,
    codes: &Codes,
    takes_ownership: bool,
) -> Option<Box<EditionPatch>> {
    let (stored, found) = (&old.details, &source.details);
    let isbns = &codes.isbns;
    let added: Vec<String> = isbns
        .iter()
        .filter(|isbn| !old.isbns.contains(isbn))
        .cloned()
        .collect();
    let written: Vec<String> = old.isbns.iter().chain(&added).cloned().collect();
    let patch = EditionPatch {
        isbns: added,
        identifiers: added_identifiers(&codes.identifiers, &old.identifiers, &written),
        label: fill(old.label.as_deref(), source.label.as_deref()),
        publisher: fill(stored.publisher.as_deref(), found.publisher.as_deref()),
        issuers: if stored.issuers.is_empty() {
            found.issuers.clone()
        } else {
            Vec::new()
        },
        published_month: fill(
            stored.published_month.as_deref(),
            found.published_month.as_deref(),
        ),
        published_on: fill(
            stored.published_on.as_deref(),
            found.published_on.as_deref(),
        ),
        cover: fill(stored.cover.as_deref(), found.cover.as_deref()),
        purchased_on: fill(
            stored.purchased_on.as_deref(),
            found.purchased_on.as_deref().filter(|_| takes_ownership),
        ),
        purchased_from: fill(
            stored.purchased_from.as_deref(),
            found.purchased_from.as_deref().filter(|_| takes_ownership),
        ),
        series: product_series(&old.series, source, isbns),
    };
    (!patch.isbns.is_empty()
        || !patch.identifiers.is_empty()
        || !patch.issuers.is_empty()
        || patch.published_month.is_some()
        || [
            &patch.label,
            &patch.publisher,
            &patch.published_on,
            &patch.cover,
            &patch.purchased_on,
            &patch.purchased_from,
        ]
        .into_iter()
        .any(Option::is_some)
        || !patch.series.is_empty())
    .then(|| Box::new(patch))
}

/// The series the product states, for each of its ISBNs that has none yet.
fn product_series(stored: &[SeriesEntry], source: &Product, isbns: &[String]) -> Vec<SeriesEntry> {
    let Some(name) = source.series.as_deref() else {
        return Vec::new();
    };
    isbns
        .iter()
        .filter(|isbn| !stored.iter().any(|entry| entry.isbn == **isbn))
        .map(|isbn| SeriesEntry {
            isbn: isbn.clone(),
            name: name.to_owned(),
        })
        .collect()
}
