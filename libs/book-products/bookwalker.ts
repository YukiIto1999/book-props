import {
  clean,
  date,
  labelledCells,
  linkedNames,
  names,
  optionalField,
  sharedImage,
  titleStatement,
  withoutSaleNotes,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

// The roles the Vault keeps beside a name. It takes an unknown word for a part of the name.
const role =
  /^(?:(?:著|著者|共著|編|編集|編者|編著|訳|翻訳|共訳|監訳|編訳|監修|原作|原著|原案|作|文|絵|画|作画|漫画|写真|解説|構成|協力|イラスト)(?:・(?!$)|$))+$/u;

/** A credit such as `川原礫(原作)`, without a role the Vault does not keep, such as `(その他)`. */
export function bookwalkerCredit(credit: string): string {
  const [, name, stated = ""] = /^(.*\S)\s*\(([^()]*)\)$/u.exec(credit) ?? [];
  if (!name || role.test(stated)) return credit;
  // `カバーイラスト` and `口絵・本文イラスト` say where the illustrations are.
  return stated.endsWith("イラスト") ? `${name}(イラスト)` : name;
}

function extract(doc: Document, page: URL): PageReading | undefined {
  const title = clean(doc.querySelector(".t-c-product-main-data__title")?.textContent);
  const rows = labelledCells(doc, ".t-c-detail-about-information__data > dt");
  if (!title || !rows.has("出版社")) return undefined;
  return {
    heading: titleStatement(
      withoutSaleNotes(title),
      undefined,
      [],
      linkedNames(rows.get("レーベル")),
    ),
    authors: names(linkedNames(rows.get("著者")).map(bookwalkerCredit)),
    isbns: [],
    ...optionalField("publisher", linkedNames(rows.get("出版社"))[0]),
    // The day the store began to offer the book may be years after the edition came out.
    ...optionalField("publishedOn", date(clean(rows.get("底本発行日")?.textContent))),
    ...optionalField("cover", sharedImage(doc, page.href)),
  };
}

export const bookwalker: Store = {
  name: "BOOK☆WALKER",
  url: "https://bookwalker.jp/",
  patterns: ["https://bookwalker.jp/de*-*-*-*-*"],
  product: /^\/de([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})\/?$/,
  parts: { selector: ".t-c-product-main-data__title, .t-c-detail-about-information__data" },
  search: querySearch("search/", "word"),
  extract,
};
