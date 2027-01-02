//! Reading a listing without a matching identifier.
//!
//! Compare the work before comparing editions. A conflicting volume, part or writer cannot be
//! outweighed by a publisher or a date shared across a series. Rank the remaining books using
//! the best reading of the listing against each book; two readings of one book never compete.
//! Only corroborated, unambiguous matches can name a book. Nothing here authorizes a write: the
//! caller leaves the book to the user.

mod listing;
mod publication;
mod title;

use super::choice::{creates_book, unarchived_ids};
use super::credits::{Credit, credit};
use super::edition::{EditionMatch, Evidence};
use super::heading::{Spelling, main_heading, product_key};
use super::names::names;
use super::publisher::{Imprint, imprint, issuer_names, joint_imprint};
use super::text;
use listing::Page;
use publication::{When, labels_conflict, when};
use text::{folded, format, label_year, length, ordinal, same_statement, season, spelled};
use title::{CORE, Overlap, Title, TitleSignals};

use crate::bibliography::{same_heading, volume_apart};
use crate::identity::is_isbn_key;
use crate::model::{Action, Book, Decision, Edition, IdentifierKind, MatchReason as R, Product};
use book_props_statement::{names_revision, same_label};

/// Five-fold validation grouped by heading. Scores below OFFER do not compete;
/// a strong match must also lead the best reading of every other work.
const OFFER: f64 = -1.75;
const IDENTIFY: f64 = 2.0;
const MARGIN: f64 = 1.0;
/// The points an edition needs to be named, and its lead over the next edition.
const EDITION: i32 = 2;

impl Title {
    fn of(product: &Product) -> Self {
        Self::new(
            &main_heading(&product.title),
            product.volume.as_deref(),
            product.part_title.as_deref(),
        )
    }

    fn stored(spelling: Spelling<'_>) -> Self {
        Self::new(
            &main_heading(spelling.title),
            spelling.volume,
            spelling.part,
        )
    }
}

/// The edition a product states: in its label, or in its title, as `業界地図 2025年版`.
pub(super) fn product_label(product: &Product) -> Option<String> {
    let label = product.label.as_deref().map(folded);
    label.or_else(|| Title::of(product).label)
}

/// The edition a record states: in its label, or in the title of a book with no other edition, as
/// `灰色城綺譚 完全版`.
pub(super) fn stated_label(book: &Book, edition: &Edition) -> Option<String> {
    edition.label.as_deref().map(folded).or_else(|| {
        let mut active = book.editions.iter().filter(|e| e.archived_at.is_none());
        active
            .nth(1)
            .is_none()
            .then(|| Title::new(&book.title, book.volume.as_deref(), None).label)
            .flatten()
    })
}

/// How the edition a product states differs from the one a record states.
pub(super) enum Contrast {
    /// Both state an edition, and not the same one.
    Stated,
    /// Only the product names a revision, which the record may predate or leave out.
    Revision,
    /// Only the record names a revision, which the product may predate or leave out.
    Revised,
}

impl Contrast {
    /// Compare the edition that [`product_label`] gives with the one the record states.
    pub(super) fn of(product: Option<&str>, book: &Book, edition: &Edition) -> Option<Self> {
        let stored = stated_label(book, edition);
        match (product, stored.as_deref()) {
            (Some(_), Some(_)) => {
                labels_conflict(product, stored.as_deref()).then_some(Self::Stated)
            }
            (Some(label), None) => names_revision(label).then_some(Self::Revision),
            (None, Some(label)) => names_revision(label).then_some(Self::Revised),
            (None, None) => None,
        }
    }
}

/// Reuse the volume, year and part parser, not the candidate score, for
/// explicit references. Credits alone cannot corroborate a format link.
pub(super) fn supports_reference(product: &Product, heading: &str, book: &Book) -> bool {
    let stored = Spelling::primary(book);
    supports_title(product, heading, stored)
        && credit(
            &names(&product.people()),
            &issuer_names(&product.details),
            book,
            &stored.people(),
        ) != Credit::Conflict
}

fn supports_title(product: &Product, heading: &str, stored: Spelling<'_>) -> bool {
    let key = stored.key();
    if same_heading(heading, &key) {
        return true;
    }
    if let Some(apart) = volume_apart(stored.title, stored.part, heading) {
        return supports_title(product, heading, stored.apart(&apart));
    }
    if let Some(product) = product.volume_apart(&key) {
        return supports_title(&product, &product_key(&product), stored);
    }
    Title::of(product).supports_reference(&Title::stored(stored))
}

