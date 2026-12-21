import { amazon } from "./amazon.ts";
import type { ProductEvidence } from "./page-text.ts";
import { rakuten } from "./rakuten.ts";
import { bookoff, valuebooks } from "./schema-book.ts";
import { productOf, type Store } from "./store.ts";

/** Every supported store, in the order the settings page lists them. */
const stores = [
  ["amazon", amazon],
  ["rakuten", rakuten],
  ["valuebooks", valuebooks],
  ["bookoff", bookoff],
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

/** The parts of a product page whose redraw may show another book: the parts its extractor reads. */
export function productParts(url: string): Store["parts"] | undefined {
  return storeOf(url)?.store.parts;
}

// Returns unvalidated evidence; consumers must decode it with their wire schema before use.
export function extractProduct(doc: Document, url = doc.URL): ProductEvidence | undefined {
  const product = storeOf(url);
  return product?.store.extract(doc, product.page, product.id);
}
