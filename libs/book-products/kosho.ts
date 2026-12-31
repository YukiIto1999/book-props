import { Codes } from "./codes.ts";
import { credit } from "./credits.ts";
import { jsonLdSelector, productEntry } from "./json-ld.ts";
import {
  clean,
  httpsImage,
  names,
  optionalField,
  publisherName,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

// The used-book dealers' union sells books alone, so its page calls each one only a Product.
function extract(doc: Document, page: URL, id: string): PageReading | undefined {
  const book = productEntry(doc.querySelectorAll(jsonLdSelector), ({ sku }) => sku === id);
  const name = typeof book?.name === "string" ? clean(book.name) : undefined;
  if (!book || !name) return undefined;
  const codes = new Codes();
  codes.isbnText(book.isbn);
  const cover = httpsImage(book.image, page.href);
  return {
    heading: titleStatement(name),
    credits: names(book.author).map((author) => credit(author)),
    ...codes.collected(),
    ...optionalField("publisher", publisherName(book.publisher)),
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
  parts: { selector: jsonLdSelector, attributes: ["type"] },
  search: querySearch("products/list.php?mode=search", "search_word"),
  extract,
};
