import assert from "node:assert/strict";
import test from "node:test";
import { install, vaultClient } from "./vault-storage.mjs";

import {
  scope,
  otherScope,
  clientId,
  firstToken,
  secondToken,
  grantId,
  connection,
  grants,
  plugin,
} from "./purchase-fixture.mjs";

void test("re-pairing while recording a purchase does not send it to either Vault", async () => {
  const { local } = install({ clientId }, { connection: connection(firstToken) });
  const pendingWrite = Promise.withResolvers();
  const releaseWrite = Promise.withResolvers();
  const set = local.set;
  local.set = async (update) => {
    if (update.pending) {
      pendingWrite.resolve();
      await releaseWrite.promise;
    }
    return set(update);
  };
  const { sent, changeBook, pair, hasPending } = plugin(
    (body) => {
      assert.equal(body.action, "pair");
      return connectionReply(otherScope);
    },
    grants(scope, otherScope),
  );
  const purchase = changeBook("purchase", { title: "違うVaultへ送ってはいけない本" });
  await pendingWrite.promise;
  try {
    assert.deepEqual(await pair(grantId), { kind: "saved" });
  } finally {
    releaseWrite.resolve();
  }
  assert.deepEqual(await purchase, { kind: "unauthorized" });
  assert.deepEqual(
    sent.map(({ body }) => body.action),
    ["pair"],
  );
  assert.equal(await hasPending(), false);
});

function connectionReply(targetScope) {
  return { kind: "paired", token: secondToken, expiresAt: Date.now() + 60_000, scope: targetScope };
}

void test("a late request to open a note cannot open the same book in another Vault", async () => {
  install({}, { connection: connection(firstToken) });
  const wishSent = Promise.withResolvers();
  const wishReply = Promise.withResolvers();
  const sent = [];
  const { changeBook, pair } = vaultClient(
    (_peer, body, token, signal) => {
      sent.push(body.action);
      if (body.action === "pair") return Promise.resolve(connectionReply(otherScope));
      assert.equal(token, firstToken);
      wishSent.resolve(signal);
      return wishReply.promise;
    },
    grants(scope, otherScope),
  );
  const wish = changeBook("wish", { title: "補記が必要な本" });
  const signal = await wishSent.promise;
  try {
    assert.deepEqual(await pair(grantId), { kind: "saved" });
    assert.equal(signal.aborted, true);
  } finally {
    wishReply.resolve({ kind: "needsInput" });
  }
  assert.deepEqual(await wish, { kind: "needsInput" });
  assert.deepEqual(sent, ["wish", "pair"]);
});
