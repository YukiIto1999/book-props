import assert from "node:assert/strict";
import test from "node:test";
import { decodePageState } from "../src/adapters/wire.ts";
import { badgeFor } from "../src/extension/badge.ts";
import { consentRequired } from "../src/extension/outcomes.ts";
import { PageWatch } from "../src/extension/page-watch.ts";
import { Popup } from "../src/extension/popup.ts";
import { statusLabel } from "../src/extension/status.ts";
import { markIcon } from "../src/views/toolbar-dot.ts";
import { book, observed, productUrl, settle, stubWorker as worker, until } from "./page-stubs.mjs";

void test("a saved change marks its tab from a check afterwards, unless the tab or consent moved on meanwhile", async () => {
  // Nothing newer: the check after the save marks the tab.
  const kept = worker();
  kept.tones.set(1, "wanted");
  const purchase = kept.operations.change("purchase", await kept.key());
  await until(() => kept.saves.length);
  kept.saves[0].resolve({ kind: "saved" });
  await until(() => kept.answers.length);
  kept.answers[0].resolve(observed("sameEdition", false, { otherWanted: true }));
  assert.deepEqual(await purchase, { kind: "saved" });
  assert.equal(kept.tones.get(1), "owned");

  // The page moves off the book while the save is on its way.
  const moved = worker();
  moved.tones.set(1, "wanted");
  const wish = moved.operations.change("setWish", await moved.key());
  await until(() => moved.saves.length);
  await moved.operations.unmark(1);
  moved.saves[0].resolve({ kind: "saved" });
  await settle();
  assert.equal(moved.answers.length, 0);
  assert.deepEqual(await wish, { kind: "saved" });
  assert.equal(moved.tones.has(1), false);

  // The tab goes to another page while the save is on its way.
  const left = worker();
  const unwish = left.operations.change("clearWish", await left.key());
  await until(() => left.saves.length);
  left.leave(1);
  left.saves[0].resolve({ kind: "saved" });
  assert.deepEqual(await unwish, { kind: "saved" });
  assert.equal(left.answers.length, 0);

  // Consent is withdrawn while the save is on its way, and the marks are cleared.
  const withdrawn = worker();
  withdrawn.tones.set(1, "wanted");
  const bought = withdrawn.operations.change("purchase", await withdrawn.key());
  await until(() => withdrawn.saves.length);
  withdrawn.consent.agreed = false;
  await withdrawn.operations.consentChanged();
  withdrawn.saves[0].resolve({ kind: "replayed" });
  await settle();
  assert.equal(withdrawn.answers.length, 0);
  assert.deepEqual(await bought, { kind: "replayed" });
  assert.deepEqual([...withdrawn.tones], []);

  // Even before the withdrawal's notice clears the marks, nothing more is asked of the Vault.
  const unnoticed = worker();
  const cleared = unnoticed.operations.change("clearWish", await unnoticed.key());
  await until(() => unnoticed.saves.length);
  unnoticed.consent.agreed = false;
  unnoticed.saves[0].resolve({ kind: "saved" });
  await settle();
  assert.equal(unnoticed.answers.length, 0);
  assert.deepEqual(await cleared, { kind: "saved" });
});

