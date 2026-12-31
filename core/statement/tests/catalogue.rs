//! The people a record of the National Diet Library's search names, read as the Vault reads them.

use book_props_statement::{Person, record_people};

fn person(name: &str, role: Option<&str>) -> Person {
    Person {
        name: name.to_owned(),
        role: role.map(str::to_owned),
    }
}

fn list(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|entry| (*entry).to_owned()).collect()
}

/// The people of a record that names them only in its responsibility statement.
fn stated(statement: &str) -> Vec<Person> {
    record_people(&[], Some(statement))
}

/// The one name of a record without a responsibility statement.
fn displayed(form: &str) -> String {
    let people = record_people(&list(&[form]), None);
    people.into_iter().map(|person| person.name).collect()
}

#[test]
fn writes_catalogue_names_in_display_order() {
    for (form, name) in [
        ("Boswell, Dustin", "Dustin Boswell"),
        ("Martin, Robert C", "Robert C Martin"),
        ("King, Martin Luther, Jr.", "Martin Luther King Jr."),
        ("Smith, John, 3rd", "John Smith 3rd"),
        ("Google, Inc.", "Google Inc."),
        ("マーチン, ロバート・C.", "ロバート・C・マーチン"),
        ("角, 征典", "角 征典"),
        ("山田, Taro", "山田 Taro"),
        ("조, 기호", "조 기호"),
        ("スミス, 太郎", "スミス 太郎"),
        ("岩波書店辞典編集部", "岩波書店辞典編集部"),
        ("1101", "1101"),
    ] {
        assert_eq!(displayed(form), name);
    }
}

#[test]
fn what_tells_namesakes_apart_is_not_part_of_a_catalogue_name() {
    for (form, name) in [
        ("藤本, ひとみ, 1951-", "藤本 ひとみ"),
        ("小林, 一期", "小林 一期"),
        ("Polanyi, Michael, 1891-1976", "Michael Polanyi"),
        ("孔子, 552-479B. C", "孔子"),
        (
            "Cicero, Marcus Tullius, 106-43B. C",
            "Marcus Tullius Cicero",
        ),
        (
            "Seneca, Lucius Annaeus, 4B.C.?-65 A.D",
            "Lucius Annaeus Seneca",
        ),
        (
            "Seneca, Lucius Annaeus, ca. 4 B.C.-65 A.D.",
            "Lucius Annaeus Seneca",
        ),
        (
            "O'Connor, William Frederick Travers, Sir, b. 1870",
            "William Frederick Travers O'Connor",
        ),
        ("清少納言, 平安時代", "清少納言"),
        ("紫式部, 平安中期", "紫式部"),
        ("佐々木, 賢二, 医師", "佐々木 賢二"),
        ("武田, 友紀 1983-", "武田 友紀"),
        ("立川, 談志 5世, 1936-2011", "立川 談志"),
        ("Keiko, 1963- 占星術師", "Keiko"),
        ("ゆう, pub. 2022", "ゆう"),
        ("藤村, 作（１８７５－１９５３）", "藤村 作"),
        ("范, 阮攸 (或1787)", "范 阮攸"),
        ("古今亭, 志ん生 (5代目)", "古今亭 志ん生"),
        ("Richards, Mark (W. Mark)", "Mark Richards"),
        ("石山寺 (大津市)", "石山寺"),
        ("源氏物語を読む会 (2004年)", "源氏物語を読む会"),
        (
            "賀茂御祖神社(下鴨神社)京都学問所",
            "賀茂御祖神社(下鴨神社)京都学問所",
        ),
    ] {
        assert_eq!(displayed(form), name);
    }
}

