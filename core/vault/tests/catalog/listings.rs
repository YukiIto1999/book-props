//! What a store adds to a title in its listing, or cuts from it.
use super::{catalog, listing, northern, northern_book, offered, request, stored_book};
use serde_json::{Value, json};

#[test]
fn a_listing_in_store_spelling_finds_the_book_or_asks_about_it() {
    for (title, authors, name, listed, publisher) in [
        // A catalogue joins the volume and its half.
        (
            "大陸の歴史 第1巻上",
            json!(["山田,太郎,1950-"]),
            "架空文庫 大陸の歴史〈第１巻（上）〉",
            json!(["山田 太郎"]),
            Some("架空書房"),
        ),
        // The store repeats its series after the volume.
        (
            "憐れみの者 上",
            json!(["田村 美佐子"]),
            "架空文庫 修道女シリーズ 憐れみの者〈上〉修道女シリーズ",
            json!(["田村 美佐子"]),
            Some("架空書房"),
        ),
        // The catalogue gives the years of the writer the store names in katakana and Latin.
        (
            "始動の時",
            json!(["Ewers,H.G,1930-"]),
            "始動の時",
            json!(["エーヴェルス，Ｈ．Ｇ．〈Ｅｗｅｒｓ，Ｈ．Ｇ．〉"]),
            None,
        ),
    ] {
        let found = request(
            "inspect",
            listing(name, listed, publisher),
            stored_book(title, authors),
        );
        assert_eq!(found["bookId"], "a", "{name}: {found}");
    }
    for (title, authors, name, listed) in [
        // The store numbers the book in a series the record leaves out, whatever number the title
        // itself holds.
        (
            "王女の小さな月",
            json!(["山田 順子"]),
            "架空文庫 王女の小さな月―魔法の国〈２１〉",
            json!(["山田 順子"]),
        ),
        (
            "星の海 : 100の物語",
            json!(["山田 太郎"]),
            "星の海 : 100の物語―北の海の新書シリーズ 21",
            json!(["山田 太郎"]),
        ),
        (
            "星の海",
            json!(["山田 太郎"]),
            "星の海 : 100の物語―北文庫〈21〉",
            json!(["山田 太郎"]),
        ),
        // A record without writers, under the label the store files it under.
        (
            "データ設計士 : 対応試験DS 2022～2023年版",
            json!([]),
            "ＥＸＡＭＰＲＥＳＳ 情報処理教科書 データ設計士〈２０２２～２０２３年版〉",
            json!(["広田 航二"]),
        ),
        // A record without writers, under another subtitle from the same publisher.
        (
            "動画編集標準講座 : STANDARD 40 LESSONS",
            json!([]),
            "動画編集標準講座 - ＣＳ６対応",
            json!(["高木 和明"]),
        ),
    ] {
        let found = request(
            "inspect",
            listing(name, listed, Some("架空書房")),
            stored_book(title, authors),
        );
        assert_eq!(
            found["decision"]["bookIds"],
            json!(["a"]),
            "{name}: {found}"
        );
    }
}

#[test]
fn manufacturer_and_model_can_name_a_book_but_not_a_revision() {
    let book = json!({"id":"a","title":"冒険の世界 竜の宝物庫","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"label":"第5版","isbns":[],"details":{"publisher":"北社"}}]});
    let page = json!({"title":"北社(North) 冒険の世界 竜の宝物庫 RPG 北社"});
    let found = request("inspect", page.clone(), json!([book]));
    assert_eq!(found["bookId"], "a");
    assert_eq!(found["ownership"], "unknownEdition");
    let mut other = book.clone();
    other["id"] = json!("b");
    assert_eq!(
        request("inspect", page, json!([book, other]))["ownership"],
        "undetermined"
    );
    let next = json!({"title":"北社(North) 冒険の世界 竜の宝物庫 2 RPG 北社"});
    assert_eq!(
        request("inspect", next, json!([book]))["ownership"],
        "unowned"
    );
}

#[test]
fn a_clipped_subtitle_preserves_the_whole_heading_and_cannot_pick_between_two_endings() {
    let book = |id: &str, tail: &str| {
        json!({"id":id,"title":format!("測量の基本 : 道具を使って地形を調べる{tail}"),
            "authors":["佐藤"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"東社"}}]})
    };
    let page = json!({"title":"測量の基本 道具を使って地形を調べ","authors":["佐藤"],"details":{"publisher":"東社"}});
    let a = book("a", "方法");
    let b = book("b", "目的");
    assert_eq!(
        request("inspect", page.clone(), json!([a]))["editionId"],
        "a"
    );
    for books in [json!([a, b]), json!([b, a])] {
        let result = request("inspect", page.clone(), books);
        assert_eq!(result["decision"]["kind"], "chooseBook");
        assert_eq!(result["bookId"], Value::Null);
    }
}

