import { mainBook, schemaPage, type SchemaSite } from "./schema-book.ts";

// Evidence read from a store page. Callers validate it against their own wire schema.
type ProductEvidence = {
  title?: string;
  label?: string;
  authors?: string[];
  isbns?: string[];
  publisher?: string;
  publishedOn?: string;
  cover?: string;
};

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

function clean(text?: string | null): string | undefined {
  return (
    text
      ?.replace(/[\u200e\u200f]/g, "")
      .replace(/\s+/g, " ")
      .trim() || undefined
  );
}

function direct(element: Element | null): string | undefined {
  return clean(
    element &&
      [...element.childNodes]
        .filter((node) => node.nodeType === Node.TEXT_NODE)
        .map((node) => node.textContent)
        .join(" "),
  );
}

// An absent value leaves no key, matching the exact-optional fields consumers decode.
function optionalField<K extends string, V>(key: K, value: V | undefined): { [P in K]?: V } {
  const entry: { [P in K]?: V } = {};
  if (value !== undefined) entry[key] = value;
  return entry;
}

// Reads one field of parsed JSON-LD without trusting its shape.
function property(source: unknown, key: string): unknown {
  return typeof source === "object" && source !== null ? Reflect.get(source, key) : undefined;
}

function personName(item: unknown): string | undefined {
  if (typeof item === "string") return item;
  const name = property(item, "name");
  return typeof name === "string" ? name : undefined;
}

function names(source: unknown): string[] {
  return (Array.isArray(source) ? source : [source]).flatMap((item: unknown) => {
    const name = clean(personName(item))?.replace(
      /\s*(?:\((?:著|著者|Author)\)|（(?:著|著者)）| 著)$/u,
      "",
    );
    return name ? [name] : [];
  });
}

function isbnFields(...values: unknown[]): string[] {
  return [
    ...new Set(
      values
        .flat()
        .flatMap((value) =>
          typeof value === "string"
            ? (
                clean(value)?.match(/\b(?:97[89][\d\s-]{10,20}\d|\d[\d\s-]{8,14}[\dXx])\b/g) ?? []
              ).map((isbn) => isbn.replace(/[\s-]/g, ""))
            : [],
        ),
    ),
  ];
}

function httpsImage(value: unknown, base: string): string | undefined {
  const source: unknown = Array.isArray(value) ? value[0] : value;
  if (typeof source !== "string" || !source) return undefined;
  try {
    const url = new URL(source, base);
    return url.protocol === "https:" ? url.href : undefined;
  } catch {
    return undefined;
  }
}

function date(value?: string): string | undefined {
  if (!value) return undefined;
  const numeric = /^(\d{4})[年/.-](\d{1,2})[月/.-](\d{1,2})(?:日|$)/.exec(value);
  if (numeric) {
    const [, year = "", month = "", day = ""] = numeric;
    return `${year}-${month.padStart(2, "0")}-${day.padStart(2, "0")}`;
  }
  const english = /^[A-Za-z]+ \d{1,2}, \d{4}$/.test(value) ? new Date(value + " UTC") : undefined;
  return english && Number.isFinite(english.getTime())
    ? english.toISOString().slice(0, 10)
    : undefined;
}

const editionWord =
  "改訂新版|増補改訂版|改訂増補版|新装改訂版|新装版|改訂版|増補版|新版|初版|(?:改訂)?第?[０-９0-9一二三四五六七八九十]+版";
const editionInTitle = new RegExp(
  `(?<!\\S)(${editionWord})(?!\\S)|[（(［\\[【〔](${editionWord})[）)］\\]】〕]`,
  "gu",
);

function editionKey(label: string): string {
  return label
    .normalize("NFKC")
    .replace(/^初版$/, "1版")
    .replace(/^第(?=\d+版$)/, "");
}

