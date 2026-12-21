use book_props_vault::{
    CatalogRequest, EditionIdentifier, inspect, normalize_isbns, valid_identifier_list,
};
use serde_json::{Value, json};

fn catalog() -> Value {
    json!([{ "id": "book", "title": "設計入門", "authors": ["山田 太郎"], "wanted": true,
        "editions": [
            {"id": "first", "label": "初版", "owned": true, "isbns": ["9780306406157", "9780131103627"]},
            {"id": "second", "label": "改訂新版", "owned": false, "isbns": ["9780201633610"]}
        ]
    }])
}

fn request(action: &str, evidence: Value, books: Value) -> Value {
    decide(action, evidence, books, None)
}

fn decide(action: &str, evidence: Value, mut books: Value, selection: Option<Value>) -> Value {
    // Matching ignores purchase receipts and pending moves; the stored books carry none here.
    for book in books.as_array_mut().expect("books") {
        book["appliedPurchases"] = json!([]);
    }
    let mut input = json!({ "action": action, "product": evidence, "books": books });
    if let Some(selection) = selection {
        input["selection"] = selection;
    }
    let input: CatalogRequest = serde_json::from_value(input).expect("decode catalog request");
    serde_json::to_value(inspect(&input)).expect("encode outcome")
}

#[test]
fn isbns_are_canonical_isbn13_without_duplicates_or_name_the_first_invalid_input() {
    let isbns = |values: &[&str]| {
        let values: Vec<String> = values.iter().map(|value| (*value).to_owned()).collect();
        serde_json::to_value(normalize_isbns(&values)).expect("encode isbns")
    };
    assert_eq!(
        isbns(&["0-13-110362-8", "978-0131103627", " 080442957X "]),
        json!({"kind":"valid", "values":["9780131103627", "9780804429573"]})
    );
    assert_eq!(isbns(&[]), json!({"kind":"valid", "values":[]}));
    assert_eq!(
        isbns(&["9780306406157", "9780306406158", "x"]),
        json!({"kind":"invalid", "input":"9780306406158"})
    );
}

#[test]
fn a_referenced_work_distinguishes_identical_catalogue_titles_but_not_editions() {
    let books = json!([
        {"id":"one","title":"設計入門","authors":["山田"],"wanted":false,
         "editions":[{"id":"a","owned":true,"label":"改訂版","isbns":["9780306406157"]}]},
        {"id":"two","title":"設計入門","authors":["山田"],"wanted":false,
         "editions":[{"id":"b","owned":false,"wanted":true,"label":"改訂版","isbns":["9780131103627"]}]}
    ]);
    let mut page = json!({"title":"設計入門 (2)","authors":["山田","佐藤(イラスト)"],
        "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}],
        "workReferences":[{"kind":"amazonAsin","value":"0131103628"}]});
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["bookId"], "two");
    assert_eq!(found["unknownWish"], true);
    assert_eq!(found["editionId"], Value::Null);
    assert_eq!(
        request("purchase", page.clone(), books.clone())["decision"]["kind"],
        "chooseEdition"
    );
    page["label"] = json!("改訂版");
    let chosen = request("purchase", page.clone(), books.clone());
    assert_eq!(chosen["editionId"], "b");
    assert_eq!(chosen["wanted"], true);
    assert_eq!(
        chosen["decision"]["editionPatch"]["identifiers"],
        page["identifiers"]
    );
    assert_eq!(chosen["isbns"], json!([]));
    page["workIsbns"] = json!(["9780306406157"]);
    for action in ["inspect", "purchase", "setWish"] {
        assert_eq!(
            request(action, page.clone(), books.clone())["decision"]["kind"],
            "conflictingEvidence"
        );
    }
}

