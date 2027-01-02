//! The people and groups credited on a book.
use super::{catalog, explained, offered, request, stored_book, verdict};
use serde_json::{Value, json};

#[test]
fn a_store_can_credit_a_writer_using_a_reading_and_the_original_spelling() {
    let books = json!([{"id":"a","title":"光の研究","authors":["Müller,AnnaMaria"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
    for (name, expected) in [
        (
            "ミュラー，アンナ・マリア〈Ｍ¨ｕｌｌｅｒ，Ａｎｎａ Ｍａｒｉａ〉",
            true,
        ),
        (
            "ミュラー，アンナ・マリア〈Ｍ¨ｕｌｌｅｒ，Ａｎｎａ Ｍａｒｉｅ〉",
            false,
        ),
    ] {
        let page = json!({"title":"光の研究","authors":[name]});
        assert_eq!(
            request("inspect", page, books.clone())["editionId"] == "copy",
            expected
        );
    }
}

#[test]
fn an_inverted_latin_name_can_match_an_unspaced_credit_only_in_full() {
    let book = |author: &str| {
        json!({"id":"book","title":"氷河の研究","authors":[author],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":[]}]})
    };
    for (author, other, expected) in [
        (
            "Ｍａｒｔｉｎ，Ａｎｎｅ Ｒｏｓｅ",
            "AnneRoseMartin",
            "sameEdition",
        ),
        ("AnneRoseMartin", "Martin, Anne Rose", "sameEdition"),
        ("Martin, Anne Rose", "AnneRuthMartin", "unowned"),
        ("Martin, Anne Rose", "RoseAnneMartin", "unowned"),
    ] {
        let page = json!({"title":"氷河の研究","authors":[author]});
        assert_eq!(
            request("inspect", page, json!([book(other)]))["ownership"],
            expected
        );
    }
}

#[test]
fn a_foreign_name_in_the_other_order_is_the_same_writer_but_a_japanese_one_is_another() {
    for (author, other, expected) in [
        ("J.K.Rowling", "Rowling, J. K, 1965-", "sameEdition"),
        ("C・G・ユング", "ユングC.G.", "sameEdition"),
        ("エレーヌ・浜名", "浜名エレーヌ", "sameEdition"),
        ("花夜光", "夜光, 花", "unowned"),
    ] {
        let page = json!({"title":"氷河の研究","authors":[author]});
        let books = json!([{"id":"book","title":"氷河の研究","authors":[other],"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":[]}]}]);
        assert_eq!(
            request("inspect", page, books)["ownership"],
            expected,
            "{author} / {other}"
        );
    }
}

/// A book credited to `stored`, and a page of its title credited to `credited` with an ISBN the
/// book does not have.
fn renumbered(stored: &Value, credited: &Value) -> (Value, Value) {
    (
        json!([{"id":"book","title":"氷河の研究","authors":stored,"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社","publishedOn":"2020-04-10"}}]}]),
        json!({"title":"氷河の研究","authors":credited,"isbns":["9780262033848"]}),
    )
}

#[test]
fn a_new_isbn_names_the_book_however_a_source_writes_its_writers() {
    for (one, other) in [
        (json!(["J.K.Rowling"]), json!(["Rowling, J. K, 1965-"])),
        (json!(["C・G・ユング"]), json!(["ユングC.G."])),
        (
            json!(["ポール・オースター(Paul Auster)"]),
            json!(["ポール・オースター"]),
        ),
        (
            json!(["鈴木 花子", "田中 一郎"]),
            json!(["田中 一郎", "鈴木 花子"]),
        ),
        (json!(["大和和紀"]), json!(["大和", "和紀"])),
        // Neither side counts a person whom one of them says only to have helped.
        (
            json!(["田中 一郎", "鈴木 花子"]),
            json!(["田中 一郎", "鈴木 花子(監修)"]),
        ),
        (
            json!(["田中 一郎"]),
            json!(["田中 一郎", "協力：鈴木 花子"]),
        ),
    ] {
        for (stored, credited) in [(&one, &other), (&other, &one)] {
            let (books, page) = renumbered(stored, credited);
            let found = request("inspect", page.clone(), books.clone());
            assert_eq!(found["ownership"], "unknownEdition", "{found}");
            let bought = request("purchase", page, books);
            assert_eq!(bought["bookId"], "book", "{stored} {credited} {bought}");
            assert_eq!(bought["decision"]["kind"], "chooseEdition", "{bought}");
        }
    }
}

#[test]
fn a_writer_is_known_with_or_without_the_letters_of_one_language() {
    for (own, plain) in [
        ("Jo Nesbø", "Jo Nesbo"),
        ("Stanisław Lem", "Stanislaw Lem"),
        ("Nguyễn Đình Thi", "Nguyen Dinh Thi"),
        ("Arnaldur Indriðason", "Arnaldur Indridason"),
        ("Sait Faik Abasıyanık", "Sait Faik Abasiyanik"),
        ("Aleida Aßmann", "Aleida Assmann"),
        ("Karsten Alnæs", "Karsten Alnaes"),
        ("Jean Lebœuf", "Jean Leboeuf"),
        ("Þórarinn Eldjárn", "Thorarinn Eldjarn"),
    ] {
        for (stored, credited) in [(own, plain), (plain, own)] {
            let (books, page) = renumbered(&json!([stored]), &json!([credited]));
            let bought = request("purchase", page, books);
            assert_eq!(bought["bookId"], "book", "{stored} {credited} {bought}");
        }
    }
}

#[test]
fn a_writer_who_may_be_another_is_asked_about_before_a_write() {
    for (stored, credited) in [
        ("Martin Fowler", "マーティン・ファウラー"),
        ("架空規格協会", "架空規格協会編集部"),
        ("Anne Rose Martin", "Anne Martin"),
        // Given names after one family name, and a name in two scripts, may be spelled otherwise.
        ("松村 みか", "松村 美香"),
        ("細川 知栄子", "細川 智栄子"),
        ("夏目 漱石", "ナツメ・ソウセキ"),
    ] {
        let (mut books, mut page) = renumbered(&json!([stored]), &json!([credited]));
        for action in ["inspect", "purchase"] {
            let r = request(action, page.clone(), books.clone());
            assert!(offered(&r), "{action} {stored} {credited} {r}");
        }
        // The same numbered edition shows the book, and still does not tell who wrote it.
        page["label"] = json!("第2版");
        books[0]["editions"][0]["label"] = json!("第2版");
        let found = request("inspect", page.clone(), books.clone());
        assert_eq!(found["bookId"], "book", "{stored} {credited} {found}");
        let reasons = found["reasons"].as_array().expect("reasons");
        assert!(reasons.contains(&json!("inferredBook")), "{found}");
        let bought = request("purchase", page, books);
        assert!(offered(&bought), "{stored} {credited} {bought}");
    }
}

#[test]
fn a_society_that_supervises_the_book_of_its_committee_is_not_taken_for_the_committee() {
    let committee = json!(["架空医学会(監修)", "架空医学会指針委員会(編)"]);
    for (credited, kind) in [
        (committee.clone(), "chooseEdition"),
        (
            json!(["架空医学会", "架空医学会指針委員会"]),
            "chooseEdition",
        ),
        (json!(["架空医学会指針委員会"]), "chooseEdition"),
        (json!(["架空医学会"]), "chooseBook"),
        // Another committee of the society is not the society itself.
        (
            json!([
                "架空医学会(監修)",
                "架空医学会指針委員会(編)",
                "架空医学会腰痛部会(編)"
            ]),
            "chooseBook",
        ),
    ] {
        for (one, other) in [(&committee, &credited), (&credited, &committee)] {
            let (books, page) = renumbered(one, other);
            let bought = request("purchase", page, books);
            assert_eq!(bought["decision"]["kind"], kind, "{one} {other} {bought}");
        }
    }
}

#[test]
fn a_person_who_may_be_the_supervisor_of_another_source_settles_no_book() {
    for (one, other) in [
        // The only name of one side is, or sounds like, that of the supervisor of the other.
        (
            json!(["山田 太郎", "佐藤 花子(監修)"]),
            json!(["佐藤 花子"]),
        ),
        (
            json!(["山田 太郎", "Smith, John(監修)"]),
            json!(["ジョン・スミス"]),
        ),
        (
            json!(["山田 太郎", "Smith, John(監修)"]),
            json!(["山田 太郎", "ジョン・スミス"]),
        ),
    ] {
        for (stored, credited) in [(&one, &other), (&other, &one)] {
            let (books, page) = renumbered(stored, credited);
            for action in ["inspect", "purchase"] {
                let r = request(action, page.clone(), books.clone());
                assert!(offered(&r), "{action} {stored} {credited} {r}");
            }
        }
    }
}

#[test]
fn a_page_of_the_title_of_a_book_by_others_is_another_book_with_or_without_an_isbn() {
    for (one, other) in [
        ("田中 花子", "鈴木 一郎"),
        ("小林 幸子", "小林 重芳"),
        ("夜光, 花", "花夜光"),
        ("Martin, Anne Rose", "Anne Ruth Martin"),
        ("Martin Fowler", "ロバート・グリーン"),
        // Whoever wrote the text in a named role is compared with the writers.
        ("田中 花子(編著)", "鈴木 一郎"),
        ("田中 花子(文・絵)", "鈴木 一郎"),
        ("田中 花子(作)", "鈴木 一郎(編著)"),
    ] {
        for (stored, credited) in [(one, other), (other, one)] {
            let (books, mut page) = renumbered(&json!([stored]), &json!([credited]));
            for isbns in [json!(["9780262033848"]), json!([])] {
                page["isbns"] = isbns;
                for action in ["inspect", "purchase"] {
                    let r = request(action, page.clone(), books.clone());
                    assert_eq!(r["ownership"], "unowned", "{stored} {page} {r}");
                }
            }
        }
    }
}

#[test]
fn who_did_not_write_is_compared_only_with_the_people_of_a_named_role() {
    for (one, other, ownership) in [
        ("田中 花子(編)", "鈴木 一郎", "undetermined"),
        ("田中 花子(絵)", "鈴木 一郎", "undetermined"),
        ("田中 花子(編)", "鈴木 一郎(編著)", "unowned"),
    ] {
        for (stored, credited) in [(one, other), (other, one)] {
            let (books, page) = renumbered(&json!([stored]), &json!([credited]));
            let r = request("inspect", page, books);
            assert_eq!(r["ownership"], ownership, "{stored} {credited} {r}");
        }
    }
}

#[test]
fn independent_evidence_can_resolve_incomplete_credits_but_cannot_authorize_a_write() {
    let edition = json!({"id":"e","owned":true,"isbns":[],"details":{"publisher":"北社","publishedOn":"2024-03-02"}});
    let mut books = json!([{"id":"work","title":"図解","authors":["山田","田中"],"wanted":false,"editions":[edition]}]);
    let mut page = json!({"title":"図解","authors":["田中"],"details":{"publisher":"北社","publishedOn":"2024-03-02"}});
    let found = request("inspect", page.clone(), books.clone());
    assert_eq!(found["ownership"], "sameEdition");
    assert_eq!(
        found["reasons"],
        json!([
            "title",
            "partialAuthors",
            "publisher",
            "sameDay",
            "inferredBook",
            "inferredEdition"
        ])
    );
    for action in ["purchase", "setWish", "recordOwnership", "cancelOwnership"] {
        assert_eq!(
            request(action, page.clone(), books.clone())["decision"]["kind"],
            "chooseBook"
        );
    }
    let mut other = edition.clone();
    other["id"] = json!("other");
    other["details"]["publishedOn"] = json!("2024-03-10");
    books[0]["editions"] = json!([edition, other]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unknownEdition"
    );
    books[0]["editions"][1]["details"]["publishedOn"] = json!("2010-01-01");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "e"
    );
    // The same day outweighs a publisher's other name.
    books[0]["editions"][0]["details"]["publisher"] = json!("南社");
    assert_eq!(
        request("inspect", page.clone(), books.clone())["editionId"],
        "e"
    );
    page["authors"] = json!(["鈴木"]);
    assert_eq!(request("inspect", page, books)["ownership"], "unowned");
}

