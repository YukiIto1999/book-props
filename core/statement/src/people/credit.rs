//! One name of an entry and the roles written with it: in brackets, after a space or a slash,
//! straight after the name, or before it and a colon, slash or space.

use super::listing::{uncovered, without_others};
use super::roles::{Roles, is_brief, is_given_name, joined_word, role_apart, role_before, role_of};
use crate::text::{is_japanese, is_space, separations};

/// A name and the roles written before and after it: none where the entry says nothing of what the
/// person did, and empty ones where it names only roles that are not stored.
pub(super) struct Credit<'a> {
    pub(super) name: &'a str,
    before: Option<Roles>,
    after: Option<Roles>,
}

impl<'a> Credit<'a> {
    /// Splits the roles before a name off it, once the ones after it are.
    fn opened(text: &'a str, after: Option<Roles>) -> Self {
        let (name, before) =
            prefixed(text).map_or((text, None), |(name, roles)| (name, Some(roles)));
        Self {
            name: without_others(name),
            before,
            after,
        }
    }

    /// Splits the roles written with a name off it.
    pub(super) fn read(text: &'a str) -> Self {
        let text = uncovered(without_others(text));
        match closing(text, followed) {
            Some((name, roles)) => Self::opened(name, Some(roles)),
            None => Self::opened(text, None),
        }
    }

    /// A name with its roles written `beside` it. Only the ones that [`marked`] tells from the name
    /// are split off its end.
    pub(super) fn labelled(text: &'a str, beside: &Roles) -> Self {
        let (name, mut roles) = marked(uncovered(without_others(text)));
        roles.join(beside);
        Self::opened(name, Some(roles))
    }

    /// The roles of the name. Ones written after it win over ones written before it, unless they
    /// only repeat that the person is an author, as in `協力:今泉忠明 (著)`.
    pub(super) fn roles(self) -> Option<Roles> {
        match self.after {
            Some(roles) if !roles.is_empty() => Some(roles),
            after => self.before.or(after),
        }
    }

    /// Whether the entry says what the person did.
    pub(super) const fn has_roles(&self) -> bool {
        self.after.is_some() || self.before.is_some()
    }
}

