//! Edition labels and the revisions they state.
use super::{
    beside, catalog, decide, explained, listing, northern, northern_book, request, shelf,
    stored_book, tokumaru,
};
use serde_json::{Value, json};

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
fn a_word_that_states_an_edition_sets_no_book_apart() {
    for (word, revised) in [
        ("新版", true),
        ("改版", true),
        ("新訳版", true),
        ("新訂版", true),
        ("増補新訂版", true),
        ("改訂完全版", true),
        ("限定版", false),
        ("愛蔵版", false),
        ("新装復刻版", false),
        ("小冊子付き限定版", false),
    ] {
        let title = format!("図録 {word}");
        for (listed, stored) in [(title.as_str(), "図録"), ("図録", &title)] {
            assert_eq!(beside(listed, stored)[1], "b", "{listed} / {stored}");
        }
        // Only a revised text tells another edition by the word alone.
        let page = json!({"title":title,"authors":["山田 太郎"],"isbns":["9780262033848"]});
        let books = json!([{"id":"b","title":"図録","authors":["山田 太郎"],
            "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]}]);
        let found = request("inspect", page, shelf(books));
        let expected = if revised {
            "otherEdition"
        } else {
            "unknownEdition"
        };
        assert_eq!(found["ownership"], expected, "{title} {found}");
    }
    for (listed, stored, expected) in [
        ("図録 増補", "図録", ["b", "b"]),
        ("図録改訂完全版", "図録", ["b", "b"]),
        ("明治維新改訂版", "明治維新", ["b", "b"]),
        ("図録 第4版改訂完全版", "図録 第4版", ["b", "b"]),
        ("図録 第4版対応", "図録 第4版", ["other", "other"]),
        ("図録 小冊子付き限定版", "図録 限定版", ["b/e", "b"]),
        // What the title is about may end as a revision does.
        ("診療報酬改訂", "診療報酬", ["chooseBook", "other"]),
    ] {
        assert_eq!(beside(listed, stored), expected, "{listed} / {stored}");
    }
}

#[test]
fn a_version_by_another_name_leaves_the_book_to_the_user_whatever_its_number() {
    for word in ["劇場版", "文庫版", "最新版", "25周年記念版"] {
        let title = format!("図録 {word}");
        for (listed, stored) in [(title.as_str(), "図録"), ("図録", &title)] {
            assert_eq!(
                beside(listed, stored)[1],
                "chooseBook",
                "{listed} / {stored}"
            );
        }
    }
    for (listed, stored) in [
        ("図録 劇場版", "図録 2"),
        ("図録 劇場版", "図録 文庫版"),
        ("図録 南の島 劇場版", "図録"),
        ("劇場版", "図録"),
    ] {
        assert_eq!(beside(listed, stored)[1], "other", "{listed} / {stored}");
    }
}

#[test]
fn a_note_that_says_more_than_its_edition_still_states_it() {
    for (note, label, ownership) in [
        // An ISBN of its own leaves the book open where the edition is the same.
        (
            "〔令和9年度版(新様式対応)〕",
            "令和9年度版",
            ["sameEdition", "undetermined"],
        ),
        ("(第3版 特典付き)", "第3版", ["sameEdition", "undetermined"]),
        (
            "〔令和9年度版(新様式対応)〕",
            "令和8年度版",
            ["otherEdition"; 2],
        ),
        ("(第3版 特典付き)", "第2版", ["otherEdition"; 2]),
        ("【改訂版 小冊子付き】", "初版", ["otherEdition"; 2]),
    ] {
        let books = northern_book(
            "税の手引き",
            json!([{"id":"copy","label":label,"owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        );
        let found = [json!([]), json!(["9780131103627"])].map(|isbns| {
            let mut page = northern(&format!("税の手引き {note}"));
            page["isbns"] = isbns;
            request("inspect", page, books.clone())["ownership"].clone()
        });
        assert_eq!(found, ownership, "{note} / {label}");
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
fn a_listing_dated_long_before_the_only_revision_is_another_edition() {
    let books = json!([{"id":"a","title":"地層の記録 2","volume":"2","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"e","label":"新版","owned":true,"isbns":["9780306406157"],"details":{"publisher":"南社","publishedOn":"2026-01-10"}}]}]);
    let page = json!({"title":"地層の記録 (2) (科学文庫)","authors":["佐藤"],"details":{"publisher":"南社","publishedOn":"1998-05-02"}});
    assert_eq!(request("inspect", page, books)["ownership"], "otherEdition");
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
fn two_stated_editions_differ_whether_or_not_the_page_has_an_isbn() {
    for (stored, listed) in [
        ("第2版", "第3版"),
        ("2024年版", "2025年版"),
        ("令和6年度春期", "令和6年度秋期"),
        ("原書第4版", "原書第5版"),
        ("日本語版", "英語版"),
    ] {
        let books = json!([{"id":"book","title":"設計入門","authors":["山田 太郎"],"wanted":false,
            "editions":[{"id":"copy","label":stored,"owned":true,"isbns":["9780306406157"]}]}]);
        for isbns in [json!([]), json!(["9780131103627"])] {
            let page = json!({"title":"設計入門","authors":["山田 太郎"],"label":listed,
                "isbns":isbns});
            let seen = request("inspect", page.clone(), books.clone());
            assert_eq!(
                seen["ownership"], "otherEdition",
                "{listed} / {stored}: {seen}"
            );
            let bought = request("purchase", page, books.clone());
            assert_eq!(
                bought["decision"]["kind"], "addEdition",
                "{listed} / {stored}: {bought}"
            );
        }
    }
}

#[test]
fn the_title_of_a_record_states_its_edition_as_its_label_does() {
    let buy = |title: &str, label: Option<&str>, listed: &str| {
        let books = json!([{"id":"book","title":title,"authors":["山田 太郎"],"wanted":false,
            "editions":[{"id":"copy","label":label,"owned":true,"isbns":["9780306406157"]}]}]);
        let page = json!({"title":listed,"authors":["山田 太郎"],"isbns":["9780131103627"]});
        let found = request("purchase", page, books);
        [
            found["ownership"].clone(),
            found["decision"]["kind"].clone(),
        ]
    };
    for listed in ["設計入門", "設計入門 第2版", "設計入門 第4版"] {
        for (title, label) in [("設計入門", Some("第3版")), ("設計入門（第3版）", None)]
        {
            assert_eq!(
                buy(title, label, listed),
                ["otherEdition", "addEdition"],
                "{listed} / {title} {label:?}"
            );
        }
    }
    // Another ISBN of the edition on record does not make a second one.
    assert_eq!(
        buy("設計入門", Some("第3版"), "設計入門 第3版"),
        ["sameEdition", "update"]
    );
    assert_eq!(
        buy("設計入門（第3版）", None, "設計入門 第3版"),
        ["unknownEdition", "chooseEdition"]
    );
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
fn another_isbn_for_the_owned_edition_does_not_make_a_second_edition() {
    let matched = request("inspect", json!({"isbns": ["0-13-110362-8"]}), catalog());
    assert_eq!(matched["ownership"], "sameEdition");
    assert_eq!(matched["editionId"], "first");
    assert_eq!(matched["wanted"], false);
    assert_eq!(matched["unspecifiedWish"], true);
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
    // Nothing tells that the note names a series: the book is offered.
    books[0]["editions"][0]["series"] = json!([]);
    let unknown = page(" (WEB+DB press plusシリーズ)", "9784297151904");
    let inspected = request("inspect", unknown, books);
    assert_eq!(inspected["ownership"], "undetermined", "{inspected}");
    assert_eq!(inspected["decision"]["bookIds"], json!(["sql"]));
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
