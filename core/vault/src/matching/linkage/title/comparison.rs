//! Word and character overlap, phonetic similarity and volume compatibility.
use super::super::text::{
    KINDS, Script, alike, count, kana_sound, latin_sound, length, script, spelled,
};
use super::{CUT, Need, Title};
use std::cmp::Ordering;

/// One title writes every letter in Latin and the other writes none in Latin: the titles cannot
/// be compared, as an English title for a Japanese one.
pub(super) fn foreign(product: &Title, stored: &Title) -> bool {
    let latin = |key: &str| key.is_ascii() && key.bytes().any(|b| b.is_ascii_alphabetic());
    let none = |key: &str| !key.chars().any(|c| c.is_ascii_alphabetic());
    latin(&product.key) && none(&stored.key) || none(&product.key) && latin(&stored.key)
}

/// Whether each title keeps a run of two or more characters that the other lacks once the runs
/// they share, in any order, are matched longest first, or a word of one letter or digit in
/// neither kana nor kanji that is no number the other states. A sibling in a series replaces the
/// words that name the book, as `上級ルールブック` for `基本ルールブック`, `Φ` for `Δ` or `DX` for
/// `Ⅰ`; a listing of the same book adds, drops, moves or cuts words, respells a single character
/// inside a word, as `デ-タ` for `データ`, ends a word otherwise, as `版` for `対応`, or writes a
/// number in other figures. Each side comes with the numbers it states.
pub(super) fn replaces(left: &[String], right: &[String], numbers: [&[String]; 2]) -> bool {
    // The characters of the words, and whether a word begins or ends before each position.
    let spell = |words: &[String]| {
        let mut chars = Vec::new();
        let mut bounds = vec![true];
        for word in words {
            chars.extend(word.chars());
            bounds.resize(chars.len(), false);
            bounds.push(true);
        }
        (chars, bounds)
    };
    let (left, left_bounds) = spell(left);
    let (right, right_bounds) = spell(right);
    let mut left_used = vec![false; left.len()];
    let mut right_used = vec![false; right.len()];
    loop {
        let (mut length, mut from, mut to) = (0, 0, 0);
        for at in 0..left.len() {
            for other in 0..right.len() {
                let run = (0..)
                    .take_while(|&n| {
                        at + n < left.len()
                            && other + n < right.len()
                            && !left_used[at + n]
                            && !right_used[other + n]
                            && left[at + n] == right[other + n]
                    })
                    .count();
                if run > length {
                    (length, from, to) = (run, at, other);
                }
            }
        }
        if length < 2 {
            break;
        }
        left_used[from..from + length].fill(true);
        right_used[to..to + length].fill(true);
    }
    let lacks = |chars: &[char], used: &[bool], bounds: &[bool], stated: &[String]| {
        let mut at = 0;
        while at < used.len() {
            let end = (at..used.len())
                .find(|&n| used[n] != used[at])
                .unwrap_or(used.len());
            let word = || {
                let letter = chars[at];
                bounds[at]
                    && bounds[end]
                    && letter.is_alphanumeric()
                    && script(letter.encode_utf8(&mut [0; 4])) == Script::Latin
                    && !stated.iter().any(|number| {
                        let mut figures = number.chars();
                        figures.next() == Some(chars[at]) && figures.next().is_none()
                    })
            };
            if !used[at] && (end - at >= 2 || word()) {
                return true;
            }
            at = end;
        }
        false
    };
    lacks(&left, &left_used, &left_bounds, numbers[1])
        && lacks(&right, &right_used, &right_bounds, numbers[0])
}

/// The share of adjacent character pairs the titles have in common.
#[derive(Clone, Copy, Default)]
pub(in crate::matching::linkage) struct Overlap {
    pub(in crate::matching::linkage) dice: f64,
}

impl Overlap {
    pub(in crate::matching::linkage) fn of(left: &[(char, char)], right: &[(char, char)]) -> Self {
        if left.is_empty() || right.is_empty() {
            return Self::default();
        }
        let (mut at, mut other, mut shared) = (0, 0, 0u32);
        while at < left.len() && other < right.len() {
            match left[at].cmp(&right[other]) {
                Ordering::Less => at += 1,
                Ordering::Greater => other += 1,
                Ordering::Equal => {
                    shared += 1;
                    at += 1;
                    other += 1;
                }
            }
        }
        let shared = f64::from(shared);
        Self {
            dice: 2.0 * shared / count(left.len() + right.len()),
        }
    }
}

