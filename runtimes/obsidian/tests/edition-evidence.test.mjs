import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { readNdlItems } from "../src/adapters/ndl-records.ts";
import { draftProduct, inputValues } from "../src/views/registration-draft.ts";
import { scope } from "./catalog-fixture.mjs";
import { notes } from "./core.mjs";

const bookId = "4fa20a45-80a4-4c8c-b74c-c3e307076da5";
const editionId = "44c09e2e-4f07-4bed-9a59-300146205362";
const asin = { kind: "amazonAsin", value: "B0D1KINDLE" };
const paper = { kind: "ean", value: "9784915512377" };
const other = { kind: "amazonAsin", value: "B0D1PAPER1" };
const body = "\n## メモ\n電子版で読む。\n";
const note = `---
book-title: 混沌ロマンス
book-wanted: false
book-props:
  schema: 1
  book-id: ${bookId}
  editions:
    - id: ${editionId}
      isbns: []
      identifiers: [ { "kind": "amazonAsin", "value": "B0D1KINDLE" } ]
      work-references: [ { "kind": "ean", "value": "9784915512377" } ] # 紙の本
      publisher: 自費出版
      issuers: ["自費出版", "取次 (発売)"]
      published-month: 2020-05
      owned: true
  applied-purchases: []
---
${body}`;
const unreadable = { name: "BookNoteError", code: "unreadable" };
const edition = () => notes.read(note).book.editions[0];

void test("同じ本の別の商品の番号、出版者の表示、出版年月は、版の番号と出版日とは別に読み書きする", () => {
  const read = edition();
  assert.deepEqual(read.identifiers, [asin]);
  assert.deepEqual(read.isbns, []);
  assert.deepEqual(read.workReferences, [paper]);
  assert.deepEqual(read.issuers, ["自費出版", "取次 (発売)"]);
  assert.equal(read.publishedMonth, "2020-05");
  assert.equal(Object.hasOwn(read, "publishedOn"), false);

  const raw = notes.create({
    id: bookId,
    title: "混沌ロマンス",
    authors: [],
    wanted: false,
    editions: [{ ...read, issuers: [], workReferences: [] }],
    appliedPurchases: [],
  });
  const { issuers: _issuers, workReferences: _references, ...rest } = read;
  assert.deepEqual(notes.read(raw).book.editions[0], rest);
  assert.doesNotMatch(raw, /work-references|issuers/);
  const full = notes.create({ ...notes.read(note).book, editions: [read] });
  assert.deepEqual(notes.read(full).book.editions[0], read);
});

void test("同じ本の別の商品の番号の不正な値は、版の識別子と同じく読めない本ページにする", () => {
  const line = '[ { "kind": "ean", "value": "9784915512377" } ]';
  for (const broken of [
    '[ { "kind": "ean", "value": "123" } ]',
    '[ { "kind": "jan", "value": "9784915512377" } ]',
    '[ "9784915512377" ]',
  ]) {
    assert.throws(() => notes.read(note.replace(line, broken)), unreadable, broken);
  }
  for (const empty of ["[]", ""]) {
    const [blank] = notes.read(note.replace(line, empty)).book.editions;
    assert.equal(Object.hasOwn(blank, "workReferences"), false, empty);
  }
});

void test("雑誌コードと旧図書コードは、版の識別子には書けても、同じ本の別の商品の番号には書けない", () => {
  const line = '[ { "kind": "ean", "value": "9784915512377" } ]';
  const codes = [
    '{ "kind": "magazine", "value": "12345" }',
    '{ "kind": "legacyBook", "value": "0095-200412-3104" }',
  ];
  for (const code of codes) {
    assert.throws(() => notes.read(note.replace(line, `[ ${code} ]`)), unreadable, code);
    assert.throws(
      () =>
        notes.read(note.replace(line, `[ { "kind": "ean", "value": "9784915512377" }, ${code} ]`)),
      unreadable,
      code,
    );
    const own = note.replace('[ { "kind": "amazonAsin", "value": "B0D1KINDLE" } ]', `[ ${code} ]`);
    assert.deepEqual(notes.read(own).book.editions[0].workReferences, [paper], code);
  }
});

