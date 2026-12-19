export type SchemaSite = "bookoff" | "valuebooks";

type Entry = Record<string, unknown>;

/** Only these paths identify a product. A ValueBooks title slug is not part of its identity. */
export function schemaPage(hostname: string, pathname: string) {
  if (hostname === "www.valuebooks.jp") {
    const id = /\/bp\/(VS[0-9]+)\/?$/.exec(pathname)?.[1];
    if (id) return { site: "valuebooks" as const, id };
  }
  if (hostname === "shopping.bookoff.co.jp") {
    const id = /^\/(?:used|new)\/([0-9]+)\/?$/.exec(pathname)?.[1];
    if (id) return { site: "bookoff" as const, id };
  }
  return undefined;
}

function isEntry(value: unknown): value is Entry {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function values(value: unknown): readonly unknown[] {
  return Array.isArray(value) ? value : [value];
}

function hasType(entry: Entry, type: string): boolean {
  return values(entry["@type"]).includes(type);
}

function isBook(entry: Entry, site: SchemaSite): boolean {
  if (hasType(entry, "Book")) return true;
  // BOOKOFF describes the book on the enclosing product, not on each format.
  return (
    site === "bookoff" &&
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
function pageLinks(page: URL, id: string, canonical?: string | null): ResolveLink {
  const samePage = (link: URL, number: string | undefined) =>
    link.origin === page.origin && !link.username && !link.password && number === id;
  const preferred = canonical ? URL.parse(canonical, page) : null;
  const base =
    preferred && samePage(preferred, schemaPage(preferred.hostname, preferred.pathname)?.id)
      ? preferred
      : page;
  return (value) => {
    const text = address(value);
    if (!text) return undefined;
    const link = URL.parse(text, base);
    if (!link) return undefined;
    const number = schemaPage(link.hostname, link.pathname)?.id;
    const here = samePage(link, number);
    return {
      here,
      otherProduct: !here && number !== undefined,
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

function mainEntities(entries: Entry[], resolve: ResolveLink, site: SchemaSite) {
  const inline = new Set<Entry>();
  const keys = new Set<string>();
  let declared = false;
  for (const entry of entries) {
    if (!describesPage(entry, resolve)) continue;
    declared = true;
    for (const entity of values(entry.mainEntity)) {
      if (isEntry(entity) && isBook(entity, site) && entity.name) {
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
  url: string,
  scripts: Iterable<{ textContent: string | null }>,
  canonical?: string | null,
): Entry | undefined {
  const page = new URL(url);
  const product = schemaPage(page.hostname, page.pathname);
  if (!product) return undefined;
  const resolve = pageLinks(page, product.id, canonical);
  const books: Entry[] = [];
  const pages: Entry[] = [];
  let otherProduct = false;
  for (const entry of scriptEntries(scripts)) {
    if (isBook(entry, product.site)) books.push(entry);
    else if (hasType(entry, "Product")) otherProduct = true;
    if (entry.mainEntity) pages.push(entry);
  }
  const main = mainEntities(pages, resolve, product.site);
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
