use book_props_vault::{
    Admission, ChangeRequest, ExpiryRequest, ReconcileRequest, admits, conflicting_predecessors,
    expired_receipts, plan_change, reconcile,
};
use serde_json::{Value, json};

const NOW: i64 = 1_764_115_200_000; // 2025-11-26T00:00:00.000Z
const DAY: i64 = 24 * 60 * 60 * 1000;
const CLIENT: &str = "38605c33-2b34-44ae-8e19-83b319e93a61";
const REQUEST: &str = "037516ec-8d03-4db4-a13b-1062fbaad566";
const HASH: &str = "70f4fc2bf7dcb3ebdaab9093c735fae0e2a7250b910a7eea5754f77bfba64574";

fn key(issued_at: Value) -> Value {
    json!({ "clientId": CLIENT, "requestId": REQUEST, "issuedAt": issued_at })
}

fn receipt(input_hash: &str, book_id: &str) -> Value {
    json!({ "requestId": REQUEST, "clientId": CLIENT, "inputHash": input_hash,
        "bookId": book_id, "editionId": "first" })
}

fn book(receipts: Value, pending_move: bool) -> Value {
    let mut book = json!({ "id": "book", "title": "設計入門", "authors": ["山田 太郎"],
        "wanted": true,
        "editions": [
            {"id": "first", "label": "初版", "owned": true, "isbns": ["9780306406157"],
             "details": {"publisher": "技術社"}},
            {"id": "second", "label": "改訂新版", "owned": false, "isbns": ["9780201633610"]}
        ],
        "appliedPurchases": receipts });
    if pending_move {
        book["pendingMove"] =
            json!({"editionId": "first", "destinationId": "other", "digest": "0".repeat(64)});
    }
    book
}

fn change(
    action: &str,
    product: Value,
    books: Value,
    purchase: Option<Value>,
    expected: Option<&str>,
) -> Value {
    let mut request = json!({
        "catalog": { "action": action, "product": product, "books": books },
        "now": NOW, "newBookId": "new-book", "newEditionId": "new-edition",
    });
    if let Some(purchase) = purchase {
        request["purchase"] = purchase;
        request["inputHash"] = json!(HASH);
    }
    if let Some(expected) = expected {
        request["expected"] = json!(expected);
    }
    let request: ChangeRequest = serde_json::from_value(request).expect("decode change request");
    serde_json::to_value(plan_change(&request)).expect("encode change plan")
}

fn purchase(product: Value, books: Value, expected: Option<&str>) -> Value {
    change("purchase", product, books, Some(key(json!(NOW))), expected)
}

#[test]
fn recording_a_format_replaces_its_reference_without_claiming_the_other_formats() {
    let mut books = json!([book(json!([]), false)]);
    books[0]["editions"][0]["workReferences"] = json!([{"kind":"amazonAsin","value":"0131103628"}]);
    let product = json!({"isbns":["9780306406157","9780131103627"],
        "workIsbns":["0-13-110362-8","9780804429573"],
        "workReferences":[{"kind":"amazonAsin","value":" b0abcdef12 "}]});
    let result = purchase(product, books, None);
    let saved = &result["change"]["edition"];
    assert_eq!(saved["isbns"], json!(["9780306406157", "9780131103627"]));
    assert_eq!(
        saved["workReferences"],
        json!([
            {"kind":"amazonAsin","value":"B0ABCDEF12"},
            {"kind":"ean","value":"9780804429573"}
        ])
    );
    assert!(saved.get("identifiers").is_none());
}

/// A book with one unowned edition holding the codes, and `references` to other formats.
fn formats(isbns: Value, identifiers: Value, references: Value) -> Value {
    json!([{"id": "book", "title": "混沌ロマンス", "authors": [], "wanted": false,
        "editions": [{"id": "held", "owned": false, "isbns": isbns, "identifiers": identifiers,
            "workReferences": references, "details": {}}],
        "appliedPurchases": []}])
}

