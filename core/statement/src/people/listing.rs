//! The names one entry writes together: listed with `、`, on one line with the role of each, or joined
//! with `/` or `&`.

use super::roles::{Roles, only_roles, role_apart, role_before};
use crate::text::{is_japanese, is_katakana, separations};

/// The ways a list says that it leaves out others.
const OTHERS: [&str; 11] = [
    "[ほか]",
    "〔ほか〕",
    "(ほか)",
    "[他]",
    "(他)",
    "その他",
    "ほか",
    "他",
    "[et al.]",
    "et al.",
    "et al",
];

/// The names without the others a list leaves out, written after them as in `山田太郎ほか`,
/// `山田太郎、他` or `山田太郎 [ほか]`, and without the mark a role left behind.
pub(super) fn without_others(names: &str) -> &str {
    let mut names = names.trim_start().trim_end_matches([' ', ',', '/']);
    while let Some(rest) = OTHERS.iter().find_map(|others| names.strip_suffix(others)) {
        names = rest.trim_end_matches([' ', '、', ',', '/']);
    }
    names
}

/// An entry without the brackets around the whole of it, which mark what the book itself does not
/// state, as in `〔文化社/翻訳協力〕`. Ones around a part belong to the name, as in `エミヤ〔オルタ〕`.
pub(super) fn uncovered(text: &str) -> &str {
    text.strip_prefix('〔')
        .and_then(|text| text.strip_suffix('〕'))
        .filter(|text| !text.contains(['〔', '〕']))
        .unwrap_or(text)
}

