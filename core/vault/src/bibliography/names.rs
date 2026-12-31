//! People named on a book: author names in their stored spelling, the role each one played, the
//! National Diet Library's catalogue forms, and the key that compares two spellings of a name.

use unicode_normalization::UnicodeNormalization;

use super::text::{is_japanese, is_kanji, is_katakana, tidy};
use crate::model::Person;

/// Role words as sources write them, and the role Book Props stores. `None` is a role it takes off
/// the name without storing it: plain authorship, or a part in the book it does not record.
const ROLES: &[(&str, Option<&str>)] = &[
    ("著", None),
    ("著者", None),
    ("作者", None),
    ("共著", None),
    ("author", None),
    ("訳", Some("訳")),
    ("翻訳", Some("訳")),
    ("共訳", Some("訳")),
    ("translator", Some("訳")),
    ("監訳", Some("監訳")),
    ("co-editor", Some("監訳")),
    ("監修", Some("監修")),
    ("翻訳監修", Some("監修")),
    ("技術監修", Some("監修")),
    ("consultant editor", Some("監修")),
    ("総合監修", Some("総合監修")),
    ("編", Some("編")),
    ("共編", Some("編")),
    ("編集", Some("編")),
    ("編者", Some("編")),
    ("editor", Some("編")),
    ("編著", Some("編著")),
    ("共編著", Some("編著")),
    ("編著者", Some("編著")),
    ("編訳", Some("編訳")),
    ("責任編集", Some("責任編集")),
    ("原作", Some("原作")),
    ("原著", Some("原著")),
    ("original author", Some("原著")),
    ("原案", Some("原案")),
    ("draft writer", Some("原案")),
    ("作", Some("作")),
    ("文", Some("文")),
    ("絵", Some("絵")),
    ("画", Some("画")),
    ("作画", Some("作画")),
    ("漫画", Some("漫画")),
    ("まんが", Some("漫画")),
    ("マンガ", Some("漫画")),
    ("イラスト", Some("イラスト")),
    ("挿絵", Some("イラスト")),
    ("挿画", Some("イラスト")),
    ("illustrator", Some("イラスト")),
    ("写真", Some("写真")),
    ("photographer", Some("写真")),
    ("解説", Some("解説")),
    ("commentary", Some("解説")),
    ("構成", Some("構成")),
    ("協力", Some("協力")),
    ("協力者", Some("協力")),
    ("執筆協力", Some("協力")),
    ("日本語訳", Some("訳")),
    ("訳者", Some("訳")),
    ("訳注", Some("訳")),
    ("編修", Some("編")),
    ("編集委員", Some("編")),
    ("編集主幹", Some("編")),
    ("編集幹事", Some("編")),
    ("総編集", Some("編")),
    ("執筆", None),
    ("述", None),
    ("寄稿", None),
    ("小説", None),
    ("脚本", None),
    ("脚色", None),
    ("シナリオ", None),
    ("ストーリー", None),
    ("コミカライズ", None),
    ("ネーム", None),
    ("キャラクター原案", None),
    ("キャラクターデザイン", None),
    ("キャラクターデザイン原案", None),
    ("ゲームデザイン", None),
    ("デザイン", None),
    ("カバー", None),
    ("口絵", None),
    ("線画", None),
    ("仕上げ", None),
    ("撮影", None),
    ("企画", None),
    ("制作", None),
    ("製作", None),
    ("監督", None),
    ("アドバイザー", None),
    ("注", None),
    ("校注", None),
    ("校訂", None),
    ("選", None),
    ("考案", None),
    ("翻案", None),
    ("聞き手", None),
    ("作家", None),
    ("作曲", None),
    ("料理", None),
    ("組版", None),
    ("dtp", None),
    ("読み手", None),
    ("reader", None),
    ("原名", None),
    ("original name", None),
    ("その他", None),
];

/// Roles of people who helped with a book without writing it. Stores list them and the National
/// Diet Library often leaves them out, so they do not tell two books apart.
const SUPPORTING_ROLES: &[&str] = &["協力", "解説", "監修", "総合監修"];

/// Whether a stored role, such as `協力` or `協力・解説`, only names help with the book.
pub(crate) fn supporting(role: &str) -> bool {
    role.split('・')
        .all(|role| SUPPORTING_ROLES.contains(&role))
}

/// Role words that may follow a name without a space. Shorter words such as `作` or `絵` also end
/// given names, so they count as roles only after a space or inside brackets.
const JOINED_ROLES: &[&str] = &[
    "責任編集",
    "イラスト",
    "翻訳",
    "共訳",
    "監訳",
    "総合監修",
    "監修",
    "編著",
    "編訳",
    "共著",
    "原作",
    "著",
    "訳",
    "編",
];

/// Role words that picture books spell in kana, as a catalogue transcribes them, and the role they
/// spell.
const KANA_ROLES: &[(&str, &str)] = &[
    ("さく", "作"),
    ("ぶん", "文"),
    ("え", "絵"),
    ("やく", "訳"),
    ("へん", "編"),
];

/// Adds the roles of `more` that `roles` lacks, as when `監修` and `訳` name the parts of one person.
fn add_roles(roles: &mut Option<String>, more: &str) {
    let roles = roles.get_or_insert_default();
    for role in more.split('・') {
        if !roles.split('・').any(|known| known == role) {
            if !roles.is_empty() {
                roles.push('・');
            }
            roles.push_str(role);
        }
    }
}

/// A word or words joined by `・`, `と`, `、`, `,` or `/` that all name roles, as the stored role;
/// `Some(None)` when none of them is stored. A role held for a group, as `編集代表`, is that role,
/// and the others a list leaves out may stand before it, as in `[ほか]編集`.
fn role_of(text: &str) -> Option<Option<String>> {
    let mut words = text
        .split(['・', 'と', ',', '、', '/'])
        .map(str::trim)
        .map(|word| {
            ["[ほか]", "〔ほか〕", "ほか", "他"]
                .iter()
                .find_map(|others| word.strip_prefix(others))
                .map_or(word, str::trim_start)
        })
        .map(|word| {
            word.strip_suffix("代表")
                .or_else(|| word.strip_prefix("代表"))
                .filter(|role| !role.is_empty())
                .unwrap_or(word)
        })
        .filter(|word| !word.is_empty())
        .peekable();
    words.peek()?;
    let mut roles = None;
    for word in words {
        let lower = word.to_lowercase();
        let (_, role) = ROLES.iter().find(|(spelling, _)| *spelling == lower)?;
        if let Some(role) = role {
            add_roles(&mut roles, role);
        }
    }
    Some(roles)
}

