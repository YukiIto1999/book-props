import { rakutenBook } from "./evidence.ts";
import {
  clean,
  date,
  direct,
  httpsImage,
  names,
  optionalField,
  titleEvidence,
  type ProductEvidence,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

function extract(doc: Document, page: URL): ProductEvidence | undefined {
  const heading = doc.querySelector('h1[itemprop="name"]');
  const name = direct(heading);
  const title = name && titleEvidence(name);
  if (!title || !heading) return undefined;
  const rows = [...doc.querySelectorAll("li.productInfo")].flatMap((row) => {
    const label = clean(row.querySelector(".category")?.textContent);
    const value = clean(row.querySelector(".categoryValue")?.textContent);
    return label && value ? [[label, value] as const] : [];
  });
  const fields = new Map(rows);
  const authors = names(
    [...heading.querySelectorAll(".authorLink a")].map((a) => clean(a.textContent)),
  );
  const codes = rakutenBook({ rows, authors: authors.length });
  if (!codes) return undefined;
  return {
    ...title,
    ...codes,
    authors,
    // 楽天は出版社を「発行元」と表示する商品がある。「発売元」は販売を担う別の会社なので使わない。
    ...optionalField("publisher", fields.get("出版社") ?? fields.get("発行元")),
    ...optionalField("publishedOn", date(fields.get("発売日"))),
    ...optionalField(
      "cover",
      httpsImage(
        doc.querySelector('meta[property="og:image"]')?.getAttribute("content"),
        page.href,
      ),
    ),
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