/// Gives each name listed without a role the ones it shares with the names beside it: those
/// written before the first of them, as in `監修:A、B`, or after the last, as in `A、B (監修)`.
pub(super) fn share_roles(credits: &mut [Credit<'_>]) {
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

const fn opening(close: char) -> Option<char> {
    match close {
        ')' => Some('('),
        ']' => Some('['),
        '】' => Some('【'),
        '〕' => Some('〔'),
        _ => None,
    }
}

/// Splits the bracketed roles off the end, as in `Kent Beck (Author)` or
/// `島田 浩二(翻訳) (Translator)`.
pub(super) fn bracketed(text: &str) -> Option<(&str, Roles)> {
    let close = text.chars().last()?;
    let open = opening(close)?;
    let start = text.rfind(open)?;
    let last = role_apart(&text[start + open.len_utf8()..text.len() - close.len_utf8()])?;
    let name = text[..start].trim();
    (!name.is_empty()).then(|| unbracketed(name, &last))
}

/// Splits the bracketed roles before the `last` ones off a name, as in `島田 浩二(翻訳) 監修`.
fn unbracketed<'a>(name: &'a str, last: &Roles) -> (&'a str, Roles) {
    let (name, mut roles) = bracketed(name).unwrap_or((name, Roles::default()));
    roles.join(last);
    (name, roles)
}

/// Splits the roles off the end of a name that is not expected to carry any, as in `鎌田定雄/著` or
/// `村上春樹訳`. Any other word belongs to the name, as in `佐々木 文`.
pub(super) fn marked(text: &str) -> (&str, Roles) {
    closing(text, unmistakable).unwrap_or((text, Roles::default()))
}

/// Splits off the roles that cannot end a name: those in brackets, and a word such as `訳` behind
/// more than a family name. Behind one alone it may be the given name, as in `亀井編` or the heading
/// `亀井, 編`.
fn unmistakable(text: &str) -> Option<(&str, Roles)> {
    bracketed(text)
        .or_else(|| joined(text).filter(|(name, _)| !is_brief(name) && !name.ends_with(',')))
}

/// Whether `word` completes the family name written before it, as in `水原 文`. A role word that is
/// also a given name follows the full name, as in `谷川俊太郎 文`.
pub(super) fn completes(name: &str, word: &str) -> bool {
    is_brief(name) && is_given_name(word)
}

/// Whether the last word of an entry may be a given name spelled like a role, as in `佐々木 文`.
pub(super) fn ends_in_given_name(text: &str) -> bool {
    text.rsplit_once(is_space)
        .is_some_and(|(_, word)| is_given_name(word))
}

/// Splits a role word written after a space, as in `島田浩二 訳`.
fn spaced(text: &str) -> Option<(&str, Roles)> {
    let (name, word) = text.rsplit_once(' ')?;
    if completes(name, word) || !word.chars().any(is_japanese) {
        return None;
    }
    Some((name, role_of(word)?))
}

/// Splits a role word written straight after a name, as in `角征典訳` or `Robert C. Martin著`, and
/// the ones listed behind it, as in `斎藤孝訳・責任編集`. A `・` before the first of them parts it from
/// the name, as in `青山しおり・編`.
fn joined(text: &str) -> Option<(&str, Roles)> {
    if let Some((first, last)) = text.rsplit_once('・')
        && let Some(last) = role_of(last)
        && let Some((name, mut roles)) = joined(first)
    {
        roles.join(&last);
        return Some((name, roles));
    }
    let text = text.trim_end_matches(']');
    let word = joined_word(text)?;
    let name = text[..text.len() - word.len()].trim_end_matches(['[', '・', ' ']);
    name.chars().nth(1)?;
    Some((name, role_of(word)?))
}

/// Splits the roles written after a name in brackets, after a space, or straight after it.
fn followed(text: &str) -> Option<(&str, Roles)> {
    bracketed(text).or_else(|| {
        let (name, last) = spaced(text).or_else(|| joined(text))?;
        Some(unbracketed(name, &last))
    })
}

/// Splits the roles after a name off it: those `own` reads, and those after a slash, as in
/// `今泉忠明/監修` or `クイープ 訳/監修`. The slash may also stand between two names, which
/// [`combined`](super::listing::combined) splits.
fn closing(text: &str, own: impl Fn(&str) -> Option<(&str, Roles)>) -> Option<(&str, Roles)> {
    let slashed = separations(text, |character| character == '/').find_map(|at| {
        let entry = text[..at].trim();
        let last = role_apart(text[at + 1..].trim())?;
        // Authorship says nothing beside another role, so `佐々木 文/著` is a name and `著`.
        let before = own(entry).filter(|_| !last.is_empty() || !ends_in_given_name(entry));
        let (name, mut roles) = before.unwrap_or((entry, Roles::default()));
        roles.join(&last);
        (!name.is_empty()).then_some((name, roles))
    });
    slashed.or_else(|| own(text))
}

/// Splits a role written before a name off it: before a colon or slash, as in `協力:Ozy` or
/// `監修/Ozy`, or a space, as in `監修 ココネ株式会社`.
fn led(text: &str) -> Option<(&str, Roles)> {
    let marked = separations(text, |character| matches!(character, ':' | '/'))
        .find_map(|at| Some((&text[at + 1..], role_apart(&text[..at])?)));
    let (name, roles) = marked.or_else(|| {
        let (word, name) = text.split_once(' ')?;
        Some((name, role_before(word)?))
    })?;
    let name = name.trim();
    (!name.is_empty()).then_some((name, roles))
}

/// Splits every role written before a name off it, as in `作/絵:山田太郎`.
fn prefixed(text: &str) -> Option<(&str, Roles)> {
    let (mut name, mut roles) = led(text)?;
    while let Some((rest, more)) = led(name) {
        name = rest;
        roles.join(&more);
    }
    Some((name, roles))
}
