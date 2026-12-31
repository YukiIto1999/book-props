import { readProduct } from "@book-props/book-products";
import { product, type Product } from "@book-props/vault-contract";
import initialize, {
  pageAuthors,
  pageEdition,
  type InitOutput,
} from "../../../../pkg/book-props-statement/book_props_statement.js";
import { pageReading } from "./wire.ts";

let wasm: Promise<InitOutput> | undefined;

/**
 * The schema-valid book a content script's reading of its page shows, once the statement reader makes its title,
 * label and authors; none when the reading is malformed or the page contradicts itself.
 */
export async function readPage(value: unknown): Promise<Product | undefined> {
  const reading = pageReading.safeParse(value);
  if (!reading.success) return undefined;
  await (wasm ??= initialize({
    module_or_path: chrome.runtime.getURL("book_props_statement_bg.wasm"),
  }));
  const parsed = product.safeParse(readProduct(reading.data, { pageEdition, pageAuthors }));
  return parsed.success ? parsed.data : undefined;
}
