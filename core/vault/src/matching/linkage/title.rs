//! Parsed title and the evidence from comparing two titles.
mod comparison;
mod parse;
mod relation;
mod score;
mod signals;

use super::text::{Format, digit_runs, key, length, spelled, spelled_from, yearly};
use comparison::tells;
pub(super) use comparison::{CORE, Overlap, telling};
pub(super) use signals::TitleSignals;
use std::slice;

/// The share of character pairs that warrants comparing spellings and replacements.
const ALIKE: f64 = 0.75;
/// The characters a listing keeps before it can be told as a title cut short rather than the
/// heading a series shares.
const CUT: usize = 16;
/// A word or number the other title must state to name the same book.
#[derive(PartialEq)]
enum Need {
    /// A volume number, which must stand as a word of its own: `1Q84` is not volume 1.
    Word(String),
    /// A volume or part named by words, as `実践編`, which the other title must contain, in its
    /// words or in a note.
    Text(String),
}

impl Need {
    /// Whether the other title states it. One it needs itself it states, even where its words
    /// spell a number of it otherwise, as `3` in `Ⅲ応用編`.
    fn met(&self, other: &Title) -> bool {
        other.required.contains(self)
            || match self {
                Self::Word(word) => {
                    other.words.contains(word) || other.dated(word, slice::from_ref(word))
                }
                Self::Text(text) => {
                    other.key.contains(text.as_str()) || other.full_key.contains(text.as_str())
                }
            }
    }
}

/// A word that names a part of a work, as `発展編`: a part is a volume by another name.
fn part_name(text: &str) -> bool {
    let word = key(text);
    // Only standalone chapter markers: ordinary title words such as 文章 also end in 章.
    length(&word) >= 2 && word.ends_with(['編', '篇'])
        || matches!(
            word.as_str(),
            "序章" | "前章" | "後章" | "新章" | "終章" | "最終章"
        )
}

/// The name of a numbered series, the numbers that place a book in it and the marks between
/// them, as `技術文庫 124`, `技術文庫 ; 123` or `ドラゴンブック 7-29`. A series numbered in two
/// ways writes each way with its own marks, as `7-11` and `114,115`.
pub(super) fn series_code(text: &str) -> Option<SeriesCode> {
    let at = text.find(|c: char| c.is_ascii_digit())?;
    let name = key(&text[..at]);
    let mut numbers = Vec::new();
    digit_runs(&text[at..], &mut numbers);
    let marks = text[at..]
        .chars()
        .skip_while(char::is_ascii_digit)
        .take_while(|c| !c.is_whitespace())
        .filter(|c| !c.is_ascii_digit())
        .collect();
    (!name.is_empty()).then_some(SeriesCode {
        name,
        numbers,
        marks,
    })
}

#[derive(Clone)]
pub(super) struct SeriesCode {
    pub(super) name: String,
    pub(super) numbers: Vec<String>,
    /// The marks between the numbers of the code, as `-` in `7-29`.
    pub(super) marks: String,
}

/// A title with the collection that its words name read as a note, as the store may also write it:
/// `人間失格 新潮文庫 た-2-5` as `人間失格 (新潮文庫 た-2-5)`.
struct Shelf {
    /// The key of the name of the collection.
    name: String,
    /// Whether the code of the book in the collection follows the name.
    coded: bool,
    title: Title,
}

/// A title split into the words it is compared by.
pub(super) struct Title {
    /// The keys of its words: separated by punctuation or spaces, and wherever Latin letters or
    /// digits meet another script.
    pub(super) words: Vec<String>,
    /// The words split at every mark as well, as `春期・秋期` into `春期` and `秋期`, sorted: titles
    /// with the same atoms say the same thing in another order.
    atoms: Vec<String>,
    /// The words of the whole title, notes included, in order, and their key.
    pub(super) full: Vec<String>,
    full_key: String,
    pub(super) key: String,
    /// The character pairs of the key, and of the whole title with its notes, as [`grams`]
    /// gives them.
    pub(super) grams: Vec<(char, char)>,
    full_grams: Vec<(char, char)>,
    /// Where each subtitle begins. A companion suffix qualifies its own section only.
    parts: Vec<usize>,
    /// The words that continue the one before them with no space or mark between, where Latin
    /// letters or digits meet another script.
    glued: Vec<usize>,
    /// Name of the volume, separate from the title of the work, and its words.
    part: String,
    part_words: Vec<String>,
    /// The volumes the title states as words of their own, as `第2巻`, `(2)` or `下`, and in the
    /// volume field.
    volumes: Vec<String>,
    /// Every number and volume the title states.
    pub(super) numbers: Vec<String>,
    /// The numbers that tell this book from another volume, year or version: those of the title
    /// proper, of a word that is only a volume, and of the volume and part fields. A number
    /// inside a subtitle describes the content, as `208問`.
    pub(super) binding: Vec<String>,
    /// The edition the title states, as `第3版`.
    pub(super) label: Option<String>,
    /// A subtitle states the edition, as `: the 2nd edition`: the title proper alone names
    /// another edition.
    edition_subtitle: bool,
    pub(super) format: Option<Format>,
    /// The key of the title proper, the words before the first subtitle, with the volume and
    /// part: the words a catalogue keeps when it drops subtitles. The name of a numbered volume
    /// is left out, as a store may list `資料事典 第17巻 索引` as `資料事典 (17)`.
    proper: String,
    /// The keys of the bracketed notes that name something, as a series or a part, rather than
    /// a format or an edition.
    pub(super) notes: Vec<String>,
    /// The key of every note with the numbers it states, as `[Part5&6 文法]`: a store may put
    /// part of the title in brackets.
    noted: Vec<(String, Vec<String>)>,
    /// The volume and the named parts: a title that names one part names no other part, nor
    /// the whole work.
    required: Vec<Need>,
    /// The numbered series the notes name, and the collection the words do.
    pub(super) codes: Vec<SeriesCode>,
    /// Each word of the whole title, notes included, that numbers follow, with those numbers, as
    /// `part` with `5` and `6` in `[Part5&6 文法]`, and no word for the numbers that open the title,
    /// as `1` in `1級建築士`. Edition statements number nothing, nor do they part a number from its
    /// word, as in `施工の過去問 第3版 1級`.
    labelled: Vec<(String, Vec<String>)>,
    /// The words that say what the book is to its series, in the order of [`KINDS`].
    kinds: Vec<&'static str>,
    /// The kinds the title proper or a note states. A subtitle may only describe the book, as
    /// `歪曲の舞踏: 永い後日談のネクロニカ ESPサプリメント`.
    named_kinds: Vec<&'static str>,
    /// The listing was cut short inside a name the edition states, and the words left are those
    /// before it: what came between them and the name, as the volume, is unknown.
    pub(super) cut: bool,
    /// The keys of the words the title puts in round brackets between its own, as `お姫様` in
    /// `勇者の婚約者（お姫様）をうっかり`: a gloss a listing may leave out.
    asides: Vec<String>,
    /// What the book supports, as `java` for `Java対応`, by the statement that ends a segment of
    /// the title, the part or a note, as [`support_names`] gives it.
    support: Vec<String>,
    shelf: Option<Box<Shelf>>,
}

