import assert from "node:assert/strict";
import test from "node:test";
import { asProduct } from "@book-props/vault-contract";
import { amazonBook, amazonEdition } from "../../../libs/book-products/amazon-book.ts";
import { Codes } from "../../../libs/book-products/codes.ts";
import {
  readProduct,
  titleStatement,
  withoutImprint,
} from "../../../libs/book-products/page-text.ts";
import { rakutenBook } from "../../../libs/book-products/rakuten.ts";
import { pageReading } from "../src/adapters/wire.ts";
import { reader, readStatement } from "./statement-reader.mjs";

const titleEvidence = (...page) => readStatement(titleStatement(...page));

void test("only a stated addition identifies new content, not a change of format", () => {
  const addedMaterial = (text) =>
    readStatement(amazonEdition("文学選", text, { isbns: [] }, [])).label;
  assert.equal(addedMaterial("「文庫版あとがき」も追加収録 知人が…"), "あとがき追加収録");
  assert.equal(addedMaterial("新章を追加収録しました。"), "新章追加収録");
  assert.equal(addedMaterial("「解説」も\n  追加収録！"), "解説追加収録");
  for (const text of ["文庫化！", "解説を追加収録していません", "あとがきも収録"]) {
    assert.equal(addedMaterial(text), undefined);
  }
});

void test("presentation annotations neither hide a revision nor supply one", () => {
  for (const title of [
    "設計入門 第2版［固定版］ 実践編",
    "設計入門 第2版（リフロー版） 実践編",
    "設計入門 第2版 実践編 文庫版",
    "設計入門 第2版 実践編",
  ]) {
    assert.deepEqual(titleEvidence(title), { title: "設計入門 実践編", label: "第2版" });
    assert.equal(titleEvidence(title, "第3版"), undefined);
  }
  const words = "設計入門 第二版［固定版］ 実践編";
  for (const statements of ["第2版", ["不明", "第2版", "第二版", "第２版"]]) {
    assert.deepEqual(titleEvidence(words, statements), {
      title: "設計入門 実践編",
      label: "第2版",
    });
  }
  assert.deepEqual(titleEvidence("設計入門【第二版】実践編", "第2版"), {
    title: "設計入門実践編",
    label: "第2版",
  });
  assert.equal(titleEvidence(words, ["第2版", "第三版"]), undefined);
  assert.equal(titleEvidence(`${words} (第3版)`), undefined);
  assert.deepEqual(titleEvidence("設計入門 (上)", "電子版"), { title: "設計入門 (上)" });
  for (const title of ["設計入門［発展編］", "設計入門 合本版", "電子版の作り方"]) {
    assert.deepEqual(titleEvidence(title), { title });
  }
});

void test("a reissued omnibus states its edition, which a different stated edition contradicts", () => {
  for (const title of ["設計入門 新装合本版", "設計入門（新装合本版）"]) {
    assert.deepEqual(titleEvidence(title), { title: "設計入門", label: "新装合本版" });
    assert.equal(titleEvidence(title, "新装版"), undefined);
  }
});

void test("a book of more people than a product may name is still a book, by the first of them", () => {
  const people = Array.from({ length: 300 }, (_, index) => `寄稿者${index}`);
  const credited = people.map((name) => ({ name, role: "著" }));
  for (const credits of [
    [{ name: "", role: "編" }, ...credited],
    // A store may write everyone in one line, or a text that is no name.
    [{ name: people.join("、") }],
    [{ name: "執筆者紹介".repeat(200) }, ...credited],
  ]) {
    const heading = titleStatement("記念論集 第2版");
    const reading = pageReading.parse({ heading, credits, isbns: [] });
    assert.deepEqual(asProduct(readProduct(reading, reader)), {
      title: "記念論集",
      label: "第2版",
      authors: people.slice(0, 24),
      isbns: [],
    });
  }
});

