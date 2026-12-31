//! Compare names in like roles, allowing variant spellings across scripts.
use super::text::{Script, alike, folded, kana_sound, kept, key, latin_sound, length, script};
use crate::model::AuthorRole;
use book_props_statement::supporting;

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

/// A name in katakana or Latin letters as [`kana_sound`] and [`latin_sound`] give it.
#[derive(Clone)]
struct Spoken {
    /// Each word, as a name in katakana parted by `・` may give its words in either order.
    words: Vec<Vec<char>>,
    /// The whole name, as katakana may run its words together: a Latin name in the order
    /// written and with its last word first, as a Japanese listing puts the family name first.
    whole: Vec<Vec<char>>,
}

pub(super) fn names(list: &[String], roles: &[AuthorRole]) -> Vec<Name> {
    list.iter()
        .filter_map(|name| {
            let role = match roles.iter().find(|role| role.name == *name) {
                None => Role::Writer,
                Some(role) if supporting(&role.role) => Role::Supporting,
                Some(_) => Role::Credited,
            };
            let folded = folded(name);
            // Bookshops sometimes give an editorial credit inline instead of a role.
            let role = if role == Role::Writer
                && (folded.ends_with('編')
                    || folded.ends_with("(editor)")
                    || folded.ends_with("(編集)"))
            {
                Role::Credited
            } else {
                role
            };
            // A remark after the name, as `(原名)` or `(その他)`, is not part of it.
            let text = folded
                .find(['(', '['])
                .map(|at| &folded[..at])
                .filter(|name| !key(name).is_empty())
                .unwrap_or(&folded);
            // A catalogue appends the years of birth and death, as `1930-` in
            // `Ewers,H.G,1930-`.
            let text = text
                .rsplit_once(',')
                .filter(|(name, years)| !key(name).is_empty() && life_years(years))
                .map_or(text, |(name, _)| name);
            // Historical glyphs of 一, 二 and 三 also occur in given names.
            let name_key: String = text
                .chars()
                .filter(|c| kept(*c))
                .map(|c| match c {
                    '弌' => '一',
                    '弍' => '二',
                    '弎' => '三',
                    _ => c,
                })
                .collect();
            if name_key.is_empty() || matches!(name_key.as_str(), "ほか" | "他" | "その他" | "etal")
            {
                return None;
            }
            let mut words: Vec<String> = text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic()))
                .map(str::to_owned)
                .collect();
            words.sort_unstable();
            words.dedup();
            let alternate = text
                .strip_suffix('〉')
                .and_then(|s| s.rsplit_once('〈'))
                .map(|(_, name)| name)
                .filter(|name| name.is_ascii() && name.contains([',', ' ']))
                .map(key)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    // NDL displays a two-part katakana heading in reverse
                    // catalogue order, separated by a middle dot.
                    if let Some((given, family)) = text.split_once('・')
                        && !given.is_empty()
                        && !family.is_empty()
                        && given
                            .chars()
                            .chain(family.chars())
                            .all(|c| matches!(c, 'ァ'..='ヺ' | 'ー'))
                    {
                        return Some(format!("{family}{given}"));
                    }
                    // A catalogue may join all the names without spaces.
                    // Only a comma gives a reliable boundary for inversion.
                    let (family, given) = text.split_once(',')?;
                    if !text.is_ascii() || given.contains(',') || words.len() < 2 {
                        return None;
                    }
                    Some(
                        given
                            .chars()
                            .chain(family.chars())
                            .filter(|c| kept(*c))
                            .collect(),
                    )
                });
            let script = script(&name_key);
            let parts = text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|part| !part.is_empty());
            let spoken = match script {
                // A foreign name in katakana, with initials in Latin letters at most, as
                // `H・P・ラヴクラフト`; not a group, as `グループSNE`.
                Script::Kana => {
                    let katakana =
                        |part: &str| part.chars().all(|c| matches!(c, '\u{30a0}'..='\u{30ff}'));
                    let initial = |part: &str| part.len() == 1 && part.is_ascii();
                    let words: Vec<&str> = parts.filter(|part| !initial(part)).collect();
                    words.iter().all(|word| katakana(word)).then(|| Spoken {
                        whole: vec![kana_sound(&words.concat())],
                        words: words.iter().map(|word| kana_sound(word)).collect(),
                    })
                }
                Script::Latin => {
                    let mut order: Vec<&str> = parts
                        .filter(|word| {
                            word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic())
                        })
                        .collect();
                    (!order.is_empty()).then(|| {
                        let words = order.iter().map(|word| latin_sound(word)).collect();
                        let written = latin_sound(&order.join(" "));
                        order.rotate_right(1);
                        Spoken {
                            words,
                            whole: vec![written, latin_sound(&order.join(" "))],
                        }
                    })
                }
                Script::Kanji => None,
            };
            Some(Name {
                script,
                key: name_key,
                words,
                alternate,
                spoken,
                role,
            })
        })
        .collect()
}

/// Years of birth and death, as `1930-` or `1805-1859`.
fn life_years(text: &str) -> bool {
    text.trim().split_once('-').is_some_and(|(born, died)| {
        let year = |text: &str| text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit());
        year(born) && (died.is_empty() || year(died))
    })
}

/// Whether two names spell one person or group: the same key, one Japanese name inside the
/// other (a group with its member, an editor with the editing department), or the same Latin
/// words with or without a middle name.
pub(super) fn same_name(left: &Name, right: &Name) -> bool {
    if left.key == right.key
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
