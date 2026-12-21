//! Only independent observations may corroborate each other. Compare candidates by
//! confidence bands, never by adding points for repeated names, codes or editions.
use super::{
    EditionMatch, Evidence, contains_title, creates_book, listing_words_for_book, product_key,
    same_title, stored_key, unarchived_ids,
};
use crate::bibliography::name_key;
use crate::identity::{
    edition_number, is_isbn_key, listing_words, normalized, same_label, writer_keys,
};
use crate::model::{Action, Book, Decision, Edition, MatchReason as R, Product};
use crate::text::date_key;

mod uncoded;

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
    publisher: Option<String>,
    date: Option<String>,
    label: Option<String>,
}

impl Page {
    fn new(product: &Product) -> Self {
        Self {
            writers: writer_keys(&product.authors, &product.roles),
            publisher: product
                .details
                .publisher
                .as_deref()
                .map(name_key)
                .filter(|s| !s.is_empty()),
            date: product.details.published_on.as_deref().and_then(date_key),
            label: product.label.as_deref().map(normalized),
        }
    }

    fn compare(&self, edition: &Edition) -> Publication {
        let imprint = edition
            .details
            .publisher
            .as_deref()
            .map(name_key)
            .filter(|s| !s.is_empty());
        let publisher = match (&self.publisher, &imprint) {
            (Some(a), Some(b)) if a == b => Agreement::Same,
            (Some(_), Some(_)) => Agreement::Different,
            _ => Agreement::Missing,
        };
        let date = match (
            &self.date,
            edition.details.published_on.as_deref().and_then(date_key),
        ) {
            (Some(a), Some(b)) if *a == b => Agreement::Same,
            (Some(a), Some(b)) if a[..7] == b[..7] => Agreement::Partial,
            (Some(_), Some(_)) => Agreement::Different,
            _ => Agreement::Missing,
        };
        Publication {
            publisher,
            date,
            creator: imprint.is_some_and(|key| self.writers.contains(&key)),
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
    publisher: Agreement,
    date: Agreement,
    creator: bool,
    numbered: bool,
}

impl Publication {
    fn corroboration(self) -> bool {
        self.publisher == Agreement::Same
            && matches!(self.date, Agreement::Same | Agreement::Partial)
    }

    fn explain(self, reasons: &mut Vec<R>) {
        if self.publisher == Agreement::Same && !reasons.contains(&R::Publisher) {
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

// A single interior spelling edit can suggest a long title, never identify it.
// Keep the edges, digits and part markers intact even when the authors agree.
fn similar(a: &str, b: &str) -> bool {
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    if common < 2 {
        return false;
    }
    let mut left = a.chars();
    let mut right = b.chars();
    let _ = left.nth(common - 1);
    let _ = right.nth(common - 1);
    let (before_left, before_right) = (left.as_str(), right.as_str());
    let (Some(x), Some(y)) = (left.next(), right.next()) else {
        return false;
    };
    let editable = |c: char| {
        c.is_alphabetic()
            && !c.is_numeric()
            && !"上中下前後続新改増補巻編一二三四五六七八九十百千零壱弐参ivxlcdm".contains(c)
    };
    let tail =
        |l: &str, r: &str| l == r && l.chars().count() >= 2.max(7usize.saturating_sub(common));
    let (l, r) = (left.as_str(), right.as_str());
    editable(x) && editable(y) && tail(l, r)
        || editable(x) && tail(l, before_right)
        || editable(y) && tail(before_left, r)
}

struct Candidate<'a> {
    book: &'a Book,
    title: R,
    writers: Agreement,
    support: Option<Publication>,
}

impl Candidate<'_> {
    fn explain(&self, reasons: &mut Vec<R>) {
        reasons.push(self.title);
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
    fn credits(&self, book: &Book, uncoded: bool) -> Agreement {
        let stored = writer_keys(&book.authors, &book.author_roles);
        match authors(&self.writers, &stored) {
            Agreement::Different if uncoded && uncoded::joint_credit(&self.writers, &stored) => {
                Agreement::Partial
            }
            other => other,
        }
    }

    fn support(
        &self,
        book: &Book,
        title: R,
        writers: Agreement,
        full_title: bool,
    ) -> (Option<Publication>, Confidence) {
        use Confidence::{Candidate as Weak, Exact, Strong, Supported};
        if title == R::Title && writers == Agreement::Same {
            return (None, Exact);
        }
        if title == R::SimilarTitle {
            return (None, Weak);
        }
        let mut best = (None, Weak);
        for edition in book.editions.iter().filter(|e| e.archived_at.is_none()) {
            let facts = self.compare(edition);
            if facts.numbered || (book.authors.is_empty() && full_title && facts.creator) {
                return (Some(facts), Strong);
            }
            if full_title
                && writers == Agreement::Partial
                && facts.publisher == Agreement::Same
                && self
                    .label
                    .as_deref()
                    .and_then(edition_number)
                    .is_some_and(|number| {
                        edition
                            .label
                            .as_deref()
                            .and_then(|s| edition_number(&normalized(s)))
                            .is_some_and(|other| other != number)
                    })
            {
                return (Some(facts), Strong);
            }
            if title == R::Title && facts.corroboration() {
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
                let facts = self.compare(edition);
                if facts.publisher != Agreement::Same
                    || !edition.keys().any(|key| is_isbn_key(&key))
                {
                    return false;
                }
                // Matching dates are not evidence of different parts. A second
                // number may denote the very same content.
                match series_position(product, edition) {
                    Agreement::Same => return false,
                    Agreement::Different => (),
                    _ if facts.date == Agreement::Different => (),
                    _ => return false,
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

// When neither side has numbers, compare the entire credit line, including
// editors and supervisors. A supporting credit alone cannot identify a work.
fn unnumbered_copy(product: &Product, page: &Page, book: &Book) -> bool {
    if !uncoded::applies(product) || product.authors.len() != book.authors.len() {
        return false;
    }
    let mut editions = book.editions.iter().filter(|e| e.archived_at.is_none());
    let Some(edition) = editions.next() else {
        return false;
    };
    if editions.next().is_some()
        || !edition.isbns.is_empty()
        || !edition.identifiers.is_empty()
        || !crate::identity::same_authors((&product.authors, &[]), (&book.authors, &[]))
    {
        return false;
    }
    let facts = page.compare(edition);
    if facts.publisher == Agreement::Different || facts.date == Agreement::Different {
        return false;
    }
    match (&page.label, &edition.label) {
        (Some(a), Some(b)) => same_label(a, &normalized(b)),
        (None, None) => facts.publisher == Agreement::Same || !page.writers.is_empty(),
        _ => false,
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
            shared_label && page.compare(edition).publisher == Agreement::Same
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
    let uncoded = action == Action::Inspect && uncoded::applies(product);
    let main = uncoded.then(|| uncoded::main_key(product)).flatten();
    let mut choices = Vec::new();
    for book in books {
        let archived = book.archived_at.is_some();
        if archived && action == Action::Inspect {
            continue;
        }
        let stored = stored_key(book);
        let direct = same_title(book, product, key, &stored);
        let omitted =
            !direct && uncoded && product.part_title.is_none() && uncoded::numbered(book, key);
        let alternate = !direct
            && !omitted
            && uncoded
            && uncoded::alternate(book, product, key, &stored, main.as_deref());
        let title = if direct || omitted {
            R::Title
        } else if alternate
            || listing.as_ref().is_some_and(|s| contains_title(s, &stored))
            || listing_words_for_book(book).is_some_and(|s| contains_title(&s, key))
        {
            R::ListingTitle
        } else if !page.writers.is_empty() && similar(&stored, key) {
            R::SimilarTitle
        } else {
            continue;
        };
        let writers = page.credits(book, uncoded);
        if writers == Agreement::Different
            || (title == R::SimilarTitle && writers != Agreement::Same)
            || (title == R::ListingTitle && !alternate && writers != Agreement::Missing)
        {
            continue;
        }
        let exact = title == R::Title && writers == Agreement::Same;
        if archived && !exact {
            continue;
        }
        // Legacy titles may lack their part. A separately catalogued publication
        // is not evidence of ownership. Keep it for manual linking on writes.
        if action == Action::Inspect
            && title == R::Title
            && (numbered || unmatched_reference)
            && page.separate_publication(product, book, writers, unmatched_reference)
        {
            continue;
        }
        let (support, rank) = if action == Action::Inspect
            && stored == key
            && !unmatched_reference
            && writers == Agreement::Missing
            && unnumbered_copy(product, &page, book)
        {
            (None, Confidence::Supported)
        } else if unresolved_number(&page, book, unmatched_reference, numbered) {
            (None, Confidence::Candidate)
        } else {
            let original = page.support(book, title, writers, stored == key);
            if uncoded
                && (direct || omitted || alternate)
                && original.1 == Confidence::Candidate
                && let Some((facts, rank)) = uncoded::supports(
                    &page,
                    book,
                    writers,
                    title,
                    key,
                    alternate.then_some(product),
                )
            {
                (Some(facts), rank)
            } else {
                original
            }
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
        let inferred = (best.writers == Agreement::Missing && best.support.is_none())
            || best.writers == Agreement::Partial
            || best.support.is_some_and(|facts| {
                !(facts.numbered
                    || facts.creator && best.book.authors.is_empty() && best.title == R::Title)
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

impl<'a> Evidence<'a> {
    pub(super) fn publication_match(
        &self,
        active: &[&'a Edition],
        reasons: &mut Vec<R>,
    ) -> Option<EditionMatch<'a>> {
        use Confidence::{Candidate, Strong, Supported};
        if !self.inspect_only || self.product.title.is_empty() {
            return None;
        }
        let page = Page::new(self.product);
        if let [only] = active
            && uncoded::applies(self.product)
            && (reasons.contains(&R::Title) || reasons.contains(&R::ListingTitle))
            && uncoded::edition(&page, only, reasons)
        {
            page.compare(only).explain(reasons);
            reasons.push(R::InferredEdition);
            return Some(EditionMatch::Recorded(only));
        }
        if self.label.is_some() || stored_key(self.book) != product_key(self.product) {
            return None;
        }
        if let [only] = active
            && unnumbered_copy(self.product, &page, self.book)
        {
            page.compare(only).explain(reasons);
            reasons.push(R::InferredEdition);
            return Some(EditionMatch::Recorded(only));
        }
        let date = page.date.as_deref()?;
        let writers = authors(
            &page.writers,
            &writer_keys(&self.book.authors, &self.book.author_roles),
        );
        let mut choices = Vec::new();
        for &stored in active.iter().filter(|e| self.selectable(e)) {
            let facts = page.compare(stored);
            let label = stored.label.as_deref().map(normalized);
            if active.len() == 1
                && !self.codes.keys.is_empty()
                && writers == Agreement::Same
                && facts.publisher == Agreement::Different
                && label
                    .as_deref()
                    .and_then(year_label)
                    .is_some_and(|year| year < &date[..4])
            {
                reasons.extend([R::Reissue, R::InferredEdition]);
                return Some(EditionMatch::New);
            }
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
