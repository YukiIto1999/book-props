use book_props_vault::{
    BibliographyRequest, ChangeRequest, EnrichmentPlan, plan_change, plan_enrichment, plan_review,
};
use serde_json::{Value, json};

const NOW: i64 = 1_764_115_200_000;
const ISBN: &str = "9784873115658";

fn record() -> Value {
    json!({
        "title": "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック",
        "creators": ["Boswell, Dustin", "Foucher, Trevor", "角, 征典"],
        "statement": "Dustin Boswell, Trevor Foucher 著,角征典 訳",
        "publishers": ["オライリー・ジャパン", "オーム社 (発売)"],
        "series": ["THEORY/IN/PRACTICE"],
        "ndc": [{"edition": 9, "number": "007.64"}]
    })
}

fn store_product() -> Value {
    json!({
        "title": "リーダブルコード ―より良いコードを書くためのシンプルで実践的なテクニック (Theory in practice)",
        "authors": ["ダスティン・ボズウェル", "トレバ-・フォシェ", "角 征典（翻訳）"],
        "isbns": ["4873115655"],
        "details": {"publisher": "オライリージャパン"}
    })
}

fn plan(action: &str, product: Value, books: Value, lookup: bool) -> Value {
    let request = json!({
        "catalog": { "action": action, "product": product, "books": books },
        "now": NOW, "newBookId": "new-book", "newEditionId": "new-edition", "lookup": lookup,
    });
    let request: ChangeRequest = serde_json::from_value(request).expect("decode change request");
    serde_json::to_value(plan_change(&request)).expect("encode change plan")
}

/// The stored book a write plan creates, as the runtime reads it back.
fn stored(plan: &Value) -> Value {
    let new_book = &plan["newBook"];
    let edition = &new_book["editions"][0];
    json!({
        "id": new_book["id"], "title": new_book["title"], "authors": new_book["authors"],
        "wanted": new_book["wanted"],
        "editions": [{
            "id": edition["id"], "owned": edition["owned"], "wanted": edition["wanted"], "isbns": edition["isbns"],
            "details": {"publisher": edition["publisher"]}
        }],
        "appliedPurchases": [],
        "authorRoles": new_book["authorRoles"],
        "pendingLookup": plan["pendingLookup"]
    })
}

fn enrich(book: &Value, answers: Value) -> Value {
    let request: BibliographyRequest =
        serde_json::from_value(json!({"book": book, "answers": answers})).expect("decode request");
    serde_json::to_value(plan_enrichment(&request)).expect("encode plan")
}

fn review(book: &Value, answers: Value) -> Value {
    let request: BibliographyRequest =
        serde_json::from_value(json!({"book": book, "answers": answers})).expect("decode request");
    serde_json::to_value(plan_review(&request)).expect("encode revision")
}

#[test]
fn enrichment_and_review_keep_the_same_parts_without_duplication() {
    for (store, catalogue, expected) in [
        ("街（上） (文庫 7)", "街", "街(上)"),
        ("街 (下)", "街 : 港町編", "街 (下) : 港町編"),
        ("街 : 港町編", "街 (下)", "街 (下) : 港町編"),
        ("街 (上) : 城内編", "街 (下) : 港町編", "街 (上) : 城内編"),
        ("街 2 : 港町編", "街 2 : 城内編", "街 2 : 港町編"),
        ("街 2", "街 20", "街 2"),
        ("街 第2版", "街", "街"),
        ("街 第5版 上", "街", "街 第5版 上"),
        ("街 Vol.2 : 港町編", "街", "街 Vol.2 : 港町編"),
        ("街2", "街", "街2"),
        ("青鬼 復讐編", "青鬼 : 異形編", "青鬼 復讐編"),
        ("街 第2巻", "街 2 : 港町編", "街 2 : 港町編"),
        ("街（上）港町編", "街 (上)", "街(上)港町編"),
        ("街 : 港町編 (上)", "街 : 港町編", "街 : 港町編 (上)"),
        ("街 (前)", "街 (前) : 出発", "街 (前) : 出発"),
        ("街 : 港町編", "街", "街 : 港町編"),
        ("街", "街 (後) : 帰還", "街 (後) : 帰還"),
    ] {
        let mut product = store_product();
        product["title"] = json!(store);
        let mut book = stored(&plan("recordOwnership", product, json!([]), true));
        let answers = json!([{"isbn": ISBN, "record":{"title":catalogue,"series":["文庫 ; 7"]}}]);
        let automatic = enrich(&book, answers.clone());
        let proposed = review(&book, answers.clone());
        for change in [&automatic["revision"], &proposed] {
            assert_eq!(
                change.get("title").unwrap_or(&book["title"]),
                expected,
                "{store} / {catalogue}"
            );
        }
        book["title"] = json!(expected);
        assert!(review(&book, answers).get("title").is_none(), "{expected}");
    }
}