void test("a closing 文庫 or 新書 imprint leaves the title only when the store files the book under it", () => {
  const filed = ["社会と文化", "コミュニティ (本)", "ちくま学芸文庫", "講談社現代新書", "文庫"];
  for (const title of [
    "民俗のこころ (ちくま学芸文庫 タ-34-3)",
    "民俗のこころ (ちくま学芸文庫)",
    "民俗のこころ（ちくま学芸文庫　タ－３４－３）",
    "民俗のこころ(ちくま学芸文庫)",
  ]) {
    assert.equal(withoutImprint(title, filed), "民俗のこころ");
  }
  assert.equal(withoutImprint("日本の民俗 (講談社現代新書)", filed), "日本の民俗");
  for (const title of [
    // A volume, another kind of bracket, an unfiled imprint, a category or format but no imprint.
    "民俗のこころ (ちくま学芸文庫 3)",
    "民俗のこころ (ちくま学芸文庫 上)",
    "民俗のこころ【ちくま学芸文庫】",
    "民俗のこころ［ちくま学芸文庫］",
    "民俗のこころ (岩波文庫)",
    "民俗のこころ (社会と文化)",
    "民俗のこころ (文庫)",
    // Nothing but the imprint, or an imprint that does not close the title.
    "(ちくま学芸文庫)",
    "民俗のこころ (ちくま学芸文庫) 上",
  ]) {
    assert.equal(withoutImprint(title, filed), title);
  }
  assert.equal(
    withoutImprint("民俗のこころ (ちくま学芸文庫)", []),
    "民俗のこころ (ちくま学芸文庫)",
  );
});

// An Amazon page that says nothing about being a book; each test adds what its page shows.
const page = (facts) => ({
  rows: [],
  roles: [],
  bookDetails: false,
  bookCategory: false,
  description: "",
  formats: [],
  pagination: [],
  ...facts,
});
const asin = (value) => ({ kind: "amazonAsin", value });
const ean = (value) => ({ kind: "ean", value });

void test("a rulebook in Toys & Games is identified by its description, not its ISBN-shaped ASIN", () => {
  const expected = { isbns: [], identifiers: [asin("0786968788")] };
  assert.equal(amazonBook(page({ asin: "0786968788" })), undefined);
  const details = [
    ["メーカー型番", "C78781400"],
    ["ASIN", "0786968788"],
  ];
  for (const description of [
    "製品タイプ：追加ルール集 新たなルールをかき混ぜる",
    "This book includes optional rules.",
  ]) {
    assert.deepEqual(
      amazonBook(page({ asin: "0786968788", rows: details, description })),
      expected,
    );
  }
});

void test("binding and extent describe a book in the toy department, not an included booklet", () => {
  const listing = (description) => amazonBook(page({ asin: "B09TSTMDCG", description }));
  for (const description of [
    "ハードカバー456頁フルカラー",
    "この商品について A4ハードカバー432頁フルカラー、5eルールブック(A4 200ページ)付属",
    "[セット内容]ハードカバー192頁フルカラー(Amazon.co.jpより)",
    "仕様：Ｂ５判 ソフトカバー ２４０ページ",
  ]) {
    assert.deepEqual(listing(description), { isbns: [], identifiers: [asin("B09TSTMDCG")] });
  }
  for (const description of [
    "カードゲーム ハードカバー24頁の解説書付き",
    "ハードカバー 32ページ付属",
    "ハードカバーの本に対応。最大456頁まで",
    "プレイ時間60分 カードとルールブックが入っています。",
  ]) {
    assert.equal(listing(description), undefined, description);
  }
});

void test("a book without an ISBN keeps its JAN and ASIN, and a toy with the same numbers is not a book", () => {
  const numbers = { asin: "B0ABCDEFGH", rows: [["JAN", "4981932025278"]] };
  assert.ok(amazonBook(page({ ...numbers, description: "This book\n  covers the rules." })));
  assert.deepEqual(amazonBook(page({ ...numbers, description: "本書では、冒険の遊び方を…" })), {
    isbns: [],
    identifiers: [ean("4981932025278"), asin("B0ABCDEFGH")],
  });
  assert.equal(amazonBook(page(numbers)), undefined);
  // A page count proves a book only beside a book number; a game's rulebook may have one.
  assert.equal(
    amazonBook(page({ ...numbers, description: "ルールブック（24ページ）付き" })),
    undefined,
  );
  assert.equal(
    amazonBook(page({ ...numbers, description: "日本書紀を題材にしたボードゲーム" })),
    undefined,
  );
  assert.equal(
    amazonBook(page({ ...numbers, description: "基本書式のテンプレート集" })),
    undefined,
  );
});