#[test]
fn a_common_manual_or_edition_suffix_cannot_supply_a_missing_work_name() {
    for (stored, listing) in [
        ("北の王国 上級ルールブック", "天空の騎士団 上級ルールブック"),
        (
            "北の王国 : The 2nd Edition",
            "北の王国 星降る街 The 2nd Edition",
        ),
        ("北の王国 2E 動物図鑑", "北の王国 2E 特選・動物図鑑"),
    ] {
        let books = json!([{"id":"a","title":stored,"authors":["山田","調査会"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"北社"}}]}]);
        let page = json!({"title":listing,"authors":["調査会"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books)["ownership"],
            "unowned",
            "{listing}"
        );
    }
}

#[test]
fn a_core_manual_needs_corroboration_beyond_the_name_of_the_game() {
    let books = json!([{"id":"a","title":"北の王国","authors":["小林"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"冒険選書"}]}]}]);
    for (title, expected) in [
        ("北の王国基本ルールブック", "undetermined"),
        ("北の王国基本ルールブック (冒険選書)", "unknownEdition"),
    ] {
        let page = json!({"title":title,"authors":["小林"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected
        );
    }
}

#[test]
fn a_listing_that_puts_a_store_label_before_the_title_offers_the_book() {
    let books = json!([{"id":"book",
        "title":"魔導書令嬢 : 伝説の魔導書を修復したら最強の精霊が味方になりました(クールな王弟殿下がなぜかいつもそばにいます) 1",
        "volume":"1","authors":["白藤 圭","糸加"],"authorRoles":[{"name":"糸加","role":"原作"}],
        "wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784592231653"],
            "details":{"publisher":"白泉社"}}]}]);
    let page = |volume: &str| {
        json!({"title":format!("花とゆめコミックススペシャル 魔導書令嬢 〈{volume}〉 - 伝説の魔導書を修復したら最強の精霊が味方になりまし"),
            "authors":["白藤圭","糸加"],"details":{"publisher":"白泉社"}})
    };
    let r = request("inspect", page("１"), books.clone());
    assert!(offered(&r), "{r}");
    let r = request("inspect", page("２"), books);
    assert_eq!(r["ownership"], "unowned", "{r}");
    let r = request(
        "inspect",
        json!({"title":"Ａ ｎｕｔｓｈｅｌｌ ｈａｎｄｂｏｏｋ ｓｅｄ＆ａｗｋプログラミング （改訂版）",
            "authors":["ドゥラティ，デール〈Ｄｏｕｇｈｅｒｔｙ，Ｄａｌｅ〉","ロビンス，アーノルド","福崎 俊博"],
            "details":{"publisher":"オライリー・ジャパン"}}),
        json!([{"id":"book","title":"sed & awkプログラミング : UNIX power tools",
            "authors":["Dale Dougherty","Arnold Robbins","福崎 俊博"],
            "authorRoles":[{"name":"福崎 俊博","role":"訳"}],"wanted":false,
            "editions":[{"id":"copy","label":"改訂版","owned":true,"isbns":["9784900900585"],
                "details":{"publisher":"オライリー・ジャパン"}}]}]),
    );
    assert!(offered(&r), "{r}");
}

