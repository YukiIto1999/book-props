//! Author entries as stores, saved books, and people who type them write them.

use book_props_statement::{Person, name_key, people, stored_people};

fn person(name: &str, role: Option<&str>) -> Person {
    Person {
        name: name.to_owned(),
        role: role.map(str::to_owned),
    }
}

fn list(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|entry| (*entry).to_owned()).collect()
}

#[test]
fn splits_roles_off_author_names() {
    for (written, name, role) in [
        ("島田 浩二（翻訳）", "島田 浩二", Some("訳")),
        ("島田 浩二（翻訳） (Translator)", "島田 浩二", Some("訳")),
        ("島田 浩二（翻訳） 監修", "島田 浩二", Some("訳・監修")),
        ("Kent Beck (Author)", "Kent Beck", None),
        ("山田 太郎 (監修)", "山田 太郎", Some("監修")),
        ("山田太郎[解説]", "山田太郎", Some("解説")),
        ("山田太郎【解説】", "山田太郎", Some("解説")),
        ("山田太郎〔解説〕", "山田太郎", Some("解説")),
        ("島田浩二 訳", "島田浩二", Some("訳")),
        ("赤川 朗 イラスト", "赤川 朗", Some("イラスト")),
        ("山田太郎 医学監修", "山田太郎", Some("監修")),
        ("山田太郎ほか 解説", "山田太郎", Some("解説")),
        ("角征典訳", "角征典", Some("訳")),
        ("山田訳", "山田", Some("訳")),
        ("青山しおり・編", "青山しおり", Some("編")),
        // The longest word is the role, and more may follow it.
        ("山田太郎共編", "山田太郎", Some("編")),
        ("山田太郎総監修", "山田太郎", Some("総合監修")),
        ("山田太郎校訂", "山田太郎", None),
        ("山田太郎訳・絵", "山田太郎", Some("訳・絵")),
        // No kanji ends a name in katakana, so a role as short as this one starts there.
        ("マーク・トウェイン作", "マーク・トウェイン", Some("作")),
        (
            "ビンバ・ランドマン文・絵",
            "ビンバ・ランドマン",
            Some("文・絵"),
        ),
        // A role may also stand before the name; one after it wins.
        ("協力：Ozy", "Ozy", Some("協力")),
        ("作/絵：山田太郎", "山田太郎", Some("作・絵")),
        ("監修: 山田 太郎 (訳)", "山田 太郎", Some("訳")),
        ("協力：今泉忠明 (著)", "今泉忠明", Some("協力")),
    ] {
        assert_eq!(people(&list(&[written])), [person(name, role)], "{written}");
    }
}

#[test]
fn splits_a_role_written_beside_a_slash() {
    assert_eq!(
        people(&list(&[
            "今泉忠明／監修",
            "山田 太郎 / 著",
            "佐藤花子/作・絵",
            "鈴木一郎/ほか編",
            "鉄拳/絵"
        ])),
        [
            person("今泉忠明", Some("監修")),
            person("山田 太郎", None),
            person("佐藤花子", Some("作・絵")),
            person("鈴木一郎", Some("編")),
            person("鉄拳", Some("絵"))
        ]
    );
    // The names on its other side share the role.
    for written in [
        "菊池 たけし/F.E.A.R./原案",
        "菊池 たけし / F.E.A.R. / 原案",
        "原案/菊池 たけし/F.E.A.R.",
        "菊池 たけし/F.E.A.R. 原案",
    ] {
        assert_eq!(
            people(&list(&[written])),
            [
                person("菊池 たけし", Some("原案")),
                person("F.E.A.R.", Some("原案"))
            ]
        );
    }
    // It may stand between two roles, before a bracketed one, or before the others left out.
    assert_eq!(
        people(&list(&[
            "クイープ 訳／監修",
            "五味太郎 作/絵",
            "谷川俊太郎 文/編",
            "MATOI PUBLISHING編/著",
            "井上靖/〔著〕",
            "山田太郎/他",
            "佐藤花子/監修 他"
        ])),
        [
            person("クイープ", Some("訳・監修")),
            person("五味太郎", Some("作・絵")),
            person("谷川俊太郎", Some("文・編")),
            person("MATOI PUBLISHING", Some("編")),
            person("井上靖", None),
            person("山田太郎", None),
            person("佐藤花子", Some("監修"))
        ]
    );
    assert_eq!(people(&list(&["./著"])), []);
    // Without it the name may end in a long vowel written as a hyphen.
    assert_eq!(
        people(&list(&["ジェフ・キニ-/著"])),
        [person("ジェフ・キニー", None)]
    );
}

