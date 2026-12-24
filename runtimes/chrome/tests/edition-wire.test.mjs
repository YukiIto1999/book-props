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
import { clientId, connection, firstToken, grants } from "./purchase-fixture.mjs";
import { install, vaultClient } from "./vault-storage.mjs";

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
  const single = observedResponse(observation, false);
  assert.deepEqual(single, {
    kind: "observed",
    ownership: "otherEdition",
    wanted: false,
    unknownWish: false,
    unspecifiedWish: false,
    otherOwned: true,
    otherWanted: false,
  });
  const mixed = observedResponse(
    { ...observation, otherWanted: ["第2版", "9784101010014"] },
    false,
  );
  assert.equal(
    statusLabel(decodeResponse(mixed, unavailable), true),
    "初版：所持\n第2版、9784101010014：欲しい",
  );
  assert.equal(response.safeParse({ ...single, otherOwned: ["初版"] }).success, false);
  assert.equal(response.safeParse({ ...single, path: "private.md" }).success, false);
  const undetermined = observedResponse(
    {
      ...observation,
      ownership: "undetermined",
      otherOwned: ["設計入門"],
      otherWanted: ["設計入門"],
    },
    false,
  );
  assert.equal(undetermined.otherOwned, true);
  assert.equal(undetermined.otherWanted, true);
  assert.equal(
    statusLabel(decodeResponse(undetermined, unavailable), true),
    "判定不能\n候補に所持本あり\n候補に欲しい本あり",
  );
  const legacy = { kind: "observed", ownership: "unowned", wanted: true };
  assert.deepEqual(decodeResponse(legacy, unavailable), unavailable);
});

void test("mixed replies fit the TLS frame even when every label needs JSON escaping", () => {
  const labels = Array(4).fill("\udc00".repeat(32));
  const reasons = ["title", "authors", "publisher", "sameDay", "reissue"];
  const reply = observedResponse(
    {
      ...observation,
      reasons: [...reasons, "inferredBook", "inferredEdition"],
      ownership: "unknownEdition",
      otherOwned: labels,
      otherWanted: labels,
    },
    true,
  );
  assert.equal(reply.inference.evidence.length, 5);
  const text = `${JSON.stringify(reply)}\n`;
  assert.ok(Buffer.byteLength(text) <= maxReplyBytes);
  assert.deepEqual(response.parse(JSON.parse(text)), reply);
  const long = observedResponse(
    {
      ...observation,
      otherOwned: ["初版\n\u202e上巻"],
      otherWanted: Array(100).fill("改訂版".repeat(80)),
    },
    false,
  );
  assert.ok(Buffer.byteLength(`${JSON.stringify(long)}\n`) <= maxReplyBytes);
  const display = statusLabel(response.parse(long), true);
  assert.match(display, /^初版 上巻：所持\n改訂版.*…：欲しい$/u);
});

