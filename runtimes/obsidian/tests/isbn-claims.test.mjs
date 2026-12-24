import assert from "node:assert/strict";
import test from "node:test";
import { first, library, original, product, row, scope } from "./catalog-fixture.mjs";
import { notes as format } from "./core.mjs";

const older = first.isbns[0];
const newer = product.isbns[0];
const other = "9784873115658";
const source = format.read(original).book;
const destination = {
  ...source,
  id: "8c43856e-f6a9-4bfe-bcbf-bdf427098541",
  title: "別の書名",
  wanted: false,
  editions: [],
};
const second = {
  id: "13b6227d-1526-4116-b1f4-7657a44660de",
  isbns: [newer],
  owned: false,
  label: "第2版",
};
const linked = { ...second, predecessors: [{ isbn: newer, previous: older }] };
const dest = "Books/destination.md";
const signal = new AbortController().signal;
const review = (catalog, path) =>
  catalog.bibliography.propose({ predecessors: true, path }, signal, () => {});
const lookup = { ...library(), previousIsbn: async () => older };
const move = (editionId) => ({
  action: "move",
  bookId: source.id,
  editionId,
  destinationId: destination.id,
});

void test("旧版の希望を別の本の書誌で隠さない。確認後の登録も保存前に検出する", async () => {
  const { notes, catalog } = scope(undefined, undefined, lookup);
  const raw = format.create({ ...destination, editions: [second] });
  notes.set(dest, raw);
  const { proposals } = await review(catalog, dest);
  assert.equal(proposals[0].revision.editions[0].predecessors[0].previous, older);
  const wish = await catalog.execute({ action: "setWish", product: first });
  assert.equal(wish.kind, "saved");
  assert.deepEqual(await catalog.bibliography.apply(proposals), {
    applied: 0,
    changed: 1,
    failed: 0,
  });
  const after = await review(catalog, dest);
  assert.deepEqual(after.conflictingPredecessors, [older]);
  assert.deepEqual(after.proposals, []);
  assert.equal(notes.get(dest), raw);
  const { outcome } = await catalog.execute({ action: "inspect", product: first });
  assert.equal(outcome.bookId, wish.bookId);
  assert.equal(outcome.editionId, wish.editionId);
});

void test("同じ旧版を指す二冊の案は順番で採否を決めない", async () => {
  const { notes, catalog } = scope(undefined, undefined, lookup);
  notes.set(dest, format.create({ ...destination, editions: [second] }));
  notes.set(
    row,
    format.create({ ...source, editions: [{ ...source.editions[0], isbns: [other] }] }),
  );
  const reviewed = await review(catalog);
  assert.deepEqual(reviewed.conflictingPredecessors, [older]);
  assert.deepEqual(reviewed.proposals, []);
});

void test("自動照会で別の本を指す旧版だけを除き、図書館の回答は使う", async () => {
  const { catalog } = scope(original, undefined, {
    ...lookup,
    record: async () => ({ title: "図書館の書名", creators: [], publishers: [], series: [] }),
  });
  catalog.bibliography.setAutomaticPredecessors(true);
  const saved = await catalog.execute({
    action: "recordOwnership",
    product: { ...product, title: destination.title },
    lookup: true,
  });
  assert.equal(saved.kind, "saved");
  const stored = async () =>
    (await catalog.entries()).find(({ book }) => book.id === saved.bookId).book;
  const { title } = await stored();
  await catalog.bibliography.request();
  const book = await stored();
  const edition = book.editions.find(({ id }) => id === saved.editionId);
  // 図書館の書名は本の書名を変えず、ISBNの別の表記として添える。
  assert.equal(book.title, title);
  assert.deepEqual(edition.alternates, [{ isbn: newer, title: "図書館の書名" }]);
  assert.equal(edition.predecessors, undefined);
  assert.equal(book.pendingLookup, undefined);
});