/// Words a part ends with to say that the book accompanies a volume rather than names it, besides
/// the [`KINDS`] of book.
const COMPANIONS: &[&str] = &[
    "別冊",
    "別巻",
    "付録",
    "外伝",
    "番外編",
    "増刊",
    "特別編",
    "副読本",
    "ガイドブック",
];

/// Whether a word says what the book is to a volume, as [`COMPANIONS`] and [`KINDS`] list.
fn accompanies(word: &str) -> bool {
    COMPANIONS
        .iter()
        .chain(KINDS)
        .any(|kind| word.ends_with(kind))
}

/// A catalogue may name a core manual by the game alone. A shared manual
/// designation says nothing about which game or revision it belongs to.
pub(in crate::matching::linkage) const CORE: &[&str] = &[
    "基本ルールブック",
    "公式ルールブック",
    "ルールブック",
    "基本ルール",
];

/// Whether a word tells titles apart: not a number, which [`Numbers`] compares, nor a word that
/// names a core book.
pub(super) fn tells(word: &str) -> bool {
    !word.bytes().all(|b| b.is_ascii_digit()) && !CORE.contains(&word)
}

/// The words of a title that [tell](tells) it apart.
pub(in crate::matching::linkage) fn telling(words: &[String]) -> impl Iterator<Item = &String> {
    words.iter().filter(|word| tells(word))
}

/// The share of the characters of the telling words that the other title holds anywhere, notes
/// included. Words cut differently on each side, as `学研の図鑑` inside `新ポケット版学研の図鑑`,
/// still count. A volume is a number however it is written, as `下` for `2`: the numbers
/// compare it.
pub(super) fn word_cover(title: &Title, other: &str) -> f64 {
    let (mut found, mut total) = (0, 0);
    for word in telling(&title.words).filter(|word| !title.volumes.contains(word)) {
        let size = length(word);
        total += size;
        if other.contains(word.as_str()) {
            found += size;
        }
    }
    if total == 0 {
        0.0
    } else {
        count(found) / count(total)
    }
}

/// A long shared ending distinguishes two books even when a catalogue inserts a series
/// or a second spelling between work and subtitle. A number alone is not such an ending, nor the
/// end of a word on both sides: `アイテムガイド` and `エネミーガイド` share no ending.
pub(super) fn ending(left: &Title, right: &Title) -> f64 {
    // The same kind of manual exists for unrelated works, often from
    // the same writing team and publisher.
    if left.words.first() != right.words.first()
        && CORE
            .iter()
            .any(|kind| left.key.ends_with(kind) || right.key.ends_with(kind))
    {
        return 0.0;
    }
    let common = left
        .key
        .chars()
        .rev()
        .zip(right.key.chars().rev())
        .take_while(|(a, b)| a == b)
        .count();
    // Titles that share no telling word before a shared ending are books of one series, as the
    // anthologies `赤い猫 ミステリ短篇傑作選` and `あるフィルムの背景 ミステリ短篇傑作選`.
    fn lead(title: &Title, common: usize) -> &[String] {
        let mut size = 0;
        let ending = title
            .words
            .iter()
            .rev()
            .take_while(|word| {
                size += length(word);
                size <= common
            })
            .count();
        &title.words[..title.words.len() - ending]
    }
    let (left_lead, right_lead) = (lead(left, common), lead(right, common));
    let apart = |lead: &[String], other: &[String]| {
        let other = other.concat();
        telling(lead).next().is_some() && !telling(lead).any(|word| other.contains(word.as_str()))
    };
    if apart(left_lead, right_lead) && apart(right_lead, left_lead) {
        return 0.0;
    }
    // The longest shared ending that starts a word of the title.
    let whole = |title: &Title| {
        title
            .words
            .iter()
            .rev()
            .scan(0, |size, word| {
                *size += length(word);
                Some(*size)
            })
            .take_while(|&size| size <= common)
            .last()
            .unwrap_or(0)
    };
    let shared = whole(left).max(whole(right));
    let letters = left
        .key
        .chars()
        .rev()
        .take(shared)
        .filter(|c| c.is_alphabetic())
        .take(6)
        .count();
    count(letters) / 6.0
}