#[test]
fn a_name_in_katakana_keeps_the_order_the_book_prints() {
    for (heading, statement, name) in [
        (
            "ヨシタケ, シンスケ, 1973-",
            "ヨシタケシンスケ 著",
            "ヨシタケ シンスケ",
        ),
        (
            "モリナガ, ヨウ, 1966-",
            "モリナガ・ヨウ 絵",
            "モリナガ ヨウ",
        ),
        (
            "クリスティ, アガサ",
            "アガサ・クリスティ 著",
            "アガサ・クリスティ",
        ),
        // The book prints the name in other letters, so only its own can tell.
        (
            "キタムラ, モトコ, 1966-",
            "喜多村素子 著",
            "キタムラ モトコ",
        ),
        (
            "マカーシー,ラルフ・F.",
            "ラルフ・マッカーシー 著",
            "ラルフ・F・マカーシー",
        ),
    ] {
        let people = record_people(&list(&[heading]), Some(statement));
        let names: Vec<&str> = people.iter().map(|person| person.name.as_str()).collect();
        assert_eq!(names, [name], "{heading} / {statement}");
    }
    assert_eq!(displayed("ヨシタケ, シンスケ, 1973-"), "ヨシタケ シンスケ");
    assert_eq!(
        record_people(
            &list(&["今泉, 忠明, 1944-", "フクイ, サチヨ"]),
            Some("フクイサチヨ イラスト,今泉忠明 監修")
        ),
        [
            person("今泉 忠明", Some("監修")),
            person("フクイ サチヨ", Some("イラスト"))
        ]
    );
}

#[test]
fn reads_the_marks_of_other_catalogues() {
    for (form, name, role) in [
        ("大和／和紀", "大和 和紀", None),
        ("山口‖仲美", "山口 仲美", None),
        ("幸田/文", "幸田 文", None),
        ("AC/DC", "AC/DC", None),
        ("[デイリー", "デイリー", None),
        ("鎌田定雄/著", "鎌田定雄", None),
        ("西谷, 元夫/編", "西谷 元夫", Some("編")),
        ("京都女子大学図書館／[編]", "京都女子大学図書館", Some("編")),
        (
            "和泉市久保惣記念美術館編集",
            "和泉市久保惣記念美術館",
            Some("編"),
        ),
        ("サンテグジュペリ 著", "サンテグジュペリ", None),
        ("亀井, 編", "亀井 編", None),
    ] {
        assert_eq!(
            record_people(&list(&[form]), None),
            [person(name, role)],
            "{form}"
        );
    }
    for (statement, name, role) in [
        ("紀野恵∥文", "紀野恵", Some("文")),
        ("[紫式部原著]", "紫式部", Some("原著")),
        ("日本放送協会編集", "日本放送協会", Some("編")),
        ("斎藤孝訳・責任編集", "斎藤孝", Some("訳・責任編集")),
    ] {
        assert_eq!(stated(statement), [person(name, role)], "{statement}");
    }
}

#[test]
fn reads_roles_from_a_responsibility_statement() {
    assert_eq!(
        stated("Mark Richards, Neal Ford 著,島田浩二 訳"),
        [
            person("Mark Richards", None),
            person("Neal Ford", None),
            person("島田浩二", Some("訳"))
        ]
    );
    assert_eq!(
        stated("Robert C. Martin著 ; 角征典訳"),
        [
            person("Robert C. Martin", None),
            person("角征典", Some("訳"))
        ]
    );
    assert_eq!(
        record_people(
            &list(&["中川, 李枝子", "山脇, 百合子"]),
            Some("中川李枝子 作、山脇百合子 絵")
        ),
        [
            person("中川 李枝子", Some("作")),
            person("山脇 百合子", Some("絵"))
        ]
    );
    // A space may also stand between the family and the given name.
    for written in ["島田 浩二（翻訳）", "島田 浩二訳"] {
        assert_eq!(stated(written), [person("島田 浩二", Some("訳"))]);
    }
    assert_eq!(stated("村川 行弘"), [person("村川 行弘", None)]);
    // A role listed by itself names nobody.
    assert_eq!(
        stated("平井康夫 著,前田宜延, 山口知彦, 訳"),
        [
            person("平井康夫", None),
            person("前田宜延", Some("訳")),
            person("山口知彦", Some("訳"))
        ]
    );
}