#[test]
fn a_listing_that_holds_every_word_of_a_stored_title_among_its_own_is_offered() {
    let book = |id: &str, title: &str, volume: Value| {
        json!({"id":id,"title":title,"volume":volume,"authors":["山田"],"wanted":false,
            "editions":[{"id":id,"owned":true,"isbns":[],"details":{"publisher":"北社"}}]})
    };
    let books = json!([
        book("core", "星海ウィザード", Value::Null),
        book("tears", "星海ウィザード 銀河の涙", Value::Null),
        book("light", "星海ウィザード STAR LIGHT", Value::Null),
        book("first", "星海ウィザード 月下の旅人 第1巻", json!("第1巻")),
        book("second", "星海ウィザード 月下の旅人 第2巻", json!("第2巻")),
        book("rules", "アステルRPG ルールブック", Value::Null),
        book("other", "ネビュラRPG", Value::Null),
    ]);
    for (title, author, offered) in [
        // The game's edition and the kind of book come between the game and the book's name.
        (
            "星海ウィザード The 2nd Edition ファンブック 銀河の涙",
            "山田",
            Some("tears"),
        ),
        (
            "銀河の涙 星海ウィザード サプリメント",
            "山田",
            Some("tears"),
        ),
        (
            "星海ウィザードファンブック スター・ライト",
            "山田",
            Some("light"),
        ),
        // A listing without the volume holds the words of every volume, but names the first.
        ("星海ウィザード リプレイ 月下の旅人", "山田", Some("first")),
        (
            "星海ウィザード The 2nd Edition ファンブック 銀河の涙",
            "佐藤",
            None,
        ),
        // `RPG` after the game's name names no book.
        ("アステルRPGエネミーガイド", "山田", None),
    ] {
        let product = json!({"title":title,"authors":[author],"details":{"publisher":"北社"}});
        let r = request("inspect", product, books.clone());
        assert_eq!(r["bookId"], Value::Null, "{title} {author}: {r}");
        match offered {
            Some(id) => assert_eq!(r["decision"]["bookIds"], json!([id]), "{title} {author}"),
            None => assert_eq!(r["ownership"], "unowned", "{title} {author}: {r}"),
        }
    }
}

#[test]
fn explicit_conflicts_beat_weak_listing_evidence() {
    let books = json!([{"id":"a","title":"星の一生 2","volume":"2","authors":["高橋"],"wanted":false,
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社","publishedOn":"2021-05-12"},
        "series":[{"isbn":"9780306406157","name":"天文文庫 ; 55"}]}]}]);
    let page = json!({"title":"星の一生 (2) (天文文庫 55)","authors":["高橋"],"details":{"publisher":"北社","publishedOn":"2021-05-12"}});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "e"
    );
    for (key, value) in [
        ("volume", json!("99")),
        ("partTitle", json!("別冊")),
        ("authors", json!(["佐藤"])),
        ("label", json!("英語版")),
    ] {
        let mut other = page.clone();
        other[key] = value;
        assert_eq!(
            request("inspect", other, books.clone())["editionId"],
            Value::Null,
            "{key}"
        );
    }
}

