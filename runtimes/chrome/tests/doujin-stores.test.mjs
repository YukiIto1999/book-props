import assert from "node:assert/strict";
import test from "node:test";
import { boothBook, boothTitle, shopName } from "../../../libs/book-products/booth.ts";
import { bookwalkerCredit } from "../../../libs/book-products/bookwalker.ts";
import { credit, listedCredits } from "../../../libs/book-products/credits.ts";
import { linkedPeople, splitEdition } from "../../../libs/book-products/kinokuniya.ts";
import { melonbooksTitle } from "../../../libs/book-products/melonbooks.ts";
import { netoffIsbn, netoffTitle } from "../../../libs/book-products/netoff.ts";
import {
  names,
  publisherName,
  titleStatement,
  withoutSaleNotes,
} from "../../../libs/book-products/page-text.ts";
import { surugayaBook, surugayaCodes, surugayaWork } from "../../../libs/book-products/surugaya.ts";
import { readAuthors, readStatement } from "./statement-reader.mjs";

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

void test("a mark a store writes in place of a name is neither a person nor a publisher", () => {
  const listed = names(["-", "．", " ", {}, { name: "夏目漱石　(著)" }, "F.E.A.R."]);
  assert.deepEqual(readAuthors(listed.map((name) => credit(name))), ["夏目漱石", "F.E.A.R."]);
  assert.equal(publisherName(["―", { name: "集英社" }]), "集英社");
  assert.equal(publisherName("-"), undefined);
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

void test("every row 駿河屋 repeats for one role names a person, after those its heading names", () => {
  const rows = [
    ["監", ["今泉忠明"]],
    ["画", ["久瀬まつり"]],
    ["画", ["ｅｇｏやん", "島人"]],
    ["著", ["島人"]],
    ["原作", ["原作：りぃん"]],
    ["監", ["りぃん"]],
  ];
  for (const [heading, authors] of [
    [
      "冬の国",
      ["今泉忠明 (監修)", "久瀬まつり (画)", "egoやん (画)", "島人 (画)", "りぃん (原作・監修)"],
    ],
    [
      "冬の国 / りぃん / egoやん / かりん堂",
      ["りぃん (原作・監修)", "egoやん (画)", "今泉忠明 (監修)", "久瀬まつり (画)", "島人 (画)"],
    ],
  ]) {
    assert.deepEqual(readAuthors(surugayaWork(heading, rows, "かりん堂").credits), authors);
  }
});

void test("駿河屋's own notes leave the title, but words the details do not repeat stay", () => {
  for (const [heading, author, publisher, title, label] of [
    ["<<日本文学>> 吾輩は猫である 上 / 夏目漱石", "夏目漱石", "集英社", "吾輩は猫である 上"],
    ["【オリジナル】 ルールブック＆シナリオ 冬の国 / かりん堂", "猫又", "かりん堂", "冬の国"],
    ["<<TRPG>> 卓の記録 / 猫又 / 猫又＆潮屋Ｇ", "猫又", "猫又＆潮屋G", "卓の記録"],
    ["光 / 影", "夏目漱石", "集英社", "光 / 影"],
    ["夏目漱石", "夏目漱石", undefined, "夏目漱石"],
    // The other marks ahead of a name, which a title may hold as well.
    ["<<電気工学>> TCP/IP入門☆夏目漱石", "夏目漱石", "集英社", "TCP/IP入門"],
    ["ネットワーク / 猫又/第二I/O編集部", "第二I/O編集部", "猫又", "ネットワーク"],
    ["卓の☆猫又 / 猫又", "夏目漱石", "猫又", "卓の☆猫又"],
    ["卓の記録 / 猫又 / 猫又", "猫又", "猫又", "卓の記録"],
    ["☆猫又", "猫又", undefined, "☆猫又"],
    // Notes on the copy, ahead of the title and behind the names.
    ["<<化学>> 冬の国 / 夏目漱石 / 集英社（ランクB）", "夏目漱石", "集英社", "冬の国"],
    ["<<教育>> ランクB)付録付)冬の国", "夏目漱石", "集英社", "冬の国"],
    ["☆ランクB未完)冬の国 1～8巻セット / 夏目漱石", "夏目漱石", "集英社", "冬の国 1～8巻セット"],
    ["状態不備)冬の国(状態：状態難(詳細は備考をご覧ください))", "猫又", "集英社", "冬の国"],
    // A volume or a version tells the book from others, and only an edition is its label.
    ["ランクB)５）冬の国 / 夏目漱石", "夏目漱石", "集英社", "冬の国 (5)"],
    ["特典欠)限定6)冬の国 特装版", "夏目漱石", "集英社", "冬の国 (6)", "特装版"],
    ["限定１２）冬の国 特装版（１２）", "夏目漱石", "集英社", "冬の国 特装版（１２）"],
    ["付録付)改訂版)冬の国", "夏目漱石", "集英社", "冬の国", "改訂版"],
    ["駿河屋限定版）冬の国(5)", "夏目漱石", "集英社", "(駿河屋限定版)冬の国(5)"],
    ["パンフ)冬の国（完）", "夏目漱石", "集英社", "パンフ)冬の国（完）"],
    // Brackets of the title's own.
    ["月の暦（月の満ち欠け） / 夏目漱石", "夏目漱石", "集英社", "月の暦（月の満ち欠け）"],
    ["熱力学（状態方程式） / 夏目漱石", "夏目漱石", "集英社", "熱力学（状態方程式）"],
  ]) {
    const work = surugayaWork(heading, [["著", [author]]], publisher);
    assert.deepEqual(readStatement(titleStatement(work.title)), {
      title,
      ...(label && { label }),
    });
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

void test("BOOK☆WALKER's closing brackets hold the role, whatever the name ends with", () => {
  for (const [text, author] of [
    ["川原礫(原作)", "川原礫 (原作)"],
    ["春園ショウ(イラスト・漫画)", "春園ショウ (イラスト・漫画)"],
    ["磁石(口絵・本文イラスト)", "磁石 (イラスト)"],
    ["みっつばー(その他)", "みっつばー"],
    ["abec(キャラクターデザイン)", "abec"],
    ["佐々木 文(グラフィックス)", "佐々木 文 (著)"],
    ["編集部", "編集部"],
  ]) {
    assert.deepEqual(readAuthors([bookwalkerCredit(text)]), [author]);
  }
});

void test("a list that turns names around and shares a role names each person as the book does", () => {
  for (const [entries, authors] of [
    [
      [
        "ボズウェル，ダスティン〈Ｂｏｓｗｅｌｌ，Ｄｕｓｔｉｎ〉",
        "フォシェ，トレバー【編】〈Ｆｏｕｃｈｅｒ〉",
        "角 征典【訳】",
      ],
      ["ダスティン・ボズウェル (編)", "トレバー・フォシェ (編)", "角 征典 (訳)"],
    ],
    [["マーチン，ロバート・Ｃ．【著】"], ["ロバート・C・マーチン"]],
    [["ローリング，Ｊ．Ｋ．【作】"], ["J.K.ローリング (作)"]],
    [
      ["Martin, Robert", "Pree，Wolfgang"],
      ["Robert Martin", "Wolfgang Pree"],
    ],
    [
      ["じゅげむ編集部【編】", "畔上能力"],
      ["じゅげむ編集部 (編)", "畔上能力"],
    ],
    [
      ["五味太郎【絵と文】", "岡和田 晃【監修、翻訳】"],
      ["五味太郎 (絵・文)", "岡和田 晃 (監修・訳)"],
    ],
  ]) {
    assert.deepEqual(readAuthors(listedCredits(entries)), authors);
  }
});

void test("紀伊國屋書店's page title keeps a name whole whose sides the store links apart", () => {
  const shop = " - 紀伊國屋書店ウェブストア｜オンライン書店｜本、雑誌の通販、電子書籍ストア";
  for (const [links, title, authors] of [
    [["Ｉ", "Ｏ編集部"], "クセになる電子工作 / Ｉ／Ｏ編集部", ["I/O編集部"]],
    [
      ["狂ｚｉｐ", "Ｈｙｐｅｒｇｒｙｐｈ", "Ｙｏｓｔａｒ"],
      "ア－クナイツ / 番外編 ３ / 狂ｚｉｐ/Ｈｙｐｅｒｇｒｙｐｈ／Ｙｏｓｔａｒ",
      ["狂zip", "Hypergryph", "Yostar"],
    ],
    [
      ["ｉｋｒａ", "「刀剣乱舞ONLINE」より(DMM GAMES", "NITRO PLUS)"],
      "刀剣野営　5 / ｉｋｒａ/「刀剣乱舞ONLINE」より(DMM GAMES/NITRO PLUS)",
      ["ikra", "「刀剣乱舞ONLINE」より(DMM GAMES/NITRO PLUS)"],
    ],
    [
      ["ポスト，ジェロルド・Ｍ．【著】", "佐藤 佐智子【訳】"],
      "指導者が倒れたとき / ポスト，ジェロルド・Ｍ．【著】/佐藤 佐智子【訳】",
      ["ジェロルド・M・ポスト", "佐藤 佐智子 (訳)"],
    ],
    // A title that says something else than the links says nothing of them.
    [["Gamma, Erich", "Helm, Richard"], "Design Patterns", ["Erich Gamma", "Richard Helm"]],
    [["海老根宏"], "光 / 影 / 海老根宏", ["海老根宏"]],
    [[], "光 / 影", []],
  ]) {
    assert.deepEqual(readAuthors(listedCredits(linkedPeople(links, title + shop))), authors);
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
