//! Compare the names credited on a book, whether or not a number names the edition.
//!
//! One name has many spellings: a store writes it in the order of the book, a catalogue with the
//! family name first and the years behind it, and either in katakana or Latin letters. Every
//! route compares names here, so that a book is not found by one and missed by another.
use super::text::{
    Script, alike, continental_sound, folded, kana_sound, kept, key, latin_sound, length, script,
};
use book_props_statement::{Person, is_lifetime, supporting, writing};

/// What a person credited on a book did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Wrote the book: no role is written with the name.
    Writer,
    /// Wrote it in a role that is written, as an editor who is also an author or the writer of a
    /// picture book.
    Author,
    /// Translated, edited or illustrated it.
    Credited,
    /// Only helped, as a supervisor: stores list such people and catalogues often leave them out.
    Supporting,
}

impl Role {
    fn of(stored: Option<&str>) -> Self {
        match stored {
            None => Self::Writer,
            Some(role) if supporting(role) => Self::Supporting,
            Some(role) if writing(role) => Self::Author,
            Some(_) => Self::Credited,
        }
    }

    /// Whether the person wrote the text of the book.
    pub(super) const fn wrote(self) -> bool {
        matches!(self, Self::Writer | Self::Author)
    }

    /// Whether a source writes the person's role, and it is more than help.
    pub(super) const fn credited(self) -> bool {
        matches!(self, Self::Author | Self::Credited)
    }
}

/// How surely two names are one person's or group's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Likeness {
    /// Nothing tells that they are.
    Unlike,
    /// One name is probably the other: it lies inside it, has its Latin words with or without a
    /// middle name, or sounds like it in another script.
    Likely,
    /// One name, whichever way a source writes it.
    Same,
}

#[derive(Clone)]
pub(super) struct Name {
    pub(super) key: String,
    /// The Latin words of the name, sorted, for names written in either order.
    words: Vec<String>,
    /// The key of the original spelling in brackets, or of the name in the other order.
    alternate: Option<String>,
    /// How a name in katakana or Latin letters sounds.
    spoken: Option<Spoken>,
    pub(super) script: Script,
    pub(super) role: Role,
}

pub(super) fn names(people: &[Person]) -> Vec<Name> {
    people
        .iter()
        .map(|person| Name::new(&person.name, Role::of(person.role.as_deref())))
        .collect()
}

impl Name {
    pub(super) fn new(text: &str, role: Role) -> Self {
        let plain = plain_letters(&folded(text));
        let text = without_remarks(&plain);
        // A name of marks alone, as a circle may go by, is compared as it is written.
        let key = Some(glyph_key(text))
            .filter(|key| !key.is_empty())
            .unwrap_or_else(|| text.to_owned());
        let mut words: Vec<String> = latin_words(text).map(str::to_owned).collect();
        words.sort_unstable();
        words.dedup();
        let script = script(&key);
        Self {
            alternate: original(text)
                .or_else(|| family_first(text))
                .or_else(|| given_first(text, script)),
            spoken: Spoken::of(text, script),
            script,
            key,
            words,
            role,
        }
    }

    /// Whether the person made the book: one who only helped does not tell who wrote it.
    pub(super) fn tells(&self) -> bool {
        self.role != Role::Supporting
    }

    pub(super) fn likeness(&self, other: &Self) -> Likeness {
        let otherwise = |name: &Self, written: &Self| {
            name.alternate
                .as_deref()
                .is_some_and(|key| same_key(key, &written.key))
        };
        if same_key(&self.key, &other.key) || otherwise(self, other) || otherwise(other, self) {
            return Likeness::Same;
        }
        let (short, long) = if length(&self.key) <= length(&other.key) {
            (self, other)
        } else {
            (other, self)
        };
        // A group with its member, or an editor with the editing department.
        let inside =
            !short.key.is_ascii() && length(&short.key) >= 3 && long.key.contains(&short.key);
        let same_words =
            || short.words.len() >= 2 && short.words.iter().all(|word| long.words.contains(word));
        if inside || same_words() || sounded(self, other) == Some(true) {
            Likeness::Likely
        } else {
            Likeness::Unlike
        }
    }
}

