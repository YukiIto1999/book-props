//! Books that appear anew every year.
use super::{listing, northern, northern_book, request, stored_book};
use serde_json::{Value, json};

#[test]
fn annual_headings_keep_the_subject_when_the_series_moves_or_the_exam_changes() {
    let mut books = stored_book("DX試験過去問題集短期合格. 令和6年度秋期", json!([]));
    let mut page = listing(
        "短期合格DX試験過去問題集〈令和7年度春期〉",
        json!(["佐藤"]),
        Some("架空書房"),
    );
    let result = request("inspect", page.clone(), books.clone());
    assert_eq!(result["ownership"], "otherEdition", "{result}");
    page["title"] = json!("短期合格DX試験過去問題集〈令和6年度秋期〉");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "copy"
    );
    books[0]["title"] = json!("DX試験 : 対応科目DX 2024年版");
    page["title"] = json!("架空文庫 DX試験CBT対応〈2025年版〉");
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["decision"]["bookIds"], json!(["a"]), "{found}");
    page["title"] = json!("架空文庫 AX試験CBT対応〈2025年版〉");
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn an_annual_volume_may_spell_its_era_year_in_kanji_or_add_the_western_year() {
    let books = |title: &str| {
        json!([{"id":"book","title":title,"authors":["北社出版株式会社"],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9784297158170"],
                "details":{"publisher":"北社"}}]}])
    };
    let page =
        |title: &str| json!({"title":title,"authors":["北社出版"],"details":{"publisher":"北社"}});
    for (listing, stored) in [
        (
            "作図暦手帳〈令和９年（２０２７）〉",
            "令和九年作図暦手帳2027",
        ),
        ("作図暦手帳〈平成１年〉", "平成元年作図暦手帳"),
    ] {
        let r = request("inspect", page(listing), books(stored));
        assert_eq!(r["bookId"], "book", "{listing} {r}");
    }
    for listing in [
        "作図暦手帳〈令和１０年（２０２８）〉",
        "作図暦手帳〈令和８年（２０２６）〉",
    ] {
        let r = request("inspect", page(listing), books("令和九年作図暦手帳2027"));
        assert_eq!(r["ownership"], "unowned", "{listing} {r}");
    }
}

#[test]
fn a_shared_exam_year_is_not_evidence_for_another_subject() {
    let book = |topic: &str| {
        json!({"id":topic,"title":format!("実力講座 {topic} 令和08年"),
        "authors":["資格研究会"],"wanted":false,
        "editions":[{"id":topic,"owned":true,"isbns":[],"details":{"publisher":"北社"}}]})
    };
    let page = json!({"title":"実力講座 建築構造 令和０８年","authors":["資格研究会"],
        "details":{"publisher":"北社","publishedOn":"2025-12-21"}});
    assert_eq!(
        request("inspect", page.clone(), json!([book("施工管理")]))["ownership"],
        "unowned"
    );
    assert_eq!(
        request("inspect", page, json!([book("施工管理"), book("建築構造")]))["editionId"],
        "建築構造"
    );
}

#[test]
fn a_volume_that_states_the_year_of_an_annual_book_is_its_edition() {
    let book = |id: &str, volume: &str, isbn: &str| {
        json!({"id":id,"title":format!("竜の年鑑 {volume}"),"volume":volume,"authors":["山田"],
            "wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":[isbn],"details":{"publisher":"北社"}}]})
    };
    let page =
        |title: &str| json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}});
    let era = json!([book("a", "令和09年", "9780306406157")]);
    for (title, edition) in [
        ("竜の年鑑 令和9年", json!("copy")),
        ("竜の年鑑 (令和09年)", json!("copy")),
        ("竜の年鑑 (令和10年)", Value::Null),
    ] {
        assert_eq!(
            request("inspect", page(title), era.clone())["editionId"],
            edition,
            "{title}"
        );
    }
    let annual = json!([book("a", "2027年版", "9780306406157")]);
    for (title, ownership) in [
        ("竜の年鑑 2027年版", "sameEdition"),
        ("竜の年鑑 (2027年版)", "sameEdition"),
        ("竜の年鑑 2028年版", "otherEdition"),
    ] {
        assert_eq!(
            request("inspect", page(title), annual.clone())["ownership"],
            ownership,
            "{title}"
        );
    }
    for (volume, title, edition) in [
        ("2025〜2026年", "竜の年鑑 2025-26年", json!("copy")),
        ("2025〜2026年", "竜の年鑑 2024年", Value::Null),
        ("2024年上半期", "竜の年鑑 2024年(上半期)", json!("copy")),
        ("2024年上半期", "竜の年鑑 2024年(下半期)", Value::Null),
    ] {
        let books = json!([book("a", volume, "9780306406157")]);
        assert_eq!(
            request("inspect", page(title), books)["editionId"],
            edition,
            "{title} / {volume}"
        );
    }
    let years = json!([
        book("a", "2027年版", "9780306406157"),
        book("b", "2028年版", "9780131103627")
    ]);
    for (title, book) in [("竜の年鑑 2027年版", "a"), ("竜の年鑑 2028年版", "b")] {
        let r = request("inspect", page(title), years.clone());
        assert_eq!(r["bookId"], book, "{title}");
        assert_eq!(r["ownership"], "sameEdition");
    }
}