void test("store-wide signals of a book admit a page, and roles of recordings do not", () => {
  const kindle = { asin: "B0KINDLE01", bookDetails: true };
  assert.deepEqual(amazonBook(page(kindle)), { isbns: [], identifiers: [asin("B0KINDLE01")] });
  assert.ok(amazonBook(page({ asin: "B0ABCDEFGH", bookCategory: true })));
  assert.ok(amazonBook(page({ asin: "B0ABCDEFGH", rows: [["大型本", "320ページ"]] })));
  assert.ok(amazonBook(page({ asin: "B0ABCDEFGH", roles: ["(著)", "(翻訳)"] })));
  assert.ok(amazonBook(page({ asin: "B0ABCDEFGH", roles: [undefined] })));
  assert.equal(amazonBook(page({ asin: "B0ABCDEFGH", roles: ["(出演)", "(監督)"] })), undefined);
});

void test("an ISBN row decides the book, and the ASIN the details name wins over the address", () => {
  const book = amazonBook(
    page({
      asin: "B0FROMURL1",
      rows: [
        ["ISBN-13", "978-4101010014"],
        ["ASIN", "B0SHOWN001"],
      ],
    }),
  );
  assert.deepEqual(book, { isbns: ["9784101010014"], identifiers: [asin("B0SHOWN001")] });
  // A JAN in the ISBN range is the publication's ISBN, and the JAN the page named.
  assert.deepEqual(amazonBook(page({ asin: "B0ABCDEFGH", rows: [["JAN", "9784101010014"]] })), {
    isbns: ["9784101010014"],
    identifiers: [ean("9784101010014"), asin("B0ABCDEFGH")],
  });
  assert.deepEqual(amazonBook(page({ asin: "not-an-asin", rows: [["ISBN-10", "4101010013"]] })), {
    isbns: ["4101010013"],
  });
});

void test("JANs are kept only with a valid check digit, and numbers many products share are dropped", () => {
  const codes = new Codes();
  // A JAN in the ISBN range, a periodical's JAN, Japan's price barcodes, in-store numbers, a wrong check digit.
  codes.row("JANコード", "9784101010014 4910123450674");
  codes.row("JAN", "1920193006001");
  codes.row("JAN", "1910193006002");
  codes.row("EAN", "2000000000008");
  codes.row("EAN-8", "20000004");
  codes.row("JAN", "4901234567890");
  codes.gtin(49012347);
  // 190 is not a price barcode, and a number with spaces inside is still one number.
  codes.row("GTIN", "190 1234 567897");
  assert.deepEqual(codes.collected(), {
    isbns: ["9784101010014"],
    identifiers: [
      ean("9784101010014"),
      ean("4910123450674"),
      ean("49012347"),
      ean("1901234567897"),
    ],
  });
});

void test("magazine and old book codes are read in the form the Vault stores", () => {
  const codes = new Codes();
  codes.row("雑誌コード", "12345-08");
  codes.row("雑誌コード：", "６７８９０");
  codes.row("書籍コード", " 0095−110300−3524 ");
  codes.row("旧書籍コード", "1093-1234-5678");
  codes.row("雑誌コード", "1234");
  codes.row("書籍コード", "なし");
  // Only four, four to six and four digits make an old book code.
  codes.row("書籍コード", "095-110300-3524");
  codes.row("書籍コード", "0095-1103000-3524");
  codes.row("書籍コード", "0095-110300-3524-1");
  codes.row("書籍コード", "0095110300 3524");
  assert.deepEqual(codes.collected(), {
    isbns: [],
    identifiers: [
      { kind: "magazine", value: "1234508" },
      { kind: "magazine", value: "67890" },
      { kind: "legacyBook", value: "0095-110300-3524" },
      { kind: "legacyBook", value: "1093-1234-5678" },
    ],
  });
});

void test("Rakuten Books shows magazines and page-counted books, but not discs credited to people", () => {
  const magazine = [
    ["JANコード", "4910123450674"],
    ["雑誌コード", "12345-08"],
  ];
  assert.deepEqual(rakutenBook({ rows: magazine, authors: 0 }), {
    isbns: [],
    identifiers: [ean("4910123450674"), { kind: "magazine", value: "1234508" }],
  });
  assert.ok(rakutenBook({ rows: [["ページ数", "320p"]], authors: 0 }));
  assert.ok(rakutenBook({ rows: [], authors: 1 }));
  const disc = [
    ["JANコード", "4901234567894"],
    ["収録時間", "120分"],
  ];
  assert.equal(rakutenBook({ rows: disc, authors: 2 }), undefined);
  assert.equal(rakutenBook({ rows: [["JANコード", "4901234567894"]], authors: 0 }), undefined);
});
