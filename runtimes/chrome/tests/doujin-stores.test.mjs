import assert from "node:assert/strict";
import test from "node:test";
import { boothBook, boothTitle, shopName } from "../../../libs/book-products/booth.ts";
import { bookwalkerCredit } from "../../../libs/book-products/bookwalker.ts";
import { listedCredits } from "../../../libs/book-products/credits.ts";
import { splitEdition } from "../../../libs/book-products/kinokuniya.ts";
import { melonbooksTitle } from "../../../libs/book-products/melonbooks.ts";
import { netoffIsbn, netoffTitle } from "../../../libs/book-products/netoff.ts";
import { names, withoutSaleNotes } from "../../../libs/book-products/page-text.ts";
import {
  surugayaBook,
  surugayaCodes,
  surugayaCredits,
  surugayaTitle,
} from "../../../libs/book-products/surugaya.ts";
import { toranoanaCredits } from "../../../libs/book-products/toranoana.ts";

void test("BOOTH's mixed categories count as books only when the product says it is one", () => {
  const trpg = "204";
  for (const [category, title, description] of [
    ["56", "短編まとめ", ""],
    [trpg, "灰色城綺譚（TRPGルールブック）", ""],
    [trpg, "【CoC】胡桃炸裂症候群", "クトゥルフ神話TRPGシナリオです。"],
    ["7", "風景画集 2026", ""],
    ["142", "作り方の本", ""],
  ]) {
    assert.equal(boothBook(category, title, description), true, title);
  }
  for (const [category, title, description] of [
    [trpg, "灰色城綺譚 マップ素材", "灰色城綺譚のルールブックに使える素材です。"],
    [trpg, "シナリオ用 立ち絵素材集", "シナリオです。"],
    ["7", "夕焼けの一枚絵", ""],
    ["143", "日本列島すごろく", ""],
    ["208", "ルールブック柄のTシャツ", ""],
    [null, "灰色城綺譚（TRPGルールブック）", ""],
  ]) {
    assert.equal(boothBook(category, title, description), false, title);
  }
});

void test("a BOOTH page's title gives the shop, even when either name contains a hyphen", () => {
  assert.equal(shopName("本 - 上 - 店 - 支店 - BOOTH", "本 - 上"), "店 - 支店");
  assert.equal(shopName("別の本 - 店 - BOOTH", "本"), undefined);
  assert.equal(shopName(undefined, "本"), undefined);
});

void test("only a closing note of the kind of book leaves a BOOTH title", () => {
  assert.equal(boothTitle("灰色城綺譚（TRPGルールブック）"), "灰色城綺譚");
  for (const title of ["灰色城綺譚（完全版）", "灰色城綺譚 ルールブック", "（ルールブック）"]) {
    assert.equal(boothTitle(title), title);
  }
});

void test("notes about the sale leave a title, but a set, a system or a volume stays", () => {
  for (const [heading, title] of [
    ["言音世界【特典付】", "言音世界"],
    ["浮雲 参【メロン限定特典付き】", "浮雲 参"],
    ["冬の国-総集編-【再販版】", "冬の国-総集編-"],
    ["【C109新刊・予約】冬の国【特典付】", "冬の国"],
    ["【新刊セット】冬の国 総集編", "【新刊セット】冬の国 総集編"],
    ["【CoC7th】冬の国", "【CoC7th】冬の国"],
    ["冬の国【下】", "冬の国【下】"],
    ["冬の国【特典付】下", "冬の国【特典付】下"],
    ["【特典】", "【特典】"],
    ["【】冬の国", "【】冬の国"],
    ["冬の国１【電子特典付き】", "冬の国１"],
    ["【電子版限定特典付き】冬の国1", "冬の国1"],
    ["冬の国1【電子版描き下ろし漫画付き】", "冬の国1【電子版描き下ろし漫画付き】"],
    ["【合本版】冬の国", "【合本版】冬の国"],
  ]) {
    assert.equal(withoutSaleNotes(heading), title);
  }
  assert.equal(boothTitle("【新刊】灰色城綺譚（TRPGルールブック）"), "灰色城綺譚");
  assert.equal(melonbooksTitle("【小説】冬の国【特典付】"), "冬の国");
  assert.equal(melonbooksTitle("【小説】"), "【小説】");
});

void test("the others a store leaves out of a list are no name", () => {
  assert.deepEqual(names(["もっちー/他", "他", "ほか(翻訳)", "すきま書房/すきま", "其他"]), [
    "もっちー",
    "すきま書房/すきま",
    "其他",
  ]);
});

