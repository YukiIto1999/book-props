//! Imprints, dates and edition statements, compared one edition at a time.
use super::differ;
use super::text::{SEPARATORS, folded, key, label_year, length, ordinal, season, with_extra};
use crate::identity::distinct_editions;
use crate::model::{Book, Edition};
use crate::text::date_key;

/// The names a publisher entry gives, without bracketed remarks, company forms or a final `社`.
pub(super) fn imprints(text: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut depth = 0usize;
    for c in folded(text).chars() {
        match c {
            '(' | '【' | '[' | '〔' => depth += 1,
            ')' | '】' | ']' | '〕' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split(['/', ':'])
        .map(|part| {
            let mut name = key(part);
            for form in ["株式会社", "有限会社", "合同会社"] {
                name = name.replace(form, "");
            }
            match name.strip_suffix('社') {
                Some(stem) if length(stem) >= 2 => stem.to_owned(),
                _ => name,
            }
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// Publishers known under an earlier or a merged name, by their names as [`imprints`] gives
/// them. A stored edition keeps the name its catalogue record gave at the time, while a store
/// lists the current one.
const LINEAGES: &[&[&str]] = &[
    &[
        "kadokawa",
        "角川書店",
        "角川学芸出版",
        "角川グループパブリッシング",
        "角川マガジンズ",
        "アスキーメディアワークス",
        "メディアワークス",
        "アスキー",
        "エンターブレイン",
        "メディアファクトリー",
        "富士見書房",
        "中経出版",
    ],
    &["nhk出版", "日本放送出版協会", "日本放送協会"],
    // Merged into インプレス in July 2014.
    &[
        "インプレス",
        "インプレスジャパン",
        "インプレスコミュニケーションズ",
        "インプレスビジネスメディア",
        "impresswatch",
    ],
    &["マイナビ出版", "マイナビ", "毎日コミュニケーションズ"],
    &[
        "学研プラス",
        "学研教育出版",
        "学研パブリッシング",
        "学研マーケティング",
        "学研",
        "学習研究",
        "gakken",
    ],
    &[
        "sbクリエイティブ",
        "ソフトバンククリエイティブ",
        "ソフトバンクパブリッシング",
    ],
    &["日経bp", "日本経済新聞出版", "日本経済新聞"],
    &["スクウェアエニックス", "エニックス"],
    &["宝島", "jicc出版局"],
    &["ベネッセコーポレーション", "福武書店"],
    &[
        "cccメディアハウス",
        "阪急コミュニケーションズ",
        "tbsブリタニカ",
    ],
];

fn lineage(name: &str) -> Option<usize> {
    LINEAGES.iter().position(|names| names.contains(&name))
}

/// One publisher name is the other, starts it, as `マイナビ` and `マイナビ出版`, or belongs to the
/// same lineage.
fn same_imprint(left: &str, right: &str) -> bool {
    let (short, long) = if length(left) <= length(right) {
        (left, right)
    } else {
        (right, left)
    };
    long.starts_with(short) && (short == long || length(short) >= 2)
        || lineage(left).is_some_and(|group| lineage(right) == Some(group))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Imprint {
    Different,
    Missing,
    Same,
}

impl Imprint {
    pub(super) const fn points(self) -> i32 {
        match self {
            Self::Different => -1,
            Self::Missing => 0,
            Self::Same => 2,
        }
    }
}

pub(super) fn imprint(product: &[String], edition: &Edition) -> Imprint {
    if product.is_empty() {
        return Imprint::Missing;
    }
    let mut stored = edition
        .details
        .publisher
        .as_deref()
        .map(imprints)
        .unwrap_or_default();
    // An edition may credit a distributor alongside its publishing house.
    if let Some(label) = edition.label.as_deref()
        && label.contains("発売")
        && let Some((_, distributor)) = folded(label).rsplit_once('(')
        && let Some(name) = distributor.strip_suffix("発売)")
    {
        stored.extend(imprints(name));
    }
    if stored.is_empty() {
        return Imprint::Missing;
    }
    if product
        .iter()
        .any(|name| stored.iter().any(|other| same_imprint(name, other)))
    {
        Imprint::Same
    } else if product.iter().any(|name| {
        stored
            .iter()
            .any(|other| name.is_ascii() == other.is_ascii())
    }) {
        Imprint::Different
    } else {
        // `O'Reilly Japan` and `オライリー・ジャパン` cannot be compared.
        Imprint::Missing
    }
}

/// The registrant of a canonical Japanese ISBN-13. Japan ISBN Agency,
/// ISBN 利用の手引き 2025 年版, 出版者記号. The title digits are not part of it.
fn registrant(isbn: &str) -> Option<&str> {
    let digits = isbn.strip_prefix("9784")?;
    let width = match digits.get(..2)?.parse::<u8>().ok()? {
        0..=19 => 2,
        20..=69 => 3,
        70..=84 => 4,
        85..=89 => 5,
        90..=94 => 6,
        _ => 7,
    };
    digits.get(..width)
}

/// Reconcile a distributor-only credit after identifying the work. Require
/// either a joint credit, or an explicit distributor and a unique publishing
/// house on independent records within the same registrant.
pub(super) fn joint_imprint(books: &[Book], edition: &Edition, product: &[String]) -> bool {
    let Some(publisher) = edition.details.publisher.as_deref() else {
        return false;
    };
    let [isbn] = edition.isbns.as_slice() else {
        return false;
    };
    let Some(code) = registrant(isbn) else {
        return false;
    };
    let stored = imprints(publisher);
    let mut distributor = false;
    let mut house = false;
    let mut ambiguous = false;
    for other in books
        .iter()
        .filter(|book| book.archived_at.is_none())
        .flat_map(|book| &book.editions)
        .filter(|other| other.archived_at.is_none())
    {
        if !matches!(other.isbns.as_slice(), [id] if id != isbn && registrant(id) == Some(code)) {
            continue;
        }
        let Some(field) = other.details.publisher.as_deref() else {
            continue;
        };
        let names = imprints(field);
        let listed = names.iter().any(|name| product.contains(name));
        let recorded = names.iter().any(|name| stored.contains(name));
        if names.len() == 2 && listed && recorded {
            return true;
        }
        if field.contains("発売") {
            distributor |= recorded;
        } else if !recorded && !names.is_empty() {
            house |= listed;
            ambiguous |= !listed || names.len() != 1;
        }
    }
    distributor && house && !ambiguous
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum When {
    Unknown,
    /// Two years or more apart: another edition or printing.
    Far,
    /// More than a month and less than two years apart. A store and a catalogue mostly date one
    /// edition within a month, by its release and by its colophon, but a store may date it by
    /// another printing, so the gap alone does not tell another edition.
    Apart,
    /// A year apart, and one side states only the year.
    Near,
    /// A month apart.
    Adjacent,
    /// The same year, and one side states only the year, in its label or as the first of
    /// January, which a store gives for a release it dates by the year alone.
    Year,
    Month,
    Day,
}

impl When {
    pub(super) const fn points(self) -> i32 {
        match self {
            Self::Unknown | Self::Far | Self::Apart | Self::Near => 0,
            Self::Adjacent | Self::Year => 1,
            Self::Month => 2,
            Self::Day => 3,
        }
    }

    /// The dates rule the edition out.
    pub(super) const fn conflict(self) -> bool {
        matches!(self, Self::Far)
    }

    /// The dates set the books apart.
    pub(super) const fn distant(self) -> bool {
        matches!(self, Self::Far | Self::Apart)
    }

    /// The dates agree to the year or closer.
    pub(super) const fn dated(self) -> bool {
        matches!(self, Self::Year | Self::Month | Self::Day)
    }
}

fn year(date: &str) -> Option<i32> {
    date.get(..4)?.parse().ok()
}

fn years(product: i32, stored: i32) -> When {
    match (product - stored).abs() {
        0 => When::Year,
        1 => When::Near,
        _ => When::Far,
    }
}

/// The months from the start of the era to the month a `YYYY-MM-DD` date names.
fn months(date: &str) -> Option<i32> {
    Some(year(date)? * 12 + date.get(5..7)?.parse::<i32>().ok()?)
}

/// How the product's date agrees with the edition's date, or with the year of its label.
pub(super) fn when(date: Option<&str>, edition: &Edition) -> When {
    let Some(date) = date else {
        return When::Unknown;
    };
    if let Some(stored) = edition.details.published_on.as_deref().and_then(date_key) {
        return if stored == date {
            When::Day
        } else {
            match months(date)
                .zip(months(&stored))
                .map(|(a, b)| (a - b).abs())
            {
                None => When::Unknown,
                Some(0) => When::Month,
                Some(1) => When::Adjacent,
                Some(_)
                    if (date.ends_with("-01-01") || stored.ends_with("-01-01"))
                        && year(date) == year(&stored) =>
                {
                    When::Year
                }
                Some(apart) if apart < 24 => When::Apart,
                Some(_) => When::Far,
            }
        };
    }
    edition
        .label
        .as_deref()
        .map(folded)
        .and_then(|label| label_year(&label))
        .zip(year(date))
        .map_or(When::Unknown, |(stored, product)| years(product, stored))
}

/// The language other than Japanese a label names, as `英語版`. A label that names none is in
/// Japanese.
fn foreign_language(label: Option<&str>) -> Option<String> {
    let (head, _) = label?.split_once("語版")?;
    let name = key(head
        .rsplit(|c: char| c.is_whitespace() || SEPARATORS.contains(c))
        .next()?);
    (!name.is_empty() && name != "日本").then_some(name)
}

/// Whether two edition labels name different editions: different languages, numbers or years,
/// or the first edition and a revision.
pub(super) fn labels_conflict(product: Option<&str>, stored: Option<&str>) -> bool {
    let missing_extra = |one: Option<&str>, other: Option<&str>| {
        one.is_some_and(with_extra) && !other.is_some_and(|label| label.ends_with("特装版"))
    };
    if missing_extra(product, stored)
        || missing_extra(stored, product)
        || foreign_language(product) != foreign_language(stored)
    {
        return true;
    }
    let (Some(product), Some(stored)) = (product, stored) else {
        return false;
    };
    differ(ordinal(product), ordinal(stored))
        || differ(label_year(product), label_year(stored))
        || differ(season(product), season(stored))
        || distinct_editions(product, stored)
}
