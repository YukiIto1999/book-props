import assert from "node:assert/strict";
import test from "node:test";
import { notes } from "./core.mjs";

const bookId = "4fa20a45-80a4-4c8c-b74c-c3e307076da5";
const paperEdition = "44c09e2e-4f07-4bed-9a59-300146205362";
const magazineEdition = "13b6227d-1526-4116-b1f4-7657a44660de";
const ean = { kind: "ean", value: "4901234567894" };
const asin = { kind: "amazonAsin", value: "B0ABCDEFGH" };
const magazine = { kind: "magazine", value: "01234" };
const body = "\n## メモ\n付録の型紙を使う。\n";
const migrated = '[ { "kind": "ean", "value": "4901234567894" } ]';
const note = `---
book-title: 手芸の本
book-wanted: false
book-props:
  schema: 1
  book-id: ${bookId}
  editions:
    - id: ${paperEdition}
      isbns: ["9784000000017"]
      identifiers: ${migrated} # 移行した値
      owned: true
    - id: ${magazineEdition}
      isbns: []
      owned: false
  applied-purchases: []
---
${body}`;
const unreadable = { name: "BookNoteError", code: "unreadable" };

void test("identifiers written in the migrated flow form are read as kind and value pairs", () => {
  const [paper, other] = notes.read(note).book.editions;
  assert.deepEqual(paper.identifiers, [ean]);
  assert.equal(Object.hasOwn(other, "identifiers"), false);
  const line = `      identifiers: ${migrated} # 移行した値`;
  for (const empty of ["      identifiers: []", "      identifiers:"]) {
    const [blank] = notes.read(note.replace(line, empty)).book.editions;
    assert.equal(Object.hasOwn(blank, "identifiers"), false);
  }
  const block = note.replace(
    line,
    '      identifiers:\n        - kind: ean\n          value: "4901234567894"\n        - kind: amazonAsin\n          value: B0ABCDEFGH',
  );
  assert.deepEqual(notes.read(block).book.editions[0].identifiers, [ean, asin]);
});

void test("an unknown kind, a value the core rejects or a non-text value makes the note unreadable", () => {
  const broken = [
    '[ { "kind": "jan", "value": "4901234567894" } ]',
    '[ { "kind": "amazonAsin", "value": "b0abcdefgh" } ]',
    '[ { "kind": "amazonAsin", "value": "B0ABCDEFG" } ]',
    '[ { "kind": "ean", "value": 4901234567894 } ]',
    '[ { "kind": "ean" } ]',
    '{ "kind": "ean", "value": "4901234567894" }',
    '[ "4901234567894" ]',
  ];
  for (const value of broken) {
    assert.throws(() => notes.read(note.replace(migrated, value)), unreadable, value);
  }
});

void test("a new note stores identifiers only for editions that have them and reads them back", () => {
  const raw = notes.create({
    id: bookId,
    title: "手芸の本",
    authors: [],
    wanted: false,
    editions: [
      { id: paperEdition, owned: true, isbns: ["9784000000017"], identifiers: [ean, asin] },
      { id: magazineEdition, owned: false, isbns: [], identifiers: [] },
    ],
    appliedPurchases: [],
  });
  const [paper, other] = notes.read(raw).book.editions;
  assert.deepEqual(paper.identifiers, [ean, asin]);
  assert.equal(Object.hasOwn(other, "identifiers"), false);
  assert.equal(raw.match(/identifiers:/g)?.length, 1);
});

void test("editing identifiers rewrites only that field and keeps its comment and the body", () => {
  const edition = notes.read(note).book.editions[0];
  const changed = notes.editEdition(note, { ...edition, identifiers: [ean, asin] });
  assert.deepEqual(notes.read(changed).book.editions[0].identifiers, [ean, asin]);
  assert.equal(
    changed,
    note.replace(
      migrated,
      '[ { "kind": "ean", "value": "4901234567894" }, { "kind": "amazonAsin", "value": "B0ABCDEFGH" } ]',
    ),
  );
  const removed = notes.editEdition(changed, { ...edition, identifiers: undefined });
  assert.equal(Object.hasOwn(notes.read(removed).book.editions[0], "identifiers"), false);
  assert.ok(removed.includes("# 移行した値") && removed.endsWith(body));

  const other = notes.read(note).book.editions[1];
  const added = notes.editEdition(note, { ...other, identifiers: [magazine] });
  assert.deepEqual(notes.read(added).book.editions[1].identifiers, [magazine]);
  assert.deepEqual(notes.read(added).book.editions[0], notes.read(note).book.editions[0]);
  assert.throws(
    () => notes.editEdition(note, { ...other, identifiers: [{ kind: "ean", value: "123" }] }),
    unreadable,
  );
});

void test("a purchase adds only identifiers the edition lacks and a new edition keeps its own", () => {
  const edition = notes.read(note).book.editions[0];
  const updated = notes.writeUpdate(note, {
    wanted: false,
    edition: { ...edition, identifiers: [asin, ean] },
  });
  assert.deepEqual(notes.read(updated).book.editions[0].identifiers, [ean, asin]);
  assert.equal(notes.writeUpdate(note, { wanted: false, edition }), note);

  const fresh = {
    id: "874c79b8-f25d-4c6b-8c84-3582922a7120",
    owned: true,
    isbns: [],
    identifiers: [magazine],
  };
  const appended = notes.writeUpdate(note, { wanted: false, edition: fresh });
  assert.deepEqual(notes.read(appended).book.editions[2].identifiers, [magazine]);
  assert.ok(appended.endsWith(body));
});

void test("moving an edition carries its identifiers to the destination and through the backup", () => {
  const captured = notes.captureEdition(note, paperEdition);
  assert.ok(captured);
  assert.deepEqual(notes.readEditionBackup(captured.signature).edition.identifiers, [ean]);
  const destination = notes.create({
    id: "037516ec-8d03-4db4-a13b-1062fbaad566",
    title: "移動先",
    authors: [],
    wanted: false,
    editions: [],
    appliedPurchases: [],
  });
  const moved = notes.insertTransferredEdition(destination, captured);
  assert.deepEqual(notes.read(moved).book.editions[0].identifiers, [ean]);
});
