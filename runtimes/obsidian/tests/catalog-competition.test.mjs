import assert from "node:assert/strict";
import test from "node:test";
import { first, product, key, row, original, scope } from "./catalog-fixture.mjs";
import { notes as noteFormat } from "./core.mjs";

const createBookNote = (book) => noteFormat.create(book);
const readBookNote = (raw) => noteFormat.read(raw);

void test("inspection reuses unchanged notes but follows edits, moves, duplicate IDs and removal", async () => {
  const { catalog, notes, files } = scope(original);
  const inspect = { action: "inspect", product: first };
  const read = files.read;
  const reads = [];
  files.read = async (path) => {
    reads.push(path);
    return read(path);
  };
  const moved = "Books/moved.md";
  notes.set("Books/log.md", "plain text");
  assert.equal((await catalog.preview(inspect)).outcome.ownership, "sameEdition");
  reads.length = 0;
  assert.equal((await catalog.execute(inspect)).outcome.ownership, "sameEdition");
  assert.deepEqual(reads, []);
  const book = readBookNote(original).book;
  book.editions[0].owned = false;
  notes.set(row, createBookNote(book));
  assert.equal((await catalog.execute(inspect)).outcome.ownership, "unowned");
  assert.deepEqual(reads, [row]);
  notes.set(moved, original);
  assert.equal((await catalog.execute(inspect)).kind, "unavailable");
  notes.delete(row);
  assert.equal((await catalog.execute(inspect)).path, moved);
  notes.delete(moved);
  assert.equal((await catalog.preview(inspect)).outcome.bookId, null);
});

void test("a change during a cold inspection cannot leave an obsolete book in the cache", async () => {
  const { catalog, notes, files } = scope(original);
  const inspect = { action: "inspect", product: first };
  const read = files.read;
  files.read = async (path) => {
    const raw = await read(path);
    notes.delete(path);
    return raw;
  };
  assert.equal((await catalog.execute(inspect)).outcome.bookId, null);
  assert.equal((await catalog.preview(inspect)).outcome.bookId, null);
});

void test("an edition that appears on another page before the write is rejected without changing either page", async () => {
  const { files, notes, catalog } = scope(original);
  const path = "Books/competing.md";
  const competing = createBookNote({
    id: "1cf19174-6b31-4060-b2b5-df47987ed56b",
    title: product.title,
    authors: product.authors,
    wanted: false,
    editions: [
      {
        id: "1138d5a4-65fe-4e5d-8df6-221d6292ead5",
        label: product.label,
        isbns: product.isbns,
        owned: true,
      },
    ],
    appliedPurchases: [],
  });
  const process = files.process;
  files.process = async (target, change) => {
    notes.set(path, competing);
    return process(target, change);
  };
  assert.deepEqual(await catalog.execute({ action: "purchase", product, purchase: key() }), {
    kind: "conflict",
  });
  assert.deepEqual(
    [...notes],
    [
      [row, original],
      [path, competing],
    ],
  );
});

void test("a body edit to another book before the write survives without rejecting the purchase", async () => {
  const { files, notes, catalog } = scope(original);
  const path = "Books/unrelated.md";
  const unrelated = createBookNote({
    id: "1cf19174-6b31-4060-b2b5-df47987ed56b",
    title: "別の本",
    authors: [],
    wanted: false,
    editions: [],
    appliedPurchases: [],
  });
  notes.set(path, unrelated);
  const process = files.process;
  const amended = unrelated + "\n## 追記\n";
  files.process = async (target, change) => {
    notes.set(path, amended);
    return process(target, change);
  };
  assert.equal(
    (await catalog.execute({ action: "purchase", product, purchase: key() })).kind,
    "saved",
  );
  assert.equal(notes.get(path), amended);
  assert.equal(readBookNote(notes.get(row)).book.wanted, false);
});

void test("an observed replacement of the purchase wish is not lost during a catalog refresh", async () => {
  const { files, notes, catalog } = scope(original);
  let changed = false;
  const process = files.process;
  files.process = async (target, change) => {
    if (changed) return process(target, change);
    changed = true;
    notes.set("Books/memo.md", "# Unrelated note");
    notes.set(row, original.replace("book-wanted: true", "book-wanted: false"));
    try {
      return await process(target, change);
    } finally {
      notes.set(row, original);
    }
  };
  assert.deepEqual(await catalog.execute({ action: "purchase", product, purchase: key() }), {
    kind: "conflict",
  });
  assert.equal(notes.get(row), original);
});

