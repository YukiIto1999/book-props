import assert from "node:assert/strict";
import test from "node:test";
import { shopSearches } from "../src/views/shop-searches.ts";

void test("書店の検索は、入力をそのまま各店の検索語として符号化し、空の入力では作らない", () => {
  const query = "a&b=c/d#e?f%g 設計";
  const searches = shopSearches(`  ${query}  `);
  assert.deepEqual(
    searches.map(({ name }) => name),
    ["Amazon", "楽天ブックス", "バリューブックス", "BOOKOFF"],
  );
  const parameters = {
    Amazon: ["www.amazon.co.jp", "/s", "k"],
    楽天ブックス: ["books.rakuten.co.jp", "/search", "sitem"],
    バリューブックス: ["www.valuebooks.jp", "/search", "keyword"],
  };
  for (const { name, url } of searches) {
    const parsed = new URL(url);
    assert.equal(parsed.protocol, "https:");
    assert.equal(parsed.hash, "");
    if (name === "BOOKOFF") {
      assert.equal(parsed.host, "shopping.bookoff.co.jp");
      assert.ok(parsed.pathname.startsWith("/search/keyword/"));
      assert.equal(parsed.search, "");
      assert.equal(decodeURIComponent(parsed.pathname.slice("/search/keyword/".length)), query);
    } else {
      const [host, pathname, parameter] = parameters[name];
      assert.deepEqual(
        [parsed.host, parsed.pathname, [...parsed.searchParams.keys()]],
        [host, pathname, [parameter]],
      );
      assert.equal(parsed.searchParams.get(parameter), query);
    }
  }
  assert.deepEqual(shopSearches("   "), []);
  assert.deepEqual(
    shopSearches("..").map(({ name }) => name),
    ["Amazon", "楽天ブックス", "バリューブックス"],
  );
});
