//! Compare names in like roles, allowing variant spellings across scripts.
use super::text::{Script, alike, folded, kana_sound, kept, key, latin_sound, length, script};
use book_props_statement::{Person, is_lifetime, supporting};

/// What a person credited on a book did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Wrote the book: no role is written with the name.
    Writer,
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
            Some(_) => Self::Credited,
        }
    }
}

#[derive(Clone)]
pub(super) struct Name {
    pub(super) key: String,
    /// The Latin words of the name, sorted, for names written in either order.
    words: Vec<String>,
    /// The original spelling in brackets, or the natural order of an inverted name.
    alternate: Option<String>,
    /// How a name in katakana or Latin letters sounds.
    spoken: Option<Spoken>,
    script: Script,
    role: Role,
}

pub(super) fn names(people: &[Person]) -> Vec<Name> {
    people.iter().filter_map(Name::of).collect()
}

impl Name {
    /// None when nothing of the name can be compared.
    fn of(person: &Person) -> Option<Self> {
        let folded = folded(&person.name);
        let text = without_remarks(&folded);
        let key = glyph_key(text);
        if key.is_empty() {
            return None;
        }
        let mut words: Vec<String> = latin_words(text).map(str::to_owned).collect();
        words.sort_unstable();
        words.dedup();
        let script = script(&key);
        Some(Self {
            alternate: original(text)
                .or_else(|| transcribed_order(text))
                .or_else(|| (words.len() >= 2).then(|| latin_order(text)).flatten()),
            spoken: Spoken::of(text, script),
            script,
            key,
            words,
            role: Role::of(person.role.as_deref()),
        })
    }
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
    let whole = name.is_ascii() && name.contains([',', ' ']);
    whole.then(|| key(name)).filter(|key| !key.is_empty())
}

/// The key of a two-part katakana name with the family name first, as a catalogue heading that
/// joins the parts gives it.
fn transcribed_order(text: &str) -> Option<String> {
    let katakana =
        |part: &str| !part.is_empty() && part.chars().all(|c| matches!(c, 'ァ'..='ヺ' | 'ー'));
    let (given, family) = text.split_once('・')?;
    (katakana(given) && katakana(family)).then(|| format!("{family}{given}"))
}

/// The key of a Latin name in its natural order, as a catalogue may join all the names without
/// spaces. Only a comma gives a reliable boundary for inversion.
fn latin_order(text: &str) -> Option<String> {
    let (family, given) = text.split_once(',')?;
    (text.is_ascii() && !given.contains(',')).then(|| {
        let turned = given.chars().chain(family.chars());
        turned.filter(|c| kept(*c)).collect()
    })
}

/// A name in katakana or Latin letters as [`kana_sound`] and [`latin_sound`] give it.
#[derive(Clone)]
struct Spoken {
    /// Each word, as a name in katakana parted by `・` may give its words in either order.
    words: Vec<Vec<char>>,
    /// The whole name, as katakana may run its words together: a Latin name in the order
    /// written and with its last word first, as a Japanese listing puts the family name first.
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

    fn latin(text: &str) -> Option<Self> {
        let mut words: Vec<&str> = latin_words(text).collect();
        if words.is_empty() {
            return None;
        }
        let sounds = words.iter().map(|word| latin_sound(word)).collect();
        let written = latin_sound(&words.join(" "));
        words.rotate_right(1);
        Some(Self {
            words: sounds,
            whole: vec![written, latin_sound(&words.join(" "))],
        })
    }
}

/// Whether two names spell one person or group: the same key, one Japanese name inside the
/// other (a group with its member, an editor with the editing department), or the same Latin
/// words with or without a middle name.
pub(super) fn same_name(left: &Name, right: &Name) -> bool {
    if same_key(&left.key, &right.key)
        || left.alternate.as_ref() == Some(&right.key)
        || right.alternate.as_ref() == Some(&left.key)
    {
        return true;
    }
    let (short, long) = if length(&left.key) <= length(&right.key) {
        (left, right)
    } else {
        (right, left)
    };
    if !short.key.is_ascii() && length(&short.key) >= 3 && long.key.contains(&short.key) {
        return true;
    }
    short.words.len() >= 2 && short.words.iter().all(|word| long.words.contains(word))
        || sounded(left, right) == Some(true)
}

/// Whether two keys spell one name, with or without its long vowel marks. A key holds no hyphen,
/// and an earlier version stored the one in `シュミット-アスマン` as the mark.
fn same_key(left: &str, right: &str) -> bool {
    fn unmarked(key: &str) -> impl Iterator<Item = char> {
        key.chars().filter(|c| *c != 'ー')
    }
    unmarked(left).eq(unmarked(right))
}