#[test]
fn a_space_parts_the_people_whose_role_follows_a_slash() {
    for (written, named) in [
        (
            "今泉忠明/監修 田草川史彦/監修",
            [("今泉忠明", Some("監修")), ("田草川史彦", Some("監修"))],
        ),
        (
            "大林 太良/監修 青木 周平/〔ほか〕編",
            [("大林 太良", Some("監修")), ("青木 周平", Some("編"))],
        ),
        (
            "深谷圭助/監修 百人一首研究会",
            [("深谷圭助", Some("監修")), ("百人一首研究会", None)],
        ),
        (
            "夏目漱石/〔著〕 南條竹則/編訳",
            [("夏目漱石", None), ("南條竹則", Some("編訳"))],
        ),
        (
            "山田太郎/ぶん 佐藤花子/さく・え",
            [("山田太郎", Some("文")), ("佐藤花子", Some("作・絵"))],
        ),
        (
            "五味太郎 作/絵 佐藤花子/訳",
            [("五味太郎", Some("作・絵")), ("佐藤花子", Some("訳"))],
        ),
        (
            "山田太郎/番組総合監修 佐藤花子/カバー・本文イラスト",
            [
                ("山田太郎", Some("総合監修")),
                ("佐藤花子", Some("イラスト")),
            ],
        ),
        // One known role tells that the other words are roles too.
        (
            "塚田英明/監修 寺田克也/オリジナルF90デザイン",
            [("塚田英明", Some("監修")), ("寺田克也", None)],
        ),
        (
            "寺田克也/タイトルロゴ協力 塚田英明/監修",
            [("寺田克也", Some("協力")), ("塚田英明", Some("監修"))],
        ),
        // Another name may stand after the slash instead of a role.
        ("あおくろ/倉咲葵", [("あおくろ", None), ("倉咲葵", None)]),
        (
            "元宮秀介/ワンナップ監修",
            [("元宮秀介", Some("監修")), ("ワンナップ", Some("監修"))],
        ),
        // Brackets around a whole credit mark what the book itself does not state.
        (
            "〔文化社/翻訳協力〕 〔架空〕太郎/〔著〕",
            [("文化社", Some("協力")), ("〔架空〕太郎", None)],
        ),
    ] {
        assert_eq!(
            people(&list(&[written])),
            named.map(|(name, role)| person(name, role)),
            "{written}"
        );
    }
    assert_eq!(
        people(&list(&["島田浩二/訳 (監修)", "エミヤ〔オルタ〕"])),
        [
            person("島田浩二", Some("訳・監修")),
            person("エミヤ〔オルタ〕", None)
        ]
    );
}

