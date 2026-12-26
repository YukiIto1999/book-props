import {
  clean,
  date,
  linkedNames,
  names,
  optionalField,
  sharedImage,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

function extract(doc: Document, page: URL): PageReading | undefined {
  const title = clean(doc.querySelector(".product-detail-desc-title")?.textContent);
  // The page translates its row labels, but not the values, for a browser set to English.
  const rows = new Map<string, Element>();
  for (const line of doc.querySelectorAll(".product-detail-spec-table tr")) {
    const [label, value] = line.querySelectorAll("td");
    const name = clean(label?.textContent);
    if (name && value) rows.set(name, value);
  }
  const row = (...labels: string[]) =>
    labels.map((label) => rows.get(label)).find((value) => value !== undefined);
  // The store writes the kind before the size, as in `同人誌 - 小説/ 文庫 184p` or `書籍 - コミック/ B6`.
  if (
    !title ||
    !/^(?:同人誌|書籍)/u.test(clean(row("種別/サイズ", "Type/Size")?.textContent) ?? "")
  ) {
    return undefined;
  }
  return {
    heading: titleStatement(title),
    authors: names(linkedNames(row("作家", "著者", "Creator", "Author"))),
    isbns: [],
    ...optionalField(
      "publisher",
      linkedNames(row("サークル名", "出版社", "Circle Name", "Publisher"))[0],
    ),
    ...optionalField(
      "publishedOn",
      date(clean(row("発行日", "発売日", "Publication Date", "Release Date")?.textContent)),
    ),
    ...optionalField("cover", sharedImage(doc, page.href)),
  };
}

export const toranoana: Store = {
  name: "とらのあな",
  url: "https://ecs.toranoana.jp/",
  // 成人向けの売り場は別のホストにあり、商品ページの形は同じである。
  hosts: ["ec.toranoana.jp"],
  patterns: ["https://ecs.toranoana.jp/*/ec/item/*", "https://ec.toranoana.jp/*/ec/item/*"],
  product: /^\/[a-z_]+\/ec\/item\/([0-9]+)\/?$/,
  parts: { selector: ".product-detail-desc-title, .product-detail-spec-table" },
  search: querySearch("tora/ec/app/catalog/list", "searchWord"),
  extract,
};