/// The names without the others a list leaves out, written after them as in `山田太郎ほか`,
/// `山田太郎、他` or `山田太郎 [ほか]`, and without the mark a role left behind.
fn without_others(names: &str) -> &str {
    let names = names.trim_start().trim_end_matches([' ', ',', '/']);
    [
        "[ほか]",
        "〔ほか〕",
        "(ほか)",
        "[他]",
        "(他)",
        "その他",
        "ほか",
        "他",
    ]
    .iter()
    .find_map(|others| names.strip_suffix(others))
    .map_or(names, |names| names.trim_end_matches([' ', '、', ',', '/']))
}

/// A name and the roles written before and after it, each `Some(None)` when it is not stored.
struct Credit<'a> {
    name: &'a str,
    before: Option<Option<String>>,
    after: Option<Option<String>>,
}

impl<'a> Credit<'a> {
    /// Splits the role before a name off it, once the one after it is.
    fn new(text: &'a str, after: Option<Option<String>>) -> Self {
        let (name, before) = prefixed(text).map_or((text, None), |(name, role)| (name, Some(role)));
        Self {
            name: without_others(name),
            before,
            after,
        }
    }

    /// The role of the name. One written after it wins over one written before it.
    fn role(self) -> Option<Option<String>> {
        self.after.or(self.before)
    }
}

fn closing_pair(character: char) -> Option<char> {
    match character {
        ')' => Some('('),
        ']' => Some('['),
        '】' => Some('【'),
        '〕' => Some('〔'),
        _ => None,
    }
}

/// Splits the bracketed roles off the end, as in `Kent Beck (Author)` or
/// `島田 浩二(翻訳) (Translator)`.
fn bracketed(text: &str) -> Option<(&str, Option<String>)> {
    let close = text.chars().last()?;
    let open = closing_pair(close)?;
    let start = text.rfind(open)?;
    let role = role_of(&text[start + open.len_utf8()..text.len() - close.len_utf8()])?;
    let name = text[..start].trim();
    if name.is_empty() {
        return None;
    }
    let (name, mut roles) = bracketed(name).unwrap_or((name, None));
    if let Some(role) = role {
        add_roles(&mut roles, &role);
    }
    Some((name, roles))
}

/// Whether `name` is as short as a family name written alone: one or two kanji.
fn is_family_name(name: &str) -> bool {
    name.chars().count() <= 2 && name.chars().all(is_kanji)
}

/// Whether `word` is a role word that is also a given name, as in `水原 文`.
fn is_given_name(word: &str) -> bool {
    matches!(word, "文" | "絵" | "画")
}

/// Splits a role word written after a space, as in `島田浩二 訳`. A role follows the full name, as
/// in `谷川俊太郎 文`, so after a family name the word is the given name.
fn spaced(text: &str) -> Option<(&str, Option<String>)> {
    let (name, word) = text.rsplit_once(' ')?;
    if is_given_name(word) && is_family_name(name) {
        return None;
    }
    let word = word.trim_start_matches('[').trim_end_matches(']');
    if !word.chars().any(is_japanese) {
        return None;
    }
    Some((name, role_of(word)?))
}

/// Splits a role word written straight after a name, as in `角征典訳` or `Robert C. Martin著`.
fn joined(text: &str) -> Option<(&str, Option<String>)> {
    let text = text.trim_end_matches(']');
    let word = JOINED_ROLES.iter().find(|word| text.ends_with(**word))?;
    let name = text[..text.len() - word.len()].trim_end_matches('[');
    if name.chars().count() < 2 {
        return None;
    }
    Some((name, role_of(word)?))
}

/// Splits the role written after a name in brackets, after a space, or straight after it.
fn followed(text: &str) -> Option<(&str, Option<String>)> {
    bracketed(text)
        .or_else(|| spaced(text))
        .or_else(|| joined(text))
}

/// Splits a role written after a slash, as in `今泉忠明/監修`, or on both sides of it, as in
/// `クイープ 訳/監修`. The slash may also stand between two names, which [`combined`] splits.
fn slashed(text: &str) -> Option<(&str, Option<String>)> {
    text.match_indices('/').find_map(|(at, mark)| {
        let role = role_of(&text[at + mark.len()..])?;
        let entry = text[..at].trim();
        let (name, mut roles) = followed(entry)
            // Authorship says nothing beside another role, so `佐々木 文/著` is a name and `著`.
            .filter(|(_, word)| role.is_some() || !word.as_deref().is_some_and(is_given_name))
            .unwrap_or((entry, None));
        if let Some(role) = role {
            add_roles(&mut roles, &role);
        }
        (!name.is_empty()).then_some((name, roles))
    })
}

/// Splits roles written before a name and a colon or slash, as in `協力：Ozy` or `監修/Ozy`.
fn prefixed(text: &str) -> Option<(&str, Option<String>)> {
    text.rmatch_indices(['：', ':', '/'])
        .find_map(|(at, mark)| {
            let role = role_of(&text[..at])?;
            let name = text[at + mark.len()..].trim();
            (!name.is_empty()).then_some((name, role))
        })
}

/// What a store writes after a name when it does not say what the person did. The entry may still
/// say so itself, as in `長沢 智治(監訳)(その他)`.
const UNSTATED: [&str; 2] = ["(その他)", "(Other Contributor)"];

/// Splits the roles written with a name off it.
fn split_role(text: &str) -> Credit<'_> {
    let text = without_others(text);
    let unstated = UNSTATED.iter().find_map(|mark| text.strip_suffix(mark));
    let entry = unstated.map_or(text, str::trim_end);
    let mut credit = match slashed(entry).or_else(|| followed(entry)) {
        Some((name, role)) => Credit::new(name, Some(role)),
        None => Credit::new(entry, None),
    };
    if unstated.is_some() && credit.before.is_none() && credit.after.is_none() {
        credit.after = Some(None);
    }
    credit
}

/// A name with the role `kept` beside it. Only bracketed roles are split off such a name: any other
/// word was left in it when the role was split off, as in `佐々木 文`.
fn kept_role<'a>(text: &'a str, kept: &str) -> Credit<'a> {
    let (name, mut role) = bracketed(text).unwrap_or((text, None));
    add_roles(&mut role, kept);
    Credit::new(name, Some(role))
}

