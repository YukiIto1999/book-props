import { Codes, type BookCodes } from "./codes.ts";
import { credit } from "./credits.ts";
import { countsPages, type Row } from "./evidence.ts";
import {
  clean,
  date,
  direct,
  optionalField,
  sharedImage,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

/** What a Rakuten Books product page says about whether it sells a book. */
export type RakutenFacts = { rows: readonly Row[]; authors: number };

// Rows only discs, recordings and games carry.
const mediaRow = /^(?:収録時間|ディスク枚数|品番|収録曲|対応機種|機種)$/;

/** The codes of the book a Rakuten Books page sells, or undefined when it shows no book. */
export function rakutenBook({ rows, authors }: RakutenFacts): BookCodes | undefined {
  const codes = new Codes();
  for (const [label, value] of rows) codes.row(label, value);
  const media = rows.some(([label]) => mediaRow.test(label.normalize("NFKC").trim()));
  const book = codes.publicationCode() || rows.some(countsPages) || (authors > 0 && !media);
  return book ? codes.collected() : undefined;
}

function extract(doc: Document, page: URL): PageReading | undefined {
  const heading = doc.querySelector('h1[itemprop="name"]');
  const name = direct(heading);
  if (!name || !heading) return undefined;
  const rows = [...doc.querySelectorAll("li.productInfo")].flatMap((row) => {
    const label = clean(row.querySelector(".category")?.textContent);
    const value = clean(row.querySelector(".categoryValue")?.textContent);
    return label && value ? [[label, value] as const] : [];
  });
  const fields = new Map(rows);
  const authors = [...heading.querySelectorAll(".authorLink a")].flatMap(
    (link) => clean(link.textContent) ?? [],
  );
  const codes = rakutenBook({ rows, authors: authors.length });
  if (!codes) return undefined;
  return {
    heading: titleStatement(name),
    ...codes,
    credits: authors.map((author) => credit(author)),
    // 楽天は出版社を「発行元」と表示する商品がある。「発売元」は販売を担う別の会社なので使わない。
    ...optionalField("publisher", fields.get("出版社") ?? fields.get("発行元")),
    ...optionalField("publishedOn", date(fields.get("発売日"))),
    ...optionalField("cover", sharedImage(doc, page.href)),
  };
}

export const rakuten: Store = {
  name: "楽天ブックス",
  url: "https://books.rakuten.co.jp/",
  patterns: ["https://books.rakuten.co.jp/rb/*"],
  product: /^\/rb\/([0-9]+)\/?$/,
  parts: { selector: 'h1[itemprop="name"], li.productInfo' },
  search: querySearch("search", "sitem"),
  extract,
};
