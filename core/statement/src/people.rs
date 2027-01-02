//! The people a book names: each name in its stored spelling, the roles the person played, and the
//! key that compares two spellings of a name. A store, a catalogue, and a saved book may write
//! several names and their roles into one entry; each is read here the same way.

mod catalogue;
mod credit;
mod inverted;
mod listing;
mod roles;

use serde::{Deserialize, Serialize};

use crate::forms::current_form;
use crate::text::{comparable, tidy};
pub use catalogue::record_people;
use credit::{Credit, ends_in_given_name, share_roles};
pub(crate) use inverted::from_listing;
pub use inverted::is_lifetime;
use listing::{combined, listed, slashed};
pub(crate) use roles::Roles;
pub use roles::{supporting, writing};

/// A person named on a book, and the role they played when it is not plain authorship.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// A person a list has named, with the key that finds them when it names them again.
struct Known {
    key: String,
    person: Person,
}

/// The people of a list that is read to its end.
fn unkeyed(list: Vec<Known>) -> Vec<Person> {
    list.into_iter().map(|known| known.person).collect()
}

/// Adds the people one author entry names in the stored spelling: names written together split, and
/// the roles written with a name kept apart from it.
fn add_entry(list: &mut Vec<Known>, entry: &str, beside: Option<&Roles>) {
    let tidied = tidy(entry);
    if beside.is_none()
        && let Some(line) = slashed(&tidied)
    {
        for (entry, beside) in line {
            add_entry(list, entry, beside.as_ref());
        }
        return;
    }
    let mut entries: Vec<&str> = listed(&tidied).collect();
    let last = beside.and_then(|roles| Some(Credit::labelled(entries.pop()?, roles)));
    let mut credits: Vec<Credit<'_>> = entries.into_iter().map(Credit::read).chain(last).collect();
    share_roles(&mut credits);
    for credit in credits {
        let names = combined(credit.name);
        let shared = credit.roles().unwrap_or_default();
        if let [name] = names.as_slice() {
            add(list, name, &shared);
            continue;
        }
        for credit in names.into_iter().map(Credit::read) {
            let name = credit.name;
            add(list, name, credit.roles().as_ref().unwrap_or(&shared));
        }
    }
}

/// The people a list of author entries names, in order and without repeats.
#[must_use]
pub fn people(entries: &[String]) -> Vec<Person> {
    credited(entries.iter().map(|entry| (entry, None)))
}

/// The people a stored author list names, each entry with the role the list keeps beside it. A list
/// filled in by hand may also carry a role in an entry, as `角征典 訳`. A last word that may be a given
/// name is one there, as in `八重樫 文`: a stored list has the role `文` beside the name.
pub fn stored_people<'a>(
    entries: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
) -> Vec<Person> {
    credited(entries.into_iter().map(|(entry, role)| {
        let whole = || ends_in_given_name(entry).then(Roles::default);
        (entry, role.map(Roles::kept).or_else(whole))
    }))
}

/// The people a list of author entries names, in order and without repeats, each entry with the
/// roles written beside it. Those are read as ones written after its last name.
pub(crate) fn credited(
    entries: impl IntoIterator<Item = (impl AsRef<str>, Option<Roles>)>,
) -> Vec<Person> {
    let mut list = Vec::new();
    for (entry, beside) in entries {
        add_entry(&mut list, entry.as_ref(), beside.as_ref());
    }
    unkeyed(list)
}

/// Whether an entry names nobody: it is empty, or a store wrote only dots, hyphens or dashes in the
/// author field.
fn nameless(name: &str) -> bool {
    name.chars().all(|character| {
        matches!(
            character,
            '.' | '-' | 'ー' | ' ' | '\u{2010}'..='\u{2015}' | '\u{2212}'
        )
    })
}

/// Adds a person unless the entry names nobody. A person the list already names gains the roles it
/// lacks, as a supervisor listed again among the translators.
fn add(list: &mut Vec<Known>, name: &str, roles: &Roles) {
    // Without its role a name may end in a long vowel written as a hyphen, as in `キニ-/著`.
    let name = tidy(name);
    if nameless(&name) {
        return;
    }
    let key = name_key(&name);
    match list.iter_mut().find(|known| known.key == key) {
        Some(Known { person, .. }) => {
            let mut all = person.role.as_deref().map(Roles::kept).unwrap_or_default();
            all.join(roles);
            person.role = all.stored();
        }
        None => list.push(Known {
            key,
            person: Person {
                name,
                role: roles.stored(),
            },
        }),
    }
}

/// The key that compares two spellings of a name or publisher: width, case, spaces, `・`, `、`, and
/// dots do not tell them apart, nor do a hyphen written for a long vowel, or the other way round,
/// and the old form of a character, as in `髙橋`.
#[must_use]
pub fn name_key(text: &str) -> String {
    comparable(&tidy(text))
        .filter(|character| !matches!(character, ' ' | '・' | '･' | '、' | '.'))
        .map(current_form)
        .collect()
}

/// An author entry carrying its role, as a product passes it on: `島田 浩二 (訳)`. A name without a
/// role that would itself read as a name and a role is marked as the author's: `佐々木 文 (著)`.
#[must_use]
pub fn entry(person: &Person) -> String {
    let role = match &person.role {
        Some(role) => role.as_str(),
        None if Credit::read(&person.name).has_roles() => "著",
        None => return person.name.clone(),
    };
    format!("{} ({role})", person.name)
}