#[test]
fn a_purchase_keeps_each_other_format_once_and_drops_the_formats_the_edition_is() {
    let ean = json!({"kind": "ean", "value": "9784915512377"});
    let asin = json!({"kind": "amazonAsin", "value": "4915512371"});
    let kindle = json!({"kind": "amazonAsin", "value": "B0D1KINDLE"});
    let written = |books: Value, product: Value| {
        let result = purchase(product, books, None);
        assert_eq!(result["kind"], "write", "{result}");
        result["change"]["edition"]["workReferences"].clone()
    };
    let as_kindle = |references: Value| json!({"title": "混沌ロマンス", "identifiers": [kindle], "workReferences": references});
    // The EAN of an ISBN-13 and the ASIN of its ISBN-10 name one paper book, either way round.
    let stored_asin = formats(json!([]), json!([kindle]), json!([asin]));
    assert_eq!(written(stored_asin, as_kindle(json!([ean]))), json!([asin]));
    let stored_ean = formats(json!([]), json!([kindle]), json!([ean]));
    assert_eq!(
        written(stored_ean.clone(), as_kindle(json!([asin]))),
        json!([ean])
    );
    let product = json!({"title": "混沌ロマンス", "identifiers": [kindle],
        "workIsbns": ["4915512371"]});
    assert_eq!(written(stored_ean, product), json!([ean]));
    // An older note may hold one format twice, or the edition's own code; a write keeps neither.
    let redundant = formats(json!([]), json!([kindle]), json!([kindle, ean, asin]));
    assert_eq!(written(redundant, as_kindle(json!([]))), json!([ean]));
    // A reference the edition's own ISBN or ASIN names is dropped by key.
    let own_isbn = formats(json!(["9784915512377"]), json!([]), json!([asin]));
    let paper = json!({"title": "混沌ロマンス", "isbns": ["4915512371"]});
    assert_eq!(written(own_isbn, paper), Value::Null);
    let own_asin = formats(json!([]), json!([asin]), json!([ean]));
    let listed = json!({"title": "混沌ロマンス", "identifiers": [asin]});
    assert_eq!(written(own_asin, listed), Value::Null);
}

#[test]
fn a_magazine_or_legacy_book_code_is_no_reference_and_nothing_is_written() {
    let kindle = json!({"kind": "amazonAsin", "value": "B0D1KINDLE"});
    let books = formats(json!([]), json!([kindle]), json!([]));
    for code in [
        json!({"kind": "magazine", "value": "12345"}),
        json!({"kind": "legacyBook", "value": "0095-200412-3104"}),
    ] {
        let product = json!({"title": "混沌ロマンス", "identifiers": [kindle],
            "workReferences": [{"kind": "ean", "value": "9784915512377"}, code]});
        let result = purchase(product, books.clone(), None);
        assert_eq!(result["kind"], "needsInput", "{code}");
        assert_eq!(
            result["outcome"]["decision"],
            json!({"kind": "invalidIdentifier", "identifierKind": code["kind"],
                "input": code["value"]})
        );
    }
}

#[test]
fn a_purchase_key_is_accepted_only_when_well_formed_and_issued_within_the_last_day() {
    let admitted = |action: &str, purchase: Option<Value>| {
        let mut request = json!({ "action": action, "now": NOW });
        if let Some(purchase) = purchase {
            request["purchase"] = purchase;
        }
        let request: Admission = serde_json::from_value(request).expect("decode admission");
        admits(&request)
    };
    assert!(admitted("purchase", Some(key(json!(NOW)))));
    assert!(admitted("purchase", Some(key(json!(NOW - DAY)))));
    assert!(!admitted("purchase", Some(key(json!(NOW - DAY - 1)))));
    assert!(!admitted("purchase", Some(key(json!(NOW + 1)))));
    assert!(!admitted("purchase", Some(key(json!(NOW as f64 - 0.5)))));
    assert!(!admitted("purchase", Some(key(Value::Null))));
    assert!(!admitted("purchase", Some(key(json!(1.0e300)))));
    assert!(!admitted("purchase", None));
    let uppercase =
        json!({ "clientId": CLIENT.to_uppercase(), "requestId": REQUEST, "issuedAt": NOW });
    assert!(!admitted("purchase", Some(uppercase)));
    let version_zero = json!({ "clientId": CLIENT, "requestId": "037516ec-8d03-0db4-a13b-1062fbaad566", "issuedAt": NOW });
    assert!(!admitted("purchase", Some(version_zero)));
    let other_variant = json!({ "clientId": CLIENT, "requestId": "037516ec-8d03-4db4-c13b-1062fbaad566", "issuedAt": NOW });
    assert!(!admitted("purchase", Some(other_variant)));
    assert!(admitted("setWish", None));
    assert!(admitted("inspect", Some(key(Value::Null))));
}

