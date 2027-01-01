//! Parsed title and the evidence from comparing two titles.
mod comparison;
mod parse;
mod score;

use super::text::{
    Format, KINDS, alike, collection, counts, digit_runs, kana_sound, key, latin_sound, length,
    retargets, roman, spelled, spelled_from, spelling, yearly,
};
use crate::matching::text::similar;
pub(super) use comparison::{CORE, Overlap, telling};
use comparison::{
    Numbers, ending, foreign, incompatible, numbers, replaces, same_volume, sounds_alike, tells,
    word_cover,
};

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
    fn met(&self, other: &Title) -> bool {
        match self {
            Self::Word(word) => other.words.contains(word),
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
    /// The numbered series the notes name.
    pub(super) codes: Vec<SeriesCode>,
    /// Each word of the whole title, notes included, that numbers follow, with those numbers, as
    /// `part` with `5` and `6` in `[Part5&6 文法]`. Edition statements number nothing.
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
}

impl Title {
    /// Whether every kind the title names is one the other title states somewhere, or a word of
    /// its own before the end of the other title, which this title holds whole: a catalogue may
    /// drop the kind after the series name, as `リプレイ` from
    /// `ソード・ワールド2.5リプレイ … 冒険者たちの幻獣戦線`.
    fn kinds_within(&self, other: &Self) -> bool {
        let held = || {
            other
                .words
                .iter()
                .all(|word| self.full_key.contains(word.as_str()))
        };
        self.named_kinds.iter().all(|kind| {
            other.kinds.contains(kind)
                || other.words.last().is_some_and(|last| {
                    self.words
                        .iter()
                        .position(|word| word == kind)
                        .is_some_and(|at| self.words[at + 1..].contains(last))
                        && held()
                })
        })
    }

    /// A kind following a complete title names a companion of that book. A kind after
    /// just the series name may instead be omitted by the catalogue.
    fn companion(&self, other: &Self) -> bool {
        self.words.iter().enumerate().any(|(at, word)| {
            if !KINDS.contains(&word.as_str()) || other.kinds.contains(&word.as_str()) {
                return false;
            }
            let start = self
                .parts
                .iter()
                .rev()
                .find(|&&start| start <= at)
                .copied()
                .unwrap_or(0);
            spelled(&self.words[start..at], &other.key)
        })
    }

    /// Whether this title is words of its own, as the label a store files a book under, followed
    /// by the start of the stored title: its title proper of two words or more, or the title cut
    /// to a fixed width, as `花とゆめコミックススペシャル 魔導書令嬢 〈1〉 - 伝説の魔導書を修復したら最強の精霊が味方になりまし`
    /// for `魔導書令嬢 : 伝説の魔導書を修復したら最強の精霊が味方になりました 1`. Where each puts
    /// its volume does not matter.
    fn after_label(&self, stored: &Self) -> bool {
        let unnumbered = |title: &Self, words: &[String]| -> String {
            words
                .iter()
                .filter(|word| !title.volumes.contains(word))
                .map(String::as_str)
                .collect()
        };
        let whole = unnumbered(stored, &stored.words);
        (1..self.words.len()).any(|lead| {
            let rest = unnumbered(self, &self.words[lead..]);
            self.words[..lead]
                .iter()
                .all(|word| word.chars().any(char::is_alphabetic) && !stored.full.contains(word))
                // A one-word title needs another word or the same edition, as `2022～2023年版`.
                && (rest == stored.proper
                    && (self.words.len() - lead >= 2
                        || self.label.is_some() && self.label == stored.label)
                    || length(&rest) >= CUT && whole.len() > rest.len() && whole.starts_with(&rest))
        })
    }

    /// Whether this title holds every telling word of the other, wherever it puts them and
    /// whatever it inserts, as `ナイトウィザード The 2nd Edition ファンブック スターダスト・ティアーズ`
    /// holds `ナイトウィザード スターダスト・ティアーズ`. A run of Latin words it lacks is held by a
    /// kana word of this title that reads it, as `パワー・オブ・ラブ` reads `POWER of LOVE`; half
    /// the consonants are not a reading, as `サプリメント` is none of `STAR LIGHT`.
    fn holds_words(&self, other: &Self) -> bool {
        let reads = |run: &str| {
            let sound = latin_sound(run);
            self.words.iter().any(|word| {
                word.chars().all(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
                    && alike(&sound, &kana_sound(word)) >= 0.7
            })
        };
        let mut run = String::new();
        for word in telling(&other.words) {
            if self.full_key.contains(word.as_str()) {
                if !run.is_empty() && !reads(&run) {
                    return false;
                }
                run.clear();
            } else if word.bytes().all(|b| b.is_ascii_alphanumeric())
                && word.bytes().any(|b| b.is_ascii_alphabetic())
            {
                if !run.is_empty() {
                    run.push(' ');
                }
                run.push_str(word);
            } else {
                return false;
            }
        }
        run.is_empty() || reads(&run)
    }

    /// A store may attach a Roman volume to a Latin heading. Only split it at a known
    /// heading, with both the catalogue's number and its distinctive part title present.
    fn joined_volume(&self, stored: &Self) -> bool {
        if !self.binding.is_empty() || stored.part.is_empty() || !self.key.ends_with(&stored.part) {
            return false;
        }
        let [volume] = stored.volumes.as_slice() else {
            return false;
        };
        let Some(head) = stored.proper.strip_suffix(volume) else {
            return false;
        };
        !head.is_empty()
            && head.is_ascii()
            && self.words.first().is_some_and(|word| {
                word.strip_prefix(head)
                    .and_then(|suffix| roman(suffix, true))
                    .is_some_and(|n| volume.parse() == Ok(n))
            })
    }

    /// Whether the title states no number, gives the whole heading of the stored title, which
    /// adds only a volume to it, and runs on past the heading with words of its own, as
    /// `姉さま河岸見世相談処 未練づくし` for `姉さま河岸見世相談処. [2]`: a store may name a volume
    /// by its part title where the catalogue numbers it. Another volume may bear that name as
    /// well, so this only offers the book.
    fn titles_volume(&self, stored: &Self) -> bool {
        let [volume] = stored.volumes.as_slice() else {
            return false;
        };
        self.numbers.is_empty()
            && stored.part.is_empty()
            && stored
                .key
                .strip_suffix(volume.as_str())
                .is_some_and(|head| {
                    !head.is_empty() && !self.key.ends_with(head) && spelled(&self.words, head)
                })
    }

    /// The catalogue repeats the Latin heading in kana where the store states the
    /// language. A second name in kana, rather than a reading, must stay distinct.
    fn translated(&self, stored: &Self) -> bool {
        let Some(name) = self.key.strip_suffix("日本語版") else {
            return false;
        };
        let Some(reading) = stored.key.strip_prefix(name) else {
            return false;
        };
        if !name.bytes().all(|b| b.is_ascii_alphabetic())
            || !reading.chars().all(|c| matches!(c, 'ァ'..='ヺ' | 'ー'))
        {
            return false;
        }
        let sound = latin_sound(name);
        sound.len() >= 3 && sound == kana_sound(reading)
    }

    /// A bracketed section completes the title proper. Compare the individual
    /// numbers as well as the joined text so that 1–4 cannot stand for 14.
    fn completes_section(&self, stored: &Self) -> bool {
        self.binding.is_empty()
            && self.noted.iter().any(|(note, numbers)| {
                !numbers.is_empty()
                    && *numbers == stored.binding
                    && note.starts_with(|c: char| c.is_ascii_digit())
                    && note.chars().any(char::is_alphabetic)
                    && stored
                        .proper
                        .strip_suffix(note)
                        .is_some_and(|head| length(head) >= 4 && self.key.ends_with(head))
            })
    }

    /// An annual's series may move from the front to the end without a
    /// separator. The cut must be a word boundary, and both halves must survive.
    fn rotated_heading(&self, other: &Self) -> bool {
        if self.key.len() != other.key.len()
            || !self.binding.is_empty()
            || !other.binding.is_empty()
        {
            return false;
        }
        let mut at = 0;
        self.words.iter().any(|word| {
            at += word.len();
            let (prefix, subject) = self.key.split_at(at);
            other.key.strip_prefix(subject) == Some(prefix)
                && length(prefix) >= 3
                && length(subject) >= 4
        })
    }

    /// A heading may put the work in parentheses after its part title. It must name
    /// both, and any volume number in the note must agree.
    fn names_part(&self, other: &Self) -> bool {
        if other.part.is_empty() || self.key != other.part || !self.binding.is_empty() {
            return false;
        }
        let work: String = other
            .words
            .iter()
            .filter(|word| !other.volumes.contains(word))
            .map(String::as_str)
            .collect();
        let work = work.strip_suffix(&other.part).unwrap_or(&work);
        !work.is_empty()
            && self.noted.iter().any(|(note, stated)| {
                note.contains(work) && stated.iter().all(|n| other.volumes.contains(n))
            })
    }

    /// Whether the title gives the other whole and ends with a section of words the other lacks
    /// and every number it states, as `アイダ王女の小さな月―魔法の国ザンス〈21〉` for
    /// `アイダ王女の小さな月`: the name and number of a series a store adds, when the other title
    /// states no number at all, not a volume of the work.
    fn numbers_in_series(&self, other: &Self) -> bool {
        if self.binding.is_empty() || !other.numbers.is_empty() {
            return false;
        }
        (0..self.words.len())
            .filter_map(|start| spelled_from(&self.words, start, &other.key))
            .any(|end| {
                let rest = &self.words[end..];
                self.parts.contains(&end)
                    && rest.last().is_some_and(|last| self.binding.contains(last))
                    && self.binding.iter().all(|number| rest.contains(number))
                    && rest.iter().all(|word| {
                        self.binding.contains(word)
                            || tells(word) && !other.full_key.contains(word.as_str())
                    })
                    && rest.iter().any(|word| !self.binding.contains(word))
            })
    }

    /// A store puts the series first; the catalogue appends it to the book's
    /// own title as a subtitle, sometimes followed by the kind of supplement.
    /// Both names must be complete, not just shared words of a series.
    fn series_first(&self, other: &Self) -> bool {
        if other.proper.is_empty() || self.proper != self.key || other.proper == other.key {
            return false;
        }
        let Some(series) = self.proper.strip_suffix(&other.proper) else {
            return false;
        };
        length(series) >= 2
            && tells(series)
            && tells(&other.proper)
            && spelling(&self.words, series).is_some()
            && other
                .key
                .strip_prefix(&other.proper)
                .and_then(|subtitle| subtitle.strip_prefix(series))
                .is_some_and(|rest| {
                    rest.is_empty()
                        || KINDS.contains(&rest)
                        || CORE.contains(&rest)
                        || rest
                            .strip_prefix("拡張")
                            .is_some_and(|kind| CORE.contains(&kind))
                })
    }

    /// Whether every telling word of the title proper is one the other title holds: the words
    /// the title adds stand in its subtitles, which a catalogue may leave out or move.
    fn proper_within(&self, other: &Self) -> bool {
        let end = self
            .parts
            .iter()
            .copied()
            .find(|&start| start > 0)
            .unwrap_or(self.words.len());
        telling(&self.words[..end]).all(|word| other.full_key.contains(word.as_str()))
    }

    /// The other heading must occur as whole words. A numbered volume can omit its
    /// part title, but an added name such as `上級ルールブック` identifies a sibling.
    fn heading(&self, other: &Self) -> Heading {
        // A name glued inside a phrase on both sides, as `JavaScript` in
        // `PythonとJavaScriptではじめる`, is a word of that phrase, not a heading.
        let standing = (0..self.words.len()).find_map(|start| {
            spelled_from(&self.words, start, &other.key)
                .filter(|end| !(self.glued.contains(&start) && self.glued.contains(end)))
        });
        let Some(end) = standing else {
            return if !other.part.is_empty() && other.proper == self.key {
                Heading::Complete
            } else {
                Heading::Absent
            };
        };
        let next = self
            .parts
            .iter()
            .copied()
            .find(|&start| start >= end)
            .unwrap_or(self.words.len());
        if self.words[end..next].iter().any(|word| {
            !CORE.contains(&word.as_str()) && CORE.iter().any(|core| word.ends_with(core))
        }) {
            Heading::Sibling
        } else {
            Heading::Complete
        }
    }

    /// The store cut the subtitle short, not the title proper. A complete
    /// subtitle followed by a second one in the catalogue is also a prefix.
    pub(super) fn clips_subtitle(&self, stored: &Self, body: Overlap) -> bool {
        !stored.proper.is_empty()
            && !stored.edition_subtitle
            && self.key.len() > stored.proper.len()
            && self.key.len() < stored.key.len()
            && self.key.starts_with(&stored.proper)
            && stored.key.starts_with(&self.key)
            && (body.dice >= ALIKE || spelled(&stored.words, &self.key))
    }

    /// The title ends inside a word of the stored one, as a store cuts a long title to a fixed
    /// width.
    fn cut_within(&self, stored: &Self) -> bool {
        stored.key.len() > self.key.len()
            && stored.key.starts_with(&self.key)
            && self.words.last().is_some_and(|last| {
                !stored.words.contains(last)
                    && stored
                        .words
                        .iter()
                        .any(|word| word.len() > last.len() && word.starts_with(last.as_str()))
            })
    }

    /// A store may cut a long heading to fit and print the volume separately,
    /// before or after the subtitle. Compare the whole prefix, not a shared
    /// series name or a matching number somewhere inside a word. What a store
    /// prints after the volume may be the subtitle the catalogue puts before it.
    /// The stored title may open with a note the store prints as words, as
    /// `《最強ステータス》を引き継いで`, and gloss a word in brackets the store leaves out, as
    /// `婚約者（お姫様）`. Before a long title cut so, the store may set a label of Latin words the
    /// stored title lacks, as `HAREM`.
    fn clips_volume(&self, stored: &Self) -> bool {
        let [volume] = self.volumes.as_slice() else {
            return false;
        };
        if stored.volumes != self.volumes || !stored.part.is_empty() {
            return false;
        }
        let without = |words: &[String]| -> Option<String> {
            let at = words.iter().position(|word| word == volume)?;
            Some(
                words[..at]
                    .iter()
                    .chain(&words[at + 1..])
                    .map(String::as_str)
                    .collect(),
            )
        };
        let wholes: Vec<String> = [&stored.words, &stored.full]
            .into_iter()
            .filter_map(|words| without(words))
            .flat_map(|whole| {
                let unglossed = stored.asides.iter().fold(whole.clone(), |whole, aside| {
                    whole.replacen(aside.as_str(), "", 1)
                });
                [whole, unglossed]
            })
            .collect();
        let label = |word: &String| {
            word.len() >= 3
                && word.bytes().all(|b| b.is_ascii_alphabetic())
                && !stored.full.contains(word)
        };
        (0..self.words.len())
            .take_while(|&lead| self.words[..lead].iter().all(label))
            .any(|lead| {
                without(&self.words[lead..]).is_some_and(|prefix| {
                    !prefix.is_empty()
                        && (lead == 0 || length(&prefix) >= CUT)
                        && wholes
                            .iter()
                            .any(|whole| whole.len() > prefix.len() && whole.starts_with(&prefix))
                })
            })
    }

    /// An extra word in the middle of the title proper can name a different
    /// work even when both the series and the part at the end match. A number
    /// may be attached to that word in one listing and spaced in the other.
    fn inserts_word(&self, other: &Self, listing: bool) -> bool {
        if self.proper.len() <= other.proper.len() || self.proper.ends_with(&other.proper) {
            return false;
        }
        let gap = self.proper.len() - other.proper.len();
        let mut at = 0;
        for word in &self.words {
            if at >= other.proper.len() || !self.proper[at..].starts_with(word) {
                break;
            }
            if at != 0
                && let Some((extra, rest)) = word.split_at_checked(gap)
                // A store may insert a category between two words. A modifier
                // attached to the name itself changes it, in either direction: a
                // catalogue title that prefixes a word of the listing, as
                // `機械学習クックブック` for `クックブック`, names another book.
                && ((!listing
                    && (rest.is_empty()
                        || rest.starts_with(|c: char| c.is_ascii_digit())
                        || other.words.iter().any(|w| w == rest)))
                    || !rest.is_empty() && self.atoms.iter().any(|w| w == rest)
                        && other.words.iter().any(|w| w == rest))
                && tells(extra)
                && !KINDS.contains(&extra)
                && !other.full_key.contains(extra)
                && self.proper[at + gap..] == other.proper[at..]
            {
                return true;
            }
            if !other.proper[at..].starts_with(word) {
                break;
            }
            at += word.len();
        }
        false
    }

    /// Whether this title names a model by a Latin word right after its number that the other
    /// title leaves out before the same next word, as `iPhone 6s Plus 基本&活用ワザ` for
    /// `iPhone 6s基本&活用ワザ`: another model, which a store does not add to a title.
    fn extends_model(&self, other: &Self) -> bool {
        let model = |word: &str| {
            word.bytes().all(|b| b.is_ascii_alphanumeric())
                && word.bytes().any(|b| b.is_ascii_digit())
        };
        self.words.windows(3).any(|run| {
            let [number, name, next] = run else {
                return false;
            };
            model(number)
                && name.bytes().all(|b| b.is_ascii_alphabetic())
                && !next.is_ascii()
                && !other.full.contains(name)
                && other
                    .words
                    .windows(2)
                    .any(|pair| pair[0] == *number && pair[1] == *next)
        })
    }

    /// A shared edition statement is not a subtitle identifying the book.
    /// A name inserted between the heading and that statement names another work.
    fn expands_edition_heading(&self, other: &Self) -> bool {
        other.edition_subtitle
            && !other.proper.is_empty()
            && self
                .key
                .strip_prefix(&other.proper)
                .zip(other.key.strip_prefix(&other.proper))
                .is_some_and(|(rest, suffix)| {
                    !suffix.is_empty() && rest.len() > suffix.len() && rest.ends_with(suffix)
                })
    }

    /// A series may change just the subject between a common heading and
    /// a boilerplate ending such as the exam year. A store may also repeat
    /// the series before that heading. Align the words around the subject,
    /// not their positions from the start of the listing.
    fn replaces_subject(&self, other: &Self) -> bool {
        let (Some((end, mine)), Some((last, theirs))) =
            (self.words.split_last(), other.words.split_last())
        else {
            return false;
        };
        if !self.key.ends_with(last) && !other.key.ends_with(end) {
            return false;
        }
        let unique = |word: &str, title: &Self| {
            tells(word) && word.chars().nth(1).is_some() && !title.full_key.contains(word)
        };
        mine.windows(2).any(|pair| {
            unique(&pair[1], other)
                && theirs.windows(2).any(|words| {
                    // A different script can be an alternate spelling of
                    // the following name, not a replacement for a subject.
                    words[0] == pair[0]
                        && words[1].is_ascii() == pair[1].is_ascii()
                        && unique(&words[1], self)
                        && replaces(&pair[1..], &words[1..], [&[], &[]])
                })
        })
    }

    /// Work links can explain omitted imprint and series text, but never a
    /// different numbered volume, annual issue, or named part of the work.
    pub(super) fn supports_reference(&self, stored: &Self) -> bool {
        let stated = numbers(self, stored);
        let volumes = same_volume(self, stored);
        if incompatible(self, stored, stated, volumes)
            || self.companion(stored)
            || stored.companion(self)
        {
            return false;
        }
        if self.same_words(stored) {
            return true;
        }
        if matches!(stated, Numbers::First | Numbers::OneSide)
            && stored.binding.iter().any(|n| !self.explains(n, stored))
        {
            return false;
        }
        self.key.contains(&stored.key)
            || stored.key.contains(&self.key)
            || self.holds_words(stored)
            || stored.holds_words(self)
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

    /// Whether the title is the other, or the other followed only by the name of a collection and
    /// its number, as `設計入門 北文庫 12`.
    pub(super) fn reissues(&self, other: &Self) -> bool {
        if self.volumes != other.volumes
            || incompatible(self, other, numbers(self, other), same_volume(self, other))
            || self
                .notes
                .iter()
                .any(|note| !other.notes.contains(note) && !collection(note))
        {
            return false;
        }
        if self.same_words(other) {
            return true;
        }
        let Some(end) = spelled_from(&self.words, 0, &other.key) else {
            return false;
        };
        let mut names = telling(&self.words[end..]);
        names.next().is_some_and(|name| collection(name))
            && names.all(|code| code.ends_with(|c: char| c.is_ascii_digit()))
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

    /// Whether the title states the number, in its words or in a note the other title writes as
    /// its own words.
    fn explains(&self, number: &str, other: &Self) -> bool {
        self.numbers
            .binary_search_by(|n| n.as_str().cmp(number))
            .is_ok()
            || self.noted.iter().any(|(note, stated)| {
                !note.is_empty()
                    && other.key.contains(note.as_str())
                    && stated.iter().any(|n| n == number)
            })
    }

    /// Neither title names something in a note that the other names differently, as
    /// `〈インターナルセキュリティ〉` and `〈ハイプログラマーズ〉`.
    fn notes_agree(&self, other: &Self) -> bool {
        self.notes.is_empty()
            || other.notes.is_empty()
            || self.notes.iter().any(|mine| {
                other
                    .notes
                    .iter()
                    .any(|theirs| mine.contains(theirs.as_str()) || theirs.contains(mine.as_str()))
            })
    }
}

/// The pairs of adjacent characters of a key, sorted. A key of one character pairs with itself,
/// so that a title of one character, as `鳥`, can be compared.
fn grams(key: &str) -> Vec<(char, char)> {
    let chars: Vec<char> = key.chars().collect();
    let mut grams: Vec<(char, char)> = match chars.as_slice() {
        [one] => vec![(*one, *one)],
        _ => chars.windows(2).map(|pair| (pair[0], pair[1])).collect(),
    };
    grams.sort_unstable();
    grams
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Heading {
    Absent,
    Complete,
    Sibling,
}

/// How the title of the product agrees with the title of a stored book.
#[derive(Clone, Copy)]
pub(super) struct TitleSignals {
    /// The titles without their notes.
    pub(super) body: Overlap,
    /// The titles with their notes, as a store puts the series in brackets.
    pub(super) full: Overlap,
    /// The titles share most character pairs and each replaces words of the other: siblings in
    /// a series, as [`replaces`] tells.
    replaced: bool,
    /// The share of each title's telling words that the other whole title holds.
    words: [f64; 2],
    ending: f64,
    sound: f64,
    pub(super) named_part: bool,
    pub(super) abridged: bool,
    /// The listing spells the stored title, whatever it adds.
    covers: bool,
    /// The listing spells the catalogue heading, without adding a sibling's name.
    pub(super) heading: bool,
    /// The listing adds a name of its own to the title proper of the stored title, as a later
    /// volume of a series does: `姉さま河岸見世相談処 未練づくし` after `姉さま河岸見世相談処`. Only
    /// the publication date tells it from the book.
    lengthened: bool,
    /// The listing names the volume by words of its own where the stored title numbers it, as
    /// [`Title::titles_volume`] tells.
    titled_volume: bool,
    /// The catalogue heading begins with the whole listing and adds no sibling's name: a store
    /// may list the title without its subtitle.
    extended: bool,
    /// The listing [holds](Title::holds_words) every telling word of the stored title, though
    /// it reorders them or inserts words of its own, as a store inserts the game's edition and
    /// the kind of book between the game and the book's own name. Besides its first word, the
    /// stored title has a word of its own, which no other book's title holds but another volume
    /// of it: `RPG` after the game's name names no book.
    gapped: bool,
    /// The listing puts words of its own, as the label a store files the book under, before the
    /// start of the stored title, and states the same volume if any.
    prefixed: bool,
    /// Each title holds every telling word of the other, in any order, but for words of a
    /// subtitle, and most of the other's words, as `歪曲の舞踏: 永い後日談のネクロニカ` for
    /// `永い後日談のネクロニカ 歪曲の舞踏`. A series name alone is held by every book of the
    /// series, but adds the book's own name to its title proper.
    held: bool,
    /// The words absent from the listing only repeat the title in Latin script.
    pub(super) parallel: bool,
    /// The only common heading is shared with other books in the series.
    series_only: bool,
    /// A distinct name occurs within the heading on only one side.
    inserted: bool,
    /// The listing adds a word that names a core book to the stored title, as a store may call a
    /// book the core manual. That can be a new book.
    pub(super) manual: bool,
    /// Changed subject or companion under a shared heading.
    sibling: bool,
    /// The same words, in any order.
    pub(super) exact: bool,
    /// The titles differ in one letter inside a long title, as a misprint does: the same writers
    /// support the spelling variant.
    respelled: bool,
    /// The listing is the start of a long stored title cut short, as a store cuts a title to a
    /// fixed width, inside a word if need be. The words cut off, the volume among them, are
    /// unknown.
    truncated: bool,
    /// The listing prints the volume apart and cuts the rest of a long stored title short, more
    /// than a store abridges a subtitle: the same volume, which the writers and the publisher can
    /// still identify.
    clipped: bool,
    /// The same title proper.
    same_proper: bool,
    /// Both headings state an annual edition.
    annual: bool,
    /// The store sets the numbered section in a note after the heading.
    section: bool,
    /// The store names the translation and the catalogue spells its reading.
    translation: bool,
    foreign: bool,
    numbers: Numbers,
    /// The listing is the whole stored title but its volume, a number other than the first: a
    /// store may list the first volume without its number, but not a later one, as
    /// `幻奏戦記Ru/Li/Lu/Ra` for `幻奏戦記Ru/Li/Lu/Ra Ⅱ`.
    unnumbered_later: bool,
    /// The product numbers the book in a series it names after the stored title, which states
    /// no number, as [`Title::numbers_in_series`] tells.
    serial: bool,
    /// Both titles state volumes, and they share one.
    volumes: Option<bool>,
    /// The product names a kind of book, as `リプレイ`, that the stored title does not state, and
    /// the other way.
    kinds: [bool; 2],
    /// Both titles have notes and the notes name different things.
    notes: bool,
    /// The listing states what the book supports, as `Java対応`, and the stored title names none
    /// of it, or another, as `au完全対応` for `ドコモ完全対応`. A catalogue may leave the statement
    /// out, but the same title may name a book for another system, as `Kotlin対応`; a title that
    /// names the model, as `スゴいiPhone14` for `14/Plus対応`, tells which book it is.
    unsupported: bool,
}

impl TitleSignals {
    pub(super) fn new(
        product: &Title,
        stored: &Title,
        shared: impl Fn(&str) -> bool,
        own: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        let named_part = product.names_part(stored)
            || stored.names_part(product)
            || product.joined_volume(stored);
        let annual = product.label.as_deref().and_then(yearly).is_some()
            && stored.label.as_deref().and_then(yearly).is_some();
        let exact = product.same_words(stored)
            || annual && (product.rotated_heading(stored) || stored.rotated_heading(product));
        let same_proper = !product.proper.is_empty() && product.proper == stored.proper;
        let body = Overlap::of(&product.grams, &stored.grams);
        // A listing may leave out subtitles, but not one that states the edition.
        let manual = product
            .key
            .strip_prefix(&stored.key)
            .is_some_and(|suffix| CORE.contains(&suffix));
        let abridged = product.series_first(stored)
            || stored.series_first(product)
            || same_proper
                && (product.key == product.proper && !stored.edition_subtitle
                    || stored.key == stored.proper && !product.edition_subtitle)
            || product.clips_subtitle(stored, body)
            || body.dice >= ALIKE && product.clips_volume(stored)
            || manual;
        let (listed, reverse) = if exact {
            (Heading::Absent, Heading::Absent)
        } else {
            (product.heading(stored), stored.heading(product))
        };
        let covers = listed == Heading::Complete;
        let common = covers && shared(&stored.key);
        let heading = covers && !common;
        let extended = reverse == Heading::Complete
            && stored
                .words
                .first()
                .is_some_and(|first| product.key.starts_with(first.as_str()));
        let words = [
            word_cover(product, &stored.full_key),
            word_cover(stored, &product.full_key),
        ];
        let held = words[0].max(words[1]) >= 1.0
            && words[0].min(words[1]) >= 0.5
            && (words[0] >= 1.0 || product.proper_within(stored))
            && (words[1] >= 1.0 || stored.proper_within(product));
        // A Latin title that does not sound like the kana one is another title, as
        // `POWER of LOVE` after `ナイトウィザード`.
        let parallel = reverse == Heading::Complete && !product.key.is_ascii() && {
            let added: Vec<&str> = telling(&stored.words)
                .map(String::as_str)
                .filter(|w| !product.key.contains(w))
                .collect();
            let spoken = kana_sound(&product.key);
            // A translation repeats a Latin word of the listing, as `TRPG` in
            // `TRPGのデザイン Guide to TRPG Graphic Design`.
            let repeated = spelling(&stored.words, &product.key).is_some_and(|end| {
                stored.words[end..].iter().any(|word| {
                    word.bytes().any(|b| b.is_ascii_alphabetic()) && product.words.contains(word)
                })
            });
            added
                .iter()
                .all(|w| w.is_ascii() && w.bytes().any(|b| b.is_ascii_alphabetic()))
                && (added.is_empty()
                    || spoken.len() < 3
                    || repeated
                    || alike(&latin_sound(&added.concat()), &spoken) >= 0.5)
        };
        let stated = numbers(product, stored);
        // A store may name a later volume by words where the stored title numbers it: those words
        // replace no name of the book. Words in place of the first name a sibling, as `DX`.
        let titled_volume = product.titles_volume(stored);
        let first = stated == Numbers::First;
        let replaced = (!titled_volume || first)
            && body.dice >= ALIKE
            && replaces(
                &product.words,
                &stored.words,
                [&product.numbers, &stored.numbers],
            );
        // A listing cut short inside a word of the stored title has lost what followed, its
        // number too: that it states none does not make it the first issue. Nor does a title
        // that names a sibling where the other numbers the volume, as `DX` for `Ⅰ`.
        let numbers = if first
            && (product.binding.is_empty() && product.cut_within(stored)
                || replaced && (product.volumes.is_empty() || stored.volumes.is_empty()))
        {
            Numbers::OneSide
        } else {
            stated
        };
        let volumes = same_volume(product, stored);
        if !named_part && incompatible(product, stored, numbers, volumes) {
            return None;
        }
        let sibling = !named_part
            && (listed == Heading::Sibling
                || reverse == Heading::Sibling
                || product.expands_edition_heading(stored)
                || stored.expands_edition_heading(product)
                || !exact && product.replaces_subject(stored)
                || product.companion(stored)
                || stored.companion(product));
        let unpaired = numbers == Numbers::OneSide
            && !named_part
            && product.part.is_empty()
            && stored.part.is_empty()
            && product.volumes.is_empty() != stored.volumes.is_empty();
        let unnumbered_later = unpaired
            && match stored.volumes.as_slice() {
                [volume] => stored.key.strip_suffix(volume.as_str()) == Some(&product.key),
                _ => false,
            };
        let serial = numbers == Numbers::OneSide && product.numbers_in_series(stored);
        // A subtitle follows a complete heading. An extension of the title
        // proper under a recurring heading is instead another book's name.
        let extends = |long: &Title, short: &Title| {
            !short.key.is_empty()
                && long
                    .proper
                    .strip_prefix(&short.key)
                    .is_some_and(|rest| adds_name(long, short, rest))
        };
        let series_only = !sibling
            && !exact
            && !named_part
            && !abridged
            && !parallel
            && (extends(product, stored) && (common || !covers && shared(&stored.key))
                || extends(stored, product) && shared(&product.key));
        Some(Self {
            body,
            full: Overlap::of(&product.full_grams, &stored.full_grams),
            replaced,
            words,
            ending: ending(product, stored),
            sound: sounds_alike(product, stored),
            named_part,
            abridged,
            covers,
            heading,
            // A store may set its label before the title and repeat it after, or count what comes
            // with the book, as `CD2枚付`: neither names a book.
            lengthened: heading
                && !stored.key.is_empty()
                && product.proper.find(&stored.key).is_some_and(|at| {
                    let rest = &product.proper[at + stored.key.len()..];
                    adds_name(product, stored, rest)
                        && !product.proper[..at].contains(rest)
                        && counts(rest).is_empty()
                }),
            titled_volume,
            extended,
            held,
            parallel,
            series_only,
            inserted: !exact
                && !sibling
                && (stored.inserts_word(product, false)
                    || product.inserts_word(stored, true)
                    || product.extends_model(stored)
                    || stored.extends_model(product)),
            manual,
            unnumbered_later,
            serial,
            sibling,
            exact,
            respelled: !exact && similar(&product.key, &stored.key),
            truncated: !exact
                && product.volumes.is_empty()
                && product.part.is_empty()
                && (product.cut && stored.key.starts_with(product.key.as_str())
                    || !abridged
                        && !extended
                        && length(&product.key) >= CUT
                        // The cut may fall inside an edition statement the stored title spells
                        // out.
                        && [&stored.key, &stored.full_key].into_iter().any(|whole| {
                            whole.strip_prefix(product.key.as_str()).is_some_and(|rest| {
                                tells(rest) && !stored.volumes.iter().any(|volume| volume == rest)
                            })
                        })),
            clipped: !exact
                && !abridged
                && length(&product.key) >= CUT
                && product.clips_volume(stored),
            same_proper,
            annual,
            section: !exact && product.completes_section(stored),
            translation: !exact && product.translated(stored),
            foreign: foreign(product, stored),
            numbers,
            volumes,
            kinds: [!product.kinds_within(stored), !stored.kinds_within(product)],
            notes: !product.notes_agree(stored),
            unsupported: !product.support.is_empty()
                && stored.support.is_empty()
                && !product
                    .support
                    .iter()
                    .any(|name| stored.full.contains(name) || stored.numbers.contains(name))
                || retargets(&product.key, &stored.key),
            gapped: !exact
                && product.holds_words(stored)
                && telling(&stored.words).skip(1).any(|word| own(word)),
            prefixed: !exact
                && volumes != Some(false)
                && product.volumes.is_empty() == stored.volumes.is_empty()
                && product.after_label(stored),
        })
    }

    /// Explicit exceptions for *offering* a choice, never for promoting a score.
    fn changed_annual(&self) -> bool {
        self.annual
            && !self.exact
            && self.same_proper
            && !self.serial
            && !self.titled_volume
            && (self.numbers != Numbers::OneSide || self.named_part || self.volumes == Some(true))
    }

    /// The lesser share of its telling words either title finds in the other.
    const fn least(&self) -> f64 {
        self.words[0].min(self.words[1])
    }

    /// One title finds all its telling words in the other.
    const fn complete(&self) -> bool {
        self.words[0].max(self.words[1]) >= 1.0
    }

    /// The titles share a long ending, as [`ending`] tells.
    const fn ends_alike(&self) -> bool {
        self.ending >= 0.5
    }

    /// The titles end alike, and the listing holds the telling words of the stored title or
    /// most words of each.
    const fn anchored(&self) -> bool {
        self.ends_alike() && (self.words[1] >= 1.0 || self.least() >= 0.4)
    }

    /// The words each title holds alone sound alike, as [`sounds_alike`] tells.
    const fn sounds(&self) -> bool {
        self.sound >= 0.7
    }
}

impl super::Signals {
    pub(super) fn warning(&self) -> bool {
        self.imprint == super::Imprint::Same
            && !self.title.sibling
            && !self.title.notes
            && (self.collective_heading && self.when == super::When::Day
                || self.different_edition && self.title.changed_annual())
    }
}

/// Whether the words a title adds after the whole of a shorter one name a book of their own: a
/// word that tells titles apart, which the shorter title states nowhere, notes included, and
/// which is no volume the longer one states.
fn adds_name(long: &Title, short: &Title, rest: &str) -> bool {
    tells(rest)
        && !short.full_key.contains(rest)
        && !long.volumes.iter().any(|volume| volume == rest)
}
