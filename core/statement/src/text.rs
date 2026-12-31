//! The one spelling Book Props stores bibliographic text in: one width, one spacing, one long
//! vowel mark, and one wave dash.
//!
//! Full NFKC is not applied to stored text: it would also rewrite characters a title means, such
//! as circled numbers or `㈱`. Only the width variants that sites spell differently are folded.

use unicode_normalization::UnicodeNormalization;

/// Whitespace as JavaScript's `\s` and `trim` know it.
#[must_use]
pub const fn is_space(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

pub(crate) const fn is_katakana(character: char) -> bool {
    matches!(character, '\u{30a1}'..='\u{30fa}' | 'ー')
}

pub(crate) const fn is_kanji(character: char) -> bool {
    matches!(character, '\u{4e00}'..='\u{9fff}' | '々')
}

pub(crate) const fn is_hangul(character: char) -> bool {
    matches!(character, '\u{ac00}'..='\u{d7a3}')
}

/// Kana, ideographs, and Japanese punctuation: characters only Japanese text uses.
pub(crate) const fn is_japanese(character: char) -> bool {
    matches!(
        character,
        '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
    )
}

const fn is_half_width_kana(character: char) -> bool {
    matches!(character, '\u{ff61}'..='\u{ff9f}')
}

/// One character in its stored width, or `None` when the character is dropped.
fn narrow(character: char) -> Option<char> {
    match character {
        '\u{200b}'..='\u{200f}' | '\u{2060}' => None,
        '\u{ff5e}' | '\u{301c}' | '\u{223c}' | '\u{2053}' => Some('〜'),
        '\u{ff01}'..='\u{ff5d}' => char::from_u32(u32::from(character) - 0xfee0),
        character if is_space(character) => Some(' '),
        character => Some(character),
    }
}

/// Folds widths, keeping a run of half-width katakana together so a voiced mark joins its kana.
fn widths(text: &str) -> Vec<char> {
    let mut result = Vec::with_capacity(text.len());
    let mut kana = String::new();
    for character in text.chars() {
        if is_half_width_kana(character) {
            kana.push(character);
            continue;
        }
        if !kana.is_empty() {
            result.extend(kana.nfkc());
            kana.clear();
        }
        result.extend(narrow(character));
    }
    result.extend(kana.nfkc());
    result
}

/// Collapses runs of spaces into one and trims both ends.
fn spaces(characters: &[char]) -> Vec<char> {
    let mut result: Vec<char> = Vec::with_capacity(characters.len());
    for &character in characters {
        if character == ' ' && result.last().is_none_or(|last| *last == ' ') {
            continue;
        }
        result.push(character);
    }
    if result.last() == Some(&' ') {
        result.pop();
    }
    result
}

/// A character that writes a hyphen: the ASCII one, the hyphens of Unicode, the minus, or the en
/// dash.
#[must_use]
pub const fn is_hyphen(character: char) -> bool {
    matches!(
        character,
        '-' | '\u{2010}' | '\u{2011}' | '\u{2212}' | '\u{2013}'
    )
}

/// Whether a word ends before `next`: at its end, a name separator, or closing punctuation.
fn ends_word(next: Option<char>) -> bool {
    next.is_none_or(|next| {
        matches!(
            next,
            '・' | ')' | ']' | '」' | '』' | '】' | ',' | '、' | '。' | '!' | '?'
        )
    })
}

/// Writes a hyphen or minus that stands for the long vowel after katakana as `ー`.
///
/// A title also encloses words between hyphens, as `NARUTO-ナルト-`, and joins them with one, as
/// `ブラック-ショールズ理論`. A hyphen closes what an earlier one opened. It joins words after `ン`
/// or `ー`, which nothing lengthens, and inside a word that writes `ー` elsewhere.
///
/// Before kanji or kana a hyphen usually opens a subtitle, as in
/// `アジャイルサムライ−達人開発者への道−`; it is the long vowel only in text that already writes
/// one as a hyphen inside a katakana word, as `ゲ-マ-養成講座` does.
fn long_vowels(characters: &mut [char]) {
    let hyphenated = characters
        .windows(3)
        .any(|three| is_katakana(three[0]) && is_hyphen(three[1]) && is_katakana(three[2]));
    let mut open = false;
    for word in characters.split_mut(|character| *character == ' ') {
        let marked = word.contains(&'ー');
        for index in 0..word.len() {
            let previous = index.checked_sub(1).map(|at| word[at]);
            let next = word.get(index + 1).copied();
            // The hyphen of `MS-DOS` or `2014-7` opens nothing.
            let joins = [previous, next]
                .iter()
                .all(|side| side.is_some_and(|side| side.is_ascii_alphanumeric()));
            if !is_hyphen(word[index]) || joins {
                continue;
            }
            let lengthens = previous
                .is_some_and(|previous| is_katakana(previous) && !matches!(previous, 'ン' | 'ー'));
            let inside =
                next.is_some_and(|next| is_katakana(next) || hyphenated && is_japanese(next));
            if open {
                open = false;
            } else if lengthens && (ends_word(next) || inside && !marked) {
                word[index] = 'ー';
            } else {
                open = next.is_some();
            }
        }
    }
}

/// Writes a tilde next to Japanese text as the wave dash.
fn wave_dashes(characters: &mut [char]) {
    for index in 0..characters.len() {
        if characters[index] == '~'
            && (index > 0 && is_japanese(characters[index - 1])
                || characters
                    .get(index + 1)
                    .is_some_and(|next| is_japanese(*next)))
        {
            characters[index] = '〜';
        }
    }
}

/// Where `mark` separates `text`. A mark inside brackets or quotes separates nothing.
pub(crate) fn separations(text: &str, mark: impl Fn(char) -> bool) -> impl Iterator<Item = usize> {
    let mut depth = 0_usize;
    text.char_indices()
        .filter(move |(_, character)| {
            match character {
                '(' | '[' | '【' | '〔' | '「' | '『' => depth += 1,
                ')' | ']' | '】' | '〕' | '」' | '』' => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && mark(*character)
        })
        .map(|(at, _)| at)
}

/// Bibliographic text in the stored spelling: full-width ASCII as ASCII, half-width katakana as
/// full-width, spaces collapsed and trimmed, the long vowel as `ー`, and wave dashes as `〜`.
#[must_use]
pub fn tidy(text: &str) -> String {
    let mut characters = spaces(&widths(text));
    long_vowels(&mut characters);
    wave_dashes(&mut characters);
    characters.into_iter().collect()
}

/// The characters two spellings of a text are compared by: neither width nor case tells them
/// apart, nor a hyphen from the long vowel mark after katakana. A text cannot always tell which
/// of the two it means, and an earlier version stored `ナヴィエ-ストークス方程式` as
/// `ナヴィエーストークス方程式`.
pub fn comparable(text: &str) -> impl Iterator<Item = char> {
    let mut katakana = false;
    text.nfkc()
        .flat_map(char::to_lowercase)
        .map(move |character| {
            let character = if katakana && is_hyphen(character) {
                'ー'
            } else {
                character
            };
            katakana = is_katakana(character);
            character
        })
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn folds_widths_and_spaces_but_not_other_compatibility_characters() {
        assert_eq!(tidy("　Ｃ言語　入門　"), "C言語 入門");
        assert_eq!(tidy("ｶﾞｲﾄﾞﾌﾞｯｸ"), "ガイドブック");
        assert_eq!(tidy("ｶﾞｲﾄﾞ本ｶﾞｲﾄﾞ"), "ガイド本ガイド");
        assert_eq!(
            tidy("ビジュアル情報処理［改訂新版］"),
            "ビジュアル情報処理[改訂新版]"
        );
        assert_eq!(tidy("㈱ポケモン ①"), "㈱ポケモン ①");
        assert_eq!(tidy("島田　浩二（翻訳）"), "島田 浩二(翻訳)");
    }

    #[test]
    fn writes_the_long_vowel_after_katakana_as_the_long_vowel_mark() {
        assert_eq!(tidy("トレバ-・フォシェ"), "トレバー・フォシェ");
        assert_eq!(tidy("スティ-ブン・バ-ド"), "スティーブン・バード");
        assert_eq!(tidy("エドワ-ド・ロ-パ-"), "エドワード・ローパー");
        assert_eq!(
            tidy("エドワード・ブルック=ヒッチング"),
            "エドワード・ブルック=ヒッチング"
        );
        assert_eq!(tidy("Kenny Baas-Schwegler"), "Kenny Baas-Schwegler");
        assert_eq!(
            tidy("ビジュアル情報処理-CG・画像処理入門-"),
            "ビジュアル情報処理-CG・画像処理入門-"
        );
        assert_eq!(tidy("ポケモン-2024"), "ポケモン-2024");
        assert_eq!(tidy("粋なゲ-マ-養成講座"), "粋なゲーマー養成講座");
        assert_eq!(
            tidy("アジャイルサムライ−達人開発者への道−"),
            "アジャイルサムライ−達人開発者への道−"
        );
        assert_eq!(
            tidy("MS-DOSユ-ザ-ズガイド 改訂新版"),
            "MS-DOSユーザーズガイド 改訂新版"
        );
        // A listing puts the title beside a label that writes the mark, and a word that writes it
        // may still end in a hyphen.
        assert_eq!(
            tidy("仮面ライダー 少年マガジンカラ-コミックス 全5巻セット"),
            "仮面ライダー 少年マガジンカラーコミックス 全5巻セット"
        );
        assert_eq!(
            tidy("テオドール・オットー・ディーナ-"),
            "テオドール・オットー・ディーナー"
        );
    }

    #[test]
    fn keeps_a_hyphen_that_joins_or_encloses_words() {
        for title in [
            "NARUTO-ナルト- 1",
            "NARUTO-ナルト-ナルト烈伝",
            "DOOR -ドア- 208の国と地域がわかる国際理解地図",
            "文藝禮讃-イデアとロゴス-",
            "エンドレスサクヤ -時をかけるメイド-[紙袋付]",
            "氷上旅日記 ミュンヘン-パリを歩いて",
            "最新Excelで学ぶ金融市場予測の科学 ブラック-ショールズ理論完全制覇",
            "ゲームライブラリー-ザ・スコット・アダムス・アドベンチャー",
            "天結いラビリンスマイスター-パーフェクトガイドブック-",
            "エバーハルト・シュミット-アスマン",
        ] {
            assert_eq!(tidy(title), title);
        }
    }

    #[test]
    fn unifies_wave_dashes() {
        assert_eq!(tidy("1～3巻"), "1〜3巻");
        assert_eq!(tidy("入門∼基礎"), "入門〜基礎");
        assert_eq!(tidy("招待 ~不確実性"), "招待 〜不確実性");
        assert_eq!(tidy("招待 ~不確実性~ 2"), "招待 〜不確実性〜 2");
        assert_eq!(tidy("~/.config"), "~/.config");
    }
}
