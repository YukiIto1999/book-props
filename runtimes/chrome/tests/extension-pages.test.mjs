import assert from "node:assert/strict";
import test from "node:test";
import { Options } from "../src/extension/options.ts";
import { PageWatch } from "../src/extension/page-watch.ts";
import { Popup } from "../src/extension/popup.ts";
import { statusLabel } from "../src/extension/status.ts";
import {
  agreed,
  book,
  observed as observation,
  optionsView,
  productUrl,
  settle,
} from "./page-stubs.mjs";

const observed = observation("sameEdition", false);

void test("a purchase whose reply is lost stays unknown and blocks another purchase", async () => {
  const said = [];
  let controls;
  let pending = false;
  const popup = new Popup(
    {
      inspect: async () => ({ supported: true, book: {}, pending, reply: observed }),
      request: async () => {
        pending = true;
        throw new Error("the worker went away");
      },
    },
    { permission: async () => undefined },
    { render: (shown) => (controls = shown), say: (text) => said.push(text), lock: () => {} },
  );
  await popup.act("purchase");
  assert.equal(said.at(-1), statusLabel({ kind: "unknown" }, true));
  assert.equal(controls.canPurchase, false);
  await popup.act("open");
  assert.equal(said.at(-1), statusLabel({ kind: "unavailable" }, true));
});

void test("the first available product is checked without waiting for a redraw", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const shown = [];
  const watch = new PageWatch(
    { url: () => productUrl, read: () => book },
    { consented: async () => true, check: async () => observed, unmark: async () => {} },
    { show: (text) => shown.push(text), clear: () => {} },
    () => () => {},
  );
  await watch.refresh();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(shown, [statusLabel(observed, false)]);
});
void test("a product page shows an answer only while it still shows the page that asked", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const first = "https://www.amazon.co.jp/dp/4000000000";
  const page = { href: first, url: () => page.href, read: () => ({ title: "本" }) };
  const answer = Promise.withResolvers();
  const shown = [];
  const watch = new PageWatch(
    page,
    { consented: async () => true, check: () => answer.promise, unmark: async () => {} },
    { show: (text) => shown.push(text), clear: () => {} },
    () => () => {},
  );
  await watch.refresh();
  t.mock.timers.tick(375);
  page.href = "https://www.amazon.co.jp/dp/4000000001";
  answer.resolve(observed);
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(shown, []);
  watch.showRecheck(first, observed);
  assert.deepEqual(shown, []);
  watch.showRecheck(page.href, observed);
  assert.deepEqual(shown, [statusLabel(observed, true)]);
});

void test("automatic and manual page checks show the wish on a separate line from ownership", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = { href: productUrl, url: () => page.href, read: () => book };
  let reply = { ...observed, ownership: "unowned" };
  const shown = [];
  const watch = new PageWatch(
    page,
    { consented: async () => true, check: async () => reply, unmark: async () => {} },
    { show: (text, duration) => shown.push([text, duration]), clear: () => {} },
    () => () => {},
  );
  await watch.refresh();
  t.mock.timers.tick(375);
  await settle();
  assert.deepEqual(shown, []);

  watch.showRecheck(page.href, reply);
  assert.deepEqual(shown.splice(0), [["未所持", 6500]]);
  for (const [answer, expected] of [
    [observation("sameEdition", false, { otherWanted: true }), "所持\n別版が欲しい"],
    [observation("otherEdition", true), "欲しい\n別版所持"],
    [
      observation("unknownEdition", false, { unknownWish: true }),
      "所持（版不明）\n欲しい（版不明）",
    ],
    [
      observation("otherEdition", false, { otherOwned: ["初版"], otherWanted: ["第2版"] }),
      "初版：所持\n第2版：欲しい",
    ],
  ]) {
    page.href = `${productUrl}?edition=${encodeURIComponent(expected)}`;
    reply = answer;
    watch.schedule();
    t.mock.timers.tick(375);
    await settle();
    watch.showRecheck(page.href, reply);
    assert.deepEqual(
      shown.splice(0),
      [
        [expected, 4500],
        [expected, 6500],
      ],
      expected,
    );
  }
});

void test("a late automatic check cannot replace the user's newer recheck", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const answer = Promise.withResolvers();
  const shown = [];
  const watch = new PageWatch(
    { url: () => productUrl, read: () => book },
    { consented: async () => true, check: () => answer.promise, unmark: async () => {} },
    { show: (text) => shown.push(text), clear: () => {} },
    () => () => {},
  );
  await watch.refresh();
  t.mock.timers.tick(375);
  watch.showRecheck(productUrl, observed);
  answer.resolve(observation("unowned", true));
  await settle();
  assert.deepEqual(shown, ["所持"]);
});

void test("the opening status check does not overwrite a pairing the user started", async () => {
  const status = Promise.withResolvers();
  const said = [];
  const options = new Options(
    {
      status: () => status.promise,
      pair: async () => ({ kind: "saved" }),
      disconnect: async () => ({ kind: "saved" }),
    },
    {
      permission: async () => "prompt",
      select: async () => ({ kind: "selected", grantId: "id" }),
      restore: async () => "granted",
    },
    agreed(),
    optionsView(said),
  );
  const opening = options.open();
  // Let the opening check reach the worker before the user starts pairing.
  await new Promise((resolve) => setImmediate(resolve));
  await options.pair();
  const paired = said.at(-1);
  status.resolve({ configured: undefined, state: "unknown" });
  await opening;
  assert.equal(said.at(-1), paired);
});

void test("a folder allowed again no longer asks for the permission while the connection is checked", async () => {
  const answers = [{ configured: "https://vault.localhost", state: "unknown" }];
  const checked = Promise.withResolvers();
  const said = [];
  const shown = {};
  const options = new Options(
    {
      status: async () => answers.shift() ?? checked.promise,
      pair: async () => ({ kind: "saved" }),
      disconnect: async () => ({ kind: "saved" }),
    },
    {
      permission: async () => "prompt",
      select: async () => ({ kind: "cancelled" }),
      restore: async () => "granted",
    },
    agreed(),
    optionsView(said, shown),
  );
  await options.open();
  assert.equal(shown.allow, true);
  const asked = said.at(-1);
  const allowing = options.allow();
  await settle();
  assert.equal(shown.allow, false);
  assert.notEqual(said.at(-1), asked);
  checked.resolve({ configured: "https://vault.localhost", state: "paired" });
  await allowing;
  assert.equal(said.at(-1), "ペアリング済みです。");
});
