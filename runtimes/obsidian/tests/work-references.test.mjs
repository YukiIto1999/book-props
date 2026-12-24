import assert from "node:assert/strict";
import test from "node:test";
import { key, scope } from "./catalog-fixture.mjs";
import { notes as noteFormat } from "./core.mjs";

void test("same-work numbers are part of the purchase but never stored as the edition's numbers", async () => {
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
  assert.doesNotMatch(raw, /9784915512377|4915512371|workReferences|workIsbns/);
  assert.deepEqual(lookup.calls, []);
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
