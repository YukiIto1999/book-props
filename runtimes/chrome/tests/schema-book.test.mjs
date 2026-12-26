import assert from "node:assert/strict";
import test from "node:test";
import { bookoff } from "../../../libs/book-products/bookoff.ts";
import { mainBook } from "../../../libs/book-products/schema-book.ts";
import { productOf } from "../../../libs/book-products/store.ts";
import { valuebooks } from "../../../libs/book-products/valuebooks.ts";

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
