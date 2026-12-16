import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { readFileSync } from "node:fs";
import https from "node:https";
import { syncBuiltinESMExports } from "node:module";
import { Readable } from "node:stream";
import test, { mock } from "node:test";
import { bibliographySources } from "../src/adapters/bibliography-sources.ts";
import { core } from "./core.mjs";

globalThis.window ??= globalThis;

const isbn = "9784798186627";
const previous = "9784798124704";
const page = (value) =>
  readFileSync(new URL(`./fixtures/hanmoto/isbn-${value}.html`, import.meta.url), "utf8");
const revised = page(isbn);
const original = page(previous);
const oldAttribute = `data-book-old-edition="${previous}"`;
const oldDiv = `<div class="book-codes book-old-edition" ${oldAttribute}></div>`;
const oldSection = `<section class="book-excuse-section">${oldDiv}</section>`;
const hanmotoUrl = (value) => `https://www.hanmoto.com/bd/isbn/${value}`;
const settle = () => new Promise((resolve) => setImmediate(resolve));

function offline(t) {
  const requests = [];
  t.mock.method(https, "get", (url, options, callback) => {
    const request = new EventEmitter();
    options.signal.addEventListener("abort", () => request.emit("error", options.signal.reason), {
      once: true,
    });
    requests.push({
      url,
      respond(body, statusCode = 200, headers = {}) {
        const response = Readable.from([Buffer.from(body)]);
        Object.assign(response, { statusCode, headers });
        callback(response);
      },
      fail(reason) {
        request.emit("error", reason);
      },
    });
    return request;
  });
  syncBuiltinESMExports();
  t.after(() => {
    mock.restoreAll();
    syncBuiltinESMExports();
  });
  return requests;
}

for (const [label, html] of [
  ["書誌欄の旧版ISBN", revised],
  [
    "区切りのついた旧版ISBN",
    revised.replace(oldAttribute, 'data-book-old-edition="978-4-7981-2470-4"'),
  ],
]) {
  void test(`版元ドットコムの${label}をISBN-13にして返す`, async (t) => {
    const requests = offline(t);
    const found = bibliographySources(core).previousIsbn(isbn, new AbortController().signal);
    assert.equal(requests[0].url.href, hanmotoUrl(isbn));
    requests[0].respond(html);
    assert.equal(await found, previous);
    assert.equal(requests.length, 1);
  });
}

for (const [label, requested, html] of [
  ["旧版ISBN欄がない", previous, original],
  [
    "ページのISBN-13が異なる",
    isbn,
    revised.replace(`data-book-isbn13="${isbn}"`, `data-book-isbn13="${previous}"`),
  ],
  [
    "別のISBN欄もある",
    isbn,
    revised.replace(
      "</body>",
      `<section class="book-isbn-section"><div class="book-codes book-info-more" data-book-isbn13="${previous}"></div></section></body>`,
    ),
  ],
  ["ページにISBN-13の属性がない", isbn, revised.replace(`data-book-isbn13="${isbn}"`, "")],
  [
    "旧版ISBNのチェックディジットが違う",
    isbn,
    revised.replace(oldAttribute, 'data-book-old-edition="9784798124705"'),
  ],
  [
    "旧版ISBNが今の版と同じ",
    isbn,
    revised.replace(oldAttribute, `data-book-old-edition="${isbn}"`),
  ],
  ["旧版ISBN欄が複数ある", isbn, revised.replace("</body>", `${oldSection}</body>`)],
  [
    "旧版ISBNの属性が重複している",
    isbn,
    revised.replace(oldAttribute, `${oldAttribute} ${oldAttribute}`),
  ],
  [
    "旧版ISBNの属性に二つの番号がある",
    isbn,
    revised.replace(oldAttribute, `data-book-old-edition="${previous},9784873115658"`),
  ],
  ["明示された属性がなく表示用のISBNだけがある", isbn, revised.replace(oldAttribute, "")],
  [
    "推薦欄・コメント・スクリプト・テンプレートにだけ旧版らしい記述がある",
    previous,
    original.replace(
      "</body>",
      `<aside>${oldDiv}</aside><!-- ${oldSection} -->
      <script>const snippet = ${JSON.stringify(oldSection)};</script>
      <template>${oldSection}</template></body>`.replaceAll(previous, isbn),
    ),
  ],
]) {
  void test(`${label}ページからは旧版を確定しない`, async (t) => {
    const requests = offline(t);
    const found = bibliographySources(core).previousIsbn(requested, new AbortController().signal);
    requests[0].respond(html);
    assert.equal(await found, undefined);
  });
}

void test("日本の正規なISBN-13でない入力は版元ドットコムへ送らない", async (t) => {
  const requests = offline(t);
  const sources = bibliographySources(core);
  const { signal } = new AbortController();
  for (const value of ["9780201633610", "9784798186628", `${isbn}?extra=yes`]) {
    assert.equal(await sources.previousIsbn(value, signal), undefined);
  }
  assert.deepEqual(requests, []);
});

for (const status of [404, 302, 429, 503]) {
  void test(`版元ドットコムは${status}に応じて根拠なしまたは取得失敗にし、転送も再試行もしない`, async (t) => {
    const requests = offline(t);
    const found = bibliographySources(core).previousIsbn(isbn, new AbortController().signal);
    requests[0].respond(revised, status, { location: "https://example.invalid/elsewhere" });
    if (status === 404) assert.equal(await found, undefined);
    else await assert.rejects(found, /書誌の取得先が応答しませんでした/);
    assert.equal(requests.length, 1);
  });
}

void test("版元ドットコムに問い合わせられないときは、旧版がないという答えにしない", async (t) => {
  const requests = offline(t);
  const found = bibliographySources(core).previousIsbn(isbn, new AbortController().signal);
  const failure = new Error("connection lost");
  requests[0].fail(failure);
  await assert.rejects(found, (cause) => cause === failure);
});

void test("旧版の取得を中止したときは、旧版がないという答えにしない", async (t) => {
  const requests = offline(t);
  const sources = bibliographySources(core);
  const closing = new AbortController();
  const found = sources.previousIsbn(isbn, closing.signal);
  closing.abort();
  await assert.rejects(found, { name: "AbortError" });
  await assert.rejects(sources.previousIsbn(isbn, closing.signal), { name: "AbortError" });
  assert.equal(requests.length, 1);
});

void test("版元ドットコムには間をあけて送り、国立国会図書館サーチの応答は待たない", async (t) => {
  const requests = offline(t);
  t.mock.timers.enable({ apis: ["setTimeout", "Date"], now: 0 });
  const sources = bibliographySources(core);
  const { signal } = new AbortController();
  const ndl = sources.record(isbn, signal);
  const first = sources.previousIsbn(isbn, signal);
  const next = sources.previousIsbn(previous, signal);
  assert.deepEqual(
    requests.map(({ url }) => url.hostname),
    ["ndlsearch.ndl.go.jp", "www.hanmoto.com"],
  );
  requests[1].respond(revised);
  assert.equal(await first, previous);
  await settle();
  t.mock.timers.tick(1999);
  await settle();
  assert.equal(requests.length, 2);
  t.mock.timers.tick(1);
  await settle();
  assert.equal(requests[2].url.href, hanmotoUrl(previous));
  requests[2].respond(original);
  assert.equal(await next, undefined);
  requests[0].respond("", 503);
  await assert.rejects(ndl, /書誌の取得先が応答しませんでした/);
});
