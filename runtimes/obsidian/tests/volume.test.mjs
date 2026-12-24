import assert from "node:assert/strict";
import test from "node:test";
import { Catalog } from "../src/catalog/catalog.ts";
import { key, library, scope } from "./catalog-fixture.mjs";
import { readFileSync } from "node:fs";
import { chooseRecord } from "../src/adapters/bibliography-sources.ts";
import { readNdlItems } from "../src/adapters/ndl-records.ts";
import { core, notes as noteFormat } from "./core.mjs";
const readable = "9784873115658";
function onlyBook(notes) {
  assert.equal(notes.size, 1);
  const [[path, raw]] = notes;
  return { path, raw, book: noteFormat.read(raw).book };
}
const volumeProduct = {
  title: "設計入門 第2巻",
  volume: "第2巻",
  authors: [],
  isbns: [readable],
};
const fixture = (name) =>
  readFileSync(new URL(`./fixtures/ndl/${name}.xml`, import.meta.url), "utf8");
const ndlTitle = "リーダブルコード : より良いコードを書くためのシンプルで実践的なテクニック";
void test("NDLの巻次と部編名は書名に残し、版表示や文庫番号とは区別する", async () => {
  const xml = fixture(`isbn-${readable}`).replace(
    "</dc:title>",
    "</dc:title><dcndl:volume>上</dcndl:volume><dcndl:volumeTitle>基礎編</dcndl:volumeTitle>",
  );
  const record = chooseRecord(readNdlItems(xml), readable, core);
  const { notes, catalog } = scope(undefined, undefined, library(new Map([[readable, record]])));
  await catalog.execute({
    action: "purchase",
    product: { title: ndlTitle, authors: [], isbns: [readable] },
    purchase: key(),
    lookup: true,
  });
  await catalog.bibliography.request();
  const { book } = onlyBook(notes);
  assert.equal(book.title, `${ndlTitle} (上) : 基礎編`);
  assert.equal(book.volume, "上");
  assert.equal(book.partTitle, "基礎編");
  const second = xml.replace(">上<", ">2<").replace("基礎編", "応用編");
  const secondRecord = readNdlItems(second)[0].record;
  assert.equal(secondRecord.title, readNdlItems(fixture(`isbn-${readable}`))[0].record.title);
  assert.equal(secondRecord.volume, "2");
  assert.equal(secondRecord.partTitle, "応用編");
  const described = core.describeRecord(JSON.stringify(secondRecord));
  assert.equal(described.title, `${ndlTitle} 2 : 応用編`);
  assert.equal(described.volume, "2");
  assert.equal(described.partTitle, "応用編");
});
const otherVolume = {
  title: "設計入門",
  volume: "第3巻",
  creators: [],
  publishers: [],
  series: [],
  ndc: [],
};

void test("登録後の照会で巻次が異なると、保存できたときだけ残した書名と図書館の書名を知らせる", async () => {
  const { files, notes } = scope();
  const lookup = library(new Map([[readable, otherVolume]]));
  const conflicts = [];
  const catalog = new Catalog(files, core, noteFormat, lookup, (item) => conflicts.push(item));
  const savePage = files.process;
  files.process = async (path, update) => {
    update(await files.read(path), path);
    throw new Error("書き込み失敗");
  };
  const outcome = await catalog.execute({
    action: "setWish",
    product: volumeProduct,
    lookup: true,
  });
  assert.equal(outcome.kind, "saved");
  await catalog.bibliography.request();
  assert.ok(onlyBook(notes).book.pendingLookup);
  assert.deepEqual(conflicts, []);

  files.process = savePage;
  await catalog.bibliography.request();
  const { path, book, raw } = onlyBook(notes);
  assert.equal(book.pendingLookup, undefined);
  assert.equal(book.title, volumeProduct.title);
  assert.equal(book.volume, volumeProduct.volume);
  assert.equal(book.editions[0].alternates, undefined);
  assert.doesNotMatch(raw, /第3巻/);
  assert.deepEqual(conflicts, [{ path, title: volumeProduct.title, incoming: "設計入門 第3巻" }]);
});

