import assert from "node:assert/strict";
import test from "node:test";
import { productAddress, productParts, siteOf, sites } from "../../../libs/book-products/sites.ts";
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
  ネットオフ: [
    "https://www.netoff.co.jp/detail/0014027587/",
    "https://www.netoff.co.jp/detail/0014027587?utm_source=x",
  ],
  紀伊國屋書店: [
    "https://www.kinokuniya.co.jp/f/dsg-01-9784101010014",
    "https://www.kinokuniya.co.jp/f/dsg-02-9780131103627",
    "https://www.kinokuniya.co.jp/f/dsg-08-EK-0100000",
  ],
  "BOOK☆WALKER": [
    "https://bookwalker.jp/de22a31ae8-7ba1-4228-98c7-96788d2f3a97/",
    "https://bookwalker.jp/de22a31ae8-7ba1-4228-98c7-96788d2f3a97?acode=x",
  ],
  駿河屋: [
    "https://www.suruga-ya.jp/product/detail/607543284",
    "https://www.suruga-ya.jp/product/detail/ZHORO97787?tenpo_cd=400438",
  ],
  日本の古本屋: ["https://www.kosho.or.jp/products/detail.php?product_id=608842102"],
  BOOTH: [
    "https://booth.pm/ja/items/7651608",
    "https://booth.pm/zh-tw/items/7651608",
    "https://karikariume.booth.pm/items/7651608",
    "https://karikariume.booth.pm/en/items/7651608?utm_source=pixiv",
  ],
  とらのあな: [
    "https://ecs.toranoana.jp/tora/ec/item/040030657484/",
    "https://ecs.toranoana.jp/joshi/ec/item/040031351862",
    "https://ec.toranoana.jp/tora_r/ec/item/040030657484/",
  ],
  メロンブックス: [
    "https://www.melonbooks.co.jp/detail/detail.php?product_id=2705845",
    "https://www.melonbooks.co.jp/detail/detail.php?adult_view=1&product_id=2705845",
  ],
};

// Pages of the same stores that show no single product, and addresses that only look like a store's.
const otherPages = [
  "https://www.amazon.co.jp/s?k=夏目漱石",
  "https://www.amazon.co.jp/gp/cart/view.html",
  "https://books.rakuten.co.jp/search?sitem=夏目漱石",
  "https://www.valuebooks.jp/search?keyword=夏目漱石",
  "https://shopping.bookoff.co.jp/search/keyword/夏目漱石",
  "https://www.netoff.co.jp/cmdtyallsearch/?word=夏目漱石",
  "https://bookwalker.jp/search/?word=夏目漱石",
  "https://bookwalker.jp/series/123580/list/",
  "https://member.bookwalker.jp/de22a31ae8-7ba1-4228-98c7-96788d2f3a97/",
  "https://www.kinokuniya.co.jp/f/dsg-04-4910000000000",
  "https://www.suruga-ya.jp/search?search_word=夏目漱石",
  "https://www.kosho.or.jp/products/list.php?mode=search&search_word=夏目漱石",
  "https://www.kosho.or.jp/products/detail.php",
  "https://booth.pm/ja/search/夏目漱石",
  "https://karikariume.booth.pm/",
  "https://ecs.toranoana.jp/tora/ec/app/catalog/list?searchWord=夏目漱石",
  "https://www.melonbooks.co.jp/detail/detail.php?product_id=",
  "https://www.melonbooks.co.jp/detail/detail.php?product_id=../1",
  "http://www.amazon.co.jp/dp/4101010013",
  "http://karikariume.booth.pm/items/7651608",
  "https://karikariume.booth.pm:8443/items/7651608",
  "https://user@karikariume.booth.pm/items/7651608",
  "https://fakebooth.pm/items/7651608",
  "https://booth.pm.example.com/ja/items/7651608",
  "https://ec.toranoana.jp.example.com/tora_r/ec/item/040030657484/",
  "https://www.amazon.co.jp.example.com/dp/4101010013",
  "https://books.rakuten.co.jp.example.com/rb/1610468/",
];

/** Chrome's match pattern over HTTPS: `*.` covers a host and its subdomains, `*` in the path any text, even none. */
function matches(pattern, url) {
  const [, host, path] = /^https:\/\/((?:\*\.)?[a-z0-9.-]+)(\/.*)$/.exec(pattern);
  const glob = path.split("*").map((part) => part.replace(/[.?+^$()[\]{}|\\]/g, "\\$&"));
  const { protocol, hostname, pathname, search } = new URL(url);
  return (
    protocol === "https:" &&
    (host.startsWith("*.") ? `.${hostname}`.endsWith(host.slice(1)) : hostname === host) &&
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

void test("every product address of each store is read as its store's and offers the re-check", () => {
  const { item } = recheckMenu();
  assert.deepEqual(new Set(Object.keys(productPages)), new Set(sites.map((site) => site.name)));
  const stores = new Set();
  for (const site of sites) {
    const found = new Set();
    for (const url of productPages[site.name]) {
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

void test("a product is fetched by its number alone, without what else its address carries", () => {
  for (const [url, address] of [
    [
      "https://books.rakuten.co.jp/rb/1610468/?scid=x#review",
      "https://books.rakuten.co.jp/rb/1610468/",
    ],
    [
      "https://www.melonbooks.co.jp/detail/detail.php?adult_view=1&product_id=2705845&x=1#top",
      "https://www.melonbooks.co.jp/detail/detail.php?product_id=2705845",
    ],
    [
      "https://karikariume.booth.pm/items/7651608?utm_source=pixiv",
      "https://karikariume.booth.pm/items/7651608",
    ],
  ]) {
    assert.equal(productAddress(url)?.href, address);
  }
  for (const url of otherPages) assert.equal(productAddress(url), undefined, url);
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

void test("the extension reaches only the supported stores, over HTTPS, with no other permission", () => {
  const hosts = new Set([
    "www.amazon.co.jp",
    "books.rakuten.co.jp",
    "www.valuebooks.jp",
    "shopping.bookoff.co.jp",
    "www.netoff.co.jp",
    "www.kinokuniya.co.jp",
    "bookwalker.jp",
    "www.suruga-ya.jp",
    "www.kosho.or.jp",
    "*.booth.pm",
    "ecs.toranoana.jp",
    "ec.toranoana.jp",
    "www.melonbooks.co.jp",
  ]);
  const reached = new Set();
  for (const pattern of [...contentScriptMatches, ...sites.flatMap((site) => site.patterns)]) {
    const host = /^https:\/\/((?:\*\.)?[a-z0-9.-]+)\//.exec(pattern)?.[1];
    assert.ok(host && hosts.has(host), pattern);
    reached.add(host);
  }
  assert.deepEqual(reached, hosts);
  assert.deepEqual(manifest.permissions, ["storage", "contextMenus"]);
  assert.equal(manifest.host_permissions, undefined);
  assert.equal(manifest.optional_host_permissions, undefined);
});
