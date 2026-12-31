import { credit, type Credit } from "./credits.ts";
import {
  clean,
  date,
  labelledCells,
  linkedNames,
  optionalField,
  sharedImage,
  titleStatement,
  withoutSaleNotes,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

/** A person such as `川原礫(原作)`, whose role the store writes in the closing brackets. */
export function bookwalkerCredit(text: string): Credit {
  const [, name = text, role] = /^(.*\S)\s*\(([^()]*)\)$/u.exec(text) ?? [];
  return credit(name, role);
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
    credits: linkedNames(rows.get("著者")).map(bookwalkerCredit),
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