#[test]
fn structured_heading_survives_a_missing_part_and_reports_a_different_part() {
    let mut product = store_product();
    product["title"] = json!("設計入門 Vol.2 : 実践編");
    let write = plan("recordOwnership", product, json!([]), true);
    assert_eq!(write["newBook"]["volume"], "Vol.2");
    assert_eq!(write["newBook"]["partTitle"], "実践編");
    let mut book = stored(&write);
    book["volume"] = json!("Vol.2");
    book["partTitle"] = json!("実践編");
    for (volume, part, incoming) in [
        ("Ⅱ", "理論編", "設計入門 Ⅱ : 理論編"),
        ("3", "実践編", "設計入門 3 : 実践編"),
    ] {
        let answers =
            json!([{"isbn":ISBN,"record":{"title":"設計入門","volume":volume,"partTitle":part}}]);
        let auto = enrich(&book, answers.clone());
        for revision in [&auto["revision"], &review(&book, answers)] {
            assert_eq!(revision["titleConflict"], incoming);
            for key in ["title", "volume", "partTitle"] {
                assert!(revision.get(key).is_none());
            }
        }
    }
    let partial = review(
        &book,
        json!([{"isbn":ISBN,"record":{"title":"設計入門","volume":"第2巻"}}]),
    );
    assert!(partial.get("titleConflict").is_none());
    assert!(partial.get("title").is_none());
}

#[test]
fn composite_library_volumes_do_not_raise_false_conflicts() {
    for (title, volume) in [
        ("設計入門 Ⅱ : 実践編", "2 (実践編)"),
        ("設計入門 PART II", "part 2"),
        ("設計入門 BOOK 1 前編 : 基礎", "BOOK1前編 (基礎)"),
    ] {
        let mut product = store_product();
        product["title"] = json!(title);
        let book = stored(&plan("recordOwnership", product, json!([]), true));
        let revision = review(
            &book,
            json!([{"isbn":ISBN,"record":{"title":format!("設計入門. {volume}"),"volume":volume}}]),
        );
        assert!(revision.get("titleConflict").is_none(), "{revision}");
    }
}

#[test]
fn a_series_number_belongs_to_the_isbn_not_the_heading() {
    for (title, volume, series, expected, stored_volume) in [
        ("物語 北文庫 876", None, "北文庫 ; 876", "物語", None),
        (
            "物語 2 北文庫 876",
            None,
            "北文庫 ; 876",
            "物語 2",
            Some("2"),
        ),
        ("物語 2 北文庫 2", None, "北文庫 ; 2", "物語 2", Some("2")),
        (
            "物語 北文庫 2",
            Some("2"),
            "北文庫 ; 2",
            "物語 2",
            Some("2"),
        ),
        ("物語 2", None, "北文庫 ; 2", "物語 2", Some("2")),
        (
            "物語 2 北文庫 ; 876",
            None,
            "北文庫 876",
            "物語 2",
            Some("2"),
        ),
        ("入門 HTML5", None, "HTML ; 5", "入門 HTML5", None),
        (
            "物語 (上) 北文庫 ハ15-5",
            None,
            "北文庫 ; ハ15-5",
            "物語 (上)",
            Some("上"),
        ),
        (
            "物語 北文庫 877",
            None,
            "北文庫 ; 876",
            "物語 北文庫 877",
            None,
        ),
        (
            "物語 南文庫 876",
            None,
            "北文庫 ; 876",
            "物語 南文庫 876",
            None,
        ),
    ] {
        let product = json!({"title":title, "volume":volume, "series":series, "isbns":[ISBN]});
        let plan = plan("recordOwnership", product, json!([]), false);
        let book = &plan["newBook"];
        assert_eq!(book["title"], expected, "{title}");
        assert_eq!(book["volume"], json!(stored_volume), "{title}");
        assert!(book.get("partTitle").is_none(), "{title}");
        assert_eq!(
            book["editions"][0]["series"],
            json!([{"isbn":ISBN,"name":series}])
        );
    }
}

