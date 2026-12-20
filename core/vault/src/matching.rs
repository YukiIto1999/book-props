//! Matching a product to a stored book and edition, and deciding the state change.

use crate::bibliography::before_known_series;
use crate::identity::{
    added_identifiers, canonical_isbns, distinct_editions, edition_number, identity_keys,
    names_revision, normalize_identifiers, normalized, printed_code, same_authors, same_label,
    title_key,
};
use crate::model::{
    Action, Book, CatalogRequest, Decision, Edition, EditionIdentifier, EditionPatch,
    IdentifierKind, Outcome, Ownership, Product, Selection, SeriesEntry,
};

/// The product's ISBNs and other identifiers in canonical form, and the keys they name editions
/// by.
struct Codes {
    isbns: Vec<String>,
    identifiers: Vec<EditionIdentifier>,
    keys: Vec<String>,
}

impl Codes {
    fn of(product: &Product) -> Result<Self, Decision> {
        let isbns = canonical_isbns(&product.isbns).map_err(|input| Decision::InvalidIsbn {
            input: input.to_owned(),
        })?;
        let identifiers = normalize_identifiers(&product.identifiers).map_err(|identifier| {
            Decision::InvalidIdentifier {
                identifier_kind: identifier.kind,
                input: identifier.value.clone(),
            }
        })?;
        let mut keys: Vec<String> = Vec::new();
        for key in identity_keys(&isbns, &identifiers) {
            if !keys.iter().any(|known| *known == key) {
                keys.push(key.into_owned());
            }
        }
        Ok(Self {
            isbns,
            identifiers,
            keys,
        })
    }

    fn names(&self, key: &str) -> bool {
        self.keys.iter().any(|known| known == key)
    }

    /// Whether one of the edition's ISBNs or identifiers names the product.
    fn identify(&self, edition: &Edition) -> bool {
        edition.keys().any(|key| self.names(&key))
    }
}

/// Evaluates catalog evidence and decides the state change without performing Vault I/O. The
/// product is compared and written in the stored spelling.
#[must_use]
pub fn inspect(request: &CatalogRequest) -> Outcome {
    evaluate(request, &request.product.normalized())
}

/// Evaluates catalog evidence for a product already in the stored spelling.
pub(crate) fn evaluate(request: &CatalogRequest, product: &Product) -> Outcome {
    let codes = match Codes::of(product) {
        Ok(codes) => codes,
        Err(invalid) => return Outcome::undetermined(invalid),
    };
    let inspect_only = request.action == Action::Inspect;
    let book = match locate_book(
        &request.books,
        product,
        &codes,
        request.selection.as_ref(),
        request.action,
    ) {
        Ok(book) => book,
        Err(reason) => return Outcome::undetermined(reason),
    };
    let Some(book) = book else {
        return unknown_book(request, product, codes);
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
        codes,
        label,
        inspect_only,
    }
    .outcome()
}

/// Only this candidate's active editions can explain a series appended to a store title.
fn same_title(book: &Book, product: &Product, key: &str, stored: &str) -> bool {
    if stored == key {
        return true;
    }
    !stored.is_empty()
        && key.starts_with(stored)
        && book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .flat_map(|edition| &edition.series)
            .filter_map(|series| before_known_series(&product.title, &series.name))
            .any(|title| title_key(title) == stored)
}

/// A listing may surround a complete title with a brand and a model number. This is only
/// evidence for asking the user, never for identifying a book or changing an edition.
fn contains_title(listing: &str, key: &str) -> bool {
    let mut starts = listing.split_whitespace();
    while let Some(first) = starts.next() {
        let Some(mut rest) = key.strip_prefix(first) else {
            continue;
        };
        for word in starts.clone() {
            let Some(next) = rest.strip_prefix(word) else {
                break;
            };
            rest = next;
        }
        if rest.is_empty() {
            return true;
        }
    }
    false
}

fn has_asin(identifiers: &[EditionIdentifier]) -> bool {
    identifiers
        .iter()
        .any(|id| id.kind == IdentifierKind::AmazonAsin)
}

