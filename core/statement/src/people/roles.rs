//! The words sources write for what a person did for a book, and the roles Book Props stores for
//! them.

use crate::text::{is_japanese, is_kanji, is_katakana, tidy};

/// The roles Book Props stores, each with the other words sources write for it. Picture books and
/// the catalogue records that transcribe them spell some in kana.
const STORED: &[(&str, &[&str])] = &[
    (
        "訳",
        &[
            "翻訳",
            "共訳",
            "日本語訳",
            "現代語訳",
            "訳者",
            "訳注",
            "やく",
            "translator",
        ],
    ),
    ("監訳", &["co-editor"]),
    ("監修", &["監", "技術監修", "consultant editor"]),
    ("総合監修", &["総監修"]),
    (
        "編",
        &[
            "共編",
            "編集",
            "編者",
            "編修",
            "編纂",
            "編集委員",
            "編集主幹",
            "編集幹事",
            "総編集",
            "へん",
            "editor",
        ],
    ),
    ("編著", &["共編著", "編著者"]),
    ("編訳", &[]),
    ("責任編集", &[]),
    ("原作", &[]),
    ("原著", &["original author"]),
    ("原案", &["draft writer"]),
    ("作", &["さく"]),
    ("文", &["ぶん"]),
    ("絵", &["え"]),
    ("画", &[]),
    ("作画", &[]),
    ("漫画", &["まんが", "マンガ"]),
    ("イラスト", &["挿絵", "挿画", "illustrator"]),
    ("写真", &["photographer"]),
    ("解説", &["commentary"]),
    ("構成", &[]),
    ("協力", &["協力者"]),
];

/// Words for a part Book Props takes off a name without storing it: plain authorship, or a part in
/// the book it does not record.
const UNSTORED: &[&str] = &[
    "著",
    "著者",
    "著作",
    "作者",
    "作家",
    "共著",
    "執筆",
    "author",
    "述",
    "寄稿",
    "小説",
    "脚本",
    "脚色",
    "シナリオ",
    "ストーリー",
    "コミカライズ",
    "ネーム",
    "キャラクター原案",
    "キャラクターデザイン",
    "キャラクターデザイン原案",
    "メカニックデザイン",
    "ゲームデザイン",
    "デザイン",
    "カバー",
    "口絵",
    "線画",
    "仕上げ",
    "撮影",
    "企画",
    "制作",
    "製作",
    "監督",
    "アドバイザー",
    "注",
    "校注",
    "校訂",
    "校閲",
    "選",
    "考案",
    "翻案",
    "聞き手",
    "作曲",
    "料理",
    "組版",
    "dtp",
    "読み手",
    "reader",
    "原名",
    "original name",
    "その他",
    "other contributor",
];

/// Roles of people who helped with a book without writing it. Stores list them and the National
/// Diet Library often leaves them out, so they do not tell two books apart.
const SUPPORTING: &[&str] = &["協力", "解説", "監修", "総合監修"];

/// Roles of people who wrote the text of a book, as those a source names without a role did.
const WRITING: &[&str] = &["編著", "作", "文"];

/// Role words that may follow a name without a space. Longer words such as `企画` or `デザイン` also
/// end the names of groups, so they count as roles only after a space or a mark.
const JOINED: &[&str] = &[
    "著",
    "共著",
    "原著",
    "原作",
    "訳",
    "翻訳",
    "共訳",
    "監訳",
    "訳注",
    "日本語訳",
    "現代語訳",
    "編",
    "共編",
    "編著",
    "共編著",
    "編訳",
    "編集",
    "責任編集",
    "総編集",
    "編修",
    "編纂",
    "監修",
    "総監修",
    "総合監修",
    "校注",
    "校訂",
    "校閲",
    "イラスト",
    "挿絵",
];

/// What a role may be for: a part of a book, or a field. None of them ends a name, so `医学監修` is a
/// role after a space too.
const PURPOSES: &[&str] = &[
    "キャラクター",
    "クイズ",
    "クリーチャー",
    "コラム",
    "シリーズ",
    "ビジュアル",
    "プロット",
    "メイク",
    "メカ",
    "レシピ",
    "世界観",
    "医学",
    "医療",
    "学術",
    "日本語",
    "本文",
    "栄養",
    "歴史",
    "脳科学",
    "英文",
    "英語",
];

/// Role words that also end given names, as in `佐藤優作` or `佐藤理絵`. Without a space they count as
/// roles only after a name in katakana, as in `イソップ作`.
const SHORT: &[&str] = &["作", "さく", "文", "ぶん", "絵", "え", "画"];

/// Whether a store writes `words` in place of a role, leaving open what the person did.
fn leaves_open(words: &str) -> bool {
    matches!(words, "その他" | "Other Contributor")
}

/// Whether a stored role, such as `協力` or `協力・解説`, only names help with the book.
#[must_use]
pub fn supporting(role: &str) -> bool {
    role.split('・').all(|role| SUPPORTING.contains(&role))
}