#[test]
fn a_unique_listing_needs_corroboration_and_a_compatible_language() {
    let mut books = json!([{"id":"guide","title":"冒険の手引き","authors":[],"wanted":false,
        "editions":[{"id":"ja","label":"第5版 日本語版","isbns":[],"owned":true}]}]);
    let page = json!({"title":"出版社 冒険の手引き TRPG","authors":[],"label":"第5版",
        "identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "ja"
    );
    for label in ["第4版 日本語版", "第5版 英語版", "第5版 特別版"] {
        books[0]["editions"][0]["label"] = json!(label);
        assert_eq!(
            request("inspect", page.clone(), books.clone())["ownership"],
            "undetermined"
        );
    }
}

#[test]
fn store_delimiters_work_in_both_directions_without_erasing_parts_of_the_title() {
    let title = "設計入門 (上)";
    let asin = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let mut books = catalog();
    books[0]["authors"] = json!([]);
    for (listing, expected) in [
        ("技術社（Tech Press）設計入門（上）【限定】", "undetermined"),
        ("【技術社】『設計 入門(上)』ABC123", "undetermined"),
        ("技術社[Tech]設計入門(上)/A1", "undetermined"),
        ("技術社｜設計入門(上)｜A1", "undetermined"),
        ("技術社“設計入門(上)”A1", "undetermined"),
        ("技術社‘設計入門(上)’A1", "undetermined"),
        ("技術社「設計入門（下）」", "unowned"),
        ("技術社【新設計入門(上)】", "unowned"),
        ("技術社(Tech)設計入門 上", "undetermined"),
        ("技術社(Tech)設計入門 下", "unowned"),
        ("技術社(Tech)設計入門", "unowned"),
    ] {
        books[0]["title"] = json!(title);
        let page = json!({"title":listing,"identifiers":asin});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected,
            "{listing}"
        );
        let mut amazon = books.clone();
        amazon[0]["title"] = json!(listing);
        amazon[0]["editions"][0]["identifiers"] = asin.clone();
        let other = json!({"title":title,"isbns":["9780262033848"]});
        assert_eq!(
            request("inspect", other, amazon)["ownership"],
            expected,
            "reverse: {listing}"
        );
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
fn a_store_listing_is_not_a_substring_search_for_a_volume_or_similar_title() {
    let mut books = catalog();
    books[0]["title"] = json!("6");
    let listing = json!({"title":"世界の事典 (6)","identifiers":[{"kind":"amazonAsin","value":"B0ABCDEF12"}]});
    assert_eq!(
        request("inspect", listing, books.clone())["ownership"],
        "unowned"
    );
    books[0]["title"] = json!("設計入門 上");
    for title in [
        "設計入門 下",
        "設計入門 上級",
        "新設計入門 上",
        "設計入門",
        "技術社(Tech)設計入門 上級",
        "【技術社】設計入門 上2",
        "技術社・設計入門 上",
    ] {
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
fn a_listing_cut_to_a_fixed_width_offers_the_long_title_but_never_names_it() {
    let books = json!([{"id":"a","title":"森と川と海をめぐる生き物観察の手引きと記録帳",
        "authors":["佐藤"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784801231238"],"details":{"publisher":"東社"}}]}]);
    for authors in [json!(["佐藤"]), json!([])] {
        let page = json!({"title":"森と川と海をめぐる生き物観察の手引きと記","authors":authors,
            "details":{"publisher":"東社"}});
        let r = request("inspect", page, books.clone());
        assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
        assert_eq!(r["bookId"], Value::Null);
    }
    let page = json!({"title":"森と川と海をめぐる生き物観察の手引きと記","authors":["高橋"],
        "details":{"publisher":"東社"}});
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_cut_inside_the_edition_a_stored_title_spells_out_still_offers_the_book() {
    let books = json!([{"id":"a","title":"春風と怪物 いろんな表情を集めた画集付き特装版 12",
        "authors":["山本"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784592231493"]}]}]);
    let page = json!({"title":"春風と怪物 いろんな表情を集めた画集","authors":[],
        "details":{"publisher":"白泉社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    assert_eq!(r["bookId"], Value::Null);
}

#[test]
fn one_letter_dropped_inside_a_long_subtitle_offers_the_book_of_the_same_writer() {
    let books = json!([{"id":"a",
        "title":"記録処理設計の原則──大量の記録を確実に扱うための「正確さ」と「処理効率性」の両立",
        "authors":["林優一"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"東社"}}]}]);
    let title = "記録処理設計の原則―大量の記録を確実に扱うための「正確さ」と「処理効率」の両立";
    let page = json!({"title":title,"authors":["林 優一"],"details":{"publisher":"東社"}});
    let r = request("inspect", page, books.clone());
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    assert_eq!(r["bookId"], Value::Null);
    let page = json!({"title":title,"authors":["高橋"],"details":{"publisher":"東社"}});
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_store_listing_the_title_proper_alone_offers_the_book_whoever_it_credits() {
    let books = json!([{"id":"a","title":"牽引力 : 新しい事業が顧客をつかむ19の経路",
        "authors":["Weinberg,Gabriel"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784873117225"],"details":{"publisher":"東社"}}]}]);
    let page = json!({"title":"牽引力","authors":[],"details":{"publisher":"西社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    assert_eq!(r["bookId"], Value::Null);
}

#[test]
fn a_word_prefixed_to_a_listed_word_names_another_book() {
    let books = json!([{"id":"a","title":"Rust機械学習クックブック","authors":["Smith,Anna"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784873117225"],"details":{"publisher":"東社"}}]}]);
    let page =
        json!({"title":"Rust クックブック 第2版","authors":[],"details":{"publisher":"東社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_ne!(r["ownership"], "sameEdition");
    assert_ne!(r["ownership"], "otherEdition");
}

#[test]
fn a_name_glued_inside_a_phrase_is_not_the_heading_of_the_book() {
    let books = json!([{"id":"a","title":"JavaScript","authors":["佐藤"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    // Words added after the heading may be a subtitle or another book: the book is only offered.
    for (title, offered) in [
        ("JavaScript ではじめるデータ分析", json!(["a"])),
        ("PythonとJavaScriptではじめるデータ分析", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["佐藤"],"details":{"publisher":"北社"}});
        let r = request("inspect", page, books.clone());
        assert_eq!(r["bookId"], Value::Null, "{title}: {r}");
        assert_eq!(r["decision"]["bookIds"], offered, "{title}: {r}");
    }
}

#[test]
fn words_a_listing_adds_to_the_stored_title_need_the_publication_month() {
    // `未練づくし` may be the subtitle of the stored book or the title of its sequel.
    let books = |published: Option<&str>| {
        json!([{"id":"a","title":"竜さま河岸見世相談処","authors":["山田,一郎"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"架空書房","publishedOn":published}}]}])
    };
    let page = |published: Option<&str>| {
        json!({"title":"架空文庫 竜さま河岸見世相談処 未練づくし","authors":["山田 一郎"],
            "details":{"publisher":"架空書房","publishedOn":published}})
    };
    let r = request("inspect", page(Some("2024-03-20")), books(None));
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    let r = request("inspect", page(None), books(Some("2024-03-20")));
    assert_eq!(r["bookId"], Value::Null, "{r}");
    let r = request(
        "inspect",
        page(Some("2024-03-20")),
        books(Some("2024-03-20")),
    );
    assert_eq!(r["ownership"], "sameEdition", "{r}");
    let r = request(
        "inspect",
        page(Some("2025-01-20")),
        books(Some("2024-03-20")),
    );
    assert_ne!(r["bookId"], "a", "{r}");
}

#[test]
fn a_model_or_a_system_the_record_does_not_state_is_never_named() {
    let books = |title: &str| {
        northern_book(
            title,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        )
    };
    for (stored, title, expected) in [
        (
            "竜フォン 6s基本&活用ワザ100",
            "竜フォン ６ｓ 基本＆活用ワザ１００",
            json!("a"),
        ),
        (
            "竜フォン 6s基本&活用ワザ100",
            "竜フォン ６ｓ Ｐｌｕｓ 基本＆活用ワザ１００",
            Value::Null,
        ),
        (
            "竜アプリ開発の教科書 : 実践ハンズオン",
            "竜アプリ開発の教科書 Ｊａｖａ対応―実践ハンズオン",
            Value::Null,
        ),
        (
            "竜フォン基本&活用ワザ100ドコモ完全対応",
            "竜フォン 基本＆活用ワザ１００ ドコモ完全対応",
            json!("a"),
        ),
        (
            "竜フォン基本&活用ワザ100au完全対応",
            "竜フォン 基本＆活用ワザ１００ ドコモ完全対応",
            Value::Null,
        ),
    ] {
        let r = request("inspect", northern(title), books(stored));
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
}

#[test]
fn a_listing_with_its_own_name_after_the_maker_and_title_is_another_book() {
    let books = |identifiers: Value| {
        json!([{"id":"core","title":"架空RPG","authors":[],"wanted":false,"editions":[
            {"id":"copy","label":"日本語版","owned":true,"isbns":[],"identifiers":identifiers,
             "details":{"publisher":"北出版"}}]}])
    };
    let known = json!([{"kind":"amazonAsin","value":"B0TESTCORE"}]);
    let page = |title: &str| json!({"title":title,"identifiers":[{"kind":"amazonAsin","value":"B0TESTNEW1"}]});
    for (title, expected) in [
        ("北出版 架空RPG ブラック・クローム", "unowned"),
        ("北出版 架空RPG 上級ルールブック", "unowned"),
        ("北出版 架空RPG ルールブック", "undetermined"),
        ("北出版 架空RPG 日本語版", "undetermined"),
        ("北出版 架空RPG ボードゲーム", "undetermined"),
        ("北出版 架空RPG 多面体ダイス付き", "undetermined"),
        ("北出版 架空RPG 完全日本語", "undetermined"),
        ("北出版 架空RPG 第2刷", "undetermined"),
        ("北出版 架空RPG 黒い街 日本語版", "unowned"),
        ("北出版 架空RPG HJ1234", "undetermined"),
        ("北出版 架空RPG", "undetermined"),
        ("南出版 架空RPG ブラック・クローム", "undetermined"),
    ] {
        let found = request("inspect", page(title), books(known.clone()));
        assert_eq!(found["ownership"], expected, "{title} {found}");
    }
    let title = "北出版 架空RPG ブラック・クローム";
    let found = request("inspect", page(title), books(json!([])));
    assert_eq!(found["ownership"], "undetermined");
    let found = request("purchase", page(title), books(known));
    assert_eq!(found["decision"]["kind"], "chooseBook");
}
