//! The same non-destructive merge for an automatic lookup and a manual review: the stored title
//! keeps its spelling and gains only a volume or part it lacks, and the record's own spelling of
//! the heading is kept apart, for matching. A record that names another volume or part than the
//! book describes another book: it speaks for none of the book's text and is reported instead.
use serde::{Deserialize, Serialize};

use super::{
    Described,
    series::source_title,
    text::SEPARATOR,
    volume::{Heading, canonical},
};
use crate::identity::title_key;
use crate::model::{BibliographyRevision, Book};

/// Whether a volume or part names another one than the stored heading does.
pub(super) fn conflicts(stored: &Heading, volume: Option<&str>, part: Option<&str>) -> bool {
    if let (Some(a), Some(b)) = (&stored.volume, volume)
        && canonical(a) != canonical(b)
    {
        return true;
    }
    if let (Some(a), Some(b)) = (&stored.part_title, part) {
        return title_key(a) != title_key(b);
    }
    false
}

fn disagrees(stored: &Heading, record: &Described) -> bool {
    conflicts(
        stored,
        record.volume.as_deref(),
        record.part_title.as_deref(),
    )
}

/// A snapshot of the heading. Earlier pending lookups stored only the title as `value`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BookHeading {
    #[serde(rename = "value")]
    pub(super) title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) volume: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) part_title: Option<String>,
}

impl BookHeading {
    pub(super) fn new(book: &Book, revision: &BibliographyRevision) -> Self {
        Self {
            title: revision.title.clone().unwrap_or_else(|| book.title.clone()),
            volume: revision.volume.clone().or_else(|| book.volume.clone()),
            part_title: revision
                .part_title
                .clone()
                .or_else(|| book.part_title.clone()),
        }
    }

    /// The heading as a record compares with it: without the series the record states.
    pub(super) fn of(&self, record: Option<&Described>) -> Heading {
        let title = source_title(
            &self.title,
            record.and_then(|found| found.series.as_deref()),
        );
        Heading::new(title, self.volume.as_deref(), self.part_title.as_deref())
    }

    /// Whether a record names another volume or part than the book.
    pub(super) fn contradicted_by(&self, record: &Described) -> bool {
        disagrees(&self.of(Some(record)), record)
    }
}

/// How a conflict names the volume or part a record describes: its title, or, without one, the
/// volume and part alone.
pub(super) fn conflict(record: &Described) -> String {
    if !record.title.is_empty() {
        return record.title.clone();
    }
    [record.volume.as_deref(), record.part_title.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(SEPARATOR)
}

/// How a record writes the heading of a book it agrees with: the record's title reconciled with
/// the stored one, with the volume and part either names. `None` when it names another volume or
/// part.
pub(super) fn record_heading(stored: &Heading, record: &Described) -> Option<Heading> {
    (!record.title.is_empty() && !disagrees(stored, record)).then(|| {
        Heading::new(
            record.title.clone(),
            stored.volume.as_deref().or(record.volume.as_deref()),
            stored
                .part_title
                .as_deref()
                .or(record.part_title.as_deref()),
        )
    })
}

/// The stored title with the volume and part a record adds to it; a blank title takes the
/// record's. Only fill parts blank both at registration and now. A manual review takes
/// its snapshot from the current book, so it may recover missing parts from the title.
pub(super) fn reconcile(
    book: &Book,
    original: &BookHeading,
    current: &str,
    found: Option<&Described>,
    revision: &mut BibliographyRevision,
) {
    // A structured field already present in the note need not be repeated in
    // its display title. It still constrains which catalogue heading may match.
    let fill_volume = original.volume.is_none() && book.volume.is_none();
    let fill_part = original.part_title.is_none() && book.part_title.is_none();
    let title = source_title(current, found.and_then(|record| record.series.as_deref()));
    let mut stored = Heading::new(title, None, None);
    if let Some(volume) = revision.volume.as_ref().or(book.volume.as_ref()) {
        stored.volume = Some(volume.clone());
    }
    if let Some(part) = revision.part_title.as_ref().or(book.part_title.as_ref()) {
        stored.part_title = Some(part.clone());
    }
    let merged = match found {
        Some(record) => Heading::new(
            if stored.title.trim().is_empty() {
                record.title.clone()
            } else {
                stored.title
            },
            if fill_volume {
                stored.volume.as_deref().or(record.volume.as_deref())
            } else {
                None
            },
            if fill_part {
                stored
                    .part_title
                    .as_deref()
                    .or(record.part_title.as_deref())
            } else {
                None
            },
        ),
        None => stored,
    };
    revision.title =
        (merged.title != book.title && !merged.title.is_empty()).then_some(merged.title);
    if fill_volume {
        revision.volume = merged.volume;
    }
    if fill_part {
        revision.part_title = merged.part_title;
    }
}