#[test]
fn a_retried_purchase_replays_its_receipt_and_different_contents_conflict() {
    let product = json!({"isbns": ["9780306406157"]});
    let applied = purchase(
        product.clone(),
        json!([book(json!([receipt(HASH, "book")]), false)]),
        None,
    );
    assert_eq!(
        applied,
        json!({"kind": "replayed", "bookId": "book", "editionId": "first"})
    );
    let changed = purchase(
        product.clone(),
        json!([book(json!([receipt(&"0".repeat(64), "book")]), false)]),
        None,
    );
    assert_eq!(changed, json!({"kind": "conflict"}));
    let mut other = book(json!([receipt(HASH, "other")]), false);
    other["id"] = json!("other");
    other["editions"] = json!([]);
    let twice = purchase(
        product.clone(),
        json!([book(json!([receipt(HASH, "book")]), false), other]),
        None,
    );
    assert_eq!(twice, json!({"kind": "conflict"}));

    let reconciled = |books: Value| {
        let request: ReconcileRequest = serde_json::from_value(
            json!({ "purchase": key(json!(NOW)), "inputHash": HASH, "books": books }),
        )
        .expect("decode reconcile request");
        serde_json::to_value(reconcile(&request)).expect("encode reconciliation")
    };
    assert_eq!(
        reconciled(json!([book(json!([receipt(HASH, "book")]), false)]))["kind"],
        "replayed"
    );
    assert_eq!(
        reconciled(json!([book(
            json!([receipt(&"0".repeat(64), "book")]),
            false
        )])),
        json!({"kind": "conflict"})
    );
    assert_eq!(
        reconciled(json!([book(json!([]), false)])),
        json!({"kind": "unknown"})
    );
    let mut other_request = receipt(HASH, "book");
    other_request["requestId"] = json!("137516ec-8d03-4db4-a13b-1062fbaad566");
    assert_eq!(
        reconciled(json!([book(json!([other_request]), false)])),
        json!({"kind": "unknown"})
    );
}

#[test]
fn a_pending_move_blocks_changes_but_the_first_read_still_answers_a_replay() {
    let product = json!({"isbns": ["9780306406157"]});
    let receipts = json!([receipt(HASH, "book")]);
    assert_eq!(
        purchase(product.clone(), json!([book(receipts.clone(), true)]), None)["kind"],
        "replayed"
    );
    assert_eq!(
        purchase(product.clone(), json!([book(receipts, true)]), Some("[]")),
        json!({"kind": "unavailable"})
    );
    assert_eq!(
        purchase(product, json!([book(json!([]), true)]), None),
        json!({"kind": "unavailable"})
    );
}

#[test]
fn the_first_read_observes_inspections_and_asks_before_ambiguous_changes() {
    let books = json!([book(json!([]), false)]);
    let inspected = change(
        "inspect",
        json!({"isbns": ["9780306406157"]}),
        books.clone(),
        None,
        None,
    );
    assert_eq!(inspected["kind"], "observed");
    assert_eq!(inspected["outcome"]["editionId"], "first");
    let unknown = change(
        "clearWish",
        json!({"isbns": ["9780262033848"]}),
        books.clone(),
        None,
        None,
    );
    assert_eq!(unknown["kind"], "observed");
    assert_eq!(unknown["outcome"]["bookId"], Value::Null);
    let ambiguous = purchase(
        json!({"title": "設計入門", "authors": ["山田 太郎"], "isbns": ["9780262033848"]}),
        books,
        None,
    );
    assert_eq!(ambiguous["kind"], "needsInput");
    assert_eq!(ambiguous["outcome"]["decision"]["kind"], "chooseEdition");
}

