/** Selects the scripts in which a page describes itself in schema.org JSON-LD. */
export const jsonLdSelector = 'script[type="application/ld+json"]';

/** The scripts `jsonLdSelector` finds; only their text is read. */
export type Scripts = Iterable<{ textContent: string | null }>;

export type Entry = Record<string, unknown>;

export function isEntry(value: unknown): value is Entry {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function values(value: unknown): readonly unknown[] {
  return Array.isArray(value) ? value : [value];
}

export function hasType(entry: Entry, type: string): boolean {
  return values(entry["@type"]).includes(type);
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

export function* scriptEntries(scripts: Scripts): Generator<Entry> {
  for (const script of scripts) yield* entries(script.textContent);
}

/** The first product the scripts describe that is the page's own, for a page that lists others too. */
export function productEntry(
  scripts: Scripts,
  own: (product: Entry) => boolean = () => true,
): Entry | undefined {
  for (const entry of scriptEntries(scripts)) {
    if (hasType(entry, "Product") && own(entry)) return entry;
  }
  return undefined;
}