/// How alike the words one title holds alone sound in Latin letters to the words the other
/// holds alone in kana, as `MERC STORIA` and `メルクストーリア`. A word of the other title inside
/// one of these words is not held alone, as `ゲームブック` in `フェアリーテイルゲームブック`
/// beside `FAIRY TAIL ゲームブック`. Zero unless one side holds only Latin letters and digits
/// alone and the other kana and no Latin letter.
pub(super) fn sounds_alike(product: &Title, stored: &Title) -> f64 {
    let rest = |title: &Title, other: &Title| -> String {
        let mut rest = String::new();
        for word in telling(&title.words).filter(|word| !other.full_key.contains(word.as_str())) {
            let mut word = std::borrow::Cow::Borrowed(word.as_str());
            for shared in telling(&other.words).filter(|shared| length(shared) >= 2) {
                if word.contains(shared.as_str()) {
                    word = word.replace(shared.as_str(), "").into();
                }
            }
            rest.push_str(&word);
        }
        rest
    };
    let latin = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric());
    let kana = |text: &str| {
        text.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'))
            && !text.chars().any(|c| c.is_ascii_alphabetic())
    };
    let (mine, theirs) = (rest(product, stored), rest(stored, product));
    if latin(&mine) && kana(&theirs) {
        alike(&latin_sound(&mine), &kana_sound(&theirs))
    } else if kana(&mine) && latin(&theirs) {
        alike(&kana_sound(&mine), &latin_sound(&theirs))
    } else {
        0.0
    }
}

/// How the numbers that place each book in its series, its volume, year or version, agree.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Numbers {
    /// Neither title states such a number.
    Unstated,
    /// Each title states every such number of the other.
    Same,
    /// Only one title states a number, that of the first volume: a store may list the first
    /// volume without its number, as it came out before the next.
    First,
    /// Only one title states a number.
    OneSide,
    /// Each title states a number the other does not.
    Different,
}

pub(super) fn numbers(product: &Title, stored: &Title) -> Numbers {
    // The same word numbered differently, as `Part 5&6` and `Part 7`.
    let renumbered = product.labelled.iter().any(|(name, mine)| {
        stored
            .labelled
            .iter()
            .any(|(other, theirs)| other == name && !mine.iter().any(|n| theirs.contains(n)))
    });
    if renumbered {
        return Numbers::Different;
    }
    let unexplained = |title: &Title, other: &Title| -> Vec<String> {
        // A store may name a numbered volume by its part title alone, as `包丁さんのうわさ
        // カワタレドキの儀式` for its second volume.
        let named = !title.part.is_empty() && spelled(&other.words, &title.part);
        title
            .binding
            .iter()
            .filter(|number| {
                !other.explains(number, title) && !(named && title.volumes.contains(number))
            })
            .cloned()
            .collect()
    };
    // A core manual is the first book of its game: a title that states no number but names one
    // the other title lacks is not the volume the other numbers otherwise, as
    // `幻奏戦記Ru/Li/Lu/Ra 基本ルールブック` for `幻奏戦記Ru/Li/Lu/Ra Ⅱ`.
    let core = |title: &Title, other: &Title| {
        title.binding.is_empty()
            && title
                .words
                .iter()
                .any(|word| CORE.contains(&word.as_str()) && !other.words.contains(word))
    };
    match (
        unexplained(product, stored).as_slice(),
        unexplained(stored, product).as_slice(),
    ) {
        ([], []) if product.binding.is_empty() && stored.binding.is_empty() => Numbers::Unstated,
        ([], []) => Numbers::Same,
        ([_, ..], [_, ..]) => Numbers::Different,
        ([first], []) | ([], [first]) if first == "1" => Numbers::First,
        ([_, ..], []) if core(stored, product) => Numbers::Different,
        ([], [_, ..]) if core(product, stored) => Numbers::Different,
        _ => Numbers::OneSide,
    }
}

/// How the volumes each title states as words of their own agree, if both state one.
pub(super) fn same_volume(product: &Title, stored: &Title) -> Option<bool> {
    (!product.volumes.is_empty() && !stored.volumes.is_empty()).then(|| {
        product
            .volumes
            .iter()
            .any(|volume| stored.volumes.contains(volume))
    })
}