#[test]
fn the_library_can_confirm_an_imprint_after_the_purchase_without_changing_the_volume() {
    let mut product = store_product();
    product["title"] = json!("物語 2 北文庫 876");
    let write = plan("recordOwnership", product, json!([]), true);
    assert_eq!(write["newBook"]["title"], "物語 2 北文庫 876");
    assert_eq!(write["newBook"]["volume"], "2");
    let mut book = stored(&write);
    book["volume"] = write["newBook"]["volume"].clone();
    let answers = json!([{"isbn":ISBN, "record":{
        "title":"物語 北文庫 876", "volume":"2", "series":["北文庫 ; 876"]
    }}]);
    for revision in [
        &enrich(&book, answers.clone())["revision"],
        &review(&book, answers),
    ] {
        assert_eq!(revision["title"], "物語 2");
        assert!(revision.get("titleConflict").is_none());
        assert!(revision.get("volume").is_none());
        assert_eq!(
            revision["editions"][0]["series"],
            json!([{"isbn":ISBN,"name":"北文庫 ; 876"}])
        );
    }
}

#[test]
fn series_numbers_annotations_and_common_subtitles_are_not_volume_fields() {
    for (name, volume, part) in [
        (
            "伝承 : 美術館の収蔵品 (326) (別冊美術 日本のこころ)",
            None,
            None,
        ),
        ("冒険 (ゲーム別冊 (02))", None, None),
        ("冒険 (文庫 42)", None, None),
        ("神話 : 検定公式テキスト 2", None, None),
        ("冒険 シナリオ集3 港町", None, None),
        ("物語 (下) 共通の副題 (文庫 7-12)", Some("下"), None),
        (
            "物語(下) 共通の副題 (冒険ブック 7-12 ガイド)",
            Some("下"),
            None,
        ),
        ("自然解体新書 2", Some("2"), None),
        ("冒険 北文庫 Vol.2", Some("Vol.2"), None),
        ("冒険 北文庫 876", None, None),
        ("冒険 2 北文庫 ハ15-5", Some("2"), None),
        ("冒険 ジャンプコミックス 123", None, None),
        ("冒険 2 北社ノベルス 123", Some("2"), None),
        ("冒険 (下) 北社ノベルズ 34-174", Some("下"), None),
        ("冒険 2 モーニングKC 2685", Some("2"), None),
        ("ジャンプコミックス 2", Some("2"), None),
        ("冒険 コミックス入門 2", Some("2"), None),
        ("冒険 ジャンプコミックス 第2巻", Some("第2巻"), None),
        ("冒険 BOOK 2", Some("2"), None),
        ("物語 第2巻 (文庫 12)", Some("第2巻"), None),
        ("教科書《実践編》[最新版]", None, Some("実践編")),
        ("図録 Vol.04(特典 : 小冊子)", Some("Vol.04"), None),
        ("冒険ルールブック2 (文庫)", Some("2"), None),
        ("冒険3 港町", Some("3"), Some("港町")),
        ("冒険 : 港町〜 2", Some("2"), Some("港町")),
        ("CASE FILE #1 港町", Some("#1"), Some("港町")),
        ("冒険 : 港町 : 下", Some("下"), None),
    ] {
        let mut product = store_product();
        product["title"] = json!(name);
        let book = &plan("recordOwnership", product, json!([]), true)["newBook"];
        assert_eq!(book["volume"], json!(volume), "{name}");
        assert_eq!(book["partTitle"], json!(part), "{name}");
    }
}

