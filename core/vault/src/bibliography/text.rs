//! The stored spelling of a title: the text spelling every statement takes, with one mark between
//! the title and its subtitle.

use std::num::NonZeroUsize;

use book_props_statement::tidy;

/// The subtitle separator stored between a title and its subtitle, as the National Diet Library
/// writes it.
pub(crate) const SEPARATOR: &str = " : ";

/// Stands for a full-width colon until the subtitle pass, which always reads it as a separator.
const WIDE_COLON: char = '\u{e000}';

const fn is_dash(character: char) -> bool {
    matches!(character, '―' | '—' | '─' | '━')
}

/// Where a subtitle starts and how long its mark is, or where a closing mark ends the title. A
/// mark has at least one character, so reading past it always moves forward.
enum Mark {
    Separator(NonZeroUsize),
    Closing,
}

/// Where the title's body ends: before a trailing ` (…)` such as a label, or at the end.
fn body_end(characters: &[char]) -> usize {
    if characters.last() != Some(&')') {
        return characters.len();
    }
    characters
        .iter()
        .rposition(|character| *character == '(')
        .filter(|open| *open > 0 && characters[open - 1] == ' ')
        .map_or(characters.len(), |open| open - 1)
}

/// Reads the subtitle mark at `index`, if any.
fn mark_at(characters: &[char], index: usize, opened: Option<char>) -> Option<Mark> {
    let character = characters[index];
    let end = body_end(characters).max(index + 1);
    let at_end = characters[index + 1..end]
        .iter()
        .all(|next| is_dash(*next) || *next == '〜');
    if opened.is_some_and(|open| open == character || is_dash(open) && is_dash(character)) && at_end
    {
        return Some(Mark::Closing);
    }
    let previous = index.checked_sub(1).map(|at| characters[at]);
    let next = characters.get(index + 1).copied();
    match character {
        WIDE_COLON => Some(Mark::Separator(NonZeroUsize::MIN)),
        ':' if previous == Some(' ') || next == Some(' ') => {
            Some(Mark::Separator(NonZeroUsize::MIN))
        }
        dash if is_dash(dash) && !at_end => NonZeroUsize::new(
            characters[index..]
                .iter()
                .take_while(|next| is_dash(**next))
                .count(),
        )
        .map(Mark::Separator),
        '〜' if previous == Some(' ') && !at_end => Some(Mark::Separator(NonZeroUsize::MIN)),
        _ => None,
    }
}

/// Whether a wave dash at `index` opens a subtitle that a closing wave dash ends the title's body
/// with.
fn wave_pair(characters: &[char], index: usize) -> bool {
    let end = body_end(characters);
    characters[index] == '〜'
        && end > index + 2
        && characters[end - 1] == '〜'
        && !characters[index + 1..end - 1].contains(&'〜')
}

