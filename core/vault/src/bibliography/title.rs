//! The same non-destructive merge for an automatic lookup and a manual review.
use super::{
    Described,
    series::without_series,
    text::SEPARATOR,
    tidy_title,
    volume::{Heading, canonical},
};
use crate::identity::title_key;
use crate::model::{BibliographyRevision, Book};

fn disagrees(stored: &Heading, record: &Described) -> bool {
    if let (Some(a), Some(b)) = (&stored.volume, &record.volume)
        && canonical(a) != canonical(b)
    {
        return true;
    }
    if let (Some(a), Some(b)) = (&stored.part_title, &record.part_title) {
        return title_key(a) != title_key(b);
    }
    false
}

fn combine(stored: &Heading, record: &Described) -> String {
    // Keep the local spelling of an equivalent trailing volume (e.g. a year range).
    if let (Some(local), Some(found)) = (&stored.volume, &record.volume)
        && local != found
        && let Some(a) = stored.title.strip_suffix(local)
        && let Some(b) = record.title.strip_suffix(found)
        && title_key(a) == title_key(b)
    {
        return stored.title.clone();
    }
    let old = title_key(&stored.title);
    let new = title_key(&record.title);
    if old == new {
        return record.title.clone();
    }
    let (head, sub) = stored
        .title
        .split_once(SEPARATOR)
        .unwrap_or((&stored.title, ""));
    let part = record.title.split_once(SEPARATOR).map(|(_, part)| part);
    if old.starts_with(&new) || stored.volume.is_some() && record.volume.is_none() {
        if sub.is_empty()
            && let Some(part) = part
            && record.volume.is_none()
            && record.part_title.is_some()
            && !old.contains(&title_key(part))
            && stored.part_title.is_none()
        {
            return format!("{head}{SEPARATOR}{part}");
        }
        return stored.title.clone();
    }
    if !sub.is_empty() && !new.contains(&title_key(sub)) {
        if part.is_none() && stored.volume.is_none() {
            return format!("{}{SEPARATOR}{sub}", record.title);
        }
        return stored.title.clone();
    }
    if stored.part_title.is_some() && record.part_title.is_none() && !new.contains(&title_key(head))
    {
        return stored.title.clone();
    }
    record.title.clone()
}

pub(super) fn reconcile(
    book: &Book,
    current: &str,
    found: Option<&Described>,
    revision: &mut BibliographyRevision,
) {
    let tidied = tidy_title(current);
    let title = match found.and_then(|record| record.series.as_deref()) {
        Some(series) => without_series(&tidied, &[series]).to_owned(),
        None => tidied,
    };
    let stored = Heading::new(
        title,
        revision.volume.as_deref().or(book.volume.as_deref()),
        revision
            .part_title
            .as_deref()
            .or(book.part_title.as_deref()),
    );
    let merged = match found {
        Some(record) if disagrees(&stored, record) => {
            revision.title_conflict = Some(record.title.clone());
            return;
        }
        Some(record) => Heading::new(
            combine(&stored, record),
            stored.volume.as_deref().or(record.volume.as_deref()),
            stored
                .part_title
                .as_deref()
                .or(record.part_title.as_deref()),
        ),
        None => stored,
    };
    revision.title =
        (merged.title != book.title && !merged.title.is_empty()).then_some(merged.title);
    if book.volume.is_none() {
        revision.volume = merged.volume;
    }
    if book.part_title.is_none() {
        revision.part_title = merged.part_title;
    }
}
