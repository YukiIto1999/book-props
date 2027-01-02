//! Turn titles, volume and part fields into one comparable representation.
use super::super::text::{
    KINDS, SEPARATORS, Shelved, collection, counts, digit_runs, digits, format, halved,
    inline_edition, kept, key, raw_words, segments, shelved, spelled, split_scripts,
    split_statement, split_word, statement, strip_notes, support_names, supported_at, supports,
    title_text, volume_word,
};
use super::{Need, Shelf, Title, grams, part_name, series_code};
use book_props_statement::{edition_number, with_extra};

impl Shelf {
    fn of(text: &str, volume: Option<&str>, part: Option<&str>) -> Option<Self> {
        let Shelved { name, note, rest } = shelved(text)?;
        // A volume or a part read from the name or its code goes with them.
        let (shelf, work) = (key(note), key(&rest));
        let kept = |value: &&str| {
            let value = key(&title_text(value));
            work.contains(&value) || !shelf.contains(&value)
        };
        Some(Self {
            coded: shelf != name,
            name,
            title: Title::parse(
                &format!("{rest}【{note}】"),
                volume.filter(kept),
                part.filter(kept),
            ),
        })
    }
}

impl Title {
    pub(in crate::matching::linkage) fn new(
        title: &str,
        volume: Option<&str>,
        part: Option<&str>,
    ) -> Self {
        let text = title_text(title);
        let mut title = Self::parse(&text, volume, part);
        if let Some(shelf) = Shelf::of(&text, volume, part) {
            title.codes.extend(shelf.title.codes.iter().cloned());
            title.shelf = Some(Box::new(shelf));
        }
        title
    }

