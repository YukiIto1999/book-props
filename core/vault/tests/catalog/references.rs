//! The editions a page or a record refers to: another format of the book, or its former edition.
use super::{catalog, decide, request, stored_book, verdict};
use serde_json::{Value, json};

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
