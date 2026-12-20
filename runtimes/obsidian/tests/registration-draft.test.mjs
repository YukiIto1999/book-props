import assert from "node:assert/strict";
import test from "node:test";
import { draftProduct, inputValues } from "../src/views/registration-draft.ts";
import { first, key, original, product, row, scope } from "./catalog-fixture.mjs";
import { notes as noteFormat } from "./core.mjs";

const readBookNote = (raw) => noteFormat.read(raw);

// 書誌検索や商品ページから選んだ書誌。表紙と出版日は登録画面の入力欄に出ない。
const fetched = {
  title: product.title,
  authors: product.authors,
  isbns: first.isbns,
  publisher: "技術評論社",
  publishedOn: "2024-12-25",
  cover: "https://example.com/cover.jpg",
};

async function purchase(initial, values, identifiers = []) {
  const space = scope(initial);
  const draft = draftProduct(
    fetched,
    { ...inputValues(fetched), ...values },
    identifiers,
    space.catalog,
  );
  const saved = await space.catalog.execute({
    action: "purchase",
    product: draft,
    purchase: key(),
  });
  assert.equal(saved.kind, "saved");
  return space.notes;
}

void test("書誌を選んだ後に入力を別の本へ書き換えると、元の書誌の表紙と出版日を保存しない", async () => {
  const notes = await purchase(undefined, {
    title: "The C Programming Language",
    authors: "Brian W. Kernighan、Dennis M. Ritchie",
    isbns: "9780131103627",
    label: "",
    publisher: "Prentice Hall",
  });
  const [raw] = notes.values();
  const [edition] = readBookNote(raw).book.editions;
  assert.deepEqual(edition.isbns, ["9780131103627"]);
  assert.equal(edition.publisher, "Prentice Hall");
  assert.equal(edition.publishedOn, undefined);
  assert.equal(edition.cover, undefined);
});

void test("同じISBNのまま出版社を直すと、元の書誌の出版日と表紙も既存の版の空欄を補う", async () => {
  const notes = await purchase(original, { publisher: "新潮社" });
  const [edition] = readBookNote(notes.get(row)).book.editions;
  assert.equal(edition.publisher, "新潮社");
  assert.equal(edition.publishedOn, fetched.publishedOn);
  assert.equal(edition.cover, fetched.cover);
});

void test("書誌の由来は、ISBNなら同じ本のISBN-10でも保ち、ISBNのない書誌は書名と著者が元のままの間だけ保つ", () => {
  const { catalog } = scope();
  const values = inputValues(fetched);
  assert.equal(
    draftProduct(fetched, { ...values, isbns: "0-306-40615-2" }, [], catalog).cover,
    fetched.cover,
  );
  assert.equal(draftProduct(fetched, { ...values, isbns: "" }, [], catalog).cover, undefined);
  const unnumbered = { ...fetched, isbns: [] };
  const named = inputValues(unnumbered);
  assert.equal(
    draftProduct(unnumbered, { ...named, publisher: "新潮社" }, [], catalog).publishedOn,
    fetched.publishedOn,
  );
  assert.equal(
    draftProduct(unnumbered, { ...named, title: "別の本" }, [], catalog).publishedOn,
    undefined,
  );
  assert.equal(
    draftProduct(unnumbered, { ...named, authors: "別の 著者" }, [], catalog).cover,
    undefined,
  );
  assert.equal(
    draftProduct(unnumbered, { ...named, label: "第3版" }, [], catalog).publishedOn,
    undefined,
  );
});

// 商品ページから選んだ書誌のISBN以外の識別子。登録画面では入力欄に並び、直した値だけを保存する。
const codes = [
  { kind: "ean", value: "4910123450124" },
  { kind: "amazonAsin", value: "B00EXAMPLE" },
];

void test("ISBN以外の識別子は入力欄の値だけを使い、消した識別子を取得元の書誌から戻さない", () => {
  const { catalog } = scope();
  const page = { ...fetched, identifiers: codes };
  const values = inputValues(page);
  assert.deepEqual(draftProduct(page, values, codes, catalog).identifiers, codes);
  assert.deepEqual(draftProduct(page, values, [codes[1]], catalog).identifiers, [codes[1]]);
  const cleared = draftProduct(page, values, [], catalog);
  assert.equal(Object.hasOwn(cleared, "identifiers"), false);
  assert.equal(cleared.cover, fetched.cover);
  const elsewhere = draftProduct(page, { ...values, isbns: "9780131103627" }, codes, catalog);
  assert.deepEqual(elsewhere.identifiers, codes);
  assert.equal(elsewhere.cover, undefined);
});

void test("商品ページの識別子を残して購入すると、新しい版にISBNと別に記録する", async () => {
  const notes = await purchase(undefined, {}, codes);
  const [raw] = notes.values();
  const [edition] = readBookNote(raw).book.editions;
  assert.deepEqual(edition.isbns, first.isbns);
  assert.deepEqual(edition.identifiers, codes);
});