fn title_candidates(books: &[Book], product: &Product, key: &str, has_author: bool) -> Vec<String> {
    let listing =
        has_asin(&product.identifiers).then(|| crate::identity::listing_words(&product.title));
    books
        .iter()
        .filter(|book| book.archived_at.is_none() && (!has_author || book.authors.is_empty()))
        .filter(|book| {
            let stored = title_key(&book.title);
            same_title(book, product, key, &stored)
                || listing
                    .as_ref()
                    .is_some_and(|name| contains_title(name, &stored))
                || (book
                    .editions
                    .iter()
                    .any(|edition| edition.archived_at.is_none() && has_asin(&edition.identifiers))
                    && contains_title(&crate::identity::listing_words(&book.title), key))
        })
        .map(|book| book.id.clone())
        .collect()
}

/// A direct reference identifies the book, but rules out the edition that cites it: the cited
/// ISBN is a key of the other side, which an EAN or ASIN of the same number also names.
/// No inference through other books or through removed ISBNs.
fn cites(edition: &Edition, known: impl Fn(&str) -> bool) -> bool {
    edition.archived_at.is_none()
        && edition
            .predecessors
            .iter()
            .any(|link| known(&link.previous) && edition.isbns.contains(&link.isbn))
}

fn locate_book<'a>(
    books: &'a [Book],
    product: &Product,
    codes: &Codes,
    selection: Option<&Selection>,
    action: Action,
) -> Result<Option<&'a Book>, Decision> {
    let inspect_only = action == Action::Inspect;
    let title = title_key(&product.title);
    let named = !title.is_empty()
        && product
            .authors
            .iter()
            .any(|author| !normalized(author).is_empty());
    if selection.is_none() && !named && codes.keys.is_empty() {
        return Err(insufficient_evidence(books, action));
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
        return visible_books()
            .find(|book| book.id == selection.book_id)
            .map(Some)
            .ok_or(Decision::ConflictingEvidence);
    }
    let named_books = || {
        visible_books().filter(|book| {
            named
                && !book.authors.is_empty()
                && same_title(book, product, &title, &title_key(&book.title))
                && same_authors(
                    (&book.authors, &book.author_roles),
                    (&product.authors, &product.roles),
                )
        })
    };
    if let Some(book) = identified.next() {
        let mut names = named_books();
        let different_book = names
            .next()
            .is_some_and(|first| first.id != book.id && !names.any(|other| other.id == book.id));
        if identified.next().is_some() || different_book {
            return Err(Decision::ConflictingEvidence);
        }
        return Ok(Some(book));
    }
    let mut matches = named_books();
    let first = matches.next();
    if let Some(first) = first
        && let Some(second) = matches.next()
    {
        return Err(Decision::ChooseBook {
            book_ids: unarchived_ids([first, second].into_iter().chain(matches)),
            new_book: creates_book(action),
        });
    }
    if first.is_none() && !title.is_empty() {
        let book_ids = title_candidates(books, product, &title, named);
        if !book_ids.is_empty() {
            return Err(Decision::ChooseBook {
                book_ids,
                new_book: creates_book(action),
            });
        }
    }
    Ok(first)
}

/// Whether the action may record the product as a book not stored yet.
const fn creates_book(action: Action) -> bool {
    matches!(
        action,
        Action::Purchase | Action::RecordOwnership | Action::SetWish
    )
}

/// The ids of the books the user may pick: an archived book takes no product.
fn unarchived_ids<'a>(books: impl IntoIterator<Item = &'a Book>) -> Vec<String> {
    books
        .into_iter()
        .filter(|book| book.archived_at.is_none())
        .map(|book| book.id.clone())
        .collect()
}

/// Nothing names the book: the user may pick any unarchived book, or a new one when the action
/// creates books.
fn insufficient_evidence(books: &[Book], action: Action) -> Decision {
    Decision::InsufficientEvidence {
        book_ids: unarchived_ids(books),
        new_book: creates_book(action),
    }
}

/// A new book starts with the edition the user wants or owns, even without an ISBN.
fn unknown_book(request: &CatalogRequest, product: &Product, codes: Codes) -> Outcome {
    let action = request.action;
    let decision = match action {
        _ if !creates_book(action) => Decision::None,
        _ if product.title.trim().is_empty() => insufficient_evidence(&request.books, action),
        _ => Decision::CreateBook,
    };
    Outcome {
        ownership: Ownership::Unowned,
        isbns: codes.isbns,
        identifiers: codes.identifiers,
        ..Outcome::undetermined(decision)
    }
}

