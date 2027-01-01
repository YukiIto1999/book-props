//! Bibliographic text in one spelling whatever source it came from: products from the extension,
//! store pages, and the registration screen, and records from the National Diet Library, which is
//! the authority for the publisher, series, and classification of a book with an ISBN. The title
//! and authors the user keeps stay as they are, with the record's spelling kept beside them.

mod alternate;
mod authors;
mod classification;
mod lookup;
mod review;
mod series;
mod text;
mod title;
mod volume;
pub(crate) use volume::{
    heading_key, kanji_number, number as volume_number, same_heading, split_volume, volume_apart,
};

pub(crate) use authors::{author_key, author_keys, credited};
pub(crate) use classification::ndc_number;
pub use classification::{ndc_classes, ndc_section, ndc_subsection};
pub use lookup::plan_enrichment;
pub(crate) use lookup::{WrittenEdition, pending_lookup};
pub use review::plan_review;
pub(crate) use series::before_known_series;
pub(crate) use text::tidy_title;

use std::cmp::Reverse;

use book_props_statement::{Person, entry, people, record_people, tidy};

use crate::identity::title_edition;
use crate::model::{AuthorRole, CatalogueRecord, DescribedRecord, Details, Product, StatedNdc};
use crate::text::valid_month;

fn present(value: Option<&str>) -> Option<String> {
    value.map(tidy).filter(|value| !value.is_empty())
}

/// A month of publication in the stored spelling, `YYYY-MM`; a value that names a day, or no real
/// month, names none.
fn published_month(value: &str) -> Option<String> {
    let value = tidy(value);
    valid_month(&value).then_some(value)
}

/// The publication statements worth keeping beside the publisher: each distinct one in order, a
/// distributor keeping its `(発売)`; none when they say no more than the publisher alone.
fn issuers(statements: &[String], publisher: Option<&str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for statement in statements {
        let statement = tidy(statement);
        if !statement.is_empty() && !kept.contains(&statement) {
            kept.push(statement);
        }
    }
    if let [only] = kept.as_slice()
        && Some(only.as_str()) == publisher
    {
        kept.clear();
    }
    kept
}

/// The role stated beside an author list for one of its names.
fn stated_role<'a>(stated: &'a [AuthorRole], name: &str) -> Option<&'a str> {
    stated
        .iter()
        .find(|role| role.name == name)
        .map(|role| role.role.as_str())
}

/// The people an author list names, each with the role stated beside the list for that name.
fn with_roles(names: &[String], stated: &[AuthorRole]) -> Vec<Person> {
    names
        .iter()
        .map(|name| Person {
            name: name.clone(),
            role: stated_role(stated, name).map(str::to_owned),
        })
        .collect()
}

fn roles(people: &[Person]) -> Vec<AuthorRole> {
    people
        .iter()
        .filter_map(|person| {
            person.role.as_ref().map(|role| AuthorRole {
                name: person.name.clone(),
                role: role.clone(),
            })
        })
        .collect()
}

impl Product {
    /// The product in the stored spelling: authors split from their roles, a trailing series taken
    /// off the title when the product states that series, and, without a stated label, the edition
    /// a word of the title names.
    pub(crate) fn normalized(&self) -> Self {
        let people = people(&self.authors);
        let series = present(self.series.as_deref());
        let title = series::source_title(&self.title, series.as_deref());
        let label = present(self.label.as_deref()).or_else(|| title_edition(&title));
        let heading =
            volume::Heading::new(title, self.volume.as_deref(), self.part_title.as_deref());
        let publisher = present(self.details.publisher.as_deref());
        Self {
            title: heading.title,
            volume: heading.volume,
            part_title: heading.part_title,
            authors: people.iter().map(|person| person.name.clone()).collect(),
            isbns: self.isbns.clone(),
            identifiers: self.identifiers.clone(),
            work_isbns: self.work_isbns.clone(),
            work_references: self.work_references.clone(),
            label,
            details: Details {
                issuers: issuers(&self.details.issuers, publisher.as_deref()),
                published_month: self
                    .details
                    .published_month
                    .as_deref()
                    .and_then(published_month),
                publisher,
                ..self.details.clone()
            },
            series,
            classification: self.classification.as_deref().and_then(ndc_number),
            roles: roles(&people),
        }
    }

