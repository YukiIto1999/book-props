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
fn a_saved_format_link_is_not_an_owned_number_or_a_previous_edition() {
    let mut books = stored_book("天体観測", json!(["山田"]));
    let edition = &mut books[0]["editions"][0];
    edition["isbns"] = json!([]);
    edition["identifiers"] = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    edition["workReferences"] = json!([{"kind":"amazonAsin","value":"0306406152"}]);
    let page = json!({"title":"天体観測","authors":["山田"],"isbns":["9780306406157"]});
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["editionId"], "copy");
    assert_eq!(found["reasons"], json!(["workReference"]));
    books[0]["editions"][0]["label"] = json!("描き下ろし漫画追加収録");
    let extra = request("inspect", page.clone(), books.clone());
    assert_eq!(extra["bookId"], "a");
    assert_eq!(extra["ownership"], "otherEdition");
    assert_eq!(extra["editionId"], Value::Null);
    books[0]["editions"][0]["archivedAt"] = json!("2026-01-01");
    assert_ne!(request("inspect", page, books)["ownership"], "sameEdition");
}

/// A wished paper `新装版` and the Kindle page that links it, in either direction of the link.
fn wished_paper_and_kindle(label: &str) -> Vec<(Value, Value)> {
    let mut books = stored_book("天体観測", json!(["山田"]));
    let paper = &mut books[0]["editions"][0];
    paper["label"] = json!("新装版");
    paper["owned"] = json!(false);
    paper["wanted"] = json!(true);
    let kindle = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let page = json!({"title":"天体観測","authors":["山田"],"label":label,"identifiers":kindle});
    let mut forward = page.clone();
    forward["workIsbns"] = json!(["0306406152"]);
    let mut linked = books.clone();
    linked[0]["editions"][0]["workReferences"] = kindle;
    vec![(forward, books), (page, linked)]
}

#[test]
fn manga_added_to_a_kindle_edition_keeps_it_apart_from_the_paper_edition_it_links() {
    for (page, books) in wished_paper_and_kindle("新装版 描き下ろし漫画追加収録") {
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["bookId"], "a", "{found}");
        assert_eq!(found["editionId"], Value::Null, "{found}");
        assert_eq!(found["wanted"], false);
        for (action, kind) in [
            ("clearWish", "none"),
            ("purchase", "addEdition"),
            ("setWish", "addEdition"),
            ("recordOwnership", "addEdition"),
        ] {
            let decided = request(action, page.clone(), books.clone());
            assert_eq!(decided["decision"]["kind"], kind, "{action}: {decided}");
        }
        // Choosing the paper edition by hand still finds the material it lacks.
        let chosen = decide(
            "clearWish",
            page.clone(),
            books.clone(),
            Some(json!({"bookId":"a","editionId":"copy"})),
        );
        assert_eq!(
            chosen["decision"]["kind"], "conflictingEvidence",
            "{chosen}"
        );
    }
}

#[test]
fn a_bonus_only_named_leaves_the_kindle_page_on_its_paper_edition() {
    for (page, books) in wished_paper_and_kindle("新装版") {
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["editionId"], "copy", "{found}");
        assert_eq!(found["wanted"], true);
        let cleared = request("clearWish", page, books);
        assert_eq!(cleared["decision"]["kind"], "update", "{cleared}");
        assert_eq!(cleared["decision"]["wantedAfter"], false);
    }
}

#[test]
fn the_same_added_material_finds_the_recorded_kindle_edition_beside_the_paper_one() {
    for (page, mut books) in wished_paper_and_kindle("新装版 描き下ろし漫画追加収録")
    {
        let editions = books[0]["editions"].as_array_mut().expect("editions");
        editions.push(json!({"id":"kindle","owned":false,"wanted":true,"isbns":[],
            "label":"新装版 描き下ろし漫画追加収録"}));
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["editionId"], "kindle", "{found}");
        assert_eq!(found["otherWanted"], json!(["新装版"]));
        let bought = request("purchase", page.clone(), books.clone());
        assert_eq!(bought["decision"]["kind"], "update", "{bought}");
        assert_eq!(bought["decision"]["clearedWishes"], Value::Null);
        assert_eq!(
            bought["decision"]["editionPatch"]["identifiers"],
            page["identifiers"]
        );
        // A record kept only the material before the statement was kept with it: it may be
        // this edition, and the paper edition still is not.
        books[0]["editions"][1]["label"] = json!("描き下ろし漫画追加収録");
        let older = request("clearWish", page.clone(), books.clone());
        assert_eq!(
            older["decision"],
            json!({"kind":"chooseEdition","editionIds":["kindle"],"newEdition":false}),
            "{older}"
        );
    }
}

#[test]
fn material_added_to_a_numbered_edition_keeps_its_number() {
    let books = json!([{"id":"a","title":"天体観測","authors":["山田"],"wanted":false,
        "editions":[
            {"id":"second","label":"第2版","owned":false,"wanted":true,"isbns":["9780306406157"]},
            {"id":"third","label":"第3版 あとがき追加収録","owned":false,"wanted":true,"isbns":[],
             "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]}]}]);
    let mut page = json!({"title":"天体観測","authors":["山田"],
        "label":"第3版 あとがき追加収録",
        "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    let bought = request("purchase", page.clone(), books.clone());
    assert_eq!(bought["editionId"], "third", "{bought}");
    assert_eq!(bought["decision"]["clearedWishes"], json!(["second"]));
    // The same number with added material on one side only, or another number, is another
    // edition than the one the ASIN names.
    for label in ["第3版", "第2版 あとがき追加収録", "第4版 あとがき追加収録"]
    {
        page["label"] = json!(label);
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(
            found["decision"]["kind"], "conflictingEvidence",
            "{label}: {found}"
        );
    }
    page["label"] = json!("第03版 あとがき追加収録");
    assert_eq!(request("inspect", page, books)["editionId"], "third");
}

#[test]
fn neither_direction_of_a_format_link_can_overrule_an_issue_a_part_or_a_companion_book() {
    for (stored, volume, listing) in [
        ("星の図鑑 3", Some("3"), "星の図鑑 4巻 (星文庫)"),
        ("空の試験 令和06年", Some("令和06年"), "令和05年 空の試験"),
        ("星の図鑑 夏空編", Some("夏空編"), "星の図鑑 春空編"),
        ("夜の図鑑 上巻", Some("上巻"), "夜の図鑑（下）"),
        ("星の図鑑 3", Some("3"), "星の図鑑"),
        ("架空RPG", None, "架空RPG リプレイ"),
        ("架空RPG リプレイ", None, "架空RPG"),
    ] {
        let mut books = stored_book(stored, json!(["田中"]));
        books[0]["volume"] = json!(volume);
        let mut page = json!({"title":listing,"authors":["田中"],
            "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}],
            "workIsbns":["9780306406157"]});
        for reverse in [false, true] {
            if reverse {
                books[0]["editions"][0]["workReferences"] = page["identifiers"].clone();
                page["workIsbns"] = json!([]);
            }
            for action in ["inspect", "purchase"] {
                let result = request(action, page.clone(), books.clone());
                assert_eq!(
                    result["bookId"],
                    Value::Null,
                    "{stored} / {listing}: {result}"
                );
                assert_eq!(result["decision"]["kind"], "conflictingEvidence");
            }
        }
    }
}

#[test]
fn a_named_chapter_is_not_the_base_work_even_in_the_same_publication_month() {
    let details = json!({"publisher":"北書房","publishedMonth":"2025-06"});
    for (stored, listing) in [
        ("街の記憶", "街の記憶 終章"),
        ("街の記憶 序章", "街の記憶"),
        ("街の記憶 新章", "街の記憶 最終章"),
    ] {
        let mut books = stored_book(stored, json!(["田中"]));
        books[0]["editions"][0]["details"] = details.clone();
        let mut page = json!({"title":listing,"authors":["田中"],"details":details});
        let absent = request("inspect", page.clone(), books.clone());
        assert_eq!(
            absent["ownership"], "unowned",
            "{stored} / {listing}: {absent}"
        );
        page["workIsbns"] = json!(["9780306406157"]);
        let conflict = request("inspect", page.clone(), books.clone());
        assert_eq!(
            conflict["decision"]["kind"], "conflictingEvidence",
            "{conflict}"
        );
        books[0]["title"] = json!(listing);
        assert_eq!(request("inspect", page, books)["editionId"], "copy");
    }
}

#[test]
fn a_parallel_title_retains_its_volume_and_uses_the_distributor_and_month_not_a_day() {
    let mut books = stored_book("星の図鑑 2", json!(["田中 太郎"]));
    books[0]["volume"] = json!("2");
    books[0]["editions"][0]["details"] = json!({"publisher":"北書房",
        "issuers":["北書房","南出版 (発売)"],"publishedMonth":"2025-06"});
    let mut page = json!({"title":"星の図鑑 = Stars of the Night 2","authors":["田中／太郎"],
        "details":{"publisher":"南出版","publishedOn":"2025-06-01"}});
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["editionId"], "copy", "{found}");
    let reasons = found["reasons"].as_array().unwrap();
    assert!(reasons.contains(&json!("publisher")));
    assert!(reasons.contains(&json!("sameMonth")));
    assert!(!reasons.contains(&json!("sameDay")));
    page["title"] = json!("星の図鑑 = Stars of the Night 3");
    assert_eq!(request("inspect", page, books)["bookId"], Value::Null);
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

fn stored_book(title: &str, authors: Value) -> Value {
    json!([{"id":"a","title":title,"authors":authors,"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"架空書房"},
            "series":[{"isbn":"9780306406157","name":"架空文庫"}]}]}])
}

fn listing(title: &str, authors: Value, publisher: Option<&str>) -> Value {
    json!({"title":title,"authors":authors,"details":{"publisher":publisher}})
}

#[test]
fn a_live_library_spelling_matches_beside_the_local_heading_without_authorizing_a_write() {
    let mut books = stored_book("森を歩く", json!(["田中太郎"]));
    books[0]["editions"][0]["alternates"] = json!([{
        "isbn":"9780306406157","title":"原生林の散歩道","authors":["森の会"]
    }]);
    for name in ["森を歩く", "原生林の散歩道"] {
        for author in ["田中太郎", "森の会"] {
            let page = listing(name, json!([author]), Some("架空書房"));
            let found = request("inspect", page, books.clone());
            assert_eq!(found["bookId"], "a", "{found}");
            assert_eq!(found["ownership"], "unknownEdition");
        }
    }
    let page = listing("原生林の散歩道", json!(["森の会"]), Some("架空書房"));
    assert_eq!(
        request("purchase", page.clone(), books.clone())["decision"]["kind"],
        "chooseBook"
    );
    let mut other = stored_book("原生林の散歩道", json!(["森の会"]))[0].clone();
    other["id"] = json!("b");
    other["editions"][0]["id"] = json!("second");
    other["editions"][0]["isbns"] = json!(["9780131103627"]);
    assert_eq!(
        request("inspect", page.clone(), json!([books[0], other]))["decision"]["kind"],
        "chooseBook"
    );
    for (key, value) in [("isbns", json!([])), ("archivedAt", json!("2026-06-01"))] {
        let mut inactive = books.clone();
        inactive[0]["editions"][0][key] = value;
        assert_eq!(
            request("inspect", page.clone(), inactive)["ownership"],
            "unowned"
        );
    }
}

#[test]
fn an_imprecise_publication_month_does_not_erase_a_complete_heading() {
    let mut books = stored_book("湿原の野鳥 : 観察の手引き", json!(["山本"]));
    books[0]["editions"][0]["details"]["publishedMonth"] = json!("2021-10");
    let mut page = listing("湿原の野鳥", json!(["山本"]), Some("架空書房"));
    page["details"]["publishedOn"] = json!("2021-01-12");
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["ownership"], "sameEdition", "{found}");
    assert!(
        !found["reasons"]
            .as_array()
            .unwrap()
            .contains(&json!("sameMonth"))
    );
    page["details"]["publishedOn"] = json!("1999-05-01");
    books[0]["editions"][0]["label"] = json!("改訂版");
    let revised = request("inspect", page.clone(), books.clone());
    assert_eq!(revised["bookId"], "a", "{revised}");
    assert_eq!(revised["ownership"], "unknownEdition");
    page["isbns"] = json!(["9780131103627"]);
    page["title"] = books[0]["title"].clone();
    assert_eq!(request("inspect", page, books)["ownership"], "otherEdition");
}

#[test]
fn two_catalogue_months_apart_do_not_identify_an_unlabelled_edition() {
    let mut books = stored_book("植物学概論", json!(["佐藤"]));
    books[0]["editions"][0]["details"]["publishedMonth"] = json!("2023-10");
    let mut page = listing("植物学概論", json!(["佐藤"]), Some("架空書房"));
    for (month, ownership) in [
        ("2022-02", "unknownEdition"),
        ("2023-10", "sameEdition"),
        ("2025-06", "unknownEdition"),
    ] {
        page["details"]["publishedMonth"] = json!(month);
        let result = request("inspect", page.clone(), books.clone());
        assert_eq!(result["bookId"], "a");
        assert_eq!(result["ownership"], ownership, "{result}");
    }
}

#[test]
fn an_edition_number_cannot_bridge_unrelated_publishers_without_a_shared_writer() {
    let mut books = stored_book("応用数学", json!(["佐藤"]));
    books[0]["editions"][0]["label"] = json!("第3版");
    let mut page = listing("応用数学 第3版", json!([]), Some("南出版"));
    for month in [Value::Null, json!("2025-06")] {
        page["details"]["publishedMonth"] = month;
        let result = request("inspect", page.clone(), books.clone());
        assert_eq!(result["ownership"], "undetermined", "{result}");
        assert_eq!(result["otherOwned"], json!(["応用数学"]));
        assert_eq!(result["bookId"], Value::Null);
    }
    page["title"] = json!("応用数学");
    page["label"] = json!("第3版");
    page["isbns"] = json!(["9780131103627"]);
    let result = request("inspect", page.clone(), books.clone());
    assert_eq!(result["decision"]["kind"], "chooseBook", "{result}");
    page["isbns"] = json!(["9780306406157"]);
    assert_eq!(request("inspect", page, books)["editionId"], "copy");
}

#[test]
fn a_known_series_can_follow_a_bracketed_collection_range() {
    let mut books = stored_book("技術誌総集編[Vol.1〜30]", json!(["技術誌編集部"]));
    books[0]["volume"] = json!("総集編[3]");
    books[0]["editions"][0]["series"] = json!([{"isbn":"9780306406157","name":"技術選書"}]);
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2024-03-18");
    let mut page = listing(
        "技術誌総集編[Vol.1〜30] (技術選書)",
        json!(["技術誌編集部"]),
        Some("架空書房"),
    );
    page["details"]["publishedOn"] = json!("2024-03-18");
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["editionId"], "copy", "{found}");
    page["title"] = json!("技術誌総集編[Vol.31〜60] (技術選書)");
    assert_eq!(request("inspect", page, books)["bookId"], Value::Null);
}

#[test]
fn a_shared_heading_and_a_writer_do_not_identify_a_companion_or_another_volume() {
    let mut books = stored_book("夏の星空", json!(["中村"]));
    books[0]["editions"][0]["details"]["publishedMonth"] = json!("2018-04");
    for title in ["夏の星空 ファンブック 光の輪", "夏の星空 3"] {
        let mut page = listing(title, json!(["中村", "鈴木"]), Some("架空書房"));
        page["details"]["publishedOn"] = json!("2023-05-01");
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], Value::Null, "{result}");
    }
}

#[test]
fn a_series_before_the_individual_title_can_follow_it_in_the_catalogue() {
    let mut books = stored_book("青空の追跡者 : 銀河航路拡張ルールブック", json!(["力田"]));
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2016-01-29");
    let mut page = listing(
        "銀河航路 青空の追跡者 (架空文庫)",
        json!(["力田"]),
        Some("架空書房"),
    );
    page["details"]["publishedOn"] = json!("2016-01-29");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    page["title"] = json!("銀河航路 赤空の守護者 (架空文庫)");
    assert_eq!(request("inspect", page, books)["bookId"], Value::Null);
}

#[test]
fn different_isbns_with_store_series_notes_need_a_revision_and_the_same_volume() {
    for (current, previous) in [
        (json!("改訂版"), Value::Null),
        (Value::Null, json!("改訂版（2020年）")),
    ] {
        let mut books = stored_book("星の旅 2 (銀河文庫)", json!(["佐藤", "青木"]));
        books[0]["volume"] = json!("2");
        books[0]["editions"][0]["label"] = previous;
        let mut page = json!({"title":"星の旅 (2) (天体叢書)", "authors":["佐藤","青木"],
            "label":current,"isbns":["9780131103627"],"details":{"publisher":"架空書房"}});
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["ownership"], "otherEdition", "{found}");
        assert_eq!(found["editionId"], Value::Null);
        assert_ne!(
            request("purchase", page.clone(), books.clone())["decision"]["kind"],
            "addEdition"
        );
        // The page gives another number of its work, and the record has none of them.
        page["workIsbns"] = json!(["9780262033848"]);
        assert_eq!(
            request("inspect", page.clone(), books.clone())["ownership"],
            "unowned"
        );
        page["workIsbns"] = json!([]);
        page["title"] = json!("星の旅 (3) (天体叢書)");
        assert_eq!(
            request("inspect", page.clone(), books.clone())["ownership"],
            "unowned"
        );
        page["title"] = json!("星の旅 (2) (天体叢書)");
        page["label"] = Value::Null;
        books[0]["editions"][0]["label"] = Value::Null;
        assert_ne!(request("inspect", page, books)["ownership"], "otherEdition");
    }
}

#[test]
fn a_listing_in_store_spelling_finds_the_book_or_asks_about_it() {
    for (title, authors, name, listed, publisher) in [
        // A catalogue joins the volume and its half.
        (
            "大陸の歴史 第1巻上",
            json!(["山田,太郎,1950-"]),
            "架空文庫 大陸の歴史〈第１巻（上）〉",
            json!(["山田 太郎"]),
            Some("架空書房"),
        ),
        // The store repeats its series after the volume.
        (
            "憐れみの者 上",
            json!(["田村 美佐子"]),
            "架空文庫 修道女シリーズ 憐れみの者〈上〉修道女シリーズ",
            json!(["田村 美佐子"]),
            Some("架空書房"),
        ),
        // The catalogue gives the years of the writer the store names in katakana and Latin.
        (
            "始動の時",
            json!(["Ewers,H.G,1930-"]),
            "始動の時",
            json!(["エーヴェルス，Ｈ．Ｇ．〈Ｅｗｅｒｓ，Ｈ．Ｇ．〉"]),
            None,
        ),
    ] {
        let found = request(
            "inspect",
            listing(name, listed, publisher),
            stored_book(title, authors),
        );
        assert_eq!(found["bookId"], "a", "{name}: {found}");
    }
    for (title, authors, name, listed) in [
        // The store numbers the book in a series the record leaves out, whatever number the title
        // itself holds.
        (
            "王女の小さな月",
            json!(["山田 順子"]),
            "架空文庫 王女の小さな月―魔法の国〈２１〉",
            json!(["山田 順子"]),
        ),
        (
            "星の海 : 100の物語",
            json!(["山田 太郎"]),
            "星の海 : 100の物語―北の海の新書シリーズ 21",
            json!(["山田 太郎"]),
        ),
        (
            "星の海",
            json!(["山田 太郎"]),
            "星の海 : 100の物語―北文庫〈21〉",
            json!(["山田 太郎"]),
        ),
        // A record without writers, under the label the store files it under.
        (
            "データ設計士 : 対応試験DS 2022～2023年版",
            json!([]),
            "ＥＸＡＭＰＲＥＳＳ 情報処理教科書 データ設計士〈２０２２～２０２３年版〉",
            json!(["広田 航二"]),
        ),
        // A record without writers, under another subtitle from the same publisher.
        (
            "動画編集標準講座 : STANDARD 40 LESSONS",
            json!([]),
            "動画編集標準講座 - ＣＳ６対応",
            json!(["高木 和明"]),
        ),
    ] {
        let found = request(
            "inspect",
            listing(name, listed, Some("架空書房")),
            stored_book(title, authors),
        );
        assert_eq!(
            found["decision"]["bookIds"],
            json!(["a"]),
            "{name}: {found}"
        );
    }
}

#[test]
fn a_shared_series_subtitle_or_another_half_of_the_volume_names_another_book() {
    for (title, authors, name, listed) in [
        (
            "赤い猫 推理短篇傑作選",
            json!(["佐藤 一郎", "日下 三蔵"]),
            "架空文庫 ある映画の背景―推理短篇傑作選",
            json!(["鈴木 二郎", "日下 三蔵"]),
        ),
        (
            "大陸の歴史 第1巻下",
            json!(["山田 太郎"]),
            "架空文庫 大陸の歴史〈第１巻（上）〉",
            json!(["山田 太郎"]),
        ),
    ] {
        let found = request(
            "inspect",
            listing(name, listed, Some("架空書房")),
            stored_book(title, authors),
        );
        assert_eq!(found["bookId"], Value::Null, "{name}: {found}");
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
        for name in [
            "第2巻",
            "Vol.2",
            "VOL. 02",
            "Ⅱ",
            "II",
            "(2)",
            "第二巻",
            "二",
            "(二)",
        ] {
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
            "三 : 実践編",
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
    let mut page = json!({"title":"冒険の手引き","authors":["山田と探検会"],"details":{"publisher":"北社","publishedOn":"2024-05-12"}});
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
    let page = json!({"title":"北社(North) 冒険の世界 竜の宝物庫 RPG 北社"});
    let found = request("inspect", page.clone(), json!([book]));
    assert_eq!(found["bookId"], "a");
    assert_eq!(found["ownership"], "unknownEdition");
    let mut other = book.clone();
    other["id"] = json!("b");
    assert_eq!(
        request("inspect", page, json!([book, other]))["ownership"],
        "undetermined"
    );
    let next = json!({"title":"北社(North) 冒険の世界 竜の宝物庫 2 RPG 北社"});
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
fn a_single_revision_needs_the_matching_imprint_and_no_conflicting_label() {
    let mut books = json!([{"id":"a","title":"図解世界の自然と生物事典","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"label":"改訂新版","isbns":["9780306406157"],"details":{"publisher":"学習研究社"}}]}]);
    let mut page = json!({"title":"図解 世界の自然と生物事典","details":{"publisher":"Gakken","publishedOn":"1982-09-01"}});
    // The volume survives even if the catalogue's named part is missing.
    books[0]["title"] = json!("図解世界の自然と生物事典 第6巻 生物");
    books[0]["volume"] = json!("第6巻");
    books[0]["partTitle"] = json!("生物");
    page["title"] = json!("図解 世界の自然と生物事典 (6)");
    // Gakken is the name 学習研究社 goes by now.
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    books[0]["title"] = json!("図解ガッケン世界の自然と生物事典 第6巻 生物");
    page["title"] = json!("図解 ガッケン 世界の自然と生物事典 (6)");
    let result = request("inspect", page.clone(), books.clone());
    assert_eq!(result["editionId"], "copy");
    assert_eq!(result["ownership"], "sameEdition");
    for action in ["purchase", "recordOwnership", "setWish"] {
        assert_ne!(
            request(action, page.clone(), books.clone())["editionId"],
            "copy"
        );
    }
    page["label"] = json!("初版");
    assert_ne!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    page["label"] = Value::Null;
    page["details"]["publisher"] = json!("別社");
    assert_ne!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    page["details"]["publisher"] = json!("Gakken");
    page["title"] = json!("図解 ガッケン 世界の自然と生物事典 (7)");
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn an_isbn_record_without_edition_details_can_identify_the_work_but_not_the_printing() {
    let mut books = stored_book("民事法演習", json!(["佐藤"]));
    books[0]["editions"][0]["series"] = json!([]);
    let mut page = listing("民事法 演習", json!(["佐藤"]), Some("架空書房"));
    let r = request("inspect", page.clone(), books.clone());
    assert_eq!(r["bookId"], "a");
    assert_eq!(r["ownership"], "unknownEdition");
    assert_eq!(r["editionId"], Value::Null);
    books[0]["editions"][0]["owned"] = json!(false);
    books[0]["editions"][0]["wanted"] = json!(true);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["unknownWish"],
        true
    );
    page["isbns"] = json!(["9780306406157"]);
    assert_eq!(request("inspect", page, books)["editionId"], "copy");
}

#[test]
fn a_translation_can_repeat_the_latin_heading_in_kana_but_not_add_another_name() {
    let mut books = stored_book("Starlight スターライト", json!([]));
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2024-09-10");
    let mut page = listing("Starlight日本語版", json!(["山田"]), Some("架空書房"));
    page["details"]["publishedOn"] = json!("2024-01-01");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    books[0]["title"] = json!("Starlight ダンジョン");
    assert_eq!(request("inspect", page, books)["bookId"], Value::Null);
}

#[test]
fn a_numbered_section_in_brackets_completes_the_heading_after_listing_extras() {
    let mut books = stored_book(
        "基礎から学ぶ英語〈Part1-4会話〉 : 例文つき",
        json!(["佐藤"]),
    );
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2025-06-07");
    for (part, expected) in [
        ("1‐4", json!("copy")),
        ("5‐6", Value::Null),
        ("14", Value::Null),
    ] {
        let mut page = listing(
            &format!("新形式対応 CD2枚付 基礎から学ぶ英語[Part {part} 会話]"),
            json!(["佐藤"]),
            Some("架空書房"),
        );
        page["details"]["publishedOn"] = json!("2025-06-07");
        assert_eq!(
            request("inspect", page, books.clone())["editionId"],
            expected
        );
    }
}

#[test]
fn a_collective_first_volume_can_warn_of_a_wish_but_not_identify_its_contributors_book() {
    let mut books = stored_book("自然環境史叢書", json!(["自然環境史研究会"]));
    books[0]["volume"] = json!("1");
    books[0]["editions"][0]["owned"] = json!(false);
    books[0]["editions"][0]["wanted"] = json!(true);
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2024-08-02");
    let mut page = listing(
        "図説自然環境史大全",
        json!(["加藤", "鈴木", "斎藤"]),
        Some("架空書房"),
    );
    page["details"]["publishedOn"] = json!("2024-08-02");
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["decision"]["kind"], "chooseBook");
    assert_eq!(found["otherWanted"], json!(["自然環境史叢書"]));
    assert_eq!(found["bookId"], Value::Null);
    page["details"]["publishedOn"] = json!("2024-08-03");
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn annual_headings_keep_the_subject_when_the_series_moves_or_the_exam_changes() {
    let mut books = stored_book("DX試験過去問題集短期合格. 令和6年度秋期", json!([]));
    let mut page = listing(
        "短期合格DX試験過去問題集〈令和7年度春期〉",
        json!(["佐藤"]),
        Some("架空書房"),
    );
    let result = request("inspect", page.clone(), books.clone());
    assert_eq!(result["ownership"], "otherEdition", "{result}");
    page["title"] = json!("短期合格DX試験過去問題集〈令和6年度秋期〉");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    books[0]["title"] = json!("DX試験 : 対応科目DX 2024年版");
    page["title"] = json!("架空文庫 DX試験CBT対応〈2025年版〉");
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["decision"]["bookIds"], json!(["a"]), "{found}");
    page["title"] = json!("架空文庫 AX試験CBT対応〈2025年版〉");
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}
#[test]
fn the_publisher_alone_cannot_identify_a_revision_of_an_undated_listing() {
    let mut page = json!({"title":"観察手帳","authors":["山田"],"details":{"publisher":"北社"}});
    let books = json!([{"id":"work","title":"観察手帳","authors":["山田"],"wanted":false,
        "editions":[{"id":"revised","owned":true,"label":"改訂版（2024年）","isbns":[],
            "details":{"publisher":"北社"}}]}]);
    let result = request("inspect", page.clone(), books.clone());
    assert_eq!(result["bookId"], "work");
    assert_eq!(result["editionId"], Value::Null);
    assert_eq!(result["ownership"], "unknownEdition");
    page["label"] = json!("改訂版");
    assert_eq!(request("inspect", page, books)["editionId"], "revised");
}

#[test]
fn a_shared_heading_and_ending_do_not_identify_a_different_work_or_its_wish() {
    let books = json!([{"id":"variant","title":"島の記録 After12人の旅","authors":["小林"],"wanted":false,
        "editions":[{"id":"wish","owned":false,"wanted":true,"isbns":[],"details":{"publisher":"北社"}}]}]);
    for title in ["島の記録 12人の旅", "島の記録 After 12人の旅"] {
        let page = json!({"title":title,"authors":["小林"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        if title.contains("After") {
            assert_eq!(result["editionId"], "wish");
            assert_eq!(result["wanted"], true);
        } else {
            assert_eq!(result["bookId"], Value::Null);
            assert_eq!(result["ownership"], "unowned");
            assert_ne!(result["wanted"], true);
        }
    }
}

#[test]
fn a_clipped_subtitle_preserves_the_whole_heading_and_cannot_pick_between_two_endings() {
    let book = |id: &str, tail: &str| {
        json!({"id":id,"title":format!("測量の基本 : 道具を使って地形を調べる{tail}"),
            "authors":["佐藤"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"東社"}}]})
    };
    let page = json!({"title":"測量の基本 道具を使って地形を調べ","authors":["佐藤"],"details":{"publisher":"東社"}});
    let a = book("a", "方法");
    let b = book("b", "目的");
    assert_eq!(
        request("inspect", page.clone(), json!([a]))["editionId"],
        "a"
    );
    for books in [json!([a, b]), json!([b, a])] {
        let result = request("inspect", page.clone(), books);
        assert_eq!(result["decision"]["kind"], "chooseBook");
        assert_eq!(result["bookId"], Value::Null);
    }
}

#[test]
fn a_distant_sibling_is_not_a_reprint_and_a_series_is_not_one_of_its_parts() {
    let book = |id: &str, title: &str, date: Option<&str>| {
        json!({"id":id,"title":title,"authors":["佐藤"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"東社","publishedOn":date}}]})
    };
    let mut page = json!({"title":"氷河の研究","authors":["佐藤"],"details":{"publisher":"東社","publishedOn":"2010-04-12"}});
    let a = book("a", "氷河の研究 北極調査", None);
    let b = book("b", "氷河の研究 南極調査", None);
    let dated = book("c", "氷河の研究 南極調査", Some("2023-01-01"));
    for books in [json!([a, b]), json!([b, a]), json!([dated])] {
        assert_eq!(
            request("inspect", page.clone(), books)["ownership"],
            "unowned"
        );
    }
    page["title"] = json!("氷河の研究 南極調査");
    assert_eq!(
        request("inspect", page, json!([dated]))["ownership"],
        "otherEdition"
    );
}

#[test]
fn a_title_without_its_subtitle_reaches_another_printing_only_with_every_writer() {
    let books = json!([{"id":"a","title":"氷河の研究 : 南極調査の記録","authors":["佐藤 花子","田中 一郎"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],
            "details":{"publisher":"東社","publishedOn":"2010-04-12"}}]}]);
    for (credited, expected) in [
        (json!(["佐藤 花子", "田中 一郎"]), "otherEdition"),
        (json!(["佐藤 花子"]), "unowned"),
    ] {
        let page = json!({"title":"氷河の研究","authors":credited,
            "details":{"publisher":"東社","publishedOn":"2023-01-01"}});
        let found = request("inspect", page, books.clone());
        assert_eq!(found["ownership"], expected, "{credited} {found}");
    }
}

#[test]
fn an_edition_in_the_heading_belongs_only_to_a_single_unlabelled_copy() {
    let mut book = json!({"id":"a","title":"観測の手引き（第3版）","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"]}]});
    let page = json!({"title":"観測の手引き 第３版","authors":["佐藤"]});
    assert_eq!(
        request("inspect", page.clone(), json!([book]))["editionId"],
        "copy"
    );
    let older = json!({"title":"観測の手引き 第2版","authors":["佐藤"]});
    assert_eq!(
        request("inspect", older, json!([book]))["ownership"],
        "otherEdition"
    );
    book["editions"][0]["label"] = json!("第2版");
    assert_eq!(
        request("inspect", page, json!([book]))["ownership"],
        "otherEdition"
    );
}

