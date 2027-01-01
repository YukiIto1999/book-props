//! Only independent observations may corroborate each other. Compare candidates by
//! confidence bands, never by adding points for repeated names, codes or editions.
use super::choice::{creates_book, unarchived_ids};
use super::credits::{Credit, credit, names_writer};
use super::edition::{EditionMatch, Evidence};
use super::heading::{
    Spelling, TitleMatch, alternatives, listing_of, product_key, same_title, stored_key,
};
use super::names::{Likeness, Name, Role, names};
use super::publisher::{Imprint, imprint, issuer_names};
use super::text::similar;
use crate::identity::{Listing, is_isbn_key, normalized};
use crate::model::{Action, Book, Decision, Edition, MatchReason as R, Product};
use book_props_statement::{distinct_editions, edition_number, names_revision, same_label};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Confidence {
    Candidate,
    Supported,
    Strong,
    Exact,
}

// One supporting observation is not a safe margin between plausible alternatives.
fn winner<T>(items: &[(T, Confidence)], confidence: Confidence) -> Option<&T> {
    let (index, (best, rank)) = items
        .iter()
        .enumerate()
        .max_by_key(|(_, (_, rank))| *rank)?;
    if *rank < confidence {
        return None;
    }
    items
        .iter()
        .enumerate()
        .all(|(i, (_, other))| {
            i == index
                || matches!(
                    (rank, other),
                    (
                        Confidence::Exact,
                        Confidence::Candidate | Confidence::Supported
                    ) | (Confidence::Strong, Confidence::Candidate)
                )
        })
        .then_some(best)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Agreement {
    Missing,
    Different,
    Partial,
    Same,
}

struct Page {
    people: Vec<Name>,
    publishers: Vec<String>,
    date: Option<String>,
    label: Option<String>,
}

impl Page {
    fn new(product: &Product) -> Self {
        Self {
            people: names(&product.people()),
            publishers: issuer_names(&product.details),
            date: product.details.publication_date(),
            label: product.label.as_deref().map(normalized),
        }
    }

    /// How the writers agree. A side that credits only people who helped tells nobody who wrote it.
    fn credit(&self, book: &Book) -> Credit {
        let stored = Spelling::primary(book).people();
        match (
            names_writer(&self.people, &stored),
            names_writer(&stored, &self.people),
        ) {
            (true, true) => credit(&self.people, &self.publishers, book, &stored),
            (false, false) => Credit::Anonymous,
            _ => Credit::Missing,
        }
    }

    fn compare(&self, edition: &Edition) -> Publication {
        let date = match (&self.date, edition.details.publication_date()) {
            (Some(a), Some(b)) if *a == b && a.len() == 10 => Agreement::Same,
            (Some(a), Some(b)) if a[..7] == b[..7] => Agreement::Partial,
            (Some(_), Some(_)) => Agreement::Different,
            _ => Agreement::Missing,
        };
        Publication {
            publisher: imprint(&self.publishers, edition),
            date,
            // A creator must be credited by name, not merely share a publisher's lineage.
            creator: edition.details.publishers().next().is_some_and(|name| {
                let publisher = Name::new(name, Role::Writer);
                self.people
                    .iter()
                    .any(|person| person.tells() && person.likeness(&publisher) == Likeness::Same)
            }),
            numbered: self.label.as_ref().is_some_and(|label| {
                edition_number(label).is_some()
                    && edition
                        .label
                        .as_deref()
                        .is_some_and(|s| same_label(label, &normalized(s)))
            }),
        }
    }
}

#[derive(Clone, Copy)]
struct Publication {
    publisher: Imprint,
    date: Agreement,
    creator: bool,
    numbered: bool,
}

impl Publication {
    fn corroboration(self) -> bool {
        self.publisher == Imprint::Same && matches!(self.date, Agreement::Same | Agreement::Partial)
    }

    fn explain(self, reasons: &mut Vec<R>) {
        if self.publisher == Imprint::Same && !reasons.contains(&R::Publisher) {
            reasons.push(R::Publisher);
        }
        let date = match self.date {
            Agreement::Same => R::SameDay,
            Agreement::Partial => R::SameMonth,
            _ => return,
        };
        if !reasons.contains(&date) {
            reasons.push(date);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Heading {
    Full,
    Listing,
    Similar,
}

struct Candidate<'a> {
    book: &'a Book,
    title: Heading,
    credit: Credit,
    support: Option<Publication>,
}

impl Candidate<'_> {
    /// Whether the match rests on inference, which may show the book and never writes to it.
    /// `coded` tells that the product has a number of its own.
    fn inferred(&self, coded: bool) -> bool {
        match self.credit {
            Credit::Exact => false,
            // With nobody to compare, an edition number or the publisher as the writer settles the
            // book; on a product without a number of its own, even that only suggests it.
            Credit::Missing | Credit::Anonymous => {
                self.credit == Credit::Anonymous && !coded
                    || !self.support.is_some_and(|facts| {
                        facts.numbered
                            || facts.creator
                                && self.book.authors.is_empty()
                                && self.title == Heading::Full
                    })
            }
            _ => true,
        }
    }

    fn explain(&self, reasons: &mut Vec<R>) {
        reasons.push(match self.title {
            Heading::Full => R::Title,
            Heading::Listing => R::ListingTitle,
            Heading::Similar => R::SimilarTitle,
        });
        match self.credit {
            Credit::Exact => reasons.push(R::Authors),
            Credit::Same | Credit::Partial | Credit::Respelled => reasons.push(R::PartialAuthors),
            _ => (),
        }
        if let Some(facts) = self.support {
            if facts.creator && self.book.authors.is_empty() {
                reasons.push(R::CreatorImprint);
            }
            if facts.numbered {
                reasons.push(R::EditionLabel);
            }
            facts.explain(reasons);
        }
    }
}

impl Page {
    /// The agreement that leaves a book under such a title a candidate. Writers that cannot be
    /// compared, as a name in kanji and one in katakana, rule out no book of the same title.
    fn matching_credit(&self, book: &Book, title: Heading) -> Option<Credit> {
        let credit = self.credit(book);
        let fits = match title {
            Heading::Full => !matches!(credit, Credit::Conflict | Credit::Clash),
            Heading::Listing => credit.absent(),
            Heading::Similar => credit == Credit::Exact,
        };
        fits.then_some(credit)
    }

    /// A revision may add or drop a co-author. The side without a label predates the
    /// revision only when an ISBN sets it apart: a record may just leave the edition out.
    fn revision_of(&self, edition: &Edition, numbered: bool) -> bool {
        let stored = edition.label.as_deref().map(normalized);
        match (self.label.as_deref(), stored.as_deref()) {
            (Some(a), Some(b)) => distinct_editions(a, b),
            (Some(revision), None) => {
                names_revision(revision) && edition.keys().any(|key| is_isbn_key(&key))
            }
            (None, Some(revision)) => names_revision(revision) && numbered,
            (None, None) => false,
        }
    }

    fn support(
        &self,
        book: &Book,
        title: Heading,
        credit: Credit,
        full_title: bool,
        numbered: bool,
    ) -> (Option<Publication>, Confidence) {
        use Confidence::{Candidate as Weak, Exact, Strong, Supported};
        if title == Heading::Full && credit == Credit::Exact {
            return (None, Exact);
        }
        if title == Heading::Similar {
            return (None, Weak);
        }
        let mut best = (None, Weak);
        for edition in book.editions.iter().filter(|e| e.archived_at.is_none()) {
            let facts = self.compare(edition);
            if facts.numbered && (credit.shared() || facts.publisher != Imprint::Different)
                || book.authors.is_empty() && full_title && facts.creator
            {
                return (Some(facts), Strong);
            }
            if full_title
                && credit.shared()
                && facts.publisher == Imprint::Same
                && self.revision_of(edition, numbered)
            {
                return (Some(facts), Strong);
            }
            if title == Heading::Full && facts.corroboration() {
                let rank = if credit.shared() && facts.date == Agreement::Same {
                    Strong
                } else {
                    Supported
                };
                if rank > best.1 {
                    best = (Some(facts), rank);
                }
            }
        }
        best
    }
}

// A collection name alone spans many books. Only compare the assigned
// position inside the same numbered collection, not unrelated shelf numbers.
fn series_position(product: &Product, edition: &Edition) -> Agreement {
    fn position(text: &str) -> Option<(&str, &str)> {
        let (name, number) = text.split_once(';')?;
        (!name.trim().is_empty() && number.contains(|c: char| c.is_ascii_digit()))
            .then_some((name.trim(), number.trim()))
    }
    let Some((name, number)) = product.series.as_deref().and_then(position) else {
        return Agreement::Missing;
    };
    let mut result = Agreement::Missing;
    for entry in &edition.series {
        let Some((other, value)) = position(&entry.name) else {
            continue;
        };
        if normalized(name) != normalized(other) {
            continue;
        }
        if normalized(number) == normalized(value) {
            return Agreement::Same;
        }
        result = Agreement::Different;
    }
    result
}

impl Page {
    fn separate_publication(
        &self,
        product: &Product,
        book: &Book,
        credit: Credit,
        unmatched_reference: bool,
    ) -> bool {
        let mut editions = book
            .editions
            .iter()
            .filter(|e| e.archived_at.is_none())
            .peekable();
        editions.peek().is_some()
            && editions.all(|edition| {
                // Publication dates distinguish releases, not volumes.
                if series_position(product, edition) != Agreement::Different
                    || !edition.keys().any(|key| is_isbn_key(&key))
                    || imprint(&self.publishers, edition) != Imprint::Same
                {
                    return false;
                }
                let stored = edition.label.as_deref().map(normalized);
                match (self.label.as_deref(), stored.as_deref()) {
                    (Some(a), Some(b)) => same_label(a, b),
                    (None, None) => true,
                    _ => unmatched_reference || credit != Credit::Exact && !credit.absent(),
                }
            })
    }
}

// At this point no key identified a record. Some catalogues drop the volume
// from every title in a set, even when both volumes have the same edition label.
fn unresolved_number(page: &Page, book: &Book, unmatched_reference: bool, numbered: bool) -> bool {
    if !unmatched_reference && !numbered {
        return false;
    }
    book.editions
        .iter()
        .filter(|e| e.archived_at.is_none())
        .any(|edition| {
            if !edition.keys().any(|key| is_isbn_key(&key)) {
                return false;
            }
            if unmatched_reference {
                return true;
            }
            let shared_label = match (&page.label, &edition.label) {
                (None, None) => true,
                (Some(a), Some(b)) => same_label(a, &normalized(b)),
                _ => false,
            };
            shared_label && imprint(&page.publishers, edition) == Imprint::Same
        })
}

pub(super) fn resolve<'a>(
    books: &'a [Book],
    product: &Product,
    key: &str,
    action: Action,
    unmatched_reference: bool,
    numbered: bool,
    reasons: &mut Vec<R>,
) -> Result<Option<&'a Book>, Decision> {
    if key.is_empty() {
        return Ok(None);
    }
    let page = Page::new(product);
    let named = page.people.iter().any(Name::tells);
    let listing = Listing::of(&product.title, product.identifiers.iter());
    let mut choices = Vec::new();
    for book in books {
        let archived = book.archived_at.is_some();
        if archived && action == Action::Inspect {
            continue;
        }
        let stored = stored_key(book);
        let primary = same_title(book, product, key, &stored);
        let alternate = !archived
            && named
            && alternatives(book).any(|spelling| spelling.names(key, &page.people));
        let (title, credit) = if alternate {
            (Heading::Full, Credit::Exact)
        } else {
            let title = if primary.is_some() {
                Heading::Full
            } else if listing.as_ref().is_some_and(|name| name.contains(&stored))
                || listing_of(book).is_some_and(|name| name.contains(key))
            {
                Heading::Listing
            } else if named && similar(&stored, key) {
                Heading::Similar
            } else {
                continue;
            };
            let Some(credit) = page.matching_credit(book, title) else {
                continue;
            };
            (title, credit)
        };
        if action == Action::Inspect
            && title == Heading::Listing
            && super::linkage::names_sibling(product, book)
        {
            continue;
        }
        let exact = title == Heading::Full && credit == Credit::Exact;
        if archived && !exact {
            continue;
        }
        // Legacy titles may lack their part. A separately catalogued publication
        // is not evidence of ownership. Keep it for manual linking on writes.
        if action == Action::Inspect
            && title == Heading::Full
            && (numbered || unmatched_reference)
            && page.separate_publication(product, book, credit, unmatched_reference)
        {
            continue;
        }
        let needs_choice = alternate
            && action != Action::Inspect
            && !(primary.is_some() && page.credit(book) == Credit::Exact);
        let (support, rank) =
            if needs_choice || unresolved_number(&page, book, unmatched_reference, numbered) {
                (None, Confidence::Candidate)
            } else if credit != Credit::Exact && reissued(product, book) {
                (None, Confidence::Strong)
            } else {
                let complete = primary == Some(TitleMatch::Complete);
                page.support(book, title, credit, complete, numbered)
            };
        choices.push((
            Candidate {
                book,
                title,
                credit,
                support,
            },
            rank,
        ));
    }
    if choices.is_empty() {
        return Ok(None);
    }
    if let Some(best) = winner(&choices, Confidence::Supported) {
        let inferred = best.inferred(numbered || !product.identifiers.is_empty());
        if !inferred || action == Action::Inspect {
            best.explain(reasons);
            if inferred {
                reasons.push(R::InferredBook);
            }
            return Ok(Some(best.book));
        }
    }
    if let [(only, _)] = choices.as_slice() {
        only.explain(reasons);
    } else {
        reasons.push(R::CompetingBooks);
    }
    Err(Decision::ChooseBook {
        book_ids: unarchived_ids(choices.iter().map(|(c, _)| c.book)),
        new_book: creates_book(action),
    })
}