    /// The product as a store that sets the volume off from the title writes it, where
    /// [`volume::volume_apart`] finds one beside the other key.
    pub(crate) fn volume_apart(&self, other: &str) -> Option<Self> {
        let (title, part) = volume::volume_apart(&self.title, self.part_title.as_deref(), other)?;
        let heading = volume::Heading::new(title, self.volume.as_deref(), part);
        Some(Self {
            title: heading.title,
            volume: heading.volume,
            part_title: heading.part_title,
            ..self.clone()
        })
    }

    /// The people the product names, with their roles.
    pub(crate) fn people(&self) -> Vec<Person> {
        with_roles(&self.authors, &self.roles)
    }
}

/// A National Diet Library record in the stored spelling.
pub(crate) struct Described {
    pub(crate) title: String,
    volume: Option<String>,
    part_title: Option<String>,
    pub(crate) people: Vec<Person>,
    pub(crate) publisher: Option<String>,
    pub(crate) issuers: Vec<String>,
    pub(crate) published_month: Option<String>,
    pub(crate) label: Option<String>,
    pub(crate) series: Option<String>,
    pub(crate) classification: Option<String>,
}

/// The publisher of a record: the first one not marked as the distributor with `(発売)`.
fn publisher(publishers: &[String]) -> Option<String> {
    let tidied: Vec<String> = publishers.iter().map(|name| tidy(name)).collect();
    let distributor = |name: &&String| {
        name.ends_with("(発売)") || name.ends_with("(発売元)") || name.ends_with(" 発売")
    };
    tidied
        .iter()
        .find(|name| !distributor(name))
        .or_else(|| tidied.first())
        .map(|name| {
            name.trim_end_matches("(発売)")
                .trim_end_matches("(発売元)")
                .trim()
                .to_owned()
        })
        .filter(|name| !name.is_empty())
}

/// The NDC number of a record: the readable one of the newest NDC edition it states, a number
/// whose edition the record does not name coming last, and the first of equals.
fn classification(stated: &[StatedNdc]) -> Option<String> {
    stated
        .iter()
        .filter_map(|entry| Some((entry.edition, ndc_number(&entry.number)?)))
        .min_by_key(|(edition, _)| Reverse(*edition))
        .map(|(_, number)| number)
}

pub(crate) fn describe(record: &CatalogueRecord) -> Described {
    let series = record.series.iter().find_map(|name| present(Some(name)));
    let heading = volume::Heading::new(
        series::source_title(&record.title, series.as_deref()),
        record.volume.as_deref(),
        record.part_title.as_deref(),
    );
    let publisher = publisher(&record.publishers);
    Described {
        title: heading.title,
        volume: heading.volume,
        part_title: heading.part_title,
        people: record_people(&record.creators, record.statement.as_deref()),
        issuers: issuers(&record.publishers, publisher.as_deref()),
        published_month: record.published_month.as_deref().and_then(published_month),
        publisher,
        label: present(record.edition.as_deref())
            .or_else(|| present(record.volume.as_deref()).filter(|v| volume::is_edition(v))),
        series,
        classification: classification(&record.ndc),
    }
}

/// Author entries with one person each, from entries that may name several, for the registration
/// screen: a name carries the role the book is saved with, as in `島田 浩二 (訳)`.
#[must_use]
pub fn author_entries(authors: &[String]) -> Vec<String> {
    people(authors).iter().map(entry).collect()
}

/// A National Diet Library record in the stored spelling, for the registration screen.
#[must_use]
pub fn describe_record(record: &CatalogueRecord) -> DescribedRecord {
    let described = describe(record);
    DescribedRecord {
        title: described.title,
        volume: described.volume,
        part_title: described.part_title,
        authors: described.people.iter().map(entry).collect(),
        publisher: described.publisher,
        issuers: described.issuers,
        published_month: described.published_month,
        label: described.label,
        series: described.series,
        classification: described.classification,
    }
}

#[cfg(test)]
mod tests {
    use super::{describe_record, published_month, publisher};
    use crate::model::{CatalogueRecord, Details, Product, StatedNdc};