#[test]
fn catalogue_fields_do_not_duplicate_a_part_or_reinterpret_an_edition() {
    for (title, volume, expected) in [
        ("冒険 復讐編", "復讐編", Some("復讐編")),
        ("冒険 壱", "1", Some("壱")),
        ("冒険 弐", "2", Some("弐")),
        ("冒険 2018〜2023", "2018-2023", Some("2018-2023")),
        (
            "冒険 令和05年 春期・秋期",
            "令和05年〈春期〉〈秋期〉",
            Some("令和05年〈春期〉〈秋期〉"),
        ),
        ("冒険 2025年版", "2025年版", None),
    ] {
        let mut product = store_product();
        product["title"] = json!(title);
        let mut book = stored(&plan("recordOwnership", product, json!([]), true));
        let answers = json!([{"isbn":ISBN,"record":{"title":"冒険","volume":volume}}]);
        let changes = review(&book, answers.clone());
        assert_eq!(changes["volume"], json!(expected), "{title}: {changes}");
        assert!(changes.get("partTitle").is_none(), "{title}: {changes}");
        book["volume"] = json!(if title.contains('年') || title.contains('〜') {
            title.strip_prefix("冒険 ")
        } else {
            expected
        });
        let again = review(&book, answers);
        assert!(again.get("titleConflict").is_none(), "{title}: {again}");
    }
}

#[test]
fn a_collection_title_and_equivalent_year_range_are_not_appended_again() {
    let mut product = store_product();
    product["title"] = json!("Design Digest 総集編 2018〜2023");
    let mut book = stored(&plan("recordOwnership", product, json!([]), true));
    book["volume"] = json!("2018〜2023");
    let answers =
        json!([{"isbn":ISBN,"record":{"title":"Design Digest総集編","volume":"2018-2023"}}]);
    let change = review(&book, answers);
    assert!(change.get("partTitle").is_none(), "{change}");
    assert!(change.get("title").is_none(), "{change}");
}

#[test]
fn a_shared_catalogue_subtitle_is_not_a_part_name_of_the_first_volume() {
    let mut product = store_product();
    product["title"] = json!("冒険 第1巻");
    let book = stored(&plan("recordOwnership", product, json!([]), true));
    let answers = json!([{"isbn":ISBN,"record":{"title":"冒険 : シナリオガイド"}}]);
    for change in [
        &review(&book, answers.clone()),
        &enrich(&book, answers)["revision"],
    ] {
        assert!(change.get("title").is_none());
        assert!(change.get("partTitle").is_none());
    }
}

#[test]
fn a_number_in_a_name_or_edition_is_not_a_volume() {
    for name in [
        "Java SE 11 Silver 問題集",
        "Detective X Case File",
        "HTML5",
        "1Q84",
        "入門 第2版",
        "図録 2024",
        "夜廻(よまわり)三",
    ] {
        let mut product = store_product();
        product["title"] = json!(name);
        let write = plan("recordOwnership", product, json!([]), true);
        assert!(write["newBook"].get("volume").is_none(), "{name}");
    }
}

#[test]
fn a_product_is_written_in_the_stored_spelling() {
    let planned = plan("recordOwnership", store_product(), json!([]), false);
    let book = &planned["newBook"];
    assert_eq!(
        book["title"],
        "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック (Theory in practice)"
    );
    assert_eq!(
        book["authors"],
        json!(["ダスティン・ボズウェル", "トレバー・フォシェ", "角 征典"])
    );
    assert_eq!(
        book["authorRoles"],
        json!([{"name": "角 征典", "role": "訳"}])
    );
    assert_eq!(book["editions"][0]["publisher"], "オライリージャパン");
    assert!(planned.get("pendingLookup").is_none());
}

