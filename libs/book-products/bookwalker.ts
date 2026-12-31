import { credited } from "./credits.ts";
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

/** A credit such as `川原礫(原作)`, without a role the Vault does not keep, such as `(その他)`. */
export function bookwalkerCredit(credit: string): string {
  const [, name, stated] = /^(.*\S)\s*\(([^()]*)\)$/u.exec(credit) ?? [];
  return name && stated ? credited(name, stated) : credit;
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