#[test]
fn a_role_word_the_table_lacks_still_ends_its_group() {
    assert_eq!(
        stated(
            "ダリウシュ・ヴォイチク 著代表,ジェームズ・チェシャー, オリバー・ウベルティ 地図・グラフィックス,花田知恵 訳"
        ),
        [
            person("ダリウシュ・ヴォイチク", None),
            person("ジェームズ・チェシャー", None),
            person("オリバー・ウベルティ", None),
            person("花田知恵", Some("訳"))
        ]
    );
    assert_eq!(
        stated("ジュリア・マレルバ, フェーベ・シッラーニ 絵と文,中島知子, 赤塚きょう子 訳"),
        [
            person("ジュリア・マレルバ", Some("絵・文")),
            person("フェーベ・シッラーニ", Some("絵・文")),
            person("中島知子", Some("訳")),
            person("赤塚きょう子", Some("訳"))
        ]
    );
    assert_eq!(
        stated("デイヴィッド・ダフ ぶん,マリアンナ・コッポ え,穂村弘 やく"),
        [
            person("デイヴィッド・ダフ", Some("文")),
            person("マリアンナ・コッポ", Some("絵")),
            person("穂村弘", Some("訳"))
        ]
    );
}

#[test]
fn reads_a_role_whose_words_the_catalogue_joins_or_brackets() {
    assert_eq!(
        stated("豊田直之 著(文・写真),あいすくりんs 企画協力"),
        [
            person("豊田直之", Some("文・写真")),
            person("あいすくりんs", Some("協力"))
        ]
    );
    assert_eq!(
        stated("角征典 日本語版解説,岡和田晃 日本語版編集代表"),
        [
            person("角征典", Some("解説")),
            person("岡和田晃", Some("編"))
        ]
    );
    // `著作` is authorship, not the role `作`.
    assert_eq!(
        stated("サンリオ 監修・著作"),
        [person("サンリオ", Some("監修"))]
    );
    assert_eq!(
        stated("藤岡弘、 著,田形千紘 [撮影]"),
        [person("藤岡弘、", None), person("田形千紘", None)]
    );
}

#[test]
fn a_name_the_catalogue_supplies_loses_its_brackets() {
    assert_eq!(
        stated("藤嶌果歩 著,[菊地泰久] [撮影],[角征典] 訳"),
        [
            person("藤嶌果歩", None),
            person("菊地泰久", None),
            person("角征典", Some("訳"))
        ]
    );
    // The brackets may enclose a part of a name, or several names.
    assert_eq!(
        stated("[夏目]漱石 著,[山田太郎, 鈴木次郎] 絵"),
        [
            person("夏目漱石", None),
            person("山田太郎", Some("絵")),
            person("鈴木次郎", Some("絵"))
        ]
    );
}

#[test]
fn others_left_out_of_a_statement_are_not_part_of_the_name() {
    assert_eq!(stated("庄司勝哉 [ほか] 著"), [person("庄司勝哉", None)]);
    assert_eq!(
        stated("庄司勝哉, [ほか] 編集委員"),
        [person("庄司勝哉", Some("編"))]
    );
    let creators = list(&[
        "村山, 澄江",
        "土屋, 裕昭, 1973-",
        "佐藤, 敦規, 1964-",
        "川内, 潤, 1980-",
    ]);
    assert_eq!(
        record_people(&creators, Some("村山澄江 [ほか] 監修")),
        [
            person("村山 澄江", Some("監修")),
            person("土屋 裕昭", None),
            person("佐藤 敦規", None),
            person("川内 潤", None)
        ]
    );
}

