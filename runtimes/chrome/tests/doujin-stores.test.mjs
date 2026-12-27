import assert from "node:assert/strict";
import test from "node:test";
import { boothBook, boothTitle, shopName } from "../../../libs/book-products/booth.ts";
import { splitEdition } from "../../../libs/book-products/kinokuniya.ts";
import {
  surugayaBook,
  surugayaCodes,
  surugayaTitle,
} from "../../../libs/book-products/surugaya.ts";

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

void test("紀伊國屋書店's closing edition is an edition, unlike any other closing note", () => {
  assert.deepEqual(splitEdition("吾輩は猫である （改版）"), ["吾輩は猫である", "改版"]);
  assert.deepEqual(splitEdition("C Programming Language （2ND）"), [
    "C Programming Language",
    "2ND",
  ]);
  assert.deepEqual(splitEdition("短編集 （上）"), ["短編集 （上）"]);
});