void test("購入の書き込みは同じ本の別の商品の番号を渡された一覧に置き換え、なければ取り除く", () => {
  const read = edition();
  assert.equal(notes.writeUpdate(note, { wanted: false, edition: read }), note);

  const replaced = notes.writeUpdate(note, {
    wanted: false,
    edition: { ...read, workReferences: [paper, other] },
  });
  assert.deepEqual(notes.read(replaced).book.editions[0].workReferences, [paper, other]);
  assert.ok(replaced.includes("# 紙の本") && replaced.endsWith(body));

  const { workReferences: _references, ...without } = read;
  const cleared = notes.writeUpdate(note, { wanted: false, edition: without });
  const after = notes.read(cleared).book.editions[0];
  assert.equal(Object.hasOwn(after, "workReferences"), false);
  assert.deepEqual({ ...after, workReferences: read.workReferences }, read);
  assert.ok(cleared.endsWith(body));
});

void test("購入の書き込みは出版者の表示と出版年月を、空のときだけ補い、書いてある値は変えない", () => {
  const read = edition();
  const kept = notes.writeUpdate(note, {
    wanted: false,
    edition: { ...read, issuers: ["別の社"], publishedMonth: "2021-01" },
  });
  assert.equal(kept, note);

  const bare = note
    .replace('      issuers: ["自費出版", "取次 (発売)"]\n', "")
    .replace("      published-month: 2020-05\n", "");
  const filled = notes.writeUpdate(bare, { wanted: false, edition: read });
  const saved = notes.read(filled).book.editions[0];
  assert.deepEqual(saved.issuers, read.issuers);
  assert.equal(saved.publishedMonth, "2020-05");
});

void test("版の編集で出版者の表示と出版年月を外せ、本文と他の項目は変えない", () => {
  const read = edition();
  const edited = notes.editEdition(note, {
    ...read,
    issuers: undefined,
    publishedMonth: undefined,
  });
  const saved = notes.read(edited).book.editions[0];
  assert.equal(saved.issuers, undefined);
  assert.equal(saved.publishedMonth, undefined);
  assert.deepEqual(saved.workReferences, [paper]);
  assert.ok(edited.endsWith(body));
});

void test("版を移すと、同じ本の別の商品の番号、出版者の表示、出版年月も控えと移動先に引き継ぐ", () => {
  const captured = notes.captureEdition(note, editionId);
  assert.ok(captured);
  assert.deepEqual(notes.readEditionBackup(captured.signature).edition, edition());
  const destination = notes.create({
    id: "037516ec-8d03-4db4-a13b-1062fbaad566",
    title: "移動先",
    authors: [],
    wanted: false,
    editions: [],
    appliedPurchases: [],
  });
  const moved = notes.insertTransferredEdition(destination, captured);
  assert.deepEqual(notes.read(moved).book.editions[0], edition());
});

void test("NDLの発行が年と月だけなら出版年月として読み、日まであるか月が正しくなければ読まない", () => {
  const xml = readFileSync(
    new URL("./fixtures/ndl/isbn-9784062880046.xml", import.meta.url),
    "utf8",
  );
  const month = (issued) =>
    readNdlItems(
      xml.replace(
        "<dcterms:issued>2009.7</dcterms:issued>",
        `<dcterms:issued>${issued}</dcterms:issued>`,
      ),
    )[0].record.publishedMonth;
  assert.equal(month("2009.7"), "2009-07");
  assert.equal(month("2009-11"), "2009-11");
  for (const issued of ["2009.7.15", "2009", "2009.13", "2009.0", "c2009.7"])
    assert.equal(month(issued), undefined, issued);
});

void test("登録画面で出版社を直すと、取得した書誌の出版者の表示を引き継がない", () => {
  const { catalog } = scope();
  const fetched = {
    title: "Clean Coder",
    authors: ["Robert C Martin"],
    isbns: ["9784048930642"],
    publisher: "ドワンゴ",
    issuers: ["ドワンゴ", "KADOKAWA (発売)"],
    publishedMonth: "2018-07",
  };
  const values = inputValues(fetched, catalog);
  const kept = draftProduct(fetched, values, [], catalog);
  assert.deepEqual(kept.issuers, fetched.issuers);
  assert.equal(kept.publishedMonth, "2018-07");
  const edited = draftProduct(fetched, { ...values, publisher: "KADOKAWA" }, [], catalog);
  assert.equal(Object.hasOwn(edited, "issuers"), false);
  assert.equal(edited.publishedMonth, "2018-07");
});