/// The edition evidence cannot settle on one edition.
struct Ambiguous;

/// What the product says about one active stored book.
struct Evidence<'a> {
    request: &'a CatalogRequest,
    product: &'a Product,
    book: &'a Book,
    codes: Codes,
    label: Option<String>,
    inspect_only: bool,
}

impl<'a> Evidence<'a> {
    fn outcome(self) -> Outcome {
        let book = self.book;
        let active: Vec<_> = book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .collect();
        let Ok(matched) = self.edition(&active) else {
            return Outcome {
                book_id: Some(book.id.clone()),
                ..Outcome::undetermined(Decision::ConflictingEvidence)
            };
        };
        let edition = match matched {
            EditionMatch::Recorded(edition) => Some(edition),
            _ => None,
        };
        let mut outcome = Outcome {
            ownership: matched.ownership(&active),
            wanted: edition.is_some_and(|item| item.wanted),
            unspecified_wish: book.wanted,
            book_id: Some(book.id.clone()),
            edition_id: edition.map(|item| item.id.clone()),
            decision: decision(&self, &matched, &active),
            isbns: self.codes.isbns,
            identifiers: self.codes.identifiers,
            ..Outcome::undetermined(Decision::None)
        };
        if matches!(matched, EditionMatch::Uncertain | EditionMatch::SharedLabel) {
            outcome.unknown_wish = active.iter().any(|item| item.wanted);
        } else {
            for (index, item) in active.iter().enumerate() {
                if edition.is_some_and(|current| current.id == item.id) {
                    continue;
                }
                if item.owned {
                    outcome.other_owned.push(edition_name(item, index, &active));
                } else if item.wanted {
                    outcome
                        .other_wanted
                        .push(edition_name(item, index, &active));
                }
            }
        }
        outcome
    }

    fn visible(&self, edition: &Edition) -> bool {
        !self.inspect_only || edition.archived_at.is_none()
    }

    fn cited_by(&self, edition: &Edition) -> bool {
        cites(edition, |key| self.codes.names(key))
    }

    fn has_label(&self, edition: &Edition) -> bool {
        self.label.as_ref().is_some_and(|candidate| {
            edition
                .label
                .as_deref()
                .is_some_and(|stored| same_label(candidate, &normalized(stored)))
        })
    }

    /// Compare editions only after identifying the book and ruling out shared keys and labels.
    /// An unlabelled printed code counts as an earlier edition opposite a revision, on either
    /// side; an ASIN that is no ISBN may name a digital edition and does not. This does not give
    /// the unlabelled edition a number.
    fn distinct_from(&self, stored: &Edition) -> bool {
        if self.cited_by(stored) {
            return true;
        }
        let label = stored.label.as_deref().map(normalized);
        match (self.label.as_deref(), label.as_deref()) {
            (Some(left), Some(right)) => distinct_editions(left, right),
            (Some(revision), None) => {
                printed_code(&stored.isbns, &stored.identifiers) && names_revision(revision)
            }
            (None, Some(revision)) => {
                printed_code(&self.codes.isbns, &self.codes.identifiers) && names_revision(revision)
            }
            (None, None) => false,
        }
    }

    /// A shared label can corroborate an ISBN or selection, but not overrule it. A different
    /// label conflicts only if it proves a different edition or points exclusively elsewhere.
    fn compatible_label(&self, edition: &Edition, label_identifies_candidates: bool) -> bool {
        let Some(candidate) = self.label.as_deref() else {
            return true;
        };
        if let Some(stored) = edition.label.as_deref().map(normalized) {
            if same_label(candidate, &stored) {
                return true;
            }
            if distinct_editions(candidate, &stored) {
                return false;
            }
        }
        !label_identifies_candidates
    }

    fn selectable(&self, edition: &Edition) -> bool {
        edition.archived_at.is_none() && !self.cited_by(edition)
    }

