use super::{edition_label, edition_parts, same_statement, title_parts};
use serde::Serialize;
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
        work.push_str(super::ADDED);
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