#[test]
fn a_publisher_credited_as_the_writer_does_not_contradict_the_people_who_wrote_the_book() {
    let books = json!([{"id":"a","title":"設計の作法","authors":["北社"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社","publishedOn":"2020-04-10"}}]}]);
    for (title, edition, renumbered) in [
        ("設計の作法", json!("copy"), "undetermined"),
        ("設計の流儀", Value::Null, "unowned"),
    ] {
        let mut page = json!({"title":title,"authors":["山田 太郎","鈴木 花子"],
            "details":{"publisher":"北社","publishedOn":"2020-04-10"}});
        assert_eq!(
            request("inspect", page.clone(), books.clone())["editionId"],
            edition,
            "{title}"
        );
        page["isbns"] = json!(["9780262033848"]);
        let found = request("inspect", page, books.clone());
        assert_eq!(found["ownership"], renumbered, "{title}: {found}");
    }
}

#[test]
fn a_book_without_writers_takes_a_new_number_only_from_a_page_that_credits_its_publisher() {
    for (publisher, credited, kind) in [
        ("創作会", "創作会", "chooseEdition"),
        ("創作会（発売）", "創作会", "chooseEdition"),
        ("創作会", "創作会(協力)", "chooseBook"),
        ("創作会", "山田", "chooseBook"),
    ] {
        let books = json!([{"id":"work","title":"冒険の手引き","authors":[],"wanted":false,
            "editions":[{"id":"base","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":publisher}}]}]);
        let page = json!({"title":"冒険の手引き","authors":[credited],"isbns":["9780262033848"]});
        let bought = request("purchase", page, books);
        assert_eq!(
            bought["decision"]["kind"], kind,
            "{publisher} {credited} {bought}"
        );
    }
}

#[test]
fn a_numbered_edition_nobody_is_credited_for_takes_a_product_with_a_number_of_its_own() {
    let books = json!([{"id":"work","title":"冒険の手引き","authors":[],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],"label":"第2版"}]}]);
    for (isbns, identifiers, kind) in [
        (json!(["9780262033848"]), json!([]), "update"),
        (
            json!([]),
            json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]),
            "update",
        ),
        (json!([]), json!([]), "insufficientEvidence"),
    ] {
        let page = json!({"title":"冒険の手引き","authors":[],"label":"第2版",
            "isbns":isbns,"identifiers":identifiers});
        let bought = request("purchase", page, books.clone());
        assert_eq!(bought["decision"]["kind"], kind, "{bought}");
    }
}

