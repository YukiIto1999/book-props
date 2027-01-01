//! Series and labels: only a source can supply a series. Comparing a store title against a known
//! series does not assign that series to a new ISBN.

use unicode_normalization::UnicodeNormalization;

/// A series name compared without width, case, spacing, punctuation, or its trailing number, so
/// `講談社現代新書 2004` and `講談社現代新書 ; 2004` name the same series.
fn series_key(text: &str) -> String {
    let letters: String = text
        .nfkc()
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphanumeric())
        .collect();
    letters
        .trim_end_matches(|character: char| character.is_ascii_digit())
        .to_owned()
}

/// The parenthesised part a title ends with, and the title before it.
pub(crate) fn trailing_parenthesis(title: &str) -> Option<(&str, &str)> {
    let inner = title.strip_suffix(')')?;
    let mut depth = 0usize;
    for (at, character) in inner.char_indices().rev() {
        match character {
            ')' => depth += 1,
            '(' if depth == 0 => return Some((inner[..at].trim_end(), &inner[at + 1..])),
            '(' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Outside parentheses the complete name and code must agree. A bare number
/// can be the book's own volume, even if it happens to equal the series code.
fn before_numbered_series<'a>(title: &'a str, series: &str) -> Option<&'a str> {
    let (name, code) = series.split_once(';').or_else(|| series.rsplit_once(' '))?;
    let name = name.trim_end();
    let code = code.trim_start();
    if !name.chars().any(char::is_alphabetic) || !code.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let stem = title
        .strip_suffix(code)?
        .strip_suffix([' ', ';'])?
        .trim_end();
    let stem = stem.strip_suffix(';').unwrap_or(stem).trim_end();
    let (before, suffix) = stem.split_at_checked(stem.len().checked_sub(name.len())?)?;
    let before = before.strip_suffix(' ')?;
    (!before.is_empty() && !before.ends_with(" :") && suffix.eq_ignore_ascii_case(name))
        .then_some(before)
}

/// A store may append the series in parentheses or as a separate phrase. Unlike a series
/// supplied for this very ISBN, one from another edition cannot justify dropping a number or
/// ignoring punctuation: they could identify another volume.
pub(crate) fn before_known_series<'a>(title: &'a str, series: &str) -> Option<&'a str> {
    fn name(text: &str) -> &str {
        text.strip_suffix("シリーズ").unwrap_or(text).trim_end()
    }

    let series = book_props_statement::tidy(series);
    if let Some(before) = before_numbered_series(title, &series) {
        return Some(before);
    }
    let series = name(&series);
    if series.is_empty() {
        return None;
    }
    let (before, suffix) = if let Some((before, inside)) = trailing_parenthesis(title) {
        (before, name(inside.trim()))
    } else {
        let text = name(title);
        let (before, suffix) = text.split_at_checked(text.len().checked_sub(series.len())?)?;
        (before.strip_suffix(' ')?, suffix)
    };
    // A catalogue separates the series name and its call number with a semicolon.
    // The listing may omit the call number, but a different number must never match.
    let same = suffix.eq_ignore_ascii_case(series)
        || series.split_once(';').is_some_and(|(base, code)| {
            let base = name(base.trim_end());
            suffix.eq_ignore_ascii_case(base)
                || suffix
                    .strip_suffix(code.trim())
                    .and_then(|text| text.strip_suffix(' '))
                    .is_some_and(|text| name(text).eq_ignore_ascii_case(base))
        });
    (!before.is_empty() && !before.ends_with(" :") && same).then_some(before)
}

/// A source can confirm a parenthesised series by name alone. For an
/// unbracketed suffix require its number as well.
pub(crate) fn without_series<'t>(title: &'t str, series: &[&str]) -> &'t str {
    let Some((before, inside)) = trailing_parenthesis(title) else {
        return series
            .iter()
            .find_map(|name| before_numbered_series(title, name))
            .unwrap_or(title);
    };
    let key = series_key(inside);
    // The title may leave out the call number, which can hold letters, as in `文春文庫 ; む16-1`.
    let named = !key.is_empty()
        && series.iter().any(|name| {
            let base = name.split_once(';').map_or(*name, |(base, _)| base);
            series_key(name) == key || series_key(base) == key
        });
    if named && !before.is_empty() {
        before
    } else {
        title
    }
}

/// Strip the source's series before identifying an edition, volume or part.
pub(super) fn source_title(title: &str, series: Option<&str>) -> String {
    let mut title = super::tidy_title(title);
    if let Some(name) = series {
        title.truncate(without_series(&title, &[name]).len());
    }
    title
}

#[cfg(test)]
mod tests {
    use super::{trailing_parenthesis, without_series};

    #[test]
    fn finds_the_parenthesis_a_title_ends_with_past_nested_ones() {
        assert_eq!(
            trailing_parenthesis("本 (シリーズ (第2期))"),
            Some(("本", "シリーズ (第2期)"))
        );
        assert_eq!(
            trailing_parenthesis("本 (上) (シリーズ)"),
            Some(("本 (上)", "シリーズ"))
        );
        assert_eq!(trailing_parenthesis("本 (上"), None);
        assert_eq!(trailing_parenthesis("本 上)"), None);
        assert_eq!(
            without_series("本 (シリーズ (第2期))", &["シリーズ (第2期)"]),
            "本"
        );
    }

    #[test]
    fn takes_off_a_trailing_series_a_source_states() {
        assert_eq!(
            without_series(
                "はじめての言語ゲーム (講談社現代新書 2004)",
                &["講談社現代新書 ; 2004"]
            ),
            "はじめての言語ゲーム"
        );
        assert_eq!(
            without_series("十戒 (講談社文庫 ゆ 10-4)", &["講談社文庫 ; ゆ10-4"]),
            "十戒"
        );
        assert_eq!(
            without_series("十戒 (講談社文庫)", &["講談社文庫 ; ゆ10-4"]),
            "十戒"
        );
        assert_eq!(
            without_series(
                "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック (Theory in practice)",
                &["THEORY/IN/PRACTICE"]
            ),
            "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック"
        );
    }

    #[test]
    fn keeps_a_parenthesis_no_source_states_as_a_series() {
        assert_eq!(
            without_series("坊っちゃん (上)", &["新潮文庫"]),
            "坊っちゃん (上)"
        );
        assert_eq!(
            without_series("はじめての言語ゲーム (講談社現代新書 2004)", &[]),
            "はじめての言語ゲーム (講談社現代新書 2004)"
        );
        assert_eq!(without_series("入門 (第2部)", &["入門"]), "入門 (第2部)");
        assert_eq!(
            without_series("十戒 (講談社文庫 あ 10-4)", &["講談社文庫 ; ゆ10-4"]),
            "十戒 (講談社文庫 あ 10-4)"
        );
        assert_eq!(
            without_series("(講談社文庫)", &["講談社文庫"]),
            "(講談社文庫)"
        );
    }
}
