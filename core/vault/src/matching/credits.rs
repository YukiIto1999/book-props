//! Weigh the people two records credit, comparing names in like roles.
//!
//! Every route reads one agreement here and differs only in what it concludes from it: a listing
//! without a number weighs it with the rest of its evidence, while a write takes [`Credit::Exact`]
//! alone for the same writers.
use super::names::{Likeness, Name, Role, sounded};
use super::publisher::{imprints, issuer_names};
use super::text::{Script, is_kanji};
use crate::model::Book;

/// How the people a product names agree with those of a stored book.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Credit {
    /// Writers in one script on both sides, and nobody shared: another book.
    Conflict,
    /// An anthology can credit its contributors on one side and only its editor on the other.
    Collective,
    /// People whose roles are written, in one script on both sides, and nobody shared.
    Clash,
    /// Only one side credits somebody.
    Missing,
    /// No name on one side can be compared with a name on the other, or the product names only
    /// people who helped.
    Unknown,
    /// Nobody is credited on either side, as for a game or a magazine.
    Anonymous,
    /// Nobody is surely shared, but two names may be one that a source spells otherwise.
    Respelled,
    /// Somebody is shared.
    Partial,
    /// Every writer the stored book names, or everybody when it names no writer.
    Same,
    /// The same people on both sides, each surely.
    Exact,
}

impl Credit {
    /// The sides share a writer.
    pub(super) const fn shared(self) -> bool {
        matches!(self, Self::Exact | Self::Same | Self::Partial)
    }

    /// The product names every writer of the stored book.
    pub(super) const fn complete(self) -> bool {
        matches!(self, Self::Exact | Self::Same)
    }

    /// A side credits nobody to compare.
    pub(super) const fn absent(self) -> bool {
        matches!(self, Self::Missing | Self::Anonymous)
    }

    /// Nothing tells that the sides credit different people.
    pub(super) const fn compatible(self) -> bool {
        !matches!(self, Self::Conflict | Self::Collective | Self::Clash)
    }
}

/// Whether two names may be taken for one person's or group's.
pub(super) fn same_name(left: &Name, right: &Name) -> bool {
    left.likeness(right) != Likeness::Unlike
}

/// The people on a list who tell who wrote the book. A store lists those who only helped with or
/// without their role, and a catalogue often leaves them out: they count on neither side once one
/// of them says so of a person who is the same by `least` or more. A society may supervise the
/// book of its own committee, whose name holds that of the society: the closest name on the other
/// list tells which of the two is meant.
fn writers<'a>(
    names: &'a [Name],
    others: &[Name],
    least: Likeness,
) -> impl Iterator<Item = &'a Name> {
    let helped = move |name: &Name| {
        others.iter().filter(|other| !other.tells()).any(|helper| {
            let likeness = name.likeness(helper);
            likeness >= least
                && !others
                    .iter()
                    .any(|other| other.tells() && name.likeness(other) >= likeness)
        })
    };
    names
        .iter()
        .filter(move |name| name.tells() && !helped(name))
}

/// Whether a list tells who wrote the book, by its own roles and those that `others`, the people
/// another record of it names, give the same people.
pub(super) fn names_writer(names: &[Name], others: &[Name]) -> bool {
    writers(names, others, Likeness::Likely).next().is_some()
}

/// The names of the two lists to compare: the writers, or everybody where a side is left with
/// none, as those who helped are then all there is.
fn compared<'a>(
    product: &'a [Name],
    stored: &'a [Name],
    least: Likeness,
) -> (Vec<&'a Name>, Vec<&'a Name>) {
    let left: Vec<&Name> = writers(product, stored, least).collect();
    let right: Vec<&Name> = writers(stored, product, least).collect();
    if left.is_empty() || right.is_empty() {
        (product.iter().collect(), stored.iter().collect())
    } else {
        (left, right)
    }
}

/// Whether two lists surely name the same writers, in any order, or neither names one.
pub(super) fn same_writers(left: &[Name], right: &[Name]) -> bool {
    match [left, right].map(|names| names.iter().any(Name::tells)) {
        [true, true] => surely_same(left, right),
        [false, false] => true,
        _ => false,
    }
}

/// Whether two lists name the same people once those who surely only helped are left out.
fn surely_same(left: &[Name], right: &[Name]) -> bool {
    let (left, right) = compared(left, right, Likeness::Same);
    same_people(&left, &right)
}

fn same_people(left: &[&Name], right: &[&Name]) -> bool {
    let within = |names: &[&Name], others: &[&Name]| {
        names.iter().all(|name| {
            others
                .iter()
                .any(|other| name.likeness(other) == Likeness::Same)
        })
    };
    parted(left, right) || within(left, right) && within(right, left)
}