impl Title {
    /// The titles with the collection that their words name read as a note. One that the words of
    /// both name is part of the title, unless only one of them gives the code of the book in it.
    pub(super) fn shelved<'t>(&'t self, other: &'t Self) -> Option<(&'t Self, &'t Self)> {
        let beside = |title: &'t Self, other: &Self| {
            let shelf = title.shelf.as_deref()?;
            let coded = other.shelf.as_deref().map(|other| other.coded);
            (!spelled(&other.words, &shelf.name) || coded.is_some_and(|other| other != shelf.coded))
                .then_some(&shelf.title)
        };
        match (beside(self, other), beside(other, self)) {
            (None, None) => None,
            (title, stored) => Some((title.unwrap_or(self), stored.unwrap_or(other))),
        }
    }

    /// The words without the volumes.
    fn unnumbered(&self) -> String {
        self.without_volumes(0)
    }

    /// The words of the subtitles without the volumes, if any tells the title apart.
    fn subtitle(&self, longer: &Self) -> Option<String> {
        let start = self
            .parts
            .iter()
            .copied()
            .find(|&start| start > 0)
            .or_else(|| {
                // A printed title can leave just a space after the volume, as `選集(下) 街の話
                // (北文庫 7-18)`. Borrow the boundaries only if the other heading spells the whole
                // short title up to a separator, not just the first letters of a different subtitle.
                let end = spelled_from(&longer.words, 0, &self.key)?;
                if !longer.parts.contains(&end) {
                    return None;
                }
                spelled_from(&self.words, 0, &longer.proper)
            })?;
        Some(self.without_volumes(start)).filter(|text| length(text) >= 2 && tells(text))
    }

    fn without_volumes(&self, start: usize) -> String {
        self.words[start..]
            .iter()
            .filter(|word| !self.volumes.contains(word))
            .map(String::as_str)
            .collect()
    }

    /// The words a listing puts before and after the whole of the other title.
    pub(super) fn around(&self, other: &Self) -> Option<(&[String], &[String])> {
        (0..self.words.len()).find_map(|start| {
            let end = spelled_from(&self.words, start, &other.key)?;
            Some((&self.words[..start], &self.words[end..]))
        })
    }

    /// The same words, in any order.
    pub(super) fn same_words(&self, other: &Self) -> bool {
        self.key == other.key || self.key.len() == other.key.len() && self.atoms == other.atoms
    }

    /// Whether the title states the number, in its words, as the year of its edition or in a note
    /// the other title writes as its own words.
    fn explains(&self, number: &str, other: &Self) -> bool {
        self.numbers
            .binary_search_by(|n| n.as_str().cmp(number))
            .is_ok()
            || self.dated(number, &other.numbers)
            || self.noted.iter().any(|(note, stated)| {
                !note.is_empty()
                    && other.key.contains(note.as_str())
                    && stated.iter().any(|n| n == number)
            })
    }

    /// Whether the title states the edition of the year, one of the numbers `stated` by the other
    /// title, which may end in the year alone: `業界地図 2024年版` for `業界地図 2024`. The last
    /// year of a range dates it, and the edition of half a year is another one.
    fn dated(&self, year: &str, stated: &[String]) -> bool {
        self.label.as_deref().is_some_and(|label| {
            label
                .split(|c: char| !c.is_ascii_digit())
                .any(|own| own == year)
                && yearly(label).is_some_and(|(last, season)| {
                    season.is_empty() && stated.contains(&last.to_string())
                })
        })
    }
}

/// The pairs of adjacent characters of a key, sorted. A key of one character, as `鳥`, has none:
/// its title is compared whole.
fn grams(key: &str) -> Vec<(char, char)> {
    let mut grams: Vec<(char, char)> = key.chars().zip(key.chars().skip(1)).collect();
    grams.sort_unstable();
    grams
}
