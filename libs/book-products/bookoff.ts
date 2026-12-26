import { clean, direct } from "./page-text.ts";
import { schemaAttributes, schemaBook, schemaParts, type SchemaStore } from "./schema-book.ts";
import { pathSearch } from "./store.ts";

// BOOKOFF's detail table describes the page's own product, unlike lists elsewhere on the page.
function detailTable(doc: Document): [string, string][] {
  return [...doc.querySelectorAll(".productDetail__table tr")].flatMap((row) => {
    const label = clean(row.querySelector("th")?.textContent);
    const value = direct(row.querySelector("td"));
    return label && value ? [[label, value] as [string, string]] : [];
  });
}

export const bookoff: SchemaStore = {
  extract: schemaBook,
  search: pathSearch("search/keyword/"),
  name: "BOOKOFF",
  url: "https://shopping.bookoff.co.jp/",
  patterns: ["https://shopping.bookoff.co.jp/used/*", "https://shopping.bookoff.co.jp/new/*"],
  product: /^\/(?:used|new)\/([0-9]+)\/?$/,
  parts: {
    selector: `${schemaParts}, .productInformation__title, .productDetail__table`,
    attributes: schemaAttributes,
  },
  bookOnProduct: true,
  rows: detailTable,
  released: (_doc, rows) => rows.find(([label]) => label === "発売年月日")?.[1],
};