/// Explicit fields are stronger than a coincidental match inside the title. When a numbered
/// volume is given by number alone, on either side, its part may be absent, but not replaced. A
/// catalogue may leave out the name of a volume, as `同志国開戦` for `アジア発世界大戦 1`, but a
/// part only the listing gives that says what the book is to the volume names another book, as
/// `別冊`, and so does one that names a special edition, as `小冊子付き特装版`.
pub(super) fn incompatible(
    product: &Title,
    stored: &Title,
    numbers: Numbers,
    volumes: Option<bool>,
) -> bool {
    let missing = |title: &Title, other: &Title, catalogued: bool| {
        // The same words name the same book, unless each names a part in a note that the other
        // lacks, as `パラノイア〈ハイプログラマーズ〉` for `パラノイア〈インターナルセキュリティ〉`.
        if title.key == other.key
            && title.binding == other.binding
            && (other.required.is_empty()
                || title
                    .required
                    .iter()
                    .all(|need| other.required.contains(need) || need.met(other)))
        {
            return false;
        }
        let omission = volumes == Some(true)
            && !title.part.is_empty()
            && other.key == title.proper
            && (catalogued
                || other.part.is_empty()
                    && !title
                        .part_words
                        .iter()
                        .any(|word| accompanies(word) || word.ends_with("特装版")));
        // A store cuts a long listing to a fixed width, inside a word of the part if need be, as
        // `初めてのWebGL 2 JavaScriptで開発するリアルタイム3Dアプ` for the part
        // `JavaScriptで開発するリアルタイム3Dアプリケーション`.
        let cut = catalogued
            && length(&other.key) >= CUT
            && other.cut_within(title)
            && title
                .key
                .find(title.part.as_str())
                .is_some_and(|at| at < other.key.len());
        // The other title may give the part in its volume field, order its words otherwise, or
        // leave out the name of the work it restates, as `SCP` for `インセインSCP` in `インセイン 3`.
        let named = !title.part.is_empty()
            && (other.full_key.contains(&title.part)
                || other.key.contains(&title.part)
                || title
                    .part_words
                    .iter()
                    .all(|word| spelled(&other.full, word) || spelled(&other.words, word)));
        // The part may restate the subtitle the other title gives the same volume with words of
        // its own, as `A Visual Encyclopedia of 100 Years Music Cover Graphic Design issue` for
        // `Music Cover Graphic Design issue`: it extends that subtitle rather than replace it.
        let extended = !title.part.is_empty()
            && !other.proper.is_empty()
            && title.proper == other.proper
            && other
                .key
                .strip_prefix(other.proper.as_str())
                .is_some_and(|subtitle| !subtitle.is_empty() && title.part.contains(subtitle));
        // A store may add the name of a collection to the subtitle of the same volume, as
        // `選集(上) 街の話 物語ファイル` for `選集 : 街の話 (上)`.
        let collected = volumes == Some(true)
            && !title.part.is_empty()
            && other.part.is_empty()
            && !title.part_words.iter().any(|word| accompanies(word))
            && other.subtitle(title).is_some_and(|subtitle| {
                title.part.starts_with(&subtitle)
                    && title.unnumbered().starts_with(&other.unnumbered())
            });
        if !title.part.is_empty() && !omission && !named && !cut && !extended && !collected {
            return true;
        }
        title.required.iter().any(|need| {
            if need.met(other) {
                return false;
            }
            match need {
                Need::Text(text) => {
                    // A part may interrupt a compound volume, e.g. BOOK 1 (April–June) 前編.
                    let interleaved = named && other.key.replace(&title.part, "").contains(text);
                    let collection = volumes == Some(true)
                        && !title.kinds.is_empty()
                        && title.kinds == other.kinds
                        && title.full_key == other.full_key;
                    !(interleaved || collection || omission && text == &title.part)
                }
                Need::Word(word) => {
                    // An unnumbered first issue may share a version number with its
                    // successors, and the first part of a shared volume may go unnumbered, as
                    // `上` for `上 1`. Never take a digit embedded in another word for it.
                    let first = numbers == Numbers::First
                        && word == "1"
                        && (other.volumes.is_empty() || volumes == Some(true));
                    // A title that states no number at all is unpaired, not another volume.
                    let unnumbered = numbers == Numbers::OneSide && other.numbers.is_empty();
                    !first && !named && !unnumbered
                }
            }
        })
    };
    product.key.is_empty()
        || stored.key.is_empty()
        || numbers == Numbers::Different
        || volumes == Some(false)
        || missing(product, stored, false)
        || missing(stored, product, true)
}
