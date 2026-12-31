import { credit, invertedCredit, type Credit } from "./credits.ts";
import { clean, direct } from "./page-text.ts";
import { schemaAttributes, schemaBook, schemaParts, type SchemaStore } from "./schema-book.ts";
import { querySearch } from "./store.ts";

/**
 * Each person of the one text the store writes for all of a book's people, with the role: after the
 * name, as in `マイク・ジュリアン 著,松浦隼人 訳`, or before it, as in `著:Thomas,David,翻訳:雅章, 村上`,
 * where a name may itself contain a comma.
 */
export function valuebooksCredits(text: string): Credit[] {
  if (/^(?:Unknown|[^\s,:A-Za-z]+):/u.test(text)) {
    return text.split(/,\s*(?=[^\s,:]+:)/u).map((entry) => {
      const mark = entry.indexOf(":");
      return invertedCredit(entry.slice(mark + 1), entry.slice(0, mark));
    });
  }
  return text.split(/[,，]/u).map((entry) => {
    // A note says what the person did, as in `岩本 正恵（翻訳）`, or tells the person from others of the
    // same name, as in `上野誠（文学） 著`. What follows it is a role.
    const [, name = entry, note, role] =
      /^(.*\S)\s*（([^（）]+)）(?:\s+(\S+))?$/u.exec(entry) ?? [];
    return credit(name, [note, role].filter(Boolean).join("、"));
  });
}

export const valuebooks: SchemaStore = {
  extract(doc, page, id) {
    const reading = schemaBook.call(this, doc, page, id);
    return (
      reading && {
        ...reading,
        credits: reading.credits.flatMap(({ name }) => valuebooksCredits(name)),
      }
    );
  },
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