#[test]
fn a_joint_credit_is_scoped_to_the_japanese_isbn_registrant() {
    let book = json!({"id":"a","title":"設計の作法","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784801231238"],"details":{"publisher":"東社（発売）"}}]});
    let page = json!({"title":"設計の作法","authors":["佐藤"],"details":{"publisher":"西社","publishedOn":"2025-04-10"}});
    for (isbn, names, expected) in [
        ("9784801233218", "西社 : 東社", "sameEdition"),
        ("9784801331235", "西社 : 東社", "unknownEdition"),
        ("9784801233218", "西社 : 南社", "unknownEdition"),
        ("9784801233218", "西社", "unknownEdition"),
    ] {
        let other = json!({"id":"b","title":"植物図鑑","authors":["高橋"],"wanted":false,
            "editions":[{"id":"other","owned":true,"isbns":[isbn],"details":{"publisher":names}}]});
        for books in [json!([book, other]), json!([other, book])] {
            assert_eq!(
                request("inspect", page.clone(), books)["ownership"],
                expected
            );
        }
    }
    // A longer title does not name the edition that states a revision of its own.
    let mut page = page;
    page["title"] = json!("設計の作法 - 西社の本");
    let mut book = book;
    book["editions"][0]["label"] = json!("新装版");
    let other = json!({"id":"b","title":"植物図鑑","authors":["高橋"],"wanted":false,
        "editions":[{"id":"other","owned":true,"isbns":["9784801233218"],"details":{"publisher":"西社 : 東社"}}]});
    assert_eq!(
        request("inspect", page, json!([book, other]))["ownership"],
        "unknownEdition"
    );
}

#[test]
fn the_length_of_a_japanese_registrant_follows_its_first_digits() {
    for (stored, sibling, stranger) in [
        ("9784150000011", "9784159999910", "9784169999917"),
        ("9784201000014", "9784201999912", "9784202999911"),
        ("9784699000015", "9784699999913", "9784698999914"),
        ("9784850000014", "9784850009918", "9784850019917"),
        ("9784899990017", "9784899999911", "9784899989912"),
        ("9784900000018", "9784900000919", "9784900001916"),
        ("9784949999014", "9784949999915", "9784949998918"),
    ] {
        let page = json!({"title":"設計の作法","authors":["佐藤"],"details":{"publisher":"西社","publishedOn":"2025-04-10"}});
        for (other, expected) in [(sibling, "sameEdition"), (stranger, "unknownEdition")] {
            let books = json!([
                {"id":"a","title":"設計の作法","authors":["佐藤"],"wanted":false,
                 "editions":[{"id":"copy","owned":true,"isbns":[stored],"details":{"publisher":"東社（発売）"}}]},
                {"id":"b","title":"植物図鑑","authors":["高橋"],"wanted":false,
                 "editions":[{"id":"other","owned":true,"isbns":[other],"details":{"publisher":"西社 : 東社"}}]}
            ]);
            assert_eq!(
                request("inspect", page.clone(), books)["ownership"],
                expected,
                "{stored} {other}"
            );
        }
    }
}

#[test]
fn a_distributor_without_a_joint_credit_needs_an_unambiguous_publisher() {
    let book = |id: &str, title: &str, publisher: &str, isbn: &str| {
        json!({"id":id,"title":title,"authors":["小林"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[isbn],"details":{"publisher":publisher}}]})
    };
    let page = json!({"title":"観察日誌","authors":["小林"],"details":{"publisher":"西社","publishedOn":"2025-04-10"}});
    let target = book("a", "観察日誌", "東社", "9784801231238");
    let imprint = book("b", "水の科学", "西社", "9784801233218");
    let distributor = book("c", "野鳥図鑑", "東社（発売）", "9784801215122");
    let rival = book("d", "海洋図鑑", "南社", "9784801200128");
    for (books, expected) in [
        (json!([target, imprint]), "unknownEdition"),
        (json!([target, distributor]), "unknownEdition"),
        (json!([target, imprint, distributor]), "sameEdition"),
        (
            json!([target, imprint, distributor, rival]),
            "unknownEdition",
        ),
    ] {
        assert_eq!(
            request("inspect", page.clone(), books)["ownership"],
            expected
        );
    }
}

#[test]
fn a_numbered_title_may_be_clipped_but_its_prefix_and_volume_must_agree() {
    let books = json!([{"id":"a","title":"山と海と森を歩いて生き物の暮らしを調べる旅（６）",
        "authors":["佐藤"],"wanted":false,"editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (title, expected) in [
        ("山と海と森を歩いて生き物の暮らしを調べ 〈６〉", true),
        ("山と海と森を歩いて生き物の暮らしを調べ 〈５〉", false),
        ("山と海と森を歩いて生き物の暮らしを追う 〈６〉", false),
    ] {
        let page = json!({"title":title,"authors":["佐藤"]});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"] == "copy",
            expected
        );
    }
}

#[test]
fn a_listing_cut_inside_the_part_of_a_volume_still_names_it() {
    let books = json!([{"id":"book","title":"初めてのWebGL 2 : JavaScriptで開発するリアルタイム3Dアプリケーション",
        "volume":"2","partTitle":"JavaScriptで開発するリアルタイム3Dアプリケーション",
        "authors":["Farhad Ghayour","Diego Cantor","あんどう やすし"],
        "authorRoles":[{"name":"あんどう やすし","role":"訳"}],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784873119373"],
            "details":{"publisher":"オライリー・ジャパン"}}]}]);
    let page = |title: &str| {
        json!({"title":title,"authors":["ファルハード・ガユール","ディエゴ・カントル"],
            "details":{"publisher":"オライリー・ジャパン"}})
    };
    let r = request(
        "inspect",
        page("初めてのＷｅｂＧＬ ２ - ＪａｖａＳｃｒｉｐｔで開発するリアルタイム３Ｄアプ"),
        books.clone(),
    );
    assert_eq!(r["bookId"], "book", "{r}");
    assert_eq!(r["ownership"], "unknownEdition", "{r}");
    // A part the listing gives otherwise is another volume.
    let r = request(
        "inspect",
        page("初めてのＷｅｂＧＬ ２ - Ｐｙｔｈｏｎで開発するリアルタイム３Ｄアプ"),
        books,
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
}

