import { Codes } from "./codes.ts";
import type { Row } from "./evidence.ts";
import {
  clean,
  date,
  direct,
  httpsImage,
  names,
  optionalField,
  titleEvidence,
  type ProductEvidence,
} from "./page-text.ts";
import { productOf, querySearch, type Store } from "./store.ts";

/** A store that describes its book in schema.org JSON-LD, and how its pages differ. */
type SchemaStore = Store & {
  /** The store describes the book on the enclosing product, not on each format. */
  readonly bookOnProduct: boolean;
  /** Detail rows that describe the page's own product, unlike lists elsewhere on the page. */
  rows(doc: Document): readonly Row[];
  /** The release date as the page writes it. */
  released(doc: Document, rows: readonly Row[]): string | undefined;
};

type Entry = Record<string, unknown>;

function isEntry(value: unknown): value is Entry {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function values(value: unknown): readonly unknown[] {
  return Array.isArray(value) ? value : [value];
}

function hasType(entry: Entry, type: string): boolean {
  return values(entry["@type"]).includes(type);
}

function isBook(entry: Entry, store: SchemaStore): boolean {
  if (hasType(entry, "Book")) return true;
  return (
    store.bookOnProduct &&
    values(entry.workExample).some((example) => isEntry(example) && hasType(example, "Book"))
  );
}

// Never descend through recommendations, lists or offers in search of a book.
function* entries(text: string | null): Generator<Entry> {
  if (!text) return;
  const pending: unknown[] = [];
  try {
    pending.push(JSON.parse(text));
  } catch {
    return;
  }
  while (pending.length) {
    const item = pending.pop();
    if (Array.isArray(item)) {
      for (const child of item) pending.push(child);
    } else if (isEntry(item)) {
      yield item;
      if (item["@graph"]) pending.push(item["@graph"]);
    }
  }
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

function* scriptEntries(scripts: Iterable<{ textContent: string | null }>): Generator<Entry> {
  for (const script of scripts) yield* entries(script.textContent);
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
  scripts: Iterable<{ textContent: string | null }>,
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

function schemaBook(
  this: SchemaStore,
  doc: Document,
  page: URL,
  id: string,
): ProductEvidence | undefined {
  const book = mainBook(
    this,
    page,
    id,
    doc.querySelectorAll('script[type="application/ld+json"]'),
    doc.querySelector('link[rel~="canonical"]')?.getAttribute("href"),
  );
  if (!book || typeof book.name !== "string") return undefined;
  const name = clean(book.name);
  const title = name && titleEvidence(name, book.bookEdition);
  if (!title) return undefined;
  const codes = new Codes();
  codes.isbnText(book.isbn);
  for (const gtin of [book.gtin13, book.gtin8, book.gtin].flat()) codes.gtin(gtin);
  const rows = this.rows(doc);
  for (const [label, value] of rows) codes.row(label, value);
  return {
    ...title,
    authors: names(book.author),
    ...codes.collected(),
    ...optionalField("publisher", names(book.publisher ?? book.brand)[0]),
    ...optionalField("publishedOn", date(this.released(doc, rows))),
    ...optionalField("cover", httpsImage(book.image, page.href)),
  };
}

/** The parts every schema store's extraction reads: its JSON-LD and canonical link. */
const schemaParts = 'script[type="application/ld+json"], link[rel~="canonical"]';
/** Retyping a script or relinking a link changes which of those parts describe the page. */
const schemaAttributes = ["href", "type", "rel"] as const;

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
  search(query) {
    const base = this.url + "search/keyword/";
    const url = new URL(base + encodeURIComponent(query)).href;
    return url.startsWith(base) && decodeURIComponent(url.slice(base.length)) === query
      ? url
      : undefined;
  },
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
