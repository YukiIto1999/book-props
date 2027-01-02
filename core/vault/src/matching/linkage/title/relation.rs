//! How one title stands to another: whether it holds, cuts, reorders or renames it.
use super::super::text::{
    KINDS, alike, collection, kana_sound, latin_sound, length, roman, spelled, spelled_from,
    spelling,
};
use super::comparison::{
    CORE, Numbers, Overlap, incompatible, numbers, replaces, same_volume, telling, tells,
};
use super::{ALIKE, CUT, Need, Title};

impl Title {
    /// Whether every kind the title names is one the other title states somewhere, or a word of
    /// its own before the end of the other title, which this title holds whole: a catalogue may
    /// drop the kind after the series name, as `リプレイ` from
    /// `ソード・ワールド2.5リプレイ … 冒険者たちの幻獣戦線`.
    pub(super) fn kinds_within(&self, other: &Self) -> bool {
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
    pub(super) fn companion(&self, other: &Self) -> bool {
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
    pub(super) fn after_label(&self, stored: &Self) -> bool {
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
    pub(super) fn holds_words(&self, other: &Self) -> bool {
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
    pub(super) fn joined_volume(&self, stored: &Self) -> bool {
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
    pub(super) fn titles_volume(&self, stored: &Self) -> bool {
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
    pub(super) fn translated(&self, stored: &Self) -> bool {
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
    pub(super) fn completes_section(&self, stored: &Self) -> bool {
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
    pub(super) fn rotated_heading(&self, other: &Self) -> bool {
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
    pub(super) fn names_part(&self, other: &Self) -> bool {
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
    /// `アイダ王女の小さな月`: the name and number of a series a store adds, not a volume of the
    /// work.
    pub(super) fn numbers_in_series(&self, other: &Self) -> bool {
        (0..self.words.len())
            .filter_map(|start| spelled_from(&self.words, start, &other.key))
            .any(|end| {
                let rest = &self.words[end..];
                self.parts.contains(&end)
                    && rest.last().is_some_and(|last| self.binding.contains(last))
                    && self.binding.iter().all(|number| rest.contains(number))
                    && rest.iter().all(|word| {
                        self.binding.contains(word) || !other.full_key.contains(word.as_str())
                    })
                    && rest.iter().any(|word| !self.binding.contains(word))
            })
    }

    /// A store puts the series first; the catalogue appends it to the book's
    /// own title as a subtitle, sometimes followed by the kind of supplement.
    /// Both names must be complete, not just shared words of a series.
    pub(super) fn series_first(&self, other: &Self) -> bool {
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
    pub(super) fn proper_within(&self, other: &Self) -> bool {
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
    pub(super) fn heading(&self, other: &Self) -> Heading {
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
    pub(in crate::matching::linkage) fn clips_subtitle(
        &self,
        stored: &Self,
        body: Overlap,
    ) -> bool {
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
    pub(super) fn cut_within(&self, stored: &Self) -> bool {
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
    pub(super) fn clips_volume(&self, stored: &Self) -> bool {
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
    pub(super) fn inserts_word(&self, other: &Self, listing: bool) -> bool {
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
    pub(super) fn extends_model(&self, other: &Self) -> bool {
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
    pub(super) fn expands_edition_heading(&self, other: &Self) -> bool {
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
    pub(super) fn replaces_subject(&self, other: &Self) -> bool {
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
    pub(in crate::matching::linkage) fn supports_reference(&self, stored: &Self) -> bool {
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

    /// Whether only one of the titles names a part of the work, in a note, as `図録 (発展編)` beside
    /// `図録`: a part is a volume by another name. Beside the same volume it names that volume.
    pub(super) fn part_apart(&self, other: &Self) -> bool {
        let lacks = |title: &Self, other: &Self| {
            title
                .required
                .iter()
                .any(|need| matches!(need, Need::Text(_)) && !need.met(other))
        };
        same_volume(self, other) != Some(true) && (lacks(self, other) || lacks(other, self))
    }

    /// Whether the title is the other with one more word, at either end, that names a version and
    /// states no edition, as `劇場版` or `25周年記念版`: an edition by another name or a work of its
    /// own.
    pub(super) fn adds_version(&self, other: &Self) -> bool {
        let others = other.words.as_slice();
        let added = self.words.strip_prefix(others);
        !others.is_empty()
            && added
                .or_else(|| self.words.strip_suffix(others))
                .and_then(<[String]>::split_last)
                .is_some_and(|(word, numbers)| {
                    word.ends_with('版')
                        && numbers
                            .iter()
                            .all(|number| number.bytes().all(|b| b.is_ascii_digit()))
                })
    }

    /// Whether the title is the other, with at most the name of a collection and its number in a
    /// note, as `設計入門 (北文庫 12)`.
    pub(in crate::matching::linkage) fn reissues(&self, other: &Self) -> bool {
        self.volumes == other.volumes
            && self.same_words(other)
            && !self.part_apart(other)
            && !incompatible(self, other, numbers(self, other), same_volume(self, other))
            && self
                .notes
                .iter()
                .all(|note| other.notes.contains(note) || collection(note).is_some())
    }

    /// Neither title names something in a note that the other names differently, as
    /// `〈インターナルセキュリティ〉` and `〈ハイプログラマーズ〉`. A note that both have, as the series
    /// in `東都大学(理科) (大学過去問シリーズ)` and `東都大学(文科) (大学過去問シリーズ)`, does not make
    /// up for it.
    pub(super) fn notes_agree(&self, other: &Self) -> bool {
        let own = |title: &Self, other: &Self| {
            title.notes.iter().any(|mine| {
                !other
                    .notes
                    .iter()
                    .any(|theirs| mine.contains(theirs.as_str()) || theirs.contains(mine.as_str()))
            })
        };
        !(own(self, other) && own(other, self))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Heading {
    Absent,
    Complete,
    Sibling,
}
