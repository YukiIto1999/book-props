//! The numbers that name an edition: ISBN, JAN and ASIN.
use super::{catalog, decide, request};
use book_props_vault::{EditionIdentifier, normalize_isbns, valid_identifier_list};
use serde_json::{Value, json};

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
fn conflicting_isbns_never_change_a_wish_even_on_one_book() {
    let both = json!({ "isbns": ["9780306406157", "9780201633610"] });
    for action in ["clearWish", "setWish", "purchase"] {
        let result = request(action, both.clone(), catalog());
        assert_eq!(result["ownership"], "undetermined");
        assert_eq!(result["bookId"], "book");
        assert_eq!(result["decision"]["kind"], "conflictingEvidence");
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