    fn texts(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn keeps_the_publisher_and_drops_the_distributor() {
        assert_eq!(
            publisher(&texts(&["オライリー・ジャパン", "オーム社 (発売)"])).as_deref(),
            Some("オライリー・ジャパン")
        );
        assert_eq!(
            publisher(&texts(&["KADOKAWA (発売)"])).as_deref(),
            Some("KADOKAWA")
        );
        for distributor in ["オーム社 (発売)", "日販 (発売元)", "オーム社 発売"] {
            assert_eq!(
                publisher(&texts(&[distributor, "オライリー・ジャパン"])).as_deref(),
                Some("オライリー・ジャパン"),
                "{distributor} is the distributor even when listed first"
            );
        }
        assert_eq!(publisher(&[]), None);
    }

    #[test]
    fn describes_a_record_in_the_stored_spelling() {
        let record = CatalogueRecord {
            volume: None,
            part_title: None,
            title: "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック"
                .to_owned(),
            creators: texts(&["Boswell, Dustin", "Foucher, Trevor", "角, 征典"]),
            statement: Some("Dustin Boswell, Trevor Foucher 著,角征典 訳".to_owned()),
            publishers: texts(&["オライリー・ジャパン", "オーム社 (発売)"]),
            published_month: Some(" 2012-06".to_owned()),
            series: texts(&["THEORY/IN/PRACTICE"]),
            edition: None,
            ndc: vec![StatedNdc {
                edition: Some(9),
                number: "007.64".to_owned(),
            }],
        };
        let described = describe_record(&record);
        assert_eq!(
            described.authors,
            ["Dustin Boswell", "Trevor Foucher", "角 征典 (訳)"]
        );
        assert_eq!(described.publisher.as_deref(), Some("オライリー・ジャパン"));
        assert_eq!(
            described.issuers,
            ["オライリー・ジャパン", "オーム社 (発売)"]
        );
        assert_eq!(described.published_month.as_deref(), Some("2012-06"));
        assert_eq!(described.series.as_deref(), Some("THEORY/IN/PRACTICE"));
        assert_eq!(described.classification.as_deref(), Some("007.64"));
    }

    #[test]
    fn keeps_a_volume_beside_another_number_or_an_edition() {
        for (title, volume, heading, kept, label) in [
            // A number of the title is no volume beside the one in the field.
            ("Windows 11", "上", "Windows 11 (上)", "上", None),
            ("Windows 11", "11", "Windows 11", "11", None),
            // The field may give the edition, and the title the volume.
            (
                "設計入門 下",
                "改訂版",
                "設計入門 下 改訂版",
                "下",
                Some("改訂版"),
            ),
            (
                "設計入門 下",
                "2019年版",
                "設計入門 下 2019年版",
                "下",
                Some("2019年版"),
            ),
        ] {
            let described = describe_record(&CatalogueRecord {
                title: title.to_owned(),
                volume: Some(volume.to_owned()),
                part_title: None,
                creators: Vec::new(),
                statement: None,
                publishers: Vec::new(),
                published_month: None,
                series: Vec::new(),
                edition: None,
                ndc: Vec::new(),
            });
            assert_eq!(described.title, heading);
            assert_eq!(described.volume.as_deref(), Some(kept), "{heading}");
            assert_eq!(described.label.as_deref(), label, "{heading}");
        }
    }

    #[test]
    fn keeps_the_publication_statements_only_when_they_say_more_than_the_publisher() {
        let issuers = |publishers: &[&str]| {
            describe_record(&CatalogueRecord {
                title: "十戒".to_owned(),
                volume: None,
                part_title: None,
                creators: Vec::new(),
                statement: None,
                publishers: texts(publishers),
                published_month: None,
                series: Vec::new(),
                edition: None,
                ndc: Vec::new(),
            })
            .issuers
        };
        assert!(issuers(&["講談社"]).is_empty());
        assert!(issuers(&["講談社 ", "講談社"]).is_empty());
        assert!(issuers(&[]).is_empty());
        assert_eq!(issuers(&["KADOKAWA (発売)"]), ["KADOKAWA (発売)"]);
        assert_eq!(
            issuers(&["日販  (発売元)", "ＫＡＤＯＫＡＷＡ"]),
            ["日販 (発売元)", "KADOKAWA"]
        );
    }

    #[test]
    fn reads_a_month_of_publication_and_nothing_finer_or_coarser() {
        for (written, month) in [
            ("2012-06", Some("2012-06")),
            (" 2012-12 ", Some("2012-12")),
            ("２０１２－０６", Some("2012-06")),
            ("2012-6", None),
            ("2012-13", None),
            ("2012-00", None),
            ("2012-06-15", None),
            ("2012", None),
            ("12-06", None),
            ("2012-006", None),
            ("", None),
        ] {
            assert_eq!(published_month(written).as_deref(), month, "{written}");
        }
    }

    #[test]
    fn takes_the_number_of_the_newest_ndc_edition() {
        let stated = |entries: &[(Option<u32>, &str)]| CatalogueRecord {
            volume: None,
            part_title: None,
            title: "十戒".to_owned(),
            creators: Vec::new(),
            statement: None,
            publishers: Vec::new(),
            published_month: None,
            series: Vec::new(),
            edition: None,
            ndc: entries
                .iter()
                .map(|(edition, number)| StatedNdc {
                    edition: *edition,
                    number: (*number).to_owned(),
                })
                .collect(),
        };
        let chosen =
            |entries: &[(Option<u32>, &str)]| describe_record(&stated(entries)).classification;
        assert_eq!(
            chosen(&[(Some(9), "913.8"), (Some(10), "913.6")]).as_deref(),
            Some("913.6")
        );
        assert_eq!(
            chosen(&[(Some(10), "Y84"), (Some(9), "913.8")]).as_deref(),
            Some("913.8")
        );
        assert_eq!(chosen(&[(Some(8), "389")]).as_deref(), Some("389"));
        assert_eq!(
            chosen(&[(None, "389.1"), (Some(6), "389")]).as_deref(),
            Some("389")
        );
        assert_eq!(chosen(&[(None, "389.1")]).as_deref(), Some("389.1"));
        assert_eq!(chosen(&[]), None);
    }

    #[test]
    fn normalises_a_product_from_a_store() {
        let product = Product {
            volume: None,
            part_title: None,
            title: "はじめての言語ゲーム (講談社現代新書 2004)".to_owned(),
            authors: texts(&["島田 浩二（翻訳）", "トレバ-・フォシェ"]),
            isbns: texts(&["9784062880046"]),
            identifiers: Vec::new(),
            work_isbns: Vec::new(),
            work_references: Vec::new(),
            label: Some("　".to_owned()),
            details: Details {
                publisher: Some("オライリー・ジャパン ".to_owned()),
                ..Details::default()
            },
            series: Some("講談社現代新書 ; 2004".to_owned()),
            classification: Some("１６１．１".to_owned()),
            roles: Vec::new(),
        }
        .normalized();
        assert_eq!(product.title, "はじめての言語ゲーム");
        assert_eq!(product.authors, ["島田 浩二", "トレバー・フォシェ"]);
        assert_eq!(product.roles.len(), 1);
        assert_eq!(product.label, None);
        assert_eq!(
            product.details.publisher.as_deref(),
            Some("オライリー・ジャパン")
        );
        assert_eq!(product.classification.as_deref(), Some("161.1"));
    }

    #[test]
    fn normalises_the_issuers_and_month_of_a_product() {
        let normalized = |publisher: &str, issuers: &[&str], month: &str| {
            Product {
                volume: None,
                part_title: None,
                title: "リーダブルコード".to_owned(),
                authors: Vec::new(),
                isbns: Vec::new(),
                identifiers: Vec::new(),
                work_isbns: Vec::new(),
                work_references: Vec::new(),
                label: None,
                details: Details {
                    publisher: Some(publisher.to_owned()),
                    issuers: texts(issuers),
                    published_month: Some(month.to_owned()),
                    ..Details::default()
                },
                series: None,
                classification: None,
                roles: Vec::new(),
            }
            .normalized()
            .details
        };
        let details = normalized(
            "オライリー・ジャパン ",
            &[" オライリー・ジャパン", "オーム社  (発売)"],
            " 2012-06 ",
        );
        assert_eq!(details.publisher.as_deref(), Some("オライリー・ジャパン"));
        assert_eq!(details.issuers, ["オライリー・ジャパン", "オーム社 (発売)"]);
        assert_eq!(details.published_month.as_deref(), Some("2012-06"));
        let details = normalized("講談社", &["講談社 "], "2012-06-15");
        assert!(details.issuers.is_empty());
        assert_eq!(details.published_month, None);
    }
}