/// Gives each name listed without a role the one it shares with the names beside it: the role
/// written before the first of them, as in `監修：A、B`, or after the last, as in `A、B (監修)`.
fn share_roles(credits: &mut [Credit<'_>]) {
    let mut leading = None;
    for credit in &mut *credits {
        if credit.after.is_some() {
            leading = None;
        } else if credit.before.is_some() {
            leading.clone_from(&credit.before);
        } else {
            credit.before.clone_from(&leading);
        }
    }
    let mut closing = None;
    for credit in credits.iter_mut().rev() {
        if credit.after.is_some() {
            closing.clone_from(&credit.after);
        } else if credit.before.is_some() {
            closing = None;
        } else {
            credit.after.clone_from(&closing);
        }
    }
}

const COMPANY: &[&str] = &[
    "inc",
    "inc.",
    "ltd",
    "ltd.",
    "llc",
    "co",
    "co.",
    "corp",
    "corp.",
    "company",
    "corporation",
    "press",
    "books",
];

/// Whether `text` reads as a person's or group's name rather than part of one: Japanese text, or
/// Latin text of at least two words that does not name a company.
fn standalone(text: &str) -> bool {
    if text.chars().any(is_japanese) {
        return true;
    }
    let words: Vec<String> = text.split(' ').map(str::to_lowercase).collect();
    words.len() >= 2 && !words.iter().any(|word| COMPANY.contains(&word.as_str()))
}

/// Where `mark` separates `text`. A mark inside brackets or quotes separates nothing.
fn separations(text: &str, mark: impl Fn(char) -> bool) -> impl Iterator<Item = (usize, char)> {
    let mut depth = 0_usize;
    text.char_indices().filter(move |(_, character)| {
        match character {
            '(' | '[' | '【' | '〔' | '「' | '『' => depth += 1,
            ')' | ']' | '】' | '〕' | '」' | '』' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && mark(*character)
    })
}

/// Whether `text` is nothing but role words, as `著`, `(著)` or nothing at all.
fn only_roles(text: &str) -> bool {
    text.split(['(', ')', '[', ']', '【', '】', '〔', '〕'])
        .all(|words| words.trim().is_empty() || role_of(words).is_some())
}

/// Whether `text` is the initials of given names, as `D.E.` or `J.R.R.`. More of them are a
/// group's, as `F.E.A.R.`
fn initials(text: &str) -> bool {
    let letters: Vec<&str> = text
        .split(['.', ' '])
        .filter(|letter| !letter.is_empty())
        .collect();
    (1..=3).contains(&letters.len()) && letters.iter().all(|letter| letter.len() == 1)
}

/// Whether a `、` between `before` and `after` belongs to one name: the name ends with it, as in
/// `藤岡弘、(著)`, or a foreign name is written with the family name first, as in `クヌース、D.E.`.
fn within_name(before: &str, after: &str) -> bool {
    only_roles(after)
        || !before.is_empty() && before.chars().all(is_katakana) && initials(split_role(after).name)
}

/// The entries of a list written with `、`, as in `朱鷺田 祐介、岡和田 晃 (監修)`.
fn listed(text: &str) -> Vec<&str> {
    let mut entries = Vec::new();
    let mut start = 0;
    let mut marks = separations(text, |character| character == '、').peekable();
    while let Some((at, mark)) = marks.next() {
        let after = at + mark.len_utf8();
        let end = marks.peek().map_or(text.len(), |(next, _)| *next);
        let entry = text[start..at].trim();
        if !within_name(entry, text[after..end].trim()) {
            entries.push(entry);
            start = after;
        }
    }
    entries.push(text[start..].trim());
    entries
}

/// Splits names joined with `/` or `&` when every part is a name of its own, as in
/// `菊池 たけし/F.E.A.R.` or `元宮秀介&ワンナップ`; `Simon & Schuster` stays one name.
fn combined(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, mark) in separations(text, |character| matches!(character, '/' | '&')) {
        parts.push(text[start..at].trim());
        start = at + mark.len_utf8();
    }
    parts.push(text[start..].trim());
    let japanese = parts.iter().any(|part| part.chars().any(is_japanese));
    let names = parts.iter().all(|part| !part.is_empty())
        && (japanese || parts.iter().all(|part| standalone(part)));
    if names { parts } else { vec![text] }
}

/// Adds the people one author entry names in the stored spelling: names written together split, and
/// a role written with a name kept apart from it. The role `kept` beside the entry is read as one
/// written after its last name.
pub(crate) fn add_people(list: &mut Vec<Person>, entry: &str, kept: Option<&str>) {
    let tidied = tidy(entry);
    let mut entries = listed(&tidied);
    let closing = kept.and_then(|role| Some(kept_role(entries.pop()?, role)));
    let mut credits: Vec<Credit<'_>> = entries.into_iter().map(split_role).chain(closing).collect();
    share_roles(&mut credits);
    for credit in credits {
        let names = combined(credit.name);
        let shared = credit.role();
        if let [name] = names.as_slice() {
            add(list, name, shared.flatten());
            continue;
        }
        for credit in names.into_iter().map(split_role) {
            let name = credit.name;
            let role = credit.role().or_else(|| shared.clone());
            add(list, name, role.flatten());
        }
    }
}

/// The people a list of author entries names, in order and without repeats.
pub(crate) fn people(entries: &[String]) -> Vec<Person> {
    let mut result: Vec<Person> = Vec::with_capacity(entries.len());
    for entry in entries {
        add_people(&mut result, entry, None);
    }
    result
}

/// Whether an entry names nobody: it is empty, or a store wrote only a dot or a hyphen in the
/// author field.
fn nameless(name: &str) -> bool {
    name.chars()
        .all(|character| matches!(character, '.' | '-' | ' '))
}

/// Adds a person unless the entry names nobody. A person the list already names gains the roles it
/// lacks, as a supervisor listed again among the translators.
fn add(list: &mut Vec<Person>, name: &str, role: Option<String>) {
    // Without its role a name may end in a long vowel written as a hyphen, as in `キニ-/著`.
    let name = tidy(name);
    if nameless(&name) {
        return;
    }
    let key = name_key(&name);
    match list.iter_mut().find(|person| name_key(&person.name) == key) {
        Some(known) => {
            if let Some(role) = role {
                add_roles(&mut known.role, &role);
            }
        }
        None => list.push(Person { name, role }),
    }
}

/// The key that compares two spellings of a name or publisher: width, case, spaces, `・`, `、`, and
/// dots do not tell them apart, nor does a long vowel written as a hyphen.
pub(crate) fn name_key(text: &str) -> String {
    tidy(text)
        .nfkc()
        .flat_map(char::to_lowercase)
        .filter(|character| !matches!(character, ' ' | '・' | '･' | '、' | '.'))
        .collect()
}

/// The comparison key of each person an author list names, sorted.
pub(crate) fn author_keys(entries: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = people(entries)
        .iter()
        .map(|person| name_key(&person.name))
        .collect();
    keys.sort_unstable();
    keys
}

/// The comparison key of the first person an author entry names, without the role written with
/// them.
pub(crate) fn author_key(entry: &str) -> String {
    people(&[entry.to_owned()])
        .first()
        .map_or_else(|| name_key(entry), |person| name_key(&person.name))
}

fn is_life_dates(part: &str) -> bool {
    part.chars().any(|character| character.is_ascii_digit())
        && part
            .chars()
            .all(|character| character.is_ascii_digit() || matches!(character, '-' | '?' | ' '))
}

fn only_katakana(text: &str) -> bool {
    text.chars()
        .all(|character| is_katakana(character) || matches!(character, '・' | ' '))
}

/// A name from the National Diet Library's catalogue form `Family, Given (fuller form), 1951-`
/// in display order: `Given Family` for Latin names, `Given・Family` for names written only in
/// katakana, and `Family Given` with one space for other Japanese names.
pub(crate) fn catalogue_name(form: &str) -> String {
    let tidied = tidy(form);
    let parts: Vec<&str> = tidied
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && !is_life_dates(part))
        .collect();
    let [family, given, rest @ ..] = parts.as_slice() else {
        return parts
            .first()
            .map_or_else(String::new, |name| (*name).to_owned());
    };
    let given = given.split(" (").next().unwrap_or(given).trim();
    let name = if family.chars().any(is_japanese) || given.chars().any(is_japanese) {
        if only_katakana(family) && only_katakana(given) {
            format!("{given}・{family}")
        } else {
            format!("{family} {given}")
        }
    } else {
        [given, family]
            .into_iter()
            .chain(rest.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    };
    tidy(&name)
}

/// The words of a role in a responsibility statement, as `絵` and `文` of `絵と文` or `編訳` of
/// `[編訳]`.
fn role_words(words: &str) -> impl Iterator<Item = &str> {
    words
        .split(['・', 'と', '、', '/', '(', ')', '[', ']'])
        .filter(|word| !word.is_empty())
}

/// The role one word of a responsibility statement names; `Some(None)` when it is not stored.
fn stated_word(word: &str) -> Option<Option<String>> {
    KANA_ROLES
        .iter()
        .find(|(kana, _)| *kana == word)
        .map(|(_, role)| Some((*role).to_owned()))
        .or_else(|| role_of(word))
}

/// The role `word` ends with, as `監修` in `日本語版監修`: the longest one of the role table. Of the
/// single characters only those of [`JOINED_ROLES`] count, as in `企画編`.
fn ending_role(word: &str) -> Option<&'static str> {
    let word = word.strip_suffix("代表").unwrap_or(word);
    ROLES
        .iter()
        .filter(|(role, _)| word.ends_with(role))
        .filter(|(role, _)| role.chars().count() > 1 || JOINED_ROLES.contains(role))
        .max_by_key(|(role, _)| role.len())
        .and_then(|(_, role)| *role)
}

