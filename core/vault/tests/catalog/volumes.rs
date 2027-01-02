//! Volumes and parts, and the numbers that are neither.
use super::{
    answers, beside, catalog, listing, northern, northern_book, request, shelf, stored_book,
    verdict,
};
use serde_json::{Value, json};

#[test]
fn volume_spelling_is_independent_of_the_edition_and_the_source() {
    for stored in [
        json!({"title":"設計入門","volume":"第2巻", "partTitle":"実践編"}),
        json!({"title":"設計入門 Ⅱ : 実践編"}),
    ] {
        let mut books = catalog();
        books[0]
            .as_object_mut()
            .unwrap()
            .extend(stored.as_object().unwrap().clone());
        for name in [
            "第2巻",
            "Vol.2",
            "VOL. 02",
            "Ⅱ",
            "II",
            "(2)",
            "第二巻",
            "二",
            "(二)",
        ] {
            let page =
                json!({"title":format!("設計入門 {name} : 実践編"), "authors":["山田 太郎"]});
            assert_eq!(
                request("inspect", page, books.clone())["bookId"],
                "book",
                "{name}"
            );
        }
        for name in [
            "第3巻 : 実践編",
            "三 : 実践編",
            "第2版 : 実践編",
            "Ⅱ : 理論編",
            "Vol.20 : 実践編",
        ] {
            let page = json!({"title":format!("設計入門 {name}"),"authors":["山田 太郎"]});
            assert_eq!(
                request("inspect", page, books.clone())["bookId"],
                Value::Null,
                "{name}"
            );
        }
    }
}

