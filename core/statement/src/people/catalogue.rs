//! The people a record of the National Diet Library's search names: its catalogue headings, and the
//! roles its responsibility statement gives them. The search also passes on the records of other
//! catalogues, which write some marks otherwise.

use super::credit::{Credit, bracketed, completes, marked, share_roles};
use super::inverted::from_catalogue;
use super::listing::{listed, without_others};
use super::roles::{Roles, is_brief, role_of};
use super::{Known, Person, add, name_key, unkeyed};
use crate::text::{is_japanese, is_katakana, tidy};

/// Whether the last word of an entry says what `name` did rather than ending the name: it is made
/// of role words, or it is another Japanese word that does not carry a role of its own, as `浩二` of
/// `島田 浩二(翻訳)` does, or follow a family name, as `行弘` of `村川 行弘` does.
fn is_role(words: &str, name: &str) -> bool {
    words.chars().any(is_japanese)
        && !words
            .chars()
            .any(|character| character.is_ascii_alphabetic())
        && (role_of(words).is_some() || !is_brief(name) && bracketed(words).is_none())
}

/// Splits the roles off an entry of a responsibility statement. The catalogue writes the role after
/// the last name of its group and a space, in the words of the book, as `著`, `やく` or
/// `地図・グラフィックス`. A Japanese word there is a role even when the vocabulary lacks it; such
/// a role is not stored, so the group counts as writing the book. Older records write the role
/// straight after a Latin name, as in `Robert C. Martin著`. A role may also be listed by itself
/// behind the names, as in `前田宜延, 山口知彦, 執筆`.
fn stated(entry: &str) -> Credit<'_> {
    let entry = without_others(entry);
    let (name, words) = entry.rsplit_once(' ').unwrap_or(("", entry));
    if is_role(words, name) {
        Credit::labelled(name, &Roles::worded(words))
    } else {
        Credit::read(entry)
    }
}

/// The name without the brackets that mark what the catalogue found out itself, not stated in the
/// book, as in `[田形千紘] [撮影]` or `[夏目]漱石`. They may enclose several names, or one and its
/// role, as in `[紫式部原著]`, so the name need not have both.
fn unmarked(name: &str) -> String {
    name.replace(['[', ']'], "")
}

/// A field of a record in the stored spelling, with one mark for the slashes catalogues write, as
/// in `山口‖仲美` or `紀野恵∥文`.
fn field(text: &str) -> String {
    tidy(text).replace(['‖', '∥'], "/")
}

/// The people a responsibility statement names with their roles, such as
/// `Mark Richards, Neal Ford 著,島田浩二 訳`. A name without a role takes the role written after
/// the names it is listed with, even when the entry that carries the role names nobody.
fn statement_people(statement: &str) -> Vec<Known> {
    let statement = field(statement);
    let mut credits: Vec<Credit<'_>> = statement
        .split([',', ';'])
        .flat_map(listed)
        .filter(|entry| !entry.is_empty())
        .map(stated)
        .collect();
    share_roles(&mut credits);
    let mut result = Vec::with_capacity(credits.len());
    for credit in credits {
        let name = unmarked(credit.name);
        add(&mut result, &name, &credit.roles().unwrap_or_default());
    }
    result
}

/// Splits the roles other catalogues write behind a heading off it, as in `鎌田定雄/著`. A slash may
/// also part the names of one person, as in `幸田/文`.
fn headed(heading: &str) -> (&str, Roles) {
    match heading.split_once('/') {
        Some((family, given)) if completes(family, given) => (heading, Roles::default()),
        _ => marked(heading),
    }
}

/// Whether a name is in the letters of a foreign one: in Latin letters, as a catalogue heads it, or
/// in katakana, as the book prints it.
fn foreign(known: &Known) -> bool {
    let native =
        |character: char| is_japanese(character) && !is_katakana(character) && character != '・';
    !known.person.name.contains(native)
}

/// Gives headings the roles of as many people the statement names in another spelling, in order,
/// and returns the people when there is no heading they could be. When they differ in number, the
/// record does not tell who is who: the headings stay without a role and the people are left out.
fn paired(headings: Vec<&mut Known>, stated: Vec<Known>) -> Vec<Known> {
    if headings.is_empty() {
        return stated;
    }
    if headings.len() == stated.len() {
        for (heading, named) in headings.into_iter().zip(stated) {
            heading.person.role = named.person.role;
        }
    }
    Vec::new()
}

/// The authors of a record: the names of its headings in display order, each with the role the
/// responsibility statement gives the same person, then the people only the statement names. A name
/// matches a heading by its key. The rest are paired by position when they are as many, and else
/// the names in foreign letters apart from the others: a book prints `Nancy G.Leveson` for the
/// heading `Leveson, Nancy`, and a translator without a heading cannot be her.
#[must_use]
pub fn record_people(creators: &[String], statement: Option<&str>) -> Vec<Person> {
    let mut stated = statement.map(statement_people).unwrap_or_default();
    let mut people: Vec<Known> = Vec::with_capacity(creators.len());
    for creator in creators {
        let heading = field(creator);
        let (name, roles) = headed(&heading);
        let name = from_catalogue(&unmarked(name), |name| {
            let key = name_key(name);
            stated.iter().any(|named| named.key == key)
        });
        add(&mut people, &name, &roles);
    }
    let mut headings = Vec::new();
    for heading in &mut people {
        match stated.iter().position(|named| named.key == heading.key) {
            Some(at) => heading.person.role = stated.remove(at).person.role,
            None => headings.push(heading),
        }
    }
    let more = if headings.is_empty() || headings.len() == stated.len() {
        paired(headings, stated)
    } else {
        let (foreigners, others) = headings.into_iter().partition(|heading| foreign(heading));
        let (transcribed, stated) = stated.into_iter().partition(foreign);
        let mut more = paired(foreigners, transcribed);
        more.extend(paired(others, stated));
        more
    };
    people.extend(more);
    unkeyed(people)
}
