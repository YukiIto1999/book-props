import assert from "node:assert/strict";
import test from "node:test";
import { shopSearches } from "../src/views/shop-searches.ts";

void test("書店の検索は、入力をそのまま各店の検索語として符号化し、空の入力では作らない", () => {
  const query = "a&b=c/d#e?f%g 設計";
  const searches = shopSearches(`  ${query}  `);
  assert.deepEqual(
    searches.map(({ name }) => name),
    [
      "Amazon",
      "楽天ブックス",
      "バリューブックス",
      "BOOKOFF",
      "ネットオフ",
      "紀伊國屋書店",
      "BOOK☆WALKER",
      "駿河屋",
      "日本の古本屋",
      "BOOTH",
      "とらのあな",
      "メロンブックス",
    ],
  );
  const parameters = {
    Amazon: ["www.amazon.co.jp", "/s", "k"],
    楽天ブックス: ["books.rakuten.co.jp", "/search", "sitem"],
    バリューブックス: ["www.valuebooks.jp", "/search", "keyword"],
    ネットオフ: ["www.netoff.co.jp", "/cmdtyallsearch/", "word"],
    紀伊國屋書店: [
      "www.kinokuniya.co.jp",
      "/disp/CSfDispListPage_001.jsp",
      "q",
      { qs: "true", ptk: "07" },
    ],
    "BOOK☆WALKER": ["bookwalker.jp", "/search/", "word"],
    駿河屋: ["www.suruga-ya.jp", "/search", "search_word", { category: "" }],
    日本の古本屋: ["www.kosho.or.jp", "/products/list.php", "search_word", { mode: "search" }],
    とらのあな: ["ecs.toranoana.jp", "/tora/ec/app/catalog/list", "searchWord"],
    メロンブックス: ["www.melonbooks.co.jp", "/search/search.php", "name"],
  };
  const paths = {
    BOOKOFF: ["shopping.bookoff.co.jp", "/search/keyword/"],
    BOOTH: ["booth.pm", "/ja/search/"],
  };
  for (const { name, url } of searches) {
    const parsed = new URL(url);
    assert.equal(parsed.protocol, "https:");
    assert.equal(parsed.hash, "");
    if (name in paths) {
      const [host, base] = paths[name];
      assert.equal(parsed.host, host);
      assert.ok(parsed.pathname.startsWith(base));
      assert.equal(parsed.search, "");
      assert.equal(decodeURIComponent(parsed.pathname.slice(base.length)), query);
    } else {
      const [host, pathname, parameter, fixed = {}] = parameters[name];
      assert.deepEqual([parsed.host, parsed.pathname], [host, pathname]);
      assert.deepEqual(Object.fromEntries(parsed.searchParams), { ...fixed, [parameter]: query });
    }
  }
  assert.deepEqual(shopSearches("   "), []);
  assert.deepEqual(
    shopSearches("..").map(({ name }) => name),
    Object.keys(parameters),
  );
});