    /// A shared label narrows the choice without identifying a single edition.
    fn edition(&self, active: &[&Edition]) -> Result<EditionMatch<'a>, Ambiguous> {
        let selected = self
            .request
            .selection
            .as_ref()
            .and_then(|selection| selection.edition_id.as_deref());
        let visible = || self.book.editions.iter().filter(|item| self.visible(item));
        let mut identified = visible().filter(|item| self.codes.identify(item));
        let target = if let Some(known) = identified.next() {
            if identified.next().is_some() || selected.is_some_and(|id| id != known.id) {
                return Err(Ambiguous);
            }
            Some(known)
        } else if let Some(id) = selected.filter(|id| *id != "new") {
            Some(visible().find(|item| item.id == id).ok_or(Ambiguous)?)
        } else {
            None
        };
        let edition = if let Some(target) = target {
            let named = self.label.is_some() && visible().any(|item| self.has_label(item));
            if !self.compatible_label(target, named) {
                return Err(Ambiguous);
            }
            target
        } else {
            let mut labelled = visible().filter(|item| self.has_label(item));
            let Some(known) = labelled.next() else {
                return Ok(
                    if selected == Some("new")
                        || active.iter().all(|stored| self.distinct_from(stored))
                    {
                        EditionMatch::New
                    } else {
                        EditionMatch::Uncertain
                    },
                );
            };
            if selected == Some("new") {
                return Err(Ambiguous);
            }
            if let Some(second) = labelled.next() {
                return [known, second]
                    .into_iter()
                    .chain(labelled)
                    .any(|item| self.selectable(item))
                    .then_some(EditionMatch::SharedLabel)
                    .ok_or(Ambiguous);
            }
            known
        };
        if !self.selectable(edition) {
            return Err(Ambiguous);
        }
        Ok(EditionMatch::Recorded(edition))
    }
}

/// Two editions may carry the same label. Prefer an ISBN over an ambiguous display name.
fn edition_name(edition: &Edition, index: usize, active: &[&Edition]) -> String {
    if let Some(label) = edition.label.as_deref().map(str::trim)
        && !label.is_empty()
        && !active.iter().any(|other| {
            other.id != edition.id && other.label.as_deref().map(str::trim) == Some(label)
        })
    {
        return label.to_owned();
    }
    edition
        .isbns
        .first()
        .cloned()
        .unwrap_or_else(|| format!("版 {}", index + 1))
}

/// Failing to find a recorded edition is not proof that the product is a new one.
enum EditionMatch<'a> {
    Recorded(&'a Edition),
    New,
    Uncertain,
    SharedLabel,
}

impl EditionMatch<'_> {
    fn ownership(&self, active: &[&Edition]) -> Ownership {
        match self {
            Self::Recorded(known) if known.owned => Ownership::SameEdition,
            _ if !active.iter().any(|edition| edition.owned) => Ownership::Unowned,
            Self::Recorded(_) | Self::New => Ownership::OtherEdition,
            Self::Uncertain | Self::SharedLabel => Ownership::UnknownEdition,
        }
    }
}

fn decision(
    evidence: &Evidence<'_>,
    matched: &EditionMatch<'_>,
    editions: &[&Edition],
) -> Decision {
    let action = evidence.request.action;
    match action {
        Action::Inspect => Decision::None,
        Action::ClearUnspecifiedWish if evidence.book.wanted => Decision::ClearUnspecifiedWish,
        Action::ClearUnspecifiedWish => Decision::None,
        _ => match matched {
            EditionMatch::New if creates_book(action) => Decision::AddEdition,
            EditionMatch::New => Decision::None,
            EditionMatch::Uncertain | EditionMatch::SharedLabel => Decision::ChooseEdition {
                edition_ids: editions
                    .iter()
                    .filter(|edition| {
                        evidence.selectable(edition)
                            && evidence.compatible_label(
                                edition,
                                matches!(matched, EditionMatch::SharedLabel),
                            )
                    })
                    .map(|edition| edition.id.clone())
                    .collect(),
                new_edition: matches!(matched, EditionMatch::Uncertain) && creates_book(action),
            },
            EditionMatch::Recorded(edition) => update(
                action,
                evidence.product,
                evidence.book,
                edition,
                &evidence.codes,
            ),
        },
    }
}

fn update(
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
