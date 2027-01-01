//! Which edition of the located book a product is, and what the action may change there.
use super::choice::{creates_book, note_candidates};
use super::codes::{Codes, cites};
use super::linkage;
use super::locate::Route;
use super::publisher::{Imprint, imprint, issuer_names};
use super::update::update;
use crate::identity::{is_isbn_key, normalized};
use crate::model::{
    Action, Book, CatalogRequest, Decision, Edition, MatchReason as R, Outcome, Ownership, Product,
};
use book_props_statement::{distinct_editions, names_revision, same_label};

/// The edition evidence cannot settle on one edition.
struct Ambiguous;

/// What the product says about one active stored book.
pub(super) struct Evidence<'a> {
    pub(super) request: &'a CatalogRequest,
    pub(super) product: &'a Product,
    pub(super) book: &'a Book,
    pub(super) route: Route,
    pub(super) codes: Codes,
    pub(super) references: Codes,
    pub(super) label: Option<String>,
    pub(super) inspect_only: bool,
}

impl<'a> Evidence<'a> {
    pub(super) fn outcome(self, mut reasons: Vec<R>) -> Outcome {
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
    pub(super) fn distinct_from(&self, stored: &Edition) -> bool {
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

    pub(super) fn selectable(&self, edition: &Edition) -> bool {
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
pub(super) enum EditionMatch<'a> {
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