#[test]
fn a_space_parts_the_people_whose_role_stands_before_the_name() {
    for (written, named) in [
        (
            "漫画 アマヅミ 原作・監修 VIC Game Studios",
            vec![
                ("アマヅミ", Some("漫画")),
                ("VIC Game Studios", Some("原作・監修")),
            ],
        ),
        (
            "漫画 さかもとびん 原作 小太刀 右京 キャラクターデザイン RAHWIA",
            vec![
                ("さかもとびん", Some("漫画")),
                ("小太刀 右京", Some("原作")),
                ("RAHWIA", None),
            ],
        ),
        (
            "監修 ココネ株式会社",
            vec![("ココネ株式会社", Some("監修"))],
        ),
        ("著 監修 山田太郎", vec![("山田太郎", Some("監修"))]),
        // A role that closes the line is another one of the last person.
        ("監修 山田太郎 訳", vec![("山田太郎", Some("訳"))]),
        // A given name spelled like a role may also be a family name.
        ("文 在寅", vec![("文 在寅", None)]),
    ] {
        let named: Vec<Person> = named
            .into_iter()
            .map(|(name, role)| person(name, role))
            .collect();
        assert_eq!(people(&list(&[written])), named, "{written}");
    }
}

#[test]
fn takes_off_a_role_it_does_not_store() {
    assert_eq!(
        people(&list(&[
            "山田太郎 (その他)",
            "鈴木一郎(監修, 読み手)",
            "あき/キャラクター原案",
            "田中次郎/カバー・口絵・イラスト",
            "F.E.A.R. ゲームデザイン",
            "長沢 智治(監訳)(その他)",
            "原作 : 日本一ソフトウェア(Other Contributor)"
        ])),
        [
            person("山田太郎", None),
            person("鈴木一郎", Some("監修")),
            person("あき", None),
            person("田中次郎", Some("イラスト")),
            person("F.E.A.R.", None),
            person("長沢 智治", Some("監訳")),
            person("日本一ソフトウェア", Some("原作"))
        ]
    );
}

#[test]
fn takes_one_role_off_a_name() {
    // What is left may itself end in a role word, which belongs to the name.
    for written in ["佐々木 文(著)", "佐々木 文 著", "佐々木 文/著"] {
        assert_eq!(people(&list(&[written])), [person("佐々木 文", None)]);
    }
}

#[test]
fn a_given_name_spelled_like_a_role_stays_in_the_name() {
    assert_eq!(
        people(&list(&["水原 文", "石橋 絵(イラスト)", "林 文 訳"])),
        [
            person("水原 文", None),
            person("石橋 絵", Some("イラスト")),
            person("林 文", Some("訳"))
        ]
    );
    assert_eq!(
        people(&list(&[
            "谷川俊太郎 文",
            "林 明子 絵",
            "tupera tupera 絵",
            "ゆう 文"
        ])),
        [
            person("谷川俊太郎", Some("文")),
            person("林 明子", Some("絵")),
            person("tupera tupera", Some("絵")),
            person("ゆう", Some("文"))
        ]
    );
}

#[test]
fn a_stored_name_reads_back_as_itself() {
    // A stored list keeps the role beside the name, so only a given name is left at the end of one.
    for (name, role) in [
        ("八重樫 文", None),
        ("谷川俊太郎 文", None),
        ("佐々木 文", Some("訳")),
        ("谷川俊太郎", Some("文")),
        ("山田太郎", Some("装丁")),
    ] {
        assert_eq!(stored_people([(name, role)]), [person(name, role)]);
    }
    // Any other role in an entry was typed there.
    assert_eq!(
        stored_people([("角征典 訳", None), ("島田 浩二（翻訳）", Some("監修"))]),
        [
            person("角征典", Some("訳")),
            person("島田 浩二", Some("訳・監修"))
        ]
    );
}

#[test]
fn the_others_a_list_leaves_out_are_no_author() {
    for others in [
        "ほか",
        "他",
        "その他",
        "[ほか]",
        "〔ほか〕",
        "(他)",
        "et al.",
        "[et al.]",
    ] {
        assert_eq!(
            people(&list(&["山田太郎", others])),
            [person("山田太郎", None)]
        );
        assert_eq!(
            people(&list(&[&format!("山田太郎(訳) {others}")])),
            [person("山田太郎", Some("訳"))]
        );
    }
    for others in ["ほか", "他", "[ほか]", "〔ほか〕", "[ほか] "] {
        assert_eq!(
            people(&list(&[&format!("西宮市大谷記念美術館／{others}編集")])),
            [person("西宮市大谷記念美術館", Some("編"))]
        );
    }
}

