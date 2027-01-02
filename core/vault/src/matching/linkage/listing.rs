//! Read a listing against a book, accounting for edition labels and series in the title.
use super::publication::{When, labels_agree, labels_conflict, later_edition, when};
use super::text::{
    SEPARATORS, digit_runs, digits, folded, kana_sound, key, latin_sound, length, piece, pieces,
    spans, split_scripts, strip_notes, title_text, volume_word, year_volume, yearly,
};
use super::title::{CORE, SeriesCode, Title, TitleSignals, series_code, telling};
use super::{Candidate, Signals, stated_label};
use crate::bibliography::{before_known_series, same_heading, split_volume, volume_apart};
use crate::matching::credits::{Credit, credit, names_writer, same_name};
use crate::matching::heading::{
    Spelling, alternatives, contradictory_volume, main_heading, product_key, stored_key,
};
use crate::matching::names::{Name, names};
use crate::matching::publisher::{Imprint, imprint, issuer_names};
use crate::model::{Book, Edition, Product};

/// The words of a series name or an edition label, split at spaces and separators.
fn name_words(name: &str, japanese: bool, words: &mut Vec<String>) {
    for raw in name.split(|c: char| c.is_whitespace() || SEPARATORS.contains(c)) {
        split_scripts(raw, japanese, words);
    }
}

/// The series names and edition labels of the editions of a book, which a listing may put into
/// its title. The year of an edition is one of them only if the listing states that year, as
/// `2024` does `2024年版`: `年` in another year names nothing.
struct Stated {
    /// Their words.
    words: Vec<String>,
    /// The sounds of the names in Latin letters.
    spoken: Vec<Vec<char>>,
    /// The names that end in Latin letters: the key of the head and the sound of the end.
    ending: Vec<(String, Vec<char>)>,
    /// The numbers the series give the book.
    placed: Vec<String>,
}

impl Stated {
    fn of(book: &Book, listing: &str, japanese: bool) -> Self {
        let mut stated = Self {
            words: Vec::new(),
            spoken: Vec::new(),
            ending: Vec::new(),
            placed: Vec::new(),
        };
        for edition in book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
        {
            let names = edition.series.iter().map(|series| folded(&series.name));
            let label = edition.label.as_deref().map(folded).filter(|label| {
                let mut years = label.split(|c: char| !c.is_ascii_digit());
                !year_volume(label) || years.all(|year| listing.contains(year))
            });
            for text in names.chain(label) {
                for name in text.split(". ").flat_map(|name| name.split(" = ")) {
                    stated.add(name, japanese);
                }
            }
        }
        stated
    }

    fn add(&mut self, entry: &str, japanese: bool) {
        let (name, number) = entry.split_once(" ; ").unwrap_or((entry, ""));
        digit_runs(number, &mut self.placed);
        if name.is_ascii() {
            let sound = latin_sound(name);
            if sound.len() >= 3 {
                self.spoken.push(sound);
            }
        } else if let Some(at) = name
            .rfind(|c: char| !c.is_ascii())
            .and_then(|at| name[at..].chars().next().map(|c| at + c.len_utf8()))
        {
            let (head, tail) = name.split_at(at);
            let sound = latin_sound(tail);
            if sound.len() >= 3 {
                self.ending.push((key(head), sound));
            }
        }
        let start = self.words.len();
        name_words(name, japanese, &mut self.words);
        // A listing may run the words of a name together, as `momobook` for `momo book`.
        if self.words.len() - start > 1 {
            let joined = self.words[start..].concat();
            self.words.push(joined);
        }
    }

    /// Whether a word of the listing belongs to a name: a word of one, an ordinal edition run
    /// together, as `the2nd`, or the Latin end of a name written in kana.
    fn names(&self, word: &str) -> bool {
        self.words.iter().any(|name| name == word)
            || word.strip_prefix("the").is_some_and(|ordinal| {
                ordinal.starts_with(|c: char| c.is_ascii_digit())
                    && self
                        .words
                        .windows(2)
                        .any(|w| w[0] == "the" && w[1] == ordinal)
            })
            || self.ending.iter().any(|(head, sound)| {
                word.strip_prefix(head.as_str()).is_some_and(|rest| {
                    !rest.is_empty()
                        && rest.chars().all(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
                        && kana_sound(rest) == *sound
                })
            })
    }
}

/// What the product page states.
pub(super) struct Page<'p> {
    product: &'p Product,
    pub(super) title: Title,
    /// The key of the product title with its volume and part.
    heading: String,
    /// The product title, folded.
    text: String,
    japanese: bool,
    names: Vec<Name>,
    pub(super) imprints: Vec<String>,
    pub(super) date: Option<String>,
    /// The edition the product states, folded.
    pub(super) label: Option<String>,
    /// The numbered series the title notes and the product state.
    codes: Vec<SeriesCode>,
}

