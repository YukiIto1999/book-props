import { credited, listedCredits } from "./credits.ts";
import { clean, direct, names } from "./page-text.ts";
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

/**
 * Each person with the role the page notes after the name, which its JSON-LD leaves out. An older
 * listing notes a role once for the people it closes, as `【著】`, a newer one each person's own, as `(訳者)`.
 */
export function bookoffCredits(
  people: readonly (readonly [name: string, note: string])[],
): string[] {
  return people.some(([, note]) => note.startsWith("【"))
    ? listedCredits(people.map(([name, note]) => name + note))
    : people.map(([name, note]) => credited(name, note.replace(/[()]/g, "")));
}

function linkedPeople(doc: Document): [name: string, note: string][] {
  return [...doc.querySelectorAll(".productInformation__author a")].flatMap((link) => {
    const name = clean(link.textContent);
    // The note also carries the comma before the next person.
    const note = link.nextElementSibling?.matches("span")
      ? link.nextElementSibling.textContent
      : "";
    return name ? [[name, note.replace(/,\s*$/, "")] as [string, string]] : [];
  });
}

export const bookoff: SchemaStore = {
  extract(doc, page, id) {
    const reading = schemaBook.call(this, doc, page, id);
    const people = linkedPeople(doc);
    return reading && people.length
      ? { ...reading, authors: names(bookoffCredits(people)) }
      : reading;
  },
  search: pathSearch("search/keyword/"),
  name: "BOOKOFF",
  url: "https://shopping.bookoff.co.jp/",
  patterns: ["https://shopping.bookoff.co.jp/used/*", "https://shopping.bookoff.co.jp/new/*"],
  product: /^\/(?:used|new)\/([0-9]+)\/?$/,
  parts: {
    selector: `${schemaParts}, .productInformation__title, .productInformation__author, .productDetail__table`,
    attributes: schemaAttributes,
  },
  bookOnProduct: true,
  rows: detailTable,
  released: (_doc, rows) => rows.find(([label]) => label === "発売年月日")?.[1],
};