/// Whether the product has the title of the book, or adds only the name of a collection.
pub(super) fn reissues_title(product: &Product, book: &Book) -> bool {
    let title = Title::of(product);
    let stored = Title::stored(Spelling::primary(book));
    title.reissues(&stored)
        || title
            .shelved(&stored)
            .is_some_and(|(title, stored)| title.reissues(stored))
}

/// Tells the books that a series numbers otherwise than the product: other volumes of a set whose
/// titles may leave the volume out.
pub(super) fn numbered_apart(product: &Product) -> impl Fn(&Book) -> bool {
    let page = Page::new(product);
    move |book| page.other_number(book)
}

/// The maker of the recorded editions heads the listing and a name of its own follows the title,
/// as `北社 架空RPG 黒い街` beside `架空RPG`. Every edition must already have an ASIN of its own:
/// without one, the listing may be the book under a longer name.
pub(super) fn names_sibling(product: &Product, book: &Book) -> bool {
    let listing = Title::of(product);
    let stored = Title::stored(Spelling::primary(book));
    let Some((lead, rest)) = listing.around(&stored) else {
        return false;
    };
    let maker = [lead.concat()];
    let mut active = book
        .editions
        .iter()
        .filter(|edition| edition.archived_at.is_none())
        .peekable();
    !maker[0].is_empty()
        && active.peek().is_some()
        && active.all(|edition| {
            imprint(&maker, edition) == Imprint::Same
                && edition
                    .identifiers
                    .iter()
                    .any(|id| id.kind == IdentifierKind::AmazonAsin)
        })
        && !rest.iter().any(|word| CORE.contains(&word.as_str()))
        && rest.iter().any(|word| {
            // Latin words may be a model number.
            !word.is_ascii() && length(word) >= 3 && !text::describes_goods(word)
        })
}

/// What the product and one stored book share, field by field.
#[derive(Clone, Copy)]
struct Signals {
    title: TitleSignals,
    /// Only the listing calls the book the core manual: neither the label of the edition nor a
    /// series of it that the listing names says so.
    manual: bool,
    /// No active edition can have the product's revision or language.
    different_edition: bool,
    /// The maker appears alongside the heading, not in a separate publisher field.
    maker: bool,
    /// Only supporting roles are listed or the matched name is a supporting credit.
    supporting: bool,
    credit: Credit,
    collective_heading: bool,
    joint: bool,
    imprint: Imprint,
    when: When,
    /// Both edition statements agree, including an explicit name with no number.
    numbered: bool,
}

/// A stored book the product may be, with what they share and how likely it is the book.
struct Candidate<'a> {
    book: &'a Book,
    signals: Signals,
    score: f64,
    /// A warning can offer a choice, but never win by score.
    warning: bool,
}

impl<'a> Candidate<'a> {
    fn consider(book: &'a Book, signals: Signals) -> Option<Self> {
        let score = signals.score();
        let warning = signals.warning();
        if score < OFFER && !warning {
            return None;
        }
        Some(Self {
            book,
            signals,
            score,
            warning: warning
                || signals.title.part_apart
                || signals.imprint == Imprint::Different && !signals.credit.shared(),
        })
    }

    fn rank(&self, other: &Self) -> std::cmp::Ordering {
        other
            .warning
            .cmp(&self.warning)
            .then_with(|| self.score.total_cmp(&other.score))
    }

    fn better(self, other: Self) -> Self {
        if other.rank(&self).is_gt() {
            other
        } else {
            self
        }
    }

    /// A missing byline is not a shared credit. For a fully anonymous, uncoded
    /// publication check the *one* active edition before even the label shortcut.
    fn corroborated(&self, page: &Page<'_>, unique: bool) -> bool {
        let facts = &self.signals;
        if facts.supporting {
            return facts.credit.shared() && (facts.numbered || facts.imprint == Imprint::Same);
        }
        if !facts.credit.absent() {
            return true;
        }
        if facts.imprint != Imprint::Same && !facts.when.dated() && !facts.numbered {
            return false;
        }
        if facts.credit != Credit::Anonymous {
            return true;
        }
        let mut editions = self
            .book
            .editions
            .iter()
            .filter(|e| e.archived_at.is_none());
        if editions.clone().any(|e| e.keys().next().is_some()) {
            return true;
        }
        let Some(edition) = editions.next() else {
            return false;
        };
        if !unique || editions.next().is_some() {
            return false;
        }
        // The maker printed in a game listing corroborates the work, not its edition.
        if facts.maker && facts.title.heading {
            return true;
        }
        let label = stated_label(self.book, edition);
        let publisher = imprint(&page.imprints, edition);
        facts.title.exact
            && publisher != Imprint::Different
            && page
                .date
                .as_deref()
                .zip(edition.details.publication_date())
                .is_none_or(|(a, b)| a == b || (a.len() == 7 || b.len() == 7) && a[..7] == b[..7])
            && match (page.label.as_deref(), label.as_deref()) {
                (None, None) => publisher == Imprint::Same,
                (Some(a), Some(b)) => same_label(a, b),
                _ => false,
            }
    }
}