/// Whether two keys spell one name, with or without its long vowel marks. A key holds no hyphen,
/// and an earlier version stored the one in `シュミット-アスマン` as the mark.
fn same_key(left: &str, right: &str) -> bool {
    fn unmarked(key: &str) -> impl Iterator<Item = char> {
        key.chars().filter(|c| *c != 'ー')
    }
    unmarked(left).eq(unmarked(right))
}

/// The folded name with the Latin letters that are no accented form of another written as a source
/// without them writes them: `Jo Nesbø` as `Jo Nesbo`, `Aßmann` as `Assmann`.
fn plain_letters(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ø' => plain.push('o'),
            'ł' => plain.push('l'),
            'đ' | 'ð' => plain.push('d'),
            'ı' => plain.push('i'),
            'ß' => plain.push_str("ss"),
            'æ' => plain.push_str("ae"),
            'œ' => plain.push_str("oe"),
            'þ' => plain.push_str("th"),
            _ => plain.push(c),
        }
    }
    plain
}

/// The name without what a source writes behind it to tell the person: the original spelling, as
/// in `ポール・オースター(Paul Auster)`, or the years of a catalogue, as in `Ewers,H.G,1930-`.
fn without_remarks(text: &str) -> &str {
    let names = |name: &&str| !key(name).is_empty();
    let text = text
        .find(['(', '['])
        .map(|at| &text[..at])
        .filter(names)
        .unwrap_or(text);
    text.rsplit_once(',')
        .filter(|(_, part)| is_lifetime(part))
        .map(|(name, _)| name)
        .filter(names)
        .unwrap_or(text)
}

/// The key of a name. Historical glyphs of 一, 二 and 三 also occur in given names.
fn glyph_key(text: &str) -> String {
    text.chars()
        .filter(|c| kept(*c))
        .map(|c| match c {
            '弌' => '一',
            '弍' => '二',
            '弎' => '三',
            _ => c,
        })
        .collect()
}

/// The words of a name in Latin letters, without its initials.
fn latin_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// The key of the original spelling that a name ends with in `〈〉`.
fn original(text: &str) -> Option<String> {
    let (_, name) = text.strip_suffix('〉')?.rsplit_once('〈')?;
    Some(glyph_key(name))
}

/// The key of a name parted by `・` with its last part, the family name, first, as a catalogue
/// heading that joins the parts gives it: `ユングC.G.` for `C・G・ユング`.
fn family_first(text: &str) -> Option<String> {
    let (given, family) = text.rsplit_once('・')?;
    Some(glyph_key(family) + &glyph_key(given))
}

/// The key of a Latin name in its natural order, as `J.K.Rowling` for `Rowling, J. K`. Only a
/// comma gives a reliable boundary for inversion. A Japanese name turned around may be another's:
/// `夜光, 花` is not `花夜光`.
fn given_first(text: &str, script: Script) -> Option<String> {
    let (family, given) = text.split_once(',')?;
    (script == Script::Latin).then(|| glyph_key(given) + &glyph_key(family))
}

/// How a name in katakana or Latin letters sounds: a Latin name in every way of [`readings`].
#[derive(Clone)]
struct Spoken {
    /// Each word, as a name in katakana parted by `・` may give its words in either order.
    words: Vec<Vec<char>>,
    /// The whole name, as katakana may run its words together: a Latin name in every order a
    /// Japanese source may give it.
    whole: Vec<Vec<char>>,
}

impl Spoken {
    fn of(text: &str, script: Script) -> Option<Self> {
        match script {
            Script::Kana => Self::katakana(text),
            Script::Latin => Self::latin(text),
            Script::Kanji => None,
        }
    }