fn year_label(label: &str) -> Option<&str> {
    let (year, suffix) = label.split_once("年版")?;
    let suffix = suffix.trim();
    (year.len() == 4
        && year.bytes().all(|c| c.is_ascii_digit())
        && (suffix.is_empty() || suffix.starts_with('(') && suffix.ends_with(')')))
    .then_some(year)
}

/// Another publisher's later release of the only edition, which a year names. A store may add the
/// name of its collection to the title, and a new commentator to the writers.
pub(super) fn reissued(product: &Product, book: &Book) -> bool {
    let mut active = book.editions.iter().filter(|e| e.archived_at.is_none());
    let (Some(edition), None) = (active.next(), active.next()) else {
        return false;
    };
    let page = Page::new(product);
    let label = edition.label.as_deref().map(normalized);
    page.label.as_deref().is_none_or(str::is_empty)
        && released_later(
            &page,
            product,
            edition,
            label.as_deref().and_then(year_label),
        )
        && page.credit(book).shared()
        && gives_title(product, &product_key(product), book)
}

/// Whether the product gives the whole title of the book, with at most the name of its series or
/// of a collection added.
fn gives_title(product: &Product, heading: &str, book: &Book) -> bool {
    same_title(book, product, heading, &stored_key(book)) == Some(TitleMatch::Complete)
        || super::linkage::reissues_title(product, book)
}

