//! Additional evidence for inspection only. Never override an identifier,
//! supply a missing revision, or authorize a write.
use super::{Agreement, Confidence, Page, Publication, R, year_label};
use crate::bibliography::heading_key;
use crate::identity::{distinct_editions, normalized, same_label, title_key};
use crate::model::{Book, Edition, Product};

pub(super) fn applies(product: &Product) -> bool {
    product.isbns.is_empty()
        && product.identifiers.is_empty()
        && product.work_isbns.is_empty()
        && product.work_references.is_empty()
}

fn sole(book: &Book) -> Option<&Edition> {
    let mut editions = book.editions.iter().filter(|e| e.archived_at.is_none());
    let first = editions.next()?;
    editions.next().is_none().then_some(first)
}

fn without_collection(title: &str) -> Option<&str> {
    let (main, note) = title.strip_suffix(')')?.rsplit_once(" (")?;
    (note.ends_with("文庫")
        || note.ends_with("ブックス")
        || note.ends_with("シリーズ")
        || note.ends_with(" RPG")
        || note.starts_with('[') && note.ends_with(']'))
    .then_some(main)
}

// Require the entire credit pair, not an arbitrary substring of a name.
pub(super) fn joint_credit(writers: &[String], stored: &[String]) -> bool {
    let [a, b] = stored else { return false };
    writers.iter().any(|name| {
        name.split_once('と')
            .is_some_and(|(l, r)| (l == a && r == b) || (l == b && r == a))
    })
}

// A printed heading can already contain the part name stored in its own
// field. Only the same volume without a subtitle can omit that suffix.
pub(super) fn numbered(book: &Book, key: &str) -> bool {
    let (Some(volume), Some(part)) = (&book.volume, &book.part_title) else {
        return false;
    };
    let Some(stem) = book.title.strip_suffix(part) else {
        return false;
    };
    heading_key(stem.trim_end_matches([' ', ':']), Some(volume), None) == key
}

// A catalogue may put the rules system before the title, and a seller
// after it. Keep the complete individual title and require the imprint.
// Never remove a free-form suffix, in particular a volume or expansion.
fn system_listing(title: &str, stored: &str, publisher: &str) -> bool {
    let Some((system, work)) = stored.split_once(' ') else {
        return false;
    };
    let Some(listing) = title.strip_prefix(publisher).map(str::trim_start) else {
        return false;
    };
    if !system.ends_with("RPG") || work.chars().nth(3).is_none() {
        return false;
    }
    let listing = listing
        .strip_suffix(" キャンペーン・シナリオ")
        .unwrap_or(listing);
    let Some(stem) = listing.strip_suffix("TRPG") else {
        return false;
    };
    let Some((name, system)) = stem.rsplit_once(' ') else {
        return false;
    };
    let Some((series, kind)) = system.split_once('の') else {
        return false;
    };
    if series.is_empty()
        || kind.is_empty()
        || !series.chars().all(|c| ('ァ'..='ヿ').contains(&c))
        || !kind.chars().all(char::is_alphabetic)
        || kind.contains(['巻', '版', '編'])
    {
        return false;
    }
    let work = title_key(work);
    let name = title_key(name);
    work == name || work.strip_prefix(&name) == Some(series)
}

fn imprint_listing(title: &str, book: &Book) -> bool {
    let Some(publisher) = sole(book)
        .and_then(|e| e.details.publisher.as_deref())
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let Some((left, right)) = title.split_once(&book.title) else {
        return system_listing(title, &book.title, publisher);
    };
    let prefix = left.trim();
    let branded = prefix.strip_prefix(publisher).is_some_and(|s| {
        s.is_empty() || s.starts_with('(') && s.ends_with(')') && !s.contains('版')
    });
    let suffix = right.trim();
    if matches!(suffix, "TRPG" | "RPG")
        && book.title.chars().nth(11).is_some()
        && !prefix.is_empty()
        && prefix.chars().all(|c| ('ァ'..='ヿ').contains(&c))
    {
        return true;
    }
    if branded && matches!(suffix, "" | "ルールブック") {
        return true;
    }
    let Some((kind, model)) = suffix.split_once(publisher) else {
        return false;
    };
    (prefix.is_empty() || branded)
        && !kind.trim().is_empty()
        && kind
            .split_whitespace()
            .all(|w| matches!(w, "D&D" | "RPG" | "TRPG" | "ロールプレイングゲーム"))
        && model.trim().bytes().all(|b| b.is_ascii_alphanumeric())
        && model.bytes().any(|b| b.is_ascii_digit())
}

pub(super) fn main_key(product: &Product) -> Option<String> {
    let main = without_collection(&product.title)?;
    let part = product
        .part_title
        .as_deref()
        .map(|p| without_collection(p).unwrap_or(p));
    Some(heading_key(main, product.volume.as_deref(), part))
}

// A bilingual heading may spell out the reading between the Latin name
// and a quoted subtitle. Require both ends and independent publication data.
fn bilingual(title: &str, book: &Book) -> bool {
    let Some((name, rest)) = book.title.split_once(' ') else {
        return false;
    };
    if name.len() < 5 || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    let Some(tail) = title.strip_prefix(name) else {
        return false;
    };
    let (reading, subtitle) = rest.split_once(' ').unwrap_or((rest, ""));
    if reading.is_empty() || !reading.chars().all(|c| ('ァ'..='ヿ').contains(&c)) {
        return false;
    }
    if subtitle.is_empty() {
        return tail.trim() == "日本語版";
    }
    tail.trim()
        .strip_prefix("公式『")
        .and_then(|t| t.strip_suffix('』'))
        .is_some_and(|s| title_key(s) == title_key(subtitle))
}

