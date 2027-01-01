//! What comparing the title of a product with a stored one shows.
use super::super::text::{
    alike, counts, kana_sound, latin_sound, length, retargets, similar, spelling, yearly,
};
use super::super::{Imprint, Signals, When};
use super::comparison::{
    CORE, Numbers, Overlap, ends_alike, foreign, incompatible, numbers, replaces, same_volume,
    sounds_alike, telling, tells, word_cover,
};
use super::relation::Heading;
use super::{ALIKE, CUT, Title};

/// How the title of the product agrees with the title of a stored book.
#[derive(Clone, Copy)]
pub(in crate::matching::linkage) struct TitleSignals {
    /// The titles without their notes.
    pub(in crate::matching::linkage) body: Overlap,
    /// The titles with their notes, as a store puts the series in brackets.
    pub(in crate::matching::linkage) full: Overlap,
    /// The titles share most character pairs and each replaces words of the other: siblings in
    /// a series, as [`replaces`] tells.
    pub(super) replaced: bool,
    /// The share of each title's telling words that the other whole title holds.
    words: [f64; 2],
    /// The titles share a long ending, as [`ends_alike`] tells.
    ends_alike: bool,
    sound: f64,
    pub(in crate::matching::linkage) named_part: bool,
    pub(in crate::matching::linkage) abridged: bool,
    /// The listing spells the stored title, whatever it adds.
    pub(super) covers: bool,
    /// The listing spells the catalogue heading, without adding a sibling's name.
    pub(in crate::matching::linkage) heading: bool,
    /// The listing adds a name of its own to the title proper of the stored title, as a later
    /// volume of a series does: `姉さま河岸見世相談処 未練づくし` after `姉さま河岸見世相談処`. Only
    /// the publication date tells it from the book.
    pub(super) lengthened: bool,
    /// The listing names the volume by words of its own where the stored title numbers it, as
    /// [`Title::titles_volume`] tells.
    pub(super) titled_volume: bool,
    /// The catalogue heading begins with the whole listing and adds no sibling's name: a store
    /// may list the title without its subtitle.
    pub(super) extended: bool,
    /// The listing [holds](Title::holds_words) every telling word of the stored title, though
    /// it reorders them or inserts words of its own, as a store inserts the game's edition and
    /// the kind of book between the game and the book's own name. Besides its first word, the
    /// stored title has a word of its own, which no other book's title holds but another volume
    /// of it: `RPG` after the game's name names no book.
    pub(super) gapped: bool,
    /// The listing puts words of its own, as the label a store files the book under, before the
    /// start of the stored title, and states the same volume if any.
    pub(super) prefixed: bool,
    /// Each title holds every telling word of the other, in any order, but for words of a
    /// subtitle, and most of the other's words, as `歪曲の舞踏: 永い後日談のネクロニカ` for
    /// `永い後日談のネクロニカ 歪曲の舞踏`. A series name alone is held by every book of the
    /// series, but adds the book's own name to its title proper.
    pub(super) held: bool,
    /// The words absent from the listing only repeat the title in Latin script.
    pub(in crate::matching::linkage) parallel: bool,
    /// The only common heading is shared with other books in the series.
    pub(super) series_only: bool,
    /// A distinct name occurs within the heading on only one side.
    pub(super) inserted: bool,
    /// The listing adds a word that names a core book to the stored title, as a store may call a
    /// book the core manual. That can be a new book.
    pub(in crate::matching::linkage) manual: bool,
    /// Changed subject or companion under a shared heading.
    pub(super) sibling: bool,
    /// The same words, in any order.
    pub(in crate::matching::linkage) exact: bool,
    /// The same words, but only one title names a [part](Title::part_apart) of the work.
    pub(in crate::matching::linkage) part_apart: bool,
    /// The same words, but one title [adds](Title::adds_version) a word that names a version.
    pub(in crate::matching::linkage) version: bool,
    /// The titles differ in one letter inside a long title, as a misprint does: the same writers
    /// support the spelling variant.
    pub(super) respelled: bool,
    /// The listing is the start of a long stored title cut short, as a store cuts a title to a
    /// fixed width, inside a word if need be. The words cut off, the volume among them, are
    /// unknown.
    pub(super) truncated: bool,
    /// The listing prints the volume apart and cuts the rest of a long stored title short, more
    /// than a store abridges a subtitle: the same volume, which the writers and the publisher can
    /// still identify.
    pub(super) clipped: bool,
    /// The same title proper.
    pub(super) same_proper: bool,
    /// Both headings state an annual edition.
    pub(super) annual: bool,
    /// The store sets the numbered section in a note after the heading.
    pub(super) section: bool,
    /// The store names the translation and the catalogue spells its reading.
    pub(super) translation: bool,
    pub(super) foreign: bool,
    pub(super) numbers: Numbers,
    /// The listing is the whole stored title but its volume, a number other than the first: a
    /// store may list the first volume without its number, but not a later one, as
    /// `幻奏戦記Ru/Li/Lu/Ra` for `幻奏戦記Ru/Li/Lu/Ra Ⅱ`.
    pub(super) unnumbered_later: bool,
    /// The product numbers the book in a series it names after the stored title, which states
    /// no such number, as [`Title::numbers_in_series`] tells.
    pub(super) serial: bool,
    /// Both titles state volumes, and they share one.
    pub(super) volumes: Option<bool>,
    /// The product names a kind of book, as `リプレイ`, that the stored title does not state, and
    /// the other way.
    pub(super) kinds: [bool; 2],
    /// Both titles have notes and the notes name different things.
    pub(super) notes: bool,
    /// The listing states what the book supports, as `Java対応`, and the stored title names none
    /// of it, or another, as `au完全対応` for `ドコモ完全対応`. A catalogue may leave the statement
    /// out, but the same title may name a book for another system, as `Kotlin対応`; a title that
    /// names the model, as `スゴいiPhone14` for `14/Plus対応`, tells which book it is.
    pub(super) unsupported: bool,
}

impl TitleSignals {
    pub(in crate::matching::linkage) fn new(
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
            ends_alike: ends_alike(product, stored),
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
            part_apart: exact && product.part_apart(stored),
            version: product.adds_version(stored) || stored.adds_version(product),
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
    pub(super) const fn complete(&self) -> bool {
        self.words[0].max(self.words[1]) >= 1.0
    }

    /// The titles end alike, and the listing holds the telling words of the stored title or
    /// most words of each.
    pub(super) const fn anchored(&self) -> bool {
        self.ends_alike && (self.words[1] >= 1.0 || self.least() >= 0.4)
    }

    /// The words each title holds alone sound alike, as [`sounds_alike`] tells.
    pub(super) const fn sounds(&self) -> bool {
        self.sound >= 0.7
    }
}

impl Signals {
    pub(in crate::matching::linkage) fn warning(&self) -> bool {
        self.imprint == Imprint::Same
            && !self.title.sibling
            && !self.title.notes
            && (self.collective_heading && self.when == When::Day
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