/// Whether a stored role, such as `編著` or `文・絵`, names the writing of the text.
#[must_use]
pub fn writing(role: &str) -> bool {
    role.split('・').any(|role| WRITING.contains(&role))
}

/// The roles of one person as Book Props stores them, joined with `・`. They are empty when a
/// source names only a role that is not stored, which still says that the person has no other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Roles(String);

impl Roles {
    /// The roles kept beside a stored name, in whatever words the user keeps there.
    pub(super) fn kept(stored: &str) -> Self {
        let mut roles = Self::default();
        roles.add(stored);
        roles
    }

    /// The roles in the words a page writes for them apart from a name, such as `(翻訳)` or `絵と文`.
    /// None when they do not say what the person did, so the name may still say it.
    pub(crate) fn stated(phrase: &str) -> Option<Self> {
        let tidied = tidy(phrase);
        let bare = tidied.trim_matches(['(', ')', ' ']);
        let says = !leaves_open(bare) && words(bare).next().is_some();
        says.then(|| Self::worded(bare))
    }

    /// The roles in words known to say what a person did, as `日本語版監修`. A word the vocabulary
    /// lacks, as `グラフィックス`, is a role that is not stored.
    pub(super) fn worded(phrase: &str) -> Self {
        let mut roles = Self::default();
        for word in words(phrase) {
            roles.add(named(word, true).unwrap_or_else(|| closing(word)));
        }
        roles
    }

    /// Whether none of the roles is stored.
    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The stored text, unless there is no role to store.
    pub(super) fn stored(&self) -> Option<String> {
        (!self.is_empty()).then(|| self.0.clone())
    }

    /// Adds the roles of `more` that these lack, as when `監修` and `訳` name the parts of one person.
    fn add(&mut self, more: &str) {
        for role in more.split('・').filter(|role| !role.is_empty()) {
            if !self.0.split('・').any(|known| known == role) {
                if !self.is_empty() {
                    self.0.push('・');
                }
                self.0.push_str(role);
            }
        }
    }

    pub(super) fn join(&mut self, more: &Self) {
        self.add(&more.0);
    }
}

/// The words of a phrase that names roles: `絵` and `文` of `絵と文`, or `編集` of `[ほか]編集代表`,
/// where the others a list leaves out stand before a role held for a group.
fn words(phrase: &str) -> impl Iterator<Item = &str> {
    phrase
        .split("及び")
        .flat_map(|part| {
            part.split([
                '・', 'と', ',', '、', '/', '(', ')', '[', ']', '【', '】', '〔', '〕',
            ])
        })
        .map(str::trim)
        .map(|word| {
            ["ほか", "他"]
                .iter()
                .find_map(|others| word.strip_prefix(others))
                .map_or(word, str::trim_start)
        })
        .map(|word| {
            word.strip_suffix("代表")
                .or_else(|| word.strip_prefix("代表"))
                .filter(|role| !role.is_empty())
                .unwrap_or(word)
        })
        .filter(|word| !word.is_empty())
}

/// Every word of the vocabulary with the role stored for it, empty for a role that is not stored.
fn vocabulary() -> impl Iterator<Item = (&'static str, &'static str)> {
    let stored = STORED.iter().flat_map(|(role, others)| {
        std::iter::once(role)
            .chain(*others)
            .map(|word| (*word, *role))
    });
    stored.chain(UNSTORED.iter().map(|word| (*word, "")))
}

/// Splits the longest role word off the end of `word`, as `監修` off `番組監修`, and gives what
/// stands before it and the stored role. One of a single character, as `絵`, must be all of `word`.
fn compound(word: &str) -> Option<(&str, &'static str, &'static str)> {
    vocabulary()
        .filter(|(role, _)| {
            word.ends_with(role) && (role.len() == word.len() || role.chars().nth(1).is_some())
        })
        .max_by_key(|(role, _)| role.len())
        .map(|(role, stored)| (&word[..word.len() - role.len()], role, stored))
}

/// The stored role a word names, empty for one that is not stored. A word may run two roles
/// together or say what a role was for, as `編集企画`, `翻訳協力` or `日本語版監修` do; the last role
/// that is stored counts. When a mark sets the word `apart` from the name, any one or two kanji
/// before the role say so too, as in `昆虫監修`: after a space they may end the name, as in
/// `佐々木 太郎監修`. A word ending in `企画` may be a group, such as `翔企画`.
fn named(word: &str, apart: bool) -> Option<&'static str> {
    let word = word.to_lowercase();
    let (purpose, role, stored) = compound(&word)?;
    let first = if purpose.is_empty()
        || purpose.ends_with('版')
        || PURPOSES.contains(&purpose)
        || apart && role != "企画" && is_brief(purpose)
    {
        ""
    } else if is_given_name(purpose) {
        return None;
    } else {
        named(purpose, apart)?
    };
    Some(if stored.is_empty() { first } else { stored })
}

