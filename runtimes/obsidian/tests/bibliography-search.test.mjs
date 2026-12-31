import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { readFileSync } from "node:fs";
import https from "node:https";
import { syncBuiltinESMExports } from "node:module";
import { Readable } from "node:stream";
import test, { mock } from "node:test";
import { bibliographySources } from "../src/adapters/bibliography-sources.ts";
import { core } from "./core.mjs";

// Obsidian runs the plugin in a window, whose timers the pacer uses; Node's global object stands in for it.
globalThis.window ??= globalThis;

const isbn = "9784569857152";
const fixture = (name) => readFileSync(new URL(`./fixtures/ndl/${name}.xml`, import.meta.url));
const answer = fixture(`isbn-${isbn}`);
const tooMany = fixture("too-many-requests");
const settle = () => new Promise((resolve) => setImmediate(resolve));

/**
 * 国立国会図書館サーチの代わりに、問い合わせを受けたまま、`respond`を呼ぶまで答えない。
 * 時間は偽物で、`elapse`までに期限が来た`AbortSignal.timeout`だけが中止される。
 * 問い合わせの間をあける待ちも偽の時計で進める。
 */
function slowNdl(t) {
  const deadlines = [];
  const asked = [];
  t.mock.timers.enable({ apis: ["setTimeout", "Date"], now: 0 });
  t.mock.method(AbortSignal, "timeout", (ms) => {
    const deadline = new AbortController();
    deadlines.push({ ms, deadline });
    return deadline.signal;
  });
  t.mock.method(https, "get", (url, options, callback) => {
    const request = new EventEmitter();
    options.signal.addEventListener("abort", () => request.emit("error", options.signal.reason), {
      once: true,
    });
    asked.push({
      url: new URL(url),
      agent: options.headers["User-Agent"],
      respond(statusCode = 200, body = answer) {
        if (options.signal.aborted) return;
        const response = Readable.from([body]);
        Object.assign(response, { statusCode, headers: {} });
        callback(response);
      },
    });
    return request;
  });
  syncBuiltinESMExports();
  t.after(() => {
    mock.restoreAll();
    syncBuiltinESMExports();
  });
  return {
    asked,
    elapse(ms) {
      for (const { ms: limit, deadline } of deadlines)
        if (limit <= ms) deadline.abort(new DOMException("timed out", "TimeoutError"));
    },
    tick(ms) {
      t.mock.timers.tick(ms);
    },
  };
}

void test("初めて調べるISBNに国立国会図書館サーチが45秒かかっても、画面からの検索は答えを待つ", async (t) => {
  const ndl = slowNdl(t);
  const found = bibliographySources(core).search("isbn", isbn, new AbortController().signal);
  await settle();
  assert.equal(ndl.asked.length, 1);
  assert.equal(ndl.asked[0].url.searchParams.get("isbn"), isbn);
  // 2026-11-29に測った、キャッシュにないISBNへの応答は2秒から45秒かかった。
  ndl.elapse(45_000);
  ndl.asked[0].respond();
  const outcome = await found;
  assert.equal(outcome.kind, "found");
  assert.deepEqual(
    outcome.candidates.map(({ title }) => title),
    ["夜廻三"],
  );
});

void test("検索候補は書名に含まれる巻次と部編名を重ねず、個別の値も登録に渡す", async (t) => {
  const ndl = slowNdl(t);
  const found = bibliographySources(core).search("isbn", isbn, new AbortController().signal);
  await settle();
  const xml = answer
    .toString()
    .replace(
      "</dc:title>",
      " 2 : 応用編</dc:title><dcndl:volume>2</dcndl:volume><dcndl:volumeTitle>応用編</dcndl:volumeTitle>",
    );
  ndl.asked[0].respond(200, Buffer.from(xml));
  const outcome = await found;
  assert.equal(outcome.kind, "found");
  const [candidate] = outcome.candidates;
  assert.equal(candidate.title, "夜廻三 2 : 応用編");
  assert.equal(candidate.volume, "2");
  assert.equal(candidate.partTitle, "応用編");
});

void test("著者が登録できる人数より多い書誌も、先頭の24人で登録画面の候補になる", async (t) => {
  const ndl = slowNdl(t);
  const found = bibliographySources(core).search("isbn", isbn, new AbortController().signal);
  await settle();
  const people = Array.from({ length: 30 }, (_, index) => `寄稿者${index}`);
  const creators = people.map((name) => `<dc:creator>${name}</dc:creator>`).join("");
  const xml = answer.toString().replace(/<dc:creator>.*<\/dc:creator>/s, creators);
  ndl.asked[0].respond(200, Buffer.from(xml));
  const outcome = await found;
  assert.equal(outcome.kind, "found");
  assert.deepEqual(
    outcome.candidates.map(({ authors }) => authors),
    [people.slice(0, 24)],
  );
});

void test("待っている検索は、画面を閉じると答えを待たずにやめる", async (t) => {
  const ndl = slowNdl(t);
  const closing = new AbortController();
  const found = bibliographySources(core).search("isbn", isbn, closing.signal);
  await settle();
  closing.abort();
  await assert.rejects(found, { name: "AbortError" });
  ndl.asked[0].respond();
});

void test("画面からの検索は、登録後の照会に答えが届き、2秒あけてから送る", async (t) => {
  const ndl = slowNdl(t);
  const sources = bibliographySources(core);
  const signal = new AbortController().signal;
  const states = [];
  const looked = sources.record(isbn, signal);
  await settle();
  const found = sources.search("isbn", isbn, signal, (state) => states.push(state));
  await settle();
  // 照会に答えが届くまでは、画面からの検索は順番を待つ。
  assert.equal(ndl.asked.length, 1);
  assert.match(ndl.asked[0].agent, /after registration/);
  assert.deepEqual(states, []);
  ndl.asked[0].respond();
  assert.ok(await looked);
  ndl.tick(1999);
  await settle();
  assert.equal(ndl.asked.length, 1);
  ndl.tick(1);
  await settle();
  assert.equal(ndl.asked.length, 2);
  assert.match(ndl.asked[1].agent, /interactive/);
  assert.deepEqual(states, ["asking"]);
  ndl.asked[1].respond();
  assert.equal((await found).kind, "found");
});

void test("混み合っていると断られたら、画面からの検索は5秒待って一度だけ問い直し、それでも断られれば混み合っていると答える", async (t) => {
  const ndl = slowNdl(t);
  const states = [];
  const found = bibliographySources(core).search(
    "isbn",
    isbn,
    new AbortController().signal,
    (state) => states.push(state),
  );
  await settle();
  ndl.asked[0].respond(429, tooMany);
  await settle();
  assert.deepEqual(states, ["asking", "busy"]);
  ndl.tick(5000);
  await settle();
  assert.equal(ndl.asked.length, 2);
  // 国立国会図書館サーチは、同時アクセス数の上限を本文だけで知らせることもある。
  ndl.asked[1].respond(200, tooMany);
  assert.deepEqual(await found, { kind: "busy" });
  assert.deepEqual(states, ["asking", "busy", "asking"]);
  assert.equal(ndl.asked.length, 2);
});
