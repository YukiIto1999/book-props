import assert from "node:assert/strict";
import test from "node:test";
import { library, original, row, scope } from "./catalog-fixture.mjs";
import { notes as noteFormat } from "./core.mjs";

function onlyBook(notes) {
  assert.equal(notes.size, 1);
  const [[path, raw]] = notes;
  return { path, raw, book: noteFormat.read(raw).book };
}

const current = "9784798186627";
const previous = "9784798124704";
const secondEdition = {
  title: "達人に学ぶDB設計徹底指南書",
  label: "第2版",
  authors: ["ミック"],
  isbns: [current],
};
const paperback = {
  title: "達人に学ぶDB設計 徹底指南書 初級者で終わりたくないあなたへ",
  authors: ["ミック"],
  isbns: [previous],
};

void test("書誌が明記する旧版だけを照合し、未所持の版や購入希望を勝手に作らない", async () => {
  const sent = [];
  const lookup = {
    ...library(),
    previousIsbn: async (isbn) => {
      sent.push(isbn);
      return previous;
    },
  };
  const { catalog, notes } = scope(undefined, undefined, lookup);
  const saved = await catalog.execute({
    action: "recordOwnership",
    product: secondEdition,
    lookup: true,
  });
  assert.equal(saved.kind, "saved");
  await catalog.bibliography.request();
  const { path, raw } = onlyBook(notes);
  notes.set(row, original);
  const inspect = { action: "inspect", product: paperback };
  assert.equal((await catalog.execute(inspect)).outcome.ownership, "unowned");
  assert.deepEqual(sent, []);
  const signal = new AbortController().signal;
  const options = { predecessors: true, path };
  const { proposals } = await catalog.bibliography.propose(options, signal, () => {});
  assert.deepEqual(sent, [current]);
  assert.deepEqual(lookup.calls, [current]);
  assert.equal(notes.get(path), raw);
  assert.deepEqual(await catalog.bibliography.apply(proposals), {
    applied: 1,
    changed: 0,
    failed: 0,
  });
  const updated = notes.get(path);
  const book = noteFormat.read(updated).book;
  assert.equal(book.wanted, false);
  assert.deepEqual(
    book.editions.map(({ owned, isbns }) => ({ owned, isbns })),
    [{ owned: true, isbns: [current] }],
  );
  const reopened = scope(updated).catalog;
  assert.equal((await reopened.execute(inspect)).outcome.ownership, "otherEdition");
  assert.equal(
    (await reopened.execute({ action: "inspect", product: secondEdition })).outcome.ownership,
    "sameEdition",
  );
  await catalog.bibliography.propose(options, signal, () => {});
  assert.deepEqual(sent, [current]);
  assert.equal(
    (await catalog.execute({ action: "recordOwnership", product: paperback })).kind,
    "saved",
  );
  assert.deepEqual(
    noteFormat.read(notes.get(path)).book.editions.map(({ isbns }) => isbns),
    [[current], [previous]],
  );
});

void test("登録後の旧版照会は許可したときだけ行い、図書館に書誌がなくても旧版を判定する", async () => {
  const { catalog } = scope(undefined, undefined, {
    ...library(),
    previousIsbn: async () => previous,
  });
  catalog.bibliography.setAutomaticPredecessors(true);
  await catalog.execute({ action: "recordOwnership", product: secondEdition, lookup: true });
  await catalog.bibliography.request();
  assert.equal(
    (await catalog.execute({ action: "inspect", product: paperback })).outcome.ownership,
    "otherEdition",
  );
});

void test("旧版を照会できなくても図書館の書誌は残り、再照会の失敗を件数で知らせる", async () => {
  const lookup = {
    ...library(
      new Map([
        [
          current,
          { title: "図書館の書名", creators: ["ミック"], publishers: [], series: [], ndc: [] },
        ],
      ]),
    ),
    previousIsbn: async () => {
      throw new Error("timeout");
    },
  };
  const { notes, catalog } = scope(undefined, undefined, lookup);
  catalog.bibliography.setAutomaticPredecessors(true);
  await catalog.execute({ action: "setWish", product: secondEdition, lookup: true });
  await catalog.bibliography.request();
  const { book } = onlyBook(notes);
  assert.equal(book.title, secondEdition.title);
  assert.deepEqual(book.authors, secondEdition.authors);
  assert.deepEqual(book.editions[0].alternates, [{ isbn: current, title: "図書館の書名" }]);
  assert.equal(book.pendingLookup, undefined);
  const review = await catalog.bibliography.propose(
    { predecessors: true },
    new AbortController().signal,
    () => {},
  );
  assert.equal(review.failedPredecessors, 1);
  assert.equal(review.failedLookups, 0);
  assert.deepEqual(review.proposals, []);
});

void test("照会の許可を取り消したら送信待ちの旧版照会を中止し、登録済みの所持は残す", async () => {
  const started = Promise.withResolvers();
  const lookup = {
    ...library(),
    previousIsbn: (_, signal) =>
      new Promise((_, reject) => {
        started.resolve(signal);
        signal.addEventListener("abort", () => reject(signal.reason), { once: true });
      }),
  };
  const { notes, catalog } = scope(undefined, undefined, lookup);
  catalog.bibliography.setAutomaticPredecessors(true);
  await catalog.execute({ action: "recordOwnership", product: secondEdition, lookup: true });
  const signal = await started.promise;
  catalog.bibliography.setAutomaticPredecessors(false);
  await catalog.bibliography.request();
  assert.equal(signal.aborted, true);
  const { book } = onlyBook(notes);
  assert.equal(book.editions[0].owned, true);
  assert.equal(book.editions[0].predecessors, undefined);
});