#[test]
fn a_range_an_era_or_a_term_of_years_states_the_edition_of_an_annual_book() {
    let edition = |id: &str, label: &str, isbn: &str| json!({"id":id,"label":label,"owned":true,"isbns":[isbn],"details":{"publisher":"北社"}});
    for (labels, titles) in [
        (
            ["2025〜2026年版", "2026〜2027年版"],
            [
                ("竜試験教科書〈２０２６－２０２７年版〉", "newer"),
                ("竜試験教科書〈２０２６～２７年版〉", "newer"),
                ("竜試験教科書 2025-2026年版", "older"),
            ],
        ),
        (
            ["2026年度版", "2027年度版"],
            [
                ("竜試験教科書〈令和９年度〉", "newer"),
                ("竜試験教科書 令和8年度版", "older"),
                ("竜試験教科書 (2027年度)", "newer"),
            ],
        ),
        (
            ["令和6年度春期", "令和6年度秋期"],
            [
                ("竜試験教科書〈令和６年度秋期〉", "newer"),
                ("竜試験教科書 2024年度春期", "older"),
                ("竜試験教科書〈２０２４年度秋期〉", "newer"),
            ],
        ),
        (
            ["令和6年度春期", "令和6年度秋期"],
            [
                ("竜試験教科書 令和6年度【秋期】", "newer"),
                ("竜試験教科書 2024年度版〈春期〉", "older"),
                ("竜試験教科書 令和6年度版 秋期", "newer"),
            ],
        ),
        (
            ["2024年度上半期", "2024年度下半期"],
            [
                ("竜試験教科書 2024年度【上半期】", "older"),
                ("竜試験教科書 2024年度版(下半期)", "newer"),
                ("竜試験教科書 令和6年度 下半期", "newer"),
            ],
        ),
        (
            ["2024年度版", "2025年度版"],
            [
                ("竜試験教科書 令和6年(2024年)度版", "older"),
                ("竜試験教科書 2025(令和7)年度版", "newer"),
                ("竜試験教科書 令和七年度", "newer"),
            ],
        ),
    ] {
        let books = northern_book(
            "竜試験教科書",
            json!([
                edition("older", labels[0], "9780306406157"),
                edition("newer", labels[1], "9780131103627")
            ]),
        );
        for (title, expected) in titles {
            let r = request("inspect", northern(title), books.clone());
            assert_eq!(r["editionId"], expected, "{title}: {r}");
        }
    }
}