void test("the dot says ownership before a wish, grey for an undetermined book, and nothing for a book neither owned nor wanted", () => {
  const inferred = { inference: { of: "book", evidence: ["title", "authors"] } };
  const cases = [
    [observed("sameEdition", false), "owned", "所持"],
    [observed("sameEdition", false, { otherWanted: true }), "owned", "所持\n別版が欲しい"],
    [observed("otherEdition", false), "ownedUnconfirmed", "別版所持"],
    [observed("otherEdition", true), "ownedUnconfirmed", "欲しい\n別版所持"],
    [
      observed("unknownEdition", false, { unknownWish: true }),
      "ownedUnconfirmed",
      "所持（版不明）\n欲しい（版不明）",
    ],
    [observed("unowned", true), "wanted", "欲しい"],
    [observed("unowned", false, { unknownWish: true }), "wanted", "欲しい（版不明）"],
    [observed("unowned", false, { unspecifiedWish: true }), "wanted", "欲しい（版未指定）"],
    [observed("unowned", false, { otherWanted: true }), "wanted", "別版が欲しい"],
    [observed("unowned", false), undefined],
    // An inferred match keeps its colour; only the tooltip tells it from an identified one.
    [observed("sameEdition", false, inferred), "owned", "所持\n書名・著者から本を推定"],
    [observed("unowned", false, inferred), undefined],
    [observed("undetermined", false), "unchecked", "判定不能"],
    [
      observed("undetermined", false, { otherOwned: true, otherWanted: true }),
      "unchecked",
      "判定不能\n候補に所持本あり\n候補に欲しい本あり",
    ],
    [
      observed("undetermined", false, { otherOwned: true }),
      "unchecked",
      "判定不能\n候補に所持本あり",
    ],
    [
      observed("undetermined", false, { otherWanted: true }),
      "unchecked",
      "判定不能\n候補に欲しい本あり",
    ],
    [{ kind: "unreadable" }, "unchecked"],
    [{ kind: "unavailable" }, "unchecked"],
    [{ kind: "unauthorized" }, "unchecked"],
    [{ kind: "needsInput" }, "unchecked"],
    [consentRequired, undefined],
  ];
  for (const [reply, tone, label] of cases) {
    const badge = badgeFor(reply);
    assert.equal(badge?.tone, tone, JSON.stringify(reply));
    if (tone) {
      const text = typeof label === "string" ? label : statusLabel(reply, true);
      assert.equal(badge.title, `Book Props：${text}`);
    }
  }
});

void test("each tone draws its own colour, cut free from the glyph by a transparent ring", () => {
  const opaque = (size) => new Uint8ClampedArray(size * size * 4).fill(255);
  const pixel = (icon, size, x, y) => [
    ...icon.subarray((y * size + x) * 4, (y * size + x) * 4 + 4),
  ];
  const colours = {
    owned: [0x1e, 0x8e, 0x3e],
    ownedUnconfirmed: [0xf2, 0x99, 0x00],
    wanted: [0x1a, 0x73, 0xe8],
    unchecked: [0x80, 0x86, 0x8b],
  };
  for (const [tone, colour] of Object.entries(colours)) {
    const small = markIcon(opaque(16), tone);
    assert.deepEqual(pixel(small, 16, 12, 12), [...colour, 255], tone);
    // The 16-pixel dot is a crisp seven-pixel circle: full in its middle row, absent from its corner.
    assert.deepEqual(pixel(small, 16, 9, 12), [...colour, 255]);
    assert.equal(pixel(small, 16, 8, 12)[3], 0);
    assert.equal(pixel(small, 16, 15, 9)[3], 0);
    assert.deepEqual(pixel(small, 16, 2, 2), [255, 255, 255, 255]);

    const large = markIcon(opaque(32), tone);
    assert.deepEqual(pixel(large, 32, 24, 24), [...colour, 255]);
    assert.equal(pixel(large, 32, 17, 25)[3], 0);
    assert.deepEqual(pixel(large, 32, 4, 4), [255, 255, 255, 255]);
  }
});

void test("a check marks its tab, and an answer that a move off the book or another page overtook marks nothing", async () => {
  const { operations, tones, answers, leave } = worker();
  const checked = operations.check(book, 1);
  await settle();
  answers[0].resolve(observed("sameEdition", false));
  await checked;
  assert.equal(tones.get(1), "owned");

  // The page moves off the book while the next answer is on its way.
  const late = operations.check(book, 1);
  await settle();
  await operations.unmark(1);
  answers[1].resolve(observed("unowned", true));
  await late;
  assert.equal(tones.has(1), false);

  // The tab goes to another page while the next answer is on its way.
  const stale = operations.check(book, 1);
  await settle();
  leave(1);
  answers[2].resolve(observed("unowned", true));
  await stale;
  assert.equal(tones.has(1), false);

  // A newer check of the same page wins over an older one that answers last.
  const older = operations.check(book, 1);
  const newer = operations.check(book, 1);
  await settle();
  answers[4].resolve(observed("sameEdition", false));
  await newer;
  answers[3].resolve(observed("unowned", true));
  await older;
  assert.equal(tones.get(1), "owned");
});

void test("withdrawing consent removes every dot and drops answers still on their way", async () => {
  const { operations, tones, answers, consent } = worker();
  const first = operations.check(book, 1);
  await settle();
  answers[0].resolve(observed("unowned", true));
  await first;
  const second = operations.check(book, 2);
  await settle();
  assert.equal(tones.get(1), "wanted");

  // Consent given again changes nothing; a withdrawal clears every tab.
  await operations.consentChanged();
  assert.equal(tones.get(1), "wanted");
  consent.agreed = false;
  await operations.consentChanged();
  answers[1].resolve(observed("sameEdition", false));
  await second;
  assert.deepEqual([...tones], []);
});