    /// A foreign name in katakana, with initials in Latin letters at most, as
    /// `H・P・ラヴクラフト`; not a group, as `グループSNE`.
    fn katakana(text: &str) -> Option<Self> {
        let words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty() && !(word.len() == 1 && word.is_ascii()))
            .collect();
        let foreign = words
            .iter()
            .all(|word| word.chars().all(|c| matches!(c, '\u{30a0}'..='\u{30ff}')));
        foreign.then(|| Self {
            whole: vec![kana_sound(&words.concat())],
            words: words.iter().map(|word| kana_sound(word)).collect(),
        })
    }

    /// A name in Latin letters as written and in the other order, and the family name alone, by
    /// which a source may know the writer, as `サン=テグジュペリ` for `Saint-Exupéry, Antoine de`.
    /// A comma tells the family name; without one it may begin at any word after the first, as
    /// `de la Mare` in `Walter de la Mare`.
    fn latin(text: &str) -> Option<Self> {
        let words: Vec<&str> = latin_words(text).collect();
        let (last, others) = words.split_last()?;
        let mut orders = vec![words.join(" ")];
        if let Some((family, given)) = text.split_once(',') {
            let [family, given] =
                [family, given].map(|part| latin_words(part).collect::<Vec<_>>().join(" "));
            orders.push(format!("{given} {family}"));
            orders.push(family);
        } else {
            orders.push(format!("{last} {}", others.join(" ")));
            orders.extend((1..others.len()).map(|at| words[at..].join(" ")));
        }
        Some(Self {
            words: readings(&words),
            whole: readings(&orders),
        })
    }
}

/// The sounds of the texts in English and in the other languages of Europe, each once: a name
/// does not tell which language it is in.
fn readings(texts: &[impl AsRef<str>]) -> Vec<Vec<char>> {
    let mut sounds: Vec<_> = texts
        .iter()
        .map(AsRef::as_ref)
        .flat_map(|text| [latin_sound(text), continental_sound(text)])
        .collect();
    sounds.sort_unstable();
    sounds.dedup();
    sounds
}

/// Whether a name in katakana sounds like one in Latin letters, as `フラナガン，デイビッド` like
/// `David Flanagan` and `H・P・ラヴクラフト` like `Howard Phillips Lovecraft`: alike when the
/// whole names sound alike or each word of the katakana sounds like a word of the Latin name,
/// unlike when the whole names sound less than half alike and no word long enough to tell sounds
/// more than half like one, as a short word easily does by half: `グリーン` like `Martin`.
/// Unknown otherwise or when either name is too short to tell. A word too short to tell, as
/// `アッシャー`, leaves the name unknown: a given name like `デイヴィッド` is shared by many.
pub(super) fn sounded(left: &Name, right: &Name) -> Option<bool> {
    let (kana, latin) = match (left.script, right.script) {
        (Script::Kana, Script::Latin) => (left.spoken.as_ref()?, right.spoken.as_ref()?),
        (Script::Latin, Script::Kana) => (right.spoken.as_ref()?, left.spoken.as_ref()?),
        _ => return None,
    };
    let best = |sound: &Vec<char>, others: &[Vec<char>]| {
        others
            .iter()
            .map(|other| alike(sound, other))
            .fold(0.0, f64::max)
    };
    let whole = kana
        .whole
        .iter()
        .map(|sound| best(sound, &latin.whole))
        .fold(0.0, f64::max);
    let told = |sounds: &[Vec<char>]| sounds.iter().any(|sound| sound.len() >= 3);
    let words = || {
        kana.words
            .iter()
            .map(|sound| (sound.len() >= 3).then(|| best(sound, &latin.words)))
    };
    if whole >= 0.75 || !kana.words.is_empty() && words().all(|share| share >= Some(0.75)) {
        Some(true)
    } else if told(&kana.whole)
        && told(&latin.whole)
        && whole < 0.5
        && words().flatten().all(|share| share <= 0.5)
    {
        Some(false)
    } else {
        None
    }
}