#[test]
fn gives_catalogue_names_the_roles_of_the_statement() {
    let creators = list(&["Richards, Mark (W. Mark)", "Ford, Neal", "島田, 浩二"]);
    assert_eq!(
        record_people(&creators, Some("Mark Richards, Neal Ford 著,島田浩二 訳")),
        [
            person("Mark Richards", None),
            person("Neal Ford", None),
            person("島田 浩二", Some("訳"))
        ]
    );
    let creators = list(&["Boswell, Dustin", "Foucher, Trevor", "角, 征典"]);
    assert_eq!(
        record_people(
            &creators,
            Some("ダスティン・ボズウェル, トレバー・フォシェ 著,角征典 訳")
        ),
        [
            person("Dustin Boswell", None),
            person("Trevor Foucher", None),
            person("角 征典", Some("訳"))
        ]
    );
    let creators = list(&["菊池, たけし, 1968-"]);
    assert_eq!(
        record_people(
            &creators,
            Some("菊池たけし, ファーイースト・アミューズメント・リサーチ 著")
        ),
        [
            person("菊池 たけし", None),
            person("ファーイースト・アミューズメント・リサーチ", None)
        ]
    );
    assert_eq!(
        record_people(&list(&["橋爪, 大三郎, 1948-"]), None),
        [person("橋爪 大三郎", None)]
    );
    assert_eq!(
        record_people(
            &list(&["島田, 浩二", "Ford, Neal"]),
            Some("Neal Ford 編,島田浩二 訳")
        ),
        [
            person("島田 浩二", Some("訳")),
            person("Neal Ford", Some("編"))
        ]
    );
}

#[test]
fn an_old_form_of_a_character_does_not_tell_two_people_apart() {
    assert_eq!(
        record_people(
            &list(&["池沢夏樹"]),
            Some("サンテグジュペリ作・絵,池澤夏樹 訳")
        ),
        [
            person("池沢夏樹", Some("訳")),
            person("サンテグジュペリ", Some("作・絵"))
        ]
    );
}

#[test]
fn a_foreign_name_spelled_otherwise_hides_no_one_else_the_statement_names() {
    assert_eq!(
        record_people(
            &list(&["Olsson, Ola", "石山, 健一", "加藤, 将貴"]),
            Some("オルラ オルソン 原著,石山健一, 加藤将貴, 中岡俊介 訳")
        ),
        [
            person("Ola Olsson", Some("原著")),
            person("石山 健一", Some("訳")),
            person("加藤 将貴", Some("訳")),
            person("中岡俊介", Some("訳"))
        ]
    );
    // The record does not tell which of the two foreign names the heading is.
    assert_eq!(
        record_people(
            &list(&["Howard, Richard, 1929-"]),
            Some(
                "アントワーヌ・ド・サンテグジュペリ 原作,リチャード・ハワード 英訳,小島俊明 和訳・注解"
            )
        ),
        [
            person("Richard Howard", None),
            person("小島俊明", Some("訳"))
        ]
    );
}

#[test]
fn a_person_the_statement_names_twice_keeps_every_role() {
    let statement = "山口能迪 監訳,山口能迪, 成田昇司 訳";
    let translators = [
        person("山口 能迪", Some("監訳・訳")),
        person("成田 昇司", Some("訳")),
    ];
    assert_eq!(
        record_people(&list(&["山口, 能迪", "成田, 昇司"]), Some(statement)),
        translators
    );
    // A second mention leaves the names spelled otherwise as many as the catalogue's.
    assert_eq!(
        record_people(&list(&["山口, 能迪", "成田, 昇治"]), Some(statement)),
        [
            person("山口 能迪", Some("監訳・訳")),
            person("成田 昇治", Some("訳"))
        ]
    );
}

#[test]
fn a_name_of_only_a_dot_names_nobody() {
    assert_eq!(record_people(&list(&["."]), Some(". 著")), []);
    // The role written after the dot still ends the names before it.
    assert_eq!(
        stated("堀井雄二, . 著,島田浩二 訳"),
        [person("堀井雄二", None), person("島田浩二", Some("訳"))]
    );
}