void test("a body edit to the target during a catalog refresh is preserved", async () => {
  const { files, notes, catalog } = scope(original);
  const process = files.process;
  files.process = async (target, change) => {
    notes.set("Books/z-memo.md", "# Unrelated note");
    return process(target, change);
  };
  const read = files.read;
  files.read = async (path) => {
    const raw = await read(path);
    if (path === "Books/z-memo.md") notes.set(row, original + "追記\n");
    return raw;
  };
  assert.equal(
    (await catalog.execute({ action: "purchase", product, purchase: key() })).kind,
    "saved",
  );
  assert.ok(notes.get(row).endsWith("追記\n"));
});

void test("a purchase in a large library reads only the changed notes", async () => {
  const { catalog, notes, files } = scope(original);
  for (let index = 0; index < 40; index++) {
    const book = { id: crypto.randomUUID(), title: `別の本${index}`, authors: [], wanted: false };
    notes.set(`Books/${index}.md`, createBookNote({ ...book, editions: [], appliedPurchases: [] }));
  }
  await catalog.maintain();
  const read = files.read;
  const reads = new Set();
  files.read = async (path) => {
    reads.add(path);
    return read(path);
  };
  assert.equal(
    (await catalog.execute({ action: "purchase", product, purchase: key() })).kind,
    "saved",
  );
  assert.deepEqual([...reads], [row]);
});

void test("a purchase does not wait for the classification check of every note", async () => {
  const { catalog, notes, files } = scope(original);
  await catalog.entries();
  const read = files.read;
  const blocked = Promise.withResolvers();
  const checking = Promise.withResolvers();
  let first = true;
  files.read = async (path) => {
    if (first) {
      first = false;
      checking.resolve();
      await blocked.promise;
    }
    return read(path);
  };
  const maintained = catalog.maintain();
  await checking.promise;
  assert.equal(
    (await catalog.execute({ action: "purchase", product, purchase: key() })).kind,
    "saved",
  );
  blocked.resolve();
  await maintained;
  assert.equal(readBookNote(notes.get(row)).book.wanted, false);
});

void test("scans at the same time share one read of each note, even when one runs out of time", async () => {
  const { catalog, notes, files } = scope(original);
  for (let index = 0; index < 40; index++) notes.set(`Books/memo-${index}.md`, "# Unrelated note");
  const read = files.read;
  const reads = [];
  const blocked = Promise.withResolvers();
  files.read = async (path) => {
    reads.push(path);
    await blocked.promise;
    return read(path);
  };
  const deadline = new AbortController();
  const purchase = { action: "purchase", product, purchase: key() };
  const expired = catalog.execute(purchase, deadline.signal);
  while (!reads.length) await new Promise((resolve) => setImmediate(resolve));
  const inspected = catalog.preview({ action: "inspect", product: first });
  deadline.abort();
  assert.deepEqual(await expired, { kind: "notSaved" });
  assert.equal(notes.get(row), original);
  blocked.resolve();
  assert.equal((await inspected).kind, "observed");
  assert.equal((await catalog.entries()).length, 1);
  assert.equal(reads.length, notes.size);
  assert.deepEqual(new Set(reads), new Set(notes.keys()));
});

void test("a purchase that ran out of time leaves the notes it read for the next try", async () => {
  const { catalog, notes, files } = scope(original);
  notes.set("Books/z-memo.md", "# Unrelated note");
  const read = files.read;
  const deadline = new AbortController();
  const reads = [];
  files.read = async (path) => {
    reads.push(path);
    const raw = await read(path);
    if (path === row) deadline.abort();
    return raw;
  };
  const purchase = { action: "purchase", product, purchase: key() };
  assert.deepEqual(await catalog.execute(purchase, deadline.signal), { kind: "notSaved" });
  assert.equal(notes.get(row), original);
  reads.length = 0;
  assert.equal((await catalog.preview({ action: "inspect", product: first })).kind, "observed");
  assert.deepEqual(reads, []);
});
