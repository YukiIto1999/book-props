import assert from "node:assert/strict";
import test from "node:test";
import { encodeEnvelope, observedResponse, requestEnvelope } from "@book-props/vault-contract";
import { clientId, connection, firstToken, grants } from "./purchase-fixture.mjs";
import { install, vaultClient } from "./vault-storage.mjs";

const observation = {
  ownership: "otherEdition",
  wanted: false,
  unknownWish: false,
  unspecifiedWish: false,
  otherOwned: ["初版"],
  otherWanted: [],
};

void test("only reads negotiate book evidence; an older plugin is asked again without it", async () => {
  const token = "F".repeat(43);
  const inspect = { action: "inspect", product: { title: "本" } };
  const asked = JSON.parse(JSON.stringify(encodeEnvelope(inspect, token, true)));
  assert.deepEqual(asked, { request: inspect, token, bookEvidence: true });
  assert.deepEqual(requestEnvelope.parse(asked).request, inspect);
  assert.equal(requestEnvelope.safeParse({ request: inspect, token }).success, true);
  const purchase = { clientId, requestId: crypto.randomUUID(), issuedAt: 1 };
  const reconcile = { action: "reconcile", product: inspect.product, purchase };
  assert.equal(
    "bookEvidence" in JSON.parse(JSON.stringify(encodeEnvelope(reconcile, token, true))),
    false,
  );
  assert.equal(
    requestEnvelope.safeParse({ request: reconcile, token, bookEvidence: true }).success,
    false,
  );

  const answer = observedResponse(
    { ...observation, ownership: "sameEdition", otherOwned: [] },
    false,
  );
  const checks = async (plugin) => {
    install({ clientId }, { connection: connection(firstToken) });
    const marks = [];
    const { send } = vaultClient(async (_peer, request, _token, _signal, bookEvidence) => {
      marks.push(bookEvidence === true);
      return plugin(request, bookEvidence === true);
    }, grants());
    const replies = [await send(inspect), await send(inspect)];
    return { marks, replies };
  };
  // An older plugin refuses the marker; the plain check it accepts is kept for the session.
  const older = await checks((_request, bookEvidence) =>
    bookEvidence ? { kind: "invalidRequest" } : answer,
  );
  assert.deepEqual(older, { marks: [true, false, false], replies: [answer, answer] });
  assert.deepEqual((await checks(() => answer)).marks, [true, true]);
  // A request refused either way says nothing about the plugin, which is asked with the marker again.
  const refused = await checks(() => ({ kind: "invalidRequest" }));
  assert.deepEqual(refused.marks, [true, false, true, false]);
});

void test("a plain plugin receives only the selected product, from first write through recovery", async () => {
  const { local } = install({ clientId }, { connection: connection(firstToken) });
  const own = {
    title: "設計入門",
    identifiers: [{ kind: "amazonAsin", value: "B0D1KINDLE" }],
    label: "新装版 描き下ろし漫画追加収録",
  };
  const book = {
    ...own,
    workReferences: [{ kind: "ean", value: "9784915512377" }],
    workIsbns: ["4915512371"],
  };
  const sent = [];
  const plain = vaultClient(async (_peer, request, token, _signal, offered) => {
    const envelope = JSON.parse(JSON.stringify(encodeEnvelope(request, token, offered)));
    if (envelope.bookEvidence) return { kind: "invalidRequest" };
    sent.push(request);
    switch (request.action) {
      case "status":
        return { kind: "connected" };
      case "inspect":
        return observedResponse(observation, false);
      case "purchase":
        return undefined;
      case "open":
        return { kind: "opened" };
      default:
        return { kind: "needsInput" };
    }
  }, grants());
  assert.equal((await plain.changeBook("purchase", book)).kind, "unknown");
  const { operation } = (await local.get("pending")).pending;
  assert.deepEqual(operation.product, own);
  assert.equal((await plain.send({ action: "inspect", product: book })).kind, "observed");
  for (const action of ["setWish", "clearWish"])
    assert.equal((await plain.changeBook(action, book)).kind, "needsInput");
  assert.equal((await plain.send({ action: "open", product: book })).kind, "opened");
  assert.deepEqual(sent, [
    { action: "status" },
    operation,
    { action: "inspect", product: own },
    { action: "setWish", product: own },
    { action: "open", product: own, intent: "setWish" },
    { action: "clearWish", product: own },
    { action: "open", product: own, intent: "clearWish" },
    { action: "open", product: own },
  ]);
  const checks = [];
  const upgraded = vaultClient(async (_peer, request) => {
    checks.push(request);
    return { kind: "replayed" };
  }, grants());
  assert.equal((await upgraded.reconcilePending()).kind, "replayed");
  assert.deepEqual(checks, [{ ...operation, action: "reconcile" }]);
});

void test("an inconclusive probe neither sends nor records a purchase; write rejection never downgrades", async () => {
  install({ clientId }, { connection: connection(firstToken) });
  const product = { title: "本", workIsbns: ["4915512371"] };
  const sent = [];
  const client = vaultClient(async (_peer, request) => {
    sent.push(request);
    if (request.action !== "status") return { kind: "invalidRequest" };
    return sent.length === 1 ? undefined : { kind: "connected" };
  }, grants());
  assert.equal((await client.changeBook("purchase", product)).kind, "unavailable");
  assert.equal(await client.hasPending(), false);
  assert.equal((await client.changeBook("purchase", product)).kind, "invalidRequest");
  assert.deepEqual(
    sent.map(({ action }) => action),
    ["status", "status", "purchase"],
  );
  assert.deepEqual(sent[2].product, product);
});