#[test]
fn a_new_purchase_creates_a_book_with_its_edition_and_receipt() {
    let product = json!({
        "title": "\u{feff} 新しい本\u{3000}", "authors": ["著者"], "isbns": ["978-0-262-03384-8"],
        "label": "", "details": {"publisher": "出版社", "cover": ""}
    });
    let mut planned = purchase(product.clone(), json!([]), None);
    let revision = planned["revision"].as_str().expect("revision");
    assert_eq!(purchase(product, json!([]), Some(revision)), planned);
    planned.as_object_mut().expect("write").remove("revision");
    let edition = json!({"id": "new-edition", "owned": true, "wanted":false, "isbns": ["9780262033848"],
        "publisher": "出版社"});
    let applied = json!({"requestId": REQUEST, "clientId": CLIENT, "inputHash": HASH,
        "appliedAtMs": NOW, "bookId": "new-book", "editionId": "new-edition"});
    assert_eq!(
        planned,
        json!({
            "kind": "write",
            "bookId": "new-book",
            "editionId": "new-edition",
            "change": {"wanted": false, "edition": edition, "receipt": applied},
            "newBook": {"id": "new-book", "title": "新しい本", "authors": ["著者"], "wanted": false,
                "editions": [edition], "appliedPurchases": [applied]}
        })
    );
    let wish = change(
        "setWish",
        json!({"title": "欲しい本", "authors": ["誰か"]}),
        json!([]),
        None,
        None,
    );
    assert_eq!(wish["newBook"]["wanted"], false);
    assert_eq!(
        wish["newBook"]["editions"],
        json!([{
            "id":"new-edition","owned":false,"wanted":true,"isbns":[]
        }])
    );
    assert_eq!(wish["editionId"], "new-edition");
}

#[test]
fn a_wish_keeps_the_isbn_of_its_page_as_an_unowned_edition_without_a_purchase() {
    let product = json!({"title": "欲しい本", "authors": ["誰か"], "isbns": ["978-0-262-03384-8"],
        "details": {"publisher": "出版社", "purchasedOn": "2025-11-25", "purchasedFrom": "書店"}});
    let wish = change("setWish", product.clone(), json!([]), None, None);
    let edition = json!({"id": "new-edition", "owned": false, "wanted":true, "isbns": ["9780262033848"],
        "publisher": "出版社"});
    assert_eq!(wish["editionId"], "new-edition");
    assert_eq!(wish["change"], json!({"wanted": false, "edition": edition}));
    assert_eq!(wish["newBook"]["editions"], json!([edition]));

    let stored = json!([{"id": "book", "title": "別の書名", "authors": ["別の名"], "wanted": false,
        "editions": [{"id": "new-edition", "owned": false, "wanted":true, "isbns": ["9780262033848"]}],
        "appliedPurchases": []}]);
    let again = change("setWish", product.clone(), stored.clone(), None, None);
    assert_eq!(again["kind"], "observed");
    assert_eq!(again["outcome"]["bookId"], "book");
    assert_eq!(again["outcome"]["wanted"], true);
    let bought = purchase(product, stored, None);
    assert_eq!(bought["bookId"], "book");
    assert_eq!(bought["change"]["wanted"], false);
    assert_eq!(bought["change"]["edition"]["owned"], true);
    assert_eq!(bought["change"]["edition"]["purchasedOn"], "2025-11-25");
}

#[test]
fn a_new_edition_takes_the_identifiers_of_its_page_without_an_ean_repeating_its_isbn() {
    let product = json!({"title": "欲しい本", "authors": ["誰か"], "isbns": ["978-0-262-03384-8"],
    "identifiers": [
        {"kind": "ean", "value": "9780262033848"},
        {"kind": "amazonAsin", "value": "b0abcdef12"},
        {"kind": "magazine", "value": "12345"},
        {"kind": "magazine", "value": "123-45"}
    ]});
    let wish = change("setWish", product, json!([]), None, None);
    assert_eq!(
        wish["change"]["edition"]["identifiers"],
        json!([
            {"kind": "amazonAsin", "value": "B0ABCDEF12"},
            {"kind": "magazine", "value": "12345"}
        ])
    );
    let plain = change(
        "setWish",
        json!({"title": "欲しい本", "authors": ["誰か"], "isbns": ["9780262033848"]}),
        json!([]),
        None,
        None,
    );
    assert_eq!(plain["change"]["edition"].get("identifiers"), None);
}

#[test]
fn an_edition_named_by_its_asin_keeps_its_identifiers_and_takes_the_missing_ones() {
    let mut books = json!([book(json!([]), false)]);
    books[0]["editions"][1]["identifiers"] = json!([{"kind": "amazonAsin", "value": "B0ABCDEF12"}]);
    let page = json!({"identifiers": [
        {"kind": "amazonAsin", "value": "B0ABCDEF12"},
        {"kind": "ean", "value": "4901234567894"}
    ]});
    let bought = purchase(page.clone(), books.clone(), None);
    assert_eq!(bought["editionId"], "second");
    assert_eq!(
        bought["change"]["edition"]["isbns"],
        json!(["9780201633610"])
    );
    assert_eq!(
        bought["change"]["edition"]["identifiers"],
        json!([
            {"kind": "amazonAsin", "value": "B0ABCDEF12"},
            {"kind": "ean", "value": "4901234567894"}
        ])
    );
    books[0]["wanted"] = json!(false);
    books[0]["editions"][1]["wanted"] = json!(true);
    books[0]["editions"][1]["identifiers"] = page["identifiers"].clone();
    assert_eq!(
        change("setWish", page, books, None, None)["kind"],
        "observed"
    );
}

