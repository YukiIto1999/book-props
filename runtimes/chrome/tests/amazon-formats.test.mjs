import assert from "node:assert/strict";
import test from "node:test";
import {
  amazonBook,
  amazonEdition as readEdition,
} from "../../../libs/book-products/amazon-book.ts";
import { readStatement } from "./statement-reader.mjs";

const amazonEdition = (...page) => readStatement(readEdition(...page));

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
// A format choice as Amazon draws it: its ASIN, its radio's aria-checked, and products it links.
const choice = (value, state, links = []) => ({ asin: value, states: [state], links });
// A selector with `current` checked and every other choice explicitly unchecked.
const selector = (current, ...others) => [
  choice(current, "true"),
  ...others.map((other) => choice(other, "false")),
];

void test("other formats and the print edition a Kindle book paginates by are references, not its codes", () => {
  const kindle = (facts) => page({ asin: "B01GR77JZ8", bookDetails: true, ...facts });
  const note = "印刷版（ISBN 4915512371）に基づく実際のページ番号が含まれています。";
  assert.deepEqual(
    amazonBook(
      kindle({
        formats: [
          [
            choice("404070830X", "false"),
            choice("B01GR77JZ8", "true"),
            choice("B01M8PMPCK", "false"),
            choice("404070830X", "false"),
          ],
        ],
        pagination: [note, `<span>${note}</span>`],
      }),
    ),
    {
      isbns: [],
      identifiers: [asin("B01GR77JZ8")],
      workReferences: [asin("404070830X"), asin("B01M8PMPCK")],
      workIsbns: ["4915512371"],
    },
  );
  // An ASIN shaped like an ISBN-10 stays an ASIN, and a number needs the ISBN label to count.
  assert.deepEqual(
    amazonBook(
      kindle({
        formats: [selector("B01GR77JZ8", "4915512371")],
        pagination: ["印刷版（4040708302）に基づく"],
      }),
    ),
    { isbns: [], identifiers: [asin("B01GR77JZ8")], workReferences: [asin("4915512371")] },
  );
  // A valid ISBN-13 is an EAN reference; wrong check digits, other lengths and eISBNs are not.
  assert.deepEqual(
    amazonBook(
      kindle({
        pagination: [
          "Based on the print edition (ISBN-13: 978-4-480-51209-3).",
          "印刷版（ＩＳＢＮ ９７８４４８０５１２０９４）",
          "印刷版（ISBN 4915512372）",
          "印刷版（ISBN 491551237）",
          "eISBN 4915512371",
        ],
      }),
    ),
    { isbns: [], identifiers: [asin("B01GR77JZ8")], workReferences: [ean("9784480512093")] },
  );
  // The page's own numbers are never references, and nothing makes a non-book a book.
  assert.deepEqual(
    amazonBook(
      page({
        asin: "4480512098",
        rows: [
          ["ISBN-10", "4480512098"],
          ["ISBN-13", "978-4480512093"],
        ],
        formats: [[choice("4480512098", "true"), choice("4480512098", "false")]],
        pagination: ["ISBN 4480512098", "ISBN 978-4480512093"],
      }),
    ),
    { isbns: ["4480512098", "9784480512093"], identifiers: [asin("4480512098")] },
  );
  assert.equal(
    amazonBook(
      page({
        asin: "B09TSTMDCG",
        formats: [selector("B09TSTMDCG", "404070830X")],
        pagination: [note],
      }),
    ),
    undefined,
  );
});

// The paired pages of 合鍵くんと幸せごはん(4): its Kindle edition and its paper comic.
const kindleAsin = "B0BWH4X4LJ";
const paperAsin = "4041130662";
const paperRows = [
  ["ISBN-10", paperAsin],
  ["ISBN-13", "978-4041130667"],
];