void test("旧版と新版を同じ本に置けるが、どちらの移動でも分断できない", async () => {
  const { notes, catalog } = scope(original);
  notes.set(dest, format.create(destination));
  assert.equal(
    await catalog.manage({ action: "addEdition", bookId: destination.id, value: linked }),
    "conflict",
  );
  assert.equal(
    await catalog.manage({ action: "addEdition", bookId: source.id, value: linked }),
    "saved",
  );
  const before = new Map(notes);
  const options = catalog.bookOptions(await catalog.entries(), source.id);
  for (const edition of options.editions) {
    assert.deepEqual(edition.destinations, []);
    assert.equal(await catalog.manage(move(edition.id)), "conflict");
  }
  assert.deepEqual(notes, before);
});

void test("別の本が参照するISBNへの編集も、自分自身を旧版とする編集も拒む", async () => {
  const baseline = { ...source.editions[0], isbns: [other] };
  const { notes, catalog } = scope(format.create({ ...source, editions: [baseline] }));
  notes.set(dest, format.create({ ...destination, editions: [linked] }));
  const before = new Map(notes);
  const edit = (bookId, current, isbns) =>
    catalog.manage({
      action: "editEdition",
      bookId,
      baseline: current,
      value: { ...current, isbns },
    });
  assert.equal(await edit(source.id, baseline, [older]), "conflict");
  assert.equal(await edit(destination.id, linked, [newer, older]), "conflict");
  assert.deepEqual(notes, before);
});

void test("旧版の参照とその版が二冊に分かれたJSONは最初の一冊も作らない", () => {
  const { catalog, notes } = scope();
  const json = JSON.stringify({
    format: "book-props-vault",
    version: 1,
    notes: [
      { bookId: source.id, markdown: original },
      { bookId: destination.id, markdown: format.create({ ...destination, editions: [linked] }) },
    ],
  });
  assert.throws(() => catalog.importLibrary(json), { code: "invalid-note" });
  assert.equal(notes.size, 0);
});

void test("参照先が分かれた既存の本は版移動で直せる", async () => {
  const { notes, catalog } = scope(original);
  notes.set(dest, format.create({ ...destination, editions: [linked] }));
  assert.equal(await catalog.manage(move(source.editions[0].id)), "saved");
  const { outcome } = await catalog.execute({ action: "inspect", product: { isbns: [older] } });
  assert.equal(outcome.bookId, destination.id);
  assert.equal(outcome.editionId, source.editions[0].id);
});

for (const action of ["editEdition", "move"]) {
  void test(`照会中の${action}後は古い書誌も旧版も反映せず、再照会もしない`, async () => {
    const answer = Promise.withResolvers();
    const started = Promise.withResolvers();
    const sent = [];
    const { catalog, notes } = scope(undefined, undefined, {
      previousIsbn: async (isbn) => {
        sent.push(isbn);
        return older;
      },
      record: () => {
        started.resolve();
        return answer.promise;
      },
    });
    catalog.bibliography.setAutomaticPredecessors(true);
    const saved = await catalog.execute({ action: "recordOwnership", product, lookup: true });
    assert.equal(saved.kind, "saved");
    await started.promise;
    const [{ path, book }] = await catalog.entries();
    const baseline = book.editions[0];
    notes.set(dest, format.create(destination));
    const command =
      action === "move"
        ? { ...move(baseline.id), bookId: book.id }
        : { action, bookId: book.id, baseline, value: { ...baseline, isbns: [other] } };
    assert.equal(await catalog.manage(command), "saved");
    const before = format.read(notes.get(path)).book;
    const offline = scope(notes.get(path));
    await offline.catalog.bibliography.request();
    assert.deepEqual(offline.lookup.calls, []);
    answer.resolve({
      title: "古い書名",
      creators: ["別の著者"],
      publishers: ["別の社"],
      series: ["旧シリーズ"],
      ndc: [{ edition: 10, number: "007.64" }],
    });
    await catalog.bibliography.request();
    const { pendingLookup, ...expected } = before;
    assert.ok(pendingLookup);
    assert.deepEqual(format.read(notes.get(path)).book, expected);
    assert.deepEqual(sent, []);
  });
}