#[test]
fn an_annual_is_one_book_a_year_however_its_year_is_written() {
    for (listed, stored, ownership) in [
        // The year of an era, and the same year once more in the other calendar.
        ("令和六年度版", "2024年度版", "sameEdition"),
        ("令和06年度版", "令和6年度版", "sameEdition"),
        ("令和6年(2024年)版", "2024年版", "sameEdition"),
        ("令和6年度(2024年度)版", "2024年度版", "sameEdition"),
        ("2024(令和6)年度版", "令和6年度版", "sameEdition"),
        ("2024(令和6)年度版", "令和7年度版", "otherEdition"),
        // A range of years. Without `版` it may be a part of the title.
        ("〈2025～26年版〉", "2025-2026年版", "sameEdition"),
        ("〈2025～26年版〉", "2024年版", "otherEdition"),
        ("〈2025～26年〉", "2024年版", "undetermined"),
        // A part of the year. Both of them make up the year.
        ("2024年度版〈春期〉", "2024年度版 春期", "sameEdition"),
        ("令和6年度【春期】", "令和6年度【秋期】", "otherEdition"),
        ("令和02年【春期】", "令和02年【秋期】", "otherEdition"),
        ("2024年【上半期】", "2024年下半期", "otherEdition"),
        ("令和04年度【春期】【秋期】", "令和4年度版", "sameEdition"),
        (
            "令和04年度【春期】【秋期】",
            "令和4年度【春期】",
            "unknownEdition",
        ),
        // The year of an era that has long ended.
        ("昭和100年版", "2025年版", "sameEdition"),
        // The year alone at the end of the title. It tells neither half a year nor a range, and
        // explains no other number.
        ("2024", "2024年版", "sameEdition"),
        ("2024年版", "2024", "sameEdition"),
        ("2025年版", "2024", "unowned"),
        ("2024年版", "3 2024", "undetermined"),
        ("2024〜2025", "2024〜2025年版", "sameEdition"),
        ("2024", "2024年度春期", "undetermined"),
        ("2023", "2023〜24年版", "undetermined"),
        ("2023〜2024", "2024〜2025年版", "undetermined"),
    ] {
        let books = northern_book(
            &format!("竜の年鑑 {stored}"),
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        );
        let found = request("inspect", northern(&format!("竜の年鑑 {listed}")), books);
        assert_eq!(
            found["ownership"], ownership,
            "{listed} / {stored}: {found}"
        );
    }
}