void test("a mark a store writes in place of an author is no name", () => {
  assert.deepEqual(
    names([
      ".",
      "． (著)",
      ".(編集)",
      ". （編集）",
      "-",
      "スクウェア・エニックス(編集)",
      "F.E.A.R.",
    ]),
    ["スクウェア・エニックス(編集)", "F.E.A.R."],
  );
});

void test("a store's note of authorship leaves a name, except one the Vault would misread alone", () => {
  assert.deepEqual(
    names(["夏目漱石 (著)", "森鷗外（著者）", "幸田露伴 著", "佐々木 文 (著)", "水原 文"]),
    ["夏目漱石", "森鷗外", "幸田露伴", "佐々木 文 (著)", "水原 文"],
  );
});

void test("駿河屋's departments decide what is a book, and 卓上ゲーム only by its title", () => {
  assert.equal(surugayaBook(["同人誌", "男性向け"], "短編集"), true);
  assert.equal(surugayaBook(["書籍", "コミック"], "短編集"), true);
  const game = ["おもちゃホビー", "テーブルトークRPG"];
  assert.equal(surugayaBook(game, "灰色城綺譚 ルールブック"), true);
  assert.equal(surugayaBook(game, "20面ダイス"), false);
  assert.equal(surugayaBook(["ゲーム"], "攻略ルールブック"), false);
  assert.equal(surugayaBook([], "ルールブック"), false);
});

void test("駿河屋's ISBN comes from the page's own product, and its own stock number is none", () => {
  const scripts = (...items) => items.map((item) => ({ textContent: JSON.stringify(item) }));
  const product = (productID, gtin13) => ({ "@type": "Product", productID, gtin13 });
  const page = scripts(
    { "@type": "BreadcrumbList" },
    [product("3Z166247", "9784800256799")],
    [product("3Z21736", "9784087520477")],
  );
  const own = surugayaCodes(page, "3Z21736");
  assert.deepEqual(own.collected(), {
    isbns: ["9784087520477"],
    identifiers: [{ kind: "ean", value: "9784087520477" }],
  });
  assert.equal(own.publicationCode(), true);
  assert.deepEqual(surugayaCodes(page, "ZHORO97787").collected(), { isbns: [] });
  // The store numbers some self-published books itself, under a prefix no publisher is given.
  assert.deepEqual(surugayaCodes(scripts(product("1", "0400310841933")), "1").collected(), {
    isbns: [],
  });
  // A magazine's JAN is no ISBN.
  assert.deepEqual(surugayaCodes(scripts(product("1", "4910000000008")), "1").collected(), {
    isbns: [],
    identifiers: [{ kind: "ean", value: "4910000000008" }],
  });
});

void test("とらのあな's one credit line of a trade book names each person with the role", () => {
  for (const [line, credits] of [
    ["今泉忠明/監修 田草川史彦/監修", ["今泉忠明/監修", "田草川史彦/監修"]],
    ["大林 太良/監修 青木 周平/〔ほか〕編", ["大林 太良/監修", "青木 周平/編"]],
    ["深谷圭助/監修 百人一首研究会", ["深谷圭助/監修", "百人一首研究会"]],
    ["夏目 漱石", ["夏目 漱石"]],
    ["夏目漱石/〔著〕 南條竹則/編訳", ["夏目漱石/著", "南條竹則/編訳"]],
    ["〔文化社/翻訳協力〕", ["文化社/協力"]],
    ["エミヤ〔オルタ〕", ["エミヤ〔オルタ〕"]],
    ["〔架空〕太郎/〔著〕", ["〔架空〕太郎/著"]],
    ["山田太郎/ぶん 佐藤花子/さく・え", ["山田太郎/文", "佐藤花子/作・絵"]],
    [
      "山田太郎/番組総合監修 佐藤花子/カバー・本文イラスト",
      ["山田太郎/総合監修", "佐藤花子/カバー・イラスト"],
    ],
    // A character's designer did not draft the story.
    ["あき/キャラクター原案 佐藤花子/脚本原案", ["あき/キャラクター原案", "佐藤花子/原案"]],
    ["あおくろ/倉咲葵", ["あおくろ/倉咲葵"]],
    ["鈴木銀一郎/翔企画 佐藤花子/編集企画", ["鈴木銀一郎/翔企画", "佐藤花子/編集・企画"]],
  ]) {
    assert.deepEqual(toranoanaCredits(line), credits);
  }
});

void test("every row 駿河屋 repeats for one role names a person, authors before artists", () => {
  const credits = surugayaCredits([
    ["出版社", ["砂上の空論"]],
    ["監", ["今泉忠明"]],
    ["画", ["久瀬まつり"]],
    ["画", ["ｅｇｏやん", "島人"]],
    ["著", ["島人"]],
    ["原作", ["原作：りぃん"]],
    ["監", ["りぃん"]],
    ["カテゴリ", ["同人誌"]],
  ]);
  assert.deepEqual(
    [...credits],
    [
      ["島人", "島人(著・画)"],
      ["りぃん", "りぃん(原作・監修)"],
      ["久瀬まつり", "久瀬まつり(画)"],
      ["egoやん", "ｅｇｏやん(画)"],
      ["今泉忠明", "今泉忠明(監修)"],
    ],
  );
});

