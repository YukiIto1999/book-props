import { readFileSync } from "node:fs";
import {
  initSync,
  pageAuthors,
  pageEdition,
} from "../../../pkg/book-props-statement/book_props_statement.js";

initSync({
  module: readFileSync(
    new URL("../../../pkg/book-props-statement/book_props_statement_bg.wasm", import.meta.url),
  ),
});

/** The reader both runtimes hand to `readProduct`. */
export const reader = { pageEdition, pageAuthors };

/** The title and label the reader makes of what a page states about them. */
export const readStatement = ({ title, statements, works }) =>
  pageEdition(title, statements, works);

/** The authors, as a product carries them to the Vault, that the reader makes of a page's credits. */
export const readAuthors = pageAuthors;
