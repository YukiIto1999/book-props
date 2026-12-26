import { Codes } from "./codes.ts";
import {
  clean,
  httpsImage,
  names,
  optionalField,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { entries, hasType } from "./schema-book.ts";
import { querySearch, type Store } from "./store.ts";

// The used-book dealers' union sells books alone, so its page calls each one only a Product.
function extract(doc: Document, page: URL, id: string): PageReading | undefined {
  const book = [...doc.querySelectorAll('script[type="application/ld+json"]')]
    .flatMap((script) => [...entries(script.textContent)])
    .find((entry) => hasType(entry, "Product") && entry.sku === id);
  const name = typeof book?.name === "string" ? clean(book.name) : undefined;
  if (!book || !name) return undefined;
  const codes = new Codes();
  codes.isbnText(book.isbn);
  const cover = httpsImage(book.image, page.href);
  return {
    heading: titleStatement(name),
    authors: names(book.author),
    ...codes.collected(),
    ...optionalField("publisher", names(book.publisher)[0]),
    // A book without a photograph carries the store's logo instead.
    ...optionalField("cover", cover?.startsWith(`${kosho.url}upload/`) ? cover : undefined),
  };
}

export const kosho: Store = {
  name: "日本の古本屋",
  url: "https://www.kosho.or.jp/",
  patterns: ["https://www.kosho.or.jp/products/detail.php?*"],
  product: /^\/products\/detail\.php$/,
  parameter: "product_id",
  parts: { selector: 'script[type="application/ld+json"]', attributes: ["type"] },
  search: querySearch("products/list.php?mode=search", "search_word"),
  extract,
};