impl<'p> Page<'p> {
    pub(super) fn new(product: &'p Product) -> Self {
        let title = Title::of(product);
        let text = title_text(&main_heading(&product.title));
        let mut codes = title.codes.clone();
        codes.extend(
            product
                .series
                .as_deref()
                .and_then(|series| series_code(&folded(series))),
        );
        Self {
            product,
            japanese: !key(&text).is_ascii(),
            heading: product_key(product),
            text,
            names: names(&product.people()),
            imprints: issuer_names(&product.details),
            date: product.details.publication_date(),
            label: product
                .label
                .as_deref()
                .map(folded)
                .or_else(|| title.label.clone()),
            codes,
            title,
        }
    }

    /// The first volume may be catalogued under just the series heading.
    /// Without a volume, series number or date, even a verbatim listing
    /// under that heading could describe one of the later volumes.
    pub(super) fn missing_volume(&self, book: &Book, books: &[Book]) -> bool {
        if self.product.volume.is_some()
            || self.product.part_title.is_some()
            || !self.codes.is_empty()
            || self.date.is_some()
            || book.volume.is_some()
            || book.part_title.is_some()
        {
            return false;
        }
        let heading = stored_key(book);
        books.iter().any(|other| {
            other.archived_at.is_none()
                && other.volume.is_some()
                && other.authors == book.authors
                && split_volume(&stored_key(other)).is_some_and(|(stem, _)| stem == heading)
        })
    }

    /// Whether a series gives the book another number than the product states, written the same
    /// way: a series may number its books in two ways, as `7-29` and `174`. A later edition may
    /// take a number of its own, which then tells of no other volume.
    pub(super) fn other_number(&self, book: &Book) -> bool {
        self.codes.iter().any(|mine| {
            let mut other = false;
            for edition in book.editions.iter().filter(|e| e.archived_at.is_none()) {
                for series in &edition.series {
                    let Some(theirs) = series_code(&folded(&series.name)) else {
                        continue;
                    };
                    if theirs.name != mine.name
                        || theirs.numbers.len() != mine.numbers.len()
                        || theirs.marks != mine.marks
                    {
                        continue;
                    }
                    if theirs.numbers == mine.numbers {
                        return false;
                    }
                    let stored = stated_label(book, edition);
                    other |= !later_edition(self.label.as_deref(), stored.as_deref());
                }
            }
            other
        })
    }

    /// How the product's publisher agrees with the edition's. A product without a publisher may
    /// name its maker in the title, as a store lists a game.
    fn imprint(&self, stored: &Title, edition: &Edition) -> Imprint {
        if !self.imprints.is_empty() {
            return imprint(&self.imprints, edition);
        }
        let named = issuer_names(&edition.details)
            .iter()
            .any(|name| self.title.words.contains(name) && !stored.words.contains(name));
        if named {
            Imprint::Same
        } else {
            Imprint::Missing
        }
    }

