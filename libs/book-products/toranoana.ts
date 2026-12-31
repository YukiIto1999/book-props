import { credit } from "./credits.ts";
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

function extract(doc: Document, page: URL): PageReading | undefined {
  const title = clean(doc.querySelector(".product-detail-desc-title")?.textContent);
  // The page translates its row labels, but not the values, for a browser set to English.
  const rows = labelledCells(doc, ".product-detail-spec-table tr > td:first-child");
  const row = (...labels: string[]) =>
    labels.map((label) => rows.get(label)).find((value) => value !== undefined);
  // The store writes the kind before the size, as in `同人誌 - 小説/ 文庫 184p` or `ムック - その他/ その他`.
  if (
    !title ||
    !/^(?:同人誌|書籍|ムック)/u.test(clean(row("種別/サイズ", "Type/Size")?.textContent) ?? "")
  ) {
    return undefined;
  }
  return {
    heading: titleStatement(withoutSaleNotes(title)),
    credits: linkedNames(row("作家", "Creator"), row("著者", "Author")).map((name) => credit(name)),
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