#[test]
fn a_page_with_an_isbn_tells_years_apart_as_a_page_without_one() {
    let record = |(title, label): (&str, Option<&str>)| {
        northern_book(
            title,
            json!([{"id":"copy","label":label,"owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        )
    };
    // The year is the label or the end of the title, in the record as on the page.
    let labelled = ("竜の年鑑", Some("2024年版"));
    let titled = ("竜の年鑑 2024年版", None);
    let spring = ("竜の過去問", Some("令和6年度春期"));
    for (stored, listed, ownership) in [
        (
            labelled,
            ("竜の年鑑", Some("2025年版")),
            ["otherEdition"; 2],
        ),
        (labelled, ("竜の年鑑 2025年版", None), ["otherEdition"; 2]),
        (titled, ("竜の年鑑", Some("2025年版")), ["otherEdition"; 2]),
        (titled, ("竜の年鑑 2025年版", None), ["otherEdition"; 2]),
        (labelled, ("竜の年鑑 令和7年版", None), ["otherEdition"; 2]),
        (
            labelled,
            ("竜の年鑑〈2025～26年版〉", None),
            ["otherEdition"; 2],
        ),
        (
            spring,
            ("竜の過去問 令和6年度【秋期】", None),
            ["otherEdition"; 2],
        ),
        // Another ISBN of the same year may be that of another edition.
        (
            labelled,
            ("竜の年鑑 令和6年版", None),
            ["sameEdition", "unknownEdition"],
        ),
        (
            titled,
            ("竜の年鑑", Some("2024年版")),
            ["sameEdition", "unknownEdition"],
        ),
        (
            spring,
            ("竜の過去問 令和6年度【春期】", None),
            ["sameEdition", "unknownEdition"],
        ),
    ] {
        let found = [json!([]), json!(["9780131103627"])].map(|isbns| {
            let mut page = northern(listed.0);
            page["label"] = json!(listed.1);
            page["isbns"] = isbns;
            request("inspect", page, record(stored))["ownership"].clone()
        });
        assert_eq!(found, ownership, "{listed:?} / {stored:?}");
    }
    // The writers of an annual change over the years.
    let mut books = record(labelled);
    books[0]["authors"] = json!(["山田", "佐藤"]);
    let page = json!({"title":"竜の年鑑 2025年版","authors":["山田","鈴木"],
        "isbns":["9780131103627"],"details":{"publisher":"北社"}});
    let found = request("inspect", page, books);
    assert_eq!(found["ownership"], "otherEdition", "{found}");
}

#[test]
fn the_title_of_an_annual_may_follow_its_year_at_once() {
    for (listed, stored, ownership) in [
        ("令和6年版警察白書", "警察白書 令和6年版", "sameEdition"),
        ("警察白書〈令和6年版〉", "令和6年版警察白書", "sameEdition"),
        ("2024年版警察白書", "警察白書 令和6年版", "sameEdition"),
        ("令和7年版警察白書", "警察白書 令和6年版", "otherEdition"),
        ("令和8年竜宮館暦", "竜宮館暦 令和8年", "unknownEdition"),
        ("令和9年竜宮館暦", "竜宮館暦 令和8年", "unowned"),
        // A year at the end repeats the one before only if it is the same.
        ("小学3年生の漢字 2025", "小学3年生の漢字 2024", "unowned"),
        (
            "令和八年作図暦手帳2026",
            "作図暦手帳 2026年版",
            "sameEdition",
        ),
        // A work whose name begins with a year.
        ("2000年の夏休み", "1999年の夏休み", "unowned"),
        // The long vowel mark after the year is a dash.
        (
            "竜の時代 2024年版ー戦後",
            "竜の時代 2024年版―戦後",
            "sameEdition",
        ),
    ] {
        let books = northern_book(
            stored,
            json!([{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        );
        let found = request("inspect", northern(listed), books);
        assert_eq!(
            found["ownership"], ownership,
            "{listed} / {stored}: {found}"
        );
    }
}

#[test]
fn a_year_tells_neither_the_part_of_it_nor_the_edition_of_other_years() {
    for (title, label, ownership) in [
        (
            "竜の年鑑 2024年度版 下半期",
            "2024年度版 下半期",
            "sameEdition",
        ),
        ("竜の年鑑 2024年度春期", "2024年度", "unknownEdition"),
        ("竜の年鑑 2024年度春期", "2024年", "unknownEdition"),
        ("竜の年鑑 2024年度春期", "2024年度版", "unknownEdition"),
        ("竜の年鑑 2024年度", "2024年度春期", "unknownEdition"),
        ("竜の年鑑〈2025〜2026年〉", "2025〜2026年", "sameEdition"),
        ("竜の年鑑〈2025〜2026年〉", "2024年", "undetermined"),
        ("竜の年鑑 2024", "2024年版", "sameEdition"),
        ("竜の年鑑 2025", "2024年版", "undetermined"),
    ] {
        let books = northern_book(
            "竜の年鑑",
            json!([{"id":"copy","label":label,"owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]),
        );
        let found = request("inspect", northern(title), books);
        assert_eq!(found["ownership"], ownership, "{title} / {label}: {found}");
    }
}

#[test]
fn another_years_edition_filed_as_a_book_of_its_own_is_asked_about_not_named() {
    let book = |id: &str, title: &str, authors: Value, series: &str, isbn: &str| {
        json!({"id":id,"title":title,"authors":authors,"wanted":false,
            "editions":[{"id":format!("e-{id}"),"owned":true,"isbns":[isbn],
                "details":{"publisher":"北社"},"series":[{"isbn":isbn,"name":series}]}]})
    };
    let page = listing(
        "ＥＸＡＭＰＲＥＳＳ 竜教科書 ＩＴ竜ストラテジスト〈２０２２～２０２３年版〉",
        json!(["山田 太郎"]),
        Some("北社"),
    );
    let yearly = |id: &str, years: &str, isbn: &str| {
        let mut book = book(
            id,
            &format!("IT竜ストラテジスト : 対応試験ST {years}"),
            json!(["山田太郎"]),
            "竜教科書",
            isbn,
        );
        book["volume"] = json!(years);
        book
    };
    let books = json!([
        yearly("older", "2019〜2020年版", "9780306406157"),
        yearly("newer", "2024〜2025年版", "9780131103627")
    ]);
    let r = request("inspect", page.clone(), books);
    let offered = r["decision"]["bookIds"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        offered.contains(&json!("older")) && offered.contains(&json!("newer")),
        "{r}"
    );
    // A record titled as the listing for another year does not outweigh the year's own record,
    // even when only the other one credits the writer.
    let same = book(
        "same",
        "IT竜ストラテジスト : 対応試験ST 2022〜2023年版",
        json!([]),
        "竜教科書",
        "9780201633610",
    );
    let titled = book(
        "titled",
        "竜教科書 IT竜ストラテジスト 2024〜2025年版",
        json!(["山田太郎／著"]),
        "EXAMPRESS",
        "9780131103627",
    );
    let r = request("inspect", page, json!([same, titled]));
    assert_ne!(r["bookId"], "titled", "{r}");
}