/// Whether another publisher released the product in a later year than the one given.
fn released_later(page: &Page, product: &Product, edition: &Edition, year: Option<&str>) -> bool {
    !(product.isbns.is_empty() && product.identifiers.is_empty())
        && page
            .date
            .as_deref()
            .is_some_and(|date| year.is_some_and(|year| year < &date[..4]))
        && imprint(&page.publishers, edition) == Imprint::Different
}

/// The only book whose title the product gives with nothing but a collection name added. A new
/// writer, or a series recorded for the book, which may be another collection, needs another
/// publisher to have released the product in a later year. This tells the book only: the edition
/// is compared as if the title had no collection name.
pub(super) fn collected<'a>(
    books: &'a [Book],
    product: &Product,
    reasons: &mut Vec<R>,
) -> Option<&'a Book> {
    let page = Page::new(product);
    let heading = product_key(product);
    let mut found = books.iter().filter_map(|book| {
        if book.archived_at.is_some() {
            return None;
        }
        // Others wrote most books of a library: tell so before reading the title.
        let credit = page.credit(book);
        if !credit.shared() || !gives_title(product, &heading, book) {
            return None;
        }
        let mut active = book.editions.iter().filter(|e| e.archived_at.is_none());
        let known = credit == Credit::Exact && active.clone().all(|e| e.series.is_empty())
            || reissued(product, book)
            || active.next().is_some_and(|edition| {
                let details = &edition.details;
                let date = details
                    .published_on
                    .as_deref()
                    .or(details.published_month.as_deref());
                active.next().is_none()
                    && released_later(&page, product, edition, date.and_then(|d| d.get(..4)))
            });
        known.then_some((book, credit))
    });
    let (book, credit) = found.next().filter(|_| found.next().is_none())?;
    reasons.extend([
        R::ListingTitle,
        if credit == Credit::Exact {
            R::Authors
        } else {
            R::PartialAuthors
        },
        R::InferredBook,
    ]);
    Some(book)
}

