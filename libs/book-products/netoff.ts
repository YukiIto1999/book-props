import { Codes, hasGtinCheck } from "./codes.ts";
import { listedCredits } from "./credits.ts";
import {
  clean,
  date,
  httpsImage,
  labelledCells,
  names,
  optionalField,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

/**
 * The title and edition of a heading that closes with a note and then the size, as in
 * `段ボール包装技術入門＜第8改訂版＞/単行本`. A note of anything else, such as the volume of
 * `大活字本＜1＞` or the volumes a set holds, belongs to the title.
 */
export function netoffTitle(
  heading: string,
  size?: string,
): readonly [title: string, edition?: string] {
  const named = size && heading.endsWith(`/${size}`) ? heading.slice(0, -size.length - 1) : heading;
  const [, title, note] = /^(.*\S)\s*＜([^＜＞]+)＞$/u.exec(named) ?? [];
  if (!title || !note) return [named];
  return note.endsWith("版") ? [title, note] : [`${title} ${note}`];
}

/**
 * The ISBN of the detail list, which leaves the prefix 978 off most ISBN-13s, as `4754732899` for
 * `9784754732899`: ten digits, but with the check digit of the thirteen. A true ISBN-10 stays.
 */
export function netoffIsbn(written?: string): string | undefined {
  const whole = `978${written}`;
  return /^\d{13}$/.test(whole) && hasGtinCheck(whole) ? whole : written;
}

function extract(doc: Document, page: URL): PageReading | undefined {
  const heading = clean(doc.querySelector(".l-product__main-title")?.textContent);
  const rows = labelledCells(doc, ".l-product__detail-list > dt");
  const row = (label: string) => clean(rows.get(label)?.textContent);
  // Only books have the row, which a set leaves empty; discs and games have a catalog number instead.
  if (!heading || !rows.has("ISBN")) return undefined;
  const [title, edition] = netoffTitle(heading, row("サイズ"));
  const codes = new Codes();
  codes.isbnText(netoffIsbn(row("ISBN")));
  const authors = [...doc.querySelectorAll(".l-product__author-name")].flatMap(
    (name) => clean(name.textContent) ?? [],
  );
  const cover = doc.querySelector(".l-product__image img")?.getAttribute("src");
  return {
    heading: titleStatement(title, edition),
    authors: names(listedCredits(authors)),
    ...codes.collected(),
    ...optionalField("publisher", row("出版社")),
    ...optionalField("publishedOn", date(row("発売年月日"))),
    // A book without a picture shows the store's own `noimage_book_01.gif`.
    ...optionalField(
      "cover",
      cover?.includes("/noimage") ? undefined : httpsImage(cover, page.href),
    ),
  };
}

export const netoff: Store = {
  name: "ネットオフ",
  url: "https://www.netoff.co.jp/",
  patterns: ["https://www.netoff.co.jp/detail/*"],
  product: /^\/detail\/([0-9]+)\/?$/,
  parts: {
    selector:
      ".l-product__main-title, .l-product__author-name, .l-product__image, .l-product__detail-list",
  },
  search: querySearch("cmdtyallsearch/", "word"),
  extract,
};
