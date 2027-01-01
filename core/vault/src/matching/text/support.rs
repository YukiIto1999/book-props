//! What a title says its book supports, as `CBT対応`.
use super::label::statement;
use super::{BRACKETS, key, opening};

/// Where the statement of what a book supports begins in the end of its title, as `CBT対応` in
/// `ITパスポートCBT対応` or `11/Pro/XS/X対応` after `超絶便利なテクニック125`: the systems or models
/// it names in Latin letters and digits, right before `対応`. A catalogue gives it as a subtitle,
/// or leaves it out; its numbers name models, never volumes.
pub(in crate::matching) fn supported_at(text: &str) -> Option<usize> {
    support(text)
        .map(|(start, _)| start)
        .filter(|&start| !key(&text[..start]).is_empty())
}

/// Whether a part of a title only states what the book supports, as [`supported_at`] tells.
pub(in crate::matching) fn supports(part: &str) -> bool {
    support(part).is_some_and(|(start, _)| key(&part[..start]).is_empty())
}

/// The keys of the systems or models the statement of what a book supports names at the end of
/// a text, as `14`, `plus` and `promax` in `14/Plus/Pro Max対応`.
pub(in crate::matching) fn support_names(text: &str) -> Vec<String> {
    support(text).map_or_else(Vec::new, |(start, end)| {
        text[start..end]
            .split(['/', ',', '&', '+'])
            .map(key)
            .filter(|name| !name.is_empty())
            .collect()
    })
}

/// Whether two keys end by stating what the book supports and name different things right
/// before it, as `ドコモ完全対応` and `au完全対応`: books of one series, each for its own system.
pub(in crate::matching) fn retargets(left: &str, right: &str) -> bool {
    let common = left
        .chars()
        .rev()
        .zip(right.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    let ending = &left[left.len() - common..];
    if ending != "対応" && ending != "完全対応" {
        return false;
    }
    // The run of one script before the statement names the system.
    let class = |c: char| {
        if c.is_ascii_alphanumeric() {
            0
        } else if ('\u{30A0}'..='\u{30FF}').contains(&c) {
            1
        } else if ('\u{3040}'..='\u{309F}').contains(&c) {
            2
        } else {
            3
        }
    };
    let name = |key: &str| -> String {
        let head = &key[..key.len() - common];
        let Some(last) = head.chars().next_back() else {
            return String::new();
        };
        let start = head
            .char_indices()
            .rev()
            .take_while(|&(_, c)| class(c) == class(last))
            .last()
            .map_or(head.len(), |(at, _)| at);
        head[start..].to_owned()
    };
    let (mine, theirs) = (name(left), name(right));
    !mine.is_empty() && !theirs.is_empty() && !left.contains(&theirs) && !right.contains(&mine)
}

/// Where the Latin letters and digits before the `対応` that ends a text begin and end, before
/// any bracketed edition statement after it, as `〈2012年版〉`.
fn support(text: &str) -> Option<(usize, usize)> {
    let mut text = text.trim_end();
    for (open, close) in BRACKETS {
        if let Some(inner) = text.strip_suffix(close)
            && let Some(at) = opening(text, open, close)
            && statement(inner[at + open.len_utf8()..].trim())
        {
            text = text[..at].trim_end();
        }
    }
    let end = text.strip_suffix("対応")?.len();
    let named = |c: char| c.is_ascii_alphanumeric() || " /.+-&".contains(c);
    let mut start = text[..end].trim_end_matches(named).len();
    // A number run into the word before counts what that word names, as `テクニック125`; one
    // after a dash begins the statement, as `―14/Plus対応`.
    let glued = text[..start].ends_with(|c: char| !c.is_whitespace() && !"―—─━〜~‐–".contains(c));
    if glued {
        let token = text[start..end]
            .find([' ', '/'])
            .map_or(end, |at| start + at);
        if text[start..token].bytes().all(|b| b.is_ascii_digit()) {
            start = token;
        }
    }
    text[start..end]
        .bytes()
        .any(|b| b.is_ascii_alphanumeric())
        .then_some((start, end))
}