impl<'a> Evidence<'a> {
    pub(super) fn publication_match(
        &self,
        active: &[&'a Edition],
        reasons: &mut Vec<R>,
    ) -> Option<EditionMatch<'a>> {
        use Confidence::{Candidate, Strong, Supported};
        if !self.inspect_only || self.product.title.is_empty() || self.label.is_some() {
            return None;
        }
        if reissued(self.product, self.book) {
            reasons.extend([R::Reissue, R::InferredEdition]);
            return Some(EditionMatch::New);
        }
        let page = Page::new(self.product);
        page.date.as_ref()?;
        if same_title(
            self.book,
            self.product,
            &product_key(self.product),
            &stored_key(self.book),
        ) != Some(TitleMatch::Complete)
        {
            return None;
        }
        let credit = page.credit(self.book);
        let mut choices = Vec::new();
        for &stored in active.iter().filter(|e| self.selectable(e)) {
            let facts = page.compare(stored);
            let label = stored.label.as_deref().map(normalized);
            let companion = matches!(label.as_deref(), Some("特別版" | "限定版" | "通常版"))
                && credit == Credit::Exact
                && facts.corroboration()
                && !stored.isbns.is_empty()
                && !self.codes.isbns.is_empty();
            let creator = active.len() == 1
                && facts.creator
                && !self.codes.keys.is_empty()
                && matches!(facts.date, Agreement::Missing | Agreement::Same);
            let unnumbered =
                label.is_none() && stored.keys().next().is_none() && self.codes.isbns.is_empty();
            let rank = if companion || (unnumbered && creator) {
                Supported
            } else if unnumbered && credit.shared() && facts.corroboration() {
                if facts.date == Agreement::Same {
                    Strong
                } else {
                    Supported
                }
            } else {
                Candidate
            };
            choices.push(((stored, facts, companion), rank));
        }
        let Some(&(edition, facts, companion)) = winner(&choices, Supported) else {
            if choices.len() > 1 {
                reasons.push(R::CompetingEditions);
            }
            return None;
        };
        if companion {
            reasons.push(R::Companion);
        }
        facts.explain(reasons);
        reasons.push(R::InferredEdition);
        Some(EditionMatch::Recorded(edition))
    }
}