// A distributor printed as the publisher is independent evidence only
// when the catalogue explicitly names it together with the year.
fn distributed_set(product: &Product, book: &Book) -> bool {
    let Some(main) = product.title.strip_suffix("ルールブック") else {
        return false;
    };
    let Some(set) = book.title.strip_suffix("冊セット") else {
        return false;
    };
    let stem = set.trim_end_matches(|c: char| c.is_ascii_digit());
    if stem == set || title_key(stem) != title_key(main) {
        return false;
    }
    let Some(label) = sole(book).and_then(|e| e.label.as_deref()) else {
        return false;
    };
    let label = normalized(label);
    let Some((year, seller)) = label
        .strip_suffix("発売)")
        .and_then(|s| s.split_once("年版("))
    else {
        return false;
    };
    year.len() == 4
        && product
            .details
            .published_on
            .as_ref()
            .is_some_and(|d| d.starts_with(year))
        && product
            .details
            .publisher
            .as_deref()
            .is_some_and(|p| normalized(p) == seller)
}

pub(super) fn alternate(
    book: &Book,
    product: &Product,
    key: &str,
    stored: &str,
    main: Option<&str>,
) -> bool {
    if main == Some(stored)
        || without_collection(&book.title).is_some_and(|t| {
            heading_key(t, book.volume.as_deref(), book.part_title.as_deref()) == key
        })
    {
        return true;
    }
    product.volume.is_none()
        && product.part_title.is_none()
        && (product.details.publisher.is_some()
            && book.volume.is_none()
            && book.part_title.is_none()
            && (bilingual(&product.title, book) || distributed_set(product, book))
            || book.authors.is_empty()
                && book.volume.is_none()
                && book.part_title.is_none()
                && imprint_listing(&product.title, book))
}

fn dated_label(label: &str, date: &str, printed: Option<&str>) -> bool {
    let year = &date[..4];
    (printed.is_none() && year_label(label) == Some(year))
        || label
            .strip_suffix("年)")
            .and_then(|s| s.rsplit_once('('))
            .is_some_and(|(name, y)| {
                name.ends_with('版')
                    && y == year
                    && printed.is_none_or(|s| same_label(name.trim_end(), s))
            })
}

pub(super) fn supports(
    page: &Page,
    book: &Book,
    writers: Agreement,
    reason: R,
    key: &str,
    product: Option<&Product>,
) -> Option<(Publication, Confidence)> {
    let edition = sole(book)?;
    let facts = page.compare(edition);
    let imprint = facts.publisher == Agreement::Same;
    let distinctive = key.chars().filter(|c| c.is_alphanumeric()).nth(9).is_some();
    // The numbered work is still the same even if its publisher changed.
    // This never identifies a revision.
    if reason == R::Title && distinctive && book.volume.is_some() && numbered(book, key) {
        return Some((facts, Confidence::Supported));
    }
    if reason == R::ListingTitle
        && writers == Agreement::Same
        && product.is_some_and(|p| distributed_set(p, book))
    {
        return Some((facts, Confidence::Supported));
    }
    if reason == R::ListingTitle
        && imprint
        && book.authors.is_empty()
        && page
            .date
            .as_deref()
            .zip(edition.details.published_on.as_deref())
            .is_some_and(|(a, b)| a.ends_with("-01-01") && b.starts_with(&a[..4]))
    {
        return Some((facts, Confidence::Supported));
    }
    if facts.date == Agreement::Different || facts.publisher == Agreement::Different {
        return None;
    }
    let label = edition.label.as_deref().map(normalized);
    // A different revision still identifies the work, not a copy of
    // this edition. Let a corroborated revision beat it in either order.
    let credited = matches!(writers, Agreement::Same | Agreement::Partial);
    if page
        .label
        .as_deref()
        .zip(label.as_deref())
        .is_some_and(|(a, b)| distinct_editions(a, b))
    {
        return (imprint && credited).then_some((facts, Confidence::Supported));
    }
    let same = page
        .label
        .as_ref()
        .zip(label.as_ref())
        .is_some_and(|(a, b)| same_label(a, b));
    let dated = label
        .as_deref()
        .zip(page.date.as_deref())
        .is_some_and(|(l, d)| dated_label(l, d, page.label.as_deref()));
    let supported = match reason {
        R::ListingTitle => {
            imprint && (same || dated || matches!(writers, Agreement::Same | Agreement::Partial))
                || facts.corroboration()
                || book.authors.is_empty() && distinctive
        }
        R::Title => {
            (same && (imprint || distinctive))
                || imprint
                    && (writers == Agreement::Partial
                        || distinctive
                        || page.date.is_some() && book.authors.is_empty())
                || distinctive && book.authors.is_empty() && page.writers.is_empty()
        }
        _ => false,
    };
    let rank = if imprint && dated && page.label.is_some() && credited {
        Confidence::Exact
    } else {
        Confidence::Supported
    };
    supported.then_some((facts, rank))
}

pub(super) fn edition(page: &Page, edition: &Edition, reasons: &[R]) -> bool {
    let facts = page.compare(edition);
    if facts.publisher != Agreement::Same || facts.date == Agreement::Different {
        return false;
    }
    if page.label.is_some()
        || edition
            .label
            .as_deref()
            .is_some_and(|label| label != "通常版")
    {
        return edition
            .label
            .as_deref()
            .zip(page.date.as_deref())
            .is_some_and(|(l, d)| dated_label(&normalized(l), d, page.label.as_deref()));
    }
    facts.corroboration() || reasons.contains(&R::Authors) || reasons.contains(&R::PartialAuthors)
}
