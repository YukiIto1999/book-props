import { credited, displayName, knownRoles } from "./credits.ts";
import { clean, direct, names } from "./page-text.ts";
import { schemaAttributes, schemaBook, schemaParts, type SchemaStore } from "./schema-book.ts";
import { querySearch } from "./store.ts";

// What tells an author from others of the same name, as in `上野誠（文学） 著`.
const namesake = /（([\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}ー・]{2,})）(?= |$)/u;

/**
 * Each person of the one text the store writes for all of a book's people, with the role: after the
 * name, as in `マイク・ジュリアン 著,松浦隼人 訳`, or before it, as in `著:Thomas,David,翻訳:雅章, 村上`,
 * where a name may itself contain a comma.
 */
export function valuebooksCredits(text: string): string[] {
  if (/^(?:Unknown|[^\s,:A-Za-z]+):/u.test(text)) {
    return text.split(/,\s*(?=[^\s,:]+:)/u).map((credit) => {
      const mark = credit.indexOf(":");
      return credited(displayName(credit.slice(mark + 1)), credit.slice(0, mark));
    });
  }
  return text.split(/[,，]/u).map((entry) => {
    const credit = entry.replace(namesake, (note, words: string) =>
      knownRoles(words) ? note : "",
    );
    // The Vault tells the given name of `水原 文` from the role of `谷川俊太郎 文`.
    if (/\s[文絵画]$/u.test(credit)) return credit;
    const [, name, role] = /^(.*\S)\s+[〔［]?([^\s〔〕［］]+)[〕］]?$/u.exec(credit) ?? [];
    // The Vault takes off some more roles than it keeps, and any other word is part of the name.
    return name && role && knownRoles(role) ? credited(name, role) : credit;
  });
}

export const valuebooks: SchemaStore = {
  extract(doc, page, id) {
    const reading = schemaBook.call(this, doc, page, id);
    return reading && { ...reading, authors: names(reading.authors.flatMap(valuebooksCredits)) };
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