void test("a format selector offers its other formats only when its one checked choice is the page's own", () => {
  const kindle = (formats) => amazonBook(page({ asin: kindleAsin, bookDetails: true, formats }));
  const own = { isbns: [], identifiers: [asin(kindleAsin)] };
  // A rendered selector need not link any choice; a link, where drawn, names the same product.
  assert.deepEqual(kindle([selector(kindleAsin, paperAsin)]), {
    ...own,
    workReferences: [asin(paperAsin)],
  });
  assert.deepEqual(
    amazonBook(
      page({
        asin: paperAsin,
        rows: paperRows,
        formats: [[choice(kindleAsin, "false", [kindleAsin]), choice(paperAsin, "true")]],
      }),
    ),
    {
      isbns: [paperAsin, "9784041130667"],
      identifiers: [asin(paperAsin)],
      workReferences: [asin(kindleAsin)],
    },
  );
  for (const formats of [
    // A selector left from the product shown before, or redrawn to another one.
    [selector(paperAsin, kindleAsin)],
    [selector("B0BX5J98CP", paperAsin)],
    // No choice checked, two checked, or the checked one ambiguous or linking another product.
    [[choice(kindleAsin, "false"), choice(paperAsin, "false")]],
    [[choice(kindleAsin, "true"), choice(paperAsin, "true")]],
    [[{ asin: kindleAsin, states: ["true", "false"], links: [] }, choice(paperAsin, "false")]],
    [[choice(kindleAsin, "true", ["4041101735"]), choice(paperAsin, "false")]],
    // A checked choice that names no ASIN, as an older selector's link to no product.
    [[choice(undefined, "true"), choice(paperAsin, "false", [paperAsin])]],
  ]) {
    assert.deepEqual(kindle(formats), own, JSON.stringify(formats));
  }
});

void test("only an explicitly unchecked choice that names one well-formed ASIN is another format", () => {
  const book = amazonBook(
    page({
      asin: kindleAsin,
      bookDetails: true,
      formats: [
        [
          choice(kindleAsin, "true"),
          choice(paperAsin, "false", [paperAsin, paperAsin]),
          // No state, an unknown one, or two; a malformed ASIN; a link to an unrelated volume.
          { asin: "4041119049", states: [], links: [] },
          choice("4041119049", null),
          choice("4041119049", "mixed"),
          { asin: "4041119049", states: ["false", "false"], links: [] },
          choice("b0bwh4x4lj", "false"),
          choice("B0BWH4X4L", "false"),
          choice(undefined, "false"),
          choice("4041119049", "false", ["4041101735"]),
          // The page's own product again, unchecked.
          choice(kindleAsin, "false"),
        ],
        // Another selector stands on its own, and a stale one adds nothing.
        selector(kindleAsin, "B0D6BDM4DV"),
        selector("B0BX5J98CP", "404737363X"),
      ],
    }),
  );
  assert.deepEqual(book, {
    isbns: [],
    identifiers: [asin(kindleAsin)],
    workReferences: [asin(paperAsin), asin("B0D6BDM4DV")],
  });
});

