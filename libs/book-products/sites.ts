import { amazon, amazonParts } from "./amazon.ts";
import { Codes } from "./codes.ts";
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
import { mainBook, schemaPage, type SchemaSite } from "./schema-book.ts";

export const sites = [
  { name: "Amazon", url: "https://www.amazon.co.jp/" },
  { name: "楽天ブックス", url: "https://books.rakuten.co.jp/" },
  { name: "バリューブックス", url: "https://www.valuebooks.jp/" },
  { name: "BOOKOFF", url: "https://shopping.bookoff.co.jp/" },
] as const;

type Site = "amazon" | "rakuten" | "valuebooks" | "bookoff";
export function siteOf(url: string): Site | undefined {
  try {
    const { protocol, hostname, pathname, port, username, password } = new URL(url);
    if (protocol !== "https:" || port || username || password) return undefined;
    if (
      hostname === "www.amazon.co.jp" &&
      /\/(?:dp|gp\/product)\/[A-Z0-9]{10}(?:\/|$)/.test(pathname)
    )
      return "amazon";
    if (hostname === "books.rakuten.co.jp" && /^\/rb\/[0-9]+\/?$/.test(pathname)) return "rakuten";
    return schemaPage(hostname, pathname)?.site;
  } catch {
    return undefined;
  }
}

/** The parts of a product page whose redraw may show another book: the parts its extractor reads. */
export function productParts(url: string): string | undefined {
  switch (siteOf(url)) {
    case "amazon":
      return amazonParts;
    case "rakuten":
      return 'h1[itemprop="name"], li.productInfo';
    case "valuebooks":
    case "bookoff":
      return 'script[type="application/ld+json"], link[rel~="canonical"], .productInformation__title, .productDetail__table';
  }
}

function rakuten(doc: Document, url: string): ProductEvidence | undefined {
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
      httpsImage(doc.querySelector('meta[property="og:image"]')?.getAttribute("content"), url),
    ),
  };
}

function detailTable(doc: Document): [string, string][] {
  return [...doc.querySelectorAll(".productDetail__table tr")].flatMap((row) => {
    const label = clean(row.querySelector("th")?.textContent);
    const value = direct(row.querySelector("td"));
    return label && value ? [[label, value] as [string, string]] : [];
  });
}

function releaseText(doc: Document, site: SchemaSite): string | undefined {
  if (site === "bookoff") return detailTable(doc).find(([label]) => label === "発売年月日")?.[1];
  const row = [...doc.querySelectorAll("li")].find((candidate) =>
    /^出版日[：:]/.test(clean(candidate.textContent) ?? ""),
  );
  return direct(row ?? null)
    ?.replace(/^出版日[：:]\s*/, "")
    .split(" ")[0];
}

function schemaBook(doc: Document, site: SchemaSite, url: string): ProductEvidence | undefined {
  const book = mainBook(
    url,
    doc.querySelectorAll('script[type="application/ld+json"]'),
    doc.querySelector('link[rel~="canonical"]')?.getAttribute("href"),
  );
  if (!book || typeof book.name !== "string") return undefined;
  const name = clean(book.name);
  const title = name && titleEvidence(name, book.bookEdition);
  if (!title) return undefined;
  const codes = new Codes();
  codes.isbnText(book.isbn);
  for (const gtin of [book.gtin13, book.gtin8, book.gtin].flat()) codes.gtin(gtin);
  // BOOKOFF's detail table describes the page's own product, unlike lists elsewhere on the page.
  if (site === "bookoff") for (const [label, value] of detailTable(doc)) codes.row(label, value);
  return {
    ...title,
    authors: names(book.author),
    ...codes.collected(),
    ...optionalField("publisher", names(book.publisher ?? book.brand)[0]),
    ...optionalField("publishedOn", date(releaseText(doc, site))),
    ...optionalField("cover", httpsImage(book.image, url)),
  };
}

// Returns unvalidated evidence; consumers must decode it with their wire schema before use.
export function extractProduct(doc: Document, url = doc.URL): ProductEvidence | undefined {
  const site = siteOf(url);
  if (site === "amazon") return amazon(doc, url);
  if (site === "rakuten") return rakuten(doc, url);
  return site ? schemaBook(doc, site, url) : undefined;
}
