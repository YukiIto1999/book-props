import type { PageReading } from "./page-text.ts";

/** What one bookstore's product pages need: where they are, what to watch, and how to read them. */
export type Store = {
  readonly name: string;
  /** The store's top page: its https origin followed by `/`. */
  readonly url: string;
  /** Other hosts that serve the same products; `*.` stands for one subdomain per shop. */
  readonly hosts?: readonly string[];
  /** Chrome match patterns that cover every product page `product` accepts. */
  readonly patterns: readonly string[];
  /** Matches only the path of a product page, capturing the product's number on the store. */
  readonly product: RegExp;
  /** The query parameter that holds the product's number, for a store whose path does not. */
  readonly parameter?: string;
  /**
   * The parts of a product page whose redraw may show another book: the parts `extract` reads,
   * and the attributes of them whose change may, such as a canonical link's `href`.
   */
  readonly parts: { readonly selector: string; readonly attributes?: readonly string[] };
  extract(doc: Document, page: URL, id: string): PageReading | undefined;
  search(query: string): string | undefined;
};

export function querySearch(path: string, parameter: string): Store["search"] {
  return function (this: Pick<Store, "url">, query: string) {
    const url = new URL(path, this.url);
    url.searchParams.set(parameter, query);
    return url.href;
  };
}

/** A search whose address holds the words in its path, unless they would change that path. */
export function pathSearch(path: string): Store["search"] {
  return function (this: Pick<Store, "url">, query: string) {
    const base = this.url + path;
    const url = new URL(base + encodeURIComponent(query)).href;
    return url.startsWith(base) && decodeURIComponent(url.slice(base.length)) === query
      ? url
      : undefined;
  };
}

// The trailing `/` keeps another host, port or credentials from passing as the store's.
function serves(store: Store, link: URL): boolean {
  if (link.href.startsWith(store.url)) return true;
  return (store.hosts ?? []).some((host) =>
    host.startsWith("*.")
      ? link.hostname.endsWith(host.slice(1)) && link.href.startsWith(`https://${link.hostname}/`)
      : link.href.startsWith(`https://${host}/`),
  );
}

/** The number of the product `link` shows, when it is a product page of `store` itself. */
export function productOf(store: Store, link: URL): string | undefined {
  if (!serves(store, link)) return undefined;
  const path = store.product.exec(link.pathname);
  if (!path || store.parameter === undefined) return path?.[1];
  return /^[0-9]+$/.exec(link.searchParams.get(store.parameter) ?? "")?.[0];
}
