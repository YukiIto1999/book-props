//! The sounds of Latin and kana words, compared as consonants.
use super::count;

/// The consonants Latin letters sound in English, in classes kana share: `FAIRY TAIL` sounds
/// `frtr`, as `フェアリーテイル` does. Vowels are left out, as kana adds them where English has
/// none, and so is an `r` that closes a vowel before a consonant or the end of a word, as kana
/// lengthens the vowel instead: `STAR LIGHT` sounds `strt`, as `スターライト` does.
pub(in crate::matching) fn latin_sound(text: &str) -> Vec<char> {
    consonants(text, true)
}

/// The consonants Latin letters sound in other languages of Europe, in the same classes: every `r`
/// sounds, as in `Bourdieu` for `ブルデュー`, `th` sounds `t`, as in `Goethe` for `ゲーテ`, and a
/// `g` before `e`, `i` or `y` sounds `j`, as in `Gide` for `ジッド`.
pub(in crate::matching) fn continental_sound(text: &str) -> Vec<char> {
    consonants(text, false)
}

fn consonants(text: &str, english: bool) -> Vec<char> {
    let vowel = |c: Option<char>| matches!(c, Some('a' | 'e' | 'i' | 'o' | 'u' | 'y'));
    // Anything but a letter ends a word.
    let letters: Vec<char> = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let mut sound = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        let next = letters.get(at + 1).copied();
        let (class, used) = match (letters[at], next) {
            (' ', _) => (None, 1),
            ('r', next) if english && at > 0 && vowel(Some(letters[at - 1])) && !vowel(next) => {
                (None, 1)
            }
            ('t', Some('h')) if !english => (Some('t'), 2),
            ('g', Some('e' | 'i' | 'y')) if !english => (Some('j'), 1),
            ('t', Some('h')) | ('s', Some('h')) => (Some('s'), 2),
            ('p', Some('h')) => (Some('f'), 2),
            ('c', Some('h')) => (Some('c'), 2),
            ('c', Some('k')) => (Some('k'), 2),
            ('g', Some('h')) => (None, 2),
            ('c', Some('e' | 'i' | 'y')) => (Some('s'), 1),
            ('c' | 'q' | 'k', _) => (Some('k'), 1),
            ('x', _) => {
                sound.push('k');
                (Some('s'), 1)
            }
            ('l', _) => (Some('r'), 1),
            ('v', _) => (Some('b'), 1),
            ('z', _) => (Some('s'), 1),
            ('a' | 'e' | 'i' | 'o' | 'u' | 'y', _) => (None, 1),
            (c, _) => (Some(c), 1),
        };
        if let Some(class) = class
            && sound.last() != Some(&class)
        {
            sound.push(class);
        }
        at += used;
    }
    sound
}

/// The consonants kana sound, in the classes of [`latin_sound`]. `ン` before `m`, `b` or `p`
/// sounds `m`, as in `ジャンプ` for `JUMP`.
pub(in crate::matching) fn kana_sound(text: &str) -> Vec<char> {
    // Hiragana sound as the katakana 0x60 above them.
    let katakana = |c: char| match c {
        '\u{3041}'..='\u{3096}' => char::from_u32(u32::from(c) + 0x60).unwrap_or(c),
        _ => c,
    };
    let mut sound = Vec::new();
    let mut chars = text.chars().map(katakana).peekable();
    while let Some(c) = chars.next() {
        let class = match c {
            'ン' if chars
                .peek()
                .is_some_and(|&next| matches!(kana_class(next), Some('m' | 'b' | 'p'))) =>
            {
                'm'
            }
            c => match kana_class(c) {
                Some(class) => class,
                None => continue,
            },
        };
        if sound.last() != Some(&class) {
            sound.push(class);
        }
    }
    sound
}

/// The consonant class of one katakana, if it sounds one.
fn kana_class(c: char) -> Option<char> {
    let class = match c {
        'カ' | 'キ' | 'ク' | 'ケ' | 'コ' => 'k',
        'ガ' | 'ギ' | 'グ' | 'ゲ' | 'ゴ' => 'g',
        'サ' | 'シ' | 'ス' | 'セ' | 'ソ' | 'ザ' | 'ズ' | 'ゼ' | 'ゾ' | 'ヅ' => 's',
        'ジ' | 'ヂ' => 'j',
        'タ' | 'テ' | 'ト' | 'ツ' => 't',
        'チ' => 'c',
        'ダ' | 'デ' | 'ド' => 'd',
        'ナ' | 'ニ' | 'ヌ' | 'ネ' | 'ノ' | 'ン' => 'n',
        'ハ' | 'ヒ' | 'ヘ' | 'ホ' => 'h',
        'フ' => 'f',
        'バ' | 'ビ' | 'ブ' | 'ベ' | 'ボ' | 'ヴ' => 'b',
        'パ' | 'ピ' | 'プ' | 'ペ' | 'ポ' => 'p',
        'マ' | 'ミ' | 'ム' | 'メ' | 'モ' => 'm',
        'ラ' | 'リ' | 'ル' | 'レ' | 'ロ' => 'r',
        'ワ' => 'w',
        _ => return None,
    };
    Some(class)
}

/// How alike two sounds are: one less the share of the longer that edits change. Sounds of
/// fewer than three consonants are too short to tell.
pub(in crate::matching) fn alike(left: &[char], right: &[char]) -> f64 {
    let longest = left.len().max(right.len());
    if left.len().min(right.len()) < 3 {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in right.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(a != b))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    1.0 - count(row[right.len()]) / count(longest)
}