/// Facts from the winning reading that an edition can rely on, independent of its explanation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Basis {
    exact: bool,
    listing: bool,
    maker: bool,
    credit: Credit,
}

impl Basis {
    pub(super) fn work_only(self) -> bool {
        self.credit == Credit::Anonymous && self.maker
    }
}

impl Candidate<'_> {
    fn basis(&self) -> Basis {
        let t = &self.signals.title;
        Basis {
            exact: t.exact,
            listing: t.named_part || t.abridged || t.heading || t.parallel,
            maker: self.signals.maker,
            credit: self.signals.credit,
        }
    }

    fn explain(&self, reasons: &mut Vec<R>) {
        let basis = self.basis();
        let title = &self.signals.title;
        if basis.exact {
            reasons.push(R::Title);
        } else if basis.listing {
            reasons.push(R::ListingTitle);
        } else if title.body.dice.max(title.full.dice) >= 0.5 {
            reasons.push(R::SimilarTitle);
        }
        match basis.credit {
            Credit::Exact | Credit::Same => reasons.push(R::Authors),
            Credit::Partial | Credit::Respelled => reasons.push(R::PartialAuthors),
            _ => {}
        }
        explain_publication(self.signals.imprint, self.signals.when, reasons);
    }
}

fn explain_publication(imprint: Imprint, when: When, reasons: &mut Vec<R>) {
    let mut add = |reason: R| {
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    };
    if imprint == Imprint::Same {
        add(R::Publisher);
    }
    match when {
        When::Day => add(R::SameDay),
        When::Month => add(R::SameMonth),
        _ => {}
    }
}

/// The books the product may be. Another number in the same series tells another volume, yet a
/// write still offers the book of this very title: a new edition may take a number of its own
/// without naming itself one.
fn candidates<'a>(
    page: &Page<'_>,
    books: &'a [Book],
    action: Action,
) -> impl Iterator<Item = Candidate<'a>> {
    books
        .iter()
        .filter(|book| book.archived_at.is_none())
        .filter_map(move |book| page.candidate(book, books))
        .filter(move |candidate| {
            action != Action::Inspect && candidate.signals.title.exact
                || !page.other_number(candidate.book)
        })
}

/// The stored book the product names, the books to offer when none stands out, or none.
pub(super) fn locate<'a>(
    books: &'a [Book],
    product: &Product,
    action: Action,
    reasons: &mut Vec<R>,
) -> Result<Option<(&'a Book, Basis)>, Decision> {
    let page = Page::new(product);
    if page.title.key.is_empty() {
        return Ok(None);
    }
    let mut candidates: Vec<_> = candidates(&page, books, action).collect();
    candidates.sort_by(|left, right| right.rank(left));
    let Some(best) = candidates.first() else {
        return Ok(None);
    };
    let next = candidates
        .get(1)
        .filter(|other| !other.warning)
        .map_or(f64::NEG_INFINITY, |next| next.score);
    if !best.warning
        && best.score >= IDENTIFY
        && best.corroborated(&page, candidates.len() == 1)
        && best.score - next >= MARGIN
        && !(best.signals.title.exact && page.missing_volume(best.book, books))
    {
        best.explain(reasons);
        reasons.push(R::InferredBook);
        return Ok(Some((best.book, best.basis())));
    }
    Err(offer(&candidates, action, reasons))
}

