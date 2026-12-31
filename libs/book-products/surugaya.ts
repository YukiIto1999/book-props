import { Codes } from "./codes.ts";
import { credit, type Credit } from "./credits.ts";
import { jsonLdSelector, productEntry, type Scripts } from "./json-ld.ts";
import {
  clean,
  date,
  direct,
  labelledRows,
  linkedNames,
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

// What the store writes of the copy it sells rather than of the book: its grade, what came with it
// or is missing, and that a set lacks volumes. Ahead of the title nothing opens the bracket after
// such a note, so any words of that kind are the store's.
const leadingNote =
  /^[☆★■]?(?:ランク[A-Z])?(?:未完)?$|^(?:セット|(?:初版)?限定)$|付き?$|帯付|欠|不備|状態難/u;
// Brackets behind the title may be its own, as in `月の暦（月の満ち欠け）`, so only the store's
// phrases count there.
const closingNote =
  /\s*[(（](?:ランク[A-ZＡ-Ｚ]|状態：[^()（）]*|[^()（）]*(?:不備|状態難|帯付き?|付録無|欠品|[^ぁ-ん]欠け|切取|書込)(?:有り?|あり)?)(?:[(（][^()（）]*[)）])?[)）]$/u;
// The volume a note gives, alone or after what makes the copy special, as `限定6` or `初版発行3`.
const volumeNote = /^(?:限定版?|初版(?:発行)?)?((?:別巻)?\d{1,3}|上下?|中|下)$/u;

/**
 * The title without the store's notes ahead of it, each closed by a bracket nothing opens, as in
 * `ランクB)付録付)５）`. A volume moves behind the title, where the store's other headings have it. A
 * version gets its opening bracket, as only the reader knows which versions are editions.
 */
function withoutNotes(heading: string): string {
  const [note, words = ""] = /^([^()（）]*)[)）]\s*/u.exec(heading) ?? [];
  if (note === undefined) return heading;
  const title = withoutNotes(heading.slice(note.length));
  const written = words.normalize("NFKC");
  const [, volume] = volumeNote.exec(written) ?? [];
  if (volume) {
    const stated = title.normalize("NFKC").includes(`(${volume})`);
    return stated ? title : `${title} (${volume})`;
  }
  if (leadingNote.test(written)) return title;
  return /版[A-Z]?$/u.test(written) ? `(${words})${title}` : heading;
}

const key = (name: string) => name.normalize("NFKC").trim();

/**
 * The heading without the names it ends in, and those names from the last one on. The store writes
 * each after ` / `, or on some old pages after a bare `/` or `☆`.
 */
function withoutNames(
  heading: string,
  stated: readonly string[],
): [heading: string, names: readonly string[]] {
  for (const { 0: mark, index } of heading.matchAll(/(?<!^)\s*[/☆]\s*/gu)) {
    const name = key(heading.slice(index + mark.length));
    const row = stated.indexOf(name);
    if (row < 0) continue;
    const [title, names] = withoutNames(heading.slice(0, index), stated.toSpliced(row, 1));
    return [title, [name, ...names]];
  }
  return [heading, []];
}

/**
 * The title and the people of a product page. The heading ends in the book's authors and its
 * circle. Only names the detail rows repeat are taken for those, each as often as they do, so a
 * title that itself contains such a mark stays whole. The rows may list a supervisor or a
 * photographer first, so the people the heading names go ahead of the others. The store repeats a
 * role's row for each person, and a name may repeat the role, as in `原作：りぃん`.
 */
export function surugayaWork(
  heading: string,
  people: readonly (readonly [role: string, names: readonly string[]])[],
  publisher = "",
): { title: string; credits: Credit[] } {
  const credits = people.flatMap(([role, names]) =>
    names.map((name) =>
      credit(name.startsWith(`${role}：`) ? name.slice(role.length + 1) : name, role),
    ),
  );
  const [title, named] = withoutNames(
    heading.replace(/^<<[^<>]+>>\s*/u, "").replace(closingNote, ""),
    [publisher, ...credits.map(({ name }) => name)].map(key).filter(Boolean),
  );
  // Counted from the last name, a person the heading does not name comes behind all it does.
  const place = ({ name }: Credit) => named.indexOf(key(name));
  return {
    title: withoutNotes(title).replace(originalNote, ""),
    credits: credits.toSorted((one, other) => place(other) - place(one)),
  };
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
  // A person's name links the store's other products of the same person, whatever the row's label.
  const people = table.filter(([, cell]) => cell.querySelector('a[href*="person_id="]'));
  const publisher = linkedNames(rows.get("出版社") ?? rows.get("メーカー"))[0];
  const { title, credits } = surugayaWork(
    heading,
    people.map(([label, cell]) => [label, linkedNames(cell)]),
    publisher,
  );
  const cover = sharedImage(doc, page.href);
  return {
    heading: titleStatement(title, undefined, [], linkedNames(rows.get("レーベル"))),
    credits,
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