/// The stored role in the words a responsibility statement gives it, such as `やく`, `絵と文`,
/// `[編訳]` or `日本語版監修`. A word that names no role of the table, as `グラフィックス`, is not
/// stored.
fn worded_role(words: &str) -> Option<String> {
    let mut roles = None;
    for word in role_words(words) {
        let role = stated_word(word).unwrap_or_else(|| ending_role(word).map(str::to_owned));
        if let Some(role) = role {
            add_roles(&mut roles, &role);
        }
    }
    roles
}

/// Whether the last word of an entry says what `name` did rather than ending the name: it is made
/// of role words, or it is another Japanese word that does not carry a role of its own, as `浩二` of
/// `島田 浩二(翻訳)` does, or follow a family name, as `行弘` of `村川 行弘` does.
fn is_role(words: &str, name: &str) -> bool {
    words.chars().any(is_japanese)
        && !words
            .chars()
            .any(|character| character.is_ascii_alphabetic())
        && (role_words(words).all(|word| stated_word(word).is_some())
            || !is_family_name(name) && bracketed(words).is_none())
}

/// Splits the role off an entry of a responsibility statement. The catalogue writes the role after
/// the last name of its group and a space, in the words of the book, as `著`, `やく` or
/// `地図・グラフィックス`. A Japanese word there is a role even when the role table lacks it; such
/// a role is not stored, so the group counts as writing the book. Older records write the role
/// straight after a Latin name, as in `Robert C. Martin著`.
fn stated_role(entry: &str) -> Credit<'_> {
    let entry = without_others(entry);
    match entry.rsplit_once(' ') {
        Some((name, words)) if is_role(words, name) => Credit {
            name: without_others(name),
            before: None,
            after: Some(worded_role(words)),
        },
        _ => split_role(entry),
    }
}

/// The name without the brackets that mark it as the catalogue's own finding, not stated in the
/// book, as in `[田形千紘] [撮影]`.
fn supplied(name: &str) -> &str {
    name.strip_prefix('[')
        .and_then(|name| name.strip_suffix(']'))
        .unwrap_or(name)
}

/// The people a responsibility statement names with their roles, such as
/// `Mark Richards, Neal Ford 著,島田浩二 訳`. A name without a role takes the role written after
/// the names it is listed with, even when the entry that carries the role names nobody.
pub(crate) fn statement_people(statement: &str) -> Vec<Person> {
    let tidied = tidy(statement);
    let mut credits: Vec<Credit<'_>> = tidied
        .split([',', ';'])
        .flat_map(listed)
        .filter(|entry| !entry.is_empty())
        .map(stated_role)
        .collect();
    share_roles(&mut credits);
    let mut result = Vec::with_capacity(credits.len());
    for credit in credits {
        add(&mut result, supplied(credit.name), credit.role().flatten());
    }
    result
}

