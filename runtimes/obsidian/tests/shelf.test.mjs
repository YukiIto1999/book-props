import assert from "node:assert/strict";
import test from "node:test";
import { emptyFilter, ShelfQuery } from "../src/catalog/shelf-query.ts";
import { editionDetails, editionName } from "../src/views/shelf-fields.ts";
import { editionSummary } from "../src/views/shelf-rows.ts";
import { core } from "./core.mjs";

const { calendarDate } = core;
// 本棚を開いて一度だけ問い合わせ、閉じる。
const withShelf = (entries, read) => {
  const shelf = ShelfQuery.open(core, entries);
  try {
    return read(shelf);
  } finally {
    shelf.close();
  }
};
const selectBooks = (entries, filter) =>
  withShelf(entries, (shelf) => shelf.select(filter).rows.map(({ entry }) => entry));
const shelfTags = (entries) => withShelf(entries, (shelf) => shelf.tags.map(({ name }) => name));

let serial = 0;
const edition = (fields = {}) => ({ id: `edition-${++serial}`, owned: true, isbns: [], ...fields });
const entry = (title, fields = {}) => ({
  path: `Books/${title}.md`,
  book: {
    id: `book-${++serial}`,
    title,
    authors: [],
    wanted: false,
    editions: [],
    appliedPurchases: [],
    ...fields,
  },
});
const titles = (entries, filter) =>
  selectBooks(entries, { ...emptyFilter, ...filter }).map(({ book }) => book.title);

void test("版の選択では、版名が同じ別の出版社の版と見分けられるように出版社も示す", () => {
  const north = edition({ label: "新装版", publisher: "北社", isbns: ["9784000000017"] });
  assert.equal(editionDetails(north, editionName(north, [north])), "北社、9784000000017");
});

void test("管理と本棚は照合と同じ名前で別版を区別し、アーカイブは現役の版の番号を使わない", () => {
  const archivedAt = "2026-11-01T00:00:00Z";
  const isbn = "9784000000017";
  const current = "9784569857152";
  const editions = [
    edition({ archivedAt }),
    edition({ label: " 新版 ", isbns: [isbn] }),
    edition({ label: "新版", owned: false, wanted: true }),
    edition({ archivedAt, label: "初版" }),
    edition({ label: "　" }),
    edition({ label: " 初版 " }),
    edition({ isbns: [current], owned: false }),
  ];
  const item = entry("版の区別", { editions });
  const { otherOwned, otherWanted } = core.inspect(
    JSON.stringify({ action: "inspect", books: [item.book], product: { isbns: [current] } }),
  );
  const names = editions.map((edition) => editionName(edition, editions));
  assert.deepEqual(names, [
    "アーカイブ版 1",
    isbn,
    "版 2",
    "アーカイブ版 2",
    "版 3",
    "初版",
    current,
  ]);
  assert.deepEqual(otherOwned, [names[1], names[4], names[5]]);
  assert.deepEqual(otherWanted, [names[2]]);
  assert.equal(editionDetails(editions[1], names[1]), "新版");

  const [{ editions: active }] = withShelf([item], (shelf) => shelf.select(emptyFilter).rows);
  const columns = new Set(["label"]);
  assert.deepEqual(
    active.map((edition) => editionSummary(edition, active, columns)),
    [`${isbn} · 所持`, "版 2 · 欲しい", "版 3 · 所持", "初版 · 所持", `${current} · 未所持`],
  );
  columns.add("isbn");
  assert.equal(editionSummary(active[0], active, columns), `ISBN ${isbn} · 所持`);
});

void test("購入希望と読書状態で絞ると、両方を満たす本だけが並び、所有は現役の版だけで判定する", () => {
  const entries = [
    entry("A 欲しい未読", { wanted: true, readingStatus: "unread" }),
    entry("B 欲しい読書中", { wanted: true, readingStatus: "reading" }),
    entry("C 希望なし未読", { readingStatus: "unread" }),
    entry("D 欲しい未設定", { wanted: true }),
    entry("E 所有して欲しい未読", { wanted: true, readingStatus: "unread", editions: [edition()] }),
    entry("F 版をアーカイブ", {
      wanted: true,
      readingStatus: "unread",
      editions: [edition({ archivedAt: "2026-11-01T00:00:00Z" })],
    }),
  ];
  assert.deepEqual(titles(entries, { wish: "wanted", reading: "unread" }), [
    "A 欲しい未読",
    "E 所有して欲しい未読",
    "F 版をアーカイブ",
  ]);
  assert.deepEqual(titles(entries, { wish: "wanted", reading: "unread", ownership: "owned" }), [
    "E 所有して欲しい未読",
  ]);
  assert.deepEqual(titles(entries, { wish: "wanted", reading: "unread", ownership: "unowned" }), [
    "A 欲しい未読",
    "F 版をアーカイブ",
  ]);
  assert.deepEqual(titles(entries, { wish: "unwanted" }), ["C 希望なし未読"]);
  assert.deepEqual(titles(entries, { reading: "unset" }), ["D 欲しい未設定"]);
});

