//! Titles that name one book however they are written, and titles that name another.
use super::{
    catalog, explained, listing, northern, northern_book, request, stored_book, tokumaru, verdict,
};
use serde_json::{Value, json};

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
    // So does one that adds the series of the edition and its number there, but no other word.
    for (title, stored, series, owned) in [
        (
            "設計入門 架空文庫 3",
            "設計入門",
            "架空文庫 3",
            json!(["設計入門"]),
        ),
        (
            "設計入門 応用 架空文庫",
            "設計入門 基礎",
            "架空文庫",
            json!([]),
        ),
    ] {
        let mut books = stored_book(stored, json!(["田中太郎"]));
        books[0]["editions"][0]["series"][0]["name"] = json!(series);
        let found = request("purchase", json!({"title":title}), books);
        assert_eq!(found["otherOwned"], owned, "{title}: {found}");
    }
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
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き (令和6年(2024))","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"令和6年"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き 令和6年","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"令和6年(2024年)"}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"税の手引き (令和6年(2024))","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"税の手引き","authors":["山田 太郎"],"volume":"令和7年"}]),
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
            "b title authors inferredBook inferredEdition",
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
            json!({"title":"生命(進化)の設計","authors":["山田 太郎"]}),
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
fn neither_a_shared_series_nor_a_shared_edition_makes_up_for_notes_that_differ() {
    for (listed, stored) in [
        (
            "東都大学(理科) (2025年版大学過去問シリーズ)",
            "東都大学(文科) (2025年版大学過去問シリーズ)",
        ),
        (
            "施工の過去問 令和6年度版【土木】",
            "施工の過去問 令和6年度版【建築】",
        ),
        ("星の設計 第3版 (赤)", "星の設計 第3版 (青)"),
    ] {
        let books = northern_book(
            stored,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        );
        let found = request("inspect", northern(listed), books);
        assert_eq!(
            found["ownership"], "undetermined",
            "{listed} / {stored}: {found}"
        );
    }
}

#[test]
fn another_number_names_another_book_wherever_the_title_states_it() {
    for (listed, stored) in [
        // After the edition, in the words or in a note.
        (
            "施工の過去問 令和6年度版 1級",
            "施工の過去問 令和6年度版 2級",
        ),
        (
            "施工の過去問 令和6年度版【1級】",
            "施工の過去問 令和6年度版【2級】",
        ),
        ("星の英単語 第3版 600点突破", "星の英単語 第3版 800点突破"),
        // Before every word.
        ("1級建築士 学科試験 テキスト", "2級建築士 学科試験 テキスト"),
        ("100の質問", "101の質問"),
    ] {
        let books = northern_book(
            stored,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        );
        let found = request("inspect", northern(listed), books);
        assert_eq!(
            found["ownership"], "unowned",
            "{listed} / {stored}: {found}"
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
        // Words before the title are a label only if the whole title follows them.
        ("10日間 設計入門 基礎", "設計入門 基礎 : 実践", "other"),
        ("受験 数学", "数学 : 基礎", "other"),
        (
            "星狩 星化の誓約",
            "星化の誓約 : 星狩サプリメント",
            "b listingTitle authors inferredBook inferredEdition",
        ),
        // What follows the title may be its subtitle or the name of another book.
        (
            "Python入門ガイド",
            "Python",
            "chooseBook listingTitle authors",
        ),
        (
            "海魔夜航 -レヴィアタンズ・ナイト-",
            "海魔夜航",
            "chooseBook listingTitle authors",
        ),
        (
            "星の設計- 入門から応用まで",
            "星の設計",
            "chooseBook listingTitle authors",
        ),
        (
            "世界の記録 2018〜2023 旅",
            "世界の記録",
            "chooseBook listingTitle authors",
        ),
        (
            "テクニック125/14対応",
            "テクニック125",
            "chooseBook listingTitle authors",
        ),
        // So may a name between the words, as a publisher or an edition of a product, and a note.
        (
            "図解 ガッケン 世界の自然と生物事典 (6)",
            "図解 世界の自然と生物事典 (6)",
            "chooseBook similarTitle authors",
        ),
        (
            "Windows 11 Pro対応 完全ガイド",
            "Windows 11 完全ガイド",
            "chooseBook similarTitle authors",
        ),
        ("入門 (青)", "入門 (赤)", "chooseBook title authors"),
        (
            "鳥 (新版 自然の図鑑)",
            "鳥 (新版 自然の図鑑)",
            "b title authors inferredBook inferredEdition",
        ),
        // A word that only one of them writes into a name makes it another.
        ("架空RPG ルールブック", "架空RPG上級ル-ルブック", "other"),
        (
            "Pythonプログラミング入門",
            "Python機械学習プログラミング 入門",
            "other",
        ),
        ("詳解設計パターン", "詳解 実践設計パターン", "other"),
        // So does the kind of supplement, wherever the names stand.
        ("竜の騎士 海の星", "海の星 竜の騎士 リプレイ", "other"),
        // A page may stop before the last of several subtitles.
        (
            "設計の作法:西の手引き",
            "設計の作法 西の手引き : 第二の副題",
            "b listingTitle authors inferredBook inferredEdition",
        ),
        (
            "入門:図解",
            "入門 図解 : 第二の副題",
            "b listingTitle authors inferredBook inferredEdition",
        ),
        // The word for a volume before its number, written out or not.
        (
            "Star Atlas: Volume 3 Dragons",
            "Star Atlas: Vol. 3 Dragons",
            "b title authors inferredBook inferredEdition",
        ),
        ("Star Atlas: Volume 3 Dragons", "Star Atlas 4", "other"),
        // One volume is one book, whatever a page leaves out of its heading.
        (
            "線形代数 I 行列と行列式",
            "線形代数 1 : 行列と行列式",
            "b title authors inferredBook inferredEdition",
        ),
        (
            "竜の騎士 上",
            "竜の騎士上 黄昏",
            "b listingTitle authors inferredBook inferredEdition",
        ),
        ("AtlasIV-アトラス・夏の星空", "Atlas IV : 春の星空", "other"),
        ("設計入門 上下合本", "設計入門 上", "other"),
        ("竜の歌 1", "竜の歌 下 1", "other"),
        ("星の設計 第5問", "星の設計", "other"),
        (
            "Saturn Atlas (Vol.1-3)",
            "Saturn Atlas",
            "chooseBook listingTitle authors",
        ),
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
