import { Codes } from "./codes.ts";
import { jsonLdSelector, productEntry, type Scripts } from "./json-ld.ts";
import {
  clean,
  date,
  direct,
  labelledRows,
  linkedNames,
  names,
  optionalField,
  sharedImage,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

const bookDepartments: ReadonlySet<string | undefined> = new Set([
  "本",
  "書籍",
  "同人誌",
  "写真集",
  "雑誌",
]);
// テーブルトークRPG holds rulebooks beside dice and screens.
const rulebook = /ルール|ブック|リプレイ|サプリメント|シナリオ|データ集|[本誌]$/u;

export function surugayaBook(categories: readonly string[], title: string): boolean {
  if (bookDepartments.has(categories[0])) return true;
  return categories.includes("テーブルトークRPG") && rulebook.test(title);
}

/** The book's codes, which the page shows nowhere but as the `gtin13` of its own product's JSON-LD. */
export function surugayaCodes(scripts: Scripts, id: string): Codes {
  const codes = new Codes();
  codes.gtin(productEntry(scripts, ({ productID }) => productID === id)?.gtin13);
  return codes;
}

const kind = "(?:(?:基本|拡張)?ルールブック|リプレイ|シナリオ(?:集)?|サプリメント|データ集)";
const originalNote = new RegExp(`^【オリジナル】\\s*(?:${kind}(?:[＆&・]${kind})*\\s+)?`, "u");

/**
 * The work's title without what the store writes around it: a genre such as `<<日本文学>>`, a note
 * that a rulebook is self-published, and the author and circle after ` / `. Only names the detail
 * rows repeat are dropped, so a title that itself contains ` / ` stays whole.
 */
export function surugayaTitle(heading: string, stated: readonly string[]): string {
  const known = new Set(stated.map((name) => name.normalize("NFKC")));
  const parts = heading
    .replace(/^<<[^<>]+>>\s*/u, "")
    .replace(originalNote, "")
    .split(" / ");
  while (parts.length > 1 && known.has((parts.at(-1) ?? "").normalize("NFKC").trim())) parts.pop();
  return parts.join(" / ");
}

const roles = ["著", "作", "原作", "漫画", "画", "編"];

/** The cells naming the book's people, by role. The store repeats a role's row for each person. */
export function surugayaCredits<Cell>(rows: readonly (readonly [string, Cell])[]): Cell[] {
  return roles.flatMap((role) =>
    rows.filter(([label]) => label === role).map(([, person]) => person),
  );
}

function extract(doc: Document, page: URL, id: string): PageReading | undefined {
  const heading = clean(doc.querySelector("#item_title")?.textContent);
  if (!heading) return undefined;
  const table = labelledRows(doc, ".tbl_product_info th");
  const rows = new Map(table);
  const categories = [...(rows.get("カテゴリ")?.querySelectorAll("li") ?? [])].flatMap(
    (step) => clean(step.textContent) ?? [],
  );
  const codes = surugayaCodes(doc.querySelectorAll(jsonLdSelector), id);
  if (!codes.publicationCode() && !surugayaBook(categories, heading)) return undefined;
  const authors = names(linkedNames(...surugayaCredits(table)));
  const publisher = linkedNames(rows.get("出版社") ?? rows.get("メーカー"))[0];
  const cover = sharedImage(doc, page.href);
  return {
    heading: titleStatement(
      surugayaTitle(heading, publisher ? [...authors, publisher] : authors),
      undefined,
      [],
      linkedNames(rows.get("レーベル")),
    ),
    authors,
    ...codes.collected(),
    ...optionalField("publisher", publisher),
    ...optionalField("publishedOn", date(direct(rows.get("発売日") ?? null))),
    // A book without a photograph carries the store's logo instead.
    ...optionalField("cover", cover?.includes("/database/") ? cover : undefined),
  };
}

export const surugaya: Store = {
  name: "駿河屋",
  url: "https://www.suruga-ya.jp/",
  patterns: ["https://www.suruga-ya.jp/product/detail/*"],
  product: /^\/product\/detail\/([0-9A-Z]+)\/?$/,
  parts: {
    selector: `#item_title, .tbl_product_info, ${jsonLdSelector}`,
    attributes: ["type"],
  },
  // Without a category the store redirects and garbles the words.
  search: querySearch("search?category=", "search_word"),
  extract,
};