#[test]
fn a_store_can_credit_a_writer_using_a_reading_and_the_original_spelling() {
    let books = json!([{"id":"a","title":"光の研究","authors":["Müller,AnnaMaria"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (name, expected) in [
        (
            "ミュラー，アンナ・マリア〈Ｍ¨ｕｌｌｅｒ，Ａｎｎａ Ｍａｒｉａ〉",
            true,
        ),
        (
            "ミュラー，アンナ・マリア〈Ｍ¨ｕｌｌｅｒ，Ａｎｎａ Ｍａｒｉｅ〉",
            false,
        ),
    ] {
        let page = json!({"title":"光の研究","authors":[name]});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"] == "copy",
            expected
        );
    }
}

#[test]
fn a_volume_attached_to_the_title_can_have_padding_but_not_a_different_number() {
    let books = json!([{"id":"guide","title":"地形観察記録０２","authors":["田中"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (volume, expected) in [("2", "sameEdition"), ("03", "unowned"), ("20", "unowned")] {
        let page = json!({"title":format!("地形観察記録〈{volume}〉"),"authors":["田中"]});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected
        );
    }
}

#[test]
fn an_inverted_latin_name_can_match_an_unspaced_credit_only_in_full() {
    let book = |author: &str| {
        json!({"id":"book","title":"氷河の研究","authors":[author],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]})
    };
    for (author, other, expected) in [
        (
            "Ｍａｒｔｉｎ，Ａｎｎｅ Ｒｏｓｅ",
            "AnneRoseMartin",
            "sameEdition",
        ),
        ("AnneRoseMartin", "Martin, Anne Rose", "sameEdition"),
        ("Martin, Anne Rose", "AnneRuthMartin", "unowned"),
        ("Martin, Anne Rose", "RoseAnneMartin", "unowned"),
    ] {
        let page = json!({"title":"氷河の研究","authors":[author]});
        assert_eq!(
            request("inspect", page, json!([book(other)]))["ownership"],
            expected
        );
    }
}

#[test]
fn a_foreign_name_in_the_other_order_is_the_same_writer_but_a_japanese_one_is_another() {
    for (author, other, expected) in [
        ("J.K.Rowling", "Rowling, J. K, 1965-", "sameEdition"),
        ("C・G・ユング", "ユングC.G.", "sameEdition"),
        ("エレーヌ・浜名", "浜名エレーヌ", "sameEdition"),
        ("花夜光", "夜光, 花", "unowned"),
    ] {
        let page = json!({"title":"氷河の研究","authors":[author]});
        let books = json!([{"id":"book","title":"氷河の研究","authors":[other],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
        assert_eq!(
            request("inspect", page, books)["ownership"],
            expected,
            "{author} / {other}"
        );
    }
}

/// A book credited to `stored`, and a page of its title credited to `credited` with an ISBN the
/// book does not have.
fn renumbered(stored: &Value, credited: &Value) -> (Value, Value) {
    (
        json!([{"id":"book","title":"氷河の研究","authors":stored,"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社","publishedOn":"2020-04-10"}}]}]),
        json!({"title":"氷河の研究","authors":credited,"isbns":["9780262033848"]}),
    )
}

#[test]
fn a_new_isbn_names_the_book_however_a_source_writes_its_writers() {
    for (one, other) in [
        (json!(["J.K.Rowling"]), json!(["Rowling, J. K, 1965-"])),
        (json!(["C・G・ユング"]), json!(["ユングC.G."])),
        (
            json!(["ポール・オースター(Paul Auster)"]),
            json!(["ポール・オースター"]),
        ),
        (
            json!(["鈴木 花子", "田中 一郎"]),
            json!(["田中 一郎", "鈴木 花子"]),
        ),
        (json!(["大和和紀"]), json!(["大和", "和紀"])),
        // Neither side counts a person whom one of them says only to have helped.
        (
            json!(["田中 一郎", "鈴木 花子"]),
            json!(["田中 一郎", "鈴木 花子(監修)"]),
        ),
        (
            json!(["田中 一郎"]),
            json!(["田中 一郎", "協力：鈴木 花子"]),
        ),
    ] {
        for (stored, credited) in [(&one, &other), (&other, &one)] {
            let (books, page) = renumbered(stored, credited);
            let found = request("inspect", page.clone(), books.clone());
            assert_eq!(found["ownership"], "unknownEdition", "{found}");
            let bought = request("purchase", page, books);
            assert_eq!(bought["bookId"], "book", "{stored} {credited} {bought}");
            assert_eq!(bought["decision"]["kind"], "chooseEdition", "{bought}");
        }
    }
}

#[test]
fn a_writer_is_known_with_or_without_the_letters_of_one_language() {
    for (own, plain) in [
        ("Jo Nesbø", "Jo Nesbo"),
        ("Stanisław Lem", "Stanislaw Lem"),
        ("Nguyễn Đình Thi", "Nguyen Dinh Thi"),
        ("Arnaldur Indriðason", "Arnaldur Indridason"),
        ("Sait Faik Abasıyanık", "Sait Faik Abasiyanik"),
        ("Aleida Aßmann", "Aleida Assmann"),
        ("Karsten Alnæs", "Karsten Alnaes"),
        ("Jean Lebœuf", "Jean Leboeuf"),
        ("Þórarinn Eldjárn", "Thorarinn Eldjarn"),
    ] {
        for (stored, credited) in [(own, plain), (plain, own)] {
            let (books, page) = renumbered(&json!([stored]), &json!([credited]));
            let bought = request("purchase", page, books);
            assert_eq!(bought["bookId"], "book", "{stored} {credited} {bought}");
        }
    }
}

#[test]
fn a_writer_who_may_be_another_is_asked_about_before_a_write() {
    for (stored, credited) in [
        ("Martin Fowler", "マーティン・ファウラー"),
        ("架空規格協会", "架空規格協会編集部"),
        ("Anne Rose Martin", "Anne Martin"),
        // Given names after one family name, and a name in two scripts, may be spelled otherwise.
        ("松村 みか", "松村 美香"),
        ("細川 知栄子", "細川 智栄子"),
        ("夏目 漱石", "ナツメ・ソウセキ"),
    ] {
        let (mut books, mut page) = renumbered(&json!([stored]), &json!([credited]));
        for action in ["inspect", "purchase"] {
            let r = request(action, page.clone(), books.clone());
            assert!(offered(&r), "{action} {stored} {credited} {r}");
        }
        // The same numbered edition shows the book, and still does not tell who wrote it.
        page["label"] = json!("第2版");
        books[0]["editions"][0]["label"] = json!("第2版");
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["bookId"], "book", "{stored} {credited} {found}");
        let reasons = found["reasons"].as_array().expect("reasons");
        assert!(reasons.contains(&json!("inferredBook")), "{found}");
        let bought = request("purchase", page, books);
        assert!(offered(&bought), "{stored} {credited} {bought}");
    }
}

#[test]
fn a_society_that_supervises_the_book_of_its_committee_is_not_taken_for_the_committee() {
    let committee = json!(["架空医学会(監修)", "架空医学会指針委員会(編)"]);
    for (credited, kind) in [
        (committee.clone(), "chooseEdition"),
        (
            json!(["架空医学会", "架空医学会指針委員会"]),
            "chooseEdition",
        ),
        (json!(["架空医学会指針委員会"]), "chooseEdition"),
        (json!(["架空医学会"]), "chooseBook"),
        // Another committee of the society is not the society itself.
        (
            json!([
                "架空医学会(監修)",
                "架空医学会指針委員会(編)",
                "架空医学会腰痛部会(編)"
            ]),
            "chooseBook",
        ),
    ] {
        for (one, other) in [(&committee, &credited), (&credited, &committee)] {
            let (books, page) = renumbered(one, other);
            let bought = request("purchase", page, books);
            assert_eq!(bought["decision"]["kind"], kind, "{one} {other} {bought}");
        }
    }
}

#[test]
fn a_person_who_may_be_the_supervisor_of_another_source_settles_no_book() {
    for (one, other) in [
        // The only name of one side is, or sounds like, that of the supervisor of the other.
        (
            json!(["山田 太郎", "佐藤 花子(監修)"]),
            json!(["佐藤 花子"]),
        ),
        (
            json!(["山田 太郎", "Smith, John(監修)"]),
            json!(["ジョン・スミス"]),
        ),
        (
            json!(["山田 太郎", "Smith, John(監修)"]),
            json!(["山田 太郎", "ジョン・スミス"]),
        ),
    ] {
        for (stored, credited) in [(&one, &other), (&other, &one)] {
            let (books, page) = renumbered(stored, credited);
            for action in ["inspect", "purchase"] {
                let r = request(action, page.clone(), books.clone());
                assert!(offered(&r), "{action} {stored} {credited} {r}");
            }
        }
    }
}

#[test]
fn a_page_of_the_title_of_a_book_by_others_is_another_book_with_or_without_an_isbn() {
    for (stored, credited) in [
        ("田中 花子", "鈴木 一郎"),
        ("小林 幸子", "小林 重芳"),
        ("夜光, 花", "花夜光"),
        ("Martin, Anne Rose", "Anne Ruth Martin"),
        ("Martin Fowler", "ロバート・グリーン"),
    ] {
        let (books, mut page) = renumbered(&json!([stored]), &json!([credited]));
        for isbns in [json!(["9780262033848"]), json!([])] {
            page["isbns"] = isbns;
            for action in ["inspect", "purchase"] {
                let r = request(action, page.clone(), books.clone());
                assert_eq!(r["ownership"], "unowned", "{stored} {page} {r}");
            }
        }
    }
}

#[test]
fn replacing_a_subject_between_shared_words_changes_the_book() {
    let book = |name: &str| {
        json!({"id":name,"title":format!("はじめて学ぶ {name} の基礎と応用"),"authors":["研究会"],"wanted":false,
            "editions":[{"id":name,"owned":true,"isbns":[],"details":{"publisher":"北社"}}]})
    };
    for (name, other) in [("Kotlin", "Swift"), ("Swift", "Kotlin")] {
        let page = json!({"title":format!("開発入門 はじめて学ぶ {name} の基礎と応用"),
            "authors":["研究会"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page.clone(), json!([book(other)]))["ownership"],
            "unowned"
        );
        for books in [
            json!([book(name), book(other)]),
            json!([book(other), book(name)]),
        ] {
            assert_eq!(request("inspect", page.clone(), books)["editionId"], name);
        }
    }
}

fn offered(outcome: &Value) -> bool {
    outcome["ownership"] == "undetermined"
        && outcome["decision"]["kind"] == "chooseBook"
        && outcome["decision"]["bookIds"] == json!(["book"])
}

#[test]
fn an_annual_volume_may_spell_its_era_year_in_kanji_or_add_the_western_year() {
    let books = |title: &str| {
        json!([{"id":"book","title":title,"authors":["北社出版株式会社"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9784297158170"],
                "details":{"publisher":"北社"}}]}])
    };
    let page =
        |title: &str| json!({"title":title,"authors":["北社出版"],"details":{"publisher":"北社"}});
    for (listing, stored) in [
        (
            "作図暦手帳〈令和９年（２０２７）〉",
            "令和九年作図暦手帳2027",
        ),
        ("作図暦手帳〈平成１年〉", "平成元年作図暦手帳"),
    ] {
        let r = request("inspect", page(listing), books(stored));
        assert!(offered(&r), "{listing} {r}");
    }
    for listing in [
        "作図暦手帳〈令和１０年（２０２８）〉",
        "作図暦手帳〈令和８年（２０２６）〉",
    ] {
        let r = request("inspect", page(listing), books("令和九年作図暦手帳2027"));
        assert_eq!(r["ownership"], "unowned", "{listing} {r}");
    }
}

#[test]
fn a_shared_exam_year_is_not_evidence_for_another_subject() {
    let book = |topic: &str| {
        json!({"id":topic,"title":format!("実力講座 {topic} 令和08年"),
        "authors":["資格研究会"],"wanted":false,
        "editions":[{"id":topic,"owned":true,"isbns":[],"details":{"publisher":"北社"}}]})
    };
    let page = json!({"title":"実力講座 建築構造 令和０８年","authors":["資格研究会"],
        "details":{"publisher":"北社","publishedOn":"2025-12-21"}});
    assert_eq!(
        request("inspect", page.clone(), json!([book("施工管理")]))["ownership"],
        "unowned"
    );
    assert_eq!(
        request("inspect", page, json!([book("施工管理"), book("建築構造")]))["editionId"],
        "建築構造"
    );
}

#[test]
fn an_alternate_spelling_before_a_shared_name_is_not_a_replaced_subject() {
    let books = json!([{"id":"book","title":"星の旅 ORION オリオン","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"北社"}}]}]);
    let page = json!({"title":"星の旅 ガイドブック オリオン","authors":["山田"],"details":{"publisher":"北社"}});
    assert_eq!(request("inspect", page, books)["editionId"], "copy");
}

#[test]
fn a_parallel_title_does_not_replace_the_subtitle_or_volume() {
    let books = json!([{"id":"book","title":"北の森 2 = Forests of the North : 野鳥の生態",
        "authors":["山田"],"wanted":false,"editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (title, expected) in [
        ("北の森 2―野鳥の生態", true),
        ("北の森 3―野鳥の生態", false),
        ("北の森 2―冬の動物", false),
    ] {
        let page = json!({"title":title,"authors":["山田"]});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"] == "copy",
            expected
        );
    }
}

#[test]
fn a_special_edition_in_a_note_distinguishes_copies_but_the_medium_does_not() {
    let book = |id: &str, suffix: &str| {
        json!({"id":id,"title":format!("航海日誌 2{suffix}"),"authors":["小林"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"北社"}}]})
    };
    let plain = book("ordinary", "");
    let bonus = book("special", "【別冊付き特装版】");
    for (suffix, target, absent) in [
        ("【別冊付き特装版】", "special", &plain),
        ("【電子書籍】", "ordinary", &bonus),
    ] {
        let page = json!({"title":format!("航海日誌 2{suffix}"),"authors":["小林"],"details":{"publisher":"北社"}});
        for books in [json!([plain, bonus]), json!([bonus, plain])] {
            assert_eq!(request("inspect", page.clone(), books)["editionId"], target);
        }
        assert_eq!(
            request("inspect", page, json!([absent]))["ownership"],
            "otherEdition"
        );
    }

    let mut combined = bonus;
    combined["editions"] = json!([
        {"id":"plain","owned":true,"isbns":[],"label":"通常版"},
        {"id":"insert","owned":true,"isbns":[],"label":"別冊付き特装版"}
    ]);
    for (suffix, id) in [("", "plain"), (" 別冊付特装版", "insert")] {
        let page = json!({"title":format!("航海日誌 2{suffix}"),"authors":["小林"]});
        assert_eq!(request("inspect", page, json!([combined]))["editionId"], id);
    }
}

#[test]
fn a_numbered_special_edition_is_another_edition_of_the_same_book() {
    let details = json!({"publisher":"北社"});
    let book = |suffix: &str| {
        json!([{"id":"book","title":format!("航海日誌{suffix}"),"authors":["小林"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":details}]}])
    };
    for (stored, listed) in [
        ("", "【特装版】"),
        ("", " 特装版"),
        ("", "【別冊付き特装版】"),
        // The plain listing may be the special edition with its name left out.
        (" 特装版", ""),
        ("【別冊付き特装版】", ""),
    ] {
        for number in [
            json!({"isbns":["9780131103627"]}),
            json!({"identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]}),
        ] {
            let mut page =
                json!({"title":format!("航海日誌{listed}"),"authors":["小林"],"details":details});
            page.as_object_mut()
                .unwrap()
                .extend(number.as_object().unwrap().clone());
            for action in ["inspect", "purchase"] {
                let found = request(action, page.clone(), book(stored));
                if listed.is_empty() {
                    assert_ne!(found["ownership"], "owned", "{stored}: {found}");
                    assert_ne!(found["ownership"], "unowned", "{stored}: {found}");
                    continue;
                }
                assert_eq!(
                    found["bookId"], "book",
                    "{action} {stored}/{listed}: {found}"
                );
                assert_eq!(
                    found["editionId"],
                    Value::Null,
                    "{stored}/{listed}: {found}"
                );
                assert_eq!(
                    found["ownership"], "unknownEdition",
                    "{stored}/{listed}: {found}"
                );
            }
        }
    }
}

#[test]
fn a_common_manual_or_edition_suffix_cannot_supply_a_missing_work_name() {
    for (stored, listing) in [
        ("北の王国 上級ルールブック", "天空の騎士団 上級ルールブック"),
        (
            "北の王国 : The 2nd Edition",
            "北の王国 星降る街 The 2nd Edition",
        ),
        ("北の王国 2E 動物図鑑", "北の王国 2E 特選・動物図鑑"),
    ] {
        let books = json!([{"id":"a","title":stored,"authors":["山田","調査会"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"北社"}}]}]);
        let page = json!({"title":listing,"authors":["調査会"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books)["ownership"],
            "unowned",
            "{listing}"
        );
    }
}

#[test]
fn a_core_manual_needs_corroboration_beyond_the_name_of_the_game() {
    let books = json!([{"id":"a","title":"北の王国","authors":["小林"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"冒険選書"}]}]}]);
    for (title, expected) in [
        ("北の王国基本ルールブック", "undetermined"),
        ("北の王国基本ルールブック (冒険選書)", "unknownEdition"),
    ] {
        let page = json!({"title":title,"authors":["小林"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected
        );
    }
}

#[test]
fn a_distributor_named_by_the_edition_can_be_the_store_publisher() {
    let books = json!([{"id":"work","title":"観察日記","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"label":"2023年版（南社発売）","isbns":[],
            "details":{"publisher":"北社"}}]}]);
    for (publisher, expected) in [("南社", "sameEdition"), ("東社", "unknownEdition")] {
        let page = json!({"title":"観察日記","authors":["山田"],"details":{"publisher":publisher,"publishedOn":"2023-09-22"}});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected
        );
    }
}

#[test]
fn an_ordinal_belongs_to_the_edition_even_in_an_expanded_store_title() {
    let books = json!([{"id":"atlas","title":"世界地図 風の島","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"third","owned":true,"label":"The 3rd Edition","isbns":[],
            "details":{"publisher":"北社"}}]}]);
    for ordinal in ["The3rd Edition", "The 3rd Edition", "The 2nd Edition"] {
        let page = json!({"title":format!("世界地図 {ordinal} サプリメント 風の島"),
            "authors":["佐藤"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["editionId"] == "third", ordinal != "The 2nd Edition");
    }
}

#[test]
fn an_attached_roman_volume_needs_both_the_matching_number_and_part() {
    let books = json!([{"id":"work","title":"Atlas IV : 春の星空","volume":"IV","partTitle":"春の星空",
        "authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"東社"}}]}]);
    for (title, expected) in [
        ("AtlasIV-アトラス・春の星空", true),
        ("AtlasVI-アトラス・春の星空", false),
        ("AtlasIV-アトラス・夏の星空", false),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"東社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["editionId"] == "copy", expected, "{title}");
    }
}

#[test]
fn a_date_range_in_a_part_title_can_move_but_not_change() {
    let books = json!([{"id":"work","title":"気象日誌 BOOK 2 前編 : 4月-6月",
        "volume":"BOOK 2 前編","partTitle":"4月-6月","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"東社"}}]}]);
    for (range, expected) in [("4月ー6月", true), ("4月ー7月", false)] {
        let page = json!({"title":format!("気象日誌 BOOK2〈{range}〉前編"),
            "authors":["山田"],"details":{"publisher":"東社"}});
        let found = request("inspect", page, books.clone());
        assert_eq!(found["editionId"] == "copy", expected, "{range}");
    }
}

#[test]
fn a_reordered_title_with_a_description_is_not_blocked_by_the_series_manual() {
    let book = |id: &str, tail: &str| {
        json!({"id":id,"title":format!("銀河航路の探検隊 {tail}"),"authors":["佐藤"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"東社"}}]})
    };
    let page = json!({"title":"春の星空 : 銀河航路の探検隊 天体観測サプリメント",
        "authors":["佐藤"],"details":{"publisher":"東社"}});
    let part = book("guide", "春の星空");
    let manual = book("manual", "ルールブック");
    for books in [json!([part, manual]), json!([manual, part])] {
        let found = request("inspect", page.clone(), books);
        assert_eq!(found["editionId"], "guide");
    }
    assert_eq!(
        request("inspect", page, json!([manual]))["ownership"],
        "unowned"
    );
}

#[test]
fn an_uncoded_issue_preserves_wishes_and_rejects_competing_editions() {
    let mut books = json!([{"id":"a","title":"ゲームの挑戦 (研究別冊 (02))","authors":[],"wanted":false,
        "editions":[{"id":"wish","owned":false,"wanted":true,"isbns":["9780306406157"]}]}]);
    let page = json!({"title":"ゲームの挑戦 (研究別冊 (０２))"});
    let result = request("inspect", page.clone(), books.clone());
    assert_eq!(result["bookId"], Value::Null);
    assert_eq!(result["editionId"], Value::Null);
    assert_eq!(
        result["otherWanted"],
        json!(["ゲームの挑戦 (研究別冊 (02))"])
    );
    assert_eq!(result["wanted"], false);
    assert_eq!(result["ownership"], "undetermined");
    books[0]["editions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"old","owned":true,"isbns":["9780131103627"]}));
    assert_eq!(request("inspect", page, books)["editionId"], Value::Null);
}

#[test]
fn a_release_dated_the_first_of_january_states_only_its_year() {
    let books = json!([{"id":"a","title":"冒険のシナリオ集","authors":["編集会"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社","publishedOn":"2022-10-20"}}]}]);
    for (date, expected) in [
        ("2022-10-20", true),
        ("2022-01-01", true),
        ("2021-01-01", false),
        ("2022-08-10", false),
    ] {
        let page = json!({"title":"冒険のシナリオ集","authors":["編集会"],"details":{"publisher":"北社合同会社","publishedOn":date}});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"] == "copy",
            expected
        );
    }
}

#[test]
fn a_store_collection_is_not_a_volume_and_a_date_can_separate_editions() {
    let older = json!({"id":"old","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社","publishedOn":"2021-03-04"}});
    let newer = json!({"id":"new","owned":false,"wanted":true,"isbns":["9780131103627"],"label":"新版","details":{"publisher":"北社","publishedOn":"2024-09-01"}});
    let mut page = json!({"title":"野鳥図鑑 (3) (自然新書 白 7-12)","authors":["小川"],"details":{"publisher":"東社/北社","publishedOn":"2021-03-04"}});
    for editions in [json!([older, newer]), json!([newer, older])] {
        let books = json!([{"id":"birds","title":"野鳥図鑑 3","volume":"3","authors":["小川"],"wanted":false,"editions":editions}]);
        assert_eq!(
            request("inspect", page.clone(), books.clone())["editionId"],
            "old"
        );
        page["title"] = json!("野鳥図鑑 (4) (自然新書 白 7-12)");
        assert_eq!(
            request("inspect", page.clone(), books.clone())["bookId"],
            Value::Null
        );
        page["title"] = json!("野鳥図鑑 (3) (自然新書 白 7-12)");
        page["details"]["publishedOn"] = Value::Null;
        assert_eq!(
            request("inspect", page.clone(), books)["editionId"],
            Value::Null
        );
        page["details"]["publishedOn"] = json!("2021-03-04");
    }
}

#[test]
fn another_subtitle_under_the_same_title_proper_is_another_book() {
    let books = json!([{"id":"a","title":"植物の旅 : 種子の地図","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"recent","isbns":["9780306406157"],"owned":true,
            "predecessors":[{"isbn":"9780306406157","previous":"9780131103627"}],
            "details":{"publisher":"北社","publishedOn":"2025-03-15"}}]}]);
    for (title, author, expected) in [
        ("植物の旅 : 風に乗る種子", "佐藤", "unowned"),
        ("植物の旅 : 風に乗る種子", "山本", "unowned"),
        ("植物の旅 2 : 風に乗る種子", "佐藤", "unowned"),
        ("動物の旅 : 風に乗る種子", "佐藤", "unowned"),
    ] {
        let product = json!({"title":title,"authors":[author],"details":{"publisher":"北社","publishedOn":"2001-09-20"}});
        let r = request("inspect", product.clone(), books.clone());
        assert_eq!(r["ownership"], expected, "{title} {author}");
        assert_eq!(r["editionId"], Value::Null);
        assert_eq!(
            request("purchase", product, books.clone())["bookId"],
            Value::Null
        );
    }
}

#[test]
fn a_listing_of_the_title_proper_alone_is_not_the_edition_a_subtitle_states() {
    let books = json!([{"id":"second","title":"ナイトウィザード : the 2nd edition",
        "authors":["菊池 たけし"],"wanted":false,
        "editions":[{"id":"owned","isbns":["9784757737587"],"owned":true,
            "details":{"publisher":"エンターブレイン","publishedOn":"2007-10-01"}}]}]);
    let first = json!({"title":"ナイトウィザード","authors":["菊池たけし"],
        "details":{"publisher":"エンターブレイン"}});
    let r = request("inspect", first, books.clone());
    assert_eq!(r["bookId"], Value::Null);
    assert_ne!(r["ownership"], "sameEdition");
    let second = json!({"title":"ナイトウィザード The 2nd Edition","authors":["菊池たけし"],
        "details":{"publisher":"エンターブレイン"}});
    assert_eq!(request("inspect", second, books)["editionId"], "owned");
}

#[test]
fn a_sibling_that_replaces_the_name_of_the_book_is_not_offered_for_its_shared_series_name() {
    let books = json!([{"id":"a","title":"冒険世界ソードクエスト 上級ルールブック",
        "authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    for (title, offered) in [
        ("冒険世界ソードクエスト 基本ルールブック", false),
        ("冒険世界ソードクエスト 上級ル-ルブック", true),
    ] {
        let product = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let r = request("inspect", product, books.clone());
        let found = r["bookId"] == "a" || r["decision"]["bookIds"] == json!(["a"]);
        assert_eq!(found, offered, "{title}: {r}");
        if !offered {
            assert_eq!(r["ownership"], "unowned", "{title}");
        }
    }
}

#[test]
fn a_sibling_named_by_a_word_of_its_own_is_another_book() {
    let book = |id: &str, title: &str| {
        json!({"id":id,"title":title,"authors":["山田"],"wanted":false,
            "editions":[{"id":format!("{id}-copy"),"owned":true,"isbns":[],
                "details":{"publisher":"北社"}}]})
    };
    let page =
        |title: &str| json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
    // A sibling that differs in a word of one letter, or names its edition where the other numbers
    // the volume, is not offered for the title they share.
    for (listing, sibling) in [
        ("星降る街の探偵録episodesΔ", "星降る街の探偵録episodesΦ"),
        ("星降る街の探偵録 DX", "星降る街の探偵録 Ⅰ"),
        ("星降る街の探偵録 Ⅰ", "星降る街の探偵録 DX"),
    ] {
        let r = request("inspect", page(listing), json!([book("sibling", sibling)]));
        assert_eq!(r["ownership"], "unowned", "{listing} for {sibling}: {r}");
        let r = request(
            "inspect",
            page(listing),
            json!([book("book", listing), book("sibling", sibling)]),
        );
        assert_eq!(r["bookId"], "book", "{listing} with {sibling}: {r}");
    }
    // A store that names the volume by its part title still asks about the numbered volume.
    let r = request(
        "inspect",
        page("星降る街の探偵事務所録 雨の依頼"),
        json!([
            book("first", "星降る街の探偵事務所録"),
            book("second", "星降る街の探偵事務所録 2")
        ]),
    );
    let asked = r["decision"]["bookIds"].as_array().expect("asked");
    assert!(asked.contains(&json!("second")), "{r}");
}

#[test]
fn a_core_rulebook_is_not_a_later_volume_of_its_game() {
    let book = |id: &str, title: &str| {
        json!({"id":id,"title":title,"authors":["和栗 朗"],"wanted":false,
            "editions":[{"id":format!("{id}-copy"),"owned":true,"isbns":[],
                "details":{"publisher":"ホビージャパン"}}]})
    };
    let page = |title: &str| json!({"title":title,"authors":["和栗 朗"],"details":{"publisher":"ホビージャパン"}});
    let core = "ロールプレイングゲーム 幻奏戦記Ru/Li/Lu/Ra 基本ルールブック";
    let second = "ロールプレイングゲーム 幻奏戦記Ru/Li/Lu/Ra Ⅱ";
    for (listing, stored) in [(core, second), (second, core)] {
        let r = request("inspect", page(listing), json!([book("other", stored)]));
        assert_eq!(r["ownership"], "unowned", "{listing} for {stored}: {r}");
    }
    let r = request(
        "inspect",
        page(core),
        json!([book("core", core), book("second", second)]),
    );
    assert_eq!(r["bookId"], "core", "{r}");
    // The game alone still names its core manual, and not the second volume.
    let game = page("ロールプレイングゲーム 幻奏戦記Ru/Li/Lu/Ra");
    let r = request(
        "inspect",
        game.clone(),
        json!([book("core", core), book("second", second)]),
    );
    assert_eq!(r["bookId"], "core", "{r}");
    let r = request("inspect", game, json!([book("second", second)]));
    assert_eq!(r["ownership"], "unowned", "{r}");
}

#[test]
fn a_part_named_in_angle_brackets_tells_books_of_one_title_apart() {
    let book = |id: &str, title: &str| {
        json!({"id":id,"title":title,"authors":["山田"],"wanted":false,
            "editions":[{"id":format!("{id}-copy"),"owned":true,"isbns":[],
                "details":{"publisher":"北社"}}]})
    };
    let page =
        |title: &str| json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
    let r = request(
        "inspect",
        page("迷宮都市〈ナイトウォッチャーズ〉"),
        json!([book("other", "迷宮都市〈ハイエンダーズ〉")]),
    );
    assert_eq!(r["ownership"], "unowned", "{r}");
    let r = request(
        "inspect",
        page("迷宮都市〈ナイトウォッチャーズ〉"),
        json!([
            book("book", "迷宮都市〈ナイトウォッチャーズ〉"),
            book("other", "迷宮都市〈ハイエンダーズ〉")
        ]),
    );
    assert_eq!(r["bookId"], "book", "{r}");
    // The catalogue may give the part as a subtitle, and a store may put the years in the same
    // brackets.
    let r = request(
        "inspect",
        page("迷宮都市【ナイトウォッチャーズ】"),
        json!([book("book", "迷宮都市〈ナイトウォッチャーズ〉")]),
    );
    assert_eq!(r["bookId"], "book", "{r}");
    let r = request(
        "inspect",
        page("迷宮都市の歩き方の教科書〈令和０９－１０年〉"),
        json!([book("book", "令和09-10年 迷宮都市の歩き方の教科書")]),
    );
    assert_eq!(r["bookId"], "book", "{r}");
}

#[test]
fn a_long_title_cut_before_its_volume_names_the_book_past_a_label_a_note_and_a_gloss() {
    let books = json!([{"id":"book",
        "title":"《無双の剣技》を受け継いで村人に転生した竜騎士、王女の護衛（ナイト）をうっかり任されてしまう 4",
        "authors":["森川 葉","高槻 凪"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784592231493"],
            "details":{"publisher":"北社"},
            "series":[{"isbn":"9784592231493","name":"架空コミックス"}]}]}]);
    let page = |volume: &str| {
        json!({"title":format!("架空コミックス ＮＯＶＡ 《無双の剣技》を受け継いで村人に転生した竜騎士、王女の護衛をうっか 〈{volume}〉"),
            "authors":["森川葉","高槻凪"],"details":{"publisher":"北社"}})
    };
    let r = request("inspect", page("４"), books.clone());
    assert_eq!(r["bookId"], "book", "{r}");
    let r = request("inspect", page("５"), books);
    assert_eq!(r["ownership"], "unowned", "{r}");
}

#[test]
fn a_listing_that_puts_a_store_label_before_the_title_offers_the_book() {
    let books = json!([{"id":"book",
        "title":"魔導書令嬢 : 伝説の魔導書を修復したら最強の精霊が味方になりました(クールな王弟殿下がなぜかいつもそばにいます) 1",
        "volume":"1","authors":["白藤 圭","糸加"],"authorRoles":[{"name":"糸加","role":"原作"}],
        "wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784592231653"],
            "details":{"publisher":"白泉社"}}]}]);
    let page = |volume: &str| {
        json!({"title":format!("花とゆめコミックススペシャル 魔導書令嬢 〈{volume}〉 - 伝説の魔導書を修復したら最強の精霊が味方になりまし"),
            "authors":["白藤圭","糸加"],"details":{"publisher":"白泉社"}})
    };
    let r = request("inspect", page("１"), books.clone());
    assert!(offered(&r), "{r}");
    let r = request("inspect", page("２"), books);
    assert_eq!(r["ownership"], "unowned", "{r}");
    let r = request(
        "inspect",
        json!({"title":"Ａ ｎｕｔｓｈｅｌｌ ｈａｎｄｂｏｏｋ ｓｅｄ＆ａｗｋプログラミング （改訂版）",
            "authors":["ドゥラティ，デール〈Ｄｏｕｇｈｅｒｔｙ，Ｄａｌｅ〉","ロビンス，アーノルド","福崎 俊博"],
            "details":{"publisher":"オライリー・ジャパン"}}),
        json!([{"id":"book","title":"sed & awkプログラミング : UNIX power tools",
            "authors":["Dale Dougherty","Arnold Robbins","福崎 俊博"],
            "authorRoles":[{"name":"福崎 俊博","role":"訳"}],"wanted":false,
            "editions":[{"id":"copy","label":"改訂版","owned":true,"isbns":["9784900900585"],
                "details":{"publisher":"オライリー・ジャパン"}}]}]),
    );
    assert!(offered(&r), "{r}");
}

#[test]
fn a_listing_that_holds_every_word_of_a_stored_title_among_its_own_is_offered() {
    let book = |id: &str, title: &str, volume: Value| {
        json!({"id":id,"title":title,"volume":volume,"authors":["山田"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"北社"}}]})
    };
    let books = json!([
        book("core", "星海ウィザード", Value::Null),
        book("tears", "星海ウィザード 銀河の涙", Value::Null),
        book("light", "星海ウィザード STAR LIGHT", Value::Null),
        book("first", "星海ウィザード 月下の旅人 第1巻", json!("第1巻")),
        book("second", "星海ウィザード 月下の旅人 第2巻", json!("第2巻")),
        book("rules", "アステルRPG ルールブック", Value::Null),
        book("other", "ネビュラRPG", Value::Null),
    ]);
    for (title, author, offered) in [
        // The game's edition and the kind of book come between the game and the book's name.
        (
            "星海ウィザード The 2nd Edition ファンブック 銀河の涙",
            "山田",
            Some("tears"),
        ),
        (
            "銀河の涙 星海ウィザード サプリメント",
            "山田",
            Some("tears"),
        ),
        (
            "星海ウィザードファンブック スター・ライト",
            "山田",
            Some("light"),
        ),
        // A listing without the volume holds the words of every volume, but names the first.
        ("星海ウィザード リプレイ 月下の旅人", "山田", Some("first")),
        (
            "星海ウィザード The 2nd Edition ファンブック 銀河の涙",
            "佐藤",
            None,
        ),
        // `RPG` after the game's name names no book.
        ("アステルRPGエネミーガイド", "山田", None),
    ] {
        let product = json!({"title":title,"authors":[author],"details":{"publisher":"北社"}});
        let r = request("inspect", product, books.clone());
        assert_eq!(r["bookId"], Value::Null, "{title} {author}: {r}");
        match offered {
            Some(id) => assert_eq!(r["decision"]["bookIds"], json!([id]), "{title} {author}"),
            None => assert_eq!(r["ownership"], "unowned", "{title} {author}: {r}"),
        }
    }
}

#[test]
fn explicit_conflicts_beat_weak_listing_evidence() {
    let books = json!([{"id":"a","title":"星の一生 2","volume":"2","authors":["高橋"],"wanted":false,
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社","publishedOn":"2021-05-12"},
        "series":[{"isbn":"9780306406157","name":"天文文庫 ; 55"}]}]}]);
    let page = json!({"title":"星の一生 (2) (天文文庫 55)","authors":["高橋"],"details":{"publisher":"北社","publishedOn":"2021-05-12"}});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "e"
    );
    for (key, value) in [
        ("volume", json!("99")),
        ("partTitle", json!("別冊")),
        ("authors", json!(["佐藤"])),
        ("label", json!("英語版")),
    ] {
        let mut other = page.clone();
        other[key] = value;
        assert_eq!(
            request("inspect", other, books.clone())["editionId"],
            Value::Null,
            "{key}"
        );
    }
}

#[test]
fn a_listing_dated_long_before_the_only_revision_is_another_edition() {
    let books = json!([{"id":"a","title":"地層の記録 2","volume":"2","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"e","label":"新版","owned":true,"isbns":["9780306406157"],"details":{"publisher":"南社","publishedOn":"2026-01-10"}}]}]);
    let page = json!({"title":"地層の記録 (2) (科学文庫)","authors":["佐藤"],"details":{"publisher":"南社","publishedOn":"1998-05-02"}});
    assert_eq!(request("inspect", page, books)["ownership"], "otherEdition");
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
fn a_numbered_series_cannot_select_its_number_instead_of_the_volume() {
    let books = json!([
        {"id":"two","title":"物語 2","volume":"2","authors":["山田"],"wanted":false,
         "editions":[{"id":"a","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"},
           "series":[{"isbn":"9780306406157","name":"北文庫 ; 876"}]}]},
        {"id":"other","title":"物語 876","volume":"876","authors":["山田"],"wanted":false,
         "editions":[{"id":"b","owned":true,"isbns":[],"details":{"publisher":"北社"}}]}
    ]);
    for series in [Some("北文庫 ; 876"), None] {
        let mut product = json!({"title":"物語 ２ 北文庫 ８７６","authors":["山田"],
            "series":series,"details":{"publisher":"北社"}});
        let found = request("inspect", product.clone(), books.clone());
        assert_eq!(found["bookId"], "two", "{found}");
        assert_eq!(found["ownership"], "unknownEdition");
        product["title"] = json!("物語 3 北文庫 876");
        assert_eq!(
            request("inspect", product, books.clone())["bookId"],
            Value::Null
        );
    }
}

#[test]
fn a_store_series_on_an_unmatched_isbn_leaves_the_volume_and_part_intact() {
    let mut books = json!([{"id":"two","title":"物語 2","authors":["山田"],"wanted":false,
        "editions":[{"id":"paper","owned":true,"isbns":["9780306406157"],
            "series":[{"isbn":"9780306406157","name":"北文庫"}]}]}]);
    let page = |title: &str| json!({"title":title,"authors":["山田"],"isbns":["9780131103627"]});
    for title in ["物語 2 (北文庫)", "物語 Ⅱ（北文庫）", "物語 第2巻 北文庫"] {
        let found = request("inspect", page(title), books.clone());
        assert_eq!(found["bookId"], "two", "{title}: {found}");
        assert_eq!(found["ownership"], "unknownEdition");
        assert_eq!(
            request("purchase", page(title), books.clone())["decision"]["kind"],
            "chooseEdition"
        );
    }
    for title in ["物語 3 (北文庫)", "物語 2 (南文庫)", "物語 2 (北文庫 3)"] {
        assert_eq!(
            request("inspect", page(title), books.clone())["ownership"],
            "unowned",
            "{title}"
        );
    }
    books[0]["volume"] = json!("2");
    books[0]["partTitle"] = json!("旅立ち");
    books[0]["editions"][0]["series"][0]["name"] = json!("北文庫 ; 876");
    for (title, expected) in [
        ("物語 2 : 旅立ち (北文庫 876)", "unknownEdition"),
        ("物語 Vol.2 (北文庫)", "unknownEdition"),
        ("物語 2 : 帰還 (北文庫)", "unowned"),
        ("物語 2 : 旅立ち (北文庫 877)", "unowned"),
        ("物語 876 : 旅立ち (北文庫 876)", "unowned"),
    ] {
        assert_eq!(
            request("inspect", page(title), books.clone())["ownership"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn a_series_note_does_not_hide_a_companion_release_but_a_missing_part_still_does() {
    let details = json!({"publisher":"北社","publishedOn":"2025-10-31"});
    let mut books = json!([{"id":"two","title":"物語 2","volume":"2","authors":["山田"],"wanted":false,
        "editions":[{"id":"paper","label":"特別版","owned":true,"isbns":["9780306406157"],
            "details":details,"series":[{"isbn":"9780306406157","name":"北文庫"}]}]}]);
    let page = json!({"title":"物語 2 (北文庫)","authors":["山田"],"isbns":["9780131103627"],"details":details});
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["editionId"], "paper");
    assert_eq!(found["ownership"], "sameEdition");
    books[0]["partTitle"] = json!("旅立ち");
    let incomplete = request("inspect", page, books);
    assert_eq!(incomplete["bookId"], "two");
    assert_eq!(incomplete["ownership"], "unknownEdition");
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
        // A record may leave out the volume a store states: the book is only asked about.
        ("設計入門 (上) ～基礎～ (技術文庫)", "undetermined"),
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
    // The same day outweighs a publisher's other name.
    books[0]["editions"][0]["details"]["publisher"] = json!("南社");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "e"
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
    // The same edit in a title by another writer names another book, with or without a number.
    for isbns in [json!([]), json!(["9780262033848"])] {
        for (writer, expected) in [("山田太郎", "chooseBook"), ("鈴木一郎", "other")] {
            let page =
                json!({"title":"実践ソフトウエア設計入門 1","authors":[writer],"isbns":isbns});
            let found = verdict("inspect", page, books.clone());
            assert_eq!(found, expected, "{writer} {isbns}");
        }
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
    // A title in another script cannot be compared, so the other fields may only offer the book.
    for (title, authors, ownership) in [
        ("設計入門", json!(["別人"]), "unowned"),
        // The same writer at the same time may be the book a store numbers in its series.
        ("設計入門 2", json!(["山田太郎"]), "undetermined"),
        ("設計入門 上下合本", json!(["山田太郎"]), "unowned"),
        ("設計入門 再録集", json!(["山田太郎", "工房"]), "unowned"),
        (
            "Introduction to Design",
            json!(["山田太郎"]),
            "undetermined",
        ),
        ("合同誌 設計入門", json!(["工房", "別人"]), "unowned"),
    ] {
        let page = json!({"title":title,"authors":authors,"details":{"publisher":"工房","publishedOn":"2024-02-01"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["ownership"], ownership, "{title}");
        assert_eq!(result["bookId"], Value::Null);
    }
}

#[test]
fn a_series_name_the_store_puts_into_the_title_does_not_hide_the_book() {
    let books = json!([{"id":"a","title":"竜の巣穴","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"冒険世界サプリメント ; 3"}]}]}]);
    for (title, expected) in [
        ("冒険世界サプリメント 竜の巣穴", json!("a")),
        ("冒険世界サプリメント 竜の巣穴 2", Value::Null),
        ("冒険世界サプリメント 火の巣穴", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_series_the_catalogue_names_in_latin_letters_the_store_may_write_in_kana() {
    let books = json!([{"id":"a","title":"竜の巣穴 : 地底の記録 3","volume":"3","authors":["山田"],
        "wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"CAMP DRAGON COMICS"}]}]}]);
    for (title, expected) in [
        ("竜の巣穴 〈３〉", json!("a")),
        ("キャンプドラゴンコミックス 竜の巣穴 〈３〉", json!("a")),
        ("キャンプドラゴンコミックス 竜の巣穴 〈４〉", Value::Null),
        ("キャンプデーモンコミックス 竜の巣穴 〈３〉", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_latin_phrase_in_a_japanese_subtitle_does_not_number_the_book() {
    let books = json!([{"id":"a","title":"竜の巣穴 : I love dragons,I am alone Vol.12",
        "volume":"Vol.12","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("竜の巣穴 〈１２〉", json!("a")),
        ("竜の巣穴 〈１〉", Value::Null),
        ("竜の巣穴 〈１３〉", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_series_number_the_store_appends_to_the_series_name_is_not_a_volume_of_the_book() {
    let books = json!([{"id":"a","title":"竜の巣穴","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社","publishedOn":"2006-06-01"},
            "series":[{"isbn":"9780306406157","name":"北社文庫 ; 317. 冒険世界リプレイ ; 2"}]}]}]);
    for (title, edition) in [
        ("竜の巣穴: 冒険世界リプレイ2 (北社文庫 23-8)", json!("copy")),
        ("竜の巣穴: 冒険世界リプレイ3 (北社文庫 23-9)", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],
            "details":{"publisher":"北社","publishedOn":"2006-06-20"}});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"],
            edition,
            "{title}"
        );
    }
}

#[test]
fn a_series_numbered_in_two_ways_does_not_set_one_number_against_the_other() {
    let books = json!([{"id":"a","title":"竜の巣穴","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社","publishedOn":"2006-06-01"},
            "series":[{"isbn":"9780306406157","name":"北社文庫 ; 7-11"}]}]}]);
    for (title, edition) in [
        ("竜の巣穴 (北社文庫 114)", json!("copy")),
        ("竜の巣穴 (北社文庫 7-12)", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],
            "details":{"publisher":"北社","publishedOn":"2006-06-01"}});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"],
            edition,
            "{title}"
        );
    }
}

#[test]
fn an_unnumbered_heading_cannot_pick_the_first_of_several_volumes() {
    let mut books = json!([
        {"id":"first","title":"ふたりの旅","authors":["森 翠"],"wanted":false,
         "editions":[{"id":"one","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社","publishedMonth":"2021-02"}}]},
        {"id":"next","title":"ふたりの旅 [2]","volume":"[2]","authors":["森 翠"],"wanted":false,
         "editions":[{"id":"two","owned":true,"isbns":["9780131103627"],"details":{"publisher":"北社","publishedMonth":"2022-02"}}]}
    ]);
    let mut page =
        json!({"title":"ふたりの旅","authors":["森／翠"],"details":{"publisher":"北社"}});
    let absent = request("inspect", page.clone(), books.clone());
    assert_eq!(absent["ownership"], "undetermined", "{absent}");
    assert_eq!(absent["bookId"], Value::Null);
    let mut numbered = page.clone();
    numbered["title"] = json!("ふたりの旅 1");
    let first = request("inspect", numbered, books.clone());
    assert_eq!(first["editionId"], "one", "{first}");
    let mut dated = page.clone();
    dated["details"]["publishedMonth"] = json!("2021-02");
    assert_eq!(request("inspect", dated, books.clone())["editionId"], "one");
    // A record with the part in a field of its own would have the volume in one too.
    books[0]["title"] = json!("ふたりの旅 外伝");
    books[1]["title"] = json!("ふたりの旅 外伝 [2]");
    page["partTitle"] = json!("外伝");
    let part = request("inspect", page, books);
    assert_eq!(part["bookId"], "first", "{part}");
}

#[test]
fn a_parallel_title_can_end_in_a_prefixed_volume_and_credits_can_use_catalogue_order() {
    let mut books = stored_book("森の旅 vol.8", json!(["ナツ・アオキ"]));
    books[0]["volume"] = json!("vol.8");
    books[0]["editions"][0]["details"] = json!({"publisher":"北社","publishedMonth":"2021-02"});
    for (name, volume, found) in [
        ("アオキ,ナツ", 8, true),
        ("アオキナツ", 8, true),
        ("アオキ,ナツ", 9, false),
        ("アオキ,フユ", 8, false),
    ] {
        let page = json!({"title":format!("森の旅 = Forest Journey vol.{volume}"),"authors":[name],
            "details":{"publisher":"北社","publishedMonth":"2021-02"}});
        let seen = request("inspect", page, books.clone());
        assert_eq!(seen["bookId"] == "a", found, "{name} {volume}: {seen}");
    }
}

#[test]
fn a_store_number_on_an_unnumbered_book_only_offers_it_under_the_same_writer_and_time() {
    let books = json!([{"id":"a","title":"竜の巣穴","authors":["山田 太郎"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社","publishedOn":"2001-07-01"}}]}]);
    for (authors, date, ownership) in [
        (json!(["山田 太郎"]), "2001-07-01", "undetermined"),
        (json!(["別人"]), "2001-07-01", "unowned"),
        (json!(["山田 太郎"]), "2003-07-01", "unowned"),
    ] {
        let page = json!({"title":"竜の巣穴 (3)","authors":authors,
            "details":{"publisher":"北社","publishedOn":date}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["ownership"], ownership, "{authors} {date}");
        assert_eq!(result["bookId"], Value::Null);
    }
}

#[test]
fn a_publisher_credited_as_the_writer_does_not_contradict_the_people_who_wrote_the_book() {
    let books = json!([{"id":"a","title":"設計の作法","authors":["北社"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社","publishedOn":"2020-04-10"}}]}]);
    for (title, edition, renumbered) in [
        ("設計の作法", json!("copy"), "undetermined"),
        ("設計の流儀", Value::Null, "unowned"),
    ] {
        let mut page = json!({"title":title,"authors":["山田 太郎","鈴木 花子"],
            "details":{"publisher":"北社","publishedOn":"2020-04-10"}});
        assert_eq!(
            request("inspect", page.clone(), books.clone())["editionId"],
            edition,
            "{title}"
        );
        page["isbns"] = json!(["9780262033848"]);
        let found = request("inspect", page, books.clone());
        assert_eq!(found["ownership"], renumbered, "{title}: {found}");
    }
}

#[test]
fn a_volume_listed_by_its_own_name_needs_the_work_and_number_in_a_note() {
    let books = json!([{"id":"a","title":"自然の図鑑 第5巻 鳥","volume":"第5巻","partTitle":"鳥",
        "authors":["編集部"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, book) in [
        ("鳥 (新版 自然の図鑑)", json!("a")),
        ("鳥 (自然の図鑑 5)", json!("a")),
        ("鳥 (自然の図鑑 6)", Value::Null),
        ("魚 (自然の図鑑)", Value::Null),
        ("鳥", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["編集部"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            book,
            "{title}"
        );
    }
}

#[test]
fn old_character_forms_spell_the_same_title() {
    let books = json!([{"id":"a","title":"国語辞典の歴史","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("國語辭典の歴史", json!("a")),
        ("國語辭典の將來", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_kind_after_the_whole_title_is_a_companion_but_after_a_series_name_the_catalogue_may_drop_it() {
    // A catalogue may leave the kind out of the title of a book in a series, so the same writers
    // and publisher still name that book.
    let books = json!([{"id":"a","title":"冒険世界 竜の巣穴","authors":["山田","探検会"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, ownership, offered) in [
        ("冒険世界リプレイ 竜の巣穴", "unknownEdition", Value::Null),
        ("冒険世界 リプレイ 竜の巣穴", "unknownEdition", Value::Null),
        ("冒険世界 竜の巣穴サプリメント", "unowned", Value::Null),
        (
            "灼熱の砂 : 冒険世界 竜の巣穴 サプリメント",
            "unowned",
            Value::Null,
        ),
    ] {
        let page =
            json!({"title":title,"authors":["山田","探検会"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["ownership"], ownership, "{title}");
        assert_eq!(result["decision"]["bookIds"], offered, "{title}");
    }
    // A kind in a subtitle about another book may describe the listed book itself.
    let page = json!({"title":"冒険世界 竜の巣穴 : 灼熱の砂 サプリメント","authors":["山田","探検会"],"details":{"publisher":"北社"}});
    assert_eq!(request("inspect", page, books)["bookId"], "a");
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
fn a_title_alone_offers_the_work_without_asserting_ownership() {
    let mut books = json!([{"id":"a","title":"小冊子","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    let mut page = json!({"title":"小冊子"});
    for authors in [json!([]), json!(["編集部"])] {
        books[0]["authors"] = authors;
        let result = request("inspect", page.clone(), books.clone());
        assert_eq!(result["ownership"], "undetermined", "{result}");
        assert_eq!(result["otherOwned"], json!(["小冊子"]));
        assert_eq!(result["bookId"], Value::Null);
        assert_eq!(result["editionId"], Value::Null);
    }
    books[0]["authors"] = json!([]);
    books[0]["editions"][0]["details"] = json!({"publisher":"小冊子"});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "undetermined"
    );
    page["details"] = json!({"publisher":"北社","publishedOn":"2025-03-04"});
    books[0]["editions"][0]["label"] = json!("第2版");
    page["label"] = json!("第2版");
    for details in [
        json!({"publisher":"南社"}),
        json!({"publisher":"北社","publishedOn":"2025-03-05"}),
        json!({"publisher":"北社","publishedMonth":"2025-04"}),
    ] {
        books[0]["editions"][0]["details"] = details;
        let result = request("inspect", page.clone(), books.clone());
        assert_eq!(result["ownership"], "undetermined", "{result}");
    }
    books[0]["editions"][0]["details"] = json!({"publisher":"北社","publishedMonth":"2025-03"});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    for action in ["purchase", "recordOwnership", "setWish"] {
        assert_eq!(
            request(action, page.clone(), books.clone())["decision"]["kind"],
            "chooseBook"
        );
    }
    books[0]["editions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"second","label":"第3版","owned":false,"isbns":[]}));
    assert_eq!(request("inspect", page, books)["ownership"], "undetermined");
}

#[test]
fn a_renamed_issuer_is_one_observation_with_or_without_a_product_code() {
    let books = json!([{"id":"a","title":"地理事典","authors":["渡辺","木村"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"学習研究社","publishedMonth":"2000-04"}}]}]);
    let mut page = json!({"title":"地理事典","authors":["渡辺"],"details":{"publisher":"株式会社Ｇａｋｋｅｎ","publishedOn":"2000-04-21"}});
    for identifiers in [
        json!([]),
        json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]),
    ] {
        page["identifiers"] = identifiers;
        let result = request("inspect", page.clone(), books.clone());
        assert_eq!(result["editionId"], "copy", "{result}");
        assert!(
            result["reasons"]
                .as_array()
                .unwrap()
                .contains(&json!("publisher"))
        );
        assert_eq!(
            request("purchase", page.clone(), books.clone())["decision"]["kind"],
            "chooseBook"
        );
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
fn an_anonymous_book_filed_with_its_edition_in_the_title_is_found_by_the_same_listing() {
    let details = json!({"publisher":"同人サークル","publishedOn":"2019-08-09"});
    let book = json!([{"id":"a","title":"灰色の城 完全版","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"details":details,"isbns":[]}]}]);
    for (title, publisher, ownership) in [
        ("灰色の城 完全版", "同人サークル", "sameEdition"),
        ("灰色の城 完全版", "別のサークル", "undetermined"),
        ("灰色の城 復刻版", "同人サークル", "undetermined"),
        ("灰色の城", "同人サークル", "undetermined"),
    ] {
        let page = json!({"title":title,
            "details":{"publisher":publisher,"publishedOn":"2019-08-09"}});
        assert_eq!(
            request("inspect", page, book.clone())["ownership"],
            ownership,
            "{title} {publisher}"
        );
    }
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
    let supervised = json!({"title":"会報","authors":["研究会(監修)"]});
    assert_eq!(
        request("inspect", supervised, books.clone())["ownership"],
        "undetermined"
    );
    let without_credit = json!({"title":"会報","details":{"publisher":"研究会"}});
    let result = request("inspect", without_credit, books.clone());
    assert_eq!(result["editionId"], "copy");
    assert!(
        !result["reasons"]
            .as_array()
            .unwrap()
            .contains(&json!("authors"))
    );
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
fn crossing_a_month_boundary_does_not_rule_out_an_owned_or_wanted_book() {
    for (label, series) in [(None, None), (Some("第5版"), Some("北文庫"))] {
        let books = json!([{"id":"work","title":"文学選","authors":["山田"],"wanted":true,
            "editions":[{"id":"copy","owned":true,"label":label,"isbns":["9784296071357"],
                "details":{"publisher":"北社","publishedOn":"2025-10-31"}}]}]);
        let page = json!({"title":"文学選","authors":["山田"],"label":label,"series":series,
            "isbns":["9784296070992"],"details":{"publisher":"北社","publishedOn":"2025-11-01"}});
        let result = request("inspect", page, books);
        assert_eq!(result["ownership"], "undetermined");
        assert_eq!(result["decision"]["bookIds"], json!(["work"]));
        assert_eq!(result["otherOwned"], json!(["文学選"]));
        assert_eq!(result["otherWanted"], json!(["文学選"]));
    }
}

#[test]
fn a_revision_with_a_new_coauthor_is_another_edition_of_the_book() {
    let inspect_pair = |page_label: Option<&str>, stored_label: Option<&str>, publisher: &str| {
        let authors = |label: Option<&str>| match label {
            Some(_) => json!(["山田", "鈴木"]),
            None => json!(["山田"]),
        };
        let books = json!([{"id":"work","title":"看護の教育学","authors":authors(stored_label),"wanted":false,
            "editions":[{"id":"copy","owned":true,"label":stored_label,"isbns":["9784296071357"],
                "details":{"publisher":"北社","publishedOn":"2015-12-01"}}]}]);
        let page = json!({"title":"看護の教育学","authors":authors(page_label),"label":page_label,
            "isbns":["9784296070992"],"details":{"publisher":publisher,"publishedOn":"2022-01-01"}});
        request("inspect", page, books)
    };
    for (page, stored) in [
        (Some("第2版"), None),
        (None, Some("第2版")),
        (Some("改訂版"), None),
        (None, Some("改訂版")),
    ] {
        let result = inspect_pair(page, stored, "北社");
        assert_eq!(result["bookId"], "work", "{page:?} {stored:?}");
        assert_eq!(result["ownership"], "otherEdition", "{page:?} {stored:?}");
        let other = inspect_pair(page, stored, "南社");
        assert_eq!(other["ownership"], "undetermined", "{page:?} {stored:?}");
    }
    // A first edition or a new binding is no sign that the contents were revised.
    for label in ["初版", "新装版"] {
        let result = inspect_pair(Some(label), None, "北社");
        assert_eq!(result["ownership"], "undetermined", "{label}");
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
    // A new edition may take another number of the series, unless others wrote it too.
    for (credited, status) in [
        (json!(["著者"]), "unknownEdition"),
        (json!([]), "unknownEdition"),
        (json!(["著者", "共著者"]), "unowned"),
    ] {
        let page = json!({"title":"文学選","authors":credited,"label":"新装版",
            "series":"北文庫 ; ハ15-4","details":details,"isbns":["9784296070992"]});
        let found = request("inspect", page, books.clone());
        assert_eq!(found["ownership"], status, "{credited} {found}");
    }
    // Only books of one publisher that carry an ISBN and the same label are volumes of a set.
    for (publisher, numbered, label, status) in [
        ("北社", true, "新装版", "unowned"),
        ("北社", true, "改訂版", "unknownEdition"),
        ("北社", false, "新装版", "sameEdition"),
        ("南社", true, "新装版", "unknownEdition"),
    ] {
        let mut stored = books.clone();
        stored[0]["editions"][0]["label"] = json!(label);
        if !numbered {
            stored[0]["editions"][0]["isbns"] = json!([]);
        }
        let page = json!({"title":"文学選","authors":["著者"],"label":"新装版",
            "series":"北文庫 ; ハ15-4","isbns":["9784296070992"],
            "details":{"publisher":publisher,"publishedOn":"2025-10-31"}});
        let found = request("inspect", page, stored);
        assert_eq!(found["ownership"], status, "{publisher} {label} {found}");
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
    for (published, edition) in [("2020-03-01", json!("base")), ("2019-03-01", Value::Null)] {
        let mut dated = books.clone();
        dated[0]["editions"][0]["details"]["publishedOn"] = json!(published);
        let found = request("inspect", page.clone(), dated);
        assert_eq!(found["editionId"], edition, "{published} {found}");
    }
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
fn a_book_without_writers_takes_a_new_number_only_from_a_page_that_credits_its_publisher() {
    for (publisher, credited, kind) in [
        ("創作会", "創作会", "chooseEdition"),
        ("創作会（発売）", "創作会", "chooseEdition"),
        ("創作会", "創作会(協力)", "chooseBook"),
        ("創作会", "山田", "chooseBook"),
    ] {
        let books = json!([{"id":"work","title":"冒険の手引き","authors":[],"wanted":false,
            "editions":[{"id":"base","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":publisher}}]}]);
        let page = json!({"title":"冒険の手引き","authors":[credited],"isbns":["9780262033848"]});
        let bought = request("purchase", page, books);
        assert_eq!(
            bought["decision"]["kind"], kind,
            "{publisher} {credited} {bought}"
        );
    }
}

#[test]
fn a_numbered_edition_nobody_is_credited_for_takes_a_product_with_a_number_of_its_own() {
    let books = json!([{"id":"work","title":"冒険の手引き","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"label":"第2版"}]}]);
    for (isbns, identifiers, kind) in [
        (json!(["9780262033848"]), json!([]), "update"),
        (
            json!([]),
            json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]),
            "update",
        ),
        (json!([]), json!([]), "insufficientEvidence"),
    ] {
        let page = json!({"title":"冒険の手引き","authors":[],"label":"第2版",
            "isbns":isbns,"identifiers":identifiers});
        let bought = request("purchase", page, books.clone());
        assert_eq!(bought["decision"]["kind"], kind, "{bought}");
    }
}

#[test]
fn a_reference_is_followed_under_the_title_of_a_library_unless_it_credits_others() {
    // Nobody is credited on a game or a magazine.
    for (stored, credited, kind) in [
        (json!([]), json!([]), "none"),
        (json!(["田中"]), json!(["田中"]), "none"),
        (json!(["田中"]), json!(["佐藤"]), "conflictingEvidence"),
    ] {
        let mut books = stored_book("森を歩く", stored.clone());
        books[0]["editions"][0]["alternates"] =
            json!([{"isbn":"9780306406157","title":"原生林の散歩道"}]);
        let page = json!({"title":"原生林の散歩道","authors":credited,
            "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}],
            "workIsbns":["9780306406157"]});
        let found = request("inspect", page, books);
        assert_eq!(
            found["decision"]["kind"], kind,
            "{stored} {credited} {found}"
        );
    }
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
        ("技術社(Tech)設計入門 上", "undetermined"),
        ("技術社(Tech)設計入門 下", "unowned"),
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
    // The spelling of a library credits nobody else either.
    let mut spelled = stored_book("別の書名", json!(["別の著者"]));
    spelled[0]["editions"][0]["alternates"] = json!([{"isbn":"9780306406157","title":"設計入門",
        "authors":["監修者"],"authorRoles":[{"name":"監修者","role":"監修"}]}]);
    let page = json!({"title":"設計入門","authors":["監修者"],"isbns":["9780262033848"]});
    assert_eq!(request("inspect", page, spelled)["bookId"], Value::Null);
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
fn a_role_written_into_a_stored_name_reads_as_one_kept_beside_it() {
    // A note filled in by hand may write the role with the name, as the store pages do.
    for (credit, written, role, ownership) in [
        ("田中（編）", "田中編", "編", "unknownEdition"),
        ("田中（編）", "田中(編集)", "編", "unknownEdition"),
        ("田中（監修）", "監修:田中", "監修", "undetermined"),
    ] {
        let page = json!({"title":"設計入門","authors":[credit]});
        let mut books = stored_book("設計入門", json!([written]));
        let inline = request("inspect", page.clone(), books.clone());
        assert_eq!(inline["ownership"], ownership, "{written}: {inline}");
        books[0]["authors"] = json!(["田中"]);
        books[0]["authorRoles"] = json!([{"name":"田中","role":role}]);
        assert_eq!(inline, request("inspect", page, books), "{written}");
    }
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
fn paired_waves_delimit_a_subtitle_after_another_separator_but_not_inside_a_word() {
    let decision = |listed: &str| {
        let books = stored_book("設計入門 ―実践 基礎編", json!(["山田 太郎"]));
        let page = json!({"title": listed, "authors": ["山田 太郎"]});
        request("setWish", page, books)["bookId"].clone()
    };
    assert_eq!(decision("設計入門 ―実践 基礎編"), "a");
    assert_eq!(decision("設計入門 ―実践 〜基礎編〜"), "a");
    assert_eq!(decision("設計入門 ―実践〜基礎編〜"), Value::Null);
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
fn a_record_that_states_no_edition_may_be_the_revision_a_store_names() {
    // The National Diet Library records no edition for a translation a store numbers by its
    // original, and a record from a source that gives no edition states none for any book.
    for (writer, roles) in [
        ("Smith, Anna", json!([{"name":"佐藤 花子","role":"訳"}])),
        ("山田 太郎", json!([])),
    ] {
        let books = json!([{"id":"book","title":"初めての作図","authors":[writer,"佐藤 花子"],
            "authorRoles":roles,"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9784873118611"],
                "details":{"publisher":"北社","publishedOn":"2018-11-20"}}]}]);
        let mut page = json!({"title":"初めての作図 （第２版）","authors":[writer,"佐藤 花子"],
            "details":{"publisher":"北社"}});
        let r = request("inspect", page.clone(), books.clone());
        assert_eq!(r["bookId"], "book", "{r}");
        assert_eq!(r["ownership"], "unknownEdition", "{r}");
        page["details"]["publishedOn"] = json!("2018-11-20");
        let r = request("inspect", page.clone(), books.clone());
        assert_eq!(r["editionId"], "copy", "{r}");
        // A revision published years later, or with an ISBN of its own, is another edition.
        page["details"]["publishedOn"] = json!("2022-03-01");
        let r = request("inspect", page.clone(), books.clone());
        assert_eq!(r["ownership"], "otherEdition", "{r}");
        page["details"]["publishedOn"] = Value::Null;
        page["isbns"] = json!(["9784814400126"]);
        let r = request("inspect", page, books);
        assert_eq!(r["ownership"], "otherEdition", "{r}");
    }
    // Neither does a listing without a label prove that it predates a revision with no key.
    let books = json!([{"id":"book","title":"初めての作図","authors":["山田 太郎"],
        "wanted":false,"editions":[{"id":"copy","owned":true,"label":"第2版","isbns":[]}]}]);
    let page = json!({"title":"初めての作図","authors":["山田 太郎"],"isbns":["9784873118611"]});
    let r = request("inspect", page, books);
    assert_eq!(r["ownership"], "unknownEdition", "{r}");
}

#[test]
fn a_writer_in_katakana_is_compared_by_sound_with_one_in_latin_letters() {
    let books = json!([{"id":"book","title":"JavaScript入門","wanted":false,
        "authors":["Douglas Crockford","水野 貴明"],
        "authorRoles":[{"name":"水野 貴明","role":"訳"}],
        "editions":[{"id":"copy","owned":true,"isbns":["9784873113913"],
            "details":{"publisher":"オライリー・ジャパン"}}]}]);
    let page = |authors: Value| {
        json!({"title":"JavaScript入門","authors":authors,
            "details":{"publisher":"オライリー・ジャパン"}})
    };
    for authors in [
        json!(["クロックフォード，ダグラス", "水野 貴明"]),
        json!(["ダグラス・クロックフォード", "水野 貴明"]),
    ] {
        let r = request("inspect", page(authors.clone()), books.clone());
        assert_eq!(r["bookId"], "book", "{authors} {r}");
        assert_eq!(r["ownership"], "unknownEdition", "{authors} {r}");
        assert!(
            r["reasons"]
                .as_array()
                .expect("reasons")
                .contains(&json!("authors")),
            "{authors} {r}"
        );
    }
    // Another writer with another translator wrote another book of the same title.
    let r = request(
        "inspect",
        page(json!(["フラナガン，デイビッド", "村上 列"])),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["ownership"], "unowned", "{r}");
    // Initials in Latin letters are left out; a given name alone does not tell the writer.
    let lovecraft = json!([{"id":"book","title":"作図全集 6","volume":"6","wanted":false,
        "authors":["Howard Phillips Lovecraft"],
        "editions":[{"id":"copy","owned":true,"isbns":["9784488523060"],
            "details":{"publisher":"北社"}}]}]);
    let r = request(
        "inspect",
        json!({"title":"作図全集〈6〉","authors":["Ｈ・Ｐ・ラヴクラフト"],
            "details":{"publisher":"北社"}}),
        lovecraft.clone(),
    );
    assert!(
        r["reasons"]
            .as_array()
            .expect("reasons")
            .contains(&json!("authors")),
        "{r}"
    );
    let r = request(
        "inspect",
        json!({"title":"作図全集〈6〉","authors":["アッシャー，デイヴィッド"],
            "details":{"publisher":"北社"}}),
        json!([{"id":"book","title":"作図全集 6","volume":"6","wanted":false,
            "authors":["David Mark Clements"],
            "editions":[{"id":"copy","owned":true,"isbns":["9784488523060"],
                "details":{"publisher":"北社"}}]}]),
    );
    assert!(
        !r["reasons"].as_array().is_some_and(|reasons| reasons
            .iter()
            .any(|reason| reason == "authors" || reason == "partialAuthors")),
        "{r}"
    );
}

#[test]
fn a_foreign_writer_is_told_by_sound_in_either_order_and_any_language() {
    let inspected = |stored: &str, credited: &str| {
        request(
            "inspect",
            json!({"title":"氷河の研究","authors":[credited],"details":{"publisher":"北社"}}),
            json!([{"id":"book","title":"氷河の研究","authors":[stored],"wanted":false,
                "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                    "details":{"publisher":"北社"}}]}]),
        )
    };
    for (latin, katakana, told) in [
        ("Jaspers, Karl", "ヤスパースカール", true),
        ("Miller, Arthur", "アーサー・ミラー", true),
        ("Jean Cocteau", "ジャン・コクトー", true),
        ("Twain Mark", "マーク・トウェイン", true),
        // Other languages than English sound an r before a consonant, th as t and g as j.
        ("Tardi, Jacques", "タルディ", true),
        ("Kuhn, Thomas S", "トーマス・クーン", true),
        ("Genet, Jean", "ジャン・ジュネ", true),
        // Too little is alike to tell the writer, and too much to tell another.
        ("Saint-Exupéry, Antoine de", "サン=テグジュペリ", false),
        // Without a comma a family name may still be more than the last word.
        ("Antoine de Saint-Exupéry", "サン=テグジュペリ", false),
        ("Walter de la Mare", "ド・ラ・メア", true),
        ("Loeb, Abraham", "アヴィ・ローブ", false),
    ] {
        for (stored, credited) in [(latin, katakana), (katakana, latin)] {
            let r = inspected(stored, credited);
            assert_eq!(r["bookId"], "book", "{stored} {credited} {r}");
            let reasons = r["reasons"].as_array().expect("reasons");
            let by_writer = reasons.contains(&json!("authors"));
            assert_eq!(by_writer, told, "{stored} {credited} {r}");
        }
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
fn a_format_link_cannot_recreate_an_archived_book_or_edition_in_either_direction() {
    for (mut page, mut books) in wished_paper_and_kindle("新装版") {
        books[0]["archivedAt"] = json!("2026-01-01");
        page["title"] = json!("天体観測 (北文庫)");
        let hidden = request("inspect", page.clone(), books.clone());
        assert_eq!(hidden["bookId"], Value::Null);
        assert_eq!(hidden["wanted"], false);
        for action in ["purchase", "recordOwnership", "setWish"] {
            for selection in [None, Some(json!({"bookId":"new"}))] {
                let result = decide(action, page.clone(), books.clone(), selection);
                assert_eq!(
                    result["decision"]["kind"], "conflictingEvidence",
                    "{result}"
                );
            }
        }
        books[0]["archivedAt"] = Value::Null;
        books[0]["editions"][0]["archivedAt"] = json!("2026-01-01");
        page["label"] = Value::Null;
        page["title"] = json!("天体観測");
        let result = request("setWish", page, books);
        assert_eq!(
            result["decision"]["kind"], "conflictingEvidence",
            "{result}"
        );
    }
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
fn an_undetermined_product_tells_whether_a_book_it_may_be_is_owned_or_wanted() {
    let mut books = catalog();
    books[0]["wanted"] = json!(false);
    let rows = books.as_array_mut().expect("books");
    rows.push(json!({"id": "other", "title": "設計入門", "authors": ["山田 太郎"], "wanted": true, "editions": []}));
    rows.push(
        json!({"id": "archived", "title": "設計入門", "authors": ["山田 太郎"], "wanted": true,
        "archivedAt": "2025-01-01T00:00:00Z",
        "editions": [{"id": "gone", "owned": true, "isbns": []}]}),
    );
    rows.push(
        json!({"id": "unrelated", "title": "別の本", "authors": [], "wanted": true,
        "editions": [{"id": "kept", "owned": true, "isbns": []}]}),
    );
    let named = request(
        "inspect",
        json!({"title": "設計入門", "authors": ["山田 太郎"]}),
        books.clone(),
    );
    assert_eq!(named["ownership"], "undetermined");
    assert_eq!(named["decision"]["bookIds"], json!(["book", "other"]));
    assert_eq!(named["otherOwned"], json!(["設計入門"]));
    assert_eq!(named["otherWanted"], json!(["設計入門"]));
    // A title alone lets the user pick any book, but only the books it names are noted.
    let titled = request("inspect", json!({"title": "設計入門"}), books.clone());
    assert_eq!(titled["ownership"], "undetermined");
    assert_eq!(titled["decision"]["kind"], "insufficientEvidence");
    assert_eq!(titled["otherOwned"], json!(["設計入門"]));
    assert_eq!(titled["otherWanted"], json!(["設計入門"]));
    // A write settles nothing on a title either, and notes the same books before the user picks.
    let purchase = request("purchase", json!({"title": "設計入門"}), books);
    assert_eq!(purchase["ownership"], "undetermined");
    assert_eq!(purchase["decision"]["kind"], "insufficientEvidence");
    assert_eq!(purchase["decision"]["newBook"], true);
    assert_eq!(purchase["otherOwned"], json!(["設計入門"]));
    assert_eq!(purchase["otherWanted"], json!(["設計入門"]));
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

#[test]
fn a_listing_cut_to_a_fixed_width_offers_the_long_title_but_never_names_it() {
    let books = json!([{"id":"a","title":"森と川と海をめぐる生き物観察の手引きと記録帳",
        "authors":["佐藤"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784801231238"],"details":{"publisher":"東社"}}]}]);
    for authors in [json!(["佐藤"]), json!([])] {
        let page = json!({"title":"森と川と海をめぐる生き物観察の手引きと記","authors":authors,
            "details":{"publisher":"東社"}});
        let r = request("inspect", page, books.clone());
        assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
        assert_eq!(r["bookId"], Value::Null);
    }
    let page = json!({"title":"森と川と海をめぐる生き物観察の手引きと記","authors":["高橋"],
        "details":{"publisher":"東社"}});
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_cut_inside_the_edition_a_stored_title_spells_out_still_offers_the_book() {
    let books = json!([{"id":"a","title":"春風と怪物 いろんな表情を集めた画集付き特装版 12",
        "authors":["山本"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784592231493"]}]}]);
    let page = json!({"title":"春風と怪物 いろんな表情を集めた画集","authors":[],
        "details":{"publisher":"白泉社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    assert_eq!(r["bookId"], Value::Null);
}

#[test]
fn one_letter_dropped_inside_a_long_subtitle_offers_the_book_of_the_same_writer() {
    let books = json!([{"id":"a",
        "title":"記録処理設計の原則──大量の記録を確実に扱うための「正確さ」と「処理効率性」の両立",
        "authors":["林優一"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"東社"}}]}]);
    let title = "記録処理設計の原則―大量の記録を確実に扱うための「正確さ」と「処理効率」の両立";
    let page = json!({"title":title,"authors":["林 優一"],"details":{"publisher":"東社"}});
    let r = request("inspect", page, books.clone());
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    assert_eq!(r["bookId"], Value::Null);
    let page = json!({"title":title,"authors":["高橋"],"details":{"publisher":"東社"}});
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_store_listing_the_title_proper_alone_offers_the_book_whoever_it_credits() {
    let books = json!([{"id":"a","title":"牽引力 : 新しい事業が顧客をつかむ19の経路",
        "authors":["Weinberg,Gabriel"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784873117225"],"details":{"publisher":"東社"}}]}]);
    let page = json!({"title":"牽引力","authors":[],"details":{"publisher":"西社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    assert_eq!(r["bookId"], Value::Null);
}

#[test]
fn a_word_prefixed_to_a_listed_word_names_another_book() {
    let books = json!([{"id":"a","title":"Rust機械学習クックブック","authors":["Smith,Anna"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784873117225"],"details":{"publisher":"東社"}}]}]);
    let page =
        json!({"title":"Rust クックブック 第2版","authors":[],"details":{"publisher":"東社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_ne!(r["ownership"], "sameEdition");
    assert_ne!(r["ownership"], "otherEdition");
}

#[test]
fn without_writers_the_edition_number_a_stored_title_states_names_the_book() {
    let book = |title: &str| {
        json!([{"id":"a","title":title,"authors":["Lubanovic,Bill","鈴木駿"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9784814401642"]}]}])
    };
    let page = json!({"title":"入門 設計言語 3 第3版","authors":[],"details":{"publisher":"西社"}});
    let r = request("inspect", page.clone(), book("入門 設計言語 3（第3版）"));
    assert_eq!(r["editionId"], "copy", "{r}");
    assert_eq!(r["ownership"], "sameEdition");
    let r = request("inspect", page.clone(), book("入門 設計言語 3"));
    assert_eq!(r["bookId"], Value::Null, "{r}");
    let r = request("inspect", page, book("入門 設計言語 3（第2版）"));
    assert_ne!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn a_name_glued_inside_a_phrase_is_not_the_heading_of_the_book() {
    let books = json!([{"id":"a","title":"JavaScript","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    // Words added after the heading may be a subtitle or another book: the book is only offered.
    for (title, offered) in [
        ("JavaScript ではじめるデータ分析", json!(["a"])),
        ("PythonとJavaScriptではじめるデータ分析", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["佐藤"],"details":{"publisher":"北社"}});
        let r = request("inspect", page, books.clone());
        assert_eq!(r["bookId"], Value::Null, "{title}: {r}");
        assert_eq!(r["decision"]["bookIds"], offered, "{title}: {r}");
    }
}

#[test]
fn a_listing_cut_inside_an_edition_label_states_that_edition() {
    let special = json!({"id":"special","owned":true,"isbns":["9784592231493"],
        "label":"いろんな表情を集めた画集付き特装版","details":{"publisher":"白泉社"}});
    let regular = json!({"id":"regular","owned":false,"isbns":["9784592231486"],
        "details":{"publisher":"白泉社"}});
    let books = |editions: Value| {
        json!([{"id":"a","title":"春風と怪物 12","volume":"12","authors":["山本"],"wanted":false,
            "editions":editions}])
    };
    let page =
        |title: &str| json!({"title":title,"authors":["山本"],"details":{"publisher":"白泉社"}});
    let cut = "春風と怪物 12 いろんな表情を集めた画集";
    for editions in [
        json!([special.clone(), regular.clone()]),
        json!([special.clone()]),
    ] {
        let r = request("inspect", page(cut), books(editions));
        assert_eq!(r["editionId"], "special", "{r}");
        assert_eq!(r["ownership"], "sameEdition");
    }
    let r = request(
        "inspect",
        page("春風と怪物 12"),
        books(json!([special, regular])),
    );
    assert_eq!(r["editionId"], "regular", "{r}");
    assert_eq!(r["ownership"], "otherEdition");
}

#[test]
fn a_number_of_discs_does_not_number_the_book() {
    let book = |title: &str, volume: Value| {
        json!([{"id":"a","title":title,"volume":volume,"authors":["山田"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]}])
    };
    for (stored, volume, title, expected) in [
        ("竜の歌", Value::Null, "竜の歌 CD2枚付", json!("a")),
        ("竜の歌", Value::Null, "竜の歌 2", Value::Null),
        ("竜の歌 3", json!("3"), "竜の歌 3 CD2枚付", json!("a")),
        ("竜の歌 3", json!("3"), "竜の歌 2 CD2枚付", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, book(stored, volume));
        assert_eq!(result["bookId"], expected, "{stored} / {title}");
        assert_eq!(result["editionId"], Value::Null, "{stored} / {title}");
    }
}

#[test]
fn the_first_number_of_a_part_the_catalogue_leaves_out_is_still_that_part() {
    let books = json!([{"id":"a","title":"竜の歌 上","volume":"上","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("竜の歌 上 1", json!("a")),
        ("竜の歌 上 2", Value::Null),
        ("竜の歌 下 1", Value::Null),
        ("竜の歌 1", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_series_note_states_the_number_the_series_gives_the_book_if_at_all() {
    let books = json!([{"id":"a","title":"竜騎士RPG シナリオ集3 黒の迷宮","authors":["山田"],
        "wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"竜騎士シナリオ集 ; 3"}]}]}]);
    for (title, expected) in [
        ("黒の迷宮 (竜騎士シナリオ集)", json!("a")),
        ("黒の迷宮 (竜騎士シナリオ集 3)", json!("a")),
        ("黒の迷宮 (竜騎士シナリオ集 4)", Value::Null),
        ("白の迷宮 (竜騎士シナリオ集 3)", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_name_written_in_a_script_that_can_spell_the_other_does_not_clash() {
    let book = |authors: Value| {
        json!([{"id":"a","title":"ねこのたび","authors":authors,"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]}])
    };
    for (stored, credited, expected) in [
        (json!(["今井 雅子"]), json!(["いまい まさこ"]), json!("a")),
        (json!(["今井 雅子"]), json!(["高橋 雅子"]), Value::Null),
        (
            json!(["スミス, ジョン"]),
            json!(["Smith, John"]),
            json!("a"),
        ),
        (
            json!(["スミス, ジョン"]),
            json!(["ブラウン, アンナ"]),
            Value::Null,
        ),
    ] {
        let page = json!({"title":"ねこのたび","authors":credited,"details":{"publisher":"北社"}});
        let result = request("inspect", page, book(stored.clone()));
        assert_eq!(result["bookId"], expected, "{stored} / {credited}");
        assert_eq!(result["editionId"], Value::Null, "{stored} / {credited}");
    }
}

#[test]
fn a_volume_that_states_the_year_of_an_annual_book_is_its_edition() {
    let book = |id: &str, volume: &str, isbn: &str| {
        json!({"id":id,"title":format!("竜の年鑑 {volume}"),"volume":volume,"authors":["山田"],
            "wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":[isbn],"details":{"publisher":"北社"}}]})
    };
    let page =
        |title: &str| json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
    let era = json!([book("a", "令和09年", "9780306406157")]);
    for (title, edition) in [
        ("竜の年鑑 令和9年", json!("copy")),
        ("竜の年鑑 (令和09年)", json!("copy")),
        ("竜の年鑑 (令和10年)", Value::Null),
    ] {
        assert_eq!(
            request("inspect", page(title), era.clone())["editionId"],
            edition,
            "{title}"
        );
    }
    let annual = json!([book("a", "2027年版", "9780306406157")]);
    for (title, ownership) in [
        ("竜の年鑑 2027年版", "sameEdition"),
        ("竜の年鑑 (2027年版)", "sameEdition"),
        ("竜の年鑑 2028年版", "otherEdition"),
    ] {
        assert_eq!(
            request("inspect", page(title), annual.clone())["ownership"],
            ownership,
            "{title}"
        );
    }
    let years = json!([
        book("a", "2027年版", "9780306406157"),
        book("b", "2028年版", "9780131103627")
    ]);
    for (title, book) in [("竜の年鑑 2027年版", "a"), ("竜の年鑑 2028年版", "b")] {
        let r = request("inspect", page(title), years.clone());
        assert_eq!(r["bookId"], book, "{title}");
        assert_eq!(r["ownership"], "sameEdition");
    }
}

#[test]
fn a_listing_that_restates_the_subtitle_of_a_volume_with_words_of_its_own_names_it() {
    let books = json!([{"id":"a","title":"Sound Atlas Vol.12 : Jazz Cover Design issue",
        "authors":["北社編集部"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    for (title, book) in [
        (
            "Sound Atlas〈VOL.12〉―A Visual History of 100 Years Jazz Cover Design issue",
            json!("a"),
        ),
        (
            "Sound Atlas〈VOL.12〉―A Visual History of 100 Years Rock Poster issue",
            Value::Null,
        ),
        (
            "Sound Atlas〈VOL.13〉―A Visual History of 100 Years Jazz Cover Design issue",
            Value::Null,
        ),
    ] {
        let page = json!({"title":title,"authors":["北社編集部"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            book,
            "{title}"
        );
    }
    // Without the publisher to confirm it, the count of years in the subtitle numbers no other
    // volume: the book is still one to ask about.
    let page = json!({"title":"Sound Atlas〈VOL.12〉―A Visual History of 100 Years Jazz Cover Design issue",
        "authors":["北社編集部"],"details":{"publisher":"南社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
}

#[test]
fn an_edition_word_ending_the_listing_states_the_edition_not_the_title() {
    let books = json!([{"id":"a","title":"「竜」でわかる古典常識","authors":["山田","佐藤"],
        "wanted":false,
        "editions":[{"id":"copy","label":"パワーアップ版（2015年）","owned":true,
            "isbns":["9780306406157"],"publishedOn":"2015-07-30",
            "series":[{"isbn":"9780306406157","name":"竜ゼミナール"}]}]}]);
    let page = json!({"title":"古典常識パワーアップ版 （竜ゼミナール）","authors":["佐藤","山田"],
        "details":{"publisher":"北社","publishedOn":"2015-07-28"}});
    let r = request("inspect", page, books);
    assert_eq!(r["editionId"], "copy", "{r}");
    assert_eq!(r["ownership"], "sameEdition");
}

#[test]
fn a_subtitle_of_the_store_other_than_the_record_makes_the_book_one_to_ask_about() {
    let books = json!([{"id":"a","title":"竜のかたちを科学する ―なぜその形が生まれたのか―",
        "authors":["山田 一郎"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    let listing = "竜のかたちを科学する―不思議なカタチの裏側には、科学の真実が眠っている";
    let page = |authors: Value, publisher: &str| json!({"title":listing,"authors":authors,"details":{"publisher":publisher}});
    let r = request("inspect", page(json!(["山田 一郎"]), "北社"), books.clone());
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["kind"], "chooseBook", "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    for (authors, publisher) in [
        (json!(["佐藤 次郎"]), "北社"),
        (json!(["山田 一郎"]), "南社"),
    ] {
        let r = request("inspect", page(authors, publisher), books.clone());
        assert_eq!(r["ownership"], "unowned", "{publisher}: {r}");
    }
}

#[test]
fn the_writers_an_anthology_collects_ask_about_the_book_its_editor_is_recorded_for() {
    // A store may credit the writers an anthology collects, a record its editor alone: only the
    // whole title from the same publisher makes the book one to ask about.
    let books = json!([{"id":"a","title":"秋の竜 : 現代短編小説集","authors":["中山 健"],
        "wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    let page = |title: &str, publisher: &str| {
        json!({"title":title,"authors":["金 承玉","韓 勝源","全 商國"],
            "details":{"publisher":publisher}})
    };
    let r = request(
        "inspect",
        page("秋の竜―現代短編小説集", "北社"),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["kind"], "chooseBook", "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    for (title, publisher) in [("秋の竜―現代短編小説集", "南社"), ("秋の竜", "北社")]
    {
        let r = request("inspect", page(title, publisher), books.clone());
        assert_eq!(r["ownership"], "unowned", "{title} {publisher}: {r}");
    }
    // One other writer wrote another book of the same title.
    let page = json!({"title":"秋の竜―現代短編小説集","authors":["金 承玉"],
        "details":{"publisher":"北社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["ownership"], "unowned", "{r}");
}

#[test]
fn writers_who_share_a_book_make_it_one_to_ask_about_under_a_label_a_store_files_it_under() {
    let books = json!([{"id":"a","title":"grep & awkプログラミング : UNIX power tools",
        "authors":["Smith, John","Brown, Anna","福田 俊"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    let page = |authors: Value| {
        json!({"title":"A nutshell handbook grep&awkプログラミング","authors":authors,
            "details":{"publisher":"南社"}})
    };
    let r = request(
        "inspect",
        page(json!(["Smith, John", "Brown, Anna", "福田 俊"])),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    let r = request("inspect", page(json!(["Smith, John"])), books);
    assert_eq!(r["ownership"], "unowned", "{r}");
}

fn northern_book(title: &str, editions: Value) -> Value {
    json!([{"id":"a","title":title,"authors":["山田"],"wanted":false,"editions":editions}])
}

fn northern(title: &str) -> Value {
    json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}})
}

#[test]
fn a_range_an_era_or_a_term_of_years_states_the_edition_of_an_annual_book() {
    let edition = |id: &str, label: &str, isbn: &str| json!({"id":id,"label":label,"owned":true,"isbns":[isbn],"details":{"publisher":"北社"}});
    for (labels, titles) in [
        (
            ["2025〜2026年版", "2026〜2027年版"],
            [
                ("竜試験教科書〈２０２６－２０２７年版〉", "newer"),
                ("竜試験教科書〈２０２６～２７年版〉", "newer"),
                ("竜試験教科書 2025-2026年版", "older"),
            ],
        ),
        (
            ["2026年度版", "2027年度版"],
            [
                ("竜試験教科書〈令和９年度〉", "newer"),
                ("竜試験教科書 令和8年度版", "older"),
                ("竜試験教科書 (2027年度)", "newer"),
            ],
        ),
        (
            ["令和6年度春期", "令和6年度秋期"],
            [
                ("竜試験教科書〈令和６年度秋期〉", "newer"),
                ("竜試験教科書 2024年度春期", "older"),
                ("竜試験教科書〈２０２４年度秋期〉", "newer"),
            ],
        ),
    ] {
        let books = northern_book(
            "竜試験教科書",
            json!([
                edition("older", labels[0], "9780306406157"),
                edition("newer", labels[1], "9780131103627")
            ]),
        );
        for (title, expected) in titles {
            let r = request("inspect", northern(title), books.clone());
            assert_eq!(r["editionId"], expected, "{title}: {r}");
        }
    }
}

#[test]
fn the_systems_a_book_supports_number_no_volume() {
    let books = |title: &str| {
        northern_book(
            title,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        )
    };
    for (stored, title, expected) in [
        (
            "竜フォン芸人のスゴい竜フォン14 : 超絶便利なテクニック136",
            "竜フォン芸人のスゴい竜フォン１４ 超絶便利なテクニック１３６―１４／Ｐｌｕｓ／Ｐｒｏ／Ｐｒｏ Ｍａｘ対応",
            json!("a"),
        ),
        (
            "竜フォン芸人のスゴい竜フォン14 : 超絶便利なテクニック136",
            "竜フォン芸人のスゴい竜フォン１５ 超絶便利なテクニック１３６―１５／Ｐｌｕｓ対応",
            Value::Null,
        ),
        // A catalogue spells the circled `超` as `マル超`; the count of tips runs into its word.
        // The record names none of the models the listing supports, so the book is only offered.
        (
            "竜フォン芸人のマル超スゴい竜フォン : 超絶便利なテクニック125",
            "竜フォン芸人の超スゴい竜フォン―超絶便利なテクニック１２５ １１／Ｐｒｏ／ＸＳ／Ｘ対応",
            Value::Null,
        ),
        // A catalogue gives the reading of Latin letters in brackets.
        (
            "IT (アイティ) 竜パスポート 2012年版",
            "ＩＴ竜パスポート〈２０１２年版〉",
            json!("a"),
        ),
        // The record does not state the `CBT` the listing supports.
        (
            "IT (アイティ) 竜パスポート 2012年版",
            "ＩＴ竜パスポートＣＢＴ対応〈２０１２年版〉",
            Value::Null,
        ),
    ] {
        let r = request("inspect", northern(title), books(stored));
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
    let r = request(
        "inspect",
        northern("ＩＴ竜パスポートＣＢＴ対応〈２０１３年版〉"),
        books("IT (アイティ) 竜パスポート 2012年版"),
    );
    assert_ne!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn digits_between_single_letters_abbreviate_a_label_and_number_nothing() {
    let r = request(
        "inspect",
        listing(
            "ａ２ｉ ＢＯＯＫＳ 新しい竜解析の教科書 - データと経営を結び付ける解析",
            json!(["山田 一郎"]),
            Some("架空書房"),
        ),
        stored_book(
            "新しい竜解析の教科書 : データと経営を結び付ける解析",
            json!(["山田,一郎"]),
        ),
    );
    assert_eq!(r["bookId"], "a", "{r}");
}

#[test]
fn a_sequel_is_its_own_book() {
    for (title, expected) in [
        ("架空文庫 続 赤い竜", json!("a")),
        ("架空文庫 赤い竜", Value::Null),
    ] {
        let r = request(
            "inspect",
            listing(title, json!(["山田 一郎"]), Some("架空書房")),
            stored_book("赤い竜. 続", json!(["山田,一郎"])),
        );
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
}

#[test]
fn a_volume_a_store_names_by_its_part_title_is_only_offered() {
    let r = request(
        "inspect",
        listing(
            "架空文庫 竜さま河岸見世相談処 未練づくし",
            json!(["山田 一郎"]),
            Some("架空書房"),
        ),
        stored_book("竜さま河岸見世相談処. [2]", json!(["山田,一郎"])),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
}

#[test]
fn words_a_listing_adds_to_the_stored_title_need_the_publication_month() {
    // `未練づくし` may be the subtitle of the stored book or the title of its sequel.
    let books = |published: Option<&str>| {
        json!([{"id":"a","title":"竜さま河岸見世相談処","authors":["山田,一郎"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"架空書房","publishedOn":published}}]}])
    };
    let page = |published: Option<&str>| {
        json!({"title":"架空文庫 竜さま河岸見世相談処 未練づくし","authors":["山田 一郎"],
            "details":{"publisher":"架空書房","publishedOn":published}})
    };
    let r = request("inspect", page(Some("2024-03-20")), books(None));
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    let r = request("inspect", page(None), books(Some("2024-03-20")));
    assert_eq!(r["bookId"], Value::Null, "{r}");
    let r = request(
        "inspect",
        page(Some("2024-03-20")),
        books(Some("2024-03-20")),
    );
    assert_eq!(r["ownership"], "sameEdition", "{r}");
    let r = request(
        "inspect",
        page(Some("2025-01-20")),
        books(Some("2024-03-20")),
    );
    assert_ne!(r["bookId"], "a", "{r}");
}

#[test]
fn a_parallel_title_or_a_joined_series_name_does_not_hide_the_book() {
    let books = |title: &str, series: Value| {
        northern_book(
            title,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"},"series":series}]),
        )
    };
    // The paperback label of the store before the title of the hardcover.
    let r = request(
        "inspect",
        northern("北社文庫 竜走者"),
        books("竜走者 = RUNNERS", json!([])),
    );
    assert_eq!(r["bookId"], "a", "{r}");
    let r = request(
        "inspect",
        northern("北社文庫 青い竜走者"),
        books("竜走者 = RUNNERS", json!([])),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    let r = request(
        "inspect",
        northern("ｍｏｍｏｂｏｏｋ 竜のうた短歌集"),
        books(
            "竜のうた = Dragon songs from dating to parenting : 短歌集",
            json!([{"isbn":"9780306406157","name":"momo book"}]),
        ),
    );
    assert_eq!(r["bookId"], "a", "{r}");
    assert_eq!(r["ownership"], "unknownEdition", "{r}");
}

#[test]
fn a_translation_numbers_the_edition_of_its_original() {
    let books = northern_book(
        "竜財務分析とバリュエーション 原書第5版",
        json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]),
    );
    for (title, ownership) in [
        ("竜財務分析とバリュエーション （原書第５版）", "sameEdition"),
        (
            "竜財務分析とバリュエーション （原書第４版）",
            "otherEdition",
        ),
    ] {
        let r = request("inspect", northern(title), books.clone());
        assert_eq!(r["bookId"], "a", "{title}: {r}");
        assert_eq!(r["ownership"], ownership, "{title}: {r}");
    }
}

#[test]
fn the_only_book_that_states_the_listed_edition_number_is_the_book() {
    let books = json!([
        {"id":"a","title":"竜入門","authors":["山田"],"wanted":false,
         "editions":[{"id":"one","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]},
        {"id":"b","title":"竜入門 第2版","authors":["山田"],"wanted":false,
         "editions":[{"id":"two","owned":true,"isbns":["9780131103627"],
            "details":{"publisher":"北社"}}]}
    ]);
    let r = request("inspect", northern("竜入門 （第２版）"), books);
    assert_eq!(r["bookId"], "b", "{r}");
    assert_eq!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn a_merged_publisher_is_the_same_imprint() {
    let books = |publisher: &str| {
        northern_book(
            "竜写真術 : こんな撮り方もあった",
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":publisher}}]),
        )
    };
    let page = |publisher: &str| {
        json!({"title":"竜写真術―こんな撮り方もあった","authors":["山田"],
            "details":{"publisher":publisher,"publishedOn":"2025-04-10"}})
    };
    for (stored, listed, ownership) in [
        (
            "インプレスコミュニケーションズ",
            "インプレスジャパン",
            "sameEdition",
        ),
        ("インプレスジャパン", "インプレス", "sameEdition"),
        ("インプレスコミュニケーションズ", "南社", "unknownEdition"),
    ] {
        let r = request("inspect", page(listed), books(stored));
        assert_eq!(r["ownership"], ownership, "{stored} / {listed}: {r}");
    }
}

#[test]
fn another_publishers_book_whose_title_only_resembles_the_listing_is_not_asked_about() {
    let books = json!([{"id":"a","title":"iPhone5sc基本&活用ワザ完全ガイドSoftBank対応","authors":[],
        "wanted":false,"editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    for (publisher, offered) in [("北社", json!(["a"])), ("南社", Value::Null)] {
        let page = listing(
            "ｉＰｈｏｎｅ ５ｓ完全ガイド―ＳｏｆｔＢａｎｋ版",
            json!(["山田 太郎"]),
            Some(publisher),
        );
        let r = request("inspect", page, books.clone());
        assert_eq!(r["bookId"], Value::Null, "{publisher}: {r}");
        assert_eq!(r["decision"]["bookIds"], offered, "{publisher}: {r}");
    }
}

#[test]
fn a_half_of_a_volume_the_catalogue_joins_to_its_number_is_that_half() {
    let books = json!([{"id":"a","title":"竜のデモクラシー 第1巻上","volume":"第1巻上",
        "authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("北社文庫 竜のデモクラシー〈第１巻（上）〉", json!("a")),
        ("北社文庫 竜のデモクラシー〈第１巻（下）〉", Value::Null),
    ] {
        let r = request("inspect", northern(title), books.clone());
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
}

#[test]
fn a_catalogue_may_leave_out_the_name_of_a_volume_but_not_what_sets_its_book_apart() {
    let books = json!([{"id":"a","title":"竜発世界大戦 1","volume":"1","authors":["山田"],
        "wanted":false,"editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"北社ノベルス ; 34-174"}]}]}]);
    let r = request(
        "inspect",
        northern("北社ノベルス 竜発世界大戦〈１〉同志国開戦"),
        books.clone(),
    );
    assert_eq!(r["ownership"], "unknownEdition", "{r}");
    let r = request(
        "inspect",
        northern("北社ノベルス 竜発世界大戦〈１〉別冊"),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    let r = request(
        "inspect",
        northern(
            "北社ノベルス 竜発世界大戦 〈１〉 - いろんな竜を覗き見！小冊子付き特装版 （特装版）",
        ),
        books,
    );
    assert_ne!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn a_revision_of_a_numbered_edition_is_another_edition() {
    let edition = |id: &str, label: &str, isbn: &str| json!({"id":id,"label":label,"owned":true,"isbns":[isbn],"details":{"publisher":"北社"}});
    let books = northern_book(
        "竜憲法入門",
        json!([
            edition("fourth", "第4版", "9780306406157"),
            edition("revised", "第4版補訂版", "9780131103627")
        ]),
    );
    for (title, expected) in [
        ("竜憲法入門 （第４版）", "fourth"),
        ("竜憲法入門 （第４版補訂版）", "revised"),
    ] {
        let r = request("inspect", northern(title), books.clone());
        assert_eq!(r["editionId"], expected, "{title}: {r}");
    }
    let r = request(
        "inspect",
        northern("竜憲法入門 （第４版）"),
        northern_book(
            "竜憲法入門",
            json!([edition("revised", "第4版補訂版", "9780131103627")]),
        ),
    );
    assert_ne!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn edition_labels_name_the_same_edition_only_when_one_holds_the_other() {
    let book = |label: &str| {
        northern_book(
            "竜政治",
            json!([{"id":"copy","label":label,"owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        )
    };
    let r = request("inspect", northern("竜政治 （第３版）"), book("新版"));
    assert_eq!(r["bookId"], "a", "{r}");
    assert_ne!(r["ownership"], "sameEdition", "{r}");
    let page = json!({"title":"竜政治","label":"増補版","authors":["山田"],
        "details":{"publisher":"北社"}});
    let r = request("inspect", page, book("増補"));
    assert_eq!(r["ownership"], "sameEdition", "{r}");
    // The edition the title of the book states holds the label the listing ends with.
    let books = northern_book(
        "竜嵐 いろんな竜を覗き見！小冊子付き特装版 12",
        json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]),
    );
    let r = request(
        "inspect",
        northern("北社コミックス 竜嵐 〈１２〉 - いろんな竜を覗き見！小冊子付き特装版 （特装版）"),
        books,
    );
    assert_eq!(r["editionId"], "copy", "{r}");
}

#[test]
fn a_model_or_a_system_the_record_does_not_state_is_never_named() {
    let books = |title: &str| {
        northern_book(
            title,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        )
    };
    for (stored, title, expected) in [
        (
            "竜フォン 6s基本&活用ワザ100",
            "竜フォン ６ｓ 基本＆活用ワザ１００",
            json!("a"),
        ),
        (
            "竜フォン 6s基本&活用ワザ100",
            "竜フォン ６ｓ Ｐｌｕｓ 基本＆活用ワザ１００",
            Value::Null,
        ),
        (
            "竜アプリ開発の教科書 : 実践ハンズオン",
            "竜アプリ開発の教科書 Ｊａｖａ対応―実践ハンズオン",
            Value::Null,
        ),
        (
            "竜フォン基本&活用ワザ100ドコモ完全対応",
            "竜フォン 基本＆活用ワザ１００ ドコモ完全対応",
            json!("a"),
        ),
        (
            "竜フォン基本&活用ワザ100au完全対応",
            "竜フォン 基本＆活用ワザ１００ ドコモ完全対応",
            Value::Null,
        ),
    ] {
        let r = request("inspect", northern(title), books(stored));
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
}

/// Whether a page is held to name `stored` although its ISBN is that of `held`: the title then
/// contradicts the ISBN. Only a complete heading and byline contradict one, so this tells an
/// exact match from a likely one.
fn contradicts(held: Value, stored: Value, mut page: Value) -> bool {
    let mut books = json!([
        {"id":"held","title":"別の記録","authors":["山田"],"wanted":false,
            "editions":[{"id":"a","owned":true,"isbns":["9780131103627"]}]},
        {"id":"stored","authors":["山田"],"wanted":false,
            "editions":[{"id":"b","owned":true,"isbns":["9780306406157"]}]}
    ]);
    for (book, values) in books.as_array_mut().unwrap().iter_mut().zip([held, stored]) {
        for (key, value) in values.as_object().unwrap() {
            if ["alternates", "series"].contains(&key.as_str()) {
                book["editions"][0][key] = value.clone();
            } else {
                book[key] = value.clone();
            }
        }
    }
    page["isbns"] = json!(["9780131103627"]);
    if page.get("authors").is_none() {
        page["authors"] = json!(["山田"]);
    }
    let found = request("inspect", page, books);
    let conflict = found["decision"]["kind"] == "conflictingEvidence";
    assert!(conflict || found["bookId"] == "held", "{found}");
    conflict
}

#[test]
fn only_a_latin_translation_that_adds_no_number_is_left_out_of_a_heading() {
    for (title, main, dropped) in [
        ("星の図鑑 = Stars", "星の図鑑", true),
        ("星の図鑑 2 = Stars 2 Night", "星の図鑑 2", true),
        ("星の図鑑 = Stars 2 Night", "星の図鑑", false),
        ("星の図鑑 = 夜の空", "星の図鑑", false),
        ("星の図鑑 2 = 2", "星の図鑑 2", false),
        ("星の図鑑 = Stars = Night", "星の図鑑", false),
        ("Stars = Night", "Stars", false),
    ] {
        assert_eq!(
            contradicts(json!({}), json!({"title":main}), json!({"title":title})),
            dropped,
            "{title}"
        );
    }
}

#[test]
fn an_alternate_heading_answers_for_its_isbn_only_with_its_own_volume_part_and_writers() {
    let alternate = |mut value: Value| {
        value["isbn"] = json!("9780131103627");
        json!({"alternates":[value]})
    };
    for (own, stored, page, contradicted) in [
        (
            json!({"title":"原生林"}),
            json!({"title":"原生林"}),
            json!({"title":"原生林"}),
            false,
        ),
        (
            json!({"title":"湿原"}),
            json!({"title":"原生林"}),
            json!({"title":"原生林"}),
            true,
        ),
        (
            json!({"title":"原生林"}),
            json!({"title":"原生林","authors":["佐藤"]}),
            json!({"title":"原生林","authors":["佐藤"]}),
            true,
        ),
        (
            json!({"title":"原生林","volume":"2"}),
            json!({"title":"原生林 2"}),
            json!({"title":"原生林 2"}),
            false,
        ),
        (
            json!({"title":"原生林","partTitle":"旅立ち"}),
            json!({"title":"原生林","partTitle":"旅立ち"}),
            json!({"title":"原生林","partTitle":"旅立ち"}),
            false,
        ),
        (
            json!({"title":"原生林","authors":["佐藤","鈴木"],
                "authorRoles":[{"name":"鈴木","role":"協力"}]}),
            json!({"title":"原生林","authors":["佐藤"]}),
            json!({"title":"原生林","authors":["佐藤"]}),
            false,
        ),
        // A volume without a title of its own numbers no heading of this book.
        (
            json!({"volume":"2","authors":["佐藤"]}),
            json!({"title":"別の記録 2","authors":["佐藤"]}),
            json!({"title":"別の記録 2","authors":["佐藤"]}),
            true,
        ),
    ] {
        assert_eq!(
            contradicts(alternate(own.clone()), stored, page),
            contradicted,
            "{own}"
        );
    }
}

#[test]
fn the_number_of_a_series_leaves_a_heading_with_the_series_and_the_volume_stays() {
    for (stored, page, expected) in [
        ("物語", "物語 北文庫 876", true),
        ("物語 2", "物語 2 北文庫 876", true),
        ("物語", "物語 2 北文庫 876", false),
        ("物語", "物語 北文庫 877", false),
    ] {
        let book = json!({"title":stored,
            "series":[{"isbn":"9780306406157","name":"北文庫 ; 876"}]});
        assert_eq!(
            contradicts(json!({}), book, json!({"title":page})),
            expected,
            "{stored} {page}"
        );
    }
}

#[test]
fn an_isbn_yields_to_another_volume_but_not_to_another_note() {
    for (held, page, conflict) in [
        ("入門 1", "入門 2", true),
        ("入門 (上)", "入門 (下)", true),
        ("入門 (青)", "入門 (赤)", false),
    ] {
        assert_eq!(
            contradicts(
                json!({"title":held}),
                json!({"title":"無関係"}),
                json!({"title":page})
            ),
            conflict,
            "{held} {page}"
        );
    }
}

#[test]
fn a_dated_publication_without_a_writer_or_a_code_creates_no_book() {
    let page = json!({"title":"未登録の小冊子",
        "details":{"publisher":"北社","publishedOn":"2025-03-04"}});
    let outcome = request("purchase", page, catalog());
    assert_eq!(outcome["decision"]["kind"], "insufficientEvidence");
    assert_eq!(outcome["decision"]["newBook"], true);
}

#[test]
fn a_title_alone_notes_the_owned_book_that_a_library_spells_so() {
    let mut books = stored_book("森を歩く", json!(["田中太郎"]));
    books[0]["editions"][0]["alternates"] =
        json!([{"isbn":"9780306406157","title":"原生林の散歩道"}]);
    for (title, owned) in [
        ("原生林の散歩道", json!(["森を歩く"])),
        ("湿原の散歩道", json!([])),
    ] {
        let found = request("purchase", json!({"title":title}), books.clone());
        assert_eq!(found["otherOwned"], owned, "{title}: {found}");
    }
}

#[test]
fn an_untitled_page_with_an_unknown_isbn_does_not_contradict_the_format_it_links() {
    let page = json!({"title":"","isbns":["9784873119038"],"workIsbns":["9780306406157"]});
    assert_eq!(
        request("purchase", page, catalog())["decision"]["kind"],
        "insufficientEvidence"
    );
}

#[test]
fn a_format_link_reads_the_volume_of_a_repeated_heading_in_any_numerals() {
    for (volume, title, expected) in [
        ("2", "物語 II 物語", true),
        ("II", "物語 II 物語 (北文庫)", true),
        ("14", "物語物語XIV", true),
        ("2", "物語 物語 (北文庫) 2", true),
        ("2", "物語 III 物語", false),
        ("2", "物語 物語 (北文庫) 3", false),
    ] {
        let mut books = stored_book("物語", json!(["山田"]));
        books[0]["volume"] = json!(volume);
        let page = json!({"title":title,"authors":["山田"],"workIsbns":["9780306406157"]});
        let found = request("inspect", page, books);
        assert_eq!(found["bookId"] == "a", expected, "{volume} {title} {found}");
    }
    // A heading of marks alone names nothing, so it agrees with no page.
    let page = json!({"title":"物語","authors":["山田"],"workIsbns":["9780306406157"]});
    let found = request("inspect", page, stored_book("!!!", json!(["山田"])));
    assert_eq!(found["decision"]["kind"], "conflictingEvidence", "{found}");
}

#[test]
fn a_maker_in_the_heading_of_an_anonymous_work_names_the_work_but_not_its_edition() {
    let maker = json!({"publisher":"同人サークル"});
    let day = json!({"publishedOn":"2020-01-02"});
    let plain = json!({});
    let printed = "迷宮の小冊子 同人サークル";
    for (authors, title, page, stored, ownership) in [
        (json!([]), printed, &plain, &maker, "unknownEdition"),
        (json!(["山田"]), printed, &plain, &maker, "sameEdition"),
        // The publisher in its own field does not print the maker in the heading.
        (
            json!([]),
            "迷宮の小冊子 新刊",
            &maker,
            &maker,
            "undetermined",
        ),
        // The day alone corroborates a missing byline, and nothing corroborates none.
        (json!(["山田"]), "迷宮の小冊子", &day, &day, "sameEdition"),
        (
            json!(["山田"]),
            "迷宮の小冊子",
            &plain,
            &plain,
            "undetermined",
        ),
    ] {
        let books = json!([{"id":"a","title":"迷宮の小冊子","authors":authors,"wanted":false,
            "editions":[{"id":"copy","owned":true,"details":stored,"isbns":[]}]}]);
        let found = request("inspect", json!({"title":title,"details":page}), books);
        assert_eq!(found["ownership"], ownership, "{title} {found}");
    }
}

#[test]
fn an_inferred_book_says_how_its_title_was_read() {
    let details = json!({"publisher":"北出版","publishedOn":"2020-01-02"});
    for (stored, title, reason) in [
        ("設計入門", "設計入門 (技術選書)", "title"),
        ("設計入門", "技術選書 設計入門", "listingTitle"),
        ("設計入門 : 実践の手引き", "設計入門", "listingTitle"),
        ("設計入門 Design Primer", "設計入門", "listingTitle"),
        ("設計入門 : 実践の手引き", "実践の手引き", "similarTitle"),
    ] {
        let mut books = stored_book(stored, json!(["山田太郎"]));
        books[0]["editions"][0]["details"] = details.clone();
        let page = json!({"title":title,"authors":["山田太郎"],"details":details});
        let found = request("inspect", page, books);
        assert_eq!(found["bookId"], "a", "{title} {found}");
        assert_eq!(found["reasons"][0], reason, "{title} {found}");
    }
}

#[test]
fn a_label_names_an_edition_that_carries_it_and_never_overrules_an_isbn_otherwise() {
    let mut page = json!({"title":"天体観測","authors":["山田"],"isbns":["9780306406157"],
        "label":"愛蔵版","identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    let books = stored_book("天体観測", json!(["山田"]));
    let known = request("inspect", page.clone(), books.clone());
    assert_eq!(known["editionId"], "copy", "{known}");

    page["isbns"] = json!([]);
    let mut labelled = books.clone();
    labelled[0]["editions"][0]["label"] = json!("愛蔵版");
    let found = request("inspect", page, labelled);
    assert_eq!(found["editionId"], "copy", "{found}");
    assert!(
        found["reasons"]
            .as_array()
            .unwrap()
            .contains(&json!("editionLabel")),
        "{found}"
    );

    let mut twin = books[0].clone();
    twin["id"] = json!("twin");
    let page = json!({"title":"天体観測","authors":["山田"]});
    let undecided = request("inspect", page, json!([books[0], twin]));
    assert_eq!(undecided["reasons"], json!(["competingBooks"]));
}

#[test]
fn the_label_of_an_edition_by_another_publisher_leaves_the_edition_to_the_user() {
    let mut books = json!([{"id":"book","title":"文学選","authors":["著者"],"wanted":false,
        "editions":[{"id":"north","label":"新装版","isbns":["9784000000017"],"owned":true,
            "details":{"publisher":"北社"}}]}]);
    let page = |isbns: Value| {
        json!({"title":"文学選","authors":["著者"],"label":"新装版","isbns":isbns,
            "details":{"publisher":"南社"}})
    };
    for isbns in [json!(["9784296070992"]), json!([])] {
        let seen = request("inspect", page(isbns.clone()), books.clone());
        assert_eq!(seen["ownership"], "unknownEdition", "{seen}");
        let asked = request("purchase", page(isbns.clone()), books.clone());
        assert_eq!(
            asked["decision"],
            json!({"kind":"chooseEdition","editionIds":["north"],"newEdition":true})
        );
        for (picked, kind) in [("new", "addEdition"), ("north", "update")] {
            let selection = json!({"bookId":"book","editionId":picked});
            let chosen = decide(
                "purchase",
                page(isbns.clone()),
                books.clone(),
                Some(selection),
            );
            assert_eq!(chosen["decision"]["kind"], kind, "{chosen}");
        }
    }

    // Nor does it contradict the ISBN of an edition recorded without a label.
    let editions = books[0]["editions"].as_array_mut().expect("editions");
    editions.push(json!({"id":"south","isbns":["9784296070992"],"owned":false,
        "details":{"publisher":"南社"}}));
    let known = request("purchase", page(json!(["9784296070992"])), books.clone());
    assert_eq!(known["editionId"], "south", "{known}");

    // Of two editions with the label, the publisher tells which.
    books[0]["editions"][1]["label"] = json!("新装版");
    let told = request("inspect", page(json!([])), books);
    assert_eq!(told["editionId"], "south", "{told}");
}

#[test]
fn a_wish_for_no_particular_edition_is_cleared_only_while_it_stands() {
    let mut books = catalog();
    let page = json!({"isbns":["9780306406157"]});
    for (wanted, kind) in [(true, "clearUnspecifiedWish"), (false, "none")] {
        books[0]["wanted"] = json!(wanted);
        let found = request("clearUnspecifiedWish", page.clone(), books.clone());
        assert_eq!(found["decision"]["kind"], kind);
    }
}

#[test]
fn a_publication_of_the_same_day_corroborates_a_title_listed_without_its_writer() {
    let mut books = stored_book("天体観測", json!(["山田"]));
    let page = |day: &str| json!({"title":"天体観測","details":{"publishedOn":day}});
    books[0]["editions"][0]["details"] = json!({"publishedOn":"2025-03-04"});
    assert_eq!(
        request("inspect", page("2025-03-04"), books.clone())["bookId"],
        "a"
    );
    books[0]["editions"][0]["details"] = json!({});
    assert_eq!(
        request("inspect", page("2025-03-04"), books)["bookId"],
        Value::Null
    );
}

#[test]
fn another_years_edition_filed_as_a_book_of_its_own_is_asked_about_not_named() {
    let book = |id: &str, title: &str, authors: Value, series: &str, isbn: &str| {
        json!({"id":id,"title":title,"authors":authors,"wanted":false,
            "editions":[{"id":format!("e-{id}"),"owned":true,"isbns":[isbn],
                "details":{"publisher":"北社"},"series":[{"isbn":isbn,"name":series}]}]})
    };
    let page = listing(
        "ＥＸＡＭＰＲＥＳＳ 竜教科書 ＩＴ竜ストラテジスト〈２０２２～２０２３年版〉",
        json!(["山田 太郎"]),
        Some("北社"),
    );
    let yearly = |id: &str, years: &str, isbn: &str| {
        let mut book = book(
            id,
            &format!("IT竜ストラテジスト : 対応試験ST {years}"),
            json!(["山田太郎"]),
            "竜教科書",
            isbn,
        );
        book["volume"] = json!(years);
        book
    };
    let books = json!([
        yearly("older", "2019〜2020年版", "9780306406157"),
        yearly("newer", "2024〜2025年版", "9780131103627")
    ]);
    let r = request("inspect", page.clone(), books);
    let offered = r["decision"]["bookIds"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        offered.contains(&json!("older")) && offered.contains(&json!("newer")),
        "{r}"
    );
    // A record titled as the listing for another year does not outweigh the year's own record,
    // even when only the other one credits the writer.
    let same = book(
        "same",
        "IT竜ストラテジスト : 対応試験ST 2022〜2023年版",
        json!([]),
        "竜教科書",
        "9780201633610",
    );
    let titled = book(
        "titled",
        "竜教科書 IT竜ストラテジスト 2024〜2025年版",
        json!(["山田太郎／著"]),
        "EXAMPRESS",
        "9780131103627",
    );
    let r = request("inspect", page, json!([same, titled]));
    assert_ne!(r["bookId"], "titled", "{r}");
}

/// Fills in what a stored book leaves out of a table row.
fn shelf(mut books: Value) -> Value {
    let fill = |value: &mut Value, defaults: Value| {
        let fields = value.as_object_mut().expect("record");
        for (name, default) in defaults.as_object().expect("defaults") {
            fields
                .entry(name.clone())
                .or_insert_with(|| default.clone());
        }
    };
    for book in books.as_array_mut().expect("books") {
        fill(book, json!({"authors":[],"wanted":false,"editions":[]}));
        for edition in book["editions"].as_array_mut().expect("editions") {
            fill(edition, json!({"owned":false,"isbns":[]}));
        }
    }
    books
}

/// The [`verdict`] with the reasons the page gives for it.
fn explained(action: &str, page: Value, books: Value) -> String {
    let found = request(action, page.clone(), shelf(books.clone()));
    let reasons = found["reasons"].as_array().into_iter().flatten();
    std::iter::once(verdict(action, page, books))
        .chain(reasons.map(|reason| reason.as_str().expect("reason").to_owned()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The record a page names (`book` or `book/edition`), `other` for a book not on the shelf, or the
/// question the page leaves open. A purchase adds a book without asking only where the inspection
/// finds none.
fn verdict(action: &str, page: Value, books: Value) -> String {
    let books = shelf(books);
    let found = request(action, page.clone(), books.clone());
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let verdict = match (text(&found["bookId"]), text(&found["editionId"])) {
        (Some(book), Some(edition)) => format!("{book}/{edition}"),
        (Some(book), None) => book,
        _ => match found["decision"]["kind"].as_str().expect("decision") {
            "none" | "createBook" => "other".to_owned(),
            question => question.to_owned(),
        },
    };
    if action == "inspect" && verdict != "other" {
        let bought = request("purchase", page.clone(), books.clone());
        assert_ne!(
            bought["decision"]["kind"], "createBook",
            "{verdict}: {page} / {books}"
        );
    }
    verdict
}

#[test]
fn a_title_spelled_or_cut_another_way_without_a_writer_is_asked_about() {
    for (listed, stored, volume) in [
        (
            "星の設計 2026年【上半期】 海の本",
            "星の設計 2026年上半期 海の本",
            json!(null),
        ),
        ("STAR LIGHT", "スターライト", json!(null)),
        ("パワー・オブ・スター", "POWER of STAR", json!(null)),
        (
            "ハーモニーI14/Plus/ProMax対応",
            "ハーモニー I 14/Plus/Pro Max対応",
            json!(null),
        ),
        ("星の設計二", "星の設計二", json!("二")),
        ("Star Chart 2", "Star Chart2", json!(null)),
        ("mini Retina完全ガイド", "mini完全ガイド", json!(null)),
        ("星の設計 14/Plus/Pro Max対応", "星の設計", json!(null)),
        (
            "星の設計2022-23年版",
            "星の設計 2022〜2023年版",
            json!(null),
        ),
        (
            "星の設計 CBT対応 ソフトバンク対応",
            "星の設計 CBT対応",
            json!(null),
        ),
        (
            "ルールブック (竜本)",
            "ルールブック(1) (富士見竜・本)",
            json!(null),
        ),
        (
            "星狩 ストーリー＆データ集 星化の誓約",
            "星化の誓約 : 星狩ストーリー&データ集",
            json!(null),
        ),
        ("星の設計 前編", "星の設計", json!(null)),
        ("星の設計 後編", "星の設計", json!(null)),
        ("星の設計 1-4", "星の設計", json!(null)),
        ("星の設計 215問", "星の設計", json!(null)),
        ("星の海航ー設計", "星の海航―設計", json!(null)),
        ("星の設計 中 2014年版", "星の設計 中", json!(null)),
        ("ウィンド・ハーモニー", "WIND HARMONY", json!(null)),
        ("GIFT", "ギフト", json!(null)),
        ("チャンス", "CHANCE", json!(null)),
        ("KOTORI", "ことり", json!(null)),
        (
            "理工学のための変換・解析: 0",
            "理工学のための変換・解析",
            json!(null),
        ),
        (
            "星の設計下―最終章―",
            "星の設計下―最終章― 3訂版(2015年)",
            json!(null),
        ),
        ("星の設計", "星の設計", json!("Issue01(2022)")),
        (
            "できるポケット ｐＦｏｎｅ超事典１０００",
            "pFone超事典1000 2016年版",
            json!(null),
        ),
        ("マル秘ノート", "㊙ノート", json!(null)),
        ("星の設計 下", "星の設計", json!(null)),
    ] {
        let mut book = json!({"id":"b","title":stored});
        if volume.is_string() {
            book["volume"] = volume;
        }
        assert_eq!(
            verdict("inspect", json!({"title":listed}), json!([book])),
            "insufficientEvidence",
            "{listed} / {stored}"
        );
    }
}

#[test]
fn a_sequel_a_number_or_another_carrier_is_another_book() {
    for (listed, stored, volume) in [
        (
            "Learning ドコモ完全対応",
            "Learning au完全対応",
            json!(null),
        ),
        ("(海シリーズ 2) 星の設計", "星の設計 弐", json!(null)),
        (
            "星の設計 Ｎフォン完全対応",
            "星の設計 Ｍフォン完全対応",
            json!(null),
        ),
        ("星の設計", "星の設計 続", json!(null)),
        ("星の設計", "星の設計 上下", json!(null)),
        ("STELLA ―ステラ―", "STELLAs", json!(null)),
        ("スターライト", "TRACK", json!(null)),
        ("アニマル秘話", "アニ秘話", json!(null)),
        ("星の設計 続編", "星の設計", json!(null)),
        (
            "星の設計 基礎から応",
            "星の設計 基礎から応用まで",
            json!("1"),
        ),
        (
            "星の設計 ドコモ完全対応",
            "星の設計 au完全対応",
            json!(null),
        ),
    ] {
        let mut book = json!({"id":"b","title":stored});
        if volume.is_string() {
            book["volume"] = volume;
        }
        assert_eq!(
            verdict("inspect", json!({"title":listed}), json!([book])),
            "other",
            "{listed} / {stored}"
        );
    }
}

#[test]
fn writers_spelled_in_another_script_or_order_are_the_same_people() {
    for (listed, stored, expected) in [
        (
            json!(["今井 雅子"]),
            json!(["いまい まさこ", "伊野 孝"]),
            "chooseBook",
        ),
        (json!(["G. ポリア"]), json!(["George Pólya"]), "chooseBook"),
        (
            json!(["Ｓｃｕｌｌｅｙ，Ｄ．", "川 花"]),
            json!(["D Sculley", "川 花"]),
            "b",
        ),
        (json!(["松村 みか"]), json!(["松村 美香"]), "chooseBook"),
        (
            json!(["スタチェル，ジョン", "青木 花"]),
            json!(["John J Stachel", "青木 花"]),
            "b",
        ),
        (json!(["佐藤 弌"]), json!(["佐藤 一"]), "b"),
        (json!(["佐藤 弍"]), json!(["佐藤 二"]), "b"),
        (json!(["佐藤 弎"]), json!(["佐藤 三"]), "b"),
        (json!(["葛西 花"]), json!(["葛西花", "ほか"]), "b"),
        (json!(["ジョージ・バーンズ"]), json!(["George Burns"]), "b"),
        (
            json!(["Ｂｒｏｗｎ，Ｓｉｍｏｎ", "川 花"]),
            json!(["SimonBrown", "川花"]),
            "b",
        ),
        (json!(["ズー，アーロン"]), json!(["Aaron Z Zhu"]), "b"),
    ] {
        let page = json!({"title":"星の設計","authors":listed,"details":{"publisher":"北社"}});
        let books = json!([{"id":"b","title":"星の設計","authors":stored}]);
        assert_eq!(
            verdict("inspect", page, books),
            expected,
            "{listed} / {stored}"
        );
    }
}

#[test]
fn the_publication_of_a_listing_settles_which_edition_it_is() {
    for (page, books, expected) in [
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-03-01"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"id":"e","label":"増補版"}]}]),
            "b title authors inferredBook",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-04-01"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2017-01"},"id":"e","owned":true}]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-04-01"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2015-03"},"id":"e"}]}]),
            "b title authors inferredBook",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-03-20"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01"},"id":"e","label":"新版"}]}]),
            "b/e title authors inferredBook inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-04-01","publisher":"北社"},"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"北社"},"id":"e","label":"3訂版(2015年)"}]}]),
            "b/e title publisher inferredBook inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-03-20"},"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"id":"x"},{"details":{"publishedOn":"2014-03-20"},"id":"e"}]}]),
            "b/e title sameDay inferredBook inferredEdition",
        ),
        (
            json!({"details":{"publishedMonth":"2014-04","publisher":"北社"},"isbns":["9780306406157"],"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2014-04","publisher":"北社"},"id":"e"}]}]),
            "b title publisher sameMonth inferredBook",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-04-01","publisher":"北社"},"isbns":["9780131103627"],"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e","isbns":["9780306406157"],"label":"3訂版(2015年)"}]}]),
            "b title authors",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-03-01","publisher":"海鳴社/星雲社"},"title":"星の設計","workIsbns":["9780131103627"]}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"id":"x"},{"details":{"publishedOn":"2014-03-01","publisher":"海鳴社"},"id":"e"}]}]),
            "b/e title authors publisher sameDay inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2017-01-05","publisher":"北社"},"isbns":["9780131103627"],"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publisher":"南社"},"id":"x","label":"2015年版"},{"id":"e","wanted":true}]}]),
            "b title authors competingEditions",
        ),
        (
            json!({"details":{"publishedOn":"2014-04-01","publisher":"北社"},"identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}],"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e"}]}]),
            "b title publisher sameDay inferredBook",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedMonth":"2017-10","publisher":"北社"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2017-04","publisher":"北社"},"id":"e"}]}]),
            "b title authors publisher inferredBook",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedMonth":"2017-10","publisher":"北社"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2017-04","publisher":"北社"},"id":"e","label":"2017年版"}]}]),
            "b/e title authors publisher inferredBook inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedMonth":"2017-10","publisher":"北社"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2016-12","publisher":"北社"},"id":"e","label":"2017年版"}]}]),
            "b title authors publisher inferredBook",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2015-03-20","publisher":"北社"},"label":"増補","title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2014-09","publisher":"北社"},"id":"e","label":"増補版"}]}]),
            "b/e title authors publisher inferredBook inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2015-03-20","publisher":"北社"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedMonth":"2014-09","publisher":"北社"},"id":"e","label":"増補版"}]}]),
            "b title authors publisher inferredBook",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn a_book_two_records_fit_is_named_only_by_what_sets_them_apart() {
    for (page, books, expected) in [
        (
            json!({"authors":["山田 太郎"],"details":{"publisher":"北社"},"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"北社出版社"},"id":"e"}]},{"authors":["佐藤 一"],"id":"c","title":"星の設計","volume":"1"}]),
            "b/e title publisher inferredBook inferredEdition",
        ),
        (
            json!({"authors":["菊池たけ"],"title":"ナイトスター:the2ndedition"}),
            json!([{"authors":["菊池 たけ"],"id":"b","title":"ナイトスター","editions":[{"id":"e","series":[{"isbn":"9780306406157","name":"架空RPGシリーズ"}]}]},{"authors":["菊池 たけ"],"id":"c","title":"the 2nd edition"}]),
            "chooseBook competingBooks",
        ),
        (
            json!({"authors":["鈴木 花子(イラスト)"],"title":"星の設計"}),
            json!([{"authors":["鈴木 花子(イラスト)"],"id":"b","title":"星の設計"},{"authors":["鈴木 花子(イラスト)"],"id":"c","title":"星の設計 1"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"details":{"publishedOn":"2014-04-01","publisher":"北社"},"title":"星の設計","workIsbns":["9780131103627"]}),
            json!([{"id":"b","title":"星の設計"},{"id":"c","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e"}]}]),
            "chooseBook competingBooks",
        ),
        (
            json!({"authors":["JoeIde"],"title":"IQ (架空・ミステリ文庫 465-1)"}),
            json!([{"authors":["Joe Ide","熊谷 千"],"id":"b","title":"IQ"},{"authors":["Joe Ide","熊谷 千"],"id":"c","title":"IQ","volume":"2"}]),
            "b title partialAuthors inferredBook inferredEdition",
        ),
        (
            json!({"isbns":["9780306406157"],"title":"星の設計"}),
            json!([{"authorRoles":[{"name":"山田 太郎","role":"監修"}],"authors":["山田 太郎"],"id":"b","title":"星の設計"},{"id":"c","title":"海の本","editions":[{"id":"e","isbns":["9780306406157"]}]}]),
            "c/e identifier",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn a_label_the_listing_leaves_out_or_adds_is_weighed_against_the_recorded_ones() {
    for (page, books, expected) in [
        (
            json!({"details":{"publishedOn":"2017-01-05"},"title":"星の設計 3訂版(2015年)"}),
            json!([{"id":"b","title":"星の設計","editions":[{"id":"e","label":"2015年版"}]}]),
            "insufficientEvidence title",
        ),
        (
            json!({"title":"星の設計 第5版"}),
            json!([{"id":"b","title":"星の設計","editions":[{"id":"e","label":"第5版 日本語版"}]}]),
            "b/e title inferredBook editionLabel",
        ),
        (
            json!({"authors":["山田 太郎"],"title":"星の設計 第3版"}),
            json!([{"id":"b","title":"星の設計 第3版","editions":[{"id":"e"}]}]),
            "b/e title inferredBook editionLabel inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"id":"e","label":"別冊付特装版"}]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"authors":["山田 太郎"],"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"id":"e"},{"id":"f"}]}]),
            "b title authors inferredBook competingEditions",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publisher":"北社"},"label":"小冊子付き特装版","title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"北社"},"id":"e","label":"2014年版"}]}]),
            "chooseBook title",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-04-01","publisher":"北社"},"title":"星の設計","workReferences":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e","label":"文庫版"}]}]),
            "b title authors",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn the_series_of_a_record_neither_hides_nor_names_another_volume() {
    for (page, books, expected) in [
        (
            json!({"title":"架空コミックス 春の星 〈１２〉"}),
            json!([{"id":"b","title":"春の星","volume":"12","editions":[{"id":"e","label":"覗き見!小冊子付き特装版","series":[{"isbn":"9780306406157","name":"Kaku comics = 架空comics. 架空"}]}]}]),
            "insufficientEvidence title",
        ),
        (
            json!({"details":{"publisher":"北社"},"isbns":["9780131103627"],"series":"海の新書 ; 3","title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"北社"},"id":"e","isbns":["9780306406157"],"label":"第3版","series":[{"isbn":"9780306406157","name":"海の新書 ; 2"}]}]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計 II","editions":[{"id":"e","series":[{"isbn":"9780306406157","name":"海の新書 ; 2"}]}]}]),
            "other",
        ),
        (
            json!({"title":"ＨＴＭＬ ＣＳＳポケットリファレンス"}),
            json!([{"id":"b","title":"HTML","editions":[{"id":"e","series":[{"isbn":"9780306406157","name":"Pocket Reference"}]}]}]),
            "insufficientEvidence listingTitle",
        ),
        (
            json!({"details":{"publisher":"北社"},"title":"星の設計 1[単行本]"}),
            json!([{"id":"b","title":"星の設計 1","editions":[{"details":{"publisher":"北社"},"id":"e","series":[{"isbn":"9780306406157","name":"青空文庫"}]}]}]),
            "b title publisher inferredBook inferredEdition",
        ),
        (
            json!({"details":{"publisher":"海鳴社/星雲社"},"series":"海の新書 ; 2","title":"星の設計 改訂新版","workIsbns":["9780131103627"]}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"株式会社海鳴社"},"id":"e","isbns":["9780306406157"],"series":[{"isbn":"9780306406157","name":"海の新書 ; 3"}]}]}]),
            "other",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn the_publisher_supports_a_title_that_only_resembles_the_record() {
    for (page, books, expected) in [
        (
            json!({"details":{"publisher":"北社"},"title":"架空RPG上級ル-ルブック"}),
            json!([{"id":"b","title":"架空RPG ルールブック","editions":[{"details":{"publisher":"南社"},"id":"e"}]}]),
            "insufficientEvidence similarTitle",
        ),
        (
            json!({"details":{"publisher":"学研プラス"},"title":"鳥 (新ポケット版架空の図鑑)"}),
            json!([{"id":"b","partTitle":"鳥","title":"架空の図鑑","editions":[{"details":{"publisher":"学研教育出版"},"id":"e"}]}]),
            "insufficientEvidence listingTitle publisher",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publisher":"北社"},"title":"星の設計 - 宇宙を生んだ大乱"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "b/e listingTitle publisher inferredBook inferredEdition",
        ),
        (
            json!({"details":{"publisher":"(株)マイナビ出版"},"title":"星の設計: 初級の壁を越える208問"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publisher":"毎日コミュニケーションズ"},"id":"e"}]}]),
            "insufficientEvidence listingTitle publisher",
        ),
        (
            json!({"authors":["星企画"],"details":{"publisher":"北社"},"title":"基礎と実践で学ぶＳｔａｒｉｏノーコードの教科書―１冊で身につくＷｅｂ制作の必須スキル"}),
            json!([{"authors":["星企画株式会社"],"id":"b","title":"Starioノーコードの教科書 : 基礎と実践で学ぶ","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "b/e similarTitle authors publisher inferredBook inferredEdition",
        ),
        (
            json!({"details":{"publisher":"北社"},"title":"新・星神話TRPG 星2020"}),
            json!([{"id":"b","title":"新・星神話TRPGルールブック","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "other",
        ),
        (
            json!({"details":{"publisher":"北社"},"title":"pFone 5s完全ガイド : au版"}),
            json!([{"id":"b","title":"pFone 5s完全ガイド : NTTドコモ版","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "other",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publisher":"北社"},"title":"星の設計 上 2025年版"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計 上 2024年版","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "chooseBook listingTitle authors publisher",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publisher":"北社"},"title":"竜の世界ルールブック"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"竜 ブック","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "chooseBook authors publisher",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publisher":"北社"},"title":"鳥"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"鳥鳥","editions":[{"details":{"publisher":"北社"},"id":"e"}]}]),
            "other",
        ),
        (
            json!({"authors":["山田 太郎"],"details":{"publishedOn":"2014-04-01","publisher":"北社"},"title":"ABC怪事件"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"竜の時計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e"}]}]),
            "other",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn a_change_is_decided_only_for_one_active_record() {
    for (action, page, books, expected) in [
        (
            "purchase",
            json!({"details":{"publishedOn":"2014-04-01","publisher":"北社"},"label":"第2版","title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"id":"e","label":"第2版"}]}]),
            "b/e title editionLabel",
        ),
        (
            "recordOwnership",
            json!({"authors":["山田 太郎"],"title":"星の設計"}),
            json!([{"archivedAt":"2026-01-01","id":"b","title":"星の設計","editions":[{"alternates":[{"authors":["山田 太郎"],"isbn":"9780306406157"}],"id":"e","isbns":["9780306406157"]}]}]),
            "other",
        ),
        (
            "clearWish",
            json!({"authors":["山田 太郎"],"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"alternates":[{"authors":["山田 太郎"],"isbn":"9780306406157"}],"id":"e","isbns":["9780306406157"]}]}]),
            "chooseBook title authors",
        ),
        (
            "purchase",
            json!({"authors":["山田 太郎","佐藤 一"],"details":{"publishedOn":"2014-04-01","publisher":"北社"},"title":"星の設計"}),
            json!([{"authors":["山田 太郎"],"id":"b","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e"},{"details":{"publishedOn":"2014-04-20","publisher":"北社"},"id":"f"}]}]),
            "chooseBook title partialAuthors publisher sameDay",
        ),
        (
            "purchase",
            json!({"authors":["山田 太郎"],"title":"星の設計"}),
            json!([{"archivedAt":"2026-01-01","authors":["山田 太郎"],"id":"b","title":"星の設計"}]),
            "conflictingEvidence",
        ),
        (
            "purchase",
            json!({"details":{"publishedOn":"2014-04-01","publisher":"北社"},"title":"星の設計"}),
            json!([{"id":"b","title":"星の設計","editions":[{"details":{"publishedOn":"2014-04-01","publisher":"北社"},"id":"e"},{"details":{"publishedOn":"2014-04-20","publisher":"北社"},"id":"f"}]}]),
            "chooseBook title publisher sameDay",
        ),
    ] {
        assert_eq!(
            explained(action, page.clone(), books.clone()),
            expected,
            "{action} {page} / {books}"
        );
    }
}

#[test]
fn a_volume_in_kanji_is_the_volume_of_that_number() {
    for (listed, volume) in [
        ("九", "9"),
        ("十", "10"),
        ("第十二巻", "12"),
        ("二十", "20"),
        ("第二十一巻", "21"),
        ("拾弐", "12"),
    ] {
        for stored in ["9", "10", "12", "20", "21"] {
            let page = json!({"title":format!("星の設計 {listed}"),"authors":["山田 太郎"]});
            let books =
                json!([{"id":"b","title":"星の設計","volume":stored,"authors":["山田 太郎"]}]);
            let expected = if stored == volume { "b" } else { "other" };
            assert_eq!(
                verdict("inspect", page, books),
                expected,
                "{listed} / {stored}"
            );
        }
    }
}

#[test]
fn a_kanji_volume_glued_to_the_end_of_the_recorded_title_is_not_read_twice() {
    for (listed, expected) in [("星の設計二", "b"), ("星の設計三", "other")] {
        let page = json!({"title":listed,"authors":["山田 太郎"]});
        let books = json!([{"id":"b","title":"星の設計二","volume":"二","authors":["山田 太郎"]}]);
        assert_eq!(verdict("inspect", page, books), expected, "{listed}");
    }
    // Nor is the volume of a page with a field of its own for it, behind a label in the record.
    for (stored, expected) in [
        ("北文庫 星の設計二", "chooseBook"),
        ("北文庫 星の設計三", "other"),
    ] {
        let page = json!({"title":"星の設計二","volume":"二","authors":["山田 太郎"]});
        let books = json!([{"id":"b","title":stored,"authors":["山田 太郎"]}]);
        assert_eq!(verdict("inspect", page, books), expected, "{stored}");
    }
    // After Latin letters the volume is a word of its own, which digits may spell as well.
    for (volume, recorded) in [("二", "2"), ("2", "二")] {
        let page = json!({"title":"ABC二 : 街の話","volume":volume,"authors":["山田 太郎"],
            "isbns":["9780262033848"]});
        let books = json!([{"id":"b","title":"ABC二 : 街の話","volume":recorded,
            "authors":["山田 太郎"]}]);
        assert_eq!(
            verdict("inspect", page, books),
            "b",
            "{volume} / {recorded}"
        );
    }
    // A volume can be a word as well.
    let page = json!({"title":"冒険世界悪","volume":"悪","authors":["山田 太郎"]});
    let books =
        json!([{"id":"b","title":"冒険世界悪 竜の巣穴","volume":"悪","authors":["山田 太郎"]}]);
    assert_eq!(verdict("inspect", page, books), "chooseBook");
}

/// What the pages of a title say of the book stored under another: by the title alone, with another
/// ISBN, with the ISBN of the book, as the name of an Amazon listing, and with a reference to the
/// ISBN of the book.
fn answers(listed: &str, stored: &str) -> [String; 5] {
    let writer = json!(["山田 太郎"]);
    let asin = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let books = json!([{"id":"b","title":stored,"authors":writer,
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]}]);
    [
        json!({"title":listed,"authors":writer}),
        json!({"title":listed,"authors":writer,"isbns":["9780262033848"]}),
        json!({"title":listed,"authors":writer,"isbns":["9780306406157"]}),
        json!({"title":format!("北社 {listed} A5判"),"identifiers":asin}),
        json!({"title":listed,"authors":writer,"identifiers":asin,"workIsbns":["9780306406157"]}),
    ]
    .map(|page| {
        let inspected = verdict("inspect", page.clone(), books.clone());
        let bought = verdict("purchase", page.clone(), books.clone());
        assert_eq!(inspected, bought, "{page} / {stored}");
        inspected
    })
}

#[test]
fn a_volume_is_the_same_however_a_title_writes_it_and_whatever_finds_the_book() {
    let same = ["b", "b", "b/e", "chooseBook", "b/e"];
    let other = [
        "other",
        "other",
        "conflictingEvidence",
        "other",
        "conflictingEvidence",
    ];
    for (notations, following) in [
        (
            &[
                " 上",
                "上",
                "(上)",
                " (上)",
                "〈上〉",
                "[上]",
                "【上】",
                "《上》",
                " 上巻",
                "上巻",
                "(上巻)",
            ][..],
            &[("上", "下")][..],
        ),
        (
            &[
                " 12",
                "12",
                "(12)",
                " (12)",
                "〈12〉",
                "[12]",
                " 12巻",
                "12巻",
                " 第12巻",
                "第12巻",
                "(第12巻)",
                " 第12編",
                " 第12篇",
                " #12",
                " vol.12",
                "vol.12",
                " XII",
                "XII",
                " Ⅻ",
                "Ⅻ",
                " Part 12",
                " PART XII",
                " Part12",
                "(Part 12)",
            ],
            &[("12", "13"), ("XII", "XIII"), ("Ⅻ", "XIII")],
        ),
        (
            &[
                " 3",
                "3",
                " 三",
                "三",
                "(三)",
                " 参",
                "参",
                " Ⅲ",
                "Ⅲ",
                " 第三巻",
                "第三巻",
            ],
            &[("3", "4"), ("三", "四"), ("参", "四"), ("Ⅲ", "Ⅳ")],
        ),
        (
            &[" 前編", "前編", "(前編)", " 前篇", "前篇", "(前篇)"],
            &[("前", "後")],
        ),
        (
            &[" 21", "21", " 二十一", "二十一", "(二十一)", "第二十一巻"],
            &[("21", "22"), ("二十一", "二十二")],
        ),
    ] {
        let title = |volume: &str| format!("竜の騎士{volume}");
        let next = |volume: &str| {
            title(
                &following
                    .iter()
                    .fold(volume.to_owned(), |text, (from, to)| text.replace(from, to)),
            )
        };
        // One shelf holds the volume and the next one in every notation.
        let volume = notations.iter().map(|stored| title(stored));
        let books: Vec<Value> = volume
            .chain(notations.iter().map(|stored| next(stored)))
            .enumerate()
            .map(|(id, title)| json!({"id":id.to_string(),"title":title,"authors":["山田 太郎"]}))
            .collect();
        let own: Vec<String> = (0..notations.len()).map(|id| id.to_string()).collect();
        for listed in notations {
            let page = json!({"title":title(listed),"authors":["山田 太郎"]});
            let found = request("inspect", page, shelf(json!(books)));
            assert_eq!(found["decision"]["bookIds"], json!(own), "{listed}");
        }
        for (listed, stored) in notations.iter().zip(notations.iter().cycle().skip(1)) {
            let found = answers(&title(listed), &title(stored));
            assert_eq!(found, same, "{listed} / {stored}");
            let found = answers(&title(listed), &next(stored));
            assert_eq!(found, other, "{listed} / {}", next(stored));
        }
    }
}

#[test]
fn a_volume_before_other_words_of_the_title_is_the_same_however_it_is_written() {
    for (listed, stored, expected) in [
        ("竜の騎士 12 黄昏", "竜の騎士12 黄昏", true),
        ("竜の騎士12 黄昏", "竜の騎士 12 : 黄昏", true),
        ("竜の騎士〈12〉黄昏", "竜の騎士12 黄昏", true),
        ("竜の騎士 第12巻 黄昏", "竜の騎士12 黄昏", true),
        ("竜の騎士上巻 黄昏", "竜の騎士 (上) 黄昏", true),
        ("竜の騎士13 黄昏", "竜の騎士 12 黄昏", false),
        ("竜の騎士下巻 黄昏", "竜の騎士 (上) 黄昏", false),
        // A word that only begins or ends with the characters of a volume is not one.
        ("海上の物語", "海の物語 上", false),
        ("千一夜", "千夜 1", false),
        ("竜の騎士2", "竜の騎士 12", false),
        ("竜の騎士1", "竜の騎士 11", false),
        ("竜のきし2黄昏 1", "竜のきし12 黄昏", false),
        ("特撮SFX", "特撮SF 10", false),
    ] {
        for (listed, stored) in [(listed, stored), (stored, listed)] {
            let [alone, numbered, _, named, _] = answers(listed, stored);
            let wanted = if expected {
                ["b", "b", "chooseBook"]
            } else {
                ["other"; 3]
            };
            assert_eq!([alone, numbered, named], wanted, "{listed} / {stored}");
        }
    }
}

/// A title can hold more numbers than its volume, and words that end like one.
#[test]
fn a_page_names_the_book_stored_under_the_same_title() {
    for title in [
        "鉄道の史料 第21巻 (統計の資料 昭和8年 第1編)",
        "黒田花子集 第7巻 (黒い潮 第1篇)",
        "星の図鑑 : 暮らしを支える実験50 v.3 (食事・睡眠・おしゃれ)",
        "かつての部下 = I was the leader,and my wife,who said,\"I will never leave,\"was a friend.",
        "少女になったおじさん = I'm a pretty girl. Case file05",
        "竜の騎士 = DRAGON no04",
        "会計の教科書消費税法Ⅲ応用編【2024年度版】",
        "星の少女「蘭」 4(闇からのささやき 後編)",
        "機械009完結編 : conclusion GOD'S WAR. 2",
    ] {
        let page = json!({"title":title,"authors":["山田 太郎"]});
        let books = json!([{"id":"b","title":title,"authors":["山田 太郎"]}]);
        assert_eq!(verdict("inspect", page, books), "b", "{title}");
    }
}

#[test]
fn a_part_behind_the_number_of_a_volume_is_not_the_volume() {
    for part in ["第5編", "第5篇"] {
        let page = json!({"title":format!("竜の騎士 10({part}) (囚われの女 2)"),
            "authors":["山田 太郎"]});
        for (stored, expected) in [("10", "b"), ("5", "other")] {
            let books =
                json!([{"id":"b","title":"竜の騎士","volume":stored,"authors":["山田 太郎"]}]);
            assert_eq!(
                verdict("inspect", page.clone(), books),
                expected,
                "{part} / {stored}"
            );
        }
    }
}

/// The book has the writer, the publisher and the day of the page, so that the titles decide.
#[test]
fn a_page_without_a_number_reads_a_volume_the_same_with_or_without_spaces() {
    let details = json!({"publisher":"北社","publishedOn":"2014-04-01"});
    // One stem ends with a long vowel mark, which a comparison may leave out.
    let titles = |volume: &str| {
        ["竜の騎士", "竜のマスター"].map(|stem| {
            [format!("{stem}{volume}"), format!("{stem} {volume}")]
                .into_iter()
                .flat_map(|title| [format!("{title} (北文庫)"), title])
                .collect::<Vec<_>>()
        })
    };
    for (expected, volumes) in [
        (
            "b/e",
            &[
                ("1", ""),
                ("", "1"),
                ("一", ""),
                ("", "一"),
                ("2 黄昏", "2"),
                ("2", "2 黄昏"),
                ("上 黄昏", "上"),
                ("上", "上 黄昏"),
                ("三 黄昏", "三"),
                ("三", "三 黄昏"),
            ][..],
        ),
        // The book may have been stored without the volume that the page gives.
        (
            "chooseBook",
            &[
                ("4", ""),
                ("#4", ""),
                ("第4巻", ""),
                ("第4編", ""),
                ("三", ""),
                ("上", ""),
                ("下", ""),
                ("後編", ""),
            ],
        ),
        (
            "other",
            &[
                ("", "4"),
                ("", "第4巻"),
                ("", "三"),
                ("", "上"),
                ("", "下"),
                ("", "2024"),
                ("4", "5"),
                ("三", "四"),
                ("二三", "二"),
                ("二三", "二四"),
                ("上", "下"),
                ("下", "4"),
                ("2 黄昏", "3"),
                ("3", "2 黄昏"),
                ("上 黄昏", "下"),
                ("下", "上 黄昏"),
                ("三 黄昏", "四"),
                ("四", "三 黄昏"),
            ],
        ),
    ] {
        for (listed, stored) in volumes {
            // A volume alone may also stand in its own field.
            let field = Some(stored).filter(|text| !text.is_empty() && !text.contains(' '));
            for (pages, books) in titles(listed).iter().zip(titles(stored)) {
                // The pairs have the spaces in every combination and the collection on one side.
                for (page, title) in pages.iter().zip(books.iter().cycle().skip(1)) {
                    let page = json!({"title":page,"authors":["山田 太郎"],"details":details});
                    for volume in std::iter::once(None).chain(field.map(Some)) {
                        let books = json!([{"id":"b","title":title,"volume":volume,
                            "authors":["山田 太郎"],
                            "editions":[{"id":"e","owned":true,"details":details}]}]);
                        assert_eq!(
                            verdict("inspect", page.clone(), books.clone()),
                            expected,
                            "{page} / {books}"
                        );
                    }
                }
            }
        }
    }
}

/// The publisher leaves it to the titles to tell a volume from a part of the name.
#[test]
fn a_page_without_a_number_or_a_day_reads_the_word_that_ends_with_a_volume() {
    let details = json!({"publisher":"北社"});
    for (listed, stored, part, expected) in [
        ("竜の騎士上 黄昏", "竜の騎士 上", None, "b/e"),
        ("竜の騎士#5 黄昏", "竜の騎士 #5", None, "b/e"),
        (
            "竜の騎士 外伝後編",
            "竜の騎士 外伝後編 : 黄昏",
            Some("黄昏"),
            "b/e",
        ),
        (
            "竜の騎士 外伝後編 : 黄昏",
            "竜の騎士 外伝後編",
            Some("外伝後編"),
            "b/e",
        ),
        (
            "竜の騎士 外伝 後編",
            "竜の騎士 外伝後編",
            Some("外伝後編"),
            "b/e",
        ),
        (
            "竜の騎士 外伝後編",
            "竜の騎士 外伝前編 : 黄昏",
            Some("黄昏"),
            "other",
        ),
        // The number may be the version that the book is about.
        ("Windows11 入門", "Windows 11", None, "chooseBook"),
        ("Windows 11 入門", "Windows 11", None, "chooseBook"),
    ] {
        let page = json!({"title":listed,"authors":["山田 太郎"],"details":details});
        for part in [None, part] {
            let books = json!([{"id":"b","title":stored,"partTitle":part,
                "authors":["山田 太郎"],
                "editions":[{"id":"e","owned":true,"details":details}]}]);
            assert_eq!(
                verdict("inspect", page.clone(), books),
                expected,
                "{listed} / {stored} {part:?}"
            );
        }
    }
}

#[test]
fn a_number_of_the_title_stays_part_of_it_beside_a_volume_in_its_own_field() {
    for (stored, volume, listed, expected) in [
        ("Windows 11", "上", "Windows 11 上", "b"),
        ("Windows 11", "上", "Windows 11 (上)", "b"),
        ("Windows 11", "上", "Windows 10 上", "other"),
        ("Windows 11", "上", "Windows 11 下", "other"),
        ("Windows11", "上", "Windows 11 上", "b"),
        ("Windows11", "上", "Windows 10 上", "other"),
        ("竜の騎士 12", "12", "竜の騎士 12", "b"),
        ("竜の騎士 12", "第12巻", "竜の騎士 12", "b"),
    ] {
        let book = json!([{"id":"b","title":stored,"volume":volume,"authors":["山田 太郎"]}]);
        for isbns in [json!([]), json!(["9780262033848"])] {
            let page = json!({"title":listed,"authors":["山田 太郎"],"isbns":isbns});
            assert_eq!(
                verdict("inspect", page, book.clone()),
                expected,
                "{listed} / {stored} {volume}"
            );
        }
    }
    // A page with a field of its own for the volume keeps the number in its title as well.
    let details = json!({"publisher":"北社"});
    let books = json!([{"id":"b","title":"竜の騎士 3","volume":"1","authors":["山田 太郎"],
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"],"details":details}]}]);
    for (volume, expected) in [("1", "chooseBook"), ("2", "other")] {
        let page = json!({"title":"竜の騎士3","volume":volume,"authors":["山田 太郎"],
            "isbns":["9780262033848"],"details":details});
        assert_eq!(
            verdict("inspect", page, books.clone()),
            expected,
            "{volume}"
        );
    }
}

/// An earlier version stored a hyphen after katakana as the long vowel mark.
#[test]
fn a_book_stored_with_the_mark_for_its_hyphens_answers_every_page_as_the_hyphens_do() {
    let writer = "エバーハルト・シュミット-アスマン";
    for (title, marked) in [
        (
            "ナヴィエ-ストークス方程式の設計",
            "ナヴィエーストークス方程式の設計",
        ),
        ("SUG★R -シュガー- 1", "SUG★R -シュガーー 1"),
        ("NARUTO-ナルト-ナルト烈伝", "NARUTO-ナルトーナルト烈伝"),
        (
            "ゲームライブラリー-ザ・スコット・アダムス",
            "ゲームライブラリーーザ・スコット・アダムス",
        ),
        ("セブン-イレブンの設計", "セブンーイレブンの設計"),
        (
            "cafe-sweets(カフェ-スイーツ) vol.225",
            "cafe-sweets(カフェースイーツ) vol.225",
        ),
    ] {
        for listed in [title.to_owned(), format!("{title} (北文庫)")] {
            for isbns in [json!([]), json!(["9780262033848"])] {
                let page = json!({"title":listed,"authors":[writer],"isbns":isbns});
                let answers = |title: &str, writer: &str| {
                    let books = json!([{"id":"book","title":title,"authors":[writer],
                        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"]}]}]);
                    ["inspect", "purchase"]
                        .map(|action| explained(action, page.clone(), books.clone()))
                };
                let found = answers(title, writer);
                assert!(found[0].starts_with("book"), "{page} {found:?}");
                let stored = answers(marked, "エバーハルト・シュミットーアスマン");
                assert_eq!(stored, found, "{page}");
            }
        }
    }
}

#[test]
fn a_title_is_read_past_the_notation_of_a_store_or_a_catalogue() {
    for (page, books, expected) in [
        (
            json!({"title":"星の設計 続々","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"volume":"続々"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計 続々編","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計 続々","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計 続々","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計 続","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計 続続","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計 続々","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"],"label":"3訂版(2014年)"}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"editions":[{"id":"e","owned":true,"isbns":[],"label":"第3版"}]}]),
            "b title authors inferredBook",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"],"label":"3訂版(2014年)"}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"editions":[{"id":"e","owned":true,"isbns":[],"label":"第2版"}]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"],"label":"第3版(改訂年)"}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"editions":[{"id":"e","owned":true,"isbns":[],"label":"第3版"}]}]),
            "b title authors inferredBook",
        ),
        (
            json!({"title":"税の手引き 令和5-6年版","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き 令和5〜6年版","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き 令和5-6年版","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き 令和6-7年版","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き 2023-24年版","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き 2023〜24年版","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き 令和6年版","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き 令和6年(2024)版","authors":["山田 太郎"]}]),
            "chooseBook similarTitle authors",
        ),
        (
            json!({"title":"税の手引き (令和6年(2024))","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"令和6年"}]),
            "other",
        ),
        (
            json!({"title":"税の手引き (令和6年度)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"令和6年度"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き (2027年版)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"2027年版"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き (2027年版)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"2026年版"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"経済の見方 2024年(上半期)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"経済の見方 2024年上半期","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"経済の見方 2024年【上半期】","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"経済の見方 2024年下半期","authors":["山田 太郎"]}]),
            "chooseBook similarTitle authors",
        ),
        (
            json!({"title":"生命(いのち)の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"生命の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"Python(パイソン)の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"Pythonの設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"生命(改訂)の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"生命の設計","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"コンピューターの設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"コンピュータの設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"設計とコンピューター","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"設計とコンピュータ","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"セブンイレブンの設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"セブンーイレブンの設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"旅の記録 5月3日ー7日","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"旅の記録 5月3日–7日","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"竜の時代 1945年ー戦後","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"竜の時代 1945年","authors":["山田 太郎"]}]),
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"マル秘 星の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"秘 星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"㊙星の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"マル秘星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"アニマル王国の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"アニ王国の設計","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計 215問","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計 215問","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計 300問","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計 第5問","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計 第6問","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計 1-4問","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計 5-8問","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計 CD2枚付","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"線形代数I","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"線形代数","authors":["山田 太郎"],"volume":"1"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"線形代数II","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"線形代数I","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"I love cinema","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"love cinema","authors":["山田 太郎"]}]),
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計 Part I","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"volume":"1"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の事典 下(た〜わ・索引)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の事典","authors":["山田 太郎"],"volume":"下"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の事典 (Vol.1〜3)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の事典 (Vol.1〜3)","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の事典 (Vol.1〜3)","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の事典 (Vol.4〜6)","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計 - 入門から応用まで","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計–入門から応用まで","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook listingTitle authors",
        ),
        (
            json!({"title":"E-コマースの設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"Eコマースの設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn a_title_that_agrees_only_in_part_names_the_book_asks_or_tells_another() {
    for (listed, stored, expected) in [
        // Another kind of supplement to one world, and the guide to another examination.
        (
            "冒険世界 リプレイ 竜の巣穴",
            "冒険世界サプリメント 竜の巣穴",
            "other",
        ),
        (
            "架空文庫 AX試験CBT対応〈2025年版〉",
            "架空文庫 DX試験CBT対応〈2025年版〉",
            "other",
        ),
        // A letter the names of two parts share at the end.
        ("星の都 夏 編", "星の都 冬 編", "other"),
        // The word for a volume before its number, written out or not.
        (
            "Star Atlas: Volume 3 Dragons",
            "Star Atlas: Vol. 3 Dragons",
            "b title authors inferredBook inferredEdition",
        ),
        ("Star Atlas: Volume 3 Dragons", "Star Atlas 4", "other"),
        // The number in a subtitle may be the one of the book or of a series.
        (
            "Star Atlas: Volume 3 Dragons",
            "Star Atlas",
            "chooseBook listingTitle authors",
        ),
        (
            "Star Atlas: Dragons 3",
            "Star Atlas: Dragons",
            "chooseBook listingTitle authors",
        ),
        (
            "竜の巣穴 : 地底の記録 3",
            "竜の巣穴",
            "chooseBook listingTitle authors",
        ),
        (
            "冒険の書 : 地底の国 3 竜の国",
            "冒険の書",
            "chooseBook listingTitle authors",
        ),
        // It numbers the book itself when no subtitle parts it from the title, or none names a
        // series.
        ("星の海 魔法の国 3", "星の海", "other"),
        ("北文庫 星の海―3", "星の海", "other"),
        // A page may leave out the number of a first volume, not which of two volumes it sells.
        (
            "設計 入門",
            "設計入門 1",
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            "Windows 11",
            "Windows 11 上",
            "chooseBook similarTitle authors",
        ),
    ] {
        let page = json!({"title":listed,"authors":["山田 太郎"]});
        let books = json!([{"id":"b","title":stored,"authors":["山田 太郎"]}]);
        assert_eq!(
            explained("inspect", page, books),
            expected,
            "{listed} / {stored}"
        );
    }
}

#[test]
fn a_writer_is_read_past_a_role_a_life_span_or_a_script() {
    for (page, books, expected) in [
        (
            json!({"title":"星の設計","authors":["山田 太郎,1950-"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎,1805-1859"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["佐藤 花子,1950-"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎 編"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎(編集)"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["佐藤 花子 編"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["佐藤 花子(編集)"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎","ほか"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            // A page that credits only the others names nobody, as one without a credit.
            json!({"title":"星の設計","authors":["その他"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "insufficientEvidence title",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["その他"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎(原名)"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 次郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title partialAuthors",
        ),
        (
            json!({"title":"星の設計","authors":["やまだ たろう"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["フランク・ハーバート"]}),
            json!([{"id":"b","title":"星の設計","authors":["Herbert, Frank"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["チャールズ・ディケンズ"]}),
            json!([{"id":"b","title":"星の設計","authors":["Dickens, Charles"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["ジョージ・オーウェル"]}),
            json!([{"id":"b","title":"星の設計","authors":["Orwell, George"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["ジェイン・オースティン"]}),
            json!([{"id":"b","title":"星の設計","authors":["Austen, Jane"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["ジョージ・オーウェル"]}),
            json!([{"id":"b","title":"星の設計","authors":["Christie, Agatha"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["さくら・ももこ"]}),
            json!([{"id":"b","title":"星の設計","authors":["Sakura, Momoko"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["H・G・エーヴェルス"]}),
            json!([{"id":"b","title":"星の設計","authors":["Ewers,H.G,1930-"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["フランク・ハーバート"]}),
            json!([{"id":"b","title":"星の設計","authors":["Miller, Henry"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計","authors":["チャールズ・ディケンズ"]}),
            json!([{"id":"b","title":"星の設計","authors":["Hugo, Victor"]}]),
            "other",
        ),
        (
            // Another writer in the same script does not rule out the one in Latin letters.
            json!({"title":"星の設計","authors":["ジョージ・オーウェル"]}),
            json!([{"id":"b","title":"星の設計","authors":["Orwell, George","カール・セーガン"]}]),
            "chooseBook title",
        ),
        (
            // Whom a store lists without a role may be the one person both sides credit.
            json!({"title":"星の設計","authors":["佐藤 花子"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎","佐藤 花子"],
                "authorRoles":[{"name":"佐藤 花子","role":"監修"}]}]),
            "chooseBook title partialAuthors",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn a_publication_confirms_neither_another_editions_title_nor_a_title_ending_alike() {
    for (page, books, expected) in [
        (
            json!({"title":"天体の作法","authors":[],"details":{"publisher":"東社","publishedOn":"2024-05-10"}}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"editions":[{"id":"one","owned":true,"isbns":["9784873119038"],"details":{"publisher":"西社","publishedOn":"2020-01-10"},"alternates":[{"isbn":"9784873119038","title":"天体の作法","authors":[]}]},{"id":"two","owned":true,"isbns":["9784873119045"],"details":{"publisher":"東社","publishedOn":"2024-05-10"}}]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"天体の作法","authors":["山田 太郎"],"details":{"publisher":"東社","publishedOn":"2024-05-10"}}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"],"editions":[{"id":"one","owned":true,"isbns":["9784873119038"],"details":{"publisher":"西社","publishedOn":"2020-01-10"},"alternates":[{"isbn":"9784873119038","title":"天体の作法","authors":["山田 太郎"]}]},{"id":"two","owned":true,"isbns":["9784873119045"],"details":{"publisher":"東社","publishedOn":"2024-05-10"}}]}]),
            "b/two title authors inferredBook publisher sameDay inferredEdition",
        ),
        (
            json!({"title":"ネコの物語","authors":["山田 太郎"],"details":{"publisher":"東社","publishedOn":"2024-05-10"}}),
            json!([{"id":"b","title":"空と月とネコの物語","authors":["山田 太郎"],"editions":[{"id":"one","owned":true,"isbns":["9784873119038"],"details":{"publisher":"東社","publishedOn":"2024-05-10"}}]}]),
            "other",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}

#[test]
fn a_reissue_in_a_paperback_collection_is_another_edition_of_the_book() {
    let books = json!([{"id":"work","title":"図録","authors":["山田太郎"],"wanted":false,"editions":[
        {"id":"old","label":"1972年版","owned":true,"isbns":[],"details":{"publisher":"南社"}}]}]);
    let page = |title: &str, authors: Value, publisher: &str, date: &str| {
        json!({"title":title,"authors":authors,"isbns":["9780306406157"],
            "details":{"publisher":publisher,"publishedOn":date}})
    };
    let one = json!(["山田 太郎"]);
    let two = json!(["山田 太郎", "佐藤花子"]);
    for (title, authors, publisher, date, expected) in [
        ("図録", &one, "北社", "2023-10-10", "otherEdition"),
        ("図録", &two, "北社", "2023-10-10", "otherEdition"),
        (
            "図録 北学芸文庫",
            &one,
            "北社",
            "2023-10-10",
            "otherEdition",
        ),
        (
            "図録 (北学芸文庫)",
            &one,
            "北社",
            "2023-10-10",
            "otherEdition",
        ),
        (
            "図録 （北学芸文庫 ア34-3）",
            &two,
            "北社",
            "2023-10-10",
            "otherEdition",
        ),
        (
            "図録 続編 北学芸文庫",
            &one,
            "北社",
            "2023-10-10",
            "unowned",
        ),
        ("図録 (発展編)", &one, "北社", "2023-10-10", "unowned"),
        ("図録 2 北学芸文庫", &one, "北社", "2023-10-10", "unowned"),
        (
            "図録 北学芸文庫",
            &json!(["別人"]),
            "北社",
            "2023-10-10",
            "unowned",
        ),
        ("図録 北学芸文庫", &two, "北社", "1970-10-10", "unowned"),
        (
            "図録 アニメコミックス",
            &one,
            "北社",
            "2023-10-10",
            "unowned",
        ),
    ] {
        let mut page = page(title, authors.clone(), publisher, date);
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["ownership"], expected, "{title} {found}");
        page["workReferences"] = json!([{"kind":"amazonAsin","value":"B0TESTREF1"}]);
        let found = request("inspect", page, books.clone());
        assert_eq!(
            found["ownership"], expected,
            "{title} with a reference {found}"
        );
    }
    let found = request("purchase", page("図録", two, "北社", "2023-10-10"), books);
    assert_eq!(found["decision"]["kind"], "chooseBook");
}

#[test]
fn a_listing_with_its_own_name_after_the_maker_and_title_is_another_book() {
    let books = |identifiers: Value| {
        json!([{"id":"core","title":"架空RPG","authors":[],"wanted":false,"editions":[
            {"id":"copy","label":"日本語版","owned":true,"isbns":[],"identifiers":identifiers,
             "details":{"publisher":"北出版"}}]}])
    };
    let known = json!([{"kind":"amazonAsin","value":"B0TESTCORE"}]);
    let page = |title: &str| json!({"title":title,"identifiers":[{"kind":"amazonAsin","value":"B0TESTNEW1"}]});
    for (title, expected) in [
        ("北出版 架空RPG ブラック・クローム", "unowned"),
        ("北出版 架空RPG 上級ルールブック", "unowned"),
        ("北出版 架空RPG ルールブック", "undetermined"),
        ("北出版 架空RPG 日本語版", "undetermined"),
        ("北出版 架空RPG ボードゲーム", "undetermined"),
        ("北出版 架空RPG 多面体ダイス付き", "undetermined"),
        ("北出版 架空RPG 完全日本語", "undetermined"),
        ("北出版 架空RPG 第2刷", "undetermined"),
        ("北出版 架空RPG 黒い街 日本語版", "unowned"),
        ("北出版 架空RPG HJ1234", "undetermined"),
        ("北出版 架空RPG", "undetermined"),
        ("南出版 架空RPG ブラック・クローム", "undetermined"),
    ] {
        let found = request("inspect", page(title), books(known.clone()));
        assert_eq!(found["ownership"], expected, "{title} {found}");
    }
    let title = "北出版 架空RPG ブラック・クローム";
    let found = request("inspect", page(title), books(json!([])));
    assert_eq!(found["ownership"], "undetermined");
    let found = request("purchase", page(title), books(known));
    assert_eq!(found["decision"]["kind"], "chooseBook");
}

#[test]
fn a_reference_admits_a_collection_name_after_the_subtitle_of_the_same_volume() {
    let books = json!([{"id":"first","title":"架空選集 : 物語の街 (上)","volume":"上","authors":["山田太郎"],
        "wanted":false,"editions":[{"id":"paper","owned":false,"wanted":true,"isbns":["9780306406157"]}]}]);
    for (title, expected) in [
        (
            "架空選集(上) ―物語の街― 物語ファイル (北文庫)",
            json!("first"),
        ),
        ("架空選集(下) ―物語の街― 物語ファイル (北文庫)", Value::Null),
        ("架空選集(上) ―海の街― 物語ファイル (北文庫)", Value::Null),
        ("架空選集(上) ―物語の街― ガイドブック (北文庫)", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田 太郎"],
            "identifiers":[{"kind":"amazonAsin","value":"B0TESTNEW1"}],
            "workReferences":[{"kind":"ean","value":"9780306406157"}]});
        let found = request("inspect", page, books.clone());
        assert_eq!(found["bookId"], expected, "{title} {found}");
    }
}

#[test]
fn a_format_link_recognizes_a_complete_subtitle_after_the_volume_without_a_separator() {
    let print = "架空選集(下) 物語の街 (北文庫 7-18)";
    let paper = json!([{"id":"print","title":print,"volume":"下","authors":["山田"],
        "wanted":false,"editions":[{"id":"p","owned":false,"wanted":true,"isbns":["9780306406157"]}]}]);
    let kindle = json!([{"id":"ebook","title":"架空選集(下) : 物語の街 : 物語ファイル (北文庫)",
        "volume":"下","partTitle":"物語の街 : 物語ファイル","authors":["山田"],"wanted":false,
        "editions":[{"id":"e","owned":false,"wanted":true,"isbns":[],
            "workReferences":[{"kind":"amazonAsin","value":"0306406152"}]}]}]);
    let page = json!({"title":"架空選集(下) ―物語の街― 物語ファイル (北文庫)","authors":["山田"],
        "identifiers":[{"kind":"amazonAsin","value":"B0TESTNEW1"}],"workIsbns":["9780306406157"]});
    let found = request("inspect", page, paper);
    assert_eq!(found["editionId"], "p", "{found}");
    assert_eq!(found["wanted"], true);
    for (title, wanted) in [
        (print, true),
        ("架空選集(上) 物語の街 (北文庫 7-17)", false),
        ("架空選集(下) 物語の海 (北文庫 7-18)", false),
        ("架空選集(下) 物語の (北文庫 7-18)", false),
        ("架空選集(下) 物語の街 別冊 (北文庫 7-18)", false),
    ] {
        let page = json!({"title":title,"authors":["山田"],"isbns":["9780306406157"]});
        let found = request("inspect", page, kindle.clone());
        assert_eq!(found["wanted"], wanted, "{title}: {found}");
    }
}

/// The record links the ISBN the page is another format of, or the page's own product number.
#[test]
fn a_format_link_holds_when_one_title_gives_the_other_with_words_of_its_own() {
    let asin = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    for (listed, stored, part, expected) in [
        ("竜の巣穴", "星の設計", json!("竜の巣穴"), "b/e"),
        (
            "星の設計入門",
            "星の設計 改訂版 入門 北文庫",
            json!(null),
            "b/e",
        ),
        // The page states a revision the record does not.
        (
            "星の設計 改訂版 入門 北文庫",
            "星の設計入門",
            json!(null),
            "b",
        ),
    ] {
        let mut book = json!({"id":"b","title":stored,"partTitle":part,"authors":["山田 太郎"],
            "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]});
        let mut page = json!({"title":listed,"authors":["山田 太郎"],"identifiers":asin,
            "workIsbns":["9780306406157"]});
        for reverse in [false, true] {
            if reverse {
                book["editions"][0]["workReferences"] = asin.clone();
                page["workIsbns"] = json!([]);
            }
            for action in ["inspect", "purchase"] {
                assert_eq!(
                    verdict(action, page.clone(), json!([book])),
                    expected,
                    "{action} {listed} / {stored}, reverse: {reverse}"
                );
            }
        }
    }
}

#[test]
fn a_collection_name_after_the_title_leaves_the_edition_to_the_other_facts() {
    let books = |label: Value, details: Value| {
        json!([{"id":"work","title":"図録","authors":["山田太郎"],"wanted":false,"editions":[
            {"id":"old","label":label,"owned":true,"isbns":[],"details":details}]}])
    };
    let page = |title: &str, authors: Value, publisher: &str| {
        json!({"title":title,"authors":authors,"isbns":["9780306406157"],
            "details":{"publisher":publisher,"publishedOn":"2023-10-10"}})
    };
    let one = json!(["山田太郎"]);
    let dated = json!({"publisher":"南社","publishedOn":"1972-05-01"});
    for (label, details) in [
        (json!("1972年版"), json!({"publisher":"南社"})),
        (Value::Null, dated.clone()),
        (Value::Null, json!({"publisher":"南社"})),
    ] {
        for publisher in ["北社", "南社"] {
            let books = books(label.clone(), details.clone());
            let plain = request(
                "inspect",
                page("図録", one.clone(), publisher),
                books.clone(),
            );
            for name in [
                "北学芸文庫",
                "北新書",
                "北選書",
                "北叢書",
                "北ブックス",
                "北ライブラリー",
            ] {
                for title in [
                    format!("図録 {name}"),
                    format!("図録 ({name})"),
                    format!("図録 {name} 12"),
                ] {
                    let page = page(&title, one.clone(), publisher);
                    let found = request("inspect", page, books.clone());
                    assert_eq!(found["bookId"], "work", "{title} {publisher} {found}");
                    assert_eq!(found["ownership"], plain["ownership"], "{title} {found}");
                }
            }
        }
    }
    // Names that cannot be compared tell of no reissue either.
    for (credited, publisher, writers) in [
        (one, "北社", Some("authors")),
        (
            json!(["山田太郎", "佐藤花子"]),
            "北社",
            Some("partialAuthors"),
        ),
        (json!(["山田太郎", "佐藤花子"]), "南社", None),
        (json!(["ヤマダ・タロウ"]), "北社", None),
        (json!([]), "北社", None),
    ] {
        let page = page("図録 北ライブラリー", credited, publisher);
        let found = request("inspect", page.clone(), books(Value::Null, dated.clone()));
        let expected = writers.map_or(Value::Null, |reason| {
            json!(["listingTitle", reason, "inferredBook"])
        });
        assert_eq!(found["reasons"], expected, "{page} {found}");
        assert_eq!(found["bookId"].is_string(), writers.is_some(), "{found}");
    }
}