#[test]
fn a_missing_author_only_suggests_active_candidates_and_never_beats_a_known_code() {
    let mut books = catalog();
    let mut other = books[0].clone();
    other["id"] = json!("other");
    other["editions"] = json!([]);
    let mut hidden = other.clone();
    hidden["id"] = json!("hidden");
    hidden["archivedAt"] = json!("2026-01-01");
    books.as_array_mut().expect("books").extend([other, hidden]);
    let mut page = json!({"title":"設計 入門","isbns":["9780262033848"]});
    assert_eq!(
        request("inspect", page.clone(), books.clone())["decision"]["bookIds"],
        json!(["book", "other"])
    );
    page["authors"] = json!(["別人"]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["ownership"],
        "unowned"
    );
    books[0]["authors"] = json!([]);
    assert_eq!(
        request("inspect", page.clone(), books.clone())["decision"]["bookIds"],
        json!(["book"])
    );
    page["isbns"] = json!(["9780306406157"]);
    assert_eq!(request("inspect", page, books)["ownership"], "sameEdition");
}

#[test]
fn supporting_credits_alone_only_suggest_a_book_even_when_the_titles_match() {
    let mut books = catalog();
    books[0]["authors"] = json!(["監修者"]);
    books[0]["authorRoles"] = json!([{"name":"監修者","role":"監修"}]);
    for author in ["監修者(監修)", "別人(解説)", "著者名"] {
        let page = json!({"title":"設計入門","authors":[author],"isbns":["9780262033848"]});
        let result = request("purchase", page, books.clone());
        assert_eq!(result["ownership"], "undetermined");
        assert_eq!(result["decision"]["bookIds"], json!(["book"]));
    }
    // The spelling of a library credits nobody else either.
    let mut spelled = stored_book("別の書名", json!(["別の著者"]));
    spelled[0]["editions"][0]["alternates"] = json!([{"isbn":"9780306406157","title":"設計入門",
        "authors":["監修者"],"authorRoles":[{"name":"監修者","role":"監修"}]}]);
    let page = json!({"title":"設計入門","authors":["監修者"],"isbns":["9780262033848"]});
    assert_eq!(request("inspect", page, spelled)["bookId"], Value::Null);
    let credits = json!({"title":"設計入門","authors":["監修者(総合監修)"],"label":"2012年版"});
    assert_eq!(
        request("inspect", credits, catalog())["decision"]["kind"],
        "insufficientEvidence"
    );
    let page = json!({"title":"設計入門","authors":["協力：協力者"],"isbns":["9780262033848"]});
    assert_eq!(
        request("inspect", page, catalog())["ownership"],
        "undetermined"
    );
}