/// Whether a name in katakana sounds like one in Latin letters, as `フラナガン，デイビッド` like
/// `David Flanagan` and `H・P・ラヴクラフト` like `Howard Phillips Lovecraft`: alike when the
/// whole names sound alike or each word of the katakana sounds like a word of the Latin name,
/// unlike when neither the whole names nor a word long enough to tell sound even half alike,
/// unknown otherwise or when either name is too short to tell. A word too short to tell, as
/// `アッシャー`, leaves the name unknown: a given name like `デイヴィッド` is shared by many.
fn sounded(left: &Name, right: &Name) -> Option<bool> {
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
        && words().flatten().all(|share| share < 0.5)
    {
        Some(false)
    } else {
        None
    }
}

/// Two names in kanji that start with the same family name of two characters.
fn same_surname(left: &Name, right: &Name) -> bool {
    let start = |name: &Name| -> Option<[char; 2]> {
        let mut chars = name.key.chars();
        let pair = [chars.next()?, chars.next()?];
        (chars.next().is_some() && pair.iter().all(|c| script(&c.to_string()) == Script::Kanji))
            .then_some(pair)
    };
    start(left).is_some_and(|pair| start(right) == Some(pair))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Credit {
    /// Writers in one script on both sides, and nobody shared: another book.
    Conflict,
    /// An anthology can credit its contributors on one side and only its editor on the other.
    Collective,
    /// People in other roles in one script on both sides, and nobody shared.
    Clash,
    Missing,
    /// No name on one side can be compared with a name on the other, or the product names only
    /// people who helped.
    Unknown,
    /// Nobody is credited on either side, as for a game or a magazine.
    Anonymous,
    Surname,
    Partial,
    /// Every writer the stored book names, or everybody when it names no writer.
    Same,
}

impl Credit {
    /// The sides share a writer.
    pub(super) const fn shared(self) -> bool {
        matches!(self, Self::Same | Self::Partial)
    }
}

pub(super) fn only_supporting(names: &[Name]) -> bool {
    !names.is_empty() && names.iter().all(|name| name.role == Role::Supporting)
}

pub(super) fn credit(product: &[Name], stored: &[Name]) -> Credit {
    if product.is_empty() && stored.is_empty() {
        return Credit::Anonymous;
    }
    if product.is_empty() || stored.is_empty() {
        return Credit::Missing;
    }
    // A slash may separate surname from given name rather than two
    // contributors. Read it that way only against a single complete name.
    let split_name = |parts: &[Name], whole: &[Name]| {
        matches!((parts, whole), ([family, given], [person])
            if [family, given, person].iter().all(|name| name.script == Script::Kanji && name.role == Role::Writer)
                && person.key.strip_prefix(&family.key) == Some(given.key.as_str()))
    };
    if split_name(product, stored) || split_name(stored, product) {
        return Credit::Same;
    }
    let named = |name: &Name| product.iter().any(|other| same_name(name, other));
    let writers: Vec<&Name> = stored
        .iter()
        .filter(|name| name.role != Role::Supporting)
        .collect();
    if writers.iter().all(|name| named(name)) && stored.iter().any(named) {
        return Credit::Same;
    }
    if stored.iter().any(named) {
        return Credit::Partial;
    }
    if product
        .iter()
        .any(|name| stored.iter().any(|other| same_surname(name, other)))
    {
        return Credit::Surname;
    }
    // A translator and a writer can be listed in the same script without contradicting
    // one another. Compare like roles only. A name the other side writes in a script that can
    // spell it otherwise may be the person it lacks, in whatever role: a name in kanji in
    // hiragana alone, as `いまい まさこ` (原作) for `今井 雅子` in a picture book, a name in katakana
    // in Latin letters, as a catalogue gives the original name of a foreign writer.
    let hiragana = |name: &Name| {
        name.key
            .chars()
            .all(|c| matches!(c, '\u{3041}'..='\u{309f}'))
    };
    // A name in katakana that sounds unlike one in Latin letters is another person.
    let spells = |name: &Name, other: &Name| {
        name.script == Script::Kanji && hiragana(other)
            || name.script == Script::Kana
                && !hiragana(name)
                && other.script == Script::Latin
                && sounded(name, other) != Some(false)
    };
    let reads = |left: &Name, right: &Name| spells(left, right) || spells(right, left);
    let clash = |role| {
        product.iter().filter(|name| name.role == role).any(|name| {
            stored.iter().any(|other| {
                other.role == role
                    && (name.script == other.script || sounded(name, other).is_some())
            }) && !stored.iter().any(|other| reads(name, other))
        })
    };
    if clash(Role::Writer) {
        Credit::Conflict
    } else if clash(Role::Credited) {
        Credit::Clash
    } else {
        Credit::Unknown
    }
}