    /// The title read from the text that [`title_text`] gives.
    fn parse(text: &str, volume: Option<&str>, part: Option<&str>) -> Self {
        let japanese = !key(text).is_ascii();
        let mut notes = Vec::new();
        let body = strip_notes(text, &mut notes, japanese);
        // A note in angle brackets names a part of the work, as `パラノイア〈インターナルセキュリティ〉`,
        // where another bracket may hold the store's series. One with a number states the years
        // or the volume instead, as `〈令和09-10年〉`, which the other title may write otherwise, and
        // the name of a collection is none, as `〈北選書〉`.
        let angled = |note: &str| {
            text[..note.as_ptr().addr() - text.as_ptr().addr()].ends_with('〈')
                && !note.chars().any(|c| c.is_ascii_digit())
                && !statement(note.trim())
                && format(note).is_none()
                && collection(&key(note)).is_none()
        };
        let mut collected = Collected {
            required: notes
                .iter()
                .filter(|note| {
                    (part_name(note) || angled(note)) && volume_word(note, japanese).is_none()
                })
                .map(|note| Need::Text(key(note)))
                .collect(),
            label: notes
                .iter()
                .map(|note| note.trim())
                .find(|note| statement(note))
                .or_else(|| inline_edition(body))
                .map(str::to_owned),
            japanese,
            ..Collected::default()
        };
        let codes = notes.iter().filter_map(|note| series_code(note)).collect();
        collected.support = notes.iter().flat_map(|note| support_names(note)).collect();
        collected.body(body);
        let mut form = notes.iter().find_map(|note| format(note));
        let mut named = Vec::new();
        for (extra, is_part) in [(volume, false), (part, true)] {
            let Some(extra) = extra else {
                continue;
            };
            let extra = title_text(extra);
            let mut remarks = Vec::new();
            let extra = strip_notes(&extra, &mut remarks, japanese);
            form = form.or_else(|| remarks.iter().find_map(|note| format(note)));
            if let Some(added) = collected.extra(extra, is_part)
                && is_part
            {
                named = added;
            }
        }
        let Collected {
            words,
            mut atoms,
            mut numbers,
            mut binding,
            mut volumes,
            mut proper_words,
            parts,
            glued,
            required,
            label,
            edition_subtitle,
            support,
            ..
        } = collected;
        // A note may say more than the edition, as `令和9年度版(新様式対応)` or `第3版 特典付き`.
        let label = label.or_else(|| {
            notes
                .iter()
                .flat_map(|note| raw_words(note, japanese))
                .map(|(word, _)| word)
                .find(|word| statement(word))
                .map(str::to_owned)
        });
        let place = (!named.is_empty())
            .then(|| {
                (0..proper_words.len())
                    .rev()
                    .find(|&at| proper_words[at..].starts_with(&named))
            })
            .flatten();
        if (volume.is_some() || !binding.is_empty())
            && let Some(at) = place
        {
            proper_words.drain(at..at + named.len());
        }
        let noted = notes
            .iter()
            .map(|note| {
                let mut found = Vec::new();
                let mut stated = Vec::new();
                split_scripts(note, japanese, &mut found);
                for word in &found {
                    digit_runs(word, &mut stated);
                }
                (found.concat(), stated)
            })
            .collect();
        let notes: Vec<String> = notes
            .iter()
            .filter(|note| !statement(note.trim()) && format(note).is_none())
            .map(|note| key(note))
            .filter(|note| !note.is_empty())
            .collect();
        let asides = body
            .match_indices('(')
            .filter_map(|(at, _)| body[at + 1..].split_once(')'))
            .map(|(aside, _)| key(aside))
            .filter(|aside| !aside.is_empty())
            .collect();
        let mut full = Vec::new();
        let mut labelled: Vec<(String, Vec<String>)> = Vec::new();
        let mut naming: Option<usize> = None;
        for (raw, japanese) in raw_words(text, japanese) {
            let (head, statement) = split_statement(raw);
            let start = full.len();
            split_word(head, japanese, &mut full);
            for at in start..full.len() {
                let word = &full[at];
                if word.is_empty() {
                    continue;
                }
                if !word.bytes().all(|b| b.is_ascii_digit()) {
                    naming = Some(at);
                    continue;
                }
                let name = naming.map_or("", |at| full[at].as_str());
                let number = digits(word);
                match labelled.iter_mut().find(|(other, _)| other == name) {
                    Some((_, numbers)) if numbers.contains(&number) => {}
                    Some((_, numbers)) => numbers.push(number),
                    None => labelled.push((name.to_owned(), vec![number])),
                }
            }
            if let Some(statement) = statement {
                split_word(statement, japanese, &mut full);
            }
        }
        atoms.sort_unstable();
        let stated = |words: &[String]| -> Vec<&'static str> {
            KINDS
                .iter()
                .copied()
                .filter(|marker| {
                    words
                        .iter()
                        .chain(&notes)
                        .any(|word| word.ends_with(marker))
                })
                .collect()
        };
        let kinds = stated(&words);
        let named_kinds = stated(&proper_words);
        numbers.extend_from_slice(&binding);
        numbers.sort_unstable();
        numbers.dedup();
        binding.sort_unstable();
        binding.dedup();
        volumes.sort_unstable();
        volumes.dedup();
        let key = words.concat();
        let proper = proper_words.concat();
        let full_key = full.concat();
        Self {
            grams: grams(&key),
            full_grams: grams(&full_key),
            full_key,
            parts,
            glued,
            part: named.concat(),
            part_words: named,
            volumes,
            key,
            words,
            atoms,
            full,
            numbers,
            binding,
            label,
            edition_subtitle,
            format: form,
            proper,
            notes,
            noted,
            required,
            codes,
            labelled,
            kinds,
            named_kinds,
            cut: false,
            asides,
            support,
            shelf: None,
        }
    }
}

/// The words [`Title::new`] collects from a title and the volume and part a store gives apart.
#[derive(Default)]
struct Collected {
    words: Vec<String>,
    atoms: Vec<String>,
    numbers: Vec<String>,
    binding: Vec<String>,
    volumes: Vec<String>,
    proper_words: Vec<String>,
    parts: Vec<usize>,
    glued: Vec<usize>,
    required: Vec<Need>,
    label: Option<String>,
    edition_subtitle: bool,
    support: Vec<String>,
    japanese: bool,
}

