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
fn a_store_listing_is_not_a_substring_search_for_a_volume_or_similar_title() {
    let mut books = catalog();
    books[0]["title"] = json!("設計入門 上");
    for title in ["設計入門 下", "設計入門 上級", "新設計入門 上", "設計入門"]
    {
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
fn an_unlabelled_ean_is_an_earlier_edition_opposite_a_revision_but_a_digital_asin_is_not() {
    let book = |code: Value| {
        json!([{"id": "book", "title": "設計入門", "authors": ["山田 太郎"], "wanted": false,
            "editions": [{"id": "first", "owned": true, "isbns": [], "identifiers": [code]}]}])
    };
    let revised = json!({"title": "設計入門", "authors": ["山田 太郎"], "label": "第2版",
        "isbns": ["9780201633610"]});
    let printed = request(
        "inspect",
        revised.clone(),
        book(json!({"kind": "ean", "value": "4901234567894"})),
    );
    assert_eq!(printed["ownership"], "otherEdition");
    let digital = request(
        "inspect",
        revised,
        book(json!({"kind": "amazonAsin", "value": "B0ABCDEF12"})),
    );
    assert_eq!(digital["ownership"], "unknownEdition");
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
