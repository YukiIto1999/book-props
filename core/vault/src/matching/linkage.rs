//! Linking a product without any identifier to a stored book, on inspection only.
//!
//! Compare the work before comparing editions. A conflicting volume, part or writer cannot be
//! outweighed by a publisher or a date shared across a series. Rank the remaining books using
//! the best reading of the listing against each book; two readings of one book never compete.
//! Only corroborated, unambiguous matches can name a book. Nothing here authorizes a write.

mod credits;
mod forms;
mod listing;
mod publication;
mod text;
mod title;

use credits::Credit;
use listing::Page;
use publication::{Imprint, When, imprint, joint_imprint, labels_conflict, when};
use text::{folded, format, ordinal, same_statement, spelled};
use title::{Overlap, Title, TitleSignals};

use super::{EditionMatch, Evidence, creates_book, unarchived_ids};
use crate::identity::names_revision;
use crate::model::{Action, Book, Decision, Edition, MatchReason as R, Product};

/// Five-fold validation grouped by heading. Scores below OFFER do not compete;
/// a strong match must also lead the best reading of every other work.
const OFFER: f64 = -1.75;
const IDENTIFY: f64 = 2.0;
const MARGIN: f64 = 1.0;
/// The points an edition needs to be named, and its lead over the next edition.
const EDITION: i32 = 2;

/// Whether the product carries no code of its own or of its work.
pub(super) fn applies(product: &Product) -> bool {
    product.isbns.is_empty()
        && product.identifiers.is_empty()
        && product.work_isbns.is_empty()
        && product.work_references.is_empty()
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
    credit: Credit,
    joint: bool,
    imprint: Imprint,
    when: When,
    /// The product states the edition number this edition, or the title of its book, states.
    numbered: bool,
}

/// A stored book the product may be, with what they share and how likely it is the book.
struct Candidate<'a> {
    book: &'a Book,
    signals: Signals,
    score: f64,
}

impl Candidate<'_> {
    fn explain(&self, reasons: &mut Vec<R>) {
        let title = &self.signals.title;
        if title.exact {
            reasons.push(R::Title);
        } else if title.named_part || title.abridged || title.heading || title.parallel {
            reasons.push(R::ListingTitle);
        } else if title.body.dice.max(title.full.dice) >= 0.5 {
            reasons.push(R::SimilarTitle);
        }
        match self.signals.credit {
            Credit::Same => reasons.push(R::Authors),
            Credit::Partial | Credit::Surname => reasons.push(R::PartialAuthors),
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

/// The stored book the product names, the books to offer when none stands out, or none.
pub(super) fn locate<'a>(
    books: &'a [Book],
    product: &Product,
    action: Action,
    reasons: &mut Vec<R>,
) -> Result<Option<&'a Book>, Decision> {
    let title = Title::new(
        &product.title,
        product.volume.as_deref(),
        product.part_title.as_deref(),
    );
    if title.key.is_empty() {
        return Ok(None);
    }
    let page = Page::new(product, &title);
    let mut candidates: Vec<Candidate<'a>> = books
        .iter()
        .filter(|book| book.archived_at.is_none())
        .filter_map(|book| page.candidate(&title, book, books))
        .collect();
    candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    let Some(best) = candidates.first() else {
        return Ok(None);
    };
    let next = candidates
        .get(1)
        .map_or(f64::NEG_INFINITY, |next| next.score);
    if best.score >= IDENTIFY && best.score - next >= MARGIN {
        best.explain(reasons);
        reasons.push(R::InferredBook);
        return Ok(Some(best.book));
    }
    if candidates.len() == 1 {
        best.explain(reasons);
    } else {
        reasons.push(R::CompetingBooks);
    }
    Err(Decision::ChooseBook {
        book_ids: unarchived_ids(candidates.iter().map(|candidate| candidate.book)),
        new_book: creates_book(action),
    })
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
    /// `増補版` or `特装版` in `小冊子付き特装版`, names the same one.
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
    active: &[&'a Edition],
    reasons: &mut Vec<R>,
) -> EditionMatch<'a> {
    let product = evidence.product;
    let title = Title::new(
        &product.title,
        product.volume.as_deref(),
        product.part_title.as_deref(),
    );
    let page = Page::new(product, &title);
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
        .then(|| Title::new(&evidence.book.title, evidence.book.volume.as_deref(), None).label)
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
                    !label.contains(&stored)
                        && !stored.contains(&label)
                        && !same_statement(&label, &stored)
                });
            let when = when(page.date.as_deref(), edition);
            let conflict = labels_conflict(label, stored)
                || differ(title.format, stored_format)
                || when.conflict()
                || embedded.is_none() && evidence.distinct_from(edition);
            let mut imprint = imprint(&page.imprints, edition);
            if !conflict
                && imprint == Imprint::Different
                && active.len() == 1
                && (reasons.contains(&R::Title)
                    || reasons.contains(&R::ListingTitle)
                        && heading.as_ref().is_some_and(|stored| {
                            spelled(&title.words, &stored.key)
                                || title.clips_subtitle(
                                    stored,
                                    Overlap::of(&title.grams, &stored.grams),
                                )
                        }))
                && (reasons.contains(&R::Authors) || reasons.contains(&R::PartialAuthors))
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
    // A date months apart, as of another printing, neither names an edition nor rules one out.
    let alone = |fit: &Fit<'_>| {
        open.len() == 1
            && !matches!(fit.when, When::Near | When::Apart)
            && (fit.imprint != Imprint::Different || fit.when == When::Day)
            && (fit.points > 0 || !fit.revision && !revised)
    };
    // Which revision an edition that states none is takes a date to tell.
    if let Some(best) = open.first()
        && (!best.unmatched || best.when == When::Day)
        && (!best.revision || revised || page.date.is_some())
        && (!best.unnumbered || best.when.points() > 0)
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
