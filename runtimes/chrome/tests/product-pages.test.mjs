import assert from "node:assert/strict";
import test from "node:test";
import { productParts, siteOf, sites } from "../../../libs/book-products/sites.ts";
import manifest from "../manifest.json" with { type: "json" };
import { offerRecheck } from "../src/adapters/context-menu.ts";

// Product addresses as each store links them: with and without a title slug, with tracking suffixes,
// for paper books and Kindle editions alike.
const productPages = {
  Amazon: [
    "https://www.amazon.co.jp/吾輩は猫である-新潮文庫-夏目-漱石/dp/4101010013/ref=sr_1_1?keywords=夏目漱石",
    "https://www.amazon.co.jp/dp/4101010013",
    "https://www.amazon.co.jp/吾輩は猫である-夏目漱石-ebook/dp/B009IXKZ8K",
    "https://www.amazon.co.jp/gp/product/B009IXKZ8K?psc=1",
  ],
  楽天ブックス: [
    "https://books.rakuten.co.jp/rb/1610468/",
    "https://books.rakuten.co.jp/rb/1610468",
  ],
  バリューブックス: [
    "https://www.valuebooks.jp/吾輩は猫である-改版-新潮文庫-夏目漱石/bp/VS0046521720",
    "https://www.valuebooks.jp/bp/VS0046521720",
  ],
  BOOKOFF: [
    "https://shopping.bookoff.co.jp/used/0015830418",
    "https://shopping.bookoff.co.jp/new/0015830418",
  ],
};

// Pages of the same stores that show no single product, and addresses that only look like a store's.
const otherPages = [
  "https://www.amazon.co.jp/s?k=夏目漱石",
  "https://www.amazon.co.jp/gp/cart/view.html",
  "https://books.rakuten.co.jp/search?sitem=夏目漱石",
  "https://www.valuebooks.jp/search?keyword=夏目漱石",
  "https://shopping.bookoff.co.jp/search/keyword/夏目漱石",
  "http://www.amazon.co.jp/dp/4101010013",
  "https://www.amazon.co.jp.example.com/dp/4101010013",
  "https://books.rakuten.co.jp.example.com/rb/1610468/",
];

/** Chrome's match pattern for a literal HTTPS host, where `*` in the path stands for any text, even none. */
function matches(pattern, url) {
  const [, host, path] = /^https:\/\/([a-z0-9.-]+)(\/.*)$/.exec(pattern);
  const glob = path.split("*").map((part) => part.replace(/[.?+^$()[\]{}|\\]/g, "\\$&"));
  const { protocol, hostname, pathname, search } = new URL(url);
  return (
    protocol === "https:" &&
    hostname === host &&
    new RegExp(`^${glob.join(".*")}$`).test(pathname + search)
  );
}

const contentScriptMatches = manifest.content_scripts.flatMap((script) => script.matches);

/** The re-check menu as Chrome would create it on install, and the re-checks its clicks start. */
function recheckMenu() {
  const created = [];
  const listeners = {};
  const rechecks = [];
  globalThis.chrome = {
    runtime: { onInstalled: { addListener: (listener) => (listeners.installed = listener) } },
    contextMenus: {
      create: (item) => created.push(item),
      onClicked: { addListener: (listener) => (listeners.clicked = listener) },
    },
  };
  try {
    offerRecheck(async (tabId, pageUrl) => {
      rechecks.push([tabId, pageUrl]);
    });
    listeners.installed();
  } finally {
    delete globalThis.chrome;
  }
  const [item] = created;
  return {
    item,
    rechecks,
    click: (pageUrl, { menuItemId = item.id, tab = { id: 7 } } = {}) =>
      listeners.clicked({ menuItemId, pageUrl }, tab),
  };
}

void test("every product address of the four stores is read as its store's and offers the re-check", () => {
  const { item } = recheckMenu();
  assert.deepEqual(new Set(Object.keys(productPages)), new Set(sites.map((site) => site.name)));
  const stores = new Set();
  for (const site of sites) {
    const found = new Set();
    for (const url of productPages[site.name]) {
      assert.equal(new URL(url).origin, new URL(site.url).origin, url);
      found.add(siteOf(url));
      assert.ok(productParts(url)?.selector, url);
      assert.ok(
        site.patterns.some((pattern) => matches(pattern, url)),
        url,
      );
      assert.ok(
        item.documentUrlPatterns.some((pattern) => matches(pattern, url)),
        url,
      );
      // The re-check asks the page's content script, so it must run wherever the menu appears.
      assert.ok(
        contentScriptMatches.some((pattern) => matches(pattern, url)),
        url,
      );
    }
    assert.equal(found.size, 1, site.name);
    const [store] = found;
    assert.ok(store, site.name);
    stores.add(store);
  }
  assert.equal(stores.size, sites.length);
});

void test("pages without a product and look-alike addresses are neither read nor re-checked", () => {
  const menu = recheckMenu();
  for (const url of otherPages) {
    assert.equal(siteOf(url), undefined, url);
    assert.equal(productParts(url), undefined, url);
    menu.click(url);
  }
  assert.deepEqual(menu.rechecks, []);
});

void test("only this menu's click on a tab's product page re-checks that tab", () => {
  const menu = recheckMenu();
  const [url] = productPages.BOOKOFF;
  menu.click(url, { menuItemId: "another-extension-item" });
  // A click outside a tab, such as in a devtools window, has no tab ID.
  menu.click(url, { tab: {} });
  menu.click(url);
  assert.deepEqual(menu.rechecks, [[7, url]]);
});

void test("the extension reaches only the four stores, over HTTPS, with no other permission", () => {
  const hosts = new Set(sites.map((site) => new URL(site.url).hostname));
  const reached = new Set();
  for (const pattern of [...contentScriptMatches, ...sites.flatMap((site) => site.patterns)]) {
    const host = /^https:\/\/([a-z0-9.-]+)\//.exec(pattern)?.[1];
    assert.ok(host && hosts.has(host), pattern);
    reached.add(host);
  }
  assert.deepEqual(reached, hosts);
  assert.deepEqual(manifest.permissions, ["storage", "contextMenus"]);
  assert.equal(manifest.host_permissions, undefined);
  assert.equal(manifest.optional_host_permissions, undefined);
});