/// The authors of a National Diet Library record: the catalogue names in display order, each with
/// the role the responsibility statement gives the same person. A statement name matches a
/// catalogue name by its key, or by position when the rest are spelled differently but as many;
/// statement names the catalogue lacks follow when every catalogue name matched.
pub(crate) fn record_people(creators: &[String], statement: Option<&str>) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::with_capacity(creators.len());
    for creator in creators {
        let name = catalogue_name(creator);
        add(&mut people, &name, None);
    }
    let stated = statement.map(statement_people).unwrap_or_default();
    let mut used = vec![false; stated.len()];
    let mut unmatched = Vec::new();
    for (index, person) in people.iter_mut().enumerate() {
        let key = name_key(&person.name);
        match stated.iter().position(|named| name_key(&named.name) == key) {
            Some(at) => {
                used[at] = true;
                person.role.clone_from(&stated[at].role);
            }
            None => unmatched.push(index),
        }
    }
    let rest: Vec<usize> = (0..stated.len()).filter(|at| !used[*at]).collect();
    if unmatched.len() == rest.len() {
        for (index, at) in unmatched.iter().zip(&rest) {
            people[*index].role.clone_from(&stated[*at].role);
        }
    } else if unmatched.is_empty() {
        for at in rest {
            add(&mut people, &stated[at].name, stated[at].role.clone());
        }
    }
    people
}

/// An author entry carrying its role, as a product passes it on: `島田 浩二 (訳)`. A name without a
/// role that would itself read as a name and a role is marked as the author's: `佐々木 文 (著)`.
pub(crate) fn entry(person: &Person) -> String {
    let role = match &person.role {
        Some(role) => role.as_str(),
        None if split_role(&person.name).role().is_some() => "著",
        None => return person.name.clone(),
    };
    format!("{} ({role})", person.name)
}

#[cfg(test)]
mod tests {
    use super::{author_keys, catalogue_name, name_key, people, record_people, statement_people};
    use crate::model::Person;

    fn person(name: &str, role: Option<&str>) -> Person {
        Person {
            name: name.to_owned(),
            role: role.map(str::to_owned),
        }
    }