    /// The product title without the words that the book's series or edition label state and
    /// its own title leaves out: a store may put the series or the edition into the title, as
    /// `ソード・ワールド2.5サプリメント バトルマスタリー` for `バトルマスタリー` of the series
    /// `ソード・ワールド2.5サプリメント`. The number that places the book in a series, after
    /// ` ; `, is not part of the series name, but goes with it right after it, as `2` in
    /// `アリアンロッド・リプレイ・ルージュ2` for the series `アリアンロッド・リプレイ・ルージュ ; 2`.
    /// A series the catalogue names in Latin letters the store may write in kana, as
    /// `ヤングアニマルコミックス` for `YOUNG ANIMAL COMICS`: kana that sound every consonant of
    /// the name, in order, name it too. So may the Latin end of a name, as `花とゆめコミックス`
    /// for `花とゆめcomics`.
    fn without_series(&self, book: &Book, stored: &Title) -> Option<Title> {
        let names = Stated::of(book, &self.text, self.japanese);
        let stated = &names.words;
        if stated.is_empty() {
            return None;
        }
        // A note keeps its words: it names the series with the number it gives the book.
        let body = strip_notes(&self.text, &mut Vec::new(), self.japanese);
        let begin = body.as_ptr().addr() - self.text.as_ptr().addr();
        let within = begin..begin + body.len();
        let mut found = Vec::new();
        spans(&self.text, |start, raw| {
            pieces(raw, |range| {
                found.push(start + range.start..start + range.end)
            });
        });
        let read = self.spoken_series(&found, &names.spoken, stored);
        // A listing cut short may end in the first letters of a name, as `いろんな栢くんを覗き見!小冊子`
        // for the label `いろんな栢くんを覗き見!小冊子付き特装版`.
        let end = self.text.trim_end().len();
        let cut = |word: &str| {
            length(word) >= 4
                && stated
                    .iter()
                    .any(|name| name.len() > word.len() && name.starts_with(word))
        };
        let mut reduced = String::with_capacity(self.text.len());
        let mut copied = 0;
        let mut clipped = false;
        // Whether the last word was one of the series name that the reading drops.
        let mut after = false;
        // The number the reading drops with the series.
        let mut number = None;
        for (at, range) in found.into_iter().enumerate() {
            let word = piece(&self.text[range.clone()], self.japanese);
            let dropped = if !within.contains(&range.start) {
                false
            } else if read.contains(&at) {
                true
            } else if range.end == end && !stated.contains(&word) && cut(&word) {
                clipped = !stored.full.contains(&word);
                clipped
            } else if names.names(&word) {
                !stored.full.contains(&word)
            } else {
                let placing = after
                    && names.placed.contains(&digits(&word))
                    && !stored.numbers.contains(&word);
                if placing {
                    number = Some(digits(&word));
                }
                placing
            };
            if dropped {
                reduced.push_str(&self.text[copied..range.start]);
                reduced.push(' ');
                copied = range.end;
            }
            after = dropped;
        }
        if reduced.is_empty() {
            return None;
        }
        reduced.push_str(&self.text[copied..]);
        // A volume read from that number goes with it.
        let volume = self
            .product
            .volume
            .as_deref()
            .filter(|volume| number.is_none() || volume_word(volume, self.japanese) != number);
        // A part read from the words after the volume goes with them, as the edition
        // `小冊子付き特装版` after `12`.
        let part = self.product.part_title.as_deref().filter(|part| {
            let mut kept = false;
            let text = title_text(part);
            spans(
                strip_notes(&text, &mut Vec::new(), self.japanese),
                |_, raw| {
                    pieces(raw, |range| {
                        let word = piece(&raw[range], self.japanese);
                        kept |= !stated.contains(&word) || stored.full.contains(&word);
                    });
                },
            );
            kept
        });
        let mut title = Title::new(&reduced, volume, part);
        title.cut = clipped;
        Some(title)
    }

    /// The label of the edition whose first letters end the listing, as a store cuts the label
    /// `いろんな栢くんを覗き見!小冊子付き特装版` to `いろんな栢くんを覗き見!小冊子`: the edition the
    /// listing states, when the labels that begin so are one.
    pub(super) fn clipped_label(&self, editions: &[&Edition]) -> Option<String> {
        let end = self.text.trim_end().len();
        let mut last = None;
        spans(&self.text, |start, raw| {
            pieces(raw, |range| {
                if start + range.end == end {
                    last = Some(piece(&raw[range], self.japanese));
                }
            });
        });
        let word = last.filter(|word| length(word) >= 4)?;
        let mut labels = editions
            .iter()
            .filter_map(|edition| edition.label.as_deref().map(folded))
            .filter(|label| {
                let mut words = Vec::new();
                name_words(label, self.japanese, &mut words);
                words
                    .iter()
                    .any(|name| name.len() > word.len() && name.starts_with(word.as_str()))
            });
        let label = labels.next()?;
        labels.all(|other| other == label).then_some(label)
    }