#[test]
fn a_person_listed_again_keeps_every_role() {
    assert_eq!(
        people(&list(&[
            "岡和田 晃(監修)",
            "見田 航介",
            "岡和田晃(翻訳)",
            "見田 航介(訳・解説)",
            "岡和田 晃(監修)",
            "見田 航介(著)"
        ])),
        [
            person("岡和田 晃", Some("監修・訳")),
            person("見田 航介", Some("訳・解説"))
        ]
    );
}

#[test]
fn keeps_names_that_only_end_like_a_role() {
    assert_eq!(people(&list(&["山田 健作"])), [person("山田 健作", None)]);
    assert_eq!(people(&list(&["角訳"])), [person("角訳", None)]);
    assert_eq!(
        people(&list(&["Jane Editor"])),
        [person("Jane Editor", None)]
    );
    for name in ["佐藤理絵", "ユキ絵"] {
        assert_eq!(people(&list(&[name])), [person(name, None)]);
    }
    assert_eq!(people(&list(&["浅井 音楽"])), [person("浅井 音楽", None)]);
    assert_eq!(
        people(&list(&["岩波書店辞典編集部"])),
        [person("岩波書店辞典編集部", None)]
    );
    assert_eq!(
        people(&list(&["坊っちゃん (上)"])),
        [person("坊っちゃん (上)", None)]
    );
}

#[test]
fn a_name_of_only_dots_or_hyphens_names_nobody() {
    assert_eq!(
        people(&list(&[
            "．",
            "-",
            "―",
            "ー",
            ".(編集)",
            ". .",
            "スクウェア・エニックス(編集)"
        ])),
        [person("スクウェア・エニックス", Some("編"))]
    );
    assert_eq!(
        people(&list(&["堀井雄二 & .", "F.E.A.R.", "・"])),
        [
            person("堀井雄二", None),
            person("F.E.A.R.", None),
            person("・", None)
        ]
    );
}

#[test]
fn splits_names_written_together_only_when_each_is_a_name() {
    assert_eq!(
        people(&list(&["菊池 たけし/F.E.A.R."])),
        [person("菊池 たけし", None), person("F.E.A.R.", None)]
    );
    assert_eq!(
        people(&list(&["元宮秀介＆ワンナップ"])),
        [person("元宮秀介", None), person("ワンナップ", None)]
    );
    assert_eq!(
        people(&list(&["北沢慶/グループSNE"])),
        [person("北沢慶", None), person("グループSNE", None)]
    );
    // The second name may end in a role word, or the role may follow it for both.
    assert_eq!(
        people(&list(&["鈴木銀一郎/翔企画"])),
        [person("鈴木銀一郎", None), person("翔企画", None)]
    );
    assert_eq!(
        people(&list(&["安田均/グループSNE監修"])),
        [
            person("安田均", Some("監修")),
            person("グループSNE", Some("監修"))
        ]
    );
    assert_eq!(
        people(&list(&["Simon & Schuster"])),
        [person("Simon & Schuster", None)]
    );
    assert_eq!(people(&list(&["AT&T Press"])), [person("AT&T Press", None)]);
    assert_eq!(
        people(&list(&["Mark Richards & Neal Ford"])),
        [person("Mark Richards", None), person("Neal Ford", None)]
    );
}

