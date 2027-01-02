//! Publishers and dates.
use super::{catalog, explained, listing, northern_book, request, stored_book};
use serde_json::{Value, json};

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
    // A store may leave the subtitle out.
    let mut subtitled = book.clone();
    subtitled["title"] = json!("設計の作法 : 西の手引き");
    let sibling = json!({"id":"b","title":"植物図鑑","authors":["高橋"],"wanted":false,
        "editions":[{"id":"other","owned":true,"isbns":["9784801233218"],"details":{"publisher":"西社 : 東社"}}]});
    assert_eq!(
        request("inspect", page.clone(), json!([subtitled, sibling]))["ownership"],
        "sameEdition"
    );
    // A longer title does not name the edition that states a revision of its own.
    let mut page = page;
    page["title"] = json!("設計の作法 - 西社の本");
    let mut book = book;
    book["editions"][0]["label"] = json!("新装版");
    assert_eq!(
        request("inspect", page, json!([book, sibling]))["ownership"],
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
fn a_dated_publication_without_a_writer_or_a_code_creates_no_book() {
    let page = json!({"title":"未登録の小冊子",
        "details":{"publisher":"北社","publishedOn":"2025-03-04"}});
    let outcome = request("purchase", page, catalog());
    assert_eq!(outcome["decision"]["kind"], "insufficientEvidence");
    assert_eq!(outcome["decision"]["newBook"], true);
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