void test("the popup's check marks the active tab, and a tab without a book loses its dot", async () => {
  const { operations, tones, answers } = worker();
  const inspected = operations.inspect();
  await settle();
  answers[0].resolve(observed("otherEdition", true));
  const state = await inspected;
  assert.equal(tones.get(1), "ownedUnconfirmed");
  // Only the title and authors reach the popup.
  assert.deepEqual(state.book, { title: book.title, authors: book.authors });

  const bare = worker({ active: { tabId: 1, url: productUrl } });
  bare.tones.set(1, "owned");
  const blank = await bare.operations.inspect();
  assert.equal(bare.tones.has(1), false);
  assert.equal("book" in blank, false);
});

void test("a page that moves within itself off the book it checked takes its dot away", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const sent = [];
  const page = { href: productUrl, book, url: () => page.href, read: () => page.book };
  const watch = new PageWatch(
    page,
    {
      consented: async () => true,
      check: async () => (sent.push("check"), observed("sameEdition", false)),
      unmark: async () => void sent.push("unmark"),
    },
    { show: () => {}, clear: () => {} },
    () => () => {},
  );
  await watch.refresh();
  t.mock.timers.tick(375);
  await settle();
  page.href = "https://www.amazon.co.jp/s?k=猫";
  watch.schedule();
  t.mock.timers.tick(375);
  await settle();
  // Nothing more to take away until the page checks a book again.
  page.href = "https://www.amazon.co.jp/dp/4000000001";
  page.book = undefined;
  watch.schedule();
  t.mock.timers.tick(375);
  await settle();
  assert.deepEqual(sent, ["check", "unmark"]);
});

void test("a page whose reading shows no book leaves taking its dot away to the worker", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const sent = [];
  const shown = [];
  const page = { href: productUrl, book, url: () => page.href, read: () => page.book };
  // The worker reads no book from the first reading and takes the tab's mark away itself.
  const replies = [undefined, observed("sameEdition", false)];
  const watch = new PageWatch(
    page,
    {
      consented: async () => true,
      check: async () => (sent.push("check"), replies.shift()),
      unmark: async () => void sent.push("unmark"),
    },
    { show: (text) => shown.push(text), clear: () => {} },
    () => () => {},
  );
  await watch.refresh();
  await settle();
  assert.deepEqual(shown, []);
  page.href = "https://www.amazon.co.jp/s?k=猫";
  watch.schedule();
  t.mock.timers.tick(375);
  await settle();
  assert.deepEqual(sent, ["check"]);
  // A book the page checks again can still lose its dot when the page moves off it.
  page.href = productUrl;
  watch.schedule();
  t.mock.timers.tick(375);
  await settle();
  page.href = "https://www.amazon.co.jp/s?k=犬";
  watch.schedule();
  t.mock.timers.tick(375);
  await settle();
  assert.deepEqual(sent, ["check", "check", "unmark"]);
  assert.deepEqual(shown, ["所持"]);
});

void test("the popup shows the open book's title and authors only when the page shows a book", async () => {
  let controls;
  let state;
  const popup = new Popup(
    { inspect: async () => state, request: async () => ({ kind: "saved" }) },
    { permission: async () => undefined },
    { render: (shown) => (controls = shown), say: () => {}, lock: () => {} },
  );
  const heading = () => [controls.title, controls.authors];

  state = decodePageState({
    supported: true,
    book: { title: book.title, authors: ["夏目漱石", "編者"] },
    pending: false,
    reply: observed("unowned", false),
  });
  await popup.refresh();
  assert.deepEqual(heading(), [book.title, "夏目漱石、編者"]);

  state = { supported: true, pending: false, reply: { kind: "unavailable" } };
  await popup.refresh();
  assert.deepEqual(heading(), ["", ""]);
  // Without a book, purchase and wish stay off while opening Obsidian stays available for manual entry.
  assert.deepEqual(
    [controls.canPurchase, controls.canWish, controls.canOpen],
    [false, false, true],
  );

  state = { supported: false, book: { title: book.title }, pending: false, reply: consentRequired };
  await popup.refresh();
  assert.deepEqual(heading(), ["", ""]);
});