#[test]
fn a_repeated_series_or_imprint_after_a_volume_preserves_the_print_reference() {
    for (title, volume, part, listing, wrong) in [
        (
            "冒険ルールブック 1",
            "1",
            None,
            "冒険ルールブック(1) 冒険ルールブック (冒険文庫)",
            "冒険ルールブック(2) 冒険ルールブック (冒険文庫)",
        ),
        (
            "冒険ルールブック Ⅱ",
            "Ⅱ",
            None,
            "冒険ルールブックII 冒険ルールブック (冒険文庫)",
            "冒険ルールブックIII 冒険ルールブック (冒険文庫)",
        ),
        (
            "冒険クイズ 2",
            "2",
            Some("竜の城"),
            "冒険クイズ2 竜の城 (冒険文庫)",
            "冒険クイズ3 竜の城 (冒険文庫)",
        ),
    ] {
        let books = json!([{"id":"a","title":title,"volume":volume,"partTitle":part,"authors":["山田"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"]}]}]);
        for (name, expected) in [(listing, true), (wrong, false)] {
            let page = json!({"title":name,"authors":["山田"],"workIsbns":["9780306406157"]});
            let found = request("inspect", page, books.clone());
            assert_eq!(found["editionId"] == "copy", expected, "{name}: {found}");
        }
    }
}

#[test]
fn volume_spelling_is_independent_of_the_edition_and_the_source() {
    for stored in [
        json!({"title":"設計入門","volume":"第2巻", "partTitle":"実践編"}),
        json!({"title":"設計入門 Ⅱ : 実践編"}),
    ] {
        let mut books = catalog();
        books[0]
            .as_object_mut()
            .unwrap()
            .extend(stored.as_object().unwrap().clone());
        for name in ["第2巻", "Vol.2", "VOL. 02", "Ⅱ", "II", "(2)", "第二巻"] {
            let page =
                json!({"title":format!("設計入門 {name} : 実践編"), "authors":["山田 太郎"]});
            assert_eq!(
                request("inspect", page, books.clone())["bookId"],
                "book",
                "{name}"
            );
        }
        for name in [
            "第3巻 : 実践編",
            "第2版 : 実践編",
            "Ⅱ : 理論編",
            "Vol.20 : 実践編",
        ] {
            let page = json!({"title":format!("設計入門 {name}"),"authors":["山田 太郎"]});
            assert_eq!(
                request("inspect", page, books.clone())["bookId"],
                Value::Null,
                "{name}"
            );
        }
    }
}

#[test]
fn a_number_inside_a_named_volume_is_still_a_volume_marker() {
    let mut books = catalog();
    books[0]["volume"] = json!("総集編[7]");
    for (title, expected) in [
        ("設計入門 総集編[7]", json!("book")),
        ("設計入門 総集編[8]", Value::Null),
    ] {
        let page = json!({"title":title, "authors":["山田 太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn uncoded_listings_reconcile_joint_credits_and_imprints_only_on_inspection() {
    let books = json!([{"id":"a","title":"冒険の手引き (探検文庫)","authors":["山田","探検会"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    let mut page =
        json!({"title":"冒険の手引き","authors":["山田と探検会"],"details":{"publisher":"北社"}});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    assert_ne!(
        request("purchase", page.clone(), books.clone())["editionId"],
        "copy"
    );
    page["details"]["publisher"] = json!("南社");
    assert_ne!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    page["details"]["publisher"] = json!("北社");
    page["authors"] = json!(["山田と別人"]);
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn omitted_embedded_part_still_requires_the_same_volume() {
    let books = json!([{"id":"a","title":"資料事典 第17巻 索引","volume":"第17巻","partTitle":"索引","authors":["編集会"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (title, expected) in [
        ("資料事典 (17)", true),
        ("資料事典 (1)", false),
        ("資料事典", false),
        ("資料事典 (17) 補遺", false),
    ] {
        let page = json!({"title":title,"authors":["編集会"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"] == "a",
            expected,
            "{title}"
        );
    }
}

#[test]
fn manufacturer_and_model_can_name_a_book_but_not_a_revision() {
    let book = json!({"id":"a","title":"冒険の世界 竜の宝物庫","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"label":"第5版","isbns":[],"details":{"publisher":"北社"}}]});
    let page = json!({"title":"北社(North) 冒険の世界 竜の宝物庫 RPG 北社 A1234"});
    let found = request("inspect", page.clone(), json!([book]));
    assert_eq!(found["bookId"], "a");
    assert_eq!(found["ownership"], "unknownEdition");
    let mut other = book.clone();
    other["id"] = json!("b");
    assert_eq!(
        request("inspect", page, json!([book, other]))["ownership"],
        "undetermined"
    );
    let next = json!({"title":"北社(North) 冒険の世界 竜の宝物庫 2 RPG 北社 A1234"});
    assert_eq!(
        request("inspect", next, json!([book]))["ownership"],
        "unowned"
    );
}

#[test]
fn revision_year_and_imprint_distinguish_a_revised_listing_from_the_original() {
    let original = json!({"id":"old","title":"戦術の手引き","authors":["山田","佐藤"],"wanted":false,
        "editions":[{"id":"first","owned":true,"label":"改訂前","isbns":[],"details":{"publisher":"北社"}}]});
    let mut revised = original.clone();
    revised["id"] = json!("new");
    revised["editions"][0]["label"] = json!("改訂版（2020年）");
    let mut page = json!({"title":"戦術の手引き (戦略文庫)","authors":["山田"],"label":"改訂版","details":{"publisher":"北社","publishedOn":"2020-05-01"}});
    assert_eq!(
        request("inspect", page.clone(), json!([original]))["ownership"],
        "otherEdition"
    );
    for books in [json!([original, revised]), json!([revised, original])] {
        let result = request("inspect", page.clone(), books);
        assert_eq!(result["bookId"], "new");
        assert_eq!(result["ownership"], "sameEdition");
    }
    page["details"]["publishedOn"] = json!("2022-05-01");
    assert_ne!(
        request("inspect", page, json!([revised]))["ownership"],
        "sameEdition"
    );
}

#[test]
fn system_and_distributor_wrappers_do_not_prove_edition_or_hide_other_volumes() {
    let books = json!([{"id":"a","title":"冒険RPG 海底の迷宮","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("北社 海底の迷宮 ドラゴンの世界TRPG", true),
        ("北社 海底の迷宮 2 ドラゴンの世界TRPG", false),
        ("南社 海底の迷宮 ドラゴンの世界TRPG", false),
    ] {
        let outcome = request("inspect", json!({"title":title}), books.clone());
        assert_eq!(outcome["bookId"] == "a", expected, "{title}");
        assert_ne!(outcome["ownership"], "sameEdition");
    }
    let set = json!([{"id":"s","title":"物語の世界 3冊セット","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"label":"2021年版（南社発売）","isbns":[],"details":{"publisher":"北社"}}]}]);
    for (publisher, expected) in [("南社", true), ("別社", false)] {
        let page = json!({"title":"物語の世界 ルールブック","authors":["山田"],"details":{"publisher":publisher,"publishedOn":"2021-10-01"}});
        let outcome = request("inspect", page, set.clone());
        assert_eq!(outcome["bookId"] == "s", expected);
        assert_ne!(outcome["ownership"], "sameEdition");
    }
}

#[test]
fn a_named_catalogue_volume_matches_its_spelling_but_not_the_base_title() {
    let mut books = catalog();
    books[0]["volume"] = json!("実践編");
    for (title, expected) in [
        ("設計入門 実践編", json!("book")),
        ("設計入門 入門編", Value::Null),
        ("設計入門", Value::Null),
    ] {
        let page = json!({"title":title, "authors":["山田 太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn a_numbered_listing_can_omit_a_catalogue_part_but_not_change_it() {
    let mut books = catalog();
    books[0]["title"] = json!("設計入門 2");
    books[0]["volume"] = json!("2");
    books[0]["partTitle"] = json!("実践編");
    for (title, expected) in [
        ("設計入門 2", json!("book")),
        ("設計入門 第2巻", json!("book")),
        ("設計入門", Value::Null),
        ("設計入門 3", Value::Null),
        ("設計入門 2 : 理論編", Value::Null),
    ] {
        let page = json!({"title":title, "authors":["山田 太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn recording_a_volume_already_in_the_title_keeps_the_same_identifier_free_match() {
    for (title, volume) in [
        ("物語 RED", "RED"),
        ("物語 : 霧の城 : 上", "上"),
        ("ルールブック2 (文庫)", "2"),
        ("物語 Vol.04(特典付き)", "Vol.04"),
    ] {
        let mut books = catalog();
        books[0]["title"] = json!(title);
        books[0]["volume"] = json!(volume);
        let page = json!({"title":title,"authors":["山田 太郎"]});
        assert_eq!(request("inspect", page, books)["bookId"], "book", "{title}");
    }
    let mut books = catalog();
    books[0]["title"] = json!("1Q84");
    books[0]["volume"] = json!("1");
    let page = json!({"title":"1Q84","authors":["山田 太郎"]});
    assert_eq!(request("inspect", page, books)["bookId"], Value::Null);
}

#[test]
fn references_neither_override_volume_numbers_nor_replace_the_products_own_identifier() {
    let mut books = catalog();
    let mut page = json!({"title":"設計入門 10","authors":["山田太郎"],"workIsbns":["0306406152"]});
    books[0]["title"] = json!("設計入門 1");
    assert_eq!(
        request("purchase", page.clone(), books.clone())["decision"]["kind"],
        "conflictingEvidence"
    );
    for (stored, listing) in [
        ("入門 (上)", "入門 (下)"),
        ("入門 Ⅰ", "入門 Ⅱ"),
        ("入門 (1)", "入門 (2)"),
    ] {
        let mut other = books.clone();
        other[0]["title"] = json!(stored);
        page["title"] = json!(listing);
        assert_eq!(
            request("purchase", page.clone(), other)["decision"]["kind"],
            "conflictingEvidence"
        );
    }
    page["title"] = json!("設計入門 1");
    page["isbns"] = json!(["9780201633610"]);
    assert_eq!(request("inspect", page, books)["editionId"], "second");
}

#[test]
fn a_catalogue_series_code_may_be_absent_but_another_volume_or_subtitle_stays_distinct() {
    let mut books = catalog();
    books[0]["title"] = json!("設計入門 : 基礎");
    books[0]["editions"][0]["series"] = json!([{"isbn":"9780306406157","name":"技術文庫 ; 123"}]);
    for (title, expected) in [
        ("設計入門 ～基礎～ (技術文庫)", "unknownEdition"),
        ("設計入門 ～発展～ (技術文庫)", "unowned"),
        ("設計入門 ～基礎～ (技術文庫 124)", "unowned"),
        ("設計入門 (上) ～基礎～ (技術文庫)", "unowned"),
    ] {
        let page = json!({"title":title,"authors":["山田太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn independent_evidence_can_resolve_incomplete_credits_but_cannot_authorize_a_write() {
    let edition = json!({"id":"e","owned":true,"isbns":[],"details":{"publisher":"北社","publishedOn":"2024-03-02"}});
    let mut books = json!([{"id":"work","title":"図解","authors":["山田","田中"],"wanted":false,"editions":[edition]}]);
    let mut page = json!({"title":"図解","authors":["田中"],"details":{"publisher":"北社","publishedOn":"2024-03-02"}});
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["ownership"], "sameEdition");
    assert_eq!(
        found["reasons"],
        json!([
            "title",
            "partialAuthors",
            "publisher",
            "sameDay",
            "inferredBook",
            "inferredEdition"
        ])
    );
    for action in ["purchase", "setWish", "recordOwnership", "cancelOwnership"] {
        assert_eq!(
            request(action, page.clone(), books.clone())["decision"]["kind"],
            "chooseBook"
        );
    }
    let mut other = edition.clone();
    other["id"] = json!("other");
    other["details"]["publishedOn"] = json!("2024-03-10");
    books[0]["editions"] = json!([edition, other]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    books[0]["editions"][1]["details"]["publishedOn"] = json!("2010-01-01");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "e"
    );
    books[0]["editions"][0]["details"]["publisher"] = json!("南社");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["decision"]["kind"],
        "chooseBook"
    );
    page["authors"] = json!(["鈴木"]);
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn book_margin_is_independent_of_order_and_repeated_weak_evidence() {
    let book = |id: &str, date: &str| {
        json!({"id":id,"title":"冒険","authors":["山田","佐藤"],"wanted":false,
        "editions":[{"id":"e","owned":true,"isbns":[],"details":{"publisher":"北社","publishedOn":date}}]})
    };
    let page = json!({"title":"冒険","authors":["山田"],"details":{"publisher":"北社","publishedOn":"2020-03-01"}});
    let best = book("best", "2020-03-01");
    for date in ["2020-03-01", "2020-03-02", "2021-03-01"] {
        let other = book("other", date);
        for books in [json!([best, other]), json!([other, best])] {
            let found = request("inspect", page.clone(), books);
            if date == "2021-03-01" {
                assert_eq!(found["bookId"], "best");
            } else {
                assert_eq!(found["decision"]["kind"], "chooseBook");
            }
        }
    }
}

#[test]
fn spelling_edits_only_suggest_a_book_and_volume_conflicts_veto_an_identifier() {
    let mut books = catalog();
    books[0]["title"] = json!("実践ソフトウェア設計入門 1");
    for title in [
        "実践ソフトウエア設計入門 1",
        "実践ソフトウア設計入門 1",
        "実践ソフトウェアア設計入門 1",
    ] {
        let page = json!({"title":title,"authors":["山田太郎"]});
        assert_eq!(
            request("inspect", page.clone(), books.clone())["decision"]["kind"],
            "chooseBook"
        );
        assert_eq!(
            request("purchase", page, books.clone())["decision"]["kind"],
            "chooseBook"
        );
    }
    let mut page = json!({"title":"実践ソフトウェア設計入門 2","authors":["山田太郎"]});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unowned"
    );
    page["isbns"] = json!(["9780306406157"]);
    assert_eq!(
        request("inspect", page, books)["decision"]["kind"],
        "conflictingEvidence"
    );
}

#[test]
fn qualified_dated_editions_still_distinguish_later_reissues() {
    let page = json!({"title":"図録","authors":["山田"],"isbns":["9780306406157"],"details":{"publisher":"北社","publishedOn":"2024-02-03"}});
    for (label, expected) in [
        ("2005年版（図録）", "otherEdition"),
        ("2020年版（書苑新社発売）", "otherEdition"),
        ("2005年版の増刷", "unknownEdition"),
    ] {
        let books = json!([{"id":"work","title":"図録","authors":["山田"],"wanted":false,"editions":[{"id":"old","label":label,"owned":true,"isbns":[],"details":{"publisher":"南社"}}]}]);
        assert_eq!(
            request("inspect", page.clone(), books)["ownership"],
            expected
        );
    }
}

#[test]
fn a_sequel_catalogued_without_its_volume_does_not_claim_the_original_or_its_reissue() {
    let sequel = json!({"id":"sequel","title":"変な家","authors":["雨穴"],"wanted":false,
        "editions":[{"id":"two","owned":true,"isbns":["9784864109826"]}]});
    let original = json!({"id":"original","title":"変な家","authors":["雨穴"],"wanted":false,
        "editions":[{"id":"one","owned":true,"isbns":["9784864108454"]}]});
    for (asin, related, label) in [
        ("4864108455", "4864109931", None),
        ("4864109931", "4864108455", Some("あとがき追加収録")),
        ("B0CTGYNSQ4", "4864108455", Some("あとがき追加収録")),
    ] {
        let page = json!({"title":"変な家","authors":["雨穴"],"label":label,
            "identifiers":[{"kind":"amazonAsin","value":asin}],
            "workReferences":[{"kind":"amazonAsin","value":related}]});
        for action in ["inspect", "purchase", "setWish"] {
            let result = request(action, page.clone(), json!([sequel]));
            assert_eq!(result["ownership"], "undetermined");
            assert_eq!(result["decision"]["kind"], "chooseBook");
            assert_eq!(result["bookId"], Value::Null);
        }
        let found = request("inspect", page, json!([sequel, original]));
        assert_eq!(found["bookId"], "original");
        assert_eq!(
            found["ownership"],
            if label.is_none() {
                "sameEdition"
            } else {
                "otherEdition"
            }
        );
    }
}

#[test]
fn an_unlinked_work_number_is_not_proof_that_a_title_is_new() {
    let books = catalog();
    let mut page = json!({"title":"設計入門","authors":["山田太郎"],"isbns":["9780262033848"],
        "workIsbns":["9784873115658"]});
    let pending = request("purchase", page.clone(), books.clone());
    assert_eq!(
        pending["decision"],
        json!({"kind":"chooseBook","bookIds":["book"],"newBook":true})
    );
    assert_eq!(
        decide(
            "purchase",
            page.clone(),
            books.clone(),
            Some(json!({"bookId":"new"}))
        )["decision"]["kind"],
        "createBook"
    );
    page["workIsbns"] = page["isbns"].clone();
    assert_eq!(request("inspect", page, books)["bookId"], "book");
}

#[test]
fn unseen_titles_are_not_owned_just_because_their_credits_or_imprints_overlap() {
    let mut books = catalog();
    books[0]["editions"][0]["details"] = json!({"publisher":"工房","publishedOn":"2024-02-01"});
    for (title, authors) in [
        ("設計入門", json!(["別人"])),
        ("設計入門 2", json!(["山田太郎"])),
        ("設計入門 上下合本", json!(["山田太郎"])),
        ("設計入門 再録集", json!(["山田太郎", "工房"])),
        ("Introduction to Design", json!(["山田太郎"])),
        ("合同誌 設計入門", json!(["工房", "別人"])),
    ] {
        let page = json!({"title":title,"authors":authors,"details":{"publisher":"工房","publishedOn":"2024-02-01"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["ownership"], "unowned", "{title}");
        assert_eq!(result["bookId"], Value::Null);
    }
}

#[test]
fn volumes_can_share_even_a_numbered_edition_publisher_and_day() {
    for label in [None, Some("第5版"), Some("改訂版")] {
        let details = json!({"publisher":"日経BP","publishedOn":"2025-10-31"});
        let books = json!([{"id":"lower","title":"モダンオペレーティングシステム","authors":["著者"],"wanted":false,
            "editions":[{"id":"lower-ed","label":label,"owned":true,"details":details,"isbns":["9784296071357"]}]}]);
        let mut page = json!({"title":"モダンオペレーティングシステム","authors":["著者"],"label":label,
            "details":details,"isbns":["9784296070992"]});
        let ambiguous = request("inspect", page.clone(), books.clone());
        assert_eq!(ambiguous["ownership"], "undetermined");
        assert_eq!(ambiguous["bookId"], Value::Null);
        let mut volume = page.clone();
        volume["title"] = json!("モダンオペレーティングシステム (上)");
        assert_eq!(
            request("inspect", volume, books.clone())["ownership"],
            "unowned"
        );
        let mut linked = page.clone();
        linked["workIsbns"] = json!(["9784296071357"]);
        let found = request("inspect", linked, books.clone());
        assert_eq!(found["ownership"], "sameEdition");
        assert_eq!(found["editionId"], "lower-ed");
        for action in ["purchase", "recordOwnership", "setWish"] {
            let result = request(action, page.clone(), books.clone());
            assert_eq!(result["decision"]["kind"], "chooseBook");
            assert_eq!(result["editionId"], Value::Null);
        }
        page["isbns"] = json!(["9784296071357"]);
        assert_eq!(request("inspect", page, books)["ownership"], "sameEdition");
    }
}

#[test]
fn a_dated_revision_and_changed_coauthors_are_not_volumes() {
    for (first, second, authors) in [
        ("改訂前", "改訂版（2020年）", json!(["山田"])),
        ("第2版", "第3版", json!(["山田", "田中"])),
    ] {
        for reverse in [false, true] {
            let (label, stored, writers, credits) = if reverse {
                (second, first, authors.clone(), json!(["山田"]))
            } else {
                (first, second, json!(["山田"]), authors.clone())
            };
            let books = json!([{"id":"work","title":"手引き","authors":credits,"wanted":false,
                "editions":[{"id":"old","label":stored,"owned":true,"details":{"publisher":"北社"},"isbns":["9784296071357"]}]}]);
            let page = json!({"title":"手引き","authors":writers,"label":label,"details":{"publisher":"北社"},"isbns":["9784296070992"]});
            let found = request("inspect", page.clone(), books.clone());
            assert_eq!(found["ownership"], "otherEdition");
            assert_eq!(found["bookId"], "work");
            if writers != credits {
                assert_eq!(
                    request("purchase", page, books)["decision"]["kind"],
                    "chooseBook"
                );
            }
        }
    }
}

#[test]
fn anonymous_publications_need_corroboration_only_if_a_title_is_present() {
    for (label, details) in [
        (json!("購入特典"), json!({})),
        (Value::Null, json!({"publisher":"同人サークル"})),
    ] {
        let book = json!({"id":"a","title":"小冊子","authors":[],"wanted":false,
            "editions":[{"id":"copy","label":label,"owned":true,"details":details,"isbns":[]}]});
        let page = json!({"title":"小冊子","label":label,"details":details});
        assert_eq!(
            request("inspect", page.clone(), catalog())["ownership"],
            "unowned"
        );
        let found = request("inspect", page.clone(), json!([book]));
        assert_eq!(found["ownership"], "sameEdition");
        assert_eq!(found["editionId"], "copy");
        assert_eq!(
            request("purchase", page.clone(), json!([book]))["decision"]["kind"],
            "insufficientEvidence"
        );
        let mut other = book.clone();
        other["id"] = json!("b");
        assert_eq!(
            request("inspect", page, json!([book, other]))["ownership"],
            "undetermined"
        );
    }
    assert_eq!(
        request("inspect", json!({"title":"未登録"}), catalog())["ownership"],
        "unowned"
    );
}

#[test]
fn unnumbered_single_editions_can_be_displayed_without_guessing_on_writes() {
    let mut books = json!([{"id":"a","title":"会報","authors":["研究会"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"研究会"}}]}]);
    let mut page = json!({"title":"会報","authors":["研究会"]});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "sameEdition"
    );
    assert_eq!(
        request("purchase", page.clone(), books.clone())["decision"]["kind"],
        "chooseEdition"
    );
    page["details"] = json!({"publisher":"別の会"});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    books[0]["authorRoles"] = json!([{"name":"研究会","role":"監修"}]);
    books[0]["editions"][0]["label"] = json!("見本");
    for (credit, status) in [
        ("研究会(監修)", "sameEdition"),
        ("別人(監修)", "undetermined"),
    ] {
        let sample = json!({"title":"会報","authors":[credit],"label":"見本"});
        assert_eq!(
            request("inspect", sample, books.clone())["ownership"],
            status
        );
    }
}

#[test]
fn only_a_different_position_in_the_same_series_separates_simultaneous_publications() {
    let details = json!({"publisher":"北社","publishedOn":"2025-10-31"});
    let books = json!([{"id":"other","title":"文学選","authors":["著者"],"wanted":false,
        "editions":[{"id":"e","owned":true,"details":details,"isbns":["9784296071357"],
        "series":[{"isbn":"9784296071357","name":"北文庫 ; ハ15-5"}]}]}]);
    for (series, status) in [
        ("北文庫 ; ハ15-4", "unowned"),
        ("北文庫 ; ハ15-5", "undetermined"),
        ("南文庫 ; ハ15-4", "undetermined"),
        ("北文庫", "undetermined"),
    ] {
        let page = json!({"title":"文学選","authors":["著者"],"series":series,"details":details,"isbns":["9784296070992"]});
        assert_eq!(request("inspect", page, books.clone())["ownership"], status);
    }
}

fn identifiers(values: &Value) -> Vec<EditionIdentifier> {
    serde_json::from_value(values.clone()).expect("decode identifiers")
}

#[test]
fn stored_identifiers_are_canonical_for_their_kind_and_do_not_repeat() {
    let valid = |kind: &str, value: &str| {
        valid_identifier_list(&identifiers(&json!([{"kind": kind, "value": value}])))
    };
    for (kind, value) in [
        ("ean", "4901234567894"),
        ("ean", "49123456"),
        ("ean", "9780306406157"),
        ("ean", "9771234567898"),
        ("amazonAsin", "B0ABCDEF12"),
        ("amazonAsin", "0306406152"),
        ("magazine", "12345"),
        ("magazine", "1234567"),
        ("legacyBook", "0095-2004-3104"),
        ("legacyBook", "0095-20041-3104"),
        ("legacyBook", "0095-200412-3104"),
    ] {
        assert!(valid(kind, value), "{kind} {value}");
    }
    for (kind, value) in [
        ("ean", "4901234567895"),
        ("ean", "490-1234567894"),
        ("ean", "490123456789"),
        // A store's own code and the second barcode of a Japanese book name no edition.
        ("ean", "2000000000008"),
        ("ean", "20000011"),
        ("ean", "1919876543216"),
        ("ean", "1923456789017"),
        ("amazonAsin", "b0abcdef12"),
        ("amazonAsin", "B0ABCDEF1"),
        ("amazonAsin", " B0ABCDEF12"),
        ("magazine", "123456"),
        ("magazine", "12345-67"),
        ("legacyBook", "0095-200-3104"),
        ("legacyBook", "0095-2004123-3104"),
        ("legacyBook", "00952004123104"),
        ("legacyBook", " 0095-200412-3104"),
        ("legacyBook", "0095-200412-3104-1"),
    ] {
        assert!(!valid(kind, value), "{kind} {value}");
    }
    assert!(valid_identifier_list(&[]));
    assert!(!valid_identifier_list(&identifiers(&json!([
        {"kind": "magazine", "value": "12345"}, {"kind": "magazine", "value": "12345"}
    ]))));
    assert!(valid_identifier_list(&identifiers(&json!([
        {"kind": "magazine", "value": "12345"}, {"kind": "magazine", "value": "1234501"}
    ]))));
}

#[test]
fn an_ean_or_an_asin_of_an_isbn_names_the_edition_holding_that_isbn() {
    for product in [
        json!({"identifiers": [{"kind": "ean", "value": "978-0306406157"}]}),
        json!({"identifiers": [{"kind": "amazonAsin", "value": "0306406152"}]}),
    ] {
        let matched = request("inspect", product, catalog());
        assert_eq!(matched["ownership"], "sameEdition");
        assert_eq!(matched["editionId"], "first");
    }
}

#[test]
fn a_stored_asin_or_ean_names_its_edition_as_a_store_writes_it() {
    let mut books = catalog();
    books[0]["editions"][1]["identifiers"] = json!([
        {"kind": "amazonAsin", "value": "B0ABCDEF12"},
        {"kind": "ean", "value": "4901234567894"}
    ]);
    for code in [
        json!({"kind": "amazonAsin", "value": " b0abcdef12 "}),
        json!({"kind": "ean", "value": "4901-2345-67894"}),
    ] {
        let matched = request("inspect", json!({"identifiers": [code]}), books.clone());
        assert_eq!(matched["ownership"], "otherEdition");
        assert_eq!(matched["editionId"], "second");
    }
}

#[test]
fn a_reference_can_identify_one_compatible_edition_without_importing_its_numbers() {
    let books = json!([{"id":"one","title":"設計入門","authors":["山田"],"wanted":false,
        "editions":[{"id":"a","owned":true,"isbns":["9780306406157"]},
                    {"id":"b","owned":false,"isbns":["9780131103627"]}]}]);
    let mut page = json!({"title":"設計入門","authors":["山田"],"workIsbns":["0306406152"],
        "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    let found = request("recordOwnership", page.clone(), books.clone());
    assert_eq!(found["editionId"], "a");
    assert_eq!(found["isbns"], json!([]));
    page["workReferences"] = json!([{"kind":"amazonAsin","value":"0131103628"}]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    page["label"] = json!("あとがき追加収録");
    assert_eq!(request("inspect", page, books)["ownership"], "otherEdition");
}

#[test]
fn a_dated_creator_publication_needs_a_unique_unlabelled_edition() {
    let mut books = json!([{"id":"work","title":"冒険の手引き","authors":[],"wanted":false,
        "editions":[{"id":"base","owned":true,"isbns":[],"details":{"publisher":"創作会"}}]}]);
    let mut page = json!({"title":"冒険の手引き","authors":["創作会","山田"],
        "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}],
        "details":{"publishedOn":"2020-03-01"}});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "base"
    );
    assert_eq!(
        request("purchase", page.clone(), books.clone())["decision"]["kind"],
        "chooseEdition"
    );
    page["label"] = json!("改訂版");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    page["label"] = Value::Null;
    books[0]["editions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"second","owned":false,"isbns":[]}));
    assert_eq!(
        request("inspect", page, books)["ownership"],
        "unknownEdition"
    );
}

#[test]
fn companion_releases_require_the_same_imprint_and_month_but_reissues_change_both() {
    let mut books = json!([{"id":"work","title":"資料集","authors":["山田"],"wanted":false,
        "editions":[{"id":"base","owned":true,"isbns":["9780306406157"],"label":"特別版",
            "details":{"publisher":"南社","publishedOn":"2020-03-01"}}]}]);
    let mut page = json!({"title":"資料集","authors":["山田"],"isbns":["9780131103627"],
        "details":{"publisher":"南社","publishedOn":"2020-03-05"}});
    let inspect =
        |p: &Value, b: &Value| request("inspect", p.clone(), b.clone())["ownership"].clone();
    assert_eq!(inspect(&page, &books), "sameEdition");
    assert_eq!(
        request("recordOwnership", page.clone(), books.clone())["decision"]["kind"],
        "chooseEdition"
    );
    page["label"] = json!("増補版");
    assert_ne!(inspect(&page, &books), "sameEdition");
    page["label"] = Value::Null;
    page["details"]["publishedOn"] = json!("2022-03-05");
    assert_eq!(inspect(&page, &books), "unknownEdition");
    books[0]["editions"][0]["label"] = json!("2020年版");
    assert_eq!(inspect(&page, &books), "unknownEdition");
    page["details"]["publisher"] = json!("北社");
    assert_eq!(inspect(&page, &books), "otherEdition");
    page["details"]["publishedOn"] = json!("2020-03-05");
    assert_eq!(inspect(&page, &books), "unknownEdition");
}

#[test]
fn a_unique_listing_needs_corroboration_and_a_compatible_language() {
    let mut books = json!([{"id":"guide","title":"冒険の手引き","authors":[],"wanted":false,
        "editions":[{"id":"ja","label":"第5版 日本語版","isbns":[],"owned":true}]}]);
    let page = json!({"title":"出版社 冒険の手引き TRPG","authors":[],"label":"第5版",
        "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "ja"
    );
    for label in ["第4版 日本語版", "第5版 英語版", "第5版 特別版"] {
        books[0]["editions"][0]["label"] = json!(label);
        assert_eq!(
            request("inspect", page.clone(), books.clone())["ownership"],
            "undetermined"
        );
    }
}

#[test]
fn a_store_title_can_prompt_a_choice_but_cannot_link_an_unseen_asin() {
    let title = "ダンジョンズ&ドラゴンズ ザナサーの百科全書";
    let ean = json!({"kind":"ean","value":"9780786968916"});
    let asin = json!({"kind":"amazonAsin","value":"B0BJCS1R56"});
    let mut books = json!([{"id":"guide","title":title,"authors":[],"wanted":false,
        "editions":[{"id":"ja","label":"第5版 日本語版","isbns":[],"owned":true,"identifiers":[ean]}]}]);
    let page = json!({"title":"ウィザーズ・オブ・ザ・コースト(Wizards of the Coast) ダンジョンズ＆ドラゴンズ ザナサーの百科全書 D&D RPG ロールプレイングゲーム ウィザーズ・オブ・ザ・コースト C22091400",
        "authors":[],"identifiers":[asin]});
    for action in ["inspect", "purchase", "recordOwnership", "setWish"] {
        let result = request(action, page.clone(), books.clone());
        assert_eq!(result["ownership"], "undetermined");
        assert_eq!(
            result["decision"],
            json!({"kind":"chooseBook","bookIds":["guide"],"newBook":action != "inspect"})
        );
    }
    let selected = |choice| decide("recordOwnership", page.clone(), books.clone(), Some(choice));
    assert_eq!(
        selected(json!({"bookId":"guide"}))["decision"]["kind"],
        "chooseEdition"
    );
    assert_eq!(
        selected(json!({"bookId":"new"}))["decision"]["kind"],
        "createBook"
    );
    let confirmed = selected(json!({"bookId":"guide","editionId":"ja"}));
    let added = &confirmed["decision"]["editionPatch"]["identifiers"];
    assert_eq!(added, &json!([asin]));
    books[0]["editions"][0]["identifiers"] = json!([ean, added[0]]);
    for product in [page, json!({"identifiers":[ean]})] {
        let result = request("inspect", product, books.clone());
        assert_eq!(result["ownership"], "sameEdition");
        assert_eq!(result["editionId"], "ja");
    }
}

#[test]
fn an_isbn_only_book_is_a_candidate_before_the_asin_is_confirmed() {
    let mut books = catalog();
    books[0]["title"] = json!("ダンジョンズ&ドラゴンズ プレイヤーズ・ハンドブック");
    books[0]["authors"] = json!([]);
    books[0]["editions"][0]["isbns"] = json!(["9780786968732"]);
    let asin = json!({"kind":"amazonAsin","value":"B0BJCQHR8W"});
    let product = json!({
        "title":"ウィザーズ・オブ・ザ・コースト(Wizards of the Coast)ダンジョンズ&ドラゴンズ プレイヤーズ・ハンドブック D&D RPG ロールプレイングゲーム ウィザーズ・オブ・ザ・コースト A92171400",
        "identifiers":[asin]
    });
    let preview = request("inspect", product.clone(), books.clone());
    assert_eq!(preview["ownership"], "undetermined");
    assert_eq!(preview["decision"]["bookIds"], json!(["book"]));
    let choice = json!({"bookId":"book","editionId":books[0]["editions"][0]["id"]});
    let confirmed = decide(
        "recordOwnership",
        product.clone(),
        books.clone(),
        Some(choice),
    );
    let patch = &confirmed["decision"]["editionPatch"]["identifiers"];
    assert_eq!(patch, &json!([asin]));
    books[0]["editions"][0]["identifiers"] = patch.clone();
    for page in [product, json!({"isbns":["9780786968732"]})] {
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            "sameEdition"
        );
    }
}

#[test]
fn store_delimiters_work_in_both_directions_without_erasing_parts_of_the_title() {
    let title = "設計入門 (上)";
    let asin = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let mut books = catalog();
    books[0]["authors"] = json!([]);
    for (listing, expected) in [
        ("技術社（Tech Press）設計入門（上）【限定】", "undetermined"),
        ("【技術社】『設計 入門(上)』ABC123", "undetermined"),
        ("技術社[Tech]設計入門(上)/A1", "undetermined"),
        ("技術社｜設計入門(上)｜A1", "undetermined"),
        ("技術社“設計入門(上)”A1", "undetermined"),
        ("技術社‘設計入門(上)’A1", "undetermined"),
        ("技術社「設計入門（下）」", "unowned"),
        ("技術社【新設計入門(上)】", "unowned"),
        ("技術社(Tech)設計入門 上", "unowned"),
        ("技術社(Tech)設計入門", "unowned"),
    ] {
        books[0]["title"] = json!(title);
        let page = json!({"title":listing,"identifiers":asin});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected,
            "{listing}"
        );
        let mut amazon = books.clone();
        amazon[0]["title"] = json!(listing);
        amazon[0]["editions"][0]["identifiers"] = asin.clone();
        let other = json!({"title":title,"isbns":["9780262033848"]});
        assert_eq!(
            request("inspect", other, amazon)["ownership"],
            expected,
            "reverse: {listing}"
        );
    }
}

#[test]
fn listing_candidates_use_the_same_subtitle_and_edition_rules_as_book_titles() {
    let mut books = catalog();
    books[0]["title"] = json!("設計入門 : 実践編");
    books[0]["authors"] = json!([]);
    for title in [
        "技術社 設計入門 : 実践編 ABC123",
        "技術社 設計入門 第2版 - 実践編 ABC123",
    ] {
        let page =
            json!({"title":title,"identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["ownership"], "undetermined", "{title}");
        assert_eq!(result["decision"]["bookIds"], json!(["book"]));
    }
    books[0]["title"] = json!("技術社 設計入門 第2版 : 実践編 ABC123");
    books[0]["editions"][0]["identifiers"] = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let page =
        json!({"title":"設計入門 : 実践編","identifiers":[{"kind":"ean","value":"4901234567894"}]});
    assert_eq!(request("inspect", page, books)["ownership"], "undetermined");
}

#[test]
fn a_barcode_listing_can_find_a_title_registered_with_an_amazon_model_number() {
    let mut books = catalog();
    books[0]["title"] = json!("技術社 設計 入門 ABC123");
    books[0]["authors"] = json!([]);
    books[0]["editions"][0]["identifiers"] = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let page = json!({"title":"設計入門","identifiers":[{"kind":"ean","value":"4901234567894"}]});
    let proposed = request("setWish", page.clone(), books.clone());
    assert_eq!(proposed["ownership"], "undetermined");
    assert_eq!(
        proposed["decision"],
        json!({"kind":"chooseBook","bookIds":["book"],"newBook":true})
    );
    books[0]["editions"][0]["archivedAt"] = json!("2025-01-01");
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_missing_author_only_suggests_active_candidates_and_never_beats_a_known_code() {
    let mut books = catalog();
    let mut other = books[0].clone();
    other["id"] = json!("other");
    other["editions"] = json!([]);
    let mut hidden = other.clone();
    hidden["id"] = json!("hidden");
    hidden["archivedAt"] = json!("2026-01-01");
    books.as_array_mut().expect("books").extend([other, hidden]);
    let mut page = json!({"title":"設計 入門","isbns":["9780262033848"]});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["decision"]["bookIds"],
        json!(["book", "other"])
    );
    page["authors"] = json!(["別人"]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unowned"
    );
    books[0]["authors"] = json!([]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["decision"]["bookIds"],
        json!(["book"])
    );
    page["isbns"] = json!(["9780306406157"]);
    assert_eq!(request("inspect", page, books)["ownership"], "sameEdition");
}

#[test]
fn supporting_credits_alone_only_suggest_a_book_even_when_the_titles_match() {
    let mut books = catalog();
    books[0]["authors"] = json!(["監修者"]);
    books[0]["authorRoles"] = json!([{"name":"監修者","role":"監修"}]);
    for author in ["監修者(監修)", "別人(解説)", "著者名"] {
        let page = json!({"title":"設計入門","authors":[author],"isbns":["9780262033848"]});
        let result = request("purchase", page, books.clone());
        assert_eq!(result["ownership"], "undetermined");
        assert_eq!(result["decision"]["bookIds"], json!(["book"]));
    }
    let credits = json!({"title":"設計入門","authors":["監修者(総合監修)"],"label":"2012年版"});
    assert_eq!(
        request("inspect", credits, catalog())["decision"]["kind"],
        "insufficientEvidence"
    );
    let page = json!({"title":"設計入門","authors":["協力：協力者"],"isbns":["9780262033848"]});
    assert_eq!(
        request("inspect", page, catalog())["ownership"],
        "undetermined"
    );
}

#[test]
fn a_store_listing_is_not_a_substring_search_for_a_volume_or_similar_title() {
    let mut books = catalog();
    books[0]["title"] = json!("6");
    let listing = json!({"title":"世界の事典 (6)","identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    assert_eq!(
        request("inspect", listing, books.clone())["ownership"],
        "unowned"
    );
    books[0]["title"] = json!("設計入門 上");
    for title in [
        "設計入門 下",
        "設計入門 上級",
        "新設計入門 上",
        "設計入門",
        "技術社(Tech)設計入門 上級",
        "【技術社】設計入門 上2",
        "技術社・設計入門 上",
    ] {
        let page =
            json!({"title":title,"identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            "unowned",
            "{title}"
        );
    }
}

#[test]
fn magazine_and_legacy_book_codes_never_identify_a_book() {
    let mut books = catalog();
    books[0]["editions"][0]["identifiers"] = json!([
        {"kind": "magazine", "value": "12345"},
        {"kind": "legacyBook", "value": "0095-200412-3104"}
    ]);
    let product = json!({"identifiers": [
        {"kind": "magazine", "value": "12345"},
        {"kind": "legacyBook", "value": "0095-200412-3104"}
    ]});
    let unknown = request("inspect", product, books);
    assert_eq!(unknown["ownership"], "undetermined");
    assert_eq!(unknown["decision"]["kind"], "insufficientEvidence");
}

#[test]
fn an_identifier_not_of_its_kind_is_called_out() {
    for (code, input) in [
        (
            json!({"kind": "ean", "value": "4901234567895"}),
            "4901234567895",
        ),
        (
            json!({"kind": "ean", "value": "1923456789017"}),
            "1923456789017",
        ),
        (
            json!({"kind": "amazonAsin", "value": "B0-ABCDEF12"}),
            "B0-ABCDEF12",
        ),
        (json!({"kind": "magazine", "value": "1234"}), "1234"),
    ] {
        let kind = code["kind"].clone();
        let invalid = request(
            "inspect",
            json!({"isbns": ["9780306406157"], "identifiers": [code]}),
            catalog(),
        );
        assert_eq!(
            invalid["decision"],
            json!({"kind": "invalidIdentifier", "identifierKind": kind, "input": input})
        );
    }
}

#[test]
fn an_isbn_and_an_asin_naming_different_editions_conflict() {
    let product = json!({"isbns": ["9780306406157"],
        "identifiers": [{"kind": "amazonAsin", "value": "0201633612"}]});
    for action in ["inspect", "purchase", "setWish"] {
        let result = request(action, product.clone(), catalog());
        assert_eq!(
            result["decision"]["kind"], "conflictingEvidence",
            "{action}"
        );
    }
}

#[test]
fn only_an_isbn_on_the_unlabelled_side_establishes_an_earlier_edition() {
    let revised = json!({"label":"第2版","isbns":["9780201633610"]});
    let compare = |stored: &Value, page: &Value, ownership: &str, decision: &str| {
        let mut edition = stored.clone();
        edition["id"] = json!("recorded");
        edition["owned"] = json!(true);
        let books = json!([{"id":"book","title":"設計入門","authors":["山田 太郎"],
            "wanted":false,"editions":[edition]}]);
        let mut product = page.clone();
        product["title"] = books[0]["title"].clone();
        product["authors"] = books[0]["authors"].clone();
        let result = request("purchase", product, books);
        assert_eq!(result["ownership"], ownership, "{stored} vs {page}");
        assert_eq!(result["decision"]["kind"], decision, "{stored} vs {page}");
    };
    for (kind, value, ownership, action) in [
        ("ean", "49123456", "unknownEdition", "chooseEdition"),
        ("ean", "4901234567894", "unknownEdition", "chooseEdition"),
        (
            "amazonAsin",
            "B0ABCDEF12",
            "unknownEdition",
            "chooseEdition",
        ),
        ("ean", "9780306406157", "otherEdition", "addEdition"),
        ("amazonAsin", "0306406152", "otherEdition", "addEdition"),
    ] {
        let unlabelled = json!({"isbns":[],"identifiers":[{"kind":kind,"value":value}]});
        compare(&unlabelled, &revised, ownership, action);
        compare(&revised, &unlabelled, ownership, action);
    }
}

#[test]
fn a_second_edition_purchase_keeps_the_third_edition_wish_across_identifiers() {
    let books = json!([{"id":"book","title":"設計入門","authors":["山田 太郎"],"wanted":false,
    "editions":[
        {"id":"second","label":"第2版","owned":true,"isbns":["9780306406157"]},
        {"id":"third","label":"第3版","owned":false,"wanted":true,"isbns":["9780201633610"]}
    ]}]);
    for mut page in [
        json!({"isbns":["9780131103627"]}),
        json!({"identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]}),
        json!({"identifiers":[{"kind":"ean","value":"4901234567894"}]}),
    ] {
        page["title"] = json!("設計入門");
        page["authors"] = json!(["山田太郎"]);
        for (label, id, ownership) in [
            ("第2版", "second", "sameEdition"),
            ("第3版", "third", "otherEdition"),
        ] {
            page["label"] = json!(label);
            let result = request("purchase", page.clone(), books.clone());
            assert_eq!(result["ownership"], ownership);
            assert_eq!(result["editionId"], id);
            assert_eq!(result["wanted"], id == "third");
            assert_eq!(result["decision"]["kind"], "update");
            assert!(result["decision"].get("clearedWishes").is_none());
            if id == "second" {
                assert_eq!(result["otherWanted"], json!(["第3版"]));
            }
        }
    }
}

#[test]
fn another_isbn_for_the_owned_edition_does_not_make_a_second_edition() {
    let matched = request("inspect", json!({"isbns": ["0-13-110362-8"]}), catalog());
    assert_eq!(matched["ownership"], "sameEdition");
    assert_eq!(matched["editionId"], "first");
    assert_eq!(matched["wanted"], false);
    assert_eq!(matched["unspecifiedWish"], true);
}

#[test]
fn revised_edition_can_be_wanted_even_when_first_edition_is_owned() {
    let mut books = catalog();
    books[0]["wanted"] = json!(false);
    books[0]["editions"][1]["wanted"] = json!(true);
    let matched = request(
        "inspect",
        json!({"isbns": ["9780201633610"]}),
        books.clone(),
    );
    assert_eq!(matched["ownership"], "otherEdition");
    assert_eq!(matched["wanted"], true);
    assert_eq!(matched["otherOwned"], json!(["初版"]));
    let first = request(
        "inspect",
        json!({"isbns": ["9780306406157"]}),
        books.clone(),
    );
    assert_eq!(first["wanted"], false);
    assert_eq!(first["otherWanted"], json!(["改訂新版"]));
    let unclear = request(
        "inspect",
        json!({"title":"設計入門","authors":["山田 太郎"]}),
        books,
    );
    assert_eq!(unclear["ownership"], "unknownEdition");
    assert_eq!(unclear["unknownWish"], true);
    assert_eq!(unclear["wanted"], false);
    assert_eq!(unclear["otherWanted"], json!([]));
}

#[test]
fn a_cited_predecessor_is_a_different_edition_even_after_a_title_change() {
    let mut books = json!([{"id":"work", "title":"新版の書名", "authors":["著者"], "wanted":false,
        "editions":[{"id":"later", "owned":true, "isbns":["9780201633610"],
            "predecessors":[{"isbn":"9780201633610","previous":"9780306406157"}]}]}]);
    let old = json!({"title":"旧版の書名", "authors":["著者"], "isbns":["0-306-40615-2"]});
    let matched = request("inspect", old.clone(), books.clone());
    assert_eq!(matched["bookId"], "work");
    assert_eq!(matched["ownership"], "otherEdition");
    assert_eq!(matched["editionId"], Value::Null);
    let bought = request("purchase", old.clone(), books.clone());
    assert_eq!(bought["decision"]["kind"], "addEdition");
    let unrelated = json!({"title":"旧版の書名", "authors":["著者"], "isbns":["9780262033848"]});
    assert_eq!(
        request("inspect", unrelated, books.clone())["bookId"],
        Value::Null
    );

    // The link distinguishes the citing edition, not every edition the book may have.
    books[0]["editions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"other", "owned":true, "isbns":["9780262033848"]}));
    assert_eq!(
        request("inspect", old.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    books[0]["editions"][1]["isbns"] = json!(["9780306406157"]);
    assert_eq!(
        request("inspect", old.clone(), books.clone())["editionId"],
        "other"
    );
    books[0]["editions"][1]["isbns"] = json!([]);
    books[0]["editions"][0]["isbns"] = json!([]);
    assert_eq!(
        request("inspect", old.clone(), books.clone())["bookId"],
        Value::Null
    );
    books[0]["editions"][0]["isbns"] = json!(["9780201633610"]);
    books[0]["editions"][0]["archivedAt"] = json!("2026-10-01");
    assert_eq!(request("inspect", old, books)["bookId"], Value::Null);
}

#[test]
fn a_reference_never_overrides_a_contradictory_isbn_label_or_selection() {
    let mut books = json!([{"id":"work", "title":"入門", "authors":["著者"], "wanted":false,
        "editions":[{"id":"later", "label":"第2版", "owned":true, "isbns":["9780201633610"],
            "predecessors":[{"isbn":"9780201633610","previous":"9780306406157"}]}]}]);
    let old = json!({"isbns":["9780306406157"]});
    for page in [
        json!({"isbns":["9780306406157"],"label":"第2版"}),
        json!({"isbns":["9780306406157","9780201633610"]}),
    ] {
        let result = request("purchase", page, books.clone());
        assert_eq!(result["decision"]["kind"], "conflictingEvidence");
    }
    let chosen = decide(
        "purchase",
        old.clone(),
        books.clone(),
        Some(json!({"bookId":"work","editionId":"later"})),
    );
    assert_eq!(chosen["decision"]["kind"], "conflictingEvidence");
    books.as_array_mut().unwrap().push(json!({
        "id":"different","title":"別の本","authors":["著者"],"wanted":false,
        "editions":[{"id":"another","owned":true,"isbns":["9780306406157"]}]
    }));
    assert_eq!(
        request("inspect", old.clone(), books.clone())["ownership"],
        "undetermined"
    );
    assert_eq!(
        request("purchase", old, books)["decision"]["kind"],
        "conflictingEvidence"
    );
}

#[test]
fn different_isbn_without_edition_evidence_is_not_a_new_edition() {
    let matched = request(
        "purchase",
        json!({"title":"設計入門", "authors":["山田　太郎"], "isbns":["9780262033848"]}),
        catalog(),
    );
    assert_eq!(matched["ownership"], "unknownEdition");
    assert_eq!(matched["decision"]["kind"], "chooseEdition");
}

#[test]
fn explicit_known_revision_beats_a_new_isbn_but_not_a_conflicting_known_one() {
    let label = request(
        "inspect",
        json!({"title":"設計入門", "authors":["山田 太郎"], "isbns":["9780262033848"], "label":"改訂新版"}),
        catalog(),
    );
    assert_eq!(label["editionId"], "second");
    let conflict = request(
        "inspect",
        json!({"title":"設計入門", "authors":["山田 太郎"], "isbns":["9780306406157"], "label":"改訂新版"}),
        catalog(),
    );
    assert_eq!(conflict["ownership"], "undetermined");
    assert_eq!(conflict["decision"]["kind"], "conflictingEvidence");
}

#[test]
fn a_contradictory_label_blocks_every_action_even_when_the_isbn_is_selected() {
    let mut books = catalog();
    books[0]["editions"][1]["label"] = json!("改訂第２版");
    books[0]["editions"][1]["wanted"] = json!(true);
    let product = json!({"isbns":["9780201633610"], "label":"改訂3版",
        "details":{"publisher":"出版社"}});
    for action in [
        "inspect",
        "purchase",
        "recordOwnership",
        "setWish",
        "clearWish",
        "clearUnspecifiedWish",
        "cancelOwnership",
    ] {
        for selection in [None, Some(json!({"bookId":"book","editionId":"second"}))] {
            let result = decide(action, product.clone(), books.clone(), selection);
            assert_eq!(result["ownership"], "undetermined", "{action}");
            assert_eq!(result["editionId"], Value::Null, "{action}");
            assert_eq!(
                result["decision"],
                json!({"kind":"conflictingEvidence"}),
                "{action}"
            );
        }
    }
}

#[test]
fn an_isbn_resolves_a_shared_label_but_cannot_override_a_label_naming_only_another_edition() {
    let mut books = catalog();
    books[0]["editions"][0]["label"] = json!("新版");
    books[0]["editions"][1]["label"] = json!("新版");
    books[0]["editions"][1]["wanted"] = json!(true);
    let product = json!({"isbns":["9780201633610"],"label":"新版"});
    let clear = request("clearWish", product.clone(), books.clone());
    assert_eq!(clear["editionId"], "second");
    assert_eq!(clear["decision"]["wantedAfter"], false);

    books[0]["editions"][1]["label"] = json!("改訂版");
    for selection in [None, Some(json!({"bookId":"book","editionId":"second"}))] {
        let result = decide("clearWish", product.clone(), books.clone(), selection);
        assert_eq!(result["decision"]["kind"], "conflictingEvidence");
    }
}

#[test]
fn a_shared_label_offers_only_matching_active_editions_until_the_user_chooses() {
    let books = json!([{"id":"book","title":"版の区別","authors":["山田 花子"],"wanted":false,
    "editions":[
        {"id":"old","label":"新版","archivedAt":"2026-11-01","isbns":[],"owned":false},
        {"id":"first","label":"初版","isbns":[],"owned":true},
        {"id":"paper","label":"新版","isbns":["9784000000017"],"owned":true},
        {"id":"ebook","label":"新版","isbns":[],"owned":false,"wanted":true}
    ]}]);
    let page = json!({"title":"版の区別","authors":["山田 花子"],"label":"新版"});
    let preview = request("purchase", page.clone(), books.clone());
    assert_eq!(preview["ownership"], "unknownEdition");
    assert_eq!(
        preview["decision"],
        json!({
            "kind":"chooseEdition","editionIds":["paper","ebook"],"newEdition":false
        })
    );
    let choose = |id| {
        decide(
            "purchase",
            page.clone(),
            books.clone(),
            Some(json!({"bookId":"book","editionId":id})),
        )
    };
    for id in ["new", "first", "old"] {
        assert_eq!(choose(id)["decision"]["kind"], "conflictingEvidence");
    }
    let selected = choose("ebook");
    assert_eq!(selected["editionId"], "ebook");
    assert_eq!(selected["decision"]["ownedAfter"], true);
    assert_eq!(selected["decision"]["wantedAfter"], false);
}

#[test]
fn numbered_revisions_in_titles_match_labels_and_order_wishes_but_volumes_do_not() {
    let books = json!([{"id":"book","title":"設計入門","authors":["山田 太郎"],"wanted":false,
    "editions":[
        {"id":"second","label":"第２版","owned":false,"wanted":true,"isbns":[]},
        {"id":"third","label":"改訂第三版","owned":false,"wanted":true,"isbns":[]},
        {"id":"volume","label":"第1巻","owned":false,"wanted":true,"isbns":[]}
    ]}]);
    let page = |title: &str| json!({"title":title,"authors":["山田太郎"]});
    for title in ["設計入門 改訂2版", "［改訂第２版］設計入門"] {
        let inspected = request("inspect", page(title), books.clone());
        assert_eq!(inspected["editionId"], "second", "{title}");
        assert_eq!(inspected["wanted"], true);
    }
    let bought = request("purchase", page("設計入門（改訂３版）"), books.clone());
    assert_eq!(bought["editionId"], "third");
    assert_eq!(bought["decision"]["clearedWishes"], json!(["second"]));
    let volume = request("inspect", page("設計入門 第2巻"), books);
    assert_eq!(volume["bookId"], Value::Null);
}

#[test]
fn a_unique_isbn_distinguishes_books_with_the_same_title_and_authors() {
    let mut books = catalog();
    books.as_array_mut().unwrap().push(json!({
        "id": "other", "title": "設計入門", "authors": ["山田 太郎"], "wanted": false,
        "editions": [{"id": "different", "owned": true, "isbns": ["9780131101630"]}]
    }));
    let mut product = json!({"title":"設計入門","authors":["山田 太郎"],"isbns":["9780306406157"]});
    let matched = request("inspect", product.clone(), books.clone());
    assert_eq!(matched["bookId"], "book");
    assert_eq!(matched["ownership"], "sameEdition");
    product["isbns"] = json!(["9780131101630"]);
    assert_eq!(
        request("inspect", product.clone(), books.clone())["bookId"],
        "other"
    );
    books[0]["title"] = json!("別の書名");
    product["isbns"] = json!(["9780306406157"]);
    assert_eq!(
        request("inspect", product, books)["decision"]["kind"],
        "conflictingEvidence"
    );
}

#[test]
fn mixed_other_editions_are_distinguishable_even_when_the_current_one_is_owned() {
    let mut books = catalog();
    let items = books[0]["editions"].as_array_mut().expect("editions");
    items[1]["wanted"] = json!(true);
    items.push(json!({"id":"third","isbns":["9780262033848"],"owned":true}));
    let page = json!({"isbns": ["9780306406157"]});
    let first = request("inspect", page.clone(), books.clone());
    assert_eq!(first["ownership"], "sameEdition");
    assert_eq!(first["otherOwned"], json!(["9780262033848"]));
    assert_eq!(first["otherWanted"], json!(["改訂新版"]));
    books[0]["editions"][1]["archivedAt"] = json!("2026-01-01");
    assert_eq!(request("inspect", page, books)["otherWanted"], json!([]));
}

#[test]
fn title_alone_does_not_establish_identity_and_invalid_isbn_is_called_out() {
    let unknown = request("inspect", json!({"title":"設計入門"}), catalog());
    assert_eq!(unknown["ownership"], "undetermined");
    assert_eq!(unknown["decision"]["kind"], "insufficientEvidence");
    let invalid = request("inspect", json!({"isbns":["9780306406158"]}), catalog());
    assert_eq!(
        invalid["decision"],
        json!({"kind":"invalidIsbn", "input":"9780306406158"})
    );
}

#[test]
fn ambiguous_wishes_require_an_edition_and_honor_the_selection() {
    let page = json!({"title":"設計入門", "authors":["山田 太郎"]});
    for action in ["setWish", "clearWish"] {
        let result = request(action, page.clone(), catalog());
        assert_eq!(result["decision"]["kind"], "chooseEdition");
        assert_eq!(result["decision"]["newEdition"], action == "setWish");
        let mut books = catalog();
        books[0]["editions"][1]["wanted"] = json!(action == "clearWish");
        let chosen = decide(
            action,
            page.clone(),
            books,
            Some(json!({"bookId":"book","editionId":"second"})),
        );
        assert_eq!(chosen["editionId"], "second");
        assert_eq!(chosen["decision"]["wantedAfter"], action == "setWish");
        assert_eq!(chosen["decision"]["ownedAfter"], false);
    }
}

#[test]
fn explicit_revised_edition_of_owned_first_edition_is_distinct() {
    let result = request(
        "purchase",
        json!({"title":"良いコード／悪いコードで学ぶ設計入門 ―保守しやすい 成長し続けるコードの書き方", "authors":["仙塲 大也"], "isbns":["9784297146221"], "label":"改訂新版"}),
        json!([{"id":"book","title":"良いコード/悪いコードで学ぶ設計入門 -保守しやすい　成長し続けるコードの書き方","authors":["仙塲大也"],"wanted":true,"editions":[{"id":"first","label":"初版","owned":true,"isbns":["9784297127831"]}]}]),
    );
    assert_eq!(result["ownership"], "otherEdition");
    assert_eq!(result["unspecifiedWish"], true);
    assert_eq!(result["decision"]["kind"], "addEdition");
}

#[test]
fn a_revision_can_name_the_series_of_the_owned_book_after_its_subtitle() {
    let mut books = json!([{"id":"sql", "title":"SQL実践入門 : 高速でわかりやすいクエリの書き方",
        "authors":["ミック"], "wanted":false, "editions":[{"id":"original","owned":true,
            "isbns":["9784774173016"],
            "series":[{"isbn":"9784774173016","name":"WEB+DB PRESS plusシリーズ"}]}]}]);
    let revised = "［改訂新版］SQL実践入門──高速でわかりやすいクエリの書き方";
    let page = |suffix: &str, isbn: &str| json!({"title":format!("{revised}{suffix}"), "authors":["ミック"], "isbns":[isbn]});
    for (suffix, isbn) in [
        (" (WEB+DB press plusシリーズ)", "9784297151904"),
        (" WEB+DB PRESS plus", "9784297151911"),
        ("", "9784297151904"),
    ] {
        let item = page(suffix, isbn);
        let inspected = request("inspect", item.clone(), books.clone());
        assert_eq!(inspected["bookId"], "sql", "{suffix}");
        assert_eq!(inspected["ownership"], "otherEdition");
        let purchase = request("purchase", item, books.clone());
        assert_eq!(purchase["decision"]["kind"], "addEdition");
    }
    for suffix in [
        " (WEB+DB press plus 2)",
        " (WEB DB PRESS plus)",
        " (別シリーズ)",
        "WEB+DB PRESS plus",
        " [発展編] (WEB+DB press plusシリーズ)",
        " 上 WEB+DB PRESS plus",
        " ──別の副題 WEB+DB PRESS plus",
    ] {
        let inspected = request("inspect", page(suffix, "9784297151904"), books.clone());
        assert_eq!(inspected["bookId"], Value::Null, "{suffix}");
    }
    books[0]["editions"][0]["series"] = json!([]);
    let unknown = page(" (WEB+DB press plusシリーズ)", "9784297151904");
    assert_eq!(request("inspect", unknown, books)["ownership"], "unowned");
}

#[test]
fn an_owned_named_revision_identifies_the_unlabelled_original_as_another_edition() {
    let books = json!([{"id":"design", "title":"良いコード/悪いコードで学ぶ設計入門 : 保守しやすい成長し続けるコードの書き方",
        "authors":["仙塲 大也"], "wanted":false, "editions":[{"id":"revised",
            "label":"改訂新版","owned":true,"isbns":["9784297146221"]}]}]);
    for (title, isbn) in [
        (
            "良いコード/悪いコードで学ぶ設計入門 ―保守しやすい 成長し続けるコードの書き方",
            "9784297127831",
        ),
        (
            "良いコード／悪いコードで学ぶ設計入門―保守しやすい 成長し続けるコードの書き方",
            "9784297127848",
        ),
    ] {
        let page = json!({"title":title,"authors":["仙塲 大也"],"isbns":[isbn]});
        let inspected = request("inspect", page, books.clone());
        assert_eq!(inspected["bookId"], "design");
        assert_eq!(inspected["ownership"], "otherEdition");
    }
}

#[test]
fn a_named_revision_is_another_edition_of_an_owned_edition_without_a_label() {
    let books = json!([{"id":"book","title":"プログラミングコンテスト攻略のためのアルゴリズムとデータ構造","authors":["渡部 有隆"],"wanted":false,"editions":[{"id":"first","owned":true,"isbns":["9784839952952"]}]}]);
    // Amazon's new edition lists the helpers as `協力：Ozy (監修)` and `秋葉拓哉 (監修)`; the NDL lists only the author.
    let product = json!({"title":"プログラミングコンテスト攻略のためのアルゴリズムとデータ構造", "authors":["渡部有隆", "協力：Ozy(監修)", "秋葉拓哉(監修)"], "isbns":["9784839989286"], "label":"新版"});
    let inspected = request("inspect", product.clone(), books.clone());
    assert_eq!(inspected["ownership"], "otherEdition");
    assert_eq!(
        request("purchase", product, books.clone())["decision"]["kind"],
        "addEdition"
    );
    let mut first = books;
    first[0]["editions"][0]["label"] = json!("初版");
    let labelled = json!({"isbns":["9784839989286"], "title":"プログラミングコンテスト攻略のためのアルゴリズムとデータ構造", "authors":["渡部 有隆"], "label":"新版"});
    assert_eq!(
        request("inspect", labelled, first)["ownership"],
        "otherEdition"
    );
}

#[test]
fn an_unlabelled_isbn_and_a_revision_are_distinct_in_either_direction() {
    let original = json!({"title":"達人に学ぶDB設計 徹底指南書", "authors":["ミック"],
        "isbns":["9784798128931"]});
    let revised = json!({"title":"達人に学ぶDB設計徹底指南書 第2版", "authors":["ミック"],
        "isbns":["9784798186627"]});
    let book = |edition: Value| {
        json!([{"id":"book", "title":"達人に学ぶDB設計徹底指南書", "authors":["ミック"],
            "wanted":false, "editions":[edition]}])
    };
    let first = book(json!({"id":"first", "owned":true, "isbns":original["isbns"]}));
    let second =
        book(json!({"id":"second", "owned":true, "label":"第2版", "isbns":revised["isbns"]}));
    for (page, books) in [(&original, &second), (&revised, &first)] {
        let inspected = request("inspect", page.clone(), books.clone());
        assert_eq!(inspected["bookId"], "book");
        assert_eq!(inspected["ownership"], "otherEdition");
        assert_eq!(inspected["editionId"], Value::Null);
        for action in ["purchase", "recordOwnership", "setWish"] {
            let outcome = request(action, page.clone(), books.clone());
            assert_eq!(outcome["decision"]["kind"], "addEdition");
        }
    }
    for page in [
        json!({"isbns":["4-7981-8662-7"]}),
        json!({"title":revised["title"], "authors":["ミック"], "isbns":["9784798186634"]}),
    ] {
        assert_eq!(
            request("inspect", page, second.clone())["ownership"],
            "sameEdition"
        );
    }
}

#[test]
fn an_unlabelled_product_has_to_rule_out_every_active_edition() {
    let mut books = tokumaru();
    let mut page = json!({"title":books[0]["title"], "authors":["徳丸 浩"]});
    let check = |product: &Value, catalog: &Value, ownership: &str, plan: &str| {
        let matched = request("purchase", product.clone(), catalog.clone());
        assert_eq!(matched["ownership"], ownership);
        assert_eq!(matched["decision"]["kind"], plan);
    };
    check(&page, &books, "unknownEdition", "chooseEdition");
    page["isbns"] = json!(["9784797361193"]);
    books[0]["editions"][0]["label"] = json!("改訂新版");
    check(&page, &books, "otherEdition", "addEdition");
    books[0]["editions"]
        .as_array_mut()
        .expect("editions")
        .push(json!({"id":"possible", "owned":true, "isbns":[]}));
    check(&page, &books, "unknownEdition", "chooseEdition");
    for label in ["初版", "新装版"] {
        books[0]["editions"][1]["label"] = json!(label);
        check(&page, &books, "unknownEdition", "chooseEdition");
    }
    books[0]["editions"][1]["archivedAt"] = json!("2024-01-01");
    check(&page, &books, "otherEdition", "addEdition");
}

#[test]
fn a_revision_does_not_link_another_book_with_a_different_isbn() {
    let books = json!([{"id":"book", "title":"設計入門", "authors":["山田 太郎"], "wanted":true,
        "editions":[{"id":"second", "label":"第2版", "owned":true, "isbns":["9780201633610"]}]}]);
    for (title, author) in [
        ("設計入門 (上)", "山田太郎"),
        ("設計入門 2", "山田太郎"),
        ("設計入門 実践編", "山田太郎"),
        ("設計入門 : 基礎から学ぶ", "山田太郎"),
        ("設計入門", "山田花子"),
    ] {
        let page = json!({"title":title, "authors":[author], "isbns":["9780306406157"]});
        let inspected = request("inspect", page, books.clone());
        assert_eq!(inspected["ownership"], "unowned", "{title} / {author}");
        assert_eq!(inspected["bookId"], Value::Null);
        assert_eq!(inspected["wanted"], false);
    }
}

#[test]
fn conflicting_isbns_never_change_a_wish_even_on_one_book() {
    let both = json!({ "isbns": ["9780306406157", "9780201633610"] });
    for action in ["clearWish", "setWish", "purchase"] {
        let result = request(action, both.clone(), catalog());
        assert_eq!(result["ownership"], "undetermined");
        assert_eq!(result["bookId"], "book");
        assert_eq!(result["decision"]["kind"], "conflictingEvidence");
    }
}

#[test]
fn a_wish_names_an_edition_even_without_an_isbn() {
    let wished = json!([{"id": "wished", "title": "夜廻三", "authors": ["黒 史郎"], "wanted": true,
        "editions": []}]);
    let mut named = json!({"title": "夜廻三", "authors": ["黒史郎"]});
    for isbns in [json!([]), json!(["9784569857152"])] {
        named["isbns"] = isbns;
        let reading = request("inspect", named.clone(), wished.clone());
        assert_eq!(reading["unspecifiedWish"], true);
        assert_eq!(reading["wanted"], false);
        assert_eq!(
            request("setWish", named.clone(), wished.clone())["decision"]["kind"],
            "addEdition"
        );
    }
    let unclear = json!({"isbns": ["9780262033848"], "title":"設計入門", "authors":["山田 太郎"]});
    assert_eq!(
        request("setWish", unclear, catalog())["decision"]["kind"],
        "chooseEdition"
    );
}

/// An owned 第2版 under the National Diet Library's title, and the title a store page shows.
fn tokumaru() -> Value {
    json!([{"id": "book", "title": "体系的に学ぶ安全なWebアプリケーションの作り方 : 脆弱性が生まれる原理と対策の実践",
        "authors": ["徳丸 浩"], "wanted": false,
        "editions": [{"id": "second", "label": "第2版", "owned": true, "isbns": ["9784797393163"]}]}])
}

#[test]
fn a_store_title_with_spaces_and_an_edition_names_the_book_under_its_library_title() {
    let third = json!({
        "title": "体系的に学ぶ 安全なWebアプリケーションの作り方 第3版 脆弱性が生まれる原理と対策の実践",
        "authors": ["徳丸 浩"], "isbns": ["9784815631338"]
    });
    let inspected = request("inspect", third.clone(), tokumaru());
    assert_eq!(inspected["bookId"], "book");
    assert_eq!(inspected["ownership"], "otherEdition");
    assert_eq!(
        request("setWish", third, tokumaru())["decision"]["kind"],
        "addEdition"
    );
    let second = json!({
        "title": "体系的に学ぶ 安全なWebアプリケーションの作り方 第2版 脆弱性が生まれる原理と対策の実践",
        "authors": ["徳丸 浩"]
    });
    assert_eq!(
        request("inspect", second, tokumaru())["ownership"],
        "sameEdition"
    );
}

#[test]
fn spacing_and_edition_words_do_not_join_volumes_sister_books_or_other_authors() {
    let named = |title: &str, authors: Value| {
        request(
            "inspect",
            json!({"title": title, "authors": authors}),
            tokumaru(),
        )["bookId"]
            .clone()
    };
    let author = || json!(["徳丸 浩"]);
    assert_eq!(
        named(
            "体系的に学ぶ 安全なWebアプリケーションの作り方 [新装版] 脆弱性が生まれる原理と対策の実践",
            author()
        ),
        "book"
    );
    for other in [
        "体系的に学ぶ 安全なWebアプリケーションの作り方［発展編］",
        "体系的に学ぶ 安全なWebアプリケーションの作り方 : 脆弱性を防ぐ設計",
    ] {
        assert_eq!(named(other, author()), Value::Null, "{other}");
    }
    let title = "体系的に学ぶ安全なWebアプリケーションの作り方 : 脆弱性が生まれる原理と対策の実践";
    assert_eq!(named(title, json!(["別の 著者"])), Value::Null);

    let book = |id: &str, title: &str| json!({"id": id, "title": title, "authors": ["著者"], "wanted": true, "editions": []});
    let books = json!([
        book("joined", "入門自然言語処理"),
        book("upper", "坊っちゃん (上)"),
        book("first", "物語 1")
    ]);
    let found = |title: &str| {
        request(
            "inspect",
            json!({"title": title, "authors": ["著者"]}),
            books.clone(),
        )["bookId"]
            .clone()
    };
    assert_eq!(found("入門 自然言語処理"), "joined");
    assert_eq!(found("坊っちゃん （上）"), "upper");
    assert_eq!(found("坊っちゃん (下)"), Value::Null);
    assert_eq!(found("物語 2"), Value::Null);
    assert_eq!(found("物語 1 改訂版"), "first");
}

#[test]
fn an_archived_book_does_not_report_ownership_or_wish_but_still_blocks_duplicate_purchase() {
    let mut books = catalog();
    books[0]["archivedAt"] = json!("2025-01-01T00:00:00Z");
    let product = json!({"title":"設計入門","authors":["山田 太郎"],"isbns":["9780306406157"]});
    let result = request("inspect", product.clone(), books.clone());
    assert_eq!(result["ownership"], "unowned");
    assert_eq!(result["wanted"], false);
    assert_eq!(result["bookId"], Value::Null);
    assert_eq!(
        request("purchase", product, books)["decision"]["kind"],
        "conflictingEvidence"
    );
}

#[test]
fn an_archived_edition_does_not_hide_an_active_book_or_count_as_another_owned_edition() {
    let mut books = catalog();
    books[0]["editions"][0]["archivedAt"] = json!("2025-01-01T00:00:00Z");
    let product = json!({"isbns":["9780306406157"]});
    let result = request("inspect", product.clone(), books.clone());
    assert_eq!(result["ownership"], "unowned");
    assert_eq!(result["bookId"], "book");
    assert_eq!(result["unspecifiedWish"], true);
    assert_eq!(result["wanted"], false);
    assert_eq!(result["editionId"], Value::Null);
    assert_eq!(
        request("purchase", product, books.clone())["decision"]["kind"],
        "conflictingEvidence"
    );
    assert_eq!(
        request("inspect", json!({"isbns":["9780201633610"]}), books)["ownership"],
        "unowned"
    );
}

#[test]
fn choosing_a_book_lists_the_unarchived_candidates_and_a_new_book_only_for_actions_that_create_one()
{
    let mut books = catalog();
    let named = |id: &str| json!({"id": id, "title": "設計入門", "authors": ["山田 太郎"], "wanted": false, "editions": []});
    let mut archived = named("archived");
    archived["archivedAt"] = json!("2025-01-01T00:00:00Z");
    let rows = books.as_array_mut().expect("books");
    rows.push(archived);
    rows.push(named("other"));
    rows.push(json!({"id": "unrelated", "title": "別の本", "authors": [], "wanted": false, "editions": []}));
    let product = json!({"title": "設計入門", "authors": ["山田 太郎"]});
    assert_eq!(
        request("purchase", product.clone(), books.clone())["decision"],
        json!({"kind": "chooseBook", "bookIds": ["book", "other"], "newBook": true})
    );
    assert_eq!(
        request("cancelOwnership", product, books.clone())["decision"],
        json!({"kind": "chooseBook", "bookIds": ["book", "other"], "newBook": false})
    );
    let untitled = json!({"label": "初版"});
    assert_eq!(
        request("setWish", untitled.clone(), books.clone())["decision"],
        json!({"kind": "insufficientEvidence", "bookIds": ["book", "other", "unrelated"], "newBook": true})
    );
    assert_eq!(
        request("clearWish", untitled, books)["decision"],
        json!({"kind": "insufficientEvidence", "bookIds": ["book", "other", "unrelated"], "newBook": false})
    );
}

#[test]
fn choosing_an_edition_lists_the_unarchived_editions_and_a_new_one_unless_ownership_is_cancelled() {
    let mut books = catalog();
    books[0]["editions"].as_array_mut().expect("editions").push(
        json!({"id": "old", "owned": true, "isbns": [], "archivedAt": "2025-01-01T00:00:00Z"}),
    );
    let product = json!({"title":"設計入門", "authors":["山田 太郎"], "isbns":["9780262033848"]});
    assert_eq!(
        request("recordOwnership", product.clone(), books.clone())["decision"],
        json!({"kind": "chooseEdition", "editionIds": ["first", "second"], "newEdition": true})
    );
    assert_eq!(
        request("cancelOwnership", product, books)["decision"],
        json!({"kind": "chooseEdition", "editionIds": ["first", "second"], "newEdition": false})
    );
}

#[test]
fn a_chosen_book_takes_the_product_unless_an_isbn_names_another_book() {
    let mut books = catalog();
    books.as_array_mut().expect("books").push(
        json!({"id": "other", "title": "別の本", "authors": ["誰か"], "wanted": false, "editions": []}),
    );
    let pick = |book: &str, evidence: &Value| {
        decide(
            "purchase",
            evidence.clone(),
            books.clone(),
            Some(json!({"bookId": book})),
        )
    };
    let named = json!({"title": "設計入門", "authors": ["山田 太郎"]});
    let chosen = pick("book", &named);
    assert_eq!(chosen["bookId"], "book");
    assert_eq!(
        chosen["decision"],
        json!({"kind": "chooseEdition", "editionIds": ["first", "second"], "newEdition": true})
    );
    assert_eq!(pick("other", &named)["bookId"], "other");
    let isbn = json!({"isbns": ["9780306406157"]});
    assert_eq!(pick("book", &isbn)["editionId"], "first");
    assert_eq!(
        pick("other", &isbn)["decision"]["kind"],
        "conflictingEvidence"
    );
    assert_eq!(pick("new", &named)["decision"]["kind"], "createBook");
    assert_eq!(
        pick("gone", &named)["decision"]["kind"],
        "conflictingEvidence"
    );
}

#[test]
fn a_product_without_a_title_does_not_create_a_book() {
    assert_eq!(
        request("purchase", json!({"isbns": ["9780262033848"]}), catalog())["decision"],
        json!({"kind": "insufficientEvidence", "bookIds": ["book"], "newBook": true})
    );
}

#[test]
fn a_chosen_edition_takes_the_product_unless_an_isbn_names_another_edition() {
    let pick = |action: &str, edition: &str, evidence: &Value, books: Value| {
        decide(
            action,
            evidence.clone(),
            books,
            Some(json!({"bookId": "book", "editionId": edition})),
        )
    };
    let named = json!({"title": "設計入門", "authors": ["山田 太郎"]});
    let first = pick("purchase", "first", &named, catalog());
    assert_eq!(first["editionId"], "first");
    assert_eq!(first["ownership"], "sameEdition");
    assert_eq!(first["decision"]["kind"], "update");
    assert_eq!(
        pick("purchase", "second", &named, catalog())["editionId"],
        "second"
    );
    let misnamed = pick(
        "purchase",
        "first",
        &json!({"isbns": ["9780201633610"]}),
        catalog(),
    );
    assert_eq!(misnamed["decision"]["kind"], "conflictingEvidence");
    assert_eq!(misnamed["bookId"], "book");
    assert_eq!(misnamed["wanted"], false);
    let mut archived = catalog();
    archived[0]["editions"][0]["archivedAt"] = json!("2025-01-01T00:00:00Z");
    assert_eq!(
        pick("purchase", "first", &named, archived)["decision"]["kind"],
        "conflictingEvidence"
    );
    for action in ["purchase", "recordOwnership", "setWish"] {
        assert_eq!(
            pick(action, "new", &named, catalog())["decision"]["kind"],
            "addEdition"
        );
    }
    assert_eq!(
        pick(
            "purchase",
            "new",
            &json!({"isbns": ["9780306406157"]}),
            catalog()
        )["decision"]["kind"],
        "conflictingEvidence"
    );
}

#[test]
fn a_first_edition_label_is_not_a_new_edition_beside_an_unlabelled_one() {
    let books = json!([{"id": "book", "title": "設計入門", "authors": ["山田 太郎"], "wanted": false,
        "editions": [{"id": "first", "owned": true, "isbns": ["9780306406157"]}]}]);
    let product = json!({"title": "設計入門", "authors": ["山田 太郎"], "isbns": ["9780262033848"],
        "label": "初版"});
    assert_eq!(
        request("inspect", product.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    assert_eq!(
        request("purchase", product, books)["decision"],
        json!({"kind": "chooseEdition", "editionIds": ["first"], "newEdition": true})
    );
}

#[test]
fn a_purchase_adds_the_series_only_to_its_isbns_without_one() {
    let mut books = catalog();
    books[0]["editions"][0]["series"] = json!([{"isbn": "9780131103627", "name": "叢書"}]);
    let product = json!({"isbns": ["9780306406157", "9780131103627"], "series": "叢書"});
    assert_eq!(
        request("purchase", product, books)["decision"]["editionPatch"],
        json!({"series": [{"isbn": "9780306406157", "name": "叢書"}]})
    );
}