    fn list(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| (*entry).to_owned()).collect()
    }

    #[test]
    fn splits_roles_off_author_names() {
        assert_eq!(
            people(&list(&["島田 浩二（翻訳）"])),
            [person("島田 浩二", Some("訳"))]
        );
        assert_eq!(
            people(&list(&["Kent Beck (Author)"])),
            [person("Kent Beck", None)]
        );
        assert_eq!(
            people(&list(&["島田浩二 訳"])),
            [person("島田浩二", Some("訳"))]
        );
        assert_eq!(people(&list(&["角征典訳"])), [person("角征典", Some("訳"))]);
        assert_eq!(
            people(&list(&["山田 太郎 (監修)"])),
            [person("山田 太郎", Some("監修"))]
        );
        assert_eq!(
            people(&list(&["赤川 朗 イラスト"])),
            [person("赤川 朗", Some("イラスト"))]
        );
        assert_eq!(
            people(&list(&["山田太郎ほか 解説"])),
            [person("山田太郎", Some("解説"))]
        );
        for written in ["山田太郎[解説]", "山田太郎【解説】", "山田太郎〔解説〕"]
        {
            assert_eq!(
                people(&list(&[written])),
                [person("山田太郎", Some("解説"))]
            );
        }
        assert_eq!(people(&list(&["山田訳"])), [person("山田", Some("訳"))]);
        assert_eq!(people(&list(&["協力：Ozy"])), [person("Ozy", Some("協力"))]);
        assert_eq!(
            people(&list(&["監修: 山田 太郎 (訳)"])),
            [person("山田 太郎", Some("訳"))]
        );
        assert_eq!(
            people(&list(&["作/絵：山田太郎"])),
            [person("山田太郎", Some("作・絵"))]
        );
        assert_eq!(
            people(&list(&["島田 浩二（翻訳） (Translator)"])),
            [person("島田 浩二", Some("訳"))]
        );
    }

    #[test]
    fn splits_a_role_written_beside_a_slash() {
        assert_eq!(
            people(&list(&[
                "今泉忠明／監修",
                "山田 太郎 / 著",
                "佐藤花子/作・絵",
                "鈴木一郎/ほか編"
            ])),
            [
                person("今泉忠明", Some("監修")),
                person("山田 太郎", None),
                person("佐藤花子", Some("作・絵")),
                person("鈴木一郎", Some("編"))
            ]
        );
        // The names on its other side share the role.
        for written in [
            "菊池 たけし/F.E.A.R./原案",
            "原案/菊池 たけし/F.E.A.R.",
            "菊池 たけし/F.E.A.R. 原案",
        ] {
            assert_eq!(
                people(&list(&[written])),
                [
                    person("菊池 たけし", Some("原案")),
                    person("F.E.A.R.", Some("原案"))
                ]
            );
        }
        // It may stand between two roles, before a bracketed one, or before the others left out.
        assert_eq!(
            people(&list(&[
                "クイープ 訳／監修",
                "五味太郎 作/絵",
                "MATOI PUBLISHING編/著",
                "井上靖/〔著〕",
                "山田太郎/他",
                "佐藤花子/監修 他"
            ])),
            [
                person("クイープ", Some("訳・監修")),
                person("五味太郎", Some("作・絵")),
                person("MATOI PUBLISHING", Some("編")),
                person("井上靖", None),
                person("山田太郎", None),
                person("佐藤花子", Some("監修"))
            ]
        );
        assert_eq!(people(&list(&["./著"])), []);
        // Without it the name may end in a long vowel written as a hyphen.
        assert_eq!(
            people(&list(&["ジェフ・キニ-/著"])),
            [person("ジェフ・キニー", None)]
        );
    }

    #[test]
    fn takes_off_a_role_it_does_not_store() {
        assert_eq!(
            people(&list(&[
                "山田太郎 (その他)",
                "鈴木一郎(監修, 読み手)",
                "あき/キャラクター原案",
                "田中次郎/カバー・口絵・イラスト",
                "F.E.A.R. ゲームデザイン",
                "長沢 智治(監訳)(その他)",
                "原作 : 日本一ソフトウェア(Other Contributor)"
            ])),
            [
                person("山田太郎", None),
                person("鈴木一郎", Some("監修")),
                person("あき", None),
                person("田中次郎", Some("イラスト")),
                person("F.E.A.R.", None),
                person("長沢 智治", Some("監訳")),
                person("日本一ソフトウェア", Some("原作"))
            ]
        );
    }

    #[test]
    fn takes_one_role_off_a_name() {
        // What is left may itself end in a role word, which belongs to the name.
        for written in ["佐々木 文(著)", "佐々木 文 著"] {
            assert_eq!(people(&list(&[written])), [person("佐々木 文", None)]);
        }
    }

    #[test]
    fn a_given_name_spelled_like_a_role_stays_in_the_name() {
        assert_eq!(
            people(&list(&["水原 文", "石橋 絵(イラスト)", "林 文 訳"])),
            [
                person("水原 文", None),
                person("石橋 絵", Some("イラスト")),
                person("林 文", Some("訳"))
            ]
        );
        assert_eq!(
            people(&list(&[
                "谷川俊太郎 文",
                "林 明子 絵",
                "tupera tupera 絵",
                "ゆう 文"
            ])),
            [
                person("谷川俊太郎", Some("文")),
                person("林 明子", Some("絵")),
                person("tupera tupera", Some("絵")),
                person("ゆう", Some("文"))
            ]
        );
    }

    #[test]
    fn the_others_a_list_leaves_out_are_no_author() {
        for others in ["ほか", "他", "その他", "[ほか]", "〔ほか〕", "(他)"] {
            assert_eq!(
                people(&list(&["山田太郎", others])),
                [person("山田太郎", None)]
            );
            assert_eq!(
                people(&list(&[&format!("山田太郎(訳) {others}")])),
                [person("山田太郎", Some("訳"))]
            );
        }
        for others in ["ほか", "他", "[ほか]", "〔ほか〕", "[ほか] "] {
            assert_eq!(
                people(&list(&[&format!("西宮市大谷記念美術館／{others}編集")])),
                [person("西宮市大谷記念美術館", Some("編"))]
            );
        }
    }

    #[test]
    fn a_person_listed_again_keeps_every_role() {
        assert_eq!(
            people(&list(&[
                "岡和田 晃(監修)",
                "見田 航介",
                "岡和田晃(翻訳)",
                "見田 航介(訳・解説)",
                "岡和田 晃(監修)",
                "見田 航介(著)"
            ])),
            [
                person("岡和田 晃", Some("監修・訳")),
                person("見田 航介", Some("訳・解説"))
            ]
        );
        let statement = "山口能迪 監訳,山口能迪, 成田昇司 訳";
        let translators = [
            person("山口 能迪", Some("監訳・訳")),
            person("成田 昇司", Some("訳")),
        ];
        assert_eq!(
            record_people(&list(&["山口, 能迪", "成田, 昇司"]), Some(statement)),
            translators
        );
        // A second mention leaves the names spelled otherwise as many as the catalogue's.
        assert_eq!(
            record_people(&list(&["山口, 能迪", "成田, 昇治"]), Some(statement)),
            [
                person("山口 能迪", Some("監訳・訳")),
                person("成田 昇治", Some("訳"))
            ]
        );
    }

    #[test]
    fn keeps_names_that_only_end_like_a_role() {
        assert_eq!(people(&list(&["山田 健作"])), [person("山田 健作", None)]);
        assert_eq!(people(&list(&["角訳"])), [person("角訳", None)]);
        assert_eq!(
            people(&list(&["Jane Editor"])),
            [person("Jane Editor", None)]
        );
        assert_eq!(people(&list(&["佐藤理絵"])), [person("佐藤理絵", None)]);
        assert_eq!(people(&list(&["浅井 音楽"])), [person("浅井 音楽", None)]);
        assert_eq!(
            people(&list(&["岩波書店辞典編集部"])),
            [person("岩波書店辞典編集部", None)]
        );
        assert_eq!(
            people(&list(&["坊っちゃん (上)"])),
            [person("坊っちゃん (上)", None)]
        );
    }

    #[test]
    fn a_name_of_only_dots_or_hyphens_names_nobody() {
        assert_eq!(
            people(&list(&[
                "．",
                "-",
                ".(編集)",
                ". .",
                "スクウェア・エニックス(編集)"
            ])),
            [person("スクウェア・エニックス", Some("編"))]
        );
        assert_eq!(
            people(&list(&["堀井雄二 & .", "F.E.A.R.", "・"])),
            [
                person("堀井雄二", None),
                person("F.E.A.R.", None),
                person("・", None)
            ]
        );
        assert_eq!(record_people(&list(&["."]), Some(". 著")), []);
        // The role written after the dot still ends the names before it.
        assert_eq!(
            statement_people("堀井雄二, . 著,島田浩二 訳"),
            [person("堀井雄二", None), person("島田浩二", Some("訳"))]
        );
    }

    #[test]
    fn splits_names_written_together_only_when_each_is_a_name() {
        assert_eq!(
            people(&list(&["菊池 たけし/F.E.A.R."])),
            [person("菊池 たけし", None), person("F.E.A.R.", None)]
        );
        assert_eq!(
            people(&list(&["元宮秀介＆ワンナップ"])),
            [person("元宮秀介", None), person("ワンナップ", None)]
        );
        assert_eq!(
            people(&list(&["北沢慶/グループSNE"])),
            [person("北沢慶", None), person("グループSNE", None)]
        );
        // The second name may end in a role word, or the role may follow it for both.
        assert_eq!(
            people(&list(&["鈴木銀一郎/翔企画"])),
            [person("鈴木銀一郎", None), person("翔企画", None)]
        );
        assert_eq!(
            people(&list(&["安田均/グループSNE監修"])),
            [
                person("安田均", Some("監修")),
                person("グループSNE", Some("監修"))
            ]
        );
        assert_eq!(
            people(&list(&["Simon & Schuster"])),
            [person("Simon & Schuster", None)]
        );
        assert_eq!(people(&list(&["AT&T Press"])), [person("AT&T Press", None)]);
        assert_eq!(
            people(&list(&["Mark Richards & Neal Ford"])),
            [person("Mark Richards", None), person("Neal Ford", None)]
        );
    }

    #[test]
    fn a_mark_inside_brackets_separates_nothing() {
        for written in [
            "「スピン/spin」編集部",
            "『A&B』制作委員会",
            "「朝、昼、夜」編集部",
            "渡辺恒彦(ヒーロー文庫/イマジカインフォス)",
        ] {
            assert_eq!(people(&list(&[written])), [person(written, None)]);
        }
        assert_eq!(
            people(&list(&["「スピン/spin」編集部/山田太郎"])),
            [
                person("「スピン/spin」編集部", None),
                person("山田太郎", None)
            ]
        );
    }

    #[test]
    fn splits_names_listed_with_a_comma() {
        assert_eq!(
            people(&list(&["朱鷺田 祐介、岡和田 晃"])),
            [person("朱鷺田 祐介", None), person("岡和田 晃", None)]
        );
        // A role written once is every name's, and a role written with each is its own.
        assert_eq!(
            people(&list(&[
                "猪股 健太郎、河合 宜文 (監訳)(Other Contributor)",
                "ドゥ・カンドル(著)、加茂儀一(訳)",
                "坂本 雅之、小川 涼/アーカム・メンバーズ(翻訳)"
            ])),
            [
                person("猪股 健太郎", Some("監訳")),
                person("河合 宜文", Some("監訳")),
                person("ドゥ・カンドル", None),
                person("加茂儀一", Some("訳")),
                person("坂本 雅之", Some("訳")),
                person("小川 涼", Some("訳")),
                person("アーカム・メンバーズ", Some("訳"))
            ]
        );
        for written in ["山田太郎、鈴木一郎、他", "山田太郎、鈴木一郎ほか"] {
            assert_eq!(
                people(&list(&[written])),
                [person("山田太郎", None), person("鈴木一郎", None)]
            );
        }
        assert_eq!(
            people(&list(&["リチャード・ドーキンス、水原 文"])),
            [
                person("リチャード・ドーキンス", None),
                person("水原 文", None)
            ]
        );
        // Each says what the others beside it did not.
        for written in [
            "長沢 智治(監訳)(その他)、角 征典",
            "長沢 智治(監訳)、角 征典 (Other Contributor)、ほか",
        ] {
            assert_eq!(
                people(&list(&[written])),
                [person("長沢 智治", Some("監訳")), person("角 征典", None)]
            );
        }
    }

    #[test]
    fn listed_names_share_the_role_written_before_or_after_them() {
        assert_eq!(
            people(&list(&["監修：今泉忠明、山田太郎"])),
            [
                person("今泉忠明", Some("監修")),
                person("山田太郎", Some("監修"))
            ]
        );
        assert_eq!(
            people(&list(&["角 征典、島田 浩二 (翻訳)、ほか"])),
            [
                person("角 征典", Some("訳")),
                person("島田 浩二", Some("訳"))
            ]
        );
        // A role written with each name is its own, wherever it stands.
        assert_eq!(
            people(&list(&["原作：大場つぐみ、小畑健（作画）"])),
            [
                person("大場つぐみ", Some("原作")),
                person("小畑健", Some("作画"))
            ]
        );
    }

    #[test]
    fn a_comma_inside_one_name_does_not_split_it() {
        for written in ["藤岡弘、", "藤岡弘、 著", "藤岡弘、(著)"] {
            assert_eq!(people(&list(&[written])), [person("藤岡弘、", None)]);
        }
        assert_eq!(
            people(&list(&["クヌース、D.E."])),
            [person("クヌース、D.E.", None)]
        );
        // Such names may stand in a list.
        assert_eq!(
            people(&list(&["グレアム、R.L.、クヌース、D.E. (著)"])),
            [
                person("グレアム、R.L.", None),
                person("クヌース、D.E.", None)
            ]
        );
        for written in ["西村 京太郎、藤岡弘、", "西村 京太郎(著)、藤岡弘、(著)"]
        {
            assert_eq!(
                people(&list(&[written])),
                [person("西村 京太郎", None), person("藤岡弘、", None)]
            );
        }
        // A given name spelled out may as well be a person of one name, and more initials a group.
        assert_eq!(
            people(&list(&["クヌース、ドナルド", "アトリエサード、F.E.A.R."])),
            [
                person("クヌース", None),
                person("ドナルド", None),
                person("アトリエサード", None),
                person("F.E.A.R.", None)
            ]
        );
    }

    #[test]
    fn compares_spellings_of_the_same_name() {
        assert_eq!(name_key("角 征典"), name_key("角征典"));
        assert_eq!(
            name_key("トレバ-・フォシェ"),
            name_key("トレバー・フォシェ")
        );
        assert_eq!(
            name_key("トレバー フォシェ"),
            name_key("トレバー・フォシェ")
        );
        assert_eq!(name_key("Robert C.Martin"), name_key("Robert C Martin"));
        assert_eq!(
            name_key("オライリー・ジャパン"),
            name_key("オライリージャパン")
        );
        assert_eq!(name_key("藤岡弘、"), name_key("藤岡弘"));
        assert_ne!(name_key("角 征典"), name_key("角谷 信太郎"));
        assert_eq!(
            author_keys(&list(&["角 征典", "島田 浩二（翻訳）"])),
            author_keys(&list(&["島田浩二", "角征典"]))
        );
    }

    #[test]
    fn writes_catalogue_names_in_display_order() {
        assert_eq!(catalogue_name("Boswell, Dustin"), "Dustin Boswell");
        assert_eq!(catalogue_name("Richards, Mark (W. Mark)"), "Mark Richards");
        assert_eq!(catalogue_name("Martin, Robert C"), "Robert C Martin");
        assert_eq!(catalogue_name("角, 征典"), "角 征典");
        assert_eq!(catalogue_name("藤本, ひとみ, 1951-"), "藤本 ひとみ");
        assert_eq!(catalogue_name("橋爪, 大三郎, 1948-"), "橋爪 大三郎");
        assert_eq!(
            catalogue_name("ポランニー, マイケル, 1891-1976"),
            "マイケル・ポランニー"
        );
        assert_eq!(catalogue_name("岩波書店辞典編集部"), "岩波書店辞典編集部");
        assert_eq!(
            catalogue_name("Polanyi, Michael, 1891-1976"),
            "Michael Polanyi"
        );
        assert_eq!(catalogue_name("Smith, John, 3rd"), "John Smith 3rd");
        assert_eq!(catalogue_name("Smith, John, ?"), "John Smith ?");
        assert_eq!(catalogue_name("山田, Taro"), "山田 Taro");
        assert_eq!(catalogue_name("スミス, 太郎"), "スミス 太郎");
    }

    #[test]
    fn reads_roles_from_a_responsibility_statement() {
        assert_eq!(
            statement_people("Mark Richards, Neal Ford 著,島田浩二 訳"),
            [
                person("Mark Richards", None),
                person("Neal Ford", None),
                person("島田浩二", Some("訳"))
            ]
        );
        assert_eq!(
            statement_people("Robert C. Martin著 ; 角征典訳"),
            [
                person("Robert C. Martin", None),
                person("角征典", Some("訳"))
            ]
        );
        assert_eq!(
            record_people(
                &list(&["中川, 李枝子", "山脇, 百合子"]),
                Some("中川李枝子 作、山脇百合子 絵")
            ),
            [
                person("中川 李枝子", Some("作")),
                person("山脇 百合子", Some("絵"))
            ]
        );
        // A space may also stand between the family and the given name.
        for written in ["島田 浩二（翻訳）", "島田 浩二訳"] {
            assert_eq!(statement_people(written), [person("島田 浩二", Some("訳"))]);
        }
        assert_eq!(statement_people("村川 行弘"), [person("村川 行弘", None)]);
    }

    #[test]
    fn a_role_word_the_table_lacks_still_ends_its_group() {
        assert_eq!(
            statement_people(
                "ダリウシュ・ヴォイチク 著代表,ジェームズ・チェシャー, オリバー・ウベルティ 地図・グラフィックス,花田知恵 訳"
            ),
            [
                person("ダリウシュ・ヴォイチク", None),
                person("ジェームズ・チェシャー", None),
                person("オリバー・ウベルティ", None),
                person("花田知恵", Some("訳"))
            ]
        );
        assert_eq!(
            statement_people(
                "ジュリア・マレルバ, フェーベ・シッラーニ 絵と文,中島知子, 赤塚きょう子 訳"
            ),
            [
                person("ジュリア・マレルバ", Some("絵・文")),
                person("フェーベ・シッラーニ", Some("絵・文")),
                person("中島知子", Some("訳")),
                person("赤塚きょう子", Some("訳"))
            ]
        );
        assert_eq!(
            statement_people("デイヴィッド・ダフ ぶん,マリアンナ・コッポ え,穂村弘 やく"),
            [
                person("デイヴィッド・ダフ", Some("文")),
                person("マリアンナ・コッポ", Some("絵")),
                person("穂村弘", Some("訳"))
            ]
        );
    }

    #[test]
    fn reads_a_role_whose_words_the_catalogue_joins_or_brackets() {
        assert_eq!(
            statement_people("豊田直之 著(文・写真),あいすくりんs 企画協力"),
            [
                person("豊田直之", Some("文・写真")),
                person("あいすくりんs", Some("協力"))
            ]
        );
        assert_eq!(
            statement_people("角征典 日本語版解説,岡和田晃 日本語版編集代表"),
            [
                person("角征典", Some("解説")),
                person("岡和田晃", Some("編"))
            ]
        );
        // `著作` is authorship, not the role `作`.
        assert_eq!(
            statement_people("サンリオ 監修・著作"),
            [person("サンリオ", Some("監修"))]
        );
        assert_eq!(
            statement_people("藤岡弘、 著,田形千紘 [撮影]"),
            [person("藤岡弘、", None), person("田形千紘", None)]
        );
    }

    #[test]
    fn a_name_the_catalogue_supplies_loses_its_brackets() {
        assert_eq!(
            statement_people("藤嶌果歩 著,[菊地泰久] [撮影],[角征典] 訳"),
            [
                person("藤嶌果歩", None),
                person("菊地泰久", None),
                person("角征典", Some("訳"))
            ]
        );
    }

    #[test]
    fn others_left_out_of_a_statement_are_not_part_of_the_name() {
        assert_eq!(
            record_people(&[], Some("庄司勝哉 [ほか] 著")),
            [person("庄司勝哉", None)]
        );
        assert_eq!(
            record_people(&[], Some("庄司勝哉, [ほか] 編集委員")),
            [person("庄司勝哉", Some("編"))]
        );
        let creators = list(&[
            "村山, 澄江",
            "土屋, 裕昭, 1973-",
            "佐藤, 敦規, 1964-",
            "川内, 潤, 1980-",
        ]);
        assert_eq!(
            record_people(&creators, Some("村山澄江 [ほか] 監修")),
            [
                person("村山 澄江", Some("監修")),
                person("土屋 裕昭", None),
                person("佐藤 敦規", None),
                person("川内 潤", None)
            ]
        );
    }

    #[test]
    fn gives_catalogue_names_the_roles_of_the_statement() {
        let creators = list(&["Richards, Mark (W. Mark)", "Ford, Neal", "島田, 浩二"]);
        assert_eq!(
            record_people(&creators, Some("Mark Richards, Neal Ford 著,島田浩二 訳")),
            [
                person("Mark Richards", None),
                person("Neal Ford", None),
                person("島田 浩二", Some("訳"))
            ]
        );
        let creators = list(&["Boswell, Dustin", "Foucher, Trevor", "角, 征典"]);
        assert_eq!(
            record_people(
                &creators,
                Some("ダスティン・ボズウェル, トレバー・フォシェ 著,角征典 訳")
            ),
            [
                person("Dustin Boswell", None),
                person("Trevor Foucher", None),
                person("角 征典", Some("訳"))
            ]
        );
        let creators = list(&["菊池, たけし, 1968-"]);
        assert_eq!(
            record_people(
                &creators,
                Some("菊池たけし, ファーイースト・アミューズメント・リサーチ 著")
            ),
            [
                person("菊池 たけし", None),
                person("ファーイースト・アミューズメント・リサーチ", None)
            ]
        );
        assert_eq!(
            record_people(&list(&["橋爪, 大三郎, 1948-"]), None),
            [person("橋爪 大三郎", None)]
        );
        assert_eq!(
            record_people(
                &list(&["島田, 浩二", "Ford, Neal"]),
                Some("Neal Ford 編,島田浩二 訳")
            ),
            [
                person("島田 浩二", Some("訳")),
                person("Neal Ford", Some("編"))
            ]
        );
    }
}
