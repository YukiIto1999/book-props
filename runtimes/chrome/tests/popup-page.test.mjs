import assert from "node:assert/strict";
import test from "node:test";
import { pageChanged } from "../src/extension/outcomes.ts";
import { isPageKey } from "../src/extension/page-key.ts";
import { Popup } from "../src/extension/popup.ts";
import { statusLabel } from "../src/extension/status.ts";
import { book, observed, productUrl, stubWorker } from "./page-stubs.mjs";

const other = { title: "坊っちゃん", authors: ["夏目漱石"], isbns: ["9784101010021"] };

// A popup that reaches the stub worker as the popup's messages reach the real one.
function popupOver(worker) {
  const shown = { said: [] };
  const popup = new Popup(
    {
      inspect: () => worker.operations.inspect(),
      request: (action, page) =>
        action === "open"
          ? worker.operations.open(page)
          : action === "reconcile" || action === "forget"
            ? worker.operations[action]()
            : worker.operations.change(action, page),
    },
    { permission: async () => undefined },
    {
      render: (controls) => (shown.controls = controls),
      say: (text) => shown.said.push(text),
      lock: () => {},
    },
  );
  return { popup, shown };
}

void test("an action on a book the tab no longer shows writes nothing and shows the tab's book", async () => {
  for (const [label, act] of [
    ["purchase", (popup) => popup.act("purchase")],
    ["setWish", (popup) => popup.toggleWish()],
    ["open", (popup) => popup.act("open")],
  ]) {
    const worker = stubWorker({ reply: observed("unowned", false) });
    const { popup, shown } = popupOver(worker);
    await popup.refresh();
    assert.equal(shown.controls.title, book.title, label);

    // The same tab now shows another book, as after a move within the page or a redraw of its product.
    worker.tab.active = { tabId: 1, url: `${productUrl}?variant`, product: other };
    worker.sent.length = 0;
    await act(popup);
    assert.equal(worker.saves.length, 0, label);
    assert.deepEqual(worker.sent, ["inspect"], label);
    assert.equal(shown.said.at(-1), statusLabel(pageChanged, true), label);
    assert.equal(shown.controls.title, other.title, label);
  }
});

void test("an action on the book the popup shows still runs", async () => {
  const reply = observed("unowned", true);
  const worker = stubWorker({ reply });
  const { popup, shown } = popupOver(worker);
  await popup.refresh();
  Object.assign(reply, observed("sameEdition", false));
  await popup.act("purchase");
  assert.equal(worker.saves.length, 1);
  assert.equal(shown.said.at(-1), "Vaultに保存しました。\n所持");
  assert.equal(shown.controls.canWish, false);

  worker.sent.length = 0;
  await popup.act("open");
  assert.deepEqual(worker.sent.slice(0, 1), ["open"]);
});

void test("a wish the Vault already holds is shown as wanted, not as saved", async () => {
  const reply = observed("unowned", false);
  const worker = stubWorker({ reply, changed: observed("unowned", true) });
  const { popup, shown } = popupOver(worker);
  await popup.refresh();
  reply.wanted = true;
  await popup.toggleWish();
  assert.equal(worker.saves.length, 1);
  assert.equal(shown.said.at(-1), "欲しい");
  assert.equal(shown.controls.wishLabel, "購入希望を解除");
});

void test("the popup clears only a viewed wish, and never wishes for an owned edition", async () => {
  for (const [reply, expected, action] of [
    [observed("sameEdition", false, { otherOwned: true }), "所持\n別版も所持", undefined],
    [observed("unowned", true, { otherWanted: true }), "欲しい\n別版も欲しい", "clearWish"],
    [observed("otherEdition", true), "欲しい\n別版所持", "clearWish"],
    [observed("unowned", false, { unspecifiedWish: true }), "欲しい（版未指定）", "setWish"],
    [observed("unowned", false, { unknownWish: true }), "欲しい（版不明）", "setWish"],
    [observed("unowned", false, { otherWanted: true }), "別版が欲しい", "setWish"],
  ]) {
    const worker = stubWorker({ reply });
    const { popup, shown } = popupOver(worker);
    await popup.refresh();
    assert.equal(shown.said.at(-1), expected);
    assert.equal(shown.controls.canWish, Boolean(action));
    assert.equal(
      shown.controls.wishLabel,
      action === "clearWish" ? "購入希望を解除" : "欲しい本に追加",
    );
    await popup.toggleWish();
    assert.deepEqual(
      worker.saves.map((save) => save.action),
      action ? [action] : [],
    );
  }
});

void test("a newer check replaces an obsolete wish reply in both the popup and its action", async () => {
  const worker = stubWorker({
    reply: observed("unowned", false),
    changed: observed("unowned", true),
  });
  const { popup, shown } = popupOver(worker);
  await popup.refresh();
  await popup.toggleWish();
  assert.equal(shown.said.at(-1), "未所持");
  assert.equal(shown.controls.wishLabel, "欲しい本に追加");
});

void test("an unreadable note offers repair rather than a new wish or an unowned verdict", async () => {
  const { popup, shown } = popupOver(stubWorker({ reply: { kind: "unreadable" } }));
  await popup.refresh();
  assert.match(shown.said.at(-1), /^確認不可\n.*修正/u);
  assert.equal(shown.controls.openLabel, "Obsidianで記録を確認");
  assert.equal(shown.controls.canOpen, true);
  assert.equal(shown.controls.canWish, false);
  assert.equal(shown.controls.canPurchase, false);
});

void test("another active tab, or a page name that is missing or malformed, counts as a changed page", async () => {
  const worker = stubWorker({ reply: observed("unowned", false) });
  const shownKey = await worker.key();
  // Another tab showing the very same book is still another page.
  worker.tab.active = { ...worker.tab.active, tabId: 2 };
  assert.deepEqual(await worker.operations.change("purchase", shownKey), pageChanged);
  assert.deepEqual(await worker.operations.open(shownKey), pageChanged);
  assert.deepEqual(await worker.operations.change("setWish", undefined), pageChanged);
  assert.equal(worker.saves.length, 0);
  assert.deepEqual(worker.sent, []);

  assert.equal(isPageKey(shownKey), true);
  for (const malformed of [undefined, "", "page", shownKey.toUpperCase(), `${shownKey}0`, 1])
    assert.equal(isPageKey(malformed), false);
});
