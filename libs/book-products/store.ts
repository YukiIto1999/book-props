import type { ProductEvidence } from "./page-text.ts";

/** What one bookstore's product pages need: where they are, what to watch, and how to read them. */
export type Store = {
  readonly name: string;
  /** The store's top page: its https origin followed by `/`. Every page of the store starts with it. */
  readonly url: string;
  /** Chrome match patterns that cover every product page `product` accepts. */
  readonly patterns: readonly string[];
  /** Matches only the path of a product page, capturing the product's number on the store. */
  readonly product: RegExp;
  /**
   * The parts of a product page whose redraw may show another book: the parts `extract` reads,
   * and the attributes of them whose change may, such as a canonical link's `href`.
   */
  readonly parts: { readonly selector: string; readonly attributes?: readonly string[] };
  extract(doc: Document, page: URL, id: string): ProductEvidence | undefined;
  search(query: string): string | undefined;
};

export function querySearch(path: string, parameter: string): Store["search"] {
  return function (this: Pick<Store, "url">, query: string) {
    const url = new URL(path, this.url);
    url.searchParams.set(parameter, query);
    return url.href;
  };
}

/** The number of the product `link` shows, when it is a product page of `store` itself. */
export function productOf(store: Store, link: URL): string | undefined {
  // The trailing `/` keeps another host, port or credentials from passing as the store's.
  return link.href.startsWith(store.url) ? store.product.exec(link.pathname)?.[1] : undefined;
}
