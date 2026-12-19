//! A registered ISBN identifies one edition. A direct predecessor citation identifies only
//! the book. Both claims survive archiving so that restoring a record remains possible.

use std::collections::{HashMap, hash_map::Entry};

use serde::Deserialize;
use tsify::Tsify;

use crate::model::{Book, Edition, Predecessor};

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

/// Only a citation whose source ISBN still belongs to the edition is evidence.
fn identifiers<'a>(
    isbns: &'a [String],
    links: &'a [Predecessor],
) -> impl Iterator<Item = (&'a str, bool)> {
    let direct = isbns.iter().map(|isbn| (isbn.as_str(), true));
    let previous = links
        .iter()
        .filter(|link| isbns.contains(&link.isbn))
        .map(|link| (link.previous.as_str(), false));
    direct.chain(previous)
}

/// Place the proposed edition against the *other* editions, not its obsolete position or
/// its temporary second copy during a move. This also permits moving split records together.
pub(crate) fn placement<'a>(
    books: &'a [Book],
    id: &str,
    isbns: &[String],
    links: &[Predecessor],
) -> Placement<'a> {
    let mut place = Placement::Anywhere;
    for (isbn, direct) in identifiers(isbns, links) {
        if !direct && isbns.iter().any(|value| value == isbn) {
            return Placement::Nowhere;
        }
        for book in books {
            for other in &book.editions {
                if other.id == id {
                    continue;
                }
                for (known, registered) in identifiers(&other.isbns, &other.predecessors) {
                    if known == isbn {
                        if direct && registered {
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
        placement(books, &self.id, &self.isbns, &self.predecessors)
    }
}

/// Whole-library operations index all claims once, including competing proposals in a batch.
#[derive(Default)]
pub(crate) struct Claims<'a>(HashMap<&'a str, (Placement<'a>, bool)>);

impl<'a> Claims<'a> {
    fn claim(&mut self, book: &'a str, isbn: &'a str, direct: bool) -> bool {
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

    pub(crate) fn include(&mut self, book: &'a str, edition: &'a Edition) -> Option<&'a str> {
        let mut conflict = None;
        for (isbn, direct) in identifiers(&edition.isbns, &edition.predecessors) {
            if !self.claim(book, isbn, direct)
                || !direct && edition.isbns.iter().any(|value| value == isbn)
            {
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
            if !claims.claim(&link.book_id, &link.previous, false)
                && !conflicts.contains(&link.previous)
            {
                conflicts.push(link.previous.clone());
            }
        }
        conflicts
    }
}
