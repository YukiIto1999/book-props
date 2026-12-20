//! A registered ISBN, EAN or ASIN identifies one edition. A direct predecessor citation
//! identifies only the book. Both claims survive archiving so that restoring a record remains
//! possible.

use std::borrow::Cow;
use std::collections::{HashMap, hash_map::Entry};

use serde::Deserialize;
use tsify::Tsify;

use crate::identity::identity_keys;
use crate::model::{Book, Edition, EditionIdentifier, Predecessor};

#[derive(Clone, Copy)]
pub(crate) enum Placement<'a> {
    Anywhere,
    Only(&'a str),
    Nowhere,
}

impl<'a> Placement<'a> {
    pub(crate) fn permits(self, book: &str) -> bool {
        match self {
            Self::Anywhere => true,
            Self::Only(id) => id == book,
            Self::Nowhere => false,
        }
    }

    fn restrict(&mut self, book: &'a str) {
        *self = if self.permits(book) {
            Self::Only(book)
        } else {
            Self::Nowhere
        };
    }
}

/// The edition's keys, then the ISBNs it cites. Only a citation whose source ISBN still belongs
/// to the edition is evidence. An ISBN and an EAN of the same number count once.
fn identifiers<'a>(
    isbns: &'a [String],
    codes: &'a [EditionIdentifier],
    links: &'a [Predecessor],
) -> Vec<(Cow<'a, str>, bool)> {
    let mut keys: Vec<(Cow<'a, str>, bool)> = Vec::new();
    let direct = identity_keys(isbns, codes).map(|key| (key, true));
    let previous = links
        .iter()
        .filter(|link| isbns.contains(&link.isbn))
        .map(|link| (Cow::Borrowed(link.previous.as_str()), false));
    for entry in direct.chain(previous) {
        if !keys.contains(&entry) {
            keys.push(entry);
        }
    }
    keys
}

/// An edition citing one of its own keys as a different edition contradicts itself.
fn cites_itself(keys: &[(Cow<'_, str>, bool)]) -> Option<usize> {
    keys.iter().position(|(key, direct)| {
        !direct
            && keys
                .iter()
                .any(|(own, registered)| *registered && own == key)
    })
}

/// Place the proposed edition against the *other* editions, not its obsolete position or
/// its temporary second copy during a move. This also permits moving split records together.
pub(crate) fn placement<'a>(
    books: &'a [Book],
    id: &str,
    isbns: &[String],
    codes: &[EditionIdentifier],
    links: &[Predecessor],
) -> Placement<'a> {
    let mut place = Placement::Anywhere;
    let keys = identifiers(isbns, codes, links);
    if cites_itself(&keys).is_some() {
        return Placement::Nowhere;
    }
    for (isbn, direct) in &keys {
        for book in books {
            for other in &book.editions {
                if other.id == id {
                    continue;
                }
                for (known, registered) in
                    identifiers(&other.isbns, &other.identifiers, &other.predecessors)
                {
                    if known == *isbn {
                        if *direct && registered {
                            return Placement::Nowhere;
                        }
                        place.restrict(&book.id);
                    }
                }
            }
        }
    }
    place
}

impl Edition {
    pub(crate) fn placement<'a>(&self, books: &'a [Book]) -> Placement<'a> {
        placement(
            books,
            &self.id,
            &self.isbns,
            &self.identifiers,
            &self.predecessors,
        )
    }
}

/// Whole-library operations index all claims once, including competing proposals in a batch.
#[derive(Default)]
pub(crate) struct Claims<'a>(HashMap<Cow<'a, str>, (Placement<'a>, bool)>);

impl<'a> Claims<'a> {
    fn claim(&mut self, book: &'a str, isbn: Cow<'a, str>, direct: bool) -> bool {
        match self.0.entry(isbn) {
            Entry::Vacant(entry) => {
                entry.insert((Placement::Only(book), direct));
                true
            }
            Entry::Occupied(mut entry) => {
                let (place, registered) = entry.get_mut();
                place.restrict(book);
                if *registered && direct {
                    *place = Placement::Nowhere;
                }
                *registered |= direct;
                place.permits(book)
            }
        }
    }

    /// The first key of the edition that conflicts with the claims so far, as a key.
    pub(crate) fn include(&mut self, book: &'a str, edition: &'a Edition) -> Option<Cow<'a, str>> {
        let keys = identifiers(&edition.isbns, &edition.identifiers, &edition.predecessors);
        let own = cites_itself(&keys);
        let mut conflict = None;
        for (index, (isbn, direct)) in keys.into_iter().enumerate() {
            let held = self.claim(book, isbn.clone(), direct);
            if !held || own == Some(index) {
                conflict.get_or_insert(isbn);
            }
        }
        conflict
    }
}

#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    book_id: String,
    previous: String,
}

#[derive(Deserialize, Tsify)]
pub struct CitationRequest {
    books: Vec<Book>,
    citations: Vec<Citation>,
}

impl CitationRequest {
    pub(crate) fn conflicts(&self) -> Vec<String> {
        let mut claims = Claims::default();
        for book in &self.books {
            for edition in &book.editions {
                claims.include(&book.id, edition);
            }
        }
        let mut conflicts = Vec::new();
        for link in &self.citations {
            if !claims.claim(&link.book_id, Cow::Borrowed(&link.previous), false)
                && !conflicts.contains(&link.previous)
            {
                conflicts.push(link.previous.clone());
            }
        }
        conflicts
    }
}
