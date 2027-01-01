//! What a change writes, and what it asks the user first.
use super::{catalog, decide, explained, request};
use serde_json::{Value, json};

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
