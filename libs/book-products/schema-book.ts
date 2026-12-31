import { Codes } from "./codes.ts";
import { credit } from "./credits.ts";
import type { Row } from "./evidence.ts";
import {
  hasType,
  isEntry,
  jsonLdSelector,
  scriptEntries,
  values,
  type Entry,
  type Scripts,
} from "./json-ld.ts";
import {
  clean,
  date,
  httpsImage,
  names,
  optionalField,
  publisherName,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { productOf, type Store } from "./store.ts";

/** A store that describes its book in schema.org JSON-LD, and how its pages differ. */
export type SchemaStore = Store & {
  /** The store describes the book on the enclosing product, not on each format. */
  readonly bookOnProduct: boolean;
  /** Detail rows that describe the page's own product, unlike lists elsewhere on the page. */
  rows(doc: Document): readonly Row[];
  /** The release date as the page writes it. */
  released(doc: Document, rows: readonly Row[]): string | undefined;
};

function isBook(entry: Entry, store: SchemaStore): boolean {
  if (hasType(entry, "Book")) return true;
  return (
    store.bookOnProduct &&
    values(entry.workExample).some((example) => isEntry(example) && hasType(example, "Book"))
  );
}

function address(value: unknown): string | undefined {
  const raw = isEntry(value) ? (value["@id"] ?? value.url) : value;
  return typeof raw === "string" ? raw.trim() || undefined : undefined;
}

type ResolveLink = (value: unknown) =>
  | {
      here: boolean;
      otherProduct: boolean;
      key: string;
      fragmentOnly: boolean;
    }
  | undefined;

// Detached documents parsed by Obsidian don't have the store's base URL. Resolve against
// the requested page, accepting a canonical only when it identifies that same product.
function pageLinks(
  page: URL,
  store: SchemaStore,
  id: string,
  canonical?: string | null,
): ResolveLink {
  const preferred = canonical ? URL.parse(canonical, page) : null;
  const base = preferred && productOf(store, preferred) === id ? preferred : page;
  return (value) => {
    const text = address(value);
    if (!text) return undefined;
    const link = URL.parse(text, base);
    if (!link) return undefined;
    const number = productOf(store, link);
    const here = number === id;
    return {
      here,
      otherProduct: link.origin !== page.origin || (!here && number !== undefined),
      // Fragments distinguish entities within a graph, even with tracking parameters on the page.
      key: here ? page.origin + page.pathname + link.hash : link.href,
      fragmentOnly: text.startsWith("#"),
    };
  };
}

function describesPage(entry: Entry, resolve: ResolveLink): boolean {
  if (
    entry["@type"] &&
    !values(entry["@type"]).some((type) => typeof type === "string" && type.endsWith("Page"))
  )
    return false;
  return (
    (entry.url === undefined || resolve(entry.url)?.here === true) &&
    (entry["@id"] === undefined || resolve(entry["@id"])?.here === true)
  );
}

function mainEntities(entries: Entry[], resolve: ResolveLink, store: SchemaStore) {
  const inline = new Set<Entry>();
  const keys = new Set<string>();
  let declared = false;
  for (const entry of entries) {
    if (!describesPage(entry, resolve)) continue;
    declared = true;
    for (const entity of values(entry.mainEntity)) {
      if (isEntry(entity) && isBook(entity, store) && entity.name) {
        inline.add(entity);
      } else {
        const key = resolve(entity)?.key;
        if (key) keys.add(key);
      }
    }
  }
  return {
    declared,
    inline,
    names(key: string | undefined) {
      return key !== undefined && keys.has(key);
    },
  };
}

/** The book the page identifies, never whichever book happened to appear first. */
export function mainBook(
  store: SchemaStore,
  page: URL,
  id: string,
  scripts: Scripts,
  canonical?: string | null,
): Entry | undefined {
  const resolve = pageLinks(page, store, id, canonical);
  const books: Entry[] = [];
  const pages: Entry[] = [];
  let otherProduct = false;
  for (const entry of scriptEntries(scripts)) {
    if (isBook(entry, store)) books.push(entry);
    else if (hasType(entry, "Product")) otherProduct = true;
    if (entry.mainEntity) pages.push(entry);
  }
  const main = mainEntities(pages, resolve, store);
  for (const book of main.inline) books.push(book);
  const matches = books.filter((book) => {
    const url = resolve(book.url);
    if (book.url !== undefined && !url?.here) return false;
    if (book.mainEntityOfPage !== undefined && !resolve(book.mainEntityOfPage)?.here) return false;
    const id = resolve(book["@id"]);
    if (id?.otherProduct) return false;
    if (main.declared) return main.inline.has(book) || main.names(id?.key) || main.names(url?.key);
    if (book.mainEntityOfPage) return true;
    const location = url ?? id;
    if (location) return !location.fragmentOnly && location.here;
    // Some store pages publish just one unlinked book. Don't guess among multiple products.
    return books.length === 1 && !otherProduct && !pages.length;
  });
  if (matches.length === 1) return matches[0];
  if (main.declared) return undefined;
  const primary = matches.filter((book) => book.mainEntityOfPage);
  return primary.length === 1 ? primary[0] : undefined;
}

export function schemaBook(
  this: SchemaStore,
  doc: Document,
  page: URL,
  id: string,
): PageReading | undefined {
  const book = mainBook(
    this,
    page,
    id,
    doc.querySelectorAll(jsonLdSelector),
    doc.querySelector('link[rel~="canonical"]')?.getAttribute("href"),
  );
  if (!book || typeof book.name !== "string") return undefined;
  const name = clean(book.name);
  if (!name) return undefined;
  const codes = new Codes();
  codes.isbnText(book.isbn);
  for (const gtin of [book.gtin13, book.gtin8, book.gtin].flat()) codes.gtin(gtin);
  const rows = this.rows(doc);
  for (const [label, value] of rows) codes.row(label, value);
  return {
    heading: titleStatement(name, book.bookEdition),
    credits: names(book.author).map((author) => credit(author)),
    ...codes.collected(),
    ...optionalField("publisher", publisherName(book.publisher ?? book.brand)),
    ...optionalField("publishedOn", date(this.released(doc, rows))),
    ...optionalField("cover", httpsImage(book.image, page.href)),
  };
}

/** The parts every schema store's extraction reads: its JSON-LD and canonical link. */
export const schemaParts = `${jsonLdSelector}, link[rel~="canonical"]`;
/** Retyping a script or relinking a link changes which of those parts describe the page. */
export const schemaAttributes = ["href", "type", "rel"] as const;