#[test]
fn a_stored_book_matches_other_spellings_of_its_authors() {
    let books = json!([{
        "id": "book", "title": "リーダブルコード", "authors": ["トレバ-・フォシェ", "角征典"],
        "wanted": false, "editions": [], "appliedPurchases": []
    }]);
    let product =
        json!({"title": "リーダブルコード", "authors": ["角 征典（翻訳）", "トレバー・フォシェ"]});
    let planned = plan("setWish", product, books, false);
    assert_eq!(planned["kind"], "write");
    assert_eq!(planned["bookId"], "book");
}

#[test]
fn the_library_record_replaces_only_what_the_write_left() {
    let planned = plan("recordOwnership", store_product(), json!([]), true);
    let book = stored(&planned);
    assert_eq!(
        enrich(&book, json!([])),
        json!({"kind": "lookup", "isbns": [ISBN]})
    );
    let written = enrich(&book, json!([{"isbn": ISBN, "record": record()}]));
    assert_eq!(written["kind"], "write");
    let revision = &written["revision"];
    assert_eq!(
        revision["title"],
        "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック"
    );
    assert_eq!(
        revision["authors"],
        json!(["Dustin Boswell", "Trevor Foucher", "角 征典"])
    );
    assert_eq!(
        revision["authorRoles"],
        json!([{"name": "角 征典", "role": "訳"}])
    );
    assert_eq!(
        revision["editions"],
        json!([{"id": "new-edition", "publisher": "オライリー・ジャパン",
            "series": [{"isbn": ISBN, "name": "THEORY/IN/PRACTICE"}]}])
    );
    assert_eq!(revision["endsLookups"], true);

    let mut edited = book.clone();
    edited["title"] = json!("リーダブルコード");
    edited["editions"][0]["details"]["publisher"] = json!("自分で直した出版社");
    edited["editions"][0]["series"] = json!([{"isbn": "9780306406157", "name": "別の版"}]);
    let kept = enrich(&edited, json!([{"isbn": ISBN, "record": record()}]));
    let revision = &kept["revision"];
    assert!(revision.get("title").is_none());
    assert_eq!(
        revision["authors"],
        json!(["Dustin Boswell", "Trevor Foucher", "角 征典"])
    );
    assert_eq!(
        revision["editions"],
        json!([{"id": "new-edition", "series": [{"isbn": "9780306406157", "name": "別の版"},
            {"isbn": ISBN, "name": "THEORY/IN/PRACTICE"}]}])
    );

    let mut renamed = book;
    renamed["authors"] = json!(["自分で直した著者"]);
    let kept = enrich(&renamed, json!([{"isbn": ISBN, "record": record()}]));
    assert!(kept["revision"].get("authors").is_none());
    assert!(kept["revision"].get("authorRoles").is_none());
}

#[test]
fn a_write_to_a_stored_edition_waits_for_the_blank_fields_it_left() {
    let other = "9780306406157";
    let earlier = json!([
        {"isbn": ISBN, "editionId": "first", "written": [{"field": "title", "value": "古い"}]},
        {"isbn": ISBN, "editionId": "other", "written": []},
        {"isbn": other, "editionId": "first", "written": []}
    ]);
    let mut book = json!({
        "id": "book", "title": "リーダブルコード", "authors": ["角征典"], "wanted": true,
        "editions": [{"id": "first", "owned": false, "isbns": [ISBN],
            "details": {"publisher": "自分で書いた出版社"},
            "series": [{"isbn": other, "name": "別の版"}]}],
        "appliedPurchases": [], "pendingLookup": earlier.to_string()
    });
    let planned = plan("recordOwnership", store_product(), json!([book]), true);
    let pending: Value = serde_json::from_str(planned["pendingLookup"].as_str().expect("lookup"))
        .expect("lookup json");
    assert_eq!(
        pending,
        json!([
            {"isbn": ISBN, "editionId": "first", "written": [{"field": "label"}, {"field": "series"}]}
        ])
    );

    book["pendingLookup"] = planned["pendingLookup"].clone();
    let mut found = record();
    found["edition"] = json!("初版");
    let written = enrich(
        &book,
        json!([{"isbn": ISBN, "record": found}, {"isbn": other}]),
    );
    assert!(written["revision"].get("title").is_none());
    assert_eq!(
        written["revision"]["editions"],
        json!([{"id": "first", "label": "初版", "series": [{"isbn": other, "name": "別の版"},
            {"isbn": ISBN, "name": "THEORY/IN/PRACTICE"}]}])
    );
}