const COMPANY: [&str; 13] = [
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

/// What the names of groups that hold an `&` end in, as `山田&パートナーズ` or
/// `授業力&学級づくり研究会`.
const GROUP: [&str; 13] = [
    "会",
    "団",
    "室",
    "所",
    "校",
    "社",
    "部",
    "アソシエイツ",
    "カンパニー",
    "コミュニケーションズ",
    "コンサルティング",
    "テクノロジーズ",
    "パートナーズ",
];

/// Whether `text` is the initials of given names and any roles after them, as `D.E.` or
/// `J.R.R. (著)`. More of them are a group's, as `F.E.A.R.`
fn initials(text: &str) -> bool {
    let initial =
        |character: char| character.is_ascii_alphabetic() || matches!(character, '.' | ' ');
    let end = text.find(|character| !initial(character));
    let (letters, roles) = text.split_at(end.unwrap_or(text.len()));
    let letters = || {
        letters
            .split(['.', ' '])
            .filter(|letter| !letter.is_empty())
    };
    (1..=3).contains(&letters().count())
        && letters().all(|letter| letter.len() == 1)
        && only_roles(roles)
}

/// Whether a `、` between `before` and `after` belongs to one name: the name ends with it, as in
/// `藤岡弘、(著)`, or a foreign name is written with the family name first, as in `クヌース、D.E.`.
/// The others a list leaves out are entries of their own, as in `山田太郎(監修)、ほか訳`.
fn within_name(before: &str, after: &str) -> bool {
    only_roles(after) && !OTHERS.iter().any(|others| after.starts_with(others))
        || !before.is_empty() && before.chars().all(is_katakana) && initials(after)
}

/// The entries of `text` between the marks that `part` two of them, given what stands before a mark
/// and between it and the next.
fn split(text: &str, mark: char, part: impl Fn(&str, &str) -> bool) -> impl Iterator<Item = &str> {
    let mut marks = separations(text, move |character| character == mark).peekable();
    let mut start = Some(0);
    std::iter::from_fn(move || {
        let from = start?;
        while let Some(at) = marks.next() {
            let after = at + mark.len_utf8();
            let end = marks.peek().copied().unwrap_or(text.len());
            let entry = &text[from..at];
            if part(entry, &text[after..end]) {
                start = Some(after);
                return Some(entry.trim());
            }
        }
        start = None;
        Some(text[from..].trim())
    })
}

/// The name and the words that the last slash of an entry parts, as in `今泉忠明/監修`.
fn slash(entry: &str) -> Option<(&str, &str)> {
    let entry = uncovered(entry);
    let at = separations(entry, |character| character == '/').last()?;
    Some((entry[..at].trim(), entry[at + 1..].trim()))
}

/// Whether the space between `before` and `after` parts two people of a line that writes the role
/// behind each name and a slash: a word closes the first, and `after` is not another role of theirs.
fn behind_role(before: &str, after: &str) -> bool {
    slash(before).is_some_and(|(name, words)| !words.is_empty() && !only_roles(name))
        && !only_roles(after)
}

/// The people of a line that writes the role behind each name and a slash, as in
/// `三条陸/脚本 寺田克也/クリーチャーデザイン`. A slash also joins names, as in `あおくろ/倉咲葵`, so one of
/// the roles must be known. The others are roles as well then, and stand beside their names here.
pub(super) fn slashed(text: &str) -> Option<Vec<(&str, Option<Roles>)>> {
    text.find('/')?;
    let entries: Vec<&str> = split(text, ' ', behind_role).collect();
    let known = |words: &str| role_apart(words).is_some();
    let line = entries.len() > 1
        && entries
            .iter()
            .any(|entry| slash(entry).is_some_and(|(_, words)| known(words)));
    line.then(|| {
        entries
            .into_iter()
            .map(|entry| match slash(entry) {
                Some((name, words)) if !known(words) => (name, Some(Roles::worded(words))),
                _ => (entry, None),
            })
            .collect()
    })
}

/// Whether the space between `before` and `after` parts two people of a `line` that writes the role
/// before each name, as in `漫画 アマヅミ 原作・監修 VIC Game Studios`. A role that closes the line says
/// more of the last person, as in `監修 山田太郎 訳`.
fn before_role(line: &str, before: &str, after: &str) -> bool {
    before
        .split_once(' ')
        .is_some_and(|(word, name)| role_before(word).is_some() && !only_roles(name))
        && role_before(after).is_some()
        && !line.rsplit(' ').next().is_some_and(only_roles)
}

/// The entries of a list written with `、`, as in `朱鷺田 祐介、岡和田 晃 (監修)`, or with the role
/// before each name.
pub(super) fn listed(text: &str) -> impl Iterator<Item = &str> {
    split(text, ' ', |before, after| before_role(text, before, after)).flat_map(|entry| {
        split(entry, '、', |before, after| {
            !within_name(before.trim(), after.trim())
        })
    })
}

/// Whether `text` is in Latin letters and reads as a person's or group's name rather than part of
/// one: it has at least two words, none of which names a company.
fn standalone(text: &str) -> bool {
    let text = text.trim();
    text.contains(' ')
        && !text.chars().any(is_japanese)
        && !text
            .split(' ')
            .any(|word| COMPANY.contains(&word.to_lowercase().as_str()))
}

/// Whether a `/` between `before` and `after` stands inside a name, between two abbreviations, as
/// in `I/O編集部` or `日本歯科CAD/CAM学会`. Longer words are names of their own, as in `Disney/PIXAR`.
fn abbreviated(before: &str, after: &str) -> bool {
    let end = |character: char| matches!(character, ' ' | ',' | '/') || is_japanese(character);
    let short = |word: Option<&str>| match word.unwrap_or_default().as_bytes() {
        [letter] => letter.is_ascii_alphabetic(),
        letters @ ([_, _] | [_, _, _]) => letters.iter().all(u8::is_ascii_uppercase),
        _ => false,
    };
    short(before.rsplit(end).next()) && short(after.split(end).next())
}

/// Whether an `&` between `before` and `after` stands inside a word, right between Latin letters,
/// as in `C&R研究所`.
fn within_word(before: &str, after: &str) -> bool {
    let letter = |character: char| character.is_ascii_alphabetic();
    before.ends_with(letter)
        && after.starts_with(letter)
        && !(standalone(before) && standalone(after))
}

/// Whether an `&` in `name` belongs to it: the name ends as a group's does, begins with less than
/// a full name, as in `アレン&リンダ・アンダーソン` or `ネイチャー&サイエンス`, or is in Latin letters
/// without a full name on each side, as in `Simon & Schuster`.
fn holds_ampersand(name: &str) -> bool {
    GROUP.iter().any(|word| name.ends_with(word))
        || name.split_once('&').is_some_and(|(first, _)| {
            let first = first.trim();
            initials(first) || !first.is_empty() && first.chars().all(is_katakana)
        })
        || !name.chars().any(is_japanese) && !name.split('&').all(standalone)
}

/// Splits names joined with `/` or `&`, as in `菊池 たけし/F.E.A.R.` or `元宮秀介&ワンナップ`, unless the
/// mark belongs to a name.
pub(super) fn combined(text: &str) -> Vec<&str> {
    let names: Vec<&str> = split(text, '/', |before, after| !abbreviated(before, after))
        .flat_map(|name| {
            let whole = holds_ampersand(name);
            split(name, '&', move |before, after| {
                !whole && !within_word(before, after)
            })
        })
        .collect();
    if names.iter().all(|name| !name.is_empty()) {
        names
    } else {
        vec![text]
    }
}
