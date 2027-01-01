//! Matching a product to a stored book and edition, and deciding the state change.

mod credits;
mod linkage;
mod names;
mod publisher;
mod resolution;
mod text;
use crate::bibliography::{before_known_series, credited, heading_key};
use crate::identity::{
    added_identifiers, canonical_isbns, identifier_key, identity_keys, is_isbn_key, names_edition,
    normalize_identifiers, normalized,
};
use crate::model::MatchReason as R;
use crate::model::{
    Action, AuthorRole, Book, CatalogRequest, Decision, Details, Edition, EditionIdentifier,
    EditionPatch, IdentifierKind, Outcome, Ownership, Product, Selection, SeriesEntry,
};
use book_props_statement::{distinct_editions, edition_number, names_revision, same_label};
use credits::same_writers;
use names::{Name, names};
use publisher::{Imprint, imprint, issuer_names};
use std::borrow::Cow;

/// The product's ISBNs and other identifiers in canonical form, and the keys they name editions
/// by.
struct Codes {
    isbns: Vec<String>,
    identifiers: Vec<EditionIdentifier>,
    keys: Vec<String>,
}

impl Codes {
    fn new(isbns: &[String], identifiers: &[EditionIdentifier]) -> Result<Self, Decision> {
        let isbns = canonical_isbns(isbns).map_err(|input| Decision::InvalidIsbn {
            input: input.to_owned(),
        })?;
        let identifiers = normalize_identifiers(identifiers).map_err(|identifier| {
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

    /// Other formats of the work, each named by an ISBN, an EAN or an ASIN: a magazine or legacy
    /// book code names no edition to refer to.
    fn references(isbns: &[String], identifiers: &[EditionIdentifier]) -> Result<Self, Decision> {
        if let Some(code) = identifiers.iter().find(|code| !names_edition(code.kind)) {
            return Err(Decision::InvalidIdentifier {
                identifier_kind: code.kind,
                input: code.value.clone(),
            });
        }
        Self::new(isbns, identifiers)
    }

    fn names(&self, key: &str) -> bool {
        self.keys.iter().any(|known| known == key)
    }

    /// Whether one of the edition's ISBNs or identifiers names the product.
    fn identify(&self, edition: &Edition) -> bool {
        edition.keys().any(|key| self.names(&key))
    }

    /// Follow one edge in either direction. Two references to an absent
    /// third product are not a link between these two editions.
    fn related(&self, references: &Self, edition: &Edition) -> bool {
        !references.keys.is_empty() && references.identify(edition)
            || edition
                .work_references
                .iter()
                .filter_map(identifier_key)
                .any(|key| self.names(&key))
    }

    fn into_references(mut self) -> Vec<EditionIdentifier> {
        self.identifiers
            .extend(self.isbns.into_iter().map(|value| EditionIdentifier {
                kind: IdentifierKind::Ean,
                value,
            }));
        self.identifiers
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

/// Notes the titles of the books the product may be that are owned or wanted, for an outcome that
/// settles none of them: a user who cannot tell which one the listing is still learns that one is
/// on the shelf or on the list.
fn note_candidates<'a>(outcome: &mut Outcome, books: impl IntoIterator<Item = &'a Book>) {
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

/// Nothing but a title names the product: no writer, no code, and no publisher with a date.
fn sparse(product: &Product, codes: &Codes, title: &str) -> bool {
    let named = !title.is_empty() && names(&product.people()).iter().any(Name::tells);
    let publication = !title.is_empty()
        && product.details.publishers().next().is_some()
        && product.details.publication_date().is_some();
    !named && codes.keys.is_empty() && !publication
}

/// In an ISBD heading the parallel title ends before the subtitle.
/// A trailing volume belongs to both titles. Keep any other distinguishing
/// digits (versions, dates, etc.) unless the main title already states them.
fn main_heading(title: &str) -> Cow<'_, str> {
    let Some((main, rest)) = title.split_once(" = ") else {
        return title.into();
    };
    let (parallel, subtitle) = rest.split_at(rest.find(" : ").unwrap_or(rest.len()));
    if main.is_ascii()
        || !parallel.is_ascii()
        || !parallel.bytes().any(|b| b.is_ascii_alphabetic())
        || parallel.contains('=')
        || crate::identity::title_edition(parallel).is_some()
    {
        return title.into();
    }
    let (translation, volume) = parallel
        .rsplit_once(' ')
        .filter(|(_, last)| {
            let digits = last
                .split_at_checked(4)
                .filter(|(prefix, _)| prefix.eq_ignore_ascii_case("vol."))
                .map_or(*last, |(_, number)| number);
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
        })
        .map_or((parallel, ""), |(name, _)| (name, &parallel[name.len()..]));
    let numbers = |c: char| !c.is_ascii_digit();
    if translation
        .split(numbers)
        .any(|n| !n.is_empty() && !main.split(numbers).any(|m| m == n))
    {
        return title.into();
    }
    if volume.is_empty() && subtitle.is_empty() {
        main.into()
    } else {
        format!("{main}{volume}{subtitle}").into()
    }
}

/// One way the work is written. An alternative belongs to a single live ISBN:
/// never borrow the heading of one record and the writers of another.
#[derive(Clone, Copy)]
struct Spelling<'a> {
    title: &'a str,
    volume: Option<&'a str>,
    part: Option<&'a str>,
    authors: &'a [String],
    roles: &'a [AuthorRole],
    source: Option<&'a Edition>,
}

impl<'a> Spelling<'a> {
    fn primary(book: &'a Book) -> Self {
        Self {
            title: &book.title,
            volume: book.volume.as_deref(),
            part: book.part_title.as_deref(),
            authors: &book.authors,
            roles: &book.author_roles,
            source: None,
        }
    }

    fn key(self) -> String {
        heading_key(&main_heading(self.title), self.volume, self.part)
    }

    fn people(self) -> Vec<Name> {
        names(&credited(self.authors, self.roles))
    }

    fn names(self, title: &str, people: &[Name]) -> bool {
        self.key() == title && same_writers(&self.people(), people)
    }
}

fn alternatives(book: &Book) -> impl Iterator<Item = Spelling<'_>> {
    let main = Spelling::primary(book);
    book.editions
        .iter()
        .filter(|e| e.archived_at.is_none())
        .flat_map(move |edition| {
            edition
                .alternates
                .iter()
                .filter(|a| edition.isbns.contains(&a.isbn))
                .flat_map(move |a| {
                    let base = Spelling {
                        source: Some(edition),
                        ..main
                    };
                    let heading = Spelling {
                        title: a.title.as_deref().unwrap_or(main.title),
                        volume: main.volume.or(a.volume.as_deref()),
                        part: main.part.or(a.part_title.as_deref()),
                        ..base
                    };
                    let bylined = |spelling| Spelling {
                        authors: &a.authors,
                        roles: &a.author_roles,
                        ..spelling
                    };
                    // A store may use the local title and the library's byline, or vice versa.
                    [
                        a.title.is_some().then_some(heading),
                        (!a.authors.is_empty()).then(|| bylined(base)),
                        (a.title.is_some() && !a.authors.is_empty()).then(|| bylined(heading)),
                    ]
                    .into_iter()
                    .flatten()
                })
        })
}

fn stored_key(book: &Book) -> String {
    Spelling::primary(book).key()
}

fn product_key(product: &Product) -> String {
    heading_key(
        &main_heading(&product.title),
        product.volume.as_deref(),
        product.part_title.as_deref(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TitleMatch {
    Complete,
    OmittedPart,
}

/// Only this candidate's active editions can explain a series appended to a store title.
fn same_title(book: &Book, product: &Product, key: &str, stored: &str) -> Option<TitleMatch> {
    if stored == key {
        return Some(TitleMatch::Complete);
    }
    // Dropping a catalogue-only part must still leave the same volume.
    let without_part = book
        .volume
        .as_deref()
        .filter(|_| book.part_title.is_some())
        .map(|volume| heading_key(&main_heading(&book.title), Some(volume), None));
    if product.part_title.is_none() && without_part.as_deref() == Some(key) {
        return Some(TitleMatch::OmittedPart);
    }
    // The key puts the volume *after* the series. Only the stem can rule
    // out a book before we know which suffix, if any, belongs to it.
    let short = without_part.as_deref().unwrap_or(stored);
    let stem = volume_suffix(short).map_or(short, |(stem, _)| stem);
    if stem.is_empty() || !key.starts_with(stem) {
        return None;
    }
    book.editions
        .iter()
        .filter(|edition| edition.archived_at.is_none())
        .flat_map(|edition| &edition.series)
        .filter_map(|series| before_known_series(&product.title, &series.name))
        .find_map(|title| {
            // Normalization may have read the series itself as a part or
            // its code as a volume. Do not put it back into the heading.
            let suffix = &product.title[title.len()..];
            let volume = product
                .volume
                .as_deref()
                .filter(|&v| !suffix.contains(v) || title.contains(v));
            let part = product.part_title.as_deref().filter(|&p| title.contains(p));
            let stripped = heading_key(&main_heading(title), volume, part);
            if stripped == stored {
                Some(TitleMatch::Complete)
            } else if part.is_none() && without_part.as_deref() == Some(stripped.as_str()) {
                Some(TitleMatch::OmittedPart)
            } else {
                None
            }
        })
}

/// A listing may surround a complete title with a brand and a model number. This is only
/// evidence for asking the user, never for identifying a book or changing an edition.
fn contains_title(listing: &str, key: &str) -> bool {
    // A volume or model number alone isn't an embedded book title.
    if key.chars().all(|c| c.is_numeric()) {
        return false;
    }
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

/// Keep the volume separate from the stem for corroboration, not for lookup.
/// `1` isn't a prefix of `10`, nor `Ⅰ` of `Ⅱ` after width folding.
fn volume_suffix(key: &str) -> Option<(&str, &str)> {
    let number = |c: char| c.is_ascii_digit() || "ivxlcdm".contains(c);
    if let Some((stem, part)) = key.strip_suffix(')').and_then(|s| s.rsplit_once('('))
        && (matches!(part, "上" | "中" | "下" | "前" | "後")
            || !part.is_empty() && part.chars().all(number))
    {
        return Some((stem, part));
    }
    let stem = key.trim_end_matches(number);
    (!stem.is_empty() && stem != key).then(|| (stem, &key[stem.len()..]))
}

fn contradictory_volume(stored: &str, title: &str) -> bool {
    match (volume_suffix(stored), volume_suffix(title)) {
        (Some((a, x)), Some((b, y))) => a == b && x != y,
        _ => false,
    }
}

/// A format selector may group different volumes. Check the heading
/// independently, even when the reference and the writer both agree.
fn corroborated(book: &Book, product: &Product, title: &str) -> bool {
    let stored = stored_key(book);
    !stored.is_empty()
        && !contradictory_volume(&stored, title)
        && (linkage::supports_reference(product, book) || {
            let people = names(&product.people());
            alternatives(book).any(|spelling| spelling.names(title, &people))
        })
}

fn listing_words_for_book(book: &Book) -> Option<String> {
    crate::identity::listing_words(
        &book.title,
        book.editions
            .iter()
            .filter(|e| e.archived_at.is_none())
            .flat_map(|e| &e.identifiers),
    )
}

/// Only a corroborated format link can identify a related edition. The
/// statistical comparison is confined to an unnumbered inspection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Direct,
    Format,
    Bibliography(linkage::Basis),
}

fn locate_book<'a>(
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
                    || alternatives(book).any(|spelling| spelling.key() == title))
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

/// The edition evidence cannot settle on one edition.
struct Ambiguous;

/// What the product says about one active stored book.
struct Evidence<'a> {
    request: &'a CatalogRequest,
    product: &'a Product,
    book: &'a Book,
    route: Route,
    codes: Codes,
    references: Codes,
    label: Option<String>,
    inspect_only: bool,
}

impl<'a> Evidence<'a> {
    fn outcome(self, mut reasons: Vec<R>) -> Outcome {
        let book = self.book;
        let active: Vec<_> = book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .collect();
        let Ok(matched) = self.edition(&active, &mut reasons) else {
            let mut outcome = Outcome {
                book_id: Some(book.id.clone()),
                ..Outcome::undetermined(Decision::ConflictingEvidence)
            };
            note_candidates(&mut outcome, [book]);
            return outcome;
        };
        let edition = match matched {
            EditionMatch::Recorded(edition) => Some(edition),
            _ => None,
        };
        let mut outcome = Outcome {
            reasons,
            ownership: matched.ownership(&active),
            wanted: edition.is_some_and(|item| item.wanted),
            unspecified_wish: book.wanted,
            book_id: Some(book.id.clone()),
            edition_id: edition.map(|item| item.id.clone()),
            decision: decision(&self, &matched, &active),
            isbns: self.codes.isbns,
            identifiers: self.codes.identifiers,
            work_references: self.references.into_references(),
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

    /// Whether the label tells the edition: another publisher gives the same label, as `新装版`,
    /// to an edition of its own.
    fn named_by_label(&self, edition: &Edition) -> bool {
        self.has_label(edition)
            && imprint(&issuer_names(&self.product.details), edition) != Imprint::Different
    }

    /// Compare editions only after identifying the book and ruling out shared keys and labels.
    /// The side without a label predates a revision named on the other side only when it has an
    /// ISBN and the revision has a key of its own. Without the revision's key, the side without
    /// a label may be that revision: a record may leave the edition out, as the National Diet
    /// Library does for the original edition a translation follows.
    fn distinct_from(&self, stored: &Edition) -> bool {
        if self.cited_by(stored) {
            return true;
        }
        let label = stored.label.as_deref().map(normalized);
        match (self.label.as_deref(), label.as_deref()) {
            (Some(left), Some(right)) => distinct_editions(left, right),
            (Some(revision), None) => {
                names_revision(revision)
                    && !self.codes.keys.is_empty()
                    && stored.keys().any(|key| is_isbn_key(&key))
            }
            (None, Some(revision)) => {
                names_revision(revision)
                    && self.codes.keys.iter().any(|key| is_isbn_key(key))
                    && stored.keys().next().is_some()
            }
            (None, None) => false,
        }
    }

    /// Only a unique compatible reference identifies the content. A reference
    /// to an earlier revision or to another labelled edition still names the work.
    fn referenced_edition(&self, active: &[&'a Edition]) -> Option<&'a Edition> {
        let mut matches = active.iter().copied().filter(|edition| {
            self.codes.related(&self.references, edition)
                && self.selectable(edition)
                && !self.distinct_from(edition)
                && match &self.label {
                    Some(_) => self.has_label(edition),
                    None => !edition
                        .label
                        .as_deref()
                        .is_some_and(|s| names_revision(&normalized(s))),
                }
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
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
    fn edition(
        &self,
        active: &[&'a Edition],
        reasons: &mut Vec<R>,
    ) -> Result<EditionMatch<'a>, Ambiguous> {
        if let Route::Bibliography(basis) = self.route
            && basis.work_only()
        {
            return Ok(EditionMatch::Uncertain);
        }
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
            let named = self.label.is_some() && visible().any(|item| self.named_by_label(item));
            if !self.compatible_label(target, named) {
                return Err(Ambiguous);
            }
            target
        } else if self.route == Route::Format
            && let Some(referenced) = self.referenced_edition(active)
        {
            referenced
        } else {
            let mut labelled = visible().filter(|item| self.named_by_label(item));
            let Some(known) = labelled.next() else {
                if let Route::Bibliography(basis) = self.route {
                    return Ok(linkage::edition(self, basis, active, reasons));
                }
                if selected.is_none()
                    && let Some(inferred) = self.publication_match(active, reasons)
                {
                    return Ok(inferred);
                }
                if selected != Some("new")
                    && !active.iter().all(|stored| self.distinct_from(stored))
                {
                    return Ok(EditionMatch::Uncertain);
                }
                if creates_book(self.request.action)
                    && visible().any(|stored| {
                        stored.archived_at.is_some()
                            && self.codes.related(&self.references, stored)
                            && !self.distinct_from(stored)
                    })
                {
                    return Err(Ambiguous);
                }
                return Ok(EditionMatch::New);
            };
            if selected == Some("new") {
                return Err(Ambiguous);
            }
            if let Some(second) = labelled.next() {
                reasons.push(R::CompetingEditions);
                return [known, second]
                    .into_iter()
                    .chain(labelled)
                    .any(|item| self.selectable(item))
                    .then_some(EditionMatch::SharedLabel)
                    .ok_or(Ambiguous);
            }
            if !reasons.contains(&R::EditionLabel) {
                reasons.push(R::EditionLabel);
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