#[test]
fn a_mark_inside_a_name_separates_nothing() {
    for written in [
        // A slash between abbreviations is part of the name.
        "I/O編集部",
        "日本歯科CAD/CAM学会",
        "WHO/FAO/UNU合同専門協議会",
        "RFE/RL, inc",
        "m/g",
        // An ampersand between Latin letters is part of a word.
        "C&R研究所",
        "MS&ADインターリスク総研株式会社",
        "グループB&W",
        "Texas A&M大学",
        // The name ends as a group's does.
        "山田&パートナーズ",
        "三菱UFJリサーチ&コンサルティング",
        "授業力&学級づくり研究会",
        // What stands before it is no full name.
        "ベーカー&マッケンジー法律事務所(外国法共同事業)",
        "ネイチャー&サイエンス",
        "アレン&リンダ・アンダーソン",
        "M.&H.A.レイ",
    ] {
        assert_eq!(people(&list(&[written])), [person(written, None)]);
        assert_eq!(stored_people([(written, None)]), [person(written, None)]);
    }
    for (written, names) in [
        ("I/O編集部/山田太郎", ["I/O編集部", "山田太郎"]),
        ("Hypergryph/Yostar", ["Hypergryph", "Yostar"]),
        ("TYPE-MOON/FGO PROJECT", ["TYPE-MOON", "FGO PROJECT"]),
        ("KADOKAWA/ILCA編集部", ["KADOKAWA", "ILCA編集部"]),
        (
            "Simon & Schuster/山田太郎",
            ["Simon & Schuster", "山田太郎"],
        ),
        (
            "山田&パートナーズ/佐藤太郎",
            ["山田&パートナーズ", "佐藤太郎"],
        ),
        ("KADOKAWA / ILCA編集部", ["KADOKAWA", "ILCA編集部"]),
        ("黒瀬浩介&枢木ユウ", ["黒瀬浩介", "枢木ユウ"]),
        ("Mark Richards&島田 浩二", ["Mark Richards", "島田 浩二"]),
        (
            "クライブ・カッスラー&グラハム・ブラウン",
            ["クライブ・カッスラー", "グラハム・ブラウン"],
        ),
    ] {
        assert_eq!(
            people(&list(&[written])),
            names.map(|name| person(name, None))
        );
    }
    assert_eq!(
        people(&list(&["Erich Gamma/Richard Helm/本位田 真一 (監訳)"])),
        ["Erich Gamma", "Richard Helm", "本位田 真一"].map(|name| person(name, Some("監訳")))
    );
}

#[test]
fn a_mark_inside_brackets_separates_nothing() {
    for written in [
        "「スピン/spin」編集部",
        "『A&B』制作委員会",
        "「朝、昼、夜」編集部",
        "渡辺恒彦(ヒーロー文庫/イマジカインフォス)",
    ] {
        assert_eq!(people(&list(&[written])), [person(written, None)]);
    }
    assert_eq!(
        people(&list(&["「スピン/spin」編集部/山田太郎"])),
        [
            person("「スピン/spin」編集部", None),
            person("山田太郎", None)
        ]
    );
}

#[test]
fn splits_names_listed_with_a_comma() {
    assert_eq!(
        people(&list(&["朱鷺田 祐介、岡和田 晃"])),
        [person("朱鷺田 祐介", None), person("岡和田 晃", None)]
    );
    // A role written once is every name's, and a role written with each is its own.
    assert_eq!(
        people(&list(&[
            "猪股 健太郎、河合 宜文 (監訳)(Other Contributor)",
            "ドゥ・カンドル(著)、加茂儀一(訳)",
            "坂本 雅之、小川 涼/アーカム・メンバーズ(翻訳)"
        ])),
        [
            person("猪股 健太郎", Some("監訳")),
            person("河合 宜文", Some("監訳")),
            person("ドゥ・カンドル", None),
            person("加茂儀一", Some("訳")),
            person("坂本 雅之", Some("訳")),
            person("小川 涼", Some("訳")),
            person("アーカム・メンバーズ", Some("訳"))
        ]
    );
    assert_eq!(
        people(&list(&["山田太郎(監修)、鈴木一郎、ほか訳"])),
        [
            person("山田太郎", Some("監修")),
            person("鈴木一郎", Some("訳"))
        ]
    );
    for written in ["山田太郎、鈴木一郎、他", "山田太郎、鈴木一郎ほか"] {
        assert_eq!(
            people(&list(&[written])),
            [person("山田太郎", None), person("鈴木一郎", None)]
        );
    }
    assert_eq!(
        people(&list(&["リチャード・ドーキンス、水原 文"])),
        [
            person("リチャード・ドーキンス", None),
            person("水原 文", None)
        ]
    );
    // Each says what the others beside it did not.
    for written in [
        "長沢 智治(監訳)(その他)、角 征典",
        "長沢 智治(監訳)、角 征典 (Other Contributor)、ほか",
    ] {
        assert_eq!(
            people(&list(&[written])),
            [person("長沢 智治", Some("監訳")), person("角 征典", None)]
        );
    }
}