void test("a digital edition's stated exclusive manga is its added material, and only then leaves the title", () => {
  const digital = { isbns: [], identifiers: [asin("B0BX5J98CP")] };
  const kindle = [[{ ...choice("B0BX5J98CP", "true"), name: "Kindle版 (電子書籍)" }]];
  assert.deepEqual(
    amazonEdition(
      "愛想が尽きない【電子限定特典つき】 (B's-LOVEY COMICS)",
      "【電子書籍版には限定の描き下ろしマンガを収録！】\n会社の先輩に…",
      digital,
      kindle,
    ),
    { title: "愛想が尽きない (B's-LOVEY COMICS)", label: "描き下ろし漫画追加収録" },
  );
  assert.deepEqual(
    amazonEdition(
      "愛が重い騎士公爵は、追放令嬢のすべてを奪い尽くしたい。【コミックス版/電子限定描き下ろし漫画付き】(1) (乙女チック)",
      "紙コミックス描き下ろし8P＋電子限定描き下ろし漫画も収録。",
      digital,
      kindle,
    ),
    {
      title: "愛が重い騎士公爵は、追放令嬢のすべてを奪い尽くしたい。(1) (乙女チック)",
      label: "描き下ろし漫画追加収録",
    },
  );
  // The title's own edition statement comes first and keeps the material added to it; a bracket
  // holding more than the bonus stays.
  assert.deepEqual(
    amazonEdition(
      "設計入門 3【電子限定描き下ろし漫画付き】 新装版",
      "電子限定描き下ろし漫画も収録",
      digital,
      kindle,
    ),
    { title: "設計入門 3", label: "新装版 描き下ろし漫画追加収録" },
  );
  assert.deepEqual(
    amazonEdition(
      "設計入門 3【電子限定描き下ろし漫画付き】 第2版",
      "「解説」も追加収録。電子限定描き下ろし漫画も収録",
      digital,
      kindle,
    ),
    { title: "設計入門 3", label: "第2版 解説追加収録 描き下ろし漫画追加収録" },
  );
  // A bonus merely named keeps its note in the title and leaves the statement alone.
  assert.deepEqual(
    amazonEdition("設計入門 3【電子限定特典つき】 新装版", "電子限定特典つき！", digital, kindle),
    { title: "設計入門 3【電子限定特典つき】", label: "新装版" },
  );
  assert.deepEqual(
    amazonEdition(
      "設計入門【電子限定特典付き 第2巻】",
      "電子限定描き下ろし漫画も収録",
      digital,
      kindle,
    ),
    { title: "設計入門【電子限定特典付き 第2巻】", label: "描き下ろし漫画追加収録" },
  );
  const title = "愛想が尽きない【電子限定特典つき】 (B's-LOVEY COMICS)";
  for (const description of [
    // A named bonus, an illustration, content every format has, a denial and a plan state none.
    "",
    "電子限定特典つき！",
    "電子限定特典として描き下ろしイラスト付き",
    "紙コミックス描き下ろし8Pを収録",
    "電子書籍版には限定の描き下ろしマンガは収録されていません",
    "電子限定描き下ろし漫画も収録予定",
    "電子限定描き下ろし漫画を追加収録予定。",
    "電子限定書き下ろし短編を追加収録していません。",
  ]) {
    assert.deepEqual(amazonEdition(title, description, digital, kindle), { title }, description);
  }
  const description = "電子限定描き下ろし漫画も収録";
  assert.equal(
    amazonEdition(title, description, { ...digital, isbns: ["9784297159405"] }, kindle).label,
    "描き下ろし漫画追加収録",
  );
  assert.deepEqual(amazonEdition(title, description, digital, []), { title });
  assert.deepEqual(
    amazonEdition(title, description, digital, [
      [{ ...choice("B0BWH4X4LJ", "true"), name: "Kindle版" }],
    ]),
    { title },
  );
  // A print page may repeat its digital edition's blurb; material every format has still counts.
  const print = { isbns: ["9784047373631"], identifiers: [asin("404737363X")] };
  const paper = [[{ ...choice("404737363X", "true"), name: "単行本" }]];
  for (const ending of ["も収録", "を特別収録", "を追加収録"]) {
    const blurb = `電子限定描き下ろし漫画${ending}。電子限定書き下ろし短編を追加収録。`;
    assert.deepEqual(amazonEdition("文学選 新装版", blurb, digital, kindle), {
      title: "文学選",
      label: "新装版 描き下ろし漫画追加収録 書き下ろし短編追加収録",
    });
    assert.deepEqual(amazonEdition("文学選 新装版", blurb, print, paper), {
      title: "文学選",
      label: "新装版",
    });
    assert.deepEqual(
      amazonEdition("文学選", `新章を追加収録。${blurb}解説を追加収録。`, print, paper),
      {
        title: "文学選",
        label: "新章追加収録 解説追加収録",
      },
    );
  }
  assert.deepEqual(amazonEdition(title, "電子限定描き下ろし漫画も収録", print, paper), {
    title,
  });
  assert.deepEqual(
    amazonEdition(`${title} 新装版`, "新章を追加収録。電子限定描き下ろし漫画も収録", print, paper),
    { title, label: "新装版 新章追加収録" },
  );
});

void test("each list of references stops at the 16 the wire accepts, keeping the page's first", () => {
  const asins = Array.from(
    { length: 20 },
    (_, index) => `B0000000${String(index).padStart(2, "0")}`,
  );
  // Valid ISBN-10s 4-915512-NN-c for twenty titles.
  const isbns = Array.from({ length: 20 }, (_, index) => {
    const body = `4915512${String(index).padStart(2, "0")}`;
    const sum = body
      .split("")
      .reduce((total, digit, position) => total + (10 - position) * Number(digit), 0);
    const check = (11 - (sum % 11)) % 11;
    return body + (check === 10 ? "X" : String(check));
  });
  const book = amazonBook(
    page({
      asin: "B01GR77JZ8",
      bookDetails: true,
      formats: [selector("B01GR77JZ8", ...asins)],
      pagination: isbns.map((isbn) => `印刷版（ISBN ${isbn}）`),
    }),
  );
  assert.deepEqual(book?.workReferences, asins.slice(0, 16).map(asin));
  assert.deepEqual(book?.workIsbns, isbns.slice(0, 16));
});