    /// The indexes of the pieces of the title, at the byte ranges `found`, that spell a series
    /// name in kana: consecutive pieces of kana alone whose consonants are those of one of the
    /// `spoken` names, and that the stored title does not hold.
    fn spoken_series(
        &self,
        found: &[std::ops::Range<usize>],
        spoken: &[Vec<char>],
        stored: &Title,
    ) -> Vec<usize> {
        let mut read = Vec::new();
        if spoken.is_empty() {
            return read;
        }
        let kana = |range: &std::ops::Range<usize>| {
            self.text[range.clone()]
                .chars()
                .all(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
        };
        let mut first = 0;
        while first < found.len() {
            let mut text = String::new();
            let mut last = None;
            for (at, range) in found.iter().enumerate().skip(first) {
                if !kana(range) || stored.full.contains(&key(&self.text[range.clone()])) {
                    break;
                }
                text.push_str(&self.text[range.clone()]);
                if spoken.contains(&kana_sound(&text)) {
                    last = Some(at);
                }
            }
            match last {
                Some(last) => {
                    read.extend(first..=last);
                    first = last + 1;
                }
                None => first += 1,
            }
        }
        read
    }

    /// Keep only the best reading of a book. Publication evidence for each reading
    /// comes from one edition, never the date of one with the publisher of another.
    pub(super) fn candidate<'a>(&self, book: &'a Book, books: &[Book]) -> Option<Candidate<'a>> {
        std::iter::once(Spelling::primary(book))
            .chain(alternatives(book))
            .filter_map(|spelling| self.reading(book, books, spelling))
            .reduce(Candidate::better)
    }

    /// How the people the product names agree with the `authors` of the book, unless others wrote
    /// it.
    fn credit(&self, book: &Book, authors: &[Name]) -> Option<Credit> {
        match credit(&self.names, &self.imprints, book, authors) {
            Credit::Conflict if self.names.len() >= 3 && authors.len() == 1 => {
                Some(Credit::Collective)
            }
            Credit::Conflict => None,
            other => Some(other),
        }
    }

    fn reading<'a>(
        &self,
        book: &'a Book,
        books: &[Book],
        spelling: Spelling<'_>,
    ) -> Option<Candidate<'a>> {
        // Others wrote most books of a library: tell so before reading the title.
        let authors = spelling.people();
        let credit = self.credit(book, &authors)?;
        let heading = spelling.key();
        let same = same_heading(&heading, &self.heading);
        if !same {
            // `上巻` run into a title is no word of its own, yet the title beside it tells the
            // volume.
            if let Some(apart) = volume_apart(spelling.title, spelling.part, &self.heading) {
                return self.reading(book, books, spelling.apart(&apart));
            }
            if contradictory_volume(&heading, &self.heading) {
                return None;
            }
            if let Some(product) = self.product.volume_apart(&heading) {
                return Page::new(&product).reading(book, books, spelling);
            }
        }
        let title = &self.title;
        let parse = |text: &str| Title::new(text, spelling.volume, spelling.part);
        let main = main_heading(spelling.title);
        let primary = (main != spelling.title)
            .then(|| parse(&main))
            .filter(|primary| {
                // The listing may put the series before it, as `外国法入門双書 アメリカ憲法入門`,
                // or the label of another format, as `中公文庫 アスリーツ` for the hardcover
                // `アスリーツ = ATHLETES`.
                title.same_words(primary)
                    || title.key.ends_with(primary.key.as_str())
                        && title.words.ends_with(&primary.words)
                    || self
                        .without_series(book, primary)
                        .is_some_and(|reading| reading.same_words(primary))
            });
        let mut stored = primary.unwrap_or_else(|| parse(spelling.title));
        // A listing that names the series of the book in a note states the number the series
        // gives it there, if at all, as `ドレッドダンジョン (アリアンロッドシナリオ集)` for
        // `アリアンロッドRPG シナリオ集3 ドレッドダンジョン` of `アリアンロッドシナリオ集 ; 3`.
        for series in book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .flat_map(|edition| &edition.series)
        {
            let entry = folded(&series.name);
            let (names, number) = entry.split_once(" ; ").unwrap_or((&entry, ""));
            let mut placed = Vec::new();
            digit_runs(number, &mut placed);
            let named = names.split(". ").any(|name| {
                let name = key(name);
                !name.is_empty()
                    && title.notes.iter().any(|note| {
                        note.strip_prefix(name.as_str())
                            .is_some_and(|rest| rest.is_empty() || placed.contains(&digits(rest)))
                    })
            });
            if named {
                stored.binding.retain(|n| !placed.contains(n));
            }
        }
        let reduced = self.without_series(book, &stored);
        // A trailing imprint in parentheses can hide another bracketed part
        // from the parser. Remove only a series recorded on this book, then
        // parse the remaining title just as we parse the stored heading.
        let unmarked = book
            .editions
            .iter()
            .filter(|e| e.archived_at.is_none() && spelling.source.is_none_or(|s| s.id == e.id))
            .flat_map(|edition| &edition.series)
            .find_map(|series| before_known_series(&self.product.title, &series.name))
            .map(|text| {
                Title::new(
                    &main_heading(text),
                    self.product.volume.as_deref(),
                    self.product.part_title.as_deref(),
                )
            });
        // With several books under the same heading a suffix can be the name
        // of another book, not a descriptive subtitle.
        let shared = |heading: &str| {
            books.iter().any(|other| {
                other.id != book.id
                    && other.archived_at.is_none()
                    && key(&title_text(&other.title)).starts_with(heading)
            })
        };
        let own = |word: &str| {
            !books.iter().any(|other| {
                other.id != book.id
                    && other.archived_at.is_none()
                    && key(&title_text(&other.title)).contains(word)
                    && !telling(
                        &Title::new(
                            &other.title,
                            other.volume.as_deref(),
                            other.part_title.as_deref(),
                        )
                        .words,
                    )
                    .eq(telling(&stored.words))
            })
        };
        // A supervisor credited only by the library is not a contradictory byline.
        // Require independent support if the listing credits nobody else, or if
        // the matched name itself is only a supporting credit.
        let supporting = !self.names.is_empty() && !names_writer(&self.names, &authors)
            || credit.shared() && !names_writer(&authors, &self.names);
        // The first volume can be filed under a series compiled by a group
        // that bears its name. Require that name in the individual title too.
        let collective_heading = self.names.len() >= 3
            && authors.len() == 1
            && !credit.shared()
            && spelling.volume == Some("1")
            && title.binding.is_empty()
            && ["同人", "研究会", "編集委員会", "編纂委員会"]
                .iter()
                .any(|suffix| {
                    authors[0].key.strip_suffix(suffix).is_some_and(|stem| {
                        length(stem) >= 4
                            && stored.key.starts_with(stem)
                            && title.key.contains(stem)
                    })
                });
        let joint = authors
            .iter()
            .filter(|author| self.names.iter().any(|n| same_name(n, author)))
            .take(2)
            .count()
            == 2;
        let embedded = stored.label.as_deref().filter(|_| {
            book.editions
                .iter()
                .filter(|e| e.archived_at.is_none())
                .nth(1)
                .is_none()
        });
        let mut publications = book
            .editions
            .iter()
            .filter(|edition| {
                edition.archived_at.is_none()
                    && spelling.source.is_none_or(|source| source.id == edition.id)
            })
            .filter_map(|edition| {
                let label = edition.label.as_deref().map(folded);
                let label = label.as_deref().or(embedded);
                (!labels_conflict(self.label.as_deref(), label)).then(|| {
                    (
                        self.imprint(&stored, edition),
                        when(self.date.as_deref(), edition),
                        Some(edition),
                        self.label
                            .as_deref()
                            .zip(label)
                            .is_some_and(|(mine, theirs)| labels_agree(mine, theirs)),
                    )
                })
            })
            .collect::<Vec<_>>();
        let different_edition =
            publications.is_empty() && book.editions.iter().any(|e| e.archived_at.is_none());
        if publications.is_empty() {
            // No edition can be the product, yet the publisher still vouches for another year's
            // edition of an annual the catalogue records as a book of its own.
            let annual = |label: Option<&str>| label.is_some_and(|label| yearly(label).is_some());
            let imprint = book
                .editions
                .iter()
                .filter(|edition| edition.archived_at.is_none())
                .filter(|edition| {
                    annual(self.label.as_deref())
                        && annual(edition.label.as_deref().map(folded).as_deref().or(embedded))
                })
                .map(|edition| self.imprint(&stored, edition))
                .max_by_key(|imprint| imprint.points())
                .unwrap_or(Imprint::Missing);
            publications.push((imprint, When::Unknown, None, false));
        }
        let whole = same.then_some(&stored);
        [Some(title), reduced.as_ref(), unmarked.as_ref(), whole]
            .into_iter()
            .flatten()
            .map(|reading| (reading, &stored))
            .chain(title.shelved(&stored))
            .filter_map(|(reading, stored)| {
                TitleSignals::new(reading, stored, shared, own).map(|title| (reading, title))
            })
            .flat_map(|(reading, title)| {
                publications
                    .iter()
                    .map(move |&(imprint, when, edition, numbered)| Signals {
                        title,
                        manual: title.manual
                            && edition.is_none_or(|edition| {
                                !edition.label.as_deref().is_some_and(|label| {
                                    CORE.iter().any(|kind| label.contains(kind))
                                }) && !edition.series.iter().any(|series| {
                                    let series = key(&folded(&series.name));
                                    !series.is_empty() && reading.notes.contains(&series)
                                })
                            }),
                        different_edition,
                        maker: imprint == Imprint::Same && self.imprints.is_empty(),
                        supporting,
                        credit,
                        collective_heading,
                        joint,
                        imprint,
                        when,
                        numbered,
                    })
            })
            .filter_map(|signals| Candidate::consider(book, signals))
            .reduce(Candidate::better)
    }
}