#[test]
fn a_new_edition_with_an_ean_another_edition_holds_as_its_isbn_is_not_written() {
    let books = json!([book(json!([]), false)]);
    let product = json!({"title": "設計入門", "authors": ["山田 太郎"], "label": "第3版",
        "isbns": ["9780262033848"], "identifiers": [{"kind": "ean", "value": "9780306406157"}]});
    let result = change("setWish", product, books, None, None);
    assert_eq!(result["kind"], "needsInput");
    assert_eq!(result["outcome"]["decision"]["kind"], "conflictingEvidence");
}

#[test]
fn a_wish_change_that_leaves_the_edition_as_stored_writes_nothing() {
    let mut books = json!([book(json!([]), false)]);
    books[0]["wanted"] = json!(false);
    let owned = json!({"isbns": ["9780306406157"]});
    let page = json!({"isbns": ["9780201633610"]});
    assert_eq!(
        change("setWish", owned, books.clone(), None, None)["kind"],
        "observed"
    );
    assert_eq!(
        change("clearWish", page.clone(), books.clone(), None, None)["kind"],
        "observed"
    );
    let added = change("setWish", page.clone(), books.clone(), None, None);
    assert_eq!(added["change"]["edition"]["wanted"], true);
    assert_eq!(added["change"]["edition"]["owned"], false);
    books[0]["editions"][1]["wanted"] = json!(true);
    for action in ["setWish", "cancelOwnership"] {
        let same = change(action, page.clone(), books.clone(), None, None);
        assert_eq!(same["kind"], "observed");
        assert_eq!(same["outcome"]["wanted"], true);
    }
    let mut classified = page;
    classified["classification"] = json!("007.64");
    let filled = change("setWish", classified, books, None, None);
    assert_eq!(filled["change"]["classification"], "007.64");
    assert_eq!(filled["change"]["edition"]["wanted"], true);
}

#[test]
fn unassigned_wishes_are_not_implicitly_attributed_to_an_edition() {
    let books = json!([book(json!([]), false)]);
    let page = json!({"isbns":["9780201633610"]});
    let run = |action| change(action, page.clone(), books.clone(), None, None);
    assert_eq!(run("clearWish")["kind"], "observed");
    assert_eq!(
        run("clearUnspecifiedWish")["change"],
        json!({"wanted":false})
    );
    let assigned = run("setWish");
    assert_eq!(assigned["change"]["wanted"], false);
    assert_eq!(assigned["change"]["edition"]["wanted"], true);
    assert_eq!(run("recordOwnership")["change"]["wanted"], true);
    assert_eq!(purchase(page, books, None)["change"]["wanted"], false);
}

fn wished_pair() -> Value {
    let mut books = json!([book(json!([]), false)]);
    books[0]["wanted"] = json!(false);
    let pair = &mut books[0]["editions"];
    pair[0]["owned"] = json!(false);
    pair[0]["wanted"] = json!(true);
    pair[1]["wanted"] = json!(true);
    pair[1]["label"] = json!("第２版");
    books
}

#[test]
fn only_buying_a_wanted_newer_edition_satisfies_an_older_wish() {
    let books = wished_pair();
    for index in [0, 1] {
        let page = json!({"isbns":books[0]["editions"][index]["isbns"]});
        for action in ["purchase", "recordOwnership", "clearWish"] {
            let plan = change(action, page.clone(), books.clone(), None, None);
            let applied = &plan["change"];
            assert_eq!(applied["edition"]["wanted"], false);
            assert_eq!(applied["edition"]["owned"], action != "clearWish");
            if action == "purchase" && index == 1 {
                assert_eq!(applied["clearedWishes"], json!(["first"]));
            } else {
                assert!(applied.get("clearedWishes").is_none());
            }
        }
    }
    let page = json!({"isbns":["9780201633610"]});
    let mut not_requested = books.clone();
    not_requested[0]["editions"][1]["wanted"] = json!(false);
    assert!(
        purchase(page.clone(), not_requested, None)["change"]
            .get("clearedWishes")
            .is_none()
    );
    let mut archived = books;
    archived[0]["editions"][0]["archivedAt"] = json!("2026-01-02");
    assert!(
        purchase(page, archived, None)["change"]
            .get("clearedWishes")
            .is_none()
    );
}

