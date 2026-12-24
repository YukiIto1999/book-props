import assert from "node:assert/strict";
import test from "node:test";
import { carriedFields } from "../src/views/edition-fields.ts";
import { key, scope } from "./catalog-fixture.mjs";
import { notes as noteFormat } from "./core.mjs";

void test("same-work numbers are kept apart from the edition's numbers, ISBNs as EANs", async () => {
  const { catalog, notes, lookup } = scope();
  const asin = { kind: "amazonAsin", value: "B0D1KINDLE" };
  const paper = { kind: "ean", value: "9784915512377" };
  const item = {
    title: "混沌ロマンス",
    identifiers: [asin],
    workReferences: [paper],
    workIsbns: ["4915512371"],
  };
  const operation = { action: "purchase", product: item, purchase: key(), lookup: true };
  assert.equal((await catalog.execute(operation)).kind, "saved");
  const [raw] = notes.values();
  const [edition] = noteFormat.read(raw).book.editions;
  assert.deepEqual(edition.isbns, []);
  assert.deepEqual(edition.identifiers, [asin]);
  // The ISBN-10 names the same paper book as the EAN, so the reference is kept once.
  assert.deepEqual(edition.workReferences, [paper]);
  assert.doesNotMatch(raw, /4915512371|workReferences|workIsbns/);
  assert.deepEqual(lookup.calls, []);
  // The only compatible edition has the same content. The reference is not a direct ISBN hit.
  const inspected = await catalog.execute({
    action: "inspect",
    product: { title: item.title, isbns: [paper.value] },
  });
  assert.equal(inspected.kind, "observed");
  assert.equal(inspected.outcome.bookId, noteFormat.read(raw).book.id);
  assert.equal(inspected.outcome.editionId, edition.id);
  assert.equal(inspected.outcome.ownership, "sameEdition");
  assert.deepEqual(inspected.outcome.reasons, ["workReference"]);
  assert.equal((await catalog.reconcile(operation)).kind, "replayed");
  // The same numbers named as this edition's, or another work's numbers, make another request.
  for (const changed of [
    { title: item.title, identifiers: [asin, paper], workIsbns: item.workIsbns },
    { ...item, workReferences: [{ kind: "amazonAsin", value: "B0D1PAPER1" }] },
    { ...item, workIsbns: ["4915512363"] },
    { title: item.title, identifiers: [asin] },
  ])
    assert.equal(
      (await catalog.reconcile({ ...operation, product: changed })).kind,
      "conflict",
      JSON.stringify(changed),
    );
});

void test("版の編集も購入と同じく、この版の番号になった別の商品の番号と、重なる番号を除いて保存する", async () => {
  const kindle = { kind: "amazonAsin", value: "B0D1KINDLE" };
  const ean = { kind: "ean", value: "9784915512377" };
  const asin = { kind: "amazonAsin", value: "4915512371" };
  const magazine = { kind: "magazine", value: "12345" };
  const legacy = { kind: "legacyBook", value: "0095-200412-3104" };
  // 本ページに別の商品の番号を書いた版を、版の編集画面と同じく直さない書誌をcarriedFieldsで
  // 引き継いで編集する。`typed` は、画面を経ずに渡す同じ本の別の商品の番号
  const manual = async (references, change, typed) => {
    const { catalog, notes } = scope();
    const item = { title: "混沌ロマンス", identifiers: [kindle] };
    const purchase = { action: "purchase", product: item, purchase: key(), lookup: true };
    assert.equal((await catalog.execute(purchase)).kind, "saved");
    const [[path, bought]] = notes.entries();
    const [purchased] = noteFormat.read(bought).book.editions;
    const edition = { ...purchased, workReferences: references };
    const raw = noteFormat.writeUpdate(bought, { wanted: false, edition });
    notes.set(path, raw);
    const { book } = noteFormat.read(raw);
    const [baseline] = book.editions;
    assert.deepEqual(baseline.workReferences, references);
    const edited = { ...baseline, ...change };
    const metadata = { publisher: edited.publisher, publishedOn: edited.publishedOn };
    const carried = carriedFields(baseline, { isbns: edited.isbns, metadata });
    const value = { ...edited, ...carried, ...(typed && { workReferences: typed }) };
    const outcome = await catalog.manage({
      action: "editEdition",
      bookId: book.id,
      baseline,
      value,
    });
    const after = notes.get(path);
    return { outcome, raw, after, edition: noteFormat.read(after).book.editions[0] };
  };
  // ISBN-13のEANとISBN-10のASINは、どちら向きでも同じ紙の本として除く
  const byIsbn = await manual([asin], { isbns: [ean.value] });
  assert.equal(byIsbn.outcome, "saved");
  assert.equal(Object.hasOwn(byIsbn.edition, "workReferences"), false);
  const byEan = await manual([asin], { identifiers: [kindle, ean] });
  assert.equal(byEan.outcome, "saved");
  assert.equal(Object.hasOwn(byEan.edition, "workReferences"), false);
  const byAsin = await manual([ean], { identifiers: [kindle, asin] });
  assert.equal(byAsin.outcome, "saved");
  assert.equal(Object.hasOwn(byAsin.edition, "workReferences"), false);
  // 編集で直さない別の商品の番号は、そのまま残る
  const kept = await manual([ean], { publisher: "手入力" });
  assert.equal(kept.outcome, "saved");
  assert.deepEqual(kept.edition.workReferences, [ean]);
  // 同じ紙の本を二度挙げる古い本ページも読め、編集すると先の一つだけを残す
  for (const [references, first] of [
    [[ean, asin], ean],
    [[asin, ean], asin],
  ]) {
    const redundant = await manual(references, { publisher: "手入力" });
    assert.equal(redundant.outcome, "saved");
    assert.deepEqual(redundant.edition.workReferences, [first]);
  }
  // 版を名指さない番号は別の商品の番号にできず、本ページを変えない
  for (const code of [magazine, legacy]) {
    const refused = await manual([ean], {}, [ean, code]);
    assert.equal(refused.outcome, "conflict", code.kind);
    assert.equal(refused.after, refused.raw, code.kind);
  }
});

void test("雑誌コードと旧図書コードを別の商品の番号に挙げた購入は、何も書かずに入力を求める", async () => {
  const { catalog, notes } = scope();
  const kindle = { kind: "amazonAsin", value: "B0D1KINDLE" };
  for (const code of [
    { kind: "magazine", value: "12345" },
    { kind: "legacyBook", value: "0095-200412-3104" },
  ]) {
    const item = { title: "混沌ロマンス", identifiers: [kindle], workReferences: [code] };
    const purchase = { action: "purchase", product: item, purchase: key(), lookup: true };
    const asked = await catalog.execute(purchase);
    assert.equal(asked.kind, "needsInput", code.kind);
    assert.deepEqual(asked.outcome.decision, {
      kind: "invalidIdentifier",
      identifierKind: code.kind,
      input: code.value,
    });
    assert.equal(notes.size, 0, code.kind);
  }
});