#[test]
fn no_record_keeps_the_written_values_and_ends_the_lookup() {
    let planned = plan("recordOwnership", store_product(), json!([]), true);
    let answered = enrich(&stored(&planned), json!([{"isbn": ISBN}]));
    assert_eq!(
        answered,
        json!({"kind": "write", "revision": {"editions": [], "endsLookups": true}})
    );
    let mut settled = stored(&planned);
    settled
        .as_object_mut()
        .expect("book")
        .remove("pendingLookup");
    assert!(matches!(
        serde_json::from_value::<BibliographyRequest>(json!({"book": settled}))
            .map(|request| plan_enrichment(&request)),
        Ok(EnrichmentPlan::None)
    ));
}

#[test]
fn the_library_classifies_only_a_book_without_a_number() {
    let planned = plan("recordOwnership", store_product(), json!([]), true);
    let book = stored(&planned);
    let answers = json!([{"isbn": ISBN, "record": record()}]);
    assert_eq!(
        enrich(&book, answers.clone())["revision"]["classification"],
        "007.64"
    );
    let mut classified = book.clone();
    classified["classification"] = json!("007.6");
    let kept = enrich(&classified, answers.clone());
    assert!(kept["revision"].get("classification").is_none());

    let mut enriched = book;
    enriched
        .as_object_mut()
        .expect("book")
        .remove("pendingLookup");
    assert_eq!(
        review(&enriched, answers.clone())["classification"],
        "007.64"
    );
    assert!(review(&enriched, json!([])).get("classification").is_none());
    enriched["classification"] = json!(" ");
    assert_eq!(
        review(&enriched, answers.clone())["classification"],
        "007.64"
    );
    enriched["classification"] = json!("007.6");
    assert!(review(&enriched, answers).get("classification").is_none());
}

#[test]
fn a_library_product_classifies_the_book_it_records() {
    let product = json!({"title": "リーダブルコード", "authors": ["角征典"], "isbns": [ISBN],
        "classification": "007.64"});
    let created = plan("recordOwnership", product.clone(), json!([]), false);
    assert_eq!(created["newBook"]["classification"], "007.64");
    assert!(created["change"].get("classification").is_none());

    let mut books = json!([{
        "id": "book", "title": "リーダブルコード", "authors": ["角征典"], "wanted": false,
        "editions": [{"id": "first", "owned": false, "wanted": true, "isbns": [ISBN], "details": {}}],
        "appliedPurchases": []
    }]);
    let recorded = plan("recordOwnership", product.clone(), books.clone(), false);
    assert_eq!(recorded["change"]["classification"], "007.64");
    let cleared = plan("clearWish", product.clone(), books.clone(), false);
    assert_eq!(cleared["change"]["edition"]["wanted"], false);
    assert!(cleared["change"].get("classification").is_none());
    books[0]["classification"] = json!("913.6");
    let kept = plan("recordOwnership", product, books, false);
    assert!(kept["change"].get("classification").is_none());
}
#[test]
fn a_wish_for_a_stored_book_waits_for_no_lookup() {
    let books = json!([{
        "id": "book", "title": "リーダブルコード", "authors": ["角征典"], "wanted": false,
        "editions": [{"id": "first", "owned": false, "isbns": [ISBN], "label": "初版",
            "details": {"publisher": "自分で書いた出版社"}, "series": [{"isbn": ISBN, "name": "既知"}]}],
        "appliedPurchases": []
    }]);
    let planned = plan("setWish", store_product(), books.clone(), true);
    assert_eq!(planned["kind"], "write");
    assert!(planned.get("pendingLookup").is_none());
    let bought = plan("purchase", store_product(), books, true);
    assert!(bought.get("pendingLookup").is_none());
}