/// Leave the books to the user.
fn offer(candidates: &[Candidate<'_>], action: Action, reasons: &mut Vec<R>) -> Decision {
    if let [only] = candidates {
        only.explain(reasons);
    } else {
        reasons.push(R::CompetingBooks);
    }
    Decision::ChooseBook {
        book_ids: unarchived_ids(candidates.iter().map(|candidate| candidate.book)),
        new_book: creates_book(action),
    }
}

/// What the title tells of a product whose number no book has: the book it revises, or the books
/// to offer. An unmatched number is not a license to infer a book from similarity, so the title
/// must be the whole heading of the book, the volume included, with at most notes or the names of
/// its series and collection beside it. Only an ISBN of its own, which `numbered` tells, sets a
/// revision apart from the editions the book has.
pub(super) fn titled<'a>(
    books: &'a [Book],
    product: &Product,
    numbered: bool,
    action: Action,
    reasons: &mut Vec<R>,
) -> Result<Option<&'a Book>, Decision> {
    let page = Page::new(product);
    if page.title.key.is_empty() {
        return Ok(None);
    }
    let (revised, mut choices): (Vec<_>, Vec<_>) = candidates(&page, books, action)
        .filter(|candidate| {
            let title = &candidate.signals.title;
            title.exact && !title.part_apart || title.version
        })
        .partition(|candidate| numbered && revises(&page, candidate, books));
    if let [only] = revised.as_slice() {
        only.explain(reasons);
        explain_publication(Imprint::Same, When::Unknown, reasons);
        reasons.push(R::InferredBook);
        return Ok(Some(only.book));
    }
    if revised.is_empty() {
        choices.retain(|candidate| candidate.signals.credit.compatible());
    } else {
        choices = revised;
    }
    if choices.is_empty() {
        return Ok(None);
    }
    Err(offer(&choices, action, reasons))
}

/// Whether the product is a revision of the candidate: a shared writer and the same publishing
/// house, and a revision contrast with every active ISBN.
fn revises(page: &Page<'_>, candidate: &Candidate<'_>, books: &[Book]) -> bool {
    let different = |edition: &Edition| {
        Contrast::of(page.label.as_deref(), candidate.book, edition).is_some()
            && edition.keys().any(|key| is_isbn_key(&key))
    };
    let mut active = candidate
        .book
        .editions
        .iter()
        .filter(|edition| edition.archived_at.is_none());
    candidate.signals.credit.shared()
        && active
            .clone()
            .any(|edition| imprint(&page.imprints, edition) == Imprint::Same)
        && active.all(different)
        && !page.missing_volume(candidate.book, books)
}

/// Both sides state a value and the values differ.
fn differ<T: PartialEq>(left: Option<T>, right: Option<T>) -> bool {
    left.is_some() && right.is_some() && left != right
}

/// How one stored edition fits the product.
struct Fit<'a> {
    edition: &'a Edition,
    /// A different edition number or year, dates two years or more apart, or another format.
    conflict: bool,
    points: i32,
    imprint: Imprint,
    when: When,
    label: bool,
    /// Both state labels that name no common edition, as `第3版` and `新版`: one may be another
    /// name of the other, but nothing tells that it is. A label within the other, as `増補` in
    /// `増補版` or `特装版` in `小冊子付き特装版`, names the same one, but `2024年度` leaves open
    /// which part of the year it is beside `2024年度春期`.
    unmatched: bool,
    /// The edition's label names a revision.
    revision: bool,
    /// The listing names a revision and the edition states none: its record may leave out the
    /// edition the listing numbers.
    unnumbered: bool,
}