void test("別の巻の出版社は取り込まず、同じ巻の書誌で補う", async () => {
  const { catalog, notes, lookup } = scope();
  await catalog.execute({ action: "setWish", product: volumeProduct });
  const { path, raw } = onlyBook(notes);
  const review = () =>
    catalog.bibliography.propose({ library: true }, new AbortController().signal, () => {});
  lookup.answers.set(readable, otherVolume);
  const conflicts = [{ path, title: volumeProduct.title, incoming: "設計入門 第3巻" }];
  const unchanged = await review();
  assert.deepEqual(unchanged.titleConflicts, conflicts);
  assert.deepEqual(unchanged.proposals, []);
  assert.equal(onlyBook(notes).raw, raw);

  lookup.answers.set(readable, { ...otherVolume, publishers: ["設計社"] });
  const mixed = await review();
  assert.deepEqual(mixed.titleConflicts, conflicts);
  assert.deepEqual(mixed.proposals, []);
  assert.equal(onlyBook(notes).raw, raw);

  lookup.answers.set(readable, { ...otherVolume, volume: "2", publishers: ["設計社"] });
  const compatible = await review();
  assert.deepEqual(compatible.titleConflicts, []);
  assert.deepEqual(await catalog.bibliography.apply(compatible.proposals), {
    applied: 1,
    changed: 0,
    failed: 0,
  });
  const saved = onlyBook(notes);
  assert.equal(saved.book.title, volumeProduct.title);
  assert.equal(saved.book.volume, volumeProduct.volume);
  assert.equal(saved.book.editions[0].publisher, "設計社");
  assert.equal(saved.book.editions[0].alternates, undefined);
  assert.doesNotMatch(saved.raw, /第3巻/);
});

void test("書名が同じでも巻次と部編名だけを補い、次の照会では変更も不一致も報告しない", async () => {
  const title = "設計入門 2 : 応用編";
  const { catalog, lookup, notes } = scope(
    noteFormat.create({
      id: "4b6e4d5e-8a43-4c1b-9d0e-1f2a3b4c5d6e",
      title,
      authors: [],
      wanted: false,
      editions: [{ id: "5b6e4d5e-8a43-4c1b-9d0e-1f2a3b4c5d6e", owned: true, isbns: [readable] }],
      appliedPurchases: [],
    }),
  );
  lookup.answers.set(readable, { ...otherVolume, volume: "2", partTitle: "応用編" });
  const review = () =>
    catalog.bibliography.propose({ library: true }, new AbortController().signal, () => {});
  const { proposals } = await review();
  assert.equal(proposals[0].revision.title, undefined);
  await catalog.bibliography.apply(proposals);
  const { book } = onlyBook(notes);
  assert.equal(book.title, title);
  assert.equal(book.volume, "2");
  assert.equal(book.partTitle, "応用編");
  const unchanged = await review();
  assert.deepEqual(unchanged.proposals, []);
  assert.deepEqual(unchanged.titleConflicts, []);
});

const body = "\n## 読書メモ\n";
const note =
  noteFormat.create({
    id: "4fa20a45-80a4-4c8c-b74c-c3e307076da5",
    title: "設計入門",
    authors: [],
    wanted: false,
    editions: [{ id: "44c09e2e-4f07-4bed-9a59-300146205362", owned: true, isbns: [readable] }],
    appliedPurchases: [],
  }) + body;
void test("巻次と部編名を個別に保存し、書誌の衝突通知は残さない", () => {
  const revision = {
    title: "読みやすい設計入門 02 : 実践編",
    volume: "02",
    partTitle: "実践編",
    editions: [],
    endsLookups: false,
  };
  const saved = noteFormat.reviseBibliography(note, revision);
  const { book } = noteFormat.read(saved);
  assert.equal(book.title, revision.title);
  assert.equal(book.volume, "02");
  assert.equal(book.partTitle, "実践編");
  assert.equal(saved.endsWith(body), true);
  assert.equal(
    noteFormat.reviseBibliography(saved, {
      editions: [],
      endsLookups: false,
      titleConflict: "別の巻",
    }),
    saved,
  );
  const corrected = noteFormat.reviseBibliography(saved, {
    partTitle: "実践編 : 補遺",
    editions: [],
    endsLookups: false,
  });
  const restored = noteFormat.read(noteFormat.create(noteFormat.read(corrected).book)).book;
  assert.equal(restored.volume, "02");
  assert.equal(restored.partTitle, "実践編 : 補遺");
});

void test("手入力した数値の巻次を文字列で読み、空欄の部編名は未指定とする", () => {
  const { book } = noteFormat.read(
    note.replace("book-title:", "book-volume: 02\nbook-part-title:\nbook-title:"),
  );
  assert.equal(book.volume, "02");
  assert.equal(Object.hasOwn(book, "partTitle"), false);
});