#[test]
fn a_role_written_into_a_stored_name_reads_as_one_kept_beside_it() {
    // A note filled in by hand may write the role with the name, as the store pages do.
    for (credit, written, role, ownership) in [
        ("田中（編）", "田中編", "編", "unknownEdition"),
        ("田中（編）", "田中(編集)", "編", "unknownEdition"),
        ("田中（監修）", "監修:田中", "監修", "undetermined"),
    ] {
        let page = json!({"title":"設計入門","authors":[credit]});
        let mut books = stored_book("設計入門", json!([written]));
        let inline = request("inspect", page.clone(), books.clone());
        assert_eq!(inline["ownership"], ownership, "{written}: {inline}");
        books[0]["authors"] = json!(["田中"]);
        books[0]["authorRoles"] = json!([{"name":"田中","role":role}]);
        assert_eq!(inline, request("inspect", page, books), "{written}");
    }
}

#[test]
fn a_writer_in_katakana_is_compared_by_sound_with_one_in_latin_letters() {
    let books = json!([{"id":"book","title":"JavaScript入門","wanted":false,
        "authors":["Douglas Crockford","水野 貴明"],
        "authorRoles":[{"name":"水野 貴明","role":"訳"}],
        "editions":[{"id":"copy","owned":true,"isbns":["9784873113913"],
            "details":{"publisher":"オライリー・ジャパン"}}]}]);
    let page = |authors: Value| {
        json!({"title":"JavaScript入門","authors":authors,
            "details":{"publisher":"オライリー・ジャパン"}})
    };
    for authors in [
        json!(["クロックフォード，ダグラス", "水野 貴明"]),
        json!(["ダグラス・クロックフォード", "水野 貴明"]),
    ] {
        let r = request("inspect", page(authors.clone()), books.clone());
        assert_eq!(r["bookId"], "book", "{authors} {r}");
        assert_eq!(r["ownership"], "unknownEdition", "{authors} {r}");
        assert!(
            r["reasons"]
                .as_array()
                .expect("reasons")
                .contains(&json!("authors")),
            "{authors} {r}"
        );
    }
    // Another writer with another translator wrote another book of the same title.
    let r = request(
        "inspect",
        page(json!(["フラナガン，デイビッド", "村上 列"])),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["ownership"], "unowned", "{r}");
    // Initials in Latin letters are left out; a given name alone does not tell the writer.
    let lovecraft = json!([{"id":"book","title":"作図全集 6","volume":"6","wanted":false,
        "authors":["Howard Phillips Lovecraft"],
        "editions":[{"id":"copy","owned":true,"isbns":["9784488523060"],
            "details":{"publisher":"北社"}}]}]);
    let r = request(
        "inspect",
        json!({"title":"作図全集〈6〉","authors":["Ｈ・Ｐ・ラヴクラフト"],
            "details":{"publisher":"北社"}}),
        lovecraft.clone(),
    );
    assert!(
        r["reasons"]
            .as_array()
            .expect("reasons")
            .contains(&json!("authors")),
        "{r}"
    );
    let r = request(
        "inspect",
        json!({"title":"作図全集〈6〉","authors":["アッシャー，デイヴィッド"],
            "details":{"publisher":"北社"}}),
        json!([{"id":"book","title":"作図全集 6","volume":"6","wanted":false,
            "authors":["David Mark Clements"],
            "editions":[{"id":"copy","owned":true,"isbns":["9784488523060"],
                "details":{"publisher":"北社"}}]}]),
    );
    assert!(
        !r["reasons"].as_array().is_some_and(|reasons| reasons
            .iter()
            .any(|reason| reason == "authors" || reason == "partialAuthors")),
        "{r}"
    );
}

