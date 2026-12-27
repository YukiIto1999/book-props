import { amazon } from "./amazon.ts";
import { bookoff } from "./bookoff.ts";
import { booth } from "./booth.ts";
import { bookwalker } from "./bookwalker.ts";
import { kinokuniya } from "./kinokuniya.ts";
import { kosho } from "./kosho.ts";
import { melonbooks } from "./melonbooks.ts";
import { netoff } from "./netoff.ts";
import type { PageReading } from "./page-text.ts";
import { rakuten } from "./rakuten.ts";
import { productOf, type Store } from "./store.ts";
import { surugaya } from "./surugaya.ts";
import { toranoana } from "./toranoana.ts";
import { valuebooks } from "./valuebooks.ts";

/** Every supported store, in the order the settings page lists them. */
const stores = [
  ["amazon", amazon],
  ["rakuten", rakuten],
  ["valuebooks", valuebooks],
  ["bookoff", bookoff],
  ["netoff", netoff],
  ["kinokuniya", kinokuniya],
  ["bookwalker", bookwalker],
  ["surugaya", surugaya],
  ["kosho", kosho],
  ["booth", booth],
  ["toranoana", toranoana],
  ["melonbooks", melonbooks],
] as const satisfies readonly (readonly [string, Store])[];

type Site = (typeof stores)[number][0];

export const sites: readonly Pick<Store, "name" | "url" | "patterns" | "search">[] = stores.map(
  ([, store]) => store,
);

function storeOf(url: string) {
  const page = URL.parse(url);
  if (!page) return undefined;
  for (const [site, store] of stores) {
    const id = productOf(store, page);
    if (id) return { site, store, page, id };
  }
  return undefined;
}

export function siteOf(url: string): Site | undefined {
  return storeOf(url)?.site;
}

/** The address of the product `url` shows and nothing more: no tracking parameter, no fragment. */
export function productAddress(url: string): URL | undefined {
  const product = storeOf(url);
  if (!product) return undefined;
  const address = new URL(product.page.pathname, product.page);
  const { parameter } = product.store;
  if (parameter !== undefined) address.searchParams.set(parameter, product.id);
  return address;
}

/** The parts of a product page whose redraw may show another book: the parts its extractor reads. */
export function productParts(url: string): Store["parts"] | undefined {
  return storeOf(url)?.store.parts;
}

export { readProduct, type PageReading } from "./page-text.ts";

// Returns an unvalidated reading; consumers must decode it, and what `readProduct` makes of it, with their wire schema.
export function extractProduct(doc: Document, url = doc.URL): PageReading | undefined {
  const product = storeOf(url);
  return product?.store.extract(doc, product.page, product.id);
}