/// Whether one list parts the only name of the other into a family and a given name, as `大和` and
/// `和紀` for `大和和紀`: a slash between them may have been read as one between two people.
fn parted(left: &[&Name], right: &[&Name]) -> bool {
    let joins = |parts: &[&Name], whole: &[&Name]| {
        matches!((parts, whole), ([family, given], [person])
            if [family, given, person].iter().all(|name| name.script == Script::Kanji)
                && person.key.strip_prefix(&family.key) == Some(given.key.as_str()))
    };
    joins(left, right) || joins(right, left)
}

/// Two names that may be one spelled otherwise: after the same family name of two kanji, their
/// given names share a character, as `知栄子` and `智栄子`, or are not both in kanji, as `みか` and
/// `美香`.
fn respelled(left: &Name, right: &Name) -> bool {
    fn parts(name: &Name) -> Option<(&str, &str)> {
        let (given, _) = name.key.char_indices().nth(2)?;
        Some(name.key.split_at(given)).filter(|(family, _)| family.chars().all(is_kanji))
    }
    let kanji = |given: &str| given.chars().all(is_kanji);
    parts(left)
        .zip(parts(right))
        .is_some_and(|((family, given), (other_family, other))| {
            family == other_family
                && (!kanji(given) || !kanji(other) || given.contains(|c| other.contains(c)))
        })
}

/// How the people a product of the `publishers` names agree with `stored`, those the book or
/// another record of it names.
pub(super) fn credit(
    product: &[Name],
    publishers: &[String],
    book: &Book,
    stored: &[Name],
) -> Credit {
    let (mut left, mut right) = compared(product, stored, Likeness::Likely);
    match compare(&left, &right) {
        // Somebody was left out for a name that is only like that of one who helped.
        Credit::Exact if !surely_same(product, stored) => return Credit::Same,
        Credit::Conflict | Credit::Clash => (),
        credit => return credit,
    }
    // A body that publishes the book may stand as its writer, as an association for the book its
    // committee wrote: names that only repeat a publisher credit nobody.
    let publishers: Vec<String> = book
        .editions
        .iter()
        .filter(|edition| edition.archived_at.is_none())
        .flat_map(|edition| issuer_names(&edition.details))
        .chain(publishers.iter().cloned())
        .collect();
    let credited = |name: &&Name| {
        !imprints(&name.key)
            .iter()
            .any(|body| publishers.contains(body))
    };
    left.retain(credited);
    right.retain(credited);
    compare(&left, &right)
}

fn compare(product: &[&Name], stored: &[&Name]) -> Credit {
    match (product.is_empty(), stored.is_empty()) {
        (true, true) => return Credit::Anonymous,
        (false, false) => (),
        _ => return Credit::Missing,
    }
    if same_people(product, stored) {
        return Credit::Exact;
    }
    let named = |name: &&Name| product.iter().any(|other| same_name(name, other));
    if stored.iter().any(named) {
        return if stored.iter().filter(|name| name.tells()).all(named) {
            Credit::Same
        } else {
            Credit::Partial
        };
    }
    if product
        .iter()
        .any(|name| stored.iter().any(|other| respelled(name, other)))
    {
        return Credit::Respelled;
    }
    // A translator and a writer can be listed in the same script without contradicting
    // one another. Compare like roles only. A name the other side writes in a script that can
    // spell it otherwise may be the person it lacks, in whatever role: a name in kanji in
    // hiragana alone, as `いまい まさこ` (原作) for `今井 雅子` in a picture book, a name in katakana
    // in Latin letters, as a catalogue gives the original name of a foreign writer.
    let hiragana = |name: &Name| {
        name.key
            .chars()
            .all(|c| matches!(c, '\u{3041}'..='\u{309f}'))
    };
    // A name in katakana that sounds unlike one in Latin letters is another person.
    let spells = |name: &Name, other: &Name| {
        name.script == Script::Kanji && hiragana(other)
            || name.script == Script::Kana
                && !hiragana(name)
                && other.script == Script::Latin
                && sounded(name, other) != Some(false)
    };
    let reads = |left: &Name, right: &Name| spells(left, right) || spells(right, left);
    let clash = |like: fn(Role) -> bool| {
        product.iter().filter(|name| like(name.role)).any(|name| {
            stored.iter().any(|other| {
                like(other.role) && (name.script == other.script || sounded(name, other).is_some())
            }) && !stored.iter().any(|other| reads(name, other))
        })
    };
    if clash(Role::wrote) {
        Credit::Conflict
    } else if clash(Role::credited) {
        Credit::Clash
    } else {
        Credit::Unknown
    }
}