void test("駿河屋's own notes leave the title, but words the details do not repeat stay", () => {
  for (const [heading, stated, title] of [
    ["<<日本文学>> 吾輩は猫である 上 / 夏目漱石", ["夏目漱石", "集英社"], "吾輩は猫である 上"],
    ["【オリジナル】 ルールブック＆シナリオ 冬の国 / かりん堂", ["かりん堂"], "冬の国"],
    ["<<TRPG>> 卓の記録 / 猫又 / 猫又＆潮屋Ｇ", ["猫又", "猫又＆潮屋G"], "卓の記録"],
    ["光 / 影", ["夏目漱石"], "光 / 影"],
    ["夏目漱石", ["夏目漱石"], "夏目漱石"],
  ]) {
    assert.equal(surugayaTitle(heading, stated), title);
  }
});

void test("ネットオフ's heading loses the size, and only a closing edition is an edition", () => {
  for (const [heading, size, stated] of [
    ["段ボール入門＜第8改訂版＞/単行本", "単行本", ["段ボール入門", "第8改訂版"]],
    ["冬の国 大活字本＜1＞/文庫", "文庫", ["冬の国 大活字本 1"]],
    ["冬の国 ＜全13巻セット＞", "新書版", ["冬の国 全13巻セット"]],
    ["光/影", "単行本", ["光/影"]],
    ["＜冬の国＞", undefined, ["＜冬の国＞"]],
  ]) {
    assert.deepEqual(netoffTitle(heading, size), stated);
  }
});

void test("ネットオフ's ISBN-13s get back the 978 the store leaves off", () => {
  for (const [written, isbn] of [
    ["4754732899", "9784754732899"],
    ["9784396792183", "9784396792183"],
    ["4101010013", "4101010013"],
    ["410101001X", "410101001X"],
    [undefined, undefined],
  ]) {
    assert.equal(netoffIsbn(written), isbn);
  }
});

void test("BOOK☆WALKER's credits keep the roles the Vault knows and drop the others", () => {
  for (const [credit, expected] of [
    ["川原礫(原作)", "川原礫(原作)"],
    ["春園ショウ(イラスト・漫画)", "春園ショウ(イラスト・漫画)"],
    ["磁石(口絵・本文イラスト)", "磁石(イラスト)"],
    ["川原礫(原作・脚本)", "川原礫(原作)"],
    ["みっつばー(その他)", "みっつばー"],
    ["abec(キャラクターデザイン)", "abec"],
    ["編集部", "編集部"],
  ]) {
    assert.equal(bookwalkerCredit(credit), expected);
  }
});

void test("a list that turns names around and shares a role names each person as the book does", () => {
  for (const [entries, credits] of [
    [
      [
        "ボズウェル，ダスティン〈Ｂｏｓｗｅｌｌ，Ｄｕｓｔｉｎ〉",
        "フォシェ，トレバー【著】〈Ｆｏｕｃｈｅｒ〉",
        "角 征典【訳】",
      ],
      ["ダスティン・ボズウェル(著)", "トレバー・フォシェ(著)", "角 征典(訳)"],
    ],
    [["マーチン，ロバート・Ｃ．【著】"], ["ロバート・Ｃ・マーチン(著)"]],
    [["ローリング，Ｊ．Ｋ．【作】"], ["Ｊ．Ｋ．ローリング(作)"]],
    [
      ["Martin, Robert", "Pree，Wolfgang"],
      ["Robert Martin", "Wolfgang Pree"],
    ],
    [
      ["じゅげむ編集部【編】", "畔上能力"],
      ["じゅげむ編集部(編)", "畔上能力"],
    ],
    [
      ["五味太郎【絵と文】", "岡和田 晃【監修、翻訳】"],
      ["五味太郎(絵・文)", "岡和田 晃(監修・翻訳)"],
    ],
  ]) {
    assert.deepEqual(listedCredits(entries), credits);
  }
});

void test("紀伊國屋書店's closing edition is an edition, unlike any other closing note", () => {
  assert.deepEqual(splitEdition("吾輩は猫である （改版）"), ["吾輩は猫である", "改版"]);
  assert.deepEqual(splitEdition("C Programming Language （2ND）"), [
    "C Programming Language",
    "2ND",
  ]);
  assert.deepEqual(splitEdition("短編集 （上）"), ["短編集 （上）"]);
});