#[test]
fn a_foreign_writer_is_told_by_sound_in_either_order_and_any_language() {
    let inspected = |stored: &str, credited: &str| {
        request(
            "inspect",
            json!({"title":"氷河の研究","authors":[credited],"details":{"publisher":"北社"}}),
            json!([{"id":"book","title":"氷河の研究","authors":[stored],"wanted":false,
                "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                    "details":{"publisher":"北社"}}]}]),
        )
    };
    for (latin, katakana, told) in [
        ("Jaspers, Karl", "ヤスパースカール", true),
        ("Miller, Arthur", "アーサー・ミラー", true),
        ("Jean Cocteau", "ジャン・コクトー", true),
        ("Twain Mark", "マーク・トウェイン", true),
        // Other languages than English sound an r before a consonant, th as t and g as j.
        ("Tardi, Jacques", "タルディ", true),
        ("Kuhn, Thomas S", "トーマス・クーン", true),
        ("Genet, Jean", "ジャン・ジュネ", true),
        // Too little is alike to tell the writer, and too much to tell another.
        ("Saint-Exupéry, Antoine de", "サン=テグジュペリ", false),
        // Without a comma a family name may still be more than the last word.
        ("Antoine de Saint-Exupéry", "サン=テグジュペリ", false),
        ("Walter de la Mare", "ド・ラ・メア", true),
        ("Loeb, Abraham", "アヴィ・ローブ", false),
    ] {
        for (stored, credited) in [(latin, katakana), (katakana, latin)] {
            let r = inspected(stored, credited);
            assert_eq!(r["bookId"], "book", "{stored} {credited} {r}");
            let reasons = r["reasons"].as_array().expect("reasons");
            let by_writer = reasons.contains(&json!("authors"));
            assert_eq!(by_writer, told, "{stored} {credited} {r}");
        }
    }
}

#[test]
fn a_name_written_in_a_script_that_can_spell_the_other_does_not_clash() {
    let book = |authors: Value| {
        json!([{"id":"a","title":"ねこのたび","authors":authors,"wanted":false,
            "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
                "details":{"publisher":"北社"}}]}])
    };
    for (stored, credited, expected) in [
        (json!(["今井 雅子"]), json!(["いまい まさこ"]), json!("a")),
        (json!(["今井 雅子"]), json!(["高橋 雅子"]), Value::Null),
        (
            json!(["スミス, ジョン"]),
            json!(["Smith, John"]),
            json!("a"),
        ),
        (
            json!(["スミス, ジョン"]),
            json!(["ブラウン, アンナ"]),
            Value::Null,
        ),
    ] {
        let page = json!({"title":"ねこのたび","authors":credited,"details":{"publisher":"北社"}});
        let result = request("inspect", page, book(stored.clone()));
        assert_eq!(result["bookId"], expected, "{stored} / {credited}");
        assert_eq!(result["editionId"], Value::Null, "{stored} / {credited}");
    }
}

#[test]
fn the_writers_an_anthology_collects_ask_about_the_book_its_editor_is_recorded_for() {
    // A store may credit the writers an anthology collects, a record its editor alone: only the
    // whole title from the same publisher makes the book one to ask about.
    let books = json!([{"id":"a","title":"秋の竜 : 現代短編小説集","authors":["中山 健"],
        "wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    let page = |title: &str, publisher: &str| {
        json!({"title":title,"authors":["金 承玉","韓 勝源","全 商國"],
            "details":{"publisher":publisher}})
    };
    let r = request(
        "inspect",
        page("秋の竜―現代短編小説集", "北社"),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["kind"], "chooseBook", "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    for (title, publisher) in [("秋の竜―現代短編小説集", "南社"), ("秋の竜", "北社")]
    {
        let r = request("inspect", page(title, publisher), books.clone());
        assert_eq!(r["ownership"], "unowned", "{title} {publisher}: {r}");
    }
    // One other writer wrote another book of the same title.
    let page = json!({"title":"秋の竜―現代短編小説集","authors":["金 承玉"],
        "details":{"publisher":"北社"}});
    let r = request("inspect", page, books);
    assert_eq!(r["ownership"], "unowned", "{r}");
}

#[test]
fn writers_who_share_a_book_make_it_one_to_ask_about_under_a_label_a_store_files_it_under() {
    let books = json!([{"id":"a","title":"grep & awkプログラミング : UNIX power tools",
        "authors":["Smith, John","Brown, Anna","福田 俊"],"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"北社"}}]}]);
    let page = |authors: Value| {
        json!({"title":"A nutshell handbook grep&awkプログラミング","authors":authors,
            "details":{"publisher":"南社"}})
    };
    let r = request(
        "inspect",
        page(json!(["Smith, John", "Brown, Anna", "福田 俊"])),
        books.clone(),
    );
    assert_eq!(r["bookId"], Value::Null, "{r}");
    assert_eq!(r["decision"]["bookIds"], json!(["a"]), "{r}");
    let r = request("inspect", page(json!(["Smith, John"])), books);
    assert_eq!(r["ownership"], "unowned", "{r}");
}

#[test]
fn writers_spelled_in_another_script_or_order_are_the_same_people() {
    for (listed, stored, expected) in [
        (
            json!(["今井 雅子"]),
            json!(["いまい まさこ", "伊野 孝"]),
            "chooseBook",
        ),
        (json!(["G. ポリア"]), json!(["George Pólya"]), "chooseBook"),
        (
            json!(["Ｓｃｕｌｌｅｙ，Ｄ．", "川 花"]),
            json!(["D Sculley", "川 花"]),
            "b",
        ),
        (json!(["松村 みか"]), json!(["松村 美香"]), "chooseBook"),
        (
            json!(["スタチェル，ジョン", "青木 花"]),
            json!(["John J Stachel", "青木 花"]),
            "b",
        ),
        (json!(["佐藤 弌"]), json!(["佐藤 一"]), "b"),
        (json!(["佐藤 弍"]), json!(["佐藤 二"]), "b"),
        (json!(["佐藤 弎"]), json!(["佐藤 三"]), "b"),
        (json!(["葛西 花"]), json!(["葛西花", "ほか"]), "b"),
        (json!(["ジョージ・バーンズ"]), json!(["George Burns"]), "b"),
        (
            json!(["Ｂｒｏｗｎ，Ｓｉｍｏｎ", "川 花"]),
            json!(["SimonBrown", "川花"]),
            "b",
        ),
        (json!(["ズー，アーロン"]), json!(["Aaron Z Zhu"]), "b"),
    ] {
        let page = json!({"title":"星の設計","authors":listed,"details":{"publisher":"北社"}});
        let books = json!([{"id":"b","title":"星の設計","authors":stored}]);
        assert_eq!(
            verdict("inspect", page, books),
            expected,
            "{listed} / {stored}"
        );
    }
}

#[test]
fn a_writer_is_read_past_a_role_a_life_span_or_a_script() {
    for (page, books, expected) in [
        (
            json!({"title":"星の設計","authors":["山田 太郎,1950-"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎,1805-1859"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["佐藤 花子,1950-"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎 編"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎(編集)"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["佐藤 花子 編"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["佐藤 花子(編集)"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎","ほか"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            // A page that credits only the others names nobody, as one without a credit.
            json!({"title":"星の設計","authors":["その他"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "insufficientEvidence title",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["その他"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎(原名)"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 太郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["山田 次郎"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title partialAuthors",
        ),
        (
            json!({"title":"星の設計","authors":["やまだ たろう"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["フランク・ハーバート"]}),
            json!([{"id":"b","title":"星の設計","authors":["Herbert, Frank"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["チャールズ・ディケンズ"]}),
            json!([{"id":"b","title":"星の設計","authors":["Dickens, Charles"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["ジョージ・オーウェル"]}),
            json!([{"id":"b","title":"星の設計","authors":["Orwell, George"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["ジェイン・オースティン"]}),
            json!([{"id":"b","title":"星の設計","authors":["Austen, Jane"]}]),
            "b title authors inferredBook inferredEdition",
        ),
        (
            json!({"title":"星の設計","authors":["ジョージ・オーウェル"]}),
            json!([{"id":"b","title":"星の設計","authors":["Christie, Agatha"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["さくら・ももこ"]}),
            json!([{"id":"b","title":"星の設計","authors":["Sakura, Momoko"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["H・G・エーヴェルス"]}),
            json!([{"id":"b","title":"星の設計","authors":["Ewers,H.G,1930-"]}]),
            "chooseBook title",
        ),
        (
            json!({"title":"星の設計","authors":["フランク・ハーバート"]}),
            json!([{"id":"b","title":"星の設計","authors":["Miller, Henry"]}]),
            "other",
        ),
        (
            json!({"title":"星の設計","authors":["チャールズ・ディケンズ"]}),
            json!([{"id":"b","title":"星の設計","authors":["Hugo, Victor"]}]),
            "other",
        ),
        (
            // Another writer in the same script does not rule out the one in Latin letters.
            json!({"title":"星の設計","authors":["ジョージ・オーウェル"]}),
            json!([{"id":"b","title":"星の設計","authors":["Orwell, George","カール・セーガン"]}]),
            "chooseBook title",
        ),
        (
            // Whom a store lists without a role may be the one person both sides credit.
            json!({"title":"星の設計","authors":["佐藤 花子"]}),
            json!([{"id":"b","title":"星の設計","authors":["山田 太郎","佐藤 花子"],
                "authorRoles":[{"name":"佐藤 花子","role":"監修"}]}]),
            "chooseBook title partialAuthors",
        ),
    ] {
        assert_eq!(
            explained("inspect", page.clone(), books.clone()),
            expected,
            "{page} / {books}"
        );
    }
}