/// Whether `name` is a foreign one in katakana, as `マーク・トウェイン`. One or two characters may
/// begin a given name, as in `ユキ絵`.
fn is_transcribed(name: &str) -> bool {
    name.chars().nth(2).is_some()
        && name
            .chars()
            .all(|character| is_katakana(character) || matches!(character, '・' | '='))
}

/// The longest role word `text` ends with, when it may follow a name without a space.
pub(super) fn joined_word(text: &str) -> Option<&'static str> {
    let word = JOINED
        .iter()
        .filter(|word| text.ends_with(*word))
        .max_by_key(|word| word.len());
    let short = || {
        SHORT
            .iter()
            .find(|word| text.strip_suffix(*word).is_some_and(is_transcribed))
    };
    word.or_else(short).copied()
}

/// The role that ends a word known to name one, as `編` of `企画編`, empty when none does.
fn closing(word: &str) -> &'static str {
    compound(word)
        .map(|(_, _, stored)| stored)
        .or_else(|| named(joined_word(word)?, false))
        .unwrap_or_default()
}

fn read(phrase: &str, apart: bool) -> Option<Roles> {
    let mut words = words(phrase).peekable();
    words.peek()?;
    let mut roles = Roles::default();
    for word in words {
        roles.add(named(word, apart)?);
    }
    Some(roles)
}

/// The roles in a phrase whose words all name one, such as `作・絵`, `監修、翻訳` or `[ほか]編集`.
pub(super) fn role_of(phrase: &str) -> Option<Roles> {
    read(phrase, false)
}

/// The roles in a phrase that brackets, a colon or a slash set apart from the name, whose words all
/// name one or say what one was for, as `昆虫監修`.
pub(super) fn role_apart(phrase: &str) -> Option<Roles> {
    read(phrase, true)
}

/// The roles in a word that stands before a name and a space, as in `漫画 アマヅミ`. A word that is
/// also a name may be one there, as in `文 在寅`.
pub(super) fn role_before(word: &str) -> Option<Roles> {
    if is_given_name(word) || !word.chars().any(is_japanese) {
        return None;
    }
    role_of(word)
}

/// Whether `text` is nothing but role words, as `著`, `(著)` or nothing at all.
pub(super) fn only_roles(text: &str) -> bool {
    words(text).all(|word| named(word, false).is_some())
}

/// Whether `text` is one or two kanji, as a family name written alone.
pub(super) fn is_brief(text: &str) -> bool {
    text.chars().count() <= 2 && text.chars().all(is_kanji)
}

/// Whether `word` is a role word that is also a given name, as in `水原 文`.
pub(super) fn is_given_name(word: &str) -> bool {
    matches!(word, "文" | "絵" | "画" | "さく" | "ぶん" | "え")
}

#[cfg(test)]
mod tests {
    use super::{Roles, role_apart, role_of};

    fn stated(phrase: &str) -> Option<String> {
        Roles::stated(phrase)?.stored()
    }

    #[test]
    fn a_phrase_apart_from_a_name_gives_the_roles_it_knows() {
        for (phrase, roles) in [
            ("翻訳", "訳"),
            ("(翻訳)", "訳"),
            ("訳・解説", "訳・解説"),
            ("絵と文", "絵・文"),
            ("監修、翻訳", "監修・訳"),
            ("監修及び翻訳", "監修・訳"),
            ("原作・脚本", "原作"),
            ("著(文・写真)", "文・写真"),
            ("[ほか]編集代表", "編"),
            ("監", "監修"),
            ("やく", "訳"),
            ("料理監修", "監修"),
            ("番組総合監修", "総合監修"),
            ("日本語版解説", "解説"),
            ("編集企画", "編"),
            ("企画編", "編"),
        ] {
            assert_eq!(stated(phrase).as_deref(), Some(roles), "{phrase}");
        }
    }

    #[test]
    fn a_role_that_is_not_stored_still_says_what_the_person_did() {
        for phrase in ["著", "(著)", "監督", "音楽", "グラフィックス", "著作"] {
            assert_eq!(Roles::stated(phrase), Some(Roles::default()), "{phrase}");
        }
        for phrase in ["", "()", "その他", "(その他)", "(Other Contributor)"] {
            assert_eq!(Roles::stated(phrase), None, "{phrase}");
        }
    }

    #[test]
    fn only_a_mark_tells_what_a_role_was_for_from_the_end_of_a_name() {
        for word in [
            "翻訳協力",
            "脚本原案",
            "日本語版監修",
            "医療監修",
            "メイク監修",
            "本文イラスト",
        ] {
            assert!(role_of(word).is_some(), "{word}");
        }
        for word in ["昆虫監修", "番組総合監修", "文翻訳"] {
            assert_eq!(role_of(word), None, "{word}");
            assert!(role_apart(word).is_some(), "{word}");
        }
        for word in ["翔企画", "グループSNE監修", "音楽"] {
            assert_eq!(role_apart(word), None, "{word}");
        }
    }
}