// Discard contradictory evidence rather than stripping a title's edition and buying another.
function titleEvidence(
  input: string,
  stated?: unknown,
): { title: string; label?: string } | undefined {
  let label: string | undefined;
  for (const value of Array.isArray(stated) ? stated : [stated]) {
    const text = typeof value === "string" ? clean(value) : undefined;
    if (!text || /^(?:不明|なし|指定なし|N\/A|[-ー—]+)$/iu.test(text)) continue;
    if (label && editionKey(label) !== editionKey(text)) return undefined;
    label = text;
  }
  let conflict = false;
  const stripped = input.replace(
    editionInTitle,
    (_, word: string | undefined, bracketed: string) => {
      const token = word ?? bracketed;
      if (label && editionKey(label) !== editionKey(token)) conflict = true;
      label ??= token;
      return "";
    },
  );
  if (conflict) return undefined;
  const title = stripped === input ? input : clean(stripped);
  return title ? { title, ...optionalField("label", label) } : undefined;
}

function amazon(doc: Document, url: string): ProductEvidence | undefined {
  const name = clean(doc.querySelector("#productTitle")?.textContent);
  const title = name && titleEvidence(name);
  if (!title) return undefined;
  // A linked name keeps the role Amazon writes beside the link, such as `(監修)`.
  const authors = names(
    [...doc.querySelectorAll("#bylineInfo .author")].map((element) => {
      const link = clean(element.querySelector("a")?.textContent);
      if (!link) return clean(element.textContent);
      const role = clean(element.querySelector(".contribution")?.textContent)?.replace(
        /[,，、]\s*$/u,
        "",
      );
      return role ? `${link}${role}` : link;
    }),
  );
  const field = (name: string) =>
    clean(
      doc.querySelector(`#rpi-attribute-book_details-${name} .a-size-base.a-color-base`)
        ?.textContent,
    ) ??
    clean(doc.querySelector(`#rpi-attribute-book_details-${name}`)?.textContent)?.replace(
      /^(?:ISBN-1[03]|Publisher|出版(?:社|日)|Publication date|発売日)\s*[:：]?\s*/i,
      "",
    );
  const isbns = isbnFields(
    field("isbn13"),
    field("isbn10"),
    ...[...doc.querySelectorAll("#detailBullets_feature_div li")].map((row) => {
      const label = clean(row.querySelector("span.a-text-bold")?.textContent);
      return label?.startsWith("ISBN-")
        ? clean(row.querySelector("span.a-text-bold + span")?.textContent)
        : undefined;
    }),
  );
  if (!isbns.length && !authors.length && !doc.querySelector('[id^="rpi-attribute-book_details"]'))
    return undefined;
  return {
    ...title,
    authors,
    isbns,
    ...optionalField("publisher", field("publisher")),
    ...optionalField("publishedOn", date(field("publication_date"))),
    ...optionalField(
      "cover",
      httpsImage(doc.querySelector("#imgBlkFront,#landingImage")?.getAttribute("src"), url),
    ),
  };
}

function rakuten(doc: Document, url: string): ProductEvidence | undefined {
  const heading = doc.querySelector('h1[itemprop="name"]');
  const name = direct(heading);
  const title = name && titleEvidence(name);
  if (!title || !heading) return undefined;
  const fields = new Map(
    [...doc.querySelectorAll("li.productInfo")].map((row) => [
      clean(row.querySelector(".category")?.textContent),
      clean(row.querySelector(".categoryValue")?.textContent),
    ]),
  );
  const isbns = isbnFields(fields.get("ISBN"));
  const authors = names(
    [...heading.querySelectorAll(".authorLink a")].map((a) => clean(a.textContent)),
  );
  if (!isbns.length && !authors.length) return undefined;
  return {
    ...title,
    isbns,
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

function releaseText(doc: Document, site: SchemaSite): string | undefined {
  if (site === "bookoff") {
    const row = [...doc.querySelectorAll(".productDetail__table tr")].find(
      (candidate) => clean(candidate.querySelector("th")?.textContent) === "発売年月日",
    );
    return direct(row?.querySelector("td") ?? null);
  }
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
  return {
    ...title,
    authors: names(book.author),
    isbns: isbnFields(book.isbn, book.gtin13),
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
