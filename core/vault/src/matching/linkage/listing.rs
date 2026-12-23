//! Read a listing against a book, accounting for edition labels and series in the title.
use super::credits::{Credit, Name, credit, names, same_name};
use super::publication::{Imprint, When, imprint, imprints, labels_conflict, when};
use super::text::{
    SEPARATORS, digit_runs, digits, folded, kana_sound, key, latin_sound, length, piece, pieces,
    same_statement, spans, split_scripts, strip_notes, title_text, volume_word, yearly,
};
use super::title::{CORE, SeriesCode, Title, TitleSignals, series_code, telling};
use super::{Candidate, OFFER, Signals};
use crate::model::{Book, Edition, Product};
use crate::text::date_key;

/// The words of a series name or an edition label, split at spaces and separators.
fn name_words(name: &str, japanese: bool, words: &mut Vec<String>) {
    for raw in name.split(|c: char| c.is_whitespace() || SEPARATORS.contains(c)) {
        split_scripts(raw, japanese, words);
    }
}

/// The series names and edition labels of the editions of a book, which a listing may put into
/// its title.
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
    fn of(book: &Book, japanese: bool) -> Self {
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
            for text in names.chain(edition.label.as_deref().map(folded)) {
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

/// What the product page states besides the title.
pub(super) struct Page<'p> {
    /// The product title, folded, and its volume and part.
    text: String,
    volume: Option<&'p str>,
    part: Option<&'p str>,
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
    pub(super) fn new(product: &'p Product, title: &Title) -> Self {
        let text = title_text(&product.title);
        let mut codes = title.codes.clone();
        codes.extend(
            product
                .series
                .as_deref()
                .and_then(|series| series_code(&folded(series))),
        );
        Self {
            japanese: !key(&text).is_ascii(),
            text,
            volume: product.volume.as_deref(),
            part: product.part_title.as_deref(),
            names: names(&product.authors, &product.roles),
            imprints: product
                .details
                .publisher
                .as_deref()
                .map(imprints)
                .unwrap_or_default(),
            date: product.details.published_on.as_deref().and_then(date_key),
            label: product
                .label
                .as_deref()
                .map(folded)
                .or_else(|| title.label.clone()),
            codes,
        }
    }

    /// Whether the product names a number in a series in which the book has another number,
    /// written the same way: a series may number its books in two ways, as `7-29` and `174`.
    fn other_number(&self, book: &Book) -> bool {
        let stored: Vec<SeriesCode> = book
            .editions
            .iter()
            .filter(|edition| edition.archived_at.is_none())
            .flat_map(|edition| &edition.series)
            .filter_map(|series| series_code(&folded(&series.name)))
            .collect();
        self.codes.iter().any(|mine| {
            let mut alike = stored
                .iter()
                .filter(|theirs| {
                    theirs.name == mine.name
                        && theirs.numbers.len() == mine.numbers.len()
                        && theirs.marks == mine.marks
                })
                .peekable();
            alike.peek().is_some() && alike.all(|theirs| theirs.numbers != mine.numbers)
        })
    }

    /// How the product's publisher agrees with the edition's. A product without a publisher may
    /// name its maker in the title, as a store lists a game.
    fn imprint(&self, title: &Title, edition: &Edition) -> Imprint {
        if !self.imprints.is_empty() {
            return imprint(&self.imprints, edition);
        }
        let named = edition
            .details
            .publisher
            .as_deref()
            .map(imprints)
            .unwrap_or_default()
            .iter()
            .any(|name| title.words.contains(name));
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
        let names = Stated::of(book, self.japanese);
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
            .volume
            .filter(|volume| number.is_none() || volume_word(volume, self.japanese) != number);
        // A part read from the words after the volume goes with them, as the edition
        // `小冊子付き特装版` after `12`.
        let part = self.part.filter(|part| {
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
    pub(super) fn candidate<'a>(
        &self,
        title: &Title,
        book: &'a Book,
        books: &[Book],
    ) -> Option<Candidate<'a>> {
        if self.other_number(book) {
            return None;
        }
        let parse =
            |text: &str| Title::new(text, book.volume.as_deref(), book.part_title.as_deref());
        // In catalogue notation `日本語書名 = English title : 副題` the
        // parallel title is optional. Drop it only if everything else,
        // including the subtitle and volume, exactly matches the listing.
        let primary = book.title.split_once(" = ").and_then(|(name, rest)| {
            let (translation, subtitle) = rest.split_at(rest.find(" : ").unwrap_or(rest.len()));
            if name.is_ascii()
                || !translation.is_ascii()
                || translation.bytes().any(|c| c.is_ascii_digit())
            {
                return None;
            }
            let primary = parse(&format!("{name}{subtitle}"));
            // The listing may put the series before it, as `外国法入門双書 アメリカ憲法入門`,
            // or the label of another format, as `中公文庫 アスリーツ` for the hardcover
            // `アスリーツ = ATHLETES`.
            (title.same_words(&primary)
                || title.key.ends_with(primary.key.as_str())
                    && title.words.ends_with(&primary.words)
                || self
                    .without_series(book, &primary)
                    .is_some_and(|reading| reading.same_words(&primary)))
            .then_some(primary)
        });
        let mut stored = primary.unwrap_or_else(|| parse(&book.title));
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
        let authors = names(&book.authors, &book.author_roles);
        let credit = match credit(&self.names, &authors) {
            // A body that publishes the book may stand as its writer, as an association for the
            // book its committee wrote: names that only repeat a publisher credit nobody.
            Credit::Conflict | Credit::Clash => {
                let publishers: Vec<String> = book
                    .editions
                    .iter()
                    .filter(|edition| edition.archived_at.is_none())
                    .filter_map(|edition| edition.details.publisher.as_deref())
                    .flat_map(imprints)
                    .chain(self.imprints.iter().cloned())
                    .collect();
                let people = |list: &[Name]| -> Vec<Name> {
                    list.iter()
                        .filter(|name| {
                            !imprints(&name.key)
                                .iter()
                                .any(|body| publishers.contains(body))
                        })
                        .cloned()
                        .collect()
                };
                credit(&people(&self.names), &people(&authors))
            }
            other => other,
        };
        let credit = match credit {
            Credit::Conflict if self.names.len() >= 3 && authors.len() == 1 => Credit::Collective,
            Credit::Conflict => return None,
            other => other,
        };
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
            .filter(|edition| edition.archived_at.is_none())
            .filter_map(|edition| {
                let label = edition.label.as_deref().map(folded);
                let label = label.as_deref().or(embedded);
                (!labels_conflict(self.label.as_deref(), label)).then(|| {
                    (
                        self.imprint(title, edition),
                        when(self.date.as_deref(), edition),
                        Some(edition),
                        self.label
                            .as_deref()
                            .zip(label)
                            .is_some_and(|(mine, theirs)| same_statement(mine, theirs)),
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
                .map(|edition| self.imprint(title, edition))
                .max_by_key(|imprint| imprint.points())
                .unwrap_or(Imprint::Missing);
            publications.push((imprint, When::Unknown, None, false));
        }
        [Some(title), reduced.as_ref()]
            .into_iter()
            .flatten()
            .filter_map(|reading| {
                TitleSignals::new(reading, &stored, shared, own).map(|title| (reading, title))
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
                        credit,
                        joint,
                        imprint,
                        when,
                        numbered,
                    })
            })
            .map(|signals| Candidate {
                book,
                score: signals.score(),
                signals,
            })
            .filter(|candidate| candidate.score >= OFFER)
            .reduce(|best, other| {
                if other.score > best.score {
                    other
                } else {
                    best
                }
            })
    }
}