void test("別版を所持していても欲しい版を探せる。アーカイブした希望は数えない", () => {
  const archivedAt = "2026-11-01T00:00:00Z";
  const wanted = { owned: false, wanted: true };
  const entries = [
    entry("A 初版を所持", { editions: [edition(), edition(wanted)] }),
    entry("B 希望の版をアーカイブ", { editions: [edition(), edition({ ...wanted, archivedAt })] }),
    entry("C 所持の版をアーカイブ", { editions: [edition({ archivedAt }), edition(wanted)] }),
    entry("D 本をアーカイブ", { editions: [edition(wanted)], archivedAt }),
  ];
  assert.deepEqual(titles(entries, { wish: "wanted", ownership: "owned" }), ["A 初版を所持"]);
  assert.deepEqual(titles(entries, { wish: "wanted", ownership: "unowned" }), [
    "C 所持の版をアーカイブ",
  ]);
  assert.deepEqual(titles(entries, { wish: "unwanted" }), ["B 希望の版をアーカイブ"]);
});

void test("複数のタグは、すべてが付いた本だけに絞り、#と大文字小文字と全角を区別しない", () => {
  const entries = [
    entry("技術だけ", { tags: ["技術"] }),
    entry("技術とRust", { tags: ["技術", "Rust"] }),
    entry("Rustだけ", { tags: ["#rust"] }),
    entry("タグなし"),
  ];
  assert.deepEqual(titles(entries, { tags: ["技術", "Rust"] }), ["技術とRust"]);
  assert.deepEqual(titles(entries, { tags: ["#技術", "ＲＵＳＴ"] }), ["技術とRust"]);
  assert.deepEqual(titles(entries, { tags: ["技術"] }), ["技術だけ", "技術とRust"]);
  assert.deepEqual(shelfTags(entries), ["Rust", "技術"]);
});

void test("著者から、表記の空白が違っても同じ著者の本だけを表示する", () => {
  const entries = [
    entry("坊っちゃん", { authors: ["夏目 漱石"] }),
    entry("こころ", { authors: ["夏目漱石"] }),
    entry("羅生門", { authors: ["芥川 龍之介"] }),
  ];
  assert.deepEqual(titles(entries, { author: "夏目　漱石" }), ["こころ", "坊っちゃん"]);
});

void test("出版社から、その出版社の版を含む本を表示し、アーカイブした版の出版社では表示しない", () => {
  const entries = [
    entry("ふたつの出版社", {
      editions: [edition({ publisher: "技術評論社" }), edition({ publisher: "新潮社" })],
    }),
    entry("ひとつの出版社", { editions: [edition({ publisher: "新潮社", owned: false })] }),
    entry("アーカイブ済みの版", {
      editions: [edition({ publisher: "新潮社", archivedAt: "2026-11-01T00:00:00Z" })],
    }),
    entry("出版社不明", { editions: [edition()] }),
  ];
  assert.deepEqual(titles(entries, { publisher: "新潮社" }), ["ひとつの出版社", "ふたつの出版社"]);
});

void test("購入日で並べ替えると日付の順に並び、日付のない本は向きにかかわらず最後になる", () => {
  const entries = [
    entry("2024年", { editions: [edition({ purchasedOn: "2024/3/5" })] }),
    entry("購入日なし", { editions: [edition()] }),
    entry("2023年と2025年", {
      editions: [edition({ purchasedOn: "2023-01-01" }), edition({ purchasedOn: "2025-01-01" })],
    }),
    entry("2022年", { editions: [edition({ purchasedOn: "2022-12-31" })] }),
  ];
  assert.deepEqual(titles(entries, { sort: "purchasedOn" }), [
    "2022年",
    "2023年と2025年",
    "2024年",
    "購入日なし",
  ]);
  assert.deepEqual(titles(entries, { sort: "purchasedOn", descending: true }), [
    "2023年と2025年",
    "2024年",
    "2022年",
    "購入日なし",
  ]);
});

void test("同じ年の標準日付は区切り文字と桁数が異なっても日付順になる", () => {
  const entries = [
    entry("年末", {
      finishedOn: "2024-12-31",
      editions: [edition({ purchasedOn: "2024-12-31", publishedOn: "2024-12-31" })],
    }),
    entry("年始", {
      finishedOn: "2024/1/2",
      editions: [edition({ purchasedOn: "2024/1/2", publishedOn: "2024/1/2" })],
    }),
  ];
  for (const sort of ["purchasedOn", "publishedOn", "finishedOn"]) {
    assert.deepEqual(titles(entries, { sort }), ["年始", "年末"]);
  }
});