void test("an inferred match tells what was inferred and the kinds of fields it rests on, never their values", () => {
  const owned = { ...observation, ownership: "sameEdition", otherOwned: [] };
  const show = (outcome, manual = true) =>
    statusLabel(response.parse(observedResponse(outcome, true)), manual);
  const both = [
    "title",
    "partialAuthors",
    "publisher",
    "sameDay",
    "inferredBook",
    "inferredEdition",
  ];
  const reply = observedResponse({ ...owned, reasons: both }, true);
  assert.deepEqual(reply.inference, {
    of: "bookAndEdition",
    evidence: ["title", "authors", "publisher", "date"],
  });
  assert.equal(
    show({ ...owned, reasons: both }),
    "所持\n書名・著者・出版社・出版日から本と版を推定",
  );
  assert.equal(
    show({ ...owned, reasons: ["similarTitle", "authors", "sameMonth", "inferredBook"] }),
    "所持\n書名・著者・出版日から本を推定",
  );
  // An edition inferred within a known book rests only on what tells editions apart.
  assert.equal(
    show({
      ...owned,
      reasons: ["workReference", "title", "authors", "publisher", "sameDay", "inferredEdition"],
    }),
    "所持\n出版社・出版日から版を推定",
  );
  assert.equal(
    show({ ...observation, reasons: ["identifier", "reissue", "inferredEdition"] }),
    "別版所持\n出版日・版名から版を推定",
  );
  assert.equal(show({ ...owned, reasons: ["inferredEdition"] }), "所持\n版を推定");
  // An identified match, and a book that could not be determined, claim no inference.
  assert.equal("inference" in observedResponse({ ...owned, reasons: ["identifier"] }, true), false);
  assert.equal(show({ ...owned, reasons: ["identifier"] }), "所持");
  const undetermined = {
    ...observation,
    ownership: "undetermined",
    otherOwned: ["候補"],
    reasons: ["title", "competingBooks", "inferredBook"],
  };
  assert.equal("inference" in observedResponse(undetermined, true), false);
  assert.equal(show(undetermined), "判定不能\n候補に所持本あり");
  // A book neither owned nor wanted still stays silent in an automatic check.
  const unowned = { ...owned, ownership: "unowned", reasons: ["title", "authors", "inferredBook"] };
  assert.equal(show(unowned, false), "");
  assert.equal(show(unowned), "未所持\n書名・著者から本を推定");

  // Without asking, the reply keeps the shape an older extension reads.
  assert.deepEqual(Object.keys(observedResponse({ ...owned, reasons: both }, false)), [
    "kind",
    "ownership",
    "wanted",
    "unknownWish",
    "unspecifiedWish",
    "otherOwned",
    "otherWanted",
  ]);
  for (const inference of [
    { of: "book", evidence: ["title", "title"] },
    { of: "book", evidence: ["isbn"] },
    { of: "work", evidence: [] },
    { of: "book", evidence: [], score: 0.9 },
    { of: "book", evidence: [], title: "設計入門" },
  ])
    assert.equal(
      response.safeParse({ ...reply, inference }).success,
      false,
      JSON.stringify(inference),
    );
  const plain = observedResponse(undetermined, false);
  assert.equal(response.safeParse(plain).success, true);
  assert.equal(response.safeParse({ ...plain, inference: reply.inference }).success, false);
});

void test("only an inspection asks for the basis of an inferred match, and an older plugin is asked again without it", async () => {
  const token = "F".repeat(43);
  const inspect = { action: "inspect", product: { title: "本" } };
  const asked = JSON.parse(JSON.stringify(encodeEnvelope(inspect, token, true)));
  assert.deepEqual(asked, { request: inspect, token, inference: true });
  assert.deepEqual(requestEnvelope.parse(asked).request, inspect);
  assert.equal(requestEnvelope.safeParse({ request: inspect, token }).success, true);
  const purchase = { clientId, requestId: crypto.randomUUID(), issuedAt: 1 };
  const reconcile = { action: "reconcile", product: inspect.product, purchase };
  assert.equal(
    "inference" in JSON.parse(JSON.stringify(encodeEnvelope(reconcile, token, true))),
    false,
  );
  assert.equal(
    requestEnvelope.safeParse({ request: reconcile, token, inference: true }).success,
    false,
  );

  const answer = observedResponse(
    { ...observation, ownership: "sameEdition", otherOwned: [] },
    false,
  );
  const checks = async (plugin) => {
    install({ clientId }, { connection: connection(firstToken) });
    const marks = [];
    const { send } = vaultClient(async (_peer, request, _token, _signal, inference) => {
      marks.push(inference === true);
      return plugin(request, inference === true);
    }, grants());
    const replies = [await send(inspect), await send(inspect)];
    return { marks, replies };
  };
  // An older plugin refuses the marker; the plain check it accepts is kept for the session.
  const older = await checks((_request, inference) =>
    inference ? { kind: "invalidRequest" } : answer,
  );
  assert.deepEqual(older, { marks: [true, false, false], replies: [answer, answer] });
  assert.deepEqual((await checks(() => answer)).marks, [true, true]);
  // A request refused either way says nothing about the plugin, which is asked with the marker again.
  const refused = await checks(() => ({ kind: "invalidRequest" }));
  assert.deepEqual(refused.marks, [true, false, true, false]);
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