#[test]
fn an_older_wish_stays_beside_the_same_number_or_when_it_cites_the_number_on_the_page() {
    let page = json!({"title": "設計入門", "authors": ["山田太郎"], "label": "第2版",
        "isbns": ["9780131103627"]});
    let cleared = |books: &Value| {
        let bought = purchase(page.clone(), books.clone(), None);
        assert_eq!(bought["change"]["edition"]["id"], "second", "{bought}");
        bought["change"]["clearedWishes"].clone()
    };
    let mut books = wished_pair();
    assert_eq!(cleared(&books), json!(["first"]));
    let mut cites = books.clone();
    cites[0]["editions"][0]["predecessors"] =
        json!([{"isbn": "9780306406157", "previous": "9780131103627"}]);
    assert_eq!(cleared(&cites), Value::Null);
    for label in ["第2版 特装版", "第2版"] {
        books[0]["editions"][0] = json!({"id": "third", "label": label, "owned": false, "wanted": true,
            "isbns": ["9784873119038"]});
        let by_isbn = json!({"isbns": ["9780201633610"]});
        let bought = purchase(by_isbn, books.clone(), None);
        assert_eq!(bought["change"]["edition"]["id"], "second", "{bought}");
        assert_eq!(bought["change"]["clearedWishes"], Value::Null, "{label}");
    }
}

#[test]
fn a_new_book_or_edition_takes_the_codes_and_the_other_formats_of_its_page() {
    let asin = json!([{"kind": "amazonAsin", "value": "B0ABCDEF12"}]);
    let formats = json!([{"kind": "ean", "value": "9784873119038"}]);
    let page = json!({"title": "未登録の本", "authors": ["佐藤"], "identifiers": asin,
        "workIsbns": ["9784873119038"]});
    let selection = json!({"bookId": "book", "editionId": "new"});
    for selection in [None, Some(selection)] {
        let mut catalog = json!({"action": "purchase", "product": page,
            "books": [book(json!([]), false)]});
        if let Some(selection) = selection {
            catalog["selection"] = selection;
        }
        let request: ChangeRequest = serde_json::from_value(json!({
            "catalog": catalog, "purchase": key(json!(NOW)), "inputHash": HASH,
            "now": NOW, "newBookId": "new-book", "newEditionId": "new-edition",
        }))
        .expect("decode change request");
        let plan = serde_json::to_value(plan_change(&request)).expect("encode change plan");
        let edition = &plan["change"]["edition"];
        assert_eq!(edition["id"], "new-edition", "{plan}");
        assert_eq!(edition["identifiers"], asin, "{plan}");
        assert_eq!(edition["workReferences"], formats, "{plan}");
    }
}

#[test]
fn an_issuer_or_a_month_alone_is_written_to_the_edition_bought() {
    for (key, value) in [
        ("issuers", json!(["南出版 (発売)"])),
        ("publishedMonth", json!("2025-06")),
    ] {
        let page = json!({"isbns": ["9780306406157"], "details": {key: value}});
        let written = purchase(page, json!([book(json!([]), false)]), None);
        assert_eq!(written["change"]["edition"][key], value, "{written}");
    }
}

#[test]
fn a_retry_during_a_move_answers_with_the_book_the_edition_leaves() {
    let mut source = book(json!([receipt(HASH, "book")]), true);
    let mut destination = book(json!([]), false);
    destination["id"] = json!("other");
    let mut third = destination.clone();
    third["id"] = json!("third");
    let replayed = |books: Value| {
        let request: ReconcileRequest = serde_json::from_value(
            json!({"purchase": key(json!(NOW)), "inputHash": HASH, "books": books}),
        )
        .expect("decode reconcile request");
        serde_json::to_value(reconcile(&request)).expect("encode reconciliation")
    };
    let answered = json!({"kind": "replayed", "bookId": "book", "editionId": "first"});
    let conflict = json!({"kind": "conflict"});
    assert_eq!(replayed(json!([source, destination])), answered);
    assert_eq!(replayed(json!([source, destination, third])), conflict);
    let mut twice = destination.clone();
    twice["pendingMove"] = source["pendingMove"].clone();
    assert_eq!(replayed(json!([source, twice])), conflict);
    // A move of another edition does not settle who holds this one.
    source["pendingMove"]["editionId"] = json!("second");
    assert_eq!(replayed(json!([source, destination])), conflict);
}

