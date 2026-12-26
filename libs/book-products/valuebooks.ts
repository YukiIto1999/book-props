import { clean, direct } from "./page-text.ts";
import { schemaAttributes, schemaBook, schemaParts, type SchemaStore } from "./schema-book.ts";
import { querySearch } from "./store.ts";

export const valuebooks: SchemaStore = {
  extract: schemaBook,
  search: querySearch("search", "keyword"),
  name: "バリューブックス",
  url: "https://www.valuebooks.jp/",
  patterns: ["https://www.valuebooks.jp/bp/*", "https://www.valuebooks.jp/*/bp/*"],
  // A title slug may precede the product number, but it is not part of the product's identity.
  product: /\/bp\/(VS[0-9]+)\/?$/,
  parts: { selector: schemaParts, attributes: schemaAttributes },
  bookOnProduct: false,
  rows: () => [],
  released(doc) {
    const row = [...doc.querySelectorAll("li")].find((candidate) =>
      /^出版日[：:]/.test(clean(candidate.textContent) ?? ""),
    );
    return direct(row ?? null)
      ?.replace(/^出版日[：:]\s*/, "")
      .split(" ")[0];
  },
};
