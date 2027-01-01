//! What a page of a store or a library is found to be among the recorded books, with one module for
//! each kind of evidence that decides it.
mod annuals;
mod choices;
mod codes;
mod editions;
mod listings;
mod publications;
mod references;
mod series;
mod titles;
mod volumes;
mod writers;

use book_props_vault::{CatalogRequest, inspect};
use serde_json::{Value, json};

fn catalog() -> Value {
    json!([{ "id": "book", "title": "設計入門", "authors": ["山田 太郎"], "wanted": true,
        "editions": [
            {"id": "first", "label": "初版", "owned": true, "isbns": ["9780306406157", "9780131103627"]},
            {"id": "second", "label": "改訂新版", "owned": false, "isbns": ["9780201633610"]}
        ]
    }])
}

fn request(action: &str, evidence: Value, books: Value) -> Value {
    decide(action, evidence, books, None)
}

fn decide(action: &str, evidence: Value, mut books: Value, selection: Option<Value>) -> Value {
    // Matching ignores purchase receipts and pending moves; the stored books carry none here.
    for book in books.as_array_mut().expect("books") {
        book["appliedPurchases"] = json!([]);
    }
    let mut input = json!({ "action": action, "product": evidence, "books": books });
    if let Some(selection) = selection {
        input["selection"] = selection;
    }
    let input: CatalogRequest = serde_json::from_value(input).expect("decode catalog request");
    serde_json::to_value(inspect(&input)).expect("encode outcome")
}

fn stored_book(title: &str, authors: Value) -> Value {
    json!([{"id":"a","title":title,"authors":authors,"wanted":false,
        "editions":[{"id":"copy","owned":true,"isbns":["9780306406157"],
            "details":{"publisher":"架空書房"},
            "series":[{"isbn":"9780306406157","name":"架空文庫"}]}]}])
}

fn listing(title: &str, authors: Value, publisher: Option<&str>) -> Value {
    json!({"title":title,"authors":authors,"details":{"publisher":publisher}})
}

fn offered(outcome: &Value) -> bool {
    outcome["ownership"] == "undetermined"
        && outcome["decision"]["kind"] == "chooseBook"
        && outcome["decision"]["bookIds"] == json!(["book"])
}

/// An owned 第2版 under the National Diet Library's title, and the title a store page shows.
fn tokumaru() -> Value {
    json!([{"id": "book", "title": "体系的に学ぶ安全なWebアプリケーションの作り方 : 脆弱性が生まれる原理と対策の実践",
        "authors": ["徳丸 浩"], "wanted": false,
        "editions": [{"id": "second", "label": "第2版", "owned": true, "isbns": ["9784797393163"]}]}])
}

fn northern_book(title: &str, editions: Value) -> Value {
    json!([{"id":"a","title":title,"authors":["山田"],"wanted":false,"editions":editions}])
}

fn northern(title: &str) -> Value {
    json!({"title":title,"authors":["山田"],"details":{"publisher":"北社"}})
}

/// Fills in what a stored book leaves out of a table row.
fn shelf(mut books: Value) -> Value {
    let fill = |value: &mut Value, defaults: Value| {
        let fields = value.as_object_mut().expect("record");
        for (name, default) in defaults.as_object().expect("defaults") {
            fields
                .entry(name.clone())
                .or_insert_with(|| default.clone());
        }
    };
    for book in books.as_array_mut().expect("books") {
        fill(book, json!({"authors":[],"wanted":false,"editions":[]}));
        for edition in book["editions"].as_array_mut().expect("editions") {
            fill(edition, json!({"owned":false,"isbns":[]}));
        }
    }
    books
}

/// The [`verdict`] with the reasons the page gives for it.
fn explained(action: &str, page: Value, books: Value) -> String {
    let found = request(action, page.clone(), shelf(books.clone()));
    let reasons = found["reasons"].as_array().into_iter().flatten();
    std::iter::once(verdict(action, page, books))
        .chain(reasons.map(|reason| reason.as_str().expect("reason").to_owned()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The record a page names (`book` or `book/edition`), `other` for a book not on the shelf, or the
/// question the page leaves open. A purchase adds a book without asking only where the inspection
/// finds none.
fn verdict(action: &str, page: Value, books: Value) -> String {
    let books = shelf(books);
    let found = request(action, page.clone(), books.clone());
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let verdict = match (text(&found["bookId"]), text(&found["editionId"])) {
        (Some(book), Some(edition)) => format!("{book}/{edition}"),
        (Some(book), None) => book,
        _ => match found["decision"]["kind"].as_str().expect("decision") {
            "none" | "createBook" => "other".to_owned(),
            question => question.to_owned(),
        },
    };
    if action == "inspect" && verdict != "other" {
        let bought = request("purchase", page.clone(), books.clone());
        assert_ne!(
            bought["decision"]["kind"], "createBook",
            "{verdict}: {page} / {books}"
        );
    }
    verdict
}

/// What a page of a title says of the book stored under another, by the same writer: without a
/// number, and with an ISBN that the book does not have.
fn beside(listed: &str, stored: &str) -> [String; 2] {
    let writer = json!(["山田 太郎"]);
    let books = json!([{"id":"b","title":stored,"authors":writer,
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]}]);
    [json!([]), json!(["9780262033848"])].map(|isbns| {
        let page = json!({"title":listed,"authors":writer,"isbns":isbns});
        verdict("inspect", page, books.clone())
    })
}

/// What the pages of a title say of the book stored under another: by the title alone, with another
/// ISBN, with the ISBN of the book, as the name of an Amazon listing, and with a reference to the
/// ISBN of the book.
fn answers(listed: &str, stored: &str) -> [String; 5] {
    let writer = json!(["山田 太郎"]);
    let asin = json!([{"kind":"amazonAsin","value":"B0ABCDEF12"}]);
    let books = json!([{"id":"b","title":stored,"authors":writer,
        "editions":[{"id":"e","owned":true,"isbns":["9780306406157"]}]}]);
    [
        json!({"title":listed,"authors":writer}),
        json!({"title":listed,"authors":writer,"isbns":["9780262033848"]}),
        json!({"title":listed,"authors":writer,"isbns":["9780306406157"]}),
        json!({"title":format!("北社 {listed} A5判"),"identifiers":asin}),
        json!({"title":listed,"authors":writer,"identifiers":asin,"workIsbns":["9780306406157"]}),
    ]
    .map(|page| {
        let inspected = verdict("inspect", page.clone(), books.clone());
        let bought = verdict("purchase", page.clone(), books.clone());
        assert_eq!(inspected, bought, "{page} / {stored}");
        inspected
    })
}
