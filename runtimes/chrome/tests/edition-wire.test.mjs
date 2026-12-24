import assert from "node:assert/strict";
import test from "node:test";
import {
  encodeEnvelope,
  maxReplyBytes,
  observedResponse,
  product,
  requestEnvelope,
  response,
} from "@book-props/vault-contract";
import { decodeResponse } from "../src/adapters/wire.ts";
import { unavailable } from "../src/extension/outcomes.ts";
import { statusLabel } from "../src/extension/status.ts";

const observation = {
  ownership: "otherEdition",
  wanted: false,
  unknownWish: false,
  unspecifiedWish: false,
  otherOwned: ["初版"],
  otherWanted: [],
  bookId: "private",
  path: "private.md",
};

void test("only mixed other editions send labels and no note or book identifiers cross the wire", () => {
  const single = observedResponse(observation);
  assert.deepEqual(single, {
    kind: "observed",
    ownership: "otherEdition",
    wanted: false,
    unknownWish: false,
    unspecifiedWish: false,
    otherOwned: true,
    otherWanted: false,
  });
  const mixed = observedResponse({ ...observation, otherWanted: ["第2版", "9784101010014"] });
  assert.equal(
    statusLabel(decodeResponse(mixed, unavailable), true),
    "初版：所持\n第2版、9784101010014：欲しい",
  );
  assert.equal(response.safeParse({ ...single, otherOwned: ["初版"] }).success, false);
  assert.equal(response.safeParse({ ...single, path: "private.md" }).success, false);
  const legacy = { kind: "observed", ownership: "unowned", wanted: true };
  assert.deepEqual(decodeResponse(legacy, unavailable), unavailable);
});

void test("mixed replies fit the TLS frame even when every label needs JSON escaping", () => {
  const labels = Array(4).fill("\udc00".repeat(32));
  const reply = observedResponse({ ...observation, otherOwned: labels, otherWanted: labels });
  const text = `${JSON.stringify(reply)}\n`;
  assert.ok(Buffer.byteLength(text) <= maxReplyBytes);
  assert.deepEqual(response.parse(JSON.parse(text)), reply);
  const long = observedResponse({
    ...observation,
    otherOwned: ["初版\n\u202e上巻"],
    otherWanted: Array(100).fill("改訂版".repeat(80)),
  });
  assert.ok(Buffer.byteLength(`${JSON.stringify(long)}\n`) <= maxReplyBytes);
  const display = statusLabel(response.parse(long), true);
  assert.match(display, /^初版 上巻：所持\n改訂版.*…：欲しい$/u);
});

void test("same-work numbers cross the wire only as canonical EAN-13, ASIN or ISBN-10, up to 16 each", () => {
  const accepts = (fields) => product.safeParse({ title: "本", ...fields }).success;
  const ean = { kind: "ean", value: "9784915512377" };
  const asin = { kind: "amazonAsin", value: "B0D1KINDLE" };
  const asins = Array.from({ length: 16 }, (_, index) => ({
    kind: "amazonAsin",
    value: `B0WORK${String(index).padStart(4, "0")}`,
  }));
  const isbns = Array.from(
    { length: 16 },
    (_, index) => `49155123${String(index).padStart(2, "0")}`,
  );
  assert.equal(accepts({ workReferences: [ean, asin], workIsbns: ["491551237X"] }), true);
  assert.equal(accepts({ workReferences: asins, workIsbns: isbns }), true);
  for (const workReferences of [
    [],
    [...asins, asin],
    [{ kind: "magazine", value: "4910123450124" }],
    [{ kind: "legacyBook", value: "0012345678" }],
    [{ kind: "ean", value: "4915512371" }],
    [{ kind: "ean", value: "978-4-915512-37-7" }],
    [{ kind: "ean", value: "45802812" }],
    [{ kind: "amazonAsin", value: "b0d1kindle" }],
    [{ kind: "amazonAsin", value: "B0D1KINDLE1" }],
    [{ ...asin, label: "Kindle" }],
  ])
    assert.equal(accepts({ workReferences }), false, JSON.stringify(workReferences));
  for (const workIsbns of [
    [],
    [...isbns, "4915512371"],
    ["9784915512377"],
    ["491551237x"],
    ["4-915512-37-1"],
    [" 4915512371"],
  ])
    assert.equal(accepts({ workIsbns }), false, JSON.stringify(workIsbns));
});

void test("old wish semantics cannot write, but old pending purchases can still be reconciled", () => {
  const token = "F".repeat(43);
  const product = { title: "本" };
  const purchase = { clientId: crypto.randomUUID(), requestId: crypto.randomUUID(), issuedAt: 1 };
  for (const request of [
    { action: "setWish", product },
    { action: "clearWish", product },
    { action: "purchase", product, purchase },
    { action: "open", intent: "clearWish", product },
  ]) {
    assert.equal(requestEnvelope.safeParse({ request, token }).success, false);
    const current = JSON.parse(JSON.stringify(encodeEnvelope(request, token)));
    assert.equal(current.editionWishes, true);
    assert.deepEqual(requestEnvelope.parse(current).request, request);
  }
  const request = { action: "reconcile", product, purchase };
  assert.deepEqual(JSON.parse(JSON.stringify(encodeEnvelope(request, token))), { request, token });
  assert.equal(requestEnvelope.safeParse({ request, token }).success, true);
  assert.equal(
    requestEnvelope.safeParse({ request: { action: "clearUnspecifiedWish", product }, token })
      .success,
    false,
  );
});
