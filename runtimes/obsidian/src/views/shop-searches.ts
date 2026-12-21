import { sites } from "@book-props/book-products";

export type ShopSearch = Readonly<{ name: string; url: string }>;

/** 本棚の検索語で、登録していない本を書店で探すリンク。 */
export function shopSearches(text: string): ShopSearch[] {
  const query = text.trim().replace(/\s+/g, " ");
  if (!query) return [];
  return sites.flatMap((site) => {
    const url = site.search(query);
    return url ? [{ name: site.name, url }] : [];
  });
}
