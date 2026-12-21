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

void test("巻次と部編名は登録時に保存し、同じISBNでも書名を直したら引き継がない", async () => {
  const { catalog, notes } = scope();
  const details = { ...fetched, title: "設計入門 2 : 実践編", volume: "2", partTitle: "実践編" };
  const values = inputValues(details);
  const edited = draftProduct(details, { ...values, title: "設計入門 3" }, [], catalog);
  assert.equal(Object.hasOwn(edited, "volume"), false);
  assert.equal(Object.hasOwn(edited, "partTitle"), false);
  const selected = draftProduct(details, values, [], catalog);
  const outcome = await catalog.execute({ action: "purchase", product: selected, purchase: key() });
  assert.equal(outcome.kind, "saved");
  const [raw] = notes.values();
  const { book } = readBookNote(raw);
  assert.equal(book.title, details.title);
  assert.equal(book.volume, details.volume);
  assert.equal(book.partTitle, details.partTitle);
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

void test("同じ本の別の商品の番号は、本や版を名指す入力を一つでも直すと引き継がない", () => {
  const { catalog } = scope();
  const workReferences = [{ kind: "amazonAsin", value: "B0D1KINDLE" }];
  const workIsbns = ["4915512371"];
  const page = { ...fetched, identifiers: codes, workReferences, workIsbns };
  const values = inputValues(page);
  const kept = draftProduct(page, values, codes, catalog);
  assert.deepEqual(kept.workReferences, workReferences);
  assert.deepEqual(kept.workIsbns, workIsbns);
  // 出版社は版を名指さないので、直しても番号を保つ。前後の空白だけの違いも直したことにしない。
  for (const draft of [
    draftProduct(page, { ...values, publisher: "新潮社" }, codes, catalog),
    draftProduct(page, { ...values, title: ` ${values.title} ` }, codes, catalog),
  ])
    assert.deepEqual(draft.workIsbns, workIsbns);
  for (const draft of [
    draftProduct(page, { ...values, title: `${values.title} 上` }, codes, catalog),
    draftProduct(page, { ...values, authors: "別の 著者" }, codes, catalog),
    draftProduct(page, { ...values, label: "第3版" }, codes, catalog),
    // 同じ本のISBN-10に書き換えても、取得元の商品を名指したままとはしない。
    draftProduct(page, { ...values, isbns: "0-306-40615-2" }, codes, catalog),
    draftProduct(page, values, [codes[1]], catalog),
    draftProduct(page, values, [...codes, { kind: "ean", value: "4580281270560" }], catalog),
  ]) {
    assert.equal(Object.hasOwn(draft, "workReferences"), false);
    assert.equal(Object.hasOwn(draft, "workIsbns"), false);
  }
  // 書き換えた入力でも取得元の版を名指したままなら、表紙などは引き継ぐ。
  assert.equal(draftProduct(page, values, [codes[1]], catalog).cover, fetched.cover);
});

void test("商品ページの識別子を残して購入すると、新しい版にISBNと別に記録する", async () => {
  const notes = await purchase(undefined, {}, codes);
  const [raw] = notes.values();
  const [edition] = readBookNote(raw).book.editions;
  assert.deepEqual(edition.isbns, first.isbns);
  assert.deepEqual(edition.identifiers, codes);
});