#[test]
fn a_review_proposes_the_stored_spelling_and_the_library_record() {
    let book = json!({
        "id": "book", "title": "はじめての言語ゲーム (講談社現代新書 2004)",
        "authors": ["島田 浩二（翻訳）", "菊池 たけし/F.E.A.R."], "wanted": false,
        "editions": [{"id": "first", "owned": true, "isbns": ["9784062880046"],
            "details": {"publisher": "講談社"}, "series": [{"isbn": "9784062880046", "name": "講談社現代新書 ; 2004"}]}],
        "appliedPurchases": []
    });
    let request: BibliographyRequest =
        serde_json::from_value(json!({"book": book})).expect("decode request");
    let proposed = serde_json::to_value(plan_review(&request)).expect("encode revision");
    assert_eq!(
        proposed,
        json!({
            "title": "はじめての言語ゲーム",
            "authors": ["島田 浩二", "菊池 たけし", "F.E.A.R."],
            "authorRoles": [{"name": "島田 浩二", "role": "訳"}],
            "editions": []
        })
    );

    let record = json!({"title": "はじめての言語ゲーム", "creators": ["橋爪, 大三郎, 1948-"],
        "statement": "橋爪大三郎 著", "publishers": ["講談社"], "series": ["講談社現代新書 ; 2004"]});
    let request: BibliographyRequest = serde_json::from_value(
        json!({"book": book, "answers": [{"isbn": "9784062880046", "record": record}]}),
    )
    .expect("decode request");
    let proposed = serde_json::to_value(plan_review(&request)).expect("encode revision");
    assert_eq!(proposed["authors"], json!(["橋爪 大三郎"]));
    assert_eq!(proposed["authorRoles"], json!([]));
}

fn readable_code(title: &str, edition: Value) -> Value {
    json!({
        "id": "book", "title": title, "authors": ["角 征典"], "wanted": false,
        "authorRoles": [{"name": "角 征典", "role": "訳"}],
        "editions": [edition], "appliedPurchases": []
    })
}

#[test]
fn a_review_proposes_nothing_for_a_book_already_in_the_stored_spelling() {
    let book = readable_code(
        "リーダブルコード",
        json!({"id": "first", "owned": true, "isbns": [ISBN], "label": "初版",
            "details": {"publisher": "オライリー・ジャパン"}}),
    );
    assert_eq!(review(&book, json!([])), json!({"editions": []}));
    let record = json!({"title": "リーダブルコード", "creators": ["角, 征典"],
        "statement": "角征典 訳", "publishers": ["オライリー・ジャパン"], "edition": "第2版"});
    assert_eq!(
        review(&book, json!([{"isbn": ISBN, "record": record}])),
        json!({"editions": []})
    );
}

#[test]
fn a_review_takes_the_record_title_and_fills_the_edition_text() {
    let book = readable_code(
        "リーダブルコード",
        json!({"id": "first", "owned": true, "isbns": [ISBN],
            "details": {"publisher": "オライリージャパン"}}),
    );
    let record = json!({"title": "リーダブルコード : より良いコード", "creators": ["角, 征典"],
        "statement": "角征典 訳", "publishers": ["オライリー・ジャパン"], "edition": "第2版"});
    assert_eq!(
        review(&book, json!([{"isbn": ISBN, "record": record}])),
        json!({
            "title": "リーダブルコード : より良いコード",
            "editions": [{"id": "first", "publisher": "オライリー・ジャパン", "label": "第2版"}]
        })
    );
}

#[test]
fn a_record_without_a_title_leaves_the_stored_title_to_its_series() {
    let book = readable_code(
        "リーダブルコード (Theory in practice)",
        json!({"id": "first", "owned": true, "isbns": [ISBN],
            "details": {"publisher": "オライリー・ジャパン"},
            "series": [{"isbn": ISBN, "name": "Theory in practice"}]}),
    );
    let record = json!({"title": "", "creators": ["角, 征典"], "statement": "角征典 訳"});
    assert_eq!(
        review(&book, json!([{"isbn": ISBN, "record": record}])),
        json!({"title": "リーダブルコード", "editions": []})
    );
}