#[test]
fn dates_do_not_establish_order_and_conflicting_evidence_preserves_wishes() {
    let mut books = wished_pair();
    let page = json!({"isbns":["9780201633610"]});
    let clears = |books: &Value| {
        let bought = purchase(page.clone(), books.clone(), None);
        assert_eq!(bought["change"]["edition"]["owned"], true);
        bought["change"]["clearedWishes"].clone()
    };
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2022-01-01");
    books[0]["editions"][1]["details"] = json!({"publishedOn":"2025-06-01"});
    books[0]["editions"][1]["label"] = json!("新版");
    assert_eq!(clears(&books), Value::Null);
    books[0]["editions"][1]["predecessors"] =
        json!([{"isbn":"9780201633610","previous":"9780306406157"}]);
    assert_eq!(clears(&books), json!(["first"]));
    books[0]["editions"][0]["label"] = json!("第三版");
    books[0]["editions"][1]["label"] = json!("第2版");
    assert_eq!(clears(&books), Value::Null);
    books[0]["editions"][0]["label"] = json!("初版");
    books[0]["editions"][0]["predecessors"] =
        json!([{"isbn":"9780306406157","previous":"9780201633610"}]);
    assert_eq!(clears(&books), Value::Null);
}

#[test]
fn a_write_never_leaves_two_editions_with_one_id() {
    let mut books = json!([book(json!([]), false), book(json!([]), false)]);
    books[1]["id"] = json!("other");
    books[1]["title"] = json!("別の本");
    books[1]["editions"] = json!([{"id": "third", "owned": true, "isbns": ["9780262033848"]}]);
    let unknown = json!({"title": "未登録の本", "authors": ["著者"], "isbns": ["9780131103627"]});
    let stored = json!({"isbns": ["9780201633610"]});
    assert_eq!(
        purchase(unknown.clone(), books.clone(), None)["kind"],
        "write"
    );
    assert_eq!(
        purchase(stored.clone(), books.clone(), None)["kind"],
        "write"
    );
    // The id prepared for a new edition is already taken.
    books[1]["editions"][0]["id"] = json!("new-edition");
    assert_eq!(purchase(unknown, books.clone(), None)["kind"], "conflict");
    // The edition being bought also exists in another book, as during an unfinished move.
    books[1]["editions"][0]["id"] = json!("second");
    assert_eq!(purchase(stored, books, None)["kind"], "conflict");
}

#[test]
fn only_a_previous_isbn_claimed_by_two_books_or_two_editions_is_a_conflict() {
    const PREVIOUS: &str = "9780306406157";
    let citing = json!({"id": "later", "owned": true, "isbns": ["9780201633610"],
        "predecessors": [{"isbn": "9780201633610", "previous": PREVIOUS}]});
    let cited = |id: &str| json!({"id": id, "owned": true, "isbns": [PREVIOUS]});
    let conflicts = |editions: Value, citing_books: &[&str]| {
        let mut shelf = book(json!([]), false);
        shelf["editions"] = editions;
        let citations: Vec<Value> = citing_books
            .iter()
            .map(|id| json!({"bookId": id, "previous": PREVIOUS}))
            .collect();
        let request = json!({"books": [shelf], "citations": citations});
        conflicting_predecessors(&request.to_string()).expect("decode citation request")
    };
    let none: [&str; 0] = [];
    assert_eq!(conflicts(json!([]), &["book"]), none);
    assert_eq!(conflicts(json!([cited("old"), citing]), &["book"]), none);
    assert_eq!(conflicts(json!([citing, cited("old")]), &["book"]), none);
    // Reported once, however many proposals repeat it.
    assert_eq!(
        conflicts(json!([cited("old")]), &["other", "other"]),
        [PREVIOUS]
    );
    assert_eq!(conflicts(json!([]), &["book", "other"]), [PREVIOUS]);
    assert_eq!(
        conflicts(json!([citing, cited("old"), cited("copy")]), &["book"]),
        [PREVIOUS]
    );
}