impl Collected {
    /// Adds the words of the title without its notes, part by part. A subtitle that states an
    /// edition in English, as `: the 2nd edition`, keeps its words but also gives the label.
    fn body(&mut self, body: &str) {
        let mut proper = true;
        for segment in segments(body) {
            if !self.words.is_empty() && edition_number(segment.trim()).is_some() {
                self.edition_subtitle = true;
                self.label.get_or_insert_with(|| segment.trim().to_owned());
            }
            self.parts.push(self.words.len());
            self.support.extend(support_names(segment));
            let mut counted = counts(segment);
            let raws = raw_words(segment, self.japanese);
            if !self.words.is_empty() && supports(segment) {
                for &(raw, japanese) in &raws {
                    if split_statement(raw).1.is_some() {
                        self.word(raw, japanese, false, &mut counted);
                    } else {
                        self.plain(raw, japanese, self.words.len(), false, &mut counted);
                    }
                }
                proper = false;
                continue;
            }
            let latin = |raw: &str| raw.len() >= 2 && raw.bytes().all(|b| b.is_ascii_alphabetic());
            for (at, &(raw, japanese)) in raws.iter().enumerate() {
                // Between English words of a subtitle a number counts what follows, as `100
                // Years` in `A Visual Encyclopedia of 100 Years`: it numbers no volume.
                let counting = !proper
                    && raw.bytes().all(|b| b.is_ascii_digit())
                    && at.checked_sub(1).is_some_and(|before| {
                        let before = raws[before].0;
                        latin(before)
                            && !["volume", "vol", "issue", "part", "no"]
                                .contains(&key(before).as_str())
                    })
                    && raws.get(at + 1).is_some_and(|&(after, _)| latin(after));
                if counting {
                    self.plain(raw, japanese, self.words.len(), proper, &mut counted);
                } else {
                    self.word(raw, japanese, proper, &mut counted);
                }
            }
            proper &= self.words.is_empty();
        }
    }

    /// Adds one word of the title. `japanese` tells whether a single letter of the word may be a
    /// Roman numeral, `proper` whether the word is in the title proper, and `counted` holds the
    /// numbers its part counts things with, as `3冊`.
    fn word(&mut self, raw: &str, japanese: bool, proper: bool, counted: &mut Vec<String>) {
        // Without a word break before an extra, its name can include the
        // title itself. Do not drop that title as an edition statement.
        let (rest, found) = if self.words.is_empty() && with_extra(raw) {
            (raw, Some(raw))
        } else {
            split_statement(raw)
        };
        if let Some(found) = found
            && self.label.is_none()
        {
            self.label = Some(found.to_owned());
        }
        // `Vol.` before a number only says that a volume follows.
        if matches!(key(rest).as_str(), "vol" | "volume" | "part") {
            return;
        }
        let start = self.words.len();
        // A volume is one word however it is written, as `第2巻`, `Vol.2` or `(2)`.
        if let Some(number) = volume_word(rest, japanese) {
            self.volume(number, proper);
        } else if let Some((number, half)) = halved(rest, japanese) {
            self.volume(number, proper);
            self.volume(half.to_owned(), proper);
        } else {
            self.plain(rest, japanese, start, proper, counted);
        }
        if proper {
            self.proper_words.extend_from_slice(&self.words[start..]);
        }
    }

    /// Adds a volume the title states as a word of its own.
    fn volume(&mut self, number: String, proper: bool) {
        self.atoms.push(number.clone());
        self.words.push(number.clone());
        // A store writes `: 0` after a title that has no volume.
        if proper || number != "0" {
            self.volumes.push(number.clone());
            self.binding.push(number);
        }
    }

    /// Adds a word that is not a volume, whose pieces start at `start` in `words`.
    fn plain(
        &mut self,
        rest: &str,
        japanese: bool,
        start: usize,
        proper: bool,
        counted: &mut Vec<String>,
    ) {
        // A subtitle may be left out, so only the title proper names a part.
        if proper && part_name(rest) {
            self.required.push(Need::Text(key(rest)));
        }
        split_scripts(rest, japanese, &mut self.words);
        self.glued.extend(start + 1..self.words.len());
        for piece in rest.split(|c: char| !kept(c)) {
            split_scripts(piece, japanese, &mut self.atoms);
        }
        let found = self.numbers.len();
        for word in &self.words[start..] {
            digit_runs(word, &mut self.numbers);
        }
        if !proper {
            return;
        }
        for number in &self.numbers[found..] {
            match counted.iter().position(|count| count == number) {
                Some(at) => {
                    counted.swap_remove(at);
                }
                None => self.binding.push(number.clone()),
            }
        }
    }