void test("購入日の範囲で絞ると、範囲内に購入日のある版を含む本だけが残る", () => {
  const entries = [
    entry("まえ", { editions: [edition({ purchasedOn: "2024-04-30" })] }),
    entry("なか", {
      editions: [edition({ purchasedOn: "2024-04-30" }), edition({ purchasedOn: "2024-05-15" })],
    }),
    entry("おわり", { editions: [edition({ purchasedOn: "2024-05-31" })] }),
    entry("なし"),
  ];
  assert.deepEqual(
    titles(entries, { range: { key: "purchasedOn", from: "2024-05-01", through: "2024-05-31" } }),
    ["おわり", "なか"],
  );
  assert.deepEqual(
    titles(entries, { range: { key: "purchasedOn", from: "", through: "2024-04-30" } }),
    ["なか", "まえ"],
  );
});

void test("検索語は、書名・著者・出版社・タグ・ISBN・購入日のいずれかに一致する語をすべて含む本に絞る", () => {
  const entries = [
    entry("吾輩は猫である", {
      authors: ["夏目 漱石"],
      tags: ["小説"],
      editions: [
        edition({ publisher: "新潮社", isbns: ["9784101010014"], purchasedOn: "2024-05-01" }),
      ],
    }),
    entry("プログラミングRust", {
      authors: ["Jim Blandy"],
      tags: ["技術", "Rust"],
      editions: [edition({ publisher: "オライリー・ジャパン", isbns: ["9784873119786"] })],
    }),
  ];
  assert.deepEqual(titles(entries, { text: "漱石 新潮" }), ["吾輩は猫である"]);
  assert.deepEqual(titles(entries, { text: "漱石 オライリー" }), []);
  assert.deepEqual(titles(entries, { text: "#ＲＵＳＴ" }), ["プログラミングRust"]);
  assert.deepEqual(titles(entries, { text: "978-4-10-101001-4" }), ["吾輩は猫である"]);
  assert.deepEqual(titles(entries, { text: "4101010013" }), ["吾輩は猫である"]);
  assert.deepEqual(titles(entries, { text: "978-4-87" }), ["プログラミングRust"]);
  assert.deepEqual(titles(entries, { text: "2024-05" }), ["吾輩は猫である"]);
  assert.deepEqual(titles(entries, { text: "jim blandy" }), ["プログラミングRust"]);
});

void test("`#`付きの語はタグそのものだけに一致し、書名や似たタグには一致しない。複数ならすべてのタグを持つ本に絞る", () => {
  const entries = [
    entry("A 両方のタグ", { tags: ["技術", "Rust"] }),
    entry("B Rustの本", { tags: ["技術"] }),
    entry("C 似たタグ", { tags: ["技術", "Rust入門"] }),
  ];
  assert.deepEqual(titles(entries, { text: "#技術 #Rust" }), ["A 両方のタグ"]);
  assert.deepEqual(titles(entries, { text: "＃ｒｕｓｔ" }), ["A 両方のタグ"]);
  assert.deepEqual(titles(entries, { text: "#技術 Rust" }), [
    "A 両方のタグ",
    "B Rustの本",
    "C 似たタグ",
  ]);
});

void test("区切りが`-`・`/`・`.`の実在する日付はYYYY-MM-DDとして読み、存在しない日や日の欠けた値は日付として扱わない", () => {
  assert.equal(calendarDate("2024/3/5"), "2024-03-05");
  assert.equal(calendarDate(" 2024.03.05 "), "2024-03-05");
  assert.equal(calendarDate("２０２４／３／５"), "2024-03-05");
  assert.equal(calendarDate("2024-02-29"), "2024-02-29");
  for (const value of ["2023-02-29", "2024/13/1", "2024/3", "2024年3月5日", "2024-03-05T09:00"]) {
    assert.equal(calendarDate(value), undefined);
  }
  const entries = [
    entry("実在する日", { editions: [edition({ purchasedOn: "2024.2.28" })] }),
    entry("存在しない日", { editions: [edition({ purchasedOn: "2024-02-30" })] }),
  ];
  assert.deepEqual(
    titles(entries, { range: { key: "purchasedOn", from: "2024-02-01", through: "2024-03-31" } }),
    ["実在する日"],
  );
});

void test("アーカイブした本は、本棚にもタグの一覧にも出さない", () => {
  const entries = [
    entry("残る本", { tags: ["残す"] }),
    entry("アーカイブした本", { tags: ["消す"], archivedAt: "2026-11-01T00:00:00Z" }),
  ];
  assert.deepEqual(titles(entries, {}), ["残る本"]);
  assert.deepEqual(shelfTags(entries), ["残す"]);
});

void test("独自の数値は文字列順ではなく数値順に並び、最小値0を含む範囲で絞る", () => {
  const entries = ["負", "零", "小", "大"].map((title, index) => ({
    path: `${index}.md`,
    book: {
      title,
      authors: [],
      editions: [],
      customFields: [{ name: "評価", kind: "number", value: [-5, 0, 0.2, 0.11][index] }],
    },
  }));
  assert.deepEqual(
    titles(entries, {
      sort: "custom:評価",
      range: { key: "custom:評価", from: "0", through: "0.2" },
    }),
    ["零", "大", "小"],
  );
});
