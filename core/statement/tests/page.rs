//! The people a store page names, as the extension passes them on to the Vault.

use book_props_statement::{PageCredit, Person, page_authors, people};

/// The author entries of a page that writes each name with the words beside it, if any.
fn authors(credits: &[(&str, &str)]) -> Vec<String> {
    let credits: Vec<PageCredit> = credits
        .iter()
        .map(|(name, role)| PageCredit {
            name: (*name).to_owned(),
            role: (!role.is_empty()).then(|| (*role).to_owned()),
            inverted: false,
        })
        .collect();
    page_authors(&credits)
}

/// The author entry of a name on a page that turns names around.
fn turned(name: &str) -> String {
    page_authors(&[PageCredit {
        name: name.to_owned(),
        role: None,
        inverted: true,
    }])
    .join("; ")
}

/// Names of one person or group, each with a mark or an ending that means something else elsewhere.
const NAMES: [&str; 12] = [
    "Kent Beck",
    "Simon & Schuster",
    "F.E.A.R.",
    "角訳",
    "亀井編",
    "佐々木 文",
    "谷川俊太郎 文",
    "翔企画",
    "藤岡弘、",
    "クヌース、D.E.",
    "「スピン/spin」編集部",
    "エミヤ〔オルタ〕",
];

#[test]
fn a_role_set_apart_from_a_name_leaves_the_name_whole() {
    for name in NAMES {
        for (words, role) in [
            ("(翻訳)", Some("訳")),
            ("監修・翻訳", Some("監修・訳")),
            ("〔ほか〕編", Some("編")),
            ("著", None),
            ("音楽", None),
        ] {
            assert_eq!(
                people(&authors(&[(name, words)])),
                [Person {
                    name: name.to_owned(),
                    role: role.map(str::to_owned),
                }],
                "{name} + {words}"
            );
        }
    }
}

#[test]
fn a_role_left_at_the_end_of_a_name_joins_the_ones_beside_it() {
    for (name, words, entry) in [
        ("村上春樹訳", "著", "村上春樹 (訳)"),
        ("角征典 訳", "監修", "角征典 (訳・監修)"),
        ("青山しおり・編", "編", "青山しおり (編)"),
        ("講談社 編", "著", "講談社 (編)"),
        ("斎藤孝訳・責任編集", "著", "斎藤孝 (訳・責任編集)"),
        ("Robert C. Martin著", "翻訳", "Robert C. Martin (訳)"),
        (
            "山田太郎編、鈴木一郎訳",
            "著",
            "山田太郎 (編); 鈴木一郎 (訳)",
        ),
    ] {
        assert_eq!(
            authors(&[(name, words)]).join("; "),
            entry,
            "{name} + {words}"
        );
    }
}

#[test]
fn a_name_says_the_role_a_page_leaves_open() {
    for beside in ["", "その他", "(Other Contributor)"] {
        assert_eq!(authors(&[("角征典 訳", beside)]), ["角征典 (訳)"]);
        assert_eq!(authors(&[("水原 文", beside)]), ["水原 文"]);
    }
    assert_eq!(
        authors(&[("山田 太郎(監修)", "翻訳")]),
        ["山田 太郎 (監修・訳)"]
    );
}

#[test]
fn a_page_names_each_person_once() {
    assert_eq!(
        authors(&[
            ("りぃん", "原作"),
            ("安田均、水野良ほか", "監修"),
            ("-", "著"),
            ("", "イラスト"),
            ("りぃん", "イラスト"),
        ]),
        ["りぃん (原作・イラスト)", "安田均 (監修)", "水野良 (監修)"]
    );
}

#[test]
fn a_name_a_page_turns_around_reads_as_a_book_prints_it() {
    for (written, name) in [
        ("Thomas,David", "David Thomas"),
        ("雅章, 村上", "村上 雅章"),
        ("カール,エリック", "エリック・カール"),
        ("マーチン，ロバート・Ｃ．", "ロバート・C・マーチン"),
        ("ローリング，Ｊ．Ｋ．", "J.K.ローリング"),
        (
            "ブルック＝ヒッチング，エドワード",
            "エドワード・ブルック=ヒッチング",
        ),
        ("SNE, グループ", "グループ SNE"),
        // What stays behind a name does so wherever the page writes it.
        ("マーチン,Jr.,ビル", "ビル・マーチン Jr."),
        ("Smith, John, 3", "John Smith 3"),
        // Anything but two parts is not a name turned around.
        ("角 征典", "角 征典"),
        ("Acme, Inc.", "Acme, Inc."),
        ("Smith, John, Sir", "Smith, John, Sir"),
    ] {
        assert_eq!(turned(written), name);
    }
    assert_eq!(authors(&[("Thomas,David", "")]), ["Thomas,David"]);
}

/// The Vault reads an entry again when it saves the book, so whatever a page writes, the entry must
/// name the same person with the same role.
#[test]
fn an_entry_reads_back_as_itself() {
    let names = [
        "",
        ".",
        "ほか",
        "監修",
        "山田太郎",
        "佐々木 文",
        "藤岡弘、",
        "クヌース",
        "D.E.",
        "F.E.A.R.",
        "「スピン/spin」編集部",
    ];
    for first in names {
        for mark in ["", "/", "&", "、", ":"] {
            for second in names {
                for ending in ["", "(訳)", " 訳", "/〔ほか〕編", "(その他)", "ほか"] {
                    let written = format!("{first}{mark}{second}{ending}");
                    for beside in ["", "監修・翻訳", "著"] {
                        let entries = authors(&[(&written, beside)]);
                        let alone: Vec<(&str, &str)> =
                            entries.iter().map(|entry| (entry.as_str(), "")).collect();
                        assert_eq!(authors(&alone), entries, "{written} + {beside}");
                    }
                }
            }
        }
    }
}