/// The title in the stored spelling, with every subtitle separator written as [`SEPARATOR`]:
/// colons (a full-width colon anywhere, an ASCII colon next to a space), dashes such as `―`, and
/// a wave dash that opens a subtitle after a space or pairs with a wave dash ending the title.
/// The closing dash of a subtitle written between two dashes is dropped.
pub(crate) fn tidy_title(text: &str) -> String {
    let marked: String = text
        .chars()
        .map(|character| {
            if character == '：' {
                WIDE_COLON
            } else {
                character
            }
        })
        .collect();
    let characters: Vec<char> = tidy(&marked).chars().collect();
    let mut result = String::with_capacity(characters.len() + 4);
    let mut opened = None;
    // The characters not read yet; the loop shortens the slice rather than counting a position.
    let mut rest = characters.as_slice();
    while let Some((&character, after)) = rest.split_first() {
        let index = characters.len() - rest.len();
        let mark = if wave_pair(&characters, index) && opened.is_none() {
            Some(Mark::Separator(NonZeroUsize::MIN))
        } else {
            mark_at(&characters, index, opened)
        };
        match mark {
            Some(Mark::Closing) => {}
            Some(Mark::Separator(length)) if !result.trim_end().is_empty() => {
                let kept = result.trim_end().len();
                result.truncate(kept);
                result.push_str(SEPARATOR);
                opened = Some(character);
                let following = &rest[length.get()..];
                let spaces = following.iter().take_while(|next| **next == ' ').count();
                rest = &following[spaces..];
                continue;
            }
            _ => result.push(if character == WIDE_COLON {
                ':'
            } else {
                character
            }),
        }
        rest = after;
    }
    if result.ends_with(SEPARATOR) {
        result.truncate(result.len() - SEPARATOR.len());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::tidy_title;

    #[test]
    fn writes_every_subtitle_separator_the_same_way() {
        assert_eq!(
            tidy_title("1から学ぶ大人の数学教室：円周率から微積分まで"),
            "1から学ぶ大人の数学教室 : 円周率から微積分まで"
        );
        assert_eq!(
            tidy_title("Bluetoothテクノロジーへの招待： 仕様開発者による手引き"),
            "Bluetoothテクノロジーへの招待 : 仕様開発者による手引き"
        );
        assert_eq!(
            tidy_title("Clean Coder : プロフェッショナルプログラマへの道"),
            "Clean Coder : プロフェッショナルプログラマへの道"
        );
        assert_eq!(
            tidy_title("Clean Code: A Handbook"),
            "Clean Code : A Handbook"
        );
        assert_eq!(
            tidy_title("マルコフ連鎖モンテカルロ法入門―例からはじめるＭＣＭＣの基礎"),
            "マルコフ連鎖モンテカルロ法入門 : 例からはじめるMCMCの基礎"
        );
        assert_eq!(
            tidy_title("レトリックと詭弁 ─禁断の議論術講座"),
            "レトリックと詭弁 : 禁断の議論術講座"
        );
        assert_eq!(
            tidy_title("エンジニアリング組織論への招待 ~不確実性に向き合う思考"),
            "エンジニアリング組織論への招待 : 不確実性に向き合う思考"
        );
        assert_eq!(
            tidy_title("システム開発と「具体と抽象」〜問題発見と問題解決を往復する〜"),
            "システム開発と「具体と抽象」 : 問題発見と問題解決を往復する"
        );
        assert_eq!(tidy_title("副題 ―例から学ぶ―"), "副題 : 例から学ぶ");
        assert_eq!(
            tidy_title("フロスト・クラック ~連続狙撃犯人の推理~ (電撃文庫)"),
            "フロスト・クラック : 連続狙撃犯人の推理 (電撃文庫)"
        );
        assert_eq!(
            tidy_title("具体と抽象〜往復する〜 (新書)"),
            "具体と抽象 : 往復する (新書)"
        );
        assert_eq!(tidy_title("具体と抽象〜往復〜"), "具体と抽象 : 往復");
        assert_eq!(tidy_title("Python入門："), "Python入門");
        assert_eq!(
            tidy_title("Python入門：基礎から応用まで： (新書)"),
            "Python入門 : 基礎から応用まで (新書)"
        );
    }

    #[test]
    fn keeps_colons_and_dashes_that_do_not_open_a_subtitle() {
        assert_eq!(
            tidy_title("Re:ゼロから始める異世界生活"),
            "Re:ゼロから始める異世界生活"
        );
        assert_eq!(tidy_title("1〜3巻セット"), "1〜3巻セット");
        assert_eq!(tidy_title("Tidy First？"), "Tidy First?");
        assert_eq!(tidy_title("―はじめに"), "―はじめに");
        assert_eq!(tidy_title("：はじめに"), ":はじめに");
        assert_eq!(tidy_title("10〜30巻セット"), "10〜30巻セット");
        assert_eq!(tidy_title("まさか〜〜"), "まさか〜〜");
        assert_eq!(tidy_title("ぼくらの夏――"), "ぼくらの夏――");
        assert_eq!(tidy_title("(上)"), "(上)");
        assert_eq!(tidy_title("坊っちゃん (上)"), "坊っちゃん (上)");
    }
}
