import assert from "node:assert/strict";
import test from "node:test";
import { bookoff, bookoffCredits } from "../../../libs/book-products/bookoff.ts";
import { mainBook } from "../../../libs/book-products/schema-book.ts";
import { productOf } from "../../../libs/book-products/store.ts";
import { valuebooks, valuebooksCredits } from "../../../libs/book-products/valuebooks.ts";
import { readAuthors } from "./statement-reader.mjs";

const page = "https://shopping.bookoff.co.jp/used/123?source=list";
const other = { "@type": "Book", name: "関連本", url: "/used/456" };
const book = { "@type": ["Book", "Product"], name: "本編", isbn: "9784101010014" };

function select(url, entries, canonical) {
  const link = new URL(url);
  const store = [bookoff, valuebooks].find((site) => productOf(site, link));
  return mainBook(
    store,
    link,
    productOf(store, link),
    entries.map((entry) => ({ textContent: JSON.stringify(entry) })),
    canonical,
  );
}

void test("an earlier recommendation and a foreign canonical cannot redirect a purchase", () => {
  const shown = { ...book, url: "https://shopping.bookoff.co.jp/used/123/" };
  assert.deepEqual(select(page, [other, shown], other.url), shown);
  assert.equal(select(page, [other], other.url), undefined);
  assert.equal(select(page, [{ ...book, url: "https://example.org/used/123" }]), undefined);
});

void test("ValueBooks uses the product number, not slug, script or array order", () => {
  const url = "https://www.valuebooks.jp/title/bp/VS123/?source=list";
  const shown = { ...book, url: "/bp/VS123" };
  const related = { ...other, url: "/title/bp/VS1234" };
  assert.deepEqual(select(url, [[related, shown]], "/bp/VS123"), shown);
  assert.equal(select(url, [related]), undefined);
});

void test("only a page's mainEntity can disambiguate two books sharing its URL", () => {
  const url = "https://shopping.bookoff.co.jp/used/123";
  const shown = { ...book, "@id": `${url}#item`, url };
  const related = { ...other, "@id": "#recommendation", url };
  const graph = { "@graph": [related, shown] };
  const owner = { "@type": "ItemPage", url, mainEntity: { "@id": "#item" } };
  assert.deepEqual(select(page, [graph, owner], url), shown);
  assert.equal(select(page, [graph]), undefined);
  assert.equal(select(page, [graph, { ...owner, url: other.url }]), undefined);
  assert.equal(select(page, [graph, { ...owner, mainEntity: "#absent" }]), undefined);
});

void test("a page URL may be in an ID or an inverse mainEntityOfPage link", () => {
  const identified = { ...book, "@id": "/used/123#book" };
  const primary = { ...book, mainEntityOfPage: { "@id": "/used/123#webpage" } };
  assert.deepEqual(select(page, [identified, other]), identified);
  assert.deepEqual(select(page, [primary, { ...other, url: "/used/123" }]), primary);
  assert.equal(select(page, [{ ...book, "@id": other.url }]), undefined);
  const foreign = { ...book, "@id": "https://www.valuebooks.jp/bp/VS123" };
  assert.equal(
    select(page, [{ "@type": "WebPage", mainEntity: foreign["@id"] }, foreign]),
    undefined,
  );
  assert.equal(select(page, [{ ...book, "@id": "#recommendation" }]), undefined);
  const pageDeclaringAnotherProduct = { "@type": "WebPage", mainEntity: { "@id": other.url } };
  assert.equal(
    select(page, [pageDeclaringAnotherProduct, { ...book, "@id": other.url }]),
    undefined,
  );
});

void test("a missing, ambiguous or non-book main product never promotes a recommendation", () => {
  const related = { "@type": "Book", name: "関連本" };
  assert.equal(select(page, [[related, book]]), undefined);
  assert.equal(select(page, [{ "@type": "ItemList", itemListElement: [related] }]), undefined);
  assert.equal(select(page, [related, { "@type": "Product", name: "DVD" }]), undefined);
  assert.equal(select(page, [related, { "@type": "WebPage", mainEntity: "#dvd" }]), undefined);
  assert.equal(select(page, [{ "@type": "WebPage", mainEntity: other }]), undefined);
});