/// The edition of an inferred book the product is, a new one when every edition contradicts it,
/// or none known.
pub(super) fn edition<'a>(
    evidence: &Evidence<'a>,
    basis: Basis,
    active: &[&'a Edition],
    reasons: &mut Vec<R>,
) -> EditionMatch<'a> {
    let product = evidence.product;
    let page = Page::new(product);
    let recorded = Title::stored(Spelling::primary(evidence.book));
    let title = page
        .title
        .shelved(&recorded)
        .map_or(&page.title, |(title, _)| title);
    let clipped = page
        .label
        .is_none()
        .then(|| page.clipped_label(active))
        .flatten();
    let label = page.label.as_deref().or(clipped.as_deref());
    let number = label.and_then(ordinal);
    // A shared publisher cannot identify a revision when the listing gives
    // neither a revision nor a date, even if it is the only recorded edition.
    let revised = label.is_some_and(names_revision);
    // The book title, or the volume that records the edition, can name a single unlabelled
    // edition, not every edition filed under the same heading.
    let unlabelled = active.len() == 1 && active[0].label.is_none();
    let heading = unlabelled.then(|| Title::new(&evidence.book.title, None, None));
    let embedded = unlabelled
        .then(|| stated_label(evidence.book, active[0]))
        .flatten();
    let embedded = embedded.as_deref();
    let fits: Vec<Fit<'a>> = active
        .iter()
        .copied()
        .filter(|edition| evidence.selectable(edition))
        .map(|edition| {
            let explicit = edition.label.as_deref().map(folded);
            let stored = explicit.as_deref().or(embedded);
            let stored_number = stored.and_then(ordinal);
            let stored_format = stored.and_then(format).or_else(|| {
                edition
                    .series
                    .iter()
                    .find_map(|series| format(&folded(&series.name)))
            });
            let named = number.is_some() && number == stored_number;
            // `付` spells `付き`, as `別冊付特装版` for `別冊付き特装版`.
            let unmatched = !named
                && label.zip(stored).is_some_and(|(label, stored)| {
                    let (label, stored) =
                        (label.replace("付き", "付"), stored.replace("付き", "付"));
                    let part = label_year(&label) == label_year(&stored)
                        && season(&label) != season(&stored);
                    part || !label.contains(&stored)
                        && !stored.contains(&label)
                        && !same_statement(&label, &stored)
                });
            let when = when(page.date.as_deref(), edition);
            // A catalogue month may date a later printing. A listing without
            // a label could still be the recorded revision, not its predecessor.
            let possible_reprint = label.is_none()
                && stored.is_some_and(names_revision)
                && edition.details.published_month.is_some();
            let conflict = labels_conflict(label, stored)
                || differ(title.format, stored_format)
                || when.conflict() && !possible_reprint;
            let mut imprint = imprint(&page.imprints, edition);
            if !conflict
                && imprint == Imprint::Different
                && active.len() == 1
                && (basis.exact
                    || basis.listing
                        && heading.as_ref().is_some_and(|stored| {
                            spelled(&title.words, &stored.key)
                                || title.clips_subtitle(
                                    stored,
                                    Overlap::of(&title.grams, &stored.grams),
                                )
                        }))
                && basis.credit.shared()
                && joint_imprint(&evidence.request.books, edition, &page.imprints)
            {
                imprint = Imprint::Same;
            }
            Fit {
                edition,
                conflict,
                points: imprint.points() + when.points() + if named { 2 } else { 0 },
                imprint,
                when,
                label: named,
                unmatched,
                revision: stored.is_some_and(names_revision),
                unnumbered: revised && stored.is_none(),
            }
        })
        .collect();
    let mut open: Vec<&Fit<'a>> = fits.iter().filter(|fit| !fit.conflict).collect();
    open.sort_by_key(|fit| std::cmp::Reverse(fit.points));
    // A publisher that differs, as the current name of a renamed one, yields only to the same day.
    // A store's release day and the catalogue month can describe different printings.
    // Two distinct catalogue months alone give no such evidence of a common edition.
    let alone = |fit: &Fit<'_>| {
        open.len() == 1
            && (!matches!(fit.when, When::Near | When::Apart)
                || fit.when == When::Apart
                    && fit.imprint == Imprint::Same
                    && (fit.edition.details.published_month.is_some()
                        != product.details.published_month.is_some())
                    && basis.credit.shared()
                    && (fit.revision == revised
                        || label.is_some() && !fit.unmatched && !fit.unnumbered))
            && (fit.imprint != Imprint::Different || fit.when == When::Day)
            && (fit.points > 0 || !fit.revision && !revised)
    };
    // Which revision an edition that states none is takes a date to tell.
    if let Some(best) = open.first()
        && !best.when.conflict()
        && (!best.unmatched || best.when == When::Day)
        && (!best.revision || revised || page.date.is_some())
        && (!best.unnumbered || best.when.points() > 0)
        // Even one ISBN on the shelf need not be the edition in the store.
        // Without a date or edition statement on either side the publisher
        // identifies the work, not the printing.
        && (!unlabelled
            || best.edition.isbns.is_empty()
            || label.is_some()
            || embedded.is_some()
            || page.date.is_some()
            || best.edition.details.published_on.is_some()
            || best.edition.details.published_month.is_some()
            || evidence.book.volume.as_deref().is_some_and(|v| text::year_volume(&folded(v))))
        && (alone(best)
            || best.points >= EDITION
                && best.when != When::Apart
                && open
                    .get(1)
                    .is_none_or(|next| best.points - next.points >= EDITION))
    {
        if best.label && !reasons.contains(&R::EditionLabel) {
            reasons.push(R::EditionLabel);
        }
        explain_publication(best.imprint, best.when, reasons);
        reasons.push(R::InferredEdition);
        return EditionMatch::Recorded(best.edition);
    }
    if open.is_empty() {
        reasons.push(R::InferredEdition);
        return EditionMatch::New;
    }
    if open.len() > 1 {
        reasons.push(R::CompetingEditions);
    }
    EditionMatch::Uncertain
}
