//! What a store page states of a book, as the extension reads it: its title and edition, and the
//! people it names.

use crate::edition::{ADDED, edition_label, edition_parts, same_statement, title_parts};
use crate::people::{Roles, credited, entry, from_listing};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use tsify::{Ts, Tsify};
use unicode_normalization::UnicodeNormalization;
use wasm_bindgen::prelude::{JsError, wasm_bindgen};

/// The title and display label after reconciling the page's independent edition statements.
#[derive(Serialize, Tsify)]
pub struct PageEdition {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A name as a page writes it, and the words the page sets beside it for what the person did.
#[derive(Deserialize, Tsify)]
pub struct PageCredit {
    pub name: String,
    #[serde(default)]
    #[tsify(optional)]
    pub role: Option<String>,
    /// Whether the page turns names around, as `Thomas,David` or `雅章, 村上`.
    #[serde(default)]
    #[tsify(optional)]
    pub inverted: bool,
}

/// [`page_authors`] for a runtime.
///
/// # Errors
/// Throws when a value is no `PageCredit`.
#[wasm_bindgen(js_name = pageAuthors)]
pub fn page_authors_request(credits: Vec<Ts<PageCredit>>) -> Result<Vec<String>, JsError> {
    let credits = credits
        .iter()
        .map(Ts::to_rust)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(page_authors(&credits))
}

/// The author entries of a product: one for each person a page names, carrying the role in the
/// stored words.
#[must_use]
pub fn page_authors(credits: &[PageCredit]) -> Vec<String> {
    let entries = credits.iter().map(|credit| {
        let name = if credit.inverted {
            Cow::Owned(from_listing(&credit.name))
        } else {
            Cow::Borrowed(credit.name.as_str())
        };
        (name, credit.role.as_deref().and_then(Roles::stated))
    });
    credited(entries).iter().map(entry).collect()
}

fn agrees(left: &str, right: &str) -> bool {
    let key = |s: &str| s.nfkc().flat_map(char::to_lowercase).collect::<String>();
    left == right || same_statement(&key(left), &key(right))
}

/// [`page_edition`] for a runtime.
///
/// # Errors
/// Throws when the result cannot be passed back to JavaScript.
#[wasm_bindgen(js_name = pageEdition)]
pub fn page_edition_request(
    title: &str,
    statements: Vec<String>,
    material: Vec<String>,
) -> Result<Option<Ts<PageEdition>>, JsError> {
    Ok(page_edition(title, &statements, material)
        .map(|edition| edition.into_ts())
        .transpose()?)
}

/// The page's heading, or none if its title or structured data names conflicting editions.
/// Statements come first so an explicit bookEdition keeps its spelling. Only the edition
/// words leave the title. Material is supplied as the names of the works, not the blurb.
#[must_use]
pub fn page_edition(
    title: &str,
    statements: &[String],
    material: Vec<String>,
) -> Option<PageEdition> {
    let mut statement: Option<&str> = None;
    let mut added = String::new();
    for value in statements {
        let (name, extra) = edition_parts(value);
        if let Some(name) = name
            && !agrees(statement.get_or_insert(name), name)
        {
            return None;
        }
        for work in extra.split_whitespace() {
            include(&mut added, work);
        }
    }
    let mut heading = String::with_capacity(title.len());
    for word in title.split_whitespace() {
        let start = heading.len();
        for (text, label) in title_parts(word) {
            if let Some(name) = label {
                if !agrees(statement.get_or_insert(name), name) {
                    return None;
                }
            } else {
                if start != 0 && start == heading.len() {
                    heading.push(' ');
                }
                heading.push_str(text);
            }
        }
    }
    if heading.is_empty() {
        return None;
    }
    for mut work in material {
        work.push_str(ADDED);
        include(&mut added, &work);
    }
    Some(PageEdition {
        title: heading,
        label: edition_label(statement, &added),
    })
}

fn include(added: &mut String, work: &str) {
    if !added.split_whitespace().any(|s| s == work) {
        if !added.is_empty() {
            added.push(' ');
        }
        added.push_str(work);
    }
}