#[test]
fn a_change_in_which_wishes_would_be_removed_conflicts_before_writing() {
    let mut books = wished_pair();
    let page = json!({"isbns":["9780201633610"]});
    let original = purchase(page.clone(), books.clone(), None);
    let expected = original["revision"].as_str().expect("revision");
    for index in [0, 1] {
        books[0]["editions"][index]["wanted"] = json!(false);
        assert_eq!(
            purchase(page.clone(), books.clone(), Some(expected))["kind"],
            "conflict"
        );
        books[0]["editions"][index]["wanted"] = json!(true);
    }
    books[0]["editions"][1]["label"] = json!("増補版");
    assert_eq!(purchase(page, books, Some(expected))["kind"], "conflict");
}

#[test]
fn an_edition_word_in_a_store_title_labels_the_edition_it_records() {
    let owned = json!([{"id": "book",
        "title": "体系的に学ぶ安全なWebアプリケーションの作り方 : 脆弱性が生まれる原理と対策の実践",
        "authors": ["徳丸 浩"], "wanted": false, "appliedPurchases": [],
        "editions": [{"id": "second", "label": "第2版", "owned": true, "isbns": ["9784797393163"]}]}]);
    let third = json!({
        "title": "体系的に学ぶ 安全なWebアプリケーションの作り方 第3版 脆弱性が生まれる原理と対策の実践",
        "authors": ["徳丸 浩"], "isbns": ["9784815631338"]});
    let wish = change("setWish", third, owned, None, None);
    assert_eq!(wish["bookId"], "book");
    assert_eq!(
        wish["change"],
        json!({"wanted": false, "edition": {"id": "new-edition", "owned": false, "wanted":true,
            "isbns": ["9784815631338"], "label": "第3版"}})
    );

    for (title, label) in [
        ("ビジュアル情報処理［改訂新版］", Some("改訂新版")),
        ("［改訂新版］SQL実践入門", Some("改訂新版")),
        ("【第３版】設計入門", Some("第3版")),
        ("入門 第二版 統計学", Some("第二版")),
        ("設計入門 改版", Some("改版")),
        ("設計入門【小冊子付き限定版】", Some("小冊子付き限定版")),
        ("設計入門 完全版", None),
        ("設計入門 劇場版", None),
        ("診療報酬 改訂", None),
        ("［発展編］設計入門", None),
        ("［新版の研究］設計入門", None),
        ("［改訂新版）設計入門", None),
        ("坊っちゃん (上)", None),
        ("初版本の研究", None),
    ] {
        let product = json!({"title": title, "authors": ["著者"], "isbns": ["9780262033848"]});
        let bought = change("recordOwnership", product, json!([]), None, None);
        assert_eq!(
            bought["change"]["edition"]["label"],
            json!(label),
            "{title}"
        );
    }
}

#[test]
fn buying_a_stored_edition_fills_only_blank_values_and_records_the_receipt() {
    let product = json!({"isbns": ["9780201633610", "9780131103627"], "label": "改訂新版",
        "details": {"publisher": "別の社", "purchasedOn": "2025-11-25"}});
    let books = json!([book(json!([]), false)]);
    let first = purchase(product.clone(), books.clone(), None);
    let revision = first["revision"].as_str().expect("revision").to_owned();
    let fresh = purchase(product.clone(), books, Some(&revision));
    assert_eq!(first, fresh);
    assert_eq!(
        fresh["change"]["edition"],
        json!({"id": "second", "owned": true, "wanted":false, "isbns": ["9780201633610", "9780131103627"],
            "publisher": "別の社", "purchasedOn": "2025-11-25"})
    );
    assert_eq!(fresh["change"]["wanted"], false);
    assert_eq!(fresh["change"]["receipt"]["editionId"], "second");
    assert!(fresh.get("newBook").is_none());

    let mut changed = book(json!([]), false);
    changed["wanted"] = json!(false);
    assert_eq!(
        purchase(product, json!([changed]), Some(&revision)),
        json!({"kind": "conflict"})
    );
}

#[test]
fn receipts_expire_seven_days_after_they_were_applied() {
    let request: ExpiryRequest = serde_json::from_value(json!({
        "now": NOW,
        "appliedAtMs": [NOW - 7 * DAY, NOW - 7 * DAY - 1, NOW - 8 * DAY, null],
    }))
    .expect("decode expiry request");
    assert_eq!(
        serde_json::to_value(expired_receipts(&request)).expect("encode expiry"),
        json!({"expired": [false, true, true, false]})
    );
}
