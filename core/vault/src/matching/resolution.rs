//! Only independent observations may corroborate each other. Compare candidates by
//! confidence bands, never by adding points for repeated names, codes or editions.
use super::publisher::{Imprint, imprint, issuer_names};
use super::text::similar;
use super::{
    EditionMatch, Evidence, TitleMatch, contains_title, creates_book, listing_words_for_book,
    product_key, same_title, stored_key, unarchived_ids,
};
use crate::bibliography::name_key;
use crate::identity::{is_isbn_key, listing_words, normalized, writer_keys};
use crate::model::{Action, Book, Decision, Edition, MatchReason as R, Product};
use book_props_edition::{distinct_editions, edition_number, names_revision, same_label};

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

fn authors(left: &[String], right: &[String]) -> Agreement {
    if left.is_empty() || right.is_empty() {
        Agreement::Missing
    } else if left == right {
        Agreement::Same
    } else if left
        .iter()
        .any(|name| !name.is_empty() && right.binary_search(name).is_ok())
    {
        Agreement::Partial
    } else {
        Agreement::Different
    }
}

struct Page {
    writers: Vec<String>,
    publishers: Vec<String>,
    date: Option<String>,
    label: Option<String>,
}

impl Page {
    fn new(product: &Product) -> Self {
        Self {
            writers: writer_keys(&product.authors, &product.roles),
            publishers: issuer_names(&product.details),
            date: product.details.publication_date(),
            label: product.label.as_deref().map(normalized),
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
                self.writers.contains(&name_key(
                    name.trim_end_matches("(発売)").trim_end_matches("（発売）"),
                ))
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
    writers: Agreement,
    support: Option<Publication>,
}

impl Candidate<'_> {
    fn explain(&self, reasons: &mut Vec<R>) {
        reasons.push(match self.title {
            Heading::Full => R::Title,
            Heading::Listing => R::ListingTitle,
            Heading::Similar => R::SimilarTitle,
        });
        match self.writers {
            Agreement::Same => reasons.push(R::Authors),
            Agreement::Partial => reasons.push(R::PartialAuthors),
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
    fn matching_credits(&self, book: &Book, title: Heading) -> Option<Agreement> {
        let writers = authors(
            &self.writers,
            &writer_keys(&book.authors, &book.author_roles),
        );
        match (title, writers) {
            (_, Agreement::Different) => None,
            (Heading::Similar, _) if writers != Agreement::Same => None,
            (Heading::Listing, _) if writers != Agreement::Missing => None,
            _ => Some(writers),
        }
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
        writers: Agreement,
        full_title: bool,
        numbered: bool,
    ) -> (Option<Publication>, Confidence) {
        use Confidence::{Candidate as Weak, Exact, Strong, Supported};
        if title == Heading::Full && writers == Agreement::Same {
            return (None, Exact);
        }
        if title == Heading::Similar {
            return (None, Weak);
        }
        let mut best = (None, Weak);
        for edition in book.editions.iter().filter(|e| e.archived_at.is_none()) {
            let facts = self.compare(edition);
            if facts.numbered
                && (writers != Agreement::Missing || facts.publisher != Imprint::Different)
                || book.authors.is_empty() && full_title && facts.creator
            {
                return (Some(facts), Strong);
            }
            if full_title
                && writers == Agreement::Partial
                && facts.publisher == Imprint::Same
                && self.revision_of(edition, numbered)
            {
                return (Some(facts), Strong);
            }
            if title == Heading::Full && facts.corroboration() {
                let rank = if writers == Agreement::Partial && facts.date == Agreement::Same {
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
        writers: Agreement,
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
                    _ => unmatched_reference || writers == Agreement::Partial,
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
    let listing = listing_words(&product.title, product.identifiers.iter());
    let mut choices = Vec::new();
    for book in books {
        let archived = book.archived_at.is_some();
        if archived && action == Action::Inspect {
            continue;
        }
        let stored = stored_key(book);
        let primary = same_title(book, product, key, &stored);
        let alternate = !archived
            && !page.writers.is_empty()
            && super::alternatives(book).any(|spelling| spelling.names(product, key));
        let (title, writers) = if alternate {
            (Heading::Full, Agreement::Same)
        } else {
            let title = if primary.is_some() {
                Heading::Full
            } else if listing.as_ref().is_some_and(|s| contains_title(s, &stored))
                || listing_words_for_book(book).is_some_and(|s| contains_title(&s, key))
            {
                Heading::Listing
            } else if !page.writers.is_empty() && similar(&stored, key) {
                Heading::Similar
            } else {
                continue;
            };
            let Some(writers) = page.matching_credits(book, title) else {
                continue;
            };
            (title, writers)
        };
        if action == Action::Inspect
            && title == Heading::Listing
            && super::linkage::names_sibling(product, book)
        {
            continue;
        }
        let exact = title == Heading::Full && writers == Agreement::Same;
        if archived && !exact {
            continue;
        }
        // Legacy titles may lack their part. A separately catalogued publication
        // is not evidence of ownership. Keep it for manual linking on writes.
        if action == Action::Inspect
            && title == Heading::Full
            && (numbered || unmatched_reference)
            && page.separate_publication(product, book, writers, unmatched_reference)
        {
            continue;
        }
        let needs_choice = alternate
            && action != Action::Inspect
            && !(primary.is_some() && page.matching_credits(book, title) == Some(Agreement::Same));
        let (support, rank) =
            if needs_choice || unresolved_number(&page, book, unmatched_reference, numbered) {
                (None, Confidence::Candidate)
            } else if writers == Agreement::Partial && reissued(product, book) {
                (None, Confidence::Strong)
            } else {
                let complete = primary == Some(TitleMatch::Complete);
                page.support(book, title, writers, complete, numbered)
            };
        choices.push((
            Candidate {
                book,
                title,
                writers,
                support,
            },
            rank,
        ));
    }
    if choices.is_empty() {
        return Ok(None);
    }
    if let Some(best) = winner(&choices, Confidence::Supported) {
        let inferred = best.writers == Agreement::Missing
            && (best.support.is_none()
                || page.writers.is_empty()
                    && best.book.authors.is_empty()
                    && !numbered
                    && product.identifiers.is_empty())
            || best.writers == Agreement::Partial
            || best.support.is_some_and(|facts| {
                !(facts.numbered
                    || facts.creator && best.book.authors.is_empty() && best.title == Heading::Full)
            });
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
/// name of its paperback collection to the title, and a new commentator to the writers.
pub(super) fn reissued(product: &Product, book: &Book) -> bool {
    let mut active = book.editions.iter().filter(|e| e.archived_at.is_none());
    let (Some(edition), None) = (active.next(), active.next()) else {
        return false;
    };
    let page = Page::new(product);
    page.label.as_deref().is_none_or(str::is_empty)
        && !(product.isbns.is_empty() && product.identifiers.is_empty())
        && page.date.as_deref().is_some_and(|date| {
            edition
                .label
                .as_deref()
                .map(normalized)
                .as_deref()
                .and_then(year_label)
                .is_some_and(|year| year < &date[..4])
        })
        && imprint(&page.publishers, edition) == Imprint::Different
        && matches!(
            authors(
                &page.writers,
                &writer_keys(&book.authors, &book.author_roles)
            ),
            Agreement::Same | Agreement::Partial
        )
        && (same_title(book, product, &product_key(product), &stored_key(book))
            == Some(TitleMatch::Complete)
            || super::linkage::reissues_title(product, book))
}

/// The only book the product [reissues](reissued) under a title that adds a collection name.
pub(super) fn reissue<'a>(
    books: &'a [Book],
    product: &Product,
    reasons: &mut Vec<R>,
) -> Option<&'a Book> {
    let mut found = books
        .iter()
        .filter(|book| book.archived_at.is_none() && reissued(product, book));
    let book = found.next().filter(|_| found.next().is_none())?;
    let writers = authors(
        &writer_keys(&product.authors, &product.roles),
        &writer_keys(&book.authors, &book.author_roles),
    );
    reasons.extend([
        R::ListingTitle,
        if writers == Agreement::Same {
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
        let writers = authors(
            &page.writers,
            &writer_keys(&self.book.authors, &self.book.author_roles),
        );
        let mut choices = Vec::new();
        for &stored in active.iter().filter(|e| self.selectable(e)) {
            let facts = page.compare(stored);
            let label = stored.label.as_deref().map(normalized);
            let companion = matches!(label.as_deref(), Some("特別版" | "限定版" | "通常版"))
                && writers == Agreement::Same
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
            } else if unnumbered
                && matches!(writers, Agreement::Same | Agreement::Partial)
                && facts.corroboration()
            {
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