#[test]
fn listed_names_share_the_role_written_before_or_after_them() {
    assert_eq!(
        people(&list(&["監修：今泉忠明、山田太郎"])),
        [
            person("今泉忠明", Some("監修")),
            person("山田太郎", Some("監修"))
        ]
    );
    assert_eq!(
        people(&list(&["角 征典、島田 浩二 (翻訳)、ほか"])),
        [
            person("角 征典", Some("訳")),
            person("島田 浩二", Some("訳"))
        ]
    );
    // A role written with each name is its own, wherever it stands.
    assert_eq!(
        people(&list(&["原作：大場つぐみ、小畑健（作画）"])),
        [
            person("大場つぐみ", Some("原作")),
            person("小畑健", Some("作画"))
        ]
    );
}

#[test]
fn a_comma_inside_one_name_does_not_split_it() {
    for written in ["藤岡弘、", "藤岡弘、 著", "藤岡弘、(著)"] {
        assert_eq!(people(&list(&[written])), [person("藤岡弘、", None)]);
    }
    assert_eq!(
        people(&list(&["クヌース、D.E."])),
        [person("クヌース、D.E.", None)]
    );
    // Such names may stand in a list.
    assert_eq!(
        people(&list(&["グレアム、R.L.、クヌース、D.E. (著)"])),
        [
            person("グレアム、R.L.", None),
            person("クヌース、D.E.", None)
        ]
    );
    for written in ["西村 京太郎、藤岡弘、", "西村 京太郎(著)、藤岡弘、(著)"]
    {
        assert_eq!(
            people(&list(&[written])),
            [person("西村 京太郎", None), person("藤岡弘、", None)]
        );
    }
    // A given name spelled out may as well be a person of one name, and more initials a group.
    assert_eq!(
        people(&list(&["クヌース、ドナルド", "アトリエサード、F.E.A.R."])),
        [
            person("クヌース", None),
            person("ドナルド", None),
            person("アトリエサード", None),
            person("F.E.A.R.", None)
        ]
    );
}

#[test]
fn compares_spellings_of_the_same_name() {
    assert_eq!(name_key("角 征典"), name_key("角征典"));
    assert_eq!(
        name_key("トレバ-・フォシェ"),
        name_key("トレバー・フォシェ")
    );
    assert_eq!(
        name_key("トレバー フォシェ"),
        name_key("トレバー・フォシェ")
    );
    assert_eq!(name_key("Robert C.Martin"), name_key("Robert C Martin"));
    assert_eq!(
        name_key("オライリー・ジャパン"),
        name_key("オライリージャパン")
    );
    assert_eq!(name_key("藤岡弘、"), name_key("藤岡弘"));
    assert_eq!(
        name_key("エバーハルト・シュミット-アスマン"),
        name_key("エバーハルト・シュミットーアスマン")
    );
    assert_eq!(name_key("髙橋 三郎"), name_key("高橋 三郎"));
    assert_ne!(name_key("角 征典"), name_key("角谷 信太郎"));
}
