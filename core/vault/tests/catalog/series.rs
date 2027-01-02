//! Series, collections and the names their books share.
use super::{beside, catalog, explained, listing, request, shelf, stored_book, verdict};
use serde_json::{Value, json};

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
        let asked = request("inspect", page.clone(), books.clone());
        assert_eq!(asked["ownership"], "undetermined", "{asked}");
        assert_eq!(asked["decision"]["kind"], "chooseBook");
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
    // Another collection, or a number the record does not give, leaves the book to the user.
    for (title, expected) in [
        ("物語 3 (北文庫)", "unowned"),
        ("物語 2 (南文庫)", "undetermined"),
        ("物語 2 (北文庫 3)", "undetermined"),
    ] {
        assert_eq!(
            request("inspect", page(title), books.clone())["ownership"],
            expected,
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
fn a_volume_the_title_leaves_to_the_series_is_the_number_of_the_series() {
    for (listed, volume, stored, series, expected) in [
        ("物語 (北文庫 2)", "2", "物語", "北文庫 2", "b"),
        ("物語 北文庫 Ⅱ", "2", "物語", "北文庫 Ⅱ", "b"),
        ("物語 北文庫 Ⅱ", "2", "物語 2", "北文庫 Ⅱ", "chooseBook"),
        // The number of the book stays in its title, however the volume is written.
        ("物語2 北文庫", "Ⅱ", "物語 2", "北文庫", "b"),
    ] {
        let page = json!({"title":listed,"volume":volume,"authors":["山田 太郎"],
            "isbns":["9780262033848"]});
        let books = json!([{"id":"b","title":stored,"authors":["山田 太郎"],
            "editions":[{"id":"e","owned":true,"isbns":["9780306406157"],
                "series":[{"isbn":"9780306406157","name":series}]}]}]);
        let found = verdict("inspect", page, books);
        assert_eq!(
            found, expected,
            "{listed} [{volume}] / {stored} {{{series}}}"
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
        // A note may name the kind of the book or only the one of its series.
        ("竜の巣穴 (冒険世界 リプレイ)", "undetermined", json!(["a"])),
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
fn only_a_different_position_in_the_same_series_separates_simultaneous_publications() {
    let details = json!({"publisher":"北社","publishedOn":"2025-10-31"});
    let books = json!([{"id":"other","title":"文学選","authors":["著者"],"wanted":false,
        "editions":[{"id":"e","owned":true,"details":details,"isbns":["9784296071357"],
        "series":[{"isbn":"9784296071357","name":"北文庫 ; ハ15-5"}]}]}]);
    for (series, status) in [
        ("北文庫 ; ハ15-4", "unowned"),
        ("北文庫 ; ハ15-5", "undetermined"),
        // A series may number its books in two ways.
        ("北文庫 ; 876", "undetermined"),
        ("南文庫 ; ハ15-4", "undetermined"),
        ("北文庫", "undetermined"),
    ] {
        let page = json!({"title":"文学選","authors":["著者"],"series":series,"details":details,"isbns":["9784296070992"]});
        assert_eq!(request("inspect", page, books.clone())["ownership"], status);
    }
}

#[test]
fn a_later_edition_may_take_another_number_of_its_series() {
    let isbn = "9784296071357";
    for (listed, stored, another) in [
        (Some("新装版"), None, false),
        (None, Some("新装版"), false),
        (Some("新装版"), Some("改訂版"), false),
        (Some("新装版"), Some("新装版"), true),
        (Some("第3版"), Some("第2版"), false),
        (Some("3訂版"), Some("第3版"), true),
        (Some("初版"), None, true),
        (Some("文庫"), None, true),
    ] {
        // Neither the writers, the publisher nor an ISBN change what the numbers tell.
        for (authors, publisher, isbns) in [
            (json!(["著者"]), "北社", json!([isbn])),
            (json!([]), "北社", json!([isbn])),
            (json!(["著者", "共著者"]), "北社", json!([isbn])),
            (json!(["著者"]), "南社", json!([isbn])),
            (json!(["著者"]), "北社", json!([])),
        ] {
            let page = json!({"title":"文学選","authors":authors,"label":listed,
                "series":"北文庫 ; ハ15-4","isbns":["9784296070992"],
                "details":{"publisher":publisher,"publishedOn":"2025-10-31"}});
            let books = json!([{"id":"b","title":"文学選","authors":["著者"],"editions":[
                {"id":"e","label":stored,"owned":true,"isbns":isbns,
                    "details":{"publisher":"北社","publishedOn":"2025-10-31"},
                    "series":[{"isbn":isbn,"name":"北文庫 ; ハ15-5"}]}]}]);
            let found = verdict("inspect", page.clone(), books.clone());
            assert_eq!(
                found,
                if another { "other" } else { "b" },
                "{page} / {books}"
            );
            if another {
                // A new edition need not say that it is one.
                let found = verdict("purchase", page.clone(), books.clone());
                assert_eq!(found, "chooseBook", "{page} / {books}");
            }
        }
    }
}

#[test]
fn a_number_in_a_note_tells_what_it_tells_as_the_series_of_the_product() {
    let asked = ["chooseBook", "chooseBook"];
    let another = ["other", "chooseBook"];
    for (listed, stored, label, expected) in [
        ("新装版 文学選 (北文庫 ハ15-4)", "文学選", None, asked),
        ("文学選 新装版 (北文庫 ハ15-4)", "文学選", None, asked),
        ("文学選 新装版 北文庫 ハ15-4", "文学選", None, asked),
        ("文学選 1 新装版 (北文庫 ハ15-4)", "文学選 1", None, asked),
        ("文学選 (北文庫 ハ15-4)", "文学選 新装版", None, asked),
        ("文学選 (北文庫 ハ15-4)", "文学選", Some("新装版"), asked),
        ("文学選 (北文庫 876)", "文学選", None, asked),
        (
            "文学選 新装版 (北文庫 ハ15-4)",
            "文学選",
            Some("新装版"),
            another,
        ),
        ("文学選 (北文庫 ハ15-4)", "文学選", None, another),
        (
            "文学選 2 新装版 (北文庫 ハ15-4)",
            "文学選 1",
            None,
            ["other", "other"],
        ),
    ] {
        let page = json!({"title":listed,"authors":["著者"],"isbns":["9784296070992"]});
        let books = json!([{"id":"b","title":stored,"authors":["著者"],"editions":[
            {"id":"e","label":label,"owned":true,"isbns":["9784296071357"],
                "series":[{"isbn":"9784296071357","name":"北文庫 ; ハ15-5"}]}]}]);
        let found =
            ["inspect", "purchase"].map(|action| verdict(action, page.clone(), books.clone()));
        assert_eq!(found, expected, "{listed} / {stored} {label:?}");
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
            "insufficientEvidence title",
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
        (
            "図録 北学芸文庫",
            &two,
            "北社",
            "1970-10-10",
            "undetermined",
        ),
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
fn a_collection_in_the_words_of_a_title_is_a_note_whichever_side_names_it() {
    let same = ["b", "b"];
    let other = ["other", "other"];
    for (listed, stored, expected) in [
        ("物語 北文庫", "物語", same),
        ("物語 北文庫 12", "物語", same),
        ("物語 北文庫 た-2-5", "物語", same),
        ("物語 2 北文庫", "物語 2", same),
        ("物語 北文庫", "物語 南文庫", same),
        // Between the title and its volume, brackets tell the collection.
        ("物語 (北文庫) 2", "物語 2", same),
        ("物語 【北文庫】 2", "物語 2", same),
        ("物語 (北文庫) 2", "物語 3", other),
        ("物語 2 北文庫", "物語 3", other),
        // Only one side gives the code of the book in the collection.
        ("物語 北文庫 12", "物語 北文庫", same),
        // Both sides give a number, which may be the volume of a work of that name.
        ("物語 北文庫 12", "物語 北文庫 13", other),
        ("みんなの 学級文庫 2", "みんなの 学級文庫 3", other),
        // The name of the collection is the whole title, or other words follow it.
        ("北文庫 12", "北文庫 13", other),
        ("物語 北文庫 続編", "物語", other),
        ("物語 北文庫 続編 2", "物語", other),
    ] {
        for (listed, stored) in [(listed, stored), (stored, listed)] {
            assert_eq!(beside(listed, stored), expected, "{listed} / {stored}");
        }
    }
    // The volume of a record may be missing from its title, or be the code of the book in the
    // collection, read as one.
    for (listed, stored, volume, expected) in [
        ("物語 2", "物語 北文庫", "2", "b"),
        ("物語 3", "物語 北文庫", "2", "other"),
        ("物語", "物語 北文庫 12", "12", "b"),
    ] {
        let page = json!({"title":listed,"authors":["山田 太郎"],"isbns":["9780262033848"]});
        let books = json!([{"id":"b","title":stored,"volume":volume,"authors":["山田 太郎"],
            "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]}]);
        let found = verdict("inspect", page, books);
        assert_eq!(found, expected, "{listed} / {stored} [{volume}]");
    }
    // An edition may follow the collection, and is stated as it is without one.
    for title in ["物語 改訂版", "物語 改訂版 北文庫", "物語 北文庫 改訂版"] {
        let page = json!({"title":title,"authors":["山田 太郎"],"isbns":["9780262033848"]});
        let books = json!([{"id":"b","title":"物語","authors":["山田 太郎"],
            "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]}]);
        let found = request("inspect", page, shelf(books));
        assert_eq!(found["ownership"], "otherEdition", "{title} {found}");
    }
}

#[test]
fn a_note_nothing_explains_leaves_the_book_to_the_user_whatever_its_number() {
    for (listed, stored, expected) in [
        ("物語 1 （北コミックス）", "物語 1", ["b", "chooseBook"]),
        ("物語 1 （北コミックス）", "物語 2", ["other", "other"]),
        ("図録 (赤)", "図録", ["b", "chooseBook"]),
    ] {
        assert_eq!(beside(listed, stored), expected, "{listed} / {stored}");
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
    // Names that cannot be compared tell of no reissue either, and leave the book to the user.
    let both = json!(["山田太郎", "佐藤花子"]);
    for (credited, publisher, expected) in [
        (&one, "北社", "work listingTitle authors inferredBook"),
        (
            &both,
            "北社",
            "work listingTitle partialAuthors inferredBook",
        ),
        (&both, "南社", "chooseBook title authors publisher"),
        (&json!(["ヤマダ・タロウ"]), "北社", "chooseBook title"),
        (&json!([]), "北社", "chooseBook title"),
        (&json!(["別人"]), "北社", "other"),
    ] {
        let page = page("図録 北ライブラリー", credited.clone(), publisher);
        let books = books(Value::Null, dated.clone());
        assert_eq!(
            explained("inspect", page.clone(), books),
            expected,
            "{page}"
        );
    }
    // Another number in the collection of the record tells another volume.
    let mut books = books(Value::Null, dated);
    for (series, title, expected) in [
        ("北学芸文庫 ; 3", "図録 北学芸文庫 12", "other"),
        ("北学芸文庫 ; 3", "図録 北学芸文庫 3", "work"),
        ("北学芸文庫 ; 3", "図録 北学芸文庫", "work"),
        ("南文庫 ; 3", "図録 北学芸文庫 12", "work"),
    ] {
        books[0]["editions"][0]["series"] = json!([{"isbn":"9780131103627","name":series}]);
        let page = page(title, one.clone(), "北社");
        assert_eq!(
            verdict("inspect", page, books.clone()),
            expected,
            "{title} / {series}"
        );
    }
}