#[test]
fn a_number_inside_a_named_volume_is_still_a_volume_marker() {
    let mut books = catalog();
    books[0]["volume"] = json!("総集編[7]");
    for (title, expected) in [
        ("設計入門 総集編[7]", json!("book")),
        ("設計入門 総集編[8]", Value::Null),
    ] {
        let page = json!({"title":title, "authors":["山田 太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn omitted_embedded_part_still_requires_the_same_volume() {
    let books = json!([{"id":"a","title":"資料事典 第17巻 索引","volume":"第17巻","partTitle":"索引","authors":["編集会"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (title, expected) in [
        ("資料事典 (17)", true),
        ("資料事典 (1)", false),
        ("資料事典", false),
        ("資料事典 (17) 補遺", false),
    ] {
        let page = json!({"title":title,"authors":["編集会"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"] == "a",
            expected,
            "{title}"
        );
    }
}

#[test]
fn a_numbered_section_in_brackets_completes_the_heading_after_listing_extras() {
    let mut books = stored_book(
        "基礎から学ぶ英語〈Part1-4会話〉 : 例文つき",
        json!(["佐藤"]),
    );
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2025-06-07");
    for (subject, part, expected) in [
        ("英語", "1‐4", json!("copy")),
        ("英語", "5‐6", Value::Null),
        ("英語", "14", Value::Null),
        ("数学", "1‐4", Value::Null),
    ] {
        let mut page = listing(
            &format!("新形式対応 CD2枚付 基礎から学ぶ{subject}[Part {part} 会話]"),
            json!(["佐藤"]),
            Some("架空書房"),
        );
        page["details"]["publishedOn"] = json!("2025-06-07");
        assert_eq!(
            request("inspect", page, books.clone())["editionId"],
            expected
        );
    }
}

#[test]
fn a_collective_first_volume_can_warn_of_a_wish_but_not_identify_its_contributors_book() {
    let mut books = stored_book("自然環境史叢書", json!(["自然環境史研究会"]));
    books[0]["volume"] = json!("1");
    books[0]["editions"][0]["owned"] = json!(false);
    books[0]["editions"][0]["wanted"] = json!(true);
    books[0]["editions"][0]["details"]["publishedOn"] = json!("2024-08-02");
    let mut page = listing(
        "図説自然環境史大全",
        json!(["加藤", "鈴木", "斎藤"]),
        Some("架空書房"),
    );
    page["details"]["publishedOn"] = json!("2024-08-02");
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["decision"]["kind"], "chooseBook");
    assert_eq!(found["otherWanted"], json!(["自然環境史叢書"]));
    assert_eq!(found["bookId"], Value::Null);
    page["details"]["publishedOn"] = json!("2024-08-03");
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_numbered_title_may_be_clipped_but_its_prefix_and_volume_must_agree() {
    let books = json!([{"id":"a","title":"山と海と森を歩いて生き物の暮らしを調べる旅（６）",
        "authors":["佐藤"],"wanted":false,"editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (title, expected) in [
        ("山と海と森を歩いて生き物の暮らしを調べ 〈６〉", true),
        ("山と海と森を歩いて生き物の暮らしを調べ 〈５〉", false),
        ("山と海と森を歩いて生き物の暮らしを追う 〈６〉", false),
    ] {
        let page = json!({"title":title,"authors":["佐藤"]});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"] == "copy",
            expected
        );
    }
}

#[test]
fn a_listing_cut_inside_the_part_of_a_volume_still_names_it() {
    let books = json!([{"id":"book","title":"初めてのWebGL 2 : JavaScriptで開発するリアルタイム3Dアプリケーション",
        "volume":"2","partTitle":"JavaScriptで開発するリアルタイム3Dアプリケーション",
        "authors":["Farhad Ghayour","Diego Cantor","あんどう やすし"],
        "authorRoles":[{"name":"あんどう やすし","role":"訳"}],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784873119373"],
            "details":{"publisher":"オライリー・ジャパン"}}]}]);
    let page = |title: &str| {
        json!({"title":title,"authors":["ファルハード・ガユール","ディエゴ・カントル"],
            "details":{"publisher":"オライリー・ジャパン"}})
    };
    let r = request(
        "inspect",
        page("初めてのＷｅｂＧＬ ２ - ＪａｖａＳｃｒｉｐｔで開発するリアルタイム３Ｄアプ"),
        books.clone(),
    );
    assert_eq!(r["bookId"], "book", "{r}");
    assert_eq!(r["ownership"], "unknownEdition", "{r}");
    // A part the listing gives otherwise is another volume.
    let r = request(
        "inspect",
        page("初めてのＷｅｂＧＬ ２ - Ｐｙｔｈｏｎで開発するリアルタイム３Ｄアプ"),
        books,
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
}

#[test]
fn a_volume_attached_to_the_title_can_have_padding_but_not_a_different_number() {
    let books = json!([{"id":"guide","title":"地形観察記録０２","authors":["田中"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (volume, expected) in [("2", "sameEdition"), ("03", "unowned"), ("20", "unowned")] {
        let page = json!({"title":format!("地形観察記録〈{volume}〉"),"authors":["田中"]});
        assert_eq!(
            request("inspect", page, books.clone())["ownership"],
            expected
        );
    }
}

#[test]
fn an_attached_roman_volume_needs_both_the_matching_number_and_part() {
    let books = json!([{"id":"work","title":"Atlas IV : 春の星空","volume":"IV","partTitle":"春の星空",
        "authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"東社"}}]}]);
    for (title, expected) in [
        ("AtlasIV-アトラス・春の星空", true),
        ("AtlasVI-アトラス・春の星空", false),
        ("AtlasIV-アトラス・夏の星空", false),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"東社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["editionId"] == "copy", expected, "{title}");
    }
}

#[test]
fn a_date_range_in_a_part_title_can_move_but_not_change() {
    let books = json!([{"id":"work","title":"気象日誌 BOOK 2 前編 : 4月-6月",
        "volume":"BOOK 2 前編","partTitle":"4月-6月","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[],"details":{"publisher":"東社"}}]}]);
    for (range, expected) in [("4月ー6月", true), ("4月ー7月", false)] {
        let page = json!({"title":format!("気象日誌 BOOK2〈{range}〉前編"),
            "authors":["山田"],"details":{"publisher":"東社"}});
        let found = request("inspect", page, books.clone());
        assert_eq!(found["editionId"] == "copy", expected, "{range}");
    }
}

#[test]
fn a_part_named_in_angle_brackets_tells_books_of_one_title_apart() {
    let book = |id: &str, title: &str| {
        json!({"id":id,"title":title,"authors":["山田"],"wanted":false,
            "editions":[{"id":format!("{id}-copy"),"owned":true,"isbns":[],
                "details":{"publisher":"北社"}}]})
    };
    let page =
        |title: &str| json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
    let r = request(
        "inspect",
        page("迷宮都市〈ナイトウォッチャーズ〉"),
        json!([book("other", "迷宮都市〈ハイエンダーズ〉")]),
    );
    assert_eq!(r["ownership"], "unowned", "{r}");
    let r = request(
        "inspect",
        page("迷宮都市〈ナイトウォッチャーズ〉"),
        json!([
            book("book", "迷宮都市〈ナイトウォッチャーズ〉"),
            book("other", "迷宮都市〈ハイエンダーズ〉")
        ]),
    );
    assert_eq!(r["bookId"], "book", "{r}");
    // The catalogue may give the part as a subtitle, and a store may put the years in the same
    // brackets.
    let r = request(
        "inspect",
        page("迷宮都市【ナイトウォッチャーズ】"),
        json!([book("book", "迷宮都市〈ナイトウォッチャーズ〉")]),
    );
    assert_eq!(r["bookId"], "book", "{r}");
    let r = request(
        "inspect",
        page("迷宮都市の歩き方の教科書〈令和０９－１０年〉"),
        json!([book("book", "令和09-10年 迷宮都市の歩き方の教科書")]),
    );
    assert_eq!(r["bookId"], "book", "{r}");
}

/// A part is a volume by another name: a title without it is offered, and is another book with an
/// ISBN of its own.
#[test]
fn a_part_that_only_one_title_names_does_not_settle_the_book() {
    let same = ["b", "b"];
    for (listed, stored, expected) in [
        ("図録 (発展編)", "図録", ["chooseBook", "other"]),
        (
            "迷宮都市〈ハイエンダーズ〉",
            "迷宮都市",
            ["chooseBook", "other"],
        ),
        ("図録〈発展編〉", "図録 (発展編)", same),
        ("図録 (発展編)", "図録 (入門編)", ["other", "other"]),
        ("設計Ⅲ応用編", "設計Ⅲ応用編", same),
        // A collection in the same brackets is no part.
        ("物語〈北選書〉", "物語", same),
    ] {
        for (listed, stored) in [(listed, stored), (stored, listed)] {
            assert_eq!(beside(listed, stored), expected, "{listed} / {stored}");
        }
    }
    // Beside the volume it names a part is a note of it, and the ISBN leaves the book open.
    assert_eq!(beside("物語 2 (北部編)", "物語 2"), ["b", "chooseBook"]);
    assert_eq!(beside("物語 2 (北部編)", "物語 3"), ["other", "other"]);
}

#[test]
fn a_long_title_cut_before_its_volume_names_the_book_past_a_label_a_note_and_a_gloss() {
    let books = json!([{"id":"book",
        "title":"《無双の剣技》を受け継いで村人に転生した竜騎士、王女の護衛（ナイト）をうっかり任されてしまう 4",
        "authors":["森川 葉","高槻 凪"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9784592231493"],
            "details":{"publisher":"北社"},
            "series":[{"isbn":"9784592231493","name":"架空コミックス"}]}]}]);
    let page = |volume: &str| {
        json!({"title":format!("架空コミックス ＮＯＶＡ 《無双の剣技》を受け継いで村人に転生した竜騎士、王女の護衛をうっか 〈{volume}〉"),
            "authors":["森川葉","高槻凪"],"details":{"publisher":"北社"}})
    };
    let r = request("inspect", page("４"), books.clone());
    assert_eq!(r["bookId"], "book", "{r}");
    let r = request("inspect", page("５"), books);
    assert_eq!(r["ownership"], "unowned", "{r}");
}

#[test]
fn a_named_catalogue_volume_matches_its_spelling_but_not_the_base_title() {
    let mut books = catalog();
    books[0]["volume"] = json!("実践編");
    for (title, expected) in [
        ("設計入門 実践編", json!("book")),
        ("設計入門 入門編", Value::Null),
        ("設計入門", Value::Null),
    ] {
        let page = json!({"title":title, "authors":["山田 太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn a_numbered_listing_can_omit_a_catalogue_part_but_not_change_it() {
    let mut books = catalog();
    books[0]["title"] = json!("設計入門 2");
    books[0]["volume"] = json!("2");
    books[0]["partTitle"] = json!("実践編");
    for (title, expected) in [
        ("設計入門 2", json!("book")),
        ("設計入門 第2巻", json!("book")),
        ("設計入門", Value::Null),
        ("設計入門 3", Value::Null),
        ("設計入門 2 : 理論編", Value::Null),
    ] {
        let page = json!({"title":title, "authors":["山田 太郎"]});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            expected,
            "{title}"
        );
    }
}

#[test]
fn recording_a_volume_already_in_the_title_keeps_the_same_identifier_free_match() {
    for (title, volume) in [
        ("物語 RED", "RED"),
        ("物語 : 霧の城 : 上", "上"),
        ("ルールブック2 (文庫)", "2"),
        ("物語 Vol.04(特典付き)", "Vol.04"),
    ] {
        let mut books = catalog();
        books[0]["title"] = json!(title);
        books[0]["volume"] = json!(volume);
        let page = json!({"title":title,"authors":["山田 太郎"]});
        assert_eq!(request("inspect", page, books)["bookId"], "book", "{title}");
    }
    let mut books = catalog();
    books[0]["title"] = json!("1Q84");
    books[0]["volume"] = json!("1");
    let page = json!({"title":"1Q84","authors":["山田 太郎"]});
    assert_eq!(request("inspect", page, books)["bookId"], Value::Null);
}

#[test]
fn a_sequel_catalogued_without_its_volume_does_not_claim_the_original_or_its_reissue() {
    let sequel = json!({"id":"sequel","title":"変な家","authors":["雨穴"],"wanted":false,
        "editions":[{"id":"two","owned":true,"isbns":["9784864109826"]}]});
    let original = json!({"id":"original","title":"変な家","authors":["雨穴"],"wanted":false,
        "editions":[{"id":"one","owned":true,"isbns":["9784864108454"]}]});
    for (asin, related, label) in [
        ("4864108455", "4864109931", None),
        ("4864109931", "4864108455", Some("あとがき追加収録")),
        ("B0CTGYNSQ4", "4864108455", Some("あとがき追加収録")),
    ] {
        let page = json!({"title":"変な家","authors":["雨穴"],"label":label,
            "identifiers":[{"kind":"amazonAsin","value":asin}],
            "workReferences":[{"kind":"amazonAsin","value":related}]});
        for action in ["inspect", "purchase", "setWish"] {
            let result = request(action, page.clone(), json!([sequel]));
            assert_eq!(result["ownership"], "undetermined");
            assert_eq!(result["decision"]["kind"], "chooseBook");
            assert_eq!(result["bookId"], Value::Null);
        }
        let found = request("inspect", page, json!([sequel, original]));
        assert_eq!(found["bookId"], "original");
        assert_eq!(
            found["ownership"],
            if label.is_none() {
                "sameEdition"
            } else {
                "otherEdition"
            }
        );
    }
}

#[test]
fn a_latin_phrase_in_a_japanese_subtitle_does_not_number_the_book() {
    let books = json!([{"id":"a","title":"竜の巣穴 : I love dragons,I am alone Vol.12",
        "volume":"Vol.12","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("竜の巣穴 〈１２〉", json!("a")),
        ("竜の巣穴 〈１〉", Value::Null),
        ("竜の巣穴 〈１３〉", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn an_unnumbered_heading_cannot_pick_the_first_of_several_volumes() {
    let mut books = json!([
        {"id":"first","title":"ふたりの旅","authors":["森 翠"],"wanted":false,
         "editions":[{"id":"one","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社","publishedMonth":"2021-02"}}]},
        {"id":"next","title":"ふたりの旅 [2]","volume":"[2]","authors":["森 翠"],"wanted":false,
         "editions":[{"id":"two","owned":true,"isbns":["9780131103627"],"details":{"publisher":"北社","publishedMonth":"2022-02"}}]}
    ]);
    let mut page =
        json!({"title":"ふたりの旅","authors":["森／翠"],"details":{"publisher":"北社"}});
    let absent = request("inspect", page.clone(), books.clone());
    assert_eq!(absent["ownership"], "undetermined", "{absent}");
    assert_eq!(absent["bookId"], Value::Null);
    let mut numbered = page.clone();
    numbered["title"] = json!("ふたりの旅 1");
    let first = request("inspect", numbered, books.clone());
    assert_eq!(first["editionId"], "one", "{first}");
    let mut dated = page.clone();
    dated["details"]["publishedMonth"] = json!("2021-02");
    assert_eq!(request("inspect", dated, books.clone())["editionId"], "one");
    // A record with the part in a field of its own would have the volume in one too.
    books[0]["title"] = json!("ふたりの旅 外伝");
    books[1]["title"] = json!("ふたりの旅 外伝 [2]");
    page["partTitle"] = json!("外伝");
    let part = request("inspect", page, books);
    assert_eq!(part["bookId"], "first", "{part}");
}

#[test]
fn a_parallel_title_can_end_in_a_prefixed_volume_and_credits_can_use_catalogue_order() {
    let mut books = stored_book("森の旅 vol.8", json!(["ナツ・アオキ"]));
    books[0]["volume"] = json!("vol.8");
    books[0]["editions"][0]["details"] = json!({"publisher":"北社","publishedMonth":"2021-02"});
    for (name, volume, found) in [
        ("アオキ,ナツ", 8, true),
        ("アオキナツ", 8, true),
        ("アオキ,ナツ", 9, false),
        ("アオキ,フユ", 8, false),
    ] {
        let page = json!({"title":format!("森の旅 = Forest Journey vol.{volume}"),"authors":[name],
            "details":{"publisher":"北社","publishedMonth":"2021-02"}});
        let seen = request("inspect", page, books.clone());
        assert_eq!(seen["bookId"] == "a", found, "{name} {volume}: {seen}");
    }
}

#[test]
fn a_store_number_on_an_unnumbered_book_only_offers_it_under_the_same_writer_and_time() {
    let books = json!([{"id":"a","title":"竜の巣穴","authors":["山田 太郎"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社","publishedOn":"2001-07-01"}}]}]);
    for (authors, date, ownership) in [
        (json!(["山田 太郎"]), "2001-07-01", "undetermined"),
        (json!(["別人"]), "2001-07-01", "unowned"),
        (json!(["山田 太郎"]), "2003-07-01", "unowned"),
    ] {
        let page = json!({"title":"竜の巣穴 (3)","authors":authors,
            "details":{"publisher":"北社","publishedOn":date}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["ownership"], ownership, "{authors} {date}");
        assert_eq!(result["bookId"], Value::Null);
    }
}

#[test]
fn a_volume_listed_by_its_own_name_needs_the_work_and_number_in_a_note() {
    let books = json!([{"id":"a","title":"自然の図鑑 第5巻 鳥","volume":"第5巻","partTitle":"鳥",
        "authors":["編集部"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, book) in [
        ("鳥 (新版 自然の図鑑)", json!("a")),
        ("鳥 (自然の図鑑 5)", json!("a")),
        ("鳥 (自然の図鑑 6)", Value::Null),
        ("魚 (自然の図鑑)", Value::Null),
        ("鳥", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["編集部"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            book,
            "{title}"
        );
    }
}

#[test]
fn volumes_can_share_even_a_numbered_edition_publisher_and_day() {
    for label in [None, Some("第5版"), Some("改訂版")] {
        let details = json!({"publisher":"日経BP","publishedOn":"2025-10-31"});
        let books = json!([{"id":"lower","title":"モダンオペレーティングシステム","authors":["著者"],"wanted":false,
            "editions":[{"id":"lower-ed","label":label,"owned":true,"details":details,"isbns":["9784296071357"]}]}]);
        let mut page = json!({"title":"モダンオペレーティングシステム","authors":["著者"],"label":label,
            "details":details,"isbns":["9784296070992"]});
        let ambiguous = request("inspect", page.clone(), books.clone());
        assert_eq!(ambiguous["ownership"], "undetermined");
        assert_eq!(ambiguous["bookId"], Value::Null);
        let mut volume = page.clone();
        volume["title"] = json!("モダンオペレーティングシステム (上)");
        assert_eq!(
            request("inspect", volume, books.clone())["ownership"],
            "unowned"
        );
        let mut linked = page.clone();
        linked["workIsbns"] = json!(["9784296071357"]);
        let found = request("inspect", linked, books.clone());
        assert_eq!(found["ownership"], "sameEdition");
        assert_eq!(found["editionId"], "lower-ed");
        for action in ["purchase", "recordOwnership", "setWish"] {
            let result = request(action, page.clone(), books.clone());
            assert_eq!(result["decision"]["kind"], "chooseBook");
            assert_eq!(result["editionId"], Value::Null);
        }
        page["isbns"] = json!(["9784296071357"]);
        assert_eq!(request("inspect", page, books)["ownership"], "sameEdition");
    }
}

#[test]
fn a_number_of_discs_does_not_number_the_book() {
    let book = |title: &str, volume: Value| {
        json!([{"id":"a","title":title,"volume":volume,"authors":["山田"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]}])
    };
    for (stored, volume, title, expected) in [
        ("竜の歌", Value::Null, "竜の歌 CD2枚付", json!("a")),
        ("竜の歌", Value::Null, "竜の歌 2", Value::Null),
        ("竜の歌 3", json!("3"), "竜の歌 3 CD2枚付", json!("a")),
        ("竜の歌 3", json!("3"), "竜の歌 2 CD2枚付", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, book(stored, volume));
        assert_eq!(result["bookId"], expected, "{stored} / {title}");
        assert_eq!(result["editionId"], Value::Null, "{stored} / {title}");
    }
}

#[test]
fn the_first_number_of_a_part_the_catalogue_leaves_out_is_still_that_part() {
    let books = json!([{"id":"a","title":"竜の歌 上","volume":"上","authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("竜の歌 上 1", json!("a")),
        ("竜の歌 上 2", Value::Null),
        ("竜の歌 下 1", Value::Null),
        ("竜の歌 1", Value::Null),
    ] {
        let page = json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
        let result = request("inspect", page, books.clone());
        assert_eq!(result["bookId"], expected, "{title}");
        assert_eq!(result["editionId"], Value::Null, "{title}");
    }
}

#[test]
fn a_listing_that_restates_the_subtitle_of_a_volume_with_words_of_its_own_names_it() {
    let books = json!([{"id":"a","title":"Sound Atlas Vol.12 : Jazz Cover Design issue",
        "authors":["北社編集部"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    for (title, book) in [
        (
            "Sound Atlas〈VOL.12〉―A Visual History of 100 Years Jazz Cover Design issue",
            json!("a"),
        ),
        (
            "Sound Atlas〈VOL.12〉―A Visual History of 100 Years Rock Poster issue",
            Value::Null,
        ),
        (
            "Sound Atlas〈VOL.13〉―A Visual History of 100 Years Jazz Cover Design issue",
            Value::Null,
        ),
    ] {
        let page = json!({"title":title,"authors":["北社編集部"],"details":{"publisher":"北社"}});
        assert_eq!(
            request("inspect", page, books.clone())["bookId"],
            book,
            "{title}"
        );
    }
    // Without the publisher to confirm it, the count of years in the subtitle numbers no other
    // volume: the book is still one to ask about.
    let page = json!({"title":"Sound Atlas〈VOL.12〉―A Visual History of 100 Years Jazz Cover Design issue",
        "authors":["北社編集部"],"details":{"publisher":"南社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
}

#[test]
fn the_systems_a_book_supports_number_no_volume() {
    let books = |title: &str| {
        northern_book(
            title,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        )
    };
    for (stored, title, expected) in [
        (
            "竜フォン芸人のスゴい竜フォン14 : 超絶便利なテクニック136",
            "竜フォン芸人のスゴい竜フォン１４ 超絶便利なテクニック１３６―１４／Ｐｌｕｓ／Ｐｒｏ／Ｐｒｏ Ｍａｘ対応",
            json!("a"),
        ),
        (
            "竜フォン芸人のスゴい竜フォン14 : 超絶便利なテクニック136",
            "竜フォン芸人のスゴい竜フォン１５ 超絶便利なテクニック１３６―１５／Ｐｌｕｓ対応",
            Value::Null,
        ),
        // A catalogue spells the circled `超` as `マル超`; the count of tips runs into its word.
        // The record names none of the models the listing supports, so the book is only offered.
        (
            "竜フォン芸人のマル超スゴい竜フォン : 超絶便利なテクニック125",
            "竜フォン芸人の超スゴい竜フォン―超絶便利なテクニック１２５ １１／Ｐｒｏ／ＸＳ／Ｘ対応",
            Value::Null,
        ),
        // A catalogue gives the reading of Latin letters in brackets.
        (
            "IT (アイティ) 竜パスポート 2012年版",
            "ＩＴ竜パスポート〈２０１２年版〉",
            json!("a"),
        ),
        // The record does not state the `CBT` the listing supports.
        (
            "IT (アイティ) 竜パスポート 2012年版",
            "ＩＴ竜パスポートＣＢＴ対応〈２０１２年版〉",
            Value::Null,
        ),
    ] {
        let r = request("inspect", northern(title), books(stored));
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
    let r = request(
        "inspect",
        northern("ＩＴ竜パスポートＣＢＴ対応〈２０１３年版〉"),
        books("IT (アイティ) 竜パスポート 2012年版"),
    );
    assert_ne!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn digits_between_single_letters_abbreviate_a_label_and_number_nothing() {
    let r = request(
        "inspect",
        listing(
            "ａ２ｉ ＢＯＯＫＳ 新しい竜解析の教科書 - データと経営を結び付ける解析",
            json!(["山田 一郎"]),
            Some("架空書房"),
        ),
        stored_book(
            "新しい竜解析の教科書 : データと経営を結び付ける解析",
            json!(["山田,一郎"]),
        ),
    );
    assert_eq!(r["bookId"], "a", "{r}");
}

#[test]
fn a_volume_a_store_names_by_its_part_title_is_only_offered() {
    let r = request(
        "inspect",
        listing(
            "架空文庫 竜さま河岸見世相談処 未練づくし",
            json!(["山田 一郎"]),
            Some("架空書房"),
        ),
        stored_book("竜さま河岸見世相談処. [2]", json!(["山田,一郎"])),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
}

#[test]
fn a_half_of_a_volume_the_catalogue_joins_to_its_number_is_that_half() {
    let books = json!([{"id":"a","title":"竜のデモクラシー 第1巻上","volume":"第1巻上",
        "authors":["山田"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    for (title, expected) in [
        ("北社文庫 竜のデモクラシー〈第１巻（上）〉", json!("a")),
        ("北社文庫 竜のデモクラシー〈第１巻（下）〉", Value::Null),
    ] {
        let r = request("inspect", northern(title), books.clone());
        assert_eq!(r["bookId"], expected, "{title}: {r}");
    }
}

#[test]
fn a_catalogue_may_leave_out_the_name_of_a_volume_but_not_what_sets_its_book_apart() {
    let books = json!([{"id":"a","title":"竜発世界大戦 1","volume":"1","authors":["山田"],
        "wanted":false,"editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"},
            "series":[{"isbn":"9780306406157","name":"北社ノベルス ; 34-174"}]}]}]);
    let r = request(
        "inspect",
        northern("北社ノベルス 竜発世界大戦〈１〉同志国開戦"),
        books.clone(),
    );
    assert_eq!(r["ownership"], "unknownEdition", "{r}");
    let r = request(
        "inspect",
        northern("北社ノベルス 竜発世界大戦〈１〉別冊"),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    let r = request(
        "inspect",
        northern(
            "北社ノベルス 竜発世界大戦 〈１〉 - いろんな竜を覗き見！小冊子付き特装版 （特装版）",
        ),
        books,
    );
    assert_ne!(r["ownership"], "sameEdition", "{r}");
}

#[test]
fn a_volume_in_kanji_is_the_volume_of_that_number() {
    for (listed, volume) in [
        ("九", "9"),
        ("十", "10"),
        ("第十二巻", "12"),
        ("二十", "20"),
        ("第二十一巻", "21"),
        ("拾弐", "12"),
    ] {
        for stored in ["9", "10", "12", "20", "21"] {
            let page = json!({"title":format!("星の設計 {listed}"),"authors":["山田 太郎"]});
            let books =
                json!([{"id":"b","title":"星の設計","volume":stored,"authors":["山田 太郎"]}]);
            let expected = if stored == volume { "b" } else { "other" };
            assert_eq!(
                verdict("inspect", page, books),
                expected,
                "{listed} / {stored}"
            );
        }
    }
}

#[test]
fn a_kanji_volume_glued_to_the_end_of_the_recorded_title_is_not_read_twice() {
    for (listed, expected) in [("星の設計二", "b"), ("星の設計三", "other")] {
        let page = json!({"title":listed,"authors":["山田 太郎"]});
        let books = json!([{"id":"b","title":"星の設計二","volume":"二","authors":["山田 太郎"]}]);
        assert_eq!(verdict("inspect", page, books), expected, "{listed}");
    }
    // Nor is the volume of a page with a field of its own for it, behind a label in the record.
    for (stored, expected) in [
        ("北文庫 星の設計二", "chooseBook"),
        ("北文庫 星の設計三", "other"),
    ] {
        let page = json!({"title":"星の設計二","volume":"二","authors":["山田 太郎"]});
        let books = json!([{"id":"b","title":stored,"authors":["山田 太郎"]}]);
        assert_eq!(verdict("inspect", page, books), expected, "{stored}");
    }
    // After Latin letters the volume is a word of its own, which digits may spell as well.
    for (volume, recorded) in [("二", "2"), ("2", "二")] {
        let page = json!({"title":"ABC二 : 街の話","volume":volume,"authors":["山田 太郎"],
            "isbns":["9780262033848"]});
        let books = json!([{"id":"b","title":"ABC二 : 街の話","volume":recorded,
            "authors":["山田 太郎"]}]);
        assert_eq!(
            verdict("inspect", page, books),
            "b",
            "{volume} / {recorded}"
        );
    }
    // A volume can be a word as well.
    let page = json!({"title":"冒険世界悪","volume":"悪","authors":["山田 太郎"]});
    let books =
        json!([{"id":"b","title":"冒険世界悪 竜の巣穴","volume":"悪","authors":["山田 太郎"]}]);
    assert_eq!(verdict("inspect", page, books), "chooseBook");
}

#[test]
fn a_volume_is_the_same_however_a_title_writes_it_and_whatever_finds_the_book() {
    let same = ["b", "b", "b/e", "chooseBook", "b/e"];
    let other = [
        "other",
        "other",
        "conflictingEvidence",
        "other",
        "conflictingEvidence",
    ];
    for (notations, following) in [
        (
            &[
                " 上",
                "上",
                "(上)",
                " (上)",
                "〈上〉",
                "[上]",
                "【上】",
                "《上》",
                " 上巻",
                "上巻",
                "(上巻)",
            ][..],
            &[("上", "下")][..],
        ),
        (
            &[
                " 12",
                "12",
                "(12)",
                " (12)",
                "〈12〉",
                "[12]",
                " 12巻",
                "12巻",
                " 第12巻",
                "第12巻",
                "(第12巻)",
                " 第12編",
                " 第12篇",
                " #12",
                " vol.12",
                "vol.12",
                " XII",
                "XII",
                " Ⅻ",
                "Ⅻ",
                " Part 12",
                " PART XII",
                " Part12",
                "(Part 12)",
            ],
            &[("12", "13"), ("XII", "XIII"), ("Ⅻ", "XIII")],
        ),
        (
            &[
                " 3",
                "3",
                " 三",
                "三",
                "(三)",
                " 参",
                "参",
                " Ⅲ",
                "Ⅲ",
                " 第三巻",
                "第三巻",
            ],
            &[("3", "4"), ("三", "四"), ("参", "四"), ("Ⅲ", "Ⅳ")],
        ),
        (
            &[" 前編", "前編", "(前編)", " 前篇", "前篇", "(前篇)"],
            &[("前", "後")],
        ),
        (
            &[" 21", "21", " 二十一", "二十一", "(二十一)", "第二十一巻"],
            &[("21", "22"), ("二十一", "二十二")],
        ),
    ] {
        let title = |volume: &str| format!("竜の騎士{volume}");
        let next = |volume: &str| {
            title(
                &following
                    .iter()
                    .fold(volume.to_owned(), |text, (from, to)| text.replace(from, to)),
            )
        };
        // One shelf holds the volume and the next one in every notation.
        let volume = notations.iter().map(|stored| title(stored));
        let books: Vec<Value> = volume
            .chain(notations.iter().map(|stored| next(stored)))
            .enumerate()
            .map(|(id, title)| json!({"id":id.to_string(),"title":title,"authors":["山田 太郎"]}))
            .collect();
        let own: Vec<String> = (0..notations.len()).map(|id| id.to_string()).collect();
        for listed in notations {
            let page = json!({"title":title(listed),"authors":["山田 太郎"]});
            let found = request("inspect", page, shelf(json!(books)));
            assert_eq!(found["decision"]["bookIds"], json!(own), "{listed}");
        }
        for (listed, stored) in notations.iter().zip(notations.iter().cycle().skip(1)) {
            let found = answers(&title(listed), &title(stored));
            assert_eq!(found, same, "{listed} / {stored}");
            let found = answers(&title(listed), &next(stored));
            assert_eq!(found, other, "{listed} / {}", next(stored));
        }
    }
}

#[test]
fn a_volume_before_other_words_of_the_title_is_the_same_however_it_is_written() {
    for (listed, stored, expected) in [
        ("竜の騎士 12 黄昏", "竜の騎士12 黄昏", true),
        ("竜の騎士12 黄昏", "竜の騎士 12 : 黄昏", true),
        ("竜の騎士〈12〉黄昏", "竜の騎士12 黄昏", true),
        ("竜の騎士 第12巻 黄昏", "竜の騎士12 黄昏", true),
        ("竜の騎士上巻 黄昏", "竜の騎士 (上) 黄昏", true),
        ("竜の騎士13 黄昏", "竜の騎士 12 黄昏", false),
        ("竜の騎士下巻 黄昏", "竜の騎士 (上) 黄昏", false),
        // A word that only begins or ends with the characters of a volume is not one.
        ("海上の物語", "海の物語 上", false),
        ("千一夜", "千夜 1", false),
        ("竜の騎士2", "竜の騎士 12", false),
        ("竜の騎士1", "竜の騎士 11", false),
        ("竜のきし2黄昏 1", "竜のきし12 黄昏", false),
        ("特撮SFX", "特撮SF 10", false),
    ] {
        for (listed, stored) in [(listed, stored), (stored, listed)] {
            let [alone, numbered, _, named, _] = answers(listed, stored);
            let wanted = if expected {
                ["b", "b", "chooseBook"]
            } else {
                ["other"; 3]
            };
            assert_eq!([alone, numbered, named], wanted, "{listed} / {stored}");
        }
    }
}

#[test]
fn a_part_behind_the_number_of_a_volume_is_not_the_volume() {
    for part in ["第5編", "第5篇"] {
        let page = json!({"title":format!("竜の騎士 10({part}) (囚われの女 2)"),
            "authors":["山田 太郎"]});
        for (stored, expected) in [("10", "b"), ("5", "other")] {
            let books =
                json!([{"id":"b","title":"竜の騎士","volume":stored,"authors":["山田 太郎"]}]);
            assert_eq!(
                verdict("inspect", page.clone(), books),
                expected,
                "{part} / {stored}"
            );
        }
    }
}

/// The book has the writer, the publisher and the day of the page, so that the titles decide.
#[test]
fn a_page_without_a_number_reads_a_volume_the_same_with_or_without_spaces() {
    let details = json!({"publisher":"北社","publishedOn":"2014-04-01"});
    // One stem ends with a long vowel mark, which a comparison may leave out.
    let titles = |volume: &str| {
        ["竜の騎士", "竜のマスター"].map(|stem| {
            [format!("{stem}{volume}"), format!("{stem} {volume}")]
                .into_iter()
                .flat_map(|title| [format!("{title} (北文庫)"), title])
                .collect::<Vec<_>>()
        })
    };
    for (expected, volumes) in [
        (
            "b/e",
            &[
                ("1", ""),
                ("", "1"),
                ("一", ""),
                ("", "一"),
                ("2 黄昏", "2"),
                ("2", "2 黄昏"),
                ("上 黄昏", "上"),
                ("上", "上 黄昏"),
                ("三 黄昏", "三"),
                ("三", "三 黄昏"),
            ][..],
        ),
        // The book may have been stored without the volume that the page gives.
        (
            "chooseBook",
            &[
                ("4", ""),
                ("#4", ""),
                ("第4巻", ""),
                ("第4編", ""),
                ("三", ""),
                ("上", ""),
                ("下", ""),
                ("後編", ""),
            ],
        ),
        (
            "other",
            &[
                ("", "4"),
                ("", "第4巻"),
                ("", "三"),
                ("", "上"),
                ("", "下"),
                ("", "2024"),
                ("4", "5"),
                ("三", "四"),
                ("二三", "二"),
                ("二三", "二四"),
                ("上", "下"),
                ("下", "4"),
                ("2 黄昏", "3"),
                ("3", "2 黄昏"),
                ("上 黄昏", "下"),
                ("下", "上 黄昏"),
                ("三 黄昏", "四"),
                ("四", "三 黄昏"),
            ],
        ),
    ] {
        for (listed, stored) in volumes {
            // A volume alone may also stand in its own field.
            let field = Some(stored).filter(|text| !text.is_empty() && !text.contains(' '));
            for (pages, books) in titles(listed).iter().zip(titles(stored)) {
                // The pairs have the spaces in every combination and the collection on one side.
                for (page, title) in pages.iter().zip(books.iter().cycle().skip(1)) {
                    let page = json!({"title":page,"authors":["山田 太郎"],"details":details});
                    for volume in std::iter::once(None).chain(field.map(Some)) {
                        let books = json!([{"id":"b","title":title,"volume":volume,
                            "authors":["山田 太郎"],
                            "editions":[{"id":"e","owned":true,"details":details}]}]);
                        assert_eq!(
                            verdict("inspect", page.clone(), books.clone()),
                            expected,
                            "{page} / {books}"
                        );
                    }
                }
            }
        }
    }
}

/// The publisher leaves it to the titles to tell a volume from a part of the name.
#[test]
fn a_page_without_a_number_or_a_day_reads_the_word_that_ends_with_a_volume() {
    let details = json!({"publisher":"北社"});
    for (listed, stored, part, expected) in [
        ("竜の騎士上 黄昏", "竜の騎士 上", None, "b/e"),
        ("竜の騎士#5 黄昏", "竜の騎士 #5", None, "b/e"),
        (
            "竜の騎士 外伝後編",
            "竜の騎士 外伝後編 : 黄昏",
            Some("黄昏"),
            "b/e",
        ),
        (
            "竜の騎士 外伝後編 : 黄昏",
            "竜の騎士 外伝後編",
            Some("外伝後編"),
            "b/e",
        ),
        (
            "竜の騎士 外伝 後編",
            "竜の騎士 外伝後編",
            Some("外伝後編"),
            "b/e",
        ),
        (
            "竜の騎士 外伝後編",
            "竜の騎士 外伝前編 : 黄昏",
            Some("黄昏"),
            "other",
        ),
        // The number may be the version that the book is about.
        ("Windows11 入門", "Windows 11", None, "chooseBook"),
        ("Windows 11 入門", "Windows 11", None, "chooseBook"),
    ] {
        let page = json!({"title":listed,"authors":["山田 太郎"],"details":details});
        for part in [None, part] {
            let books = json!([{"id":"b","title":stored,"partTitle":part,
                "authors":["山田 太郎"],
                "editions":[{"id":"e","owned":true,"details":details}]}]);
            assert_eq!(
                verdict("inspect", page.clone(), books),
                expected,
                "{listed} / {stored} {part:?}"
            );
        }
    }
}

#[test]
fn a_number_of_the_title_stays_part_of_it_beside_a_volume_in_its_own_field() {
    for (stored, volume, listed, expected) in [
        ("Windows 11", "上", "Windows 11 上", "b"),
        ("Windows 11", "上", "Windows 11 (上)", "b"),
        ("Windows 11", "上", "Windows 10 上", "other"),
        ("Windows 11", "上", "Windows 11 下", "other"),
        ("Windows11", "上", "Windows 11 上", "b"),
        ("Windows11", "上", "Windows 10 上", "other"),
        ("竜の騎士 12", "12", "竜の騎士 12", "b"),
        ("竜の騎士 12", "第12巻", "竜の騎士 12", "b"),
    ] {
        let book = json!([{"id":"b","title":stored,"volume":volume,"authors":["山田 太郎"]}]);
        for isbns in [json!([]), json!(["9780262033848"])] {
            let page = json!({"title":listed,"authors":["山田 太郎"],"isbns":isbns});
            assert_eq!(
                verdict("inspect", page, book.clone()),
                expected,
                "{listed} / {stored} {volume}"
            );
        }
    }
    // A page with a field of its own for the volume keeps the number in its title as well.
    let details = json!({"publisher":"北社"});
    let books = json!([{"id":"b","title":"竜の騎士 3","volume":"1","authors":["山田 太郎"],
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"],"details":details}]}]);
    for (volume, expected) in [("1", "chooseBook"), ("2", "other")] {
        let page = json!({"title":"竜の騎士3","volume":volume,"authors":["山田 太郎"],
            "isbns":["9780262033848"],"details":details});
        assert_eq!(
            verdict("inspect", page, books.clone()),
            expected,
            "{volume}"
        );
    }
}