void test("an inline main book and BOOKOFF's unlinked workExample each stand on their own", () => {
  const product = { "@type": "Product", name: "本編", workExample: [{ "@type": "Book" }] };
  assert.deepEqual(select(page, [{ "@type": "WebPage", mainEntity: book }, other]), book);
  assert.deepEqual(select(page, [product]), product);
  assert.deepEqual(select(page, [book]), book);
});

void test("バリューブックス's one text for all of a book's people names each with the role", () => {
  for (const [text, authors] of [
    ["マイク・ジュリアン 著,松浦隼人 訳", ["マイク・ジュリアン", "松浦隼人 (訳)"]],
    ["中川李枝子 さく,山脇百合子（絵本作家） え", ["中川李枝子 (作)", "山脇百合子 (絵)"]],
    ["アルノー・ロレ 〔著〕,クイープ 訳／監修", ["アルノー・ロレ", "クイープ (訳・監修)"]],
    ["ジーン・ウェブスター，岩本 正恵（翻訳）", ["ジーン・ウェブスター", "岩本 正恵 (訳)"]],
    // The note that tells the person from others of the same name is no part of the name.
    ["上野誠（文学） 著", ["上野誠"]],
    // A word that is no role is a part of the name.
    ["茨木のり子,CANACANA family", ["茨木のり子", "CANACANA family"]],
    ["水原 文", ["水原 文"]],
    ["谷川俊太郎 文,和田誠 絵", ["谷川俊太郎 (文)", "和田誠 (絵)"]],
    ["著:山田太郎, 翻訳:島田浩二", ["山田太郎", "島田浩二 (訳)"]],
    // The label is the role, so the name keeps the word that would be one after it.
    ["著:佐々木 文,協力者:佐藤一郎", ["佐々木 文 (著)", "佐藤一郎 (協力)"]],
    [
      "著:レイチェル カーソン,原著:Carson,Rachel,翻訳:簗一, 青樹",
      ["レイチェル カーソン", "Rachel Carson (原著)", "青樹 簗一 (訳)"],
    ],
    [
      "著:マーチン,Jr.,ビル,イラスト:カール,エリック,原著:O’Reilly,Charles A.,3",
      ["ビル・マーチン Jr.", "エリック・カール (イラスト)", "Charles A. O’Reilly 3 (原著)"],
    ],
    ["Unknown:喜一郎, 長谷川,出演:七海ひろき", ["長谷川 喜一郎", "七海ひろき"]],
  ]) {
    assert.deepEqual(readAuthors(valuebooksCredits(text)), authors);
  }
});

void test("BOOKOFF notes a role once for the people it closes, or for each person alone", () => {
  for (const [people, authors] of [
    [
      [
        ["ダスティンボズウェル", ""],
        ["トレバーフォシェ", "【編】"],
        ["角征典", "【訳】"],
      ],
      ["ダスティンボズウェル (編)", "トレバーフォシェ (編)", "角征典 (訳)"],
    ],
    [
      [
        ["藤嶋マル", ""],
        ["柳田理科雄", "(著者)"],
        ["田中芳樹", "(原作)"],
      ],
      ["藤嶋マル", "柳田理科雄", "田中芳樹 (原作)"],
    ],
  ]) {
    assert.deepEqual(readAuthors(bookoffCredits(people)), authors);
  }
});

void test("BOOKOFF's page names the people with their roles, and its JSON-LD when it links none", () => {
  const url = new URL(page);
  const author = [{ name: "ダスティンボズウェル" }, { name: "角征典" }];
  const script = { textContent: JSON.stringify({ ...book, url: url.href, author }) };
  const link = (textContent, note) => ({
    textContent,
    nextElementSibling: { textContent: note, matches: (selector) => selector === "span" },
  });
  const authors = (links) => {
    const parts = {
      'script[type="application/ld+json"]': [script],
      ".productInformation__author a": links,
    };
    const doc = {
      querySelector: () => null,
      querySelectorAll: (selector) => parts[selector] ?? [],
    };
    return readAuthors(bookoff.extract(doc, url, productOf(bookoff, url)).credits);
  };
  assert.deepEqual(authors([link("ダスティンボズウェル", "【著】, "), link("角征典", "【訳】")]), [
    "ダスティンボズウェル",
    "角征典 (訳)",
  ]);
  assert.deepEqual(authors([]), ["ダスティンボズウェル", "角征典"]);
});
