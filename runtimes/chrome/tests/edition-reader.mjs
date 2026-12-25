import { readFileSync } from "node:fs";
import { initSync, pageEdition } from "../../../pkg/book-props-edition/book_props_edition.js";

initSync({
  module: readFileSync(
    new URL("../../../pkg/book-props-edition/book_props_edition_bg.wasm", import.meta.url),
  ),
});

/** The title and label the reader makes of what a page states about them. */
export const readStatement = ({ title, statements, works }) =>
  pageEdition(title, statements, works);