    /// Adds the volume or part a store gives apart from the title, unless the title already
    /// spells it, and returns its words. A store gives volume `0` to a title that has no volume,
    /// which adds nothing.
    fn extra(&mut self, extra: &str, is_part: bool) -> Option<Vec<String>> {
        // A catalogue may record the edition an annual book dates by, as `2027年版`, as its
        // volume, which a listing states as the edition.
        let whole = extra.trim();
        if !is_part && !whole.contains(char::is_whitespace) && statement(whole) {
            self.label.get_or_insert_with(|| whole.to_owned());
            return None;
        }
        // What the book supports, as `14/Plus対応` after the subtitle a store gives as the part,
        // names no part.
        let extra = if is_part {
            self.support.extend(support_names(extra));
            if supports(extra) {
                return None;
            }
            supported_at(extra).map_or(extra, |at| &extra[..at])
        } else {
            extra
        };
        let numbers = volume_numbers(extra, self.japanese);
        // A title may end in the volume without a break, as `星の設計二`, which reads as a word there.
        let name = key(extra);
        if !is_part
            && !numbers.is_empty()
            && !name.is_ascii()
            && numbers
                .iter()
                .all(|n| n.bytes().all(|b| b.is_ascii_digit()))
            && self
                .words
                .iter()
                .any(|word| word.len() > name.len() && word.ends_with(&name))
        {
            self.required.push(Need::Text(name.clone()));
            return Some(vec![name]);
        }
        if !is_part && matches!(numbers.as_slice(), [only] if only == "0") {
            return None;
        }
        let mut added = Vec::new();
        if numbers.is_empty() {
            for raw in extra.split(|c: char| c.is_whitespace() || SEPARATORS.contains(c)) {
                split_word(raw, self.japanese, &mut added);
            }
        } else {
            added.clone_from(&numbers);
        }
        let joined = added.concat();
        if !is_part {
            self.require(&numbers, &joined);
        }
        // A volume named by a word, as `悪`, may end the series name, as `シノビガミ悪`.
        let glued = || {
            numbers.is_empty()
                && self
                    .words
                    .iter()
                    .any(|word| word.ends_with(joined.as_str()))
        };
        if added.is_empty() || glued() {
            return Some(added);
        }
        if spelled(&self.words, &joined) {
            // A catalogue heading spells the volume after the subtitle; it still names the
            // volume of the title proper.
            if !numbers.is_empty() && !is_part && !spelled(&self.proper_words, &joined) {
                self.proper_words.extend_from_slice(&added);
            }
            return Some(added);
        }
        if numbers.is_empty() {
            for word in &added {
                digit_runs(word, &mut self.binding);
            }
        } else {
            self.binding.extend_from_slice(&numbers);
        }
        self.proper_words.extend_from_slice(&added);
        self.atoms.extend_from_slice(&added);
        self.words.extend_from_slice(&added);
        Some(added)
    }

    /// Records what the volume a store gives apart from the title asks of the other title: each
    /// number it states, or else its words.
    fn require(&mut self, numbers: &[String], joined: &str) {
        if numbers.is_empty() {
            if !joined.is_empty() {
                self.required.push(Need::Text(joined.to_owned()));
            }
            return;
        }
        for number in numbers {
            self.volumes.push(number.clone());
            self.required.push(Need::Word(number.clone()));
        }
    }
}

/// The numbers a volume a store gives apart from the title states, if it states one. A catalogue
/// can append the issue year to a serial number, e.g. Issue01(2022), or give the half of a volume
/// after it, as `第1巻上`, which the title spells as two words.
fn volume_numbers(extra: &str, japanese: bool) -> Vec<String> {
    volume_word(extra, japanese)
        .or_else(|| {
            let (issue, year) = extra.strip_suffix(')')?.rsplit_once('(')?;
            (issue.starts_with("issue")
                && year.len() == 4
                && year.bytes().all(|b| b.is_ascii_digit()))
            .then(|| volume_word(issue, japanese))?
        })
        .map(|number| vec![number])
        .or_else(|| halved(extra, japanese).map(|(number, half)| vec![number, half.to_owned()]))
        .unwrap_or_default()
}
