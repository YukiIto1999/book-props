import assert from "node:assert/strict";
import test from "node:test";
import { key, original, product, row, scope } from "./catalog-fixture.mjs";
import { notes as noteFormat } from "./core.mjs";

const otherPath = "Books/other.md";
const other = {
  id: "8c43856e-f6a9-4bfe-bcbf-bdf427098541",
  title: "移動先の本",
  authors: ["別の著者"],
  wanted: false,
  editions: [],
  appliedPurchases: [],
};

async function purchase() {
  const { files, notes, catalog } = scope(original);
  const operation = { action: "purchase", product, purchase: key() };
  const { kind, bookId, editionId } = await catalog.execute(operation);
  assert.equal(kind, "saved");
  async function check(expected) {
    const before = new Map(notes);
    assert.deepEqual(await catalog.reconcile(operation), expected);
    assert.deepEqual(await catalog.execute(operation), expected);
    assert.deepEqual(notes, before);
  }
  return { files, notes, catalog, bookId, editionId, check };
}

void test("a purchase follows its edition, but not an uncommitted copy on the return trip", async () => {
  const { files, notes, catalog, bookId, editionId, check } = await purchase();
  notes.set(otherPath, noteFormat.create(other));
  const move = { action: "move", bookId, editionId, destinationId: other.id };
  assert.equal(await catalog.manage(move), "saved");
  const atOther = { kind: "replayed", bookId: other.id, editionId };
  await check(atOther);

  const process = files.process;
  let interruptAfter = row;
  files.process = async (path, change) => {
    const written = await process(path, change);
    if (path === interruptAfter) throw new Error("interrupted after writing the note");
    return written;
  };
  const moveBack = { ...move, bookId: other.id, destinationId: bookId };
  assert.equal(await catalog.manage(moveBack), "pending");
  await check(atOther);

  interruptAfter = otherPath;
  const recover = { action: "recoverMove", bookId: other.id };
  assert.equal(await catalog.manage(recover), "pending");
  await check(atOther);

  files.process = process;
  assert.equal(await catalog.manage(recover), "saved");
  await check({ kind: "replayed", bookId, editionId });
});

void test("an unexplained duplicate edition cannot redirect or repeat a purchase", async () => {
  const { notes, editionId, check } = await purchase();
  const { book } = noteFormat.read(notes.get(row));
  const edition = book.editions.find(({ id }) => id === editionId);
  notes.set(otherPath, noteFormat.create({ ...other, editions: [edition] }));
  await check({ kind: "conflict" });
});

void test("a historical receipt still replays if a different edition now has the ISBN", async () => {
  const { notes, bookId, editionId, check } = await purchase();
  const { book } = noteFormat.read(notes.get(row));
  const edition = book.editions.find(({ id }) => id === editionId);
  const editions = book.editions.filter(({ id }) => id !== editionId);
  notes.set(row, noteFormat.create({ ...book, editions }));
  const replacement = { ...edition, id: "a92b586d-d849-4a51-b05d-3477d69587ed" };
  notes.set(otherPath, noteFormat.create({ ...other, editions: [replacement] }));
  await check({ kind: "replayed", bookId, editionId });
});
