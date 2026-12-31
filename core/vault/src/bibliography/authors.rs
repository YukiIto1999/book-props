//! The people a stored author list names, and the keys that compare them.

use super::stated_role;
use crate::model::AuthorRole;
use book_props_statement::{Person, Roles, name_key, people, supporting};

/// The people a stored author list names in the stored spelling, with the roles kept beside the
/// list and those written into its entries, as in a note filled in by hand.
pub(crate) fn credited(authors: &[String], kept: &[AuthorRole]) -> Vec<Person> {
    book_props_statement::credited(
        authors
            .iter()
            .map(|name| (name, stated_role(kept, name).map(Roles::kept))),
    )
}

/// The comparison key of each writer a stored author list names, sorted. People whose role only
/// names help, such as `協力`, are left out: they do not tell who wrote a book.
pub(crate) fn writer_keys(authors: &[String], kept: &[AuthorRole]) -> Vec<String> {
    let mut keys: Vec<String> = credited(authors, kept)
        .iter()
        .filter(|person| !person.role.as_deref().is_some_and(supporting))
        .map(|person| name_key(&person.name))
        .collect();
    keys.sort_unstable();
    keys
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

#[cfg(test)]
mod tests {
    use super::author_keys;

    #[test]
    fn neither_the_order_nor_the_spacing_nor_the_roles_tell_two_author_lists_apart() {
        let keys = |entries: [&str; 2]| author_keys(&entries.map(str::to_owned));
        assert_eq!(
            keys(["角 征典", "島田 浩二（翻訳）"]),
            keys(["島田浩二", "角征典"])
        );
    }
}
