import { amazonBook, amazonEdition, type FormatChoice, type Row } from "./evidence.ts";
import {
  clean,
  date,
  httpsImage,
  names,
  optionalField,
  titleEvidence,
  withoutImprint,
  type ProductEvidence,
} from "./page-text.ts";

import { productOf, querySearch, type Store } from "./store.ts";

const amazonParts =
  '#productTitle, #bylineInfo, #detailBullets_feature_div, [id^="rpi-attribute-"], #prodDetails, #productDetails_feature_div, #wayfinding-breadcrumbs_feature_div, #nav-subnav, #productDescription, #feature-bullets, #bookDescription_feature_div, #ASIN, #tmmSwatches, #inline-twister-row-media_format';

const detailParts = "#detailBullets_feature_div, #prodDetails, #productDetails_feature_div";

function rowLabel(text?: string | null): string | undefined {
  return clean(text)?.replace(/\s*[:：]\s*$/u, "");
}

// Product details come as a bulleted list or as tables, depending on the department.
function detailRows(doc: Document): Row[] {
  const rows: Row[] = [];
  for (const item of doc.querySelectorAll("#detailBullets_feature_div li")) {
    const label = rowLabel(item.querySelector("span.a-text-bold")?.textContent);
    const value = clean(item.querySelector("span.a-text-bold + span")?.textContent);
    if (label && value) rows.push([label, value]);
  }
  const tables = doc.querySelectorAll("#prodDetails tr, #productDetails_feature_div tr");
  for (const row of tables) {
    const label = rowLabel(row.querySelector("th")?.textContent);
    const value = clean(row.querySelector("td")?.textContent);
    if (label && value) rows.push([label, value]);
  }
  return rows;
}

// The detail's best-seller categories, such as `ちくま学芸文庫`, read only from links to them on this store.
function bookCategories(doc: Document, page: URL): string[] {
  return [...doc.querySelectorAll(":is(" + detailParts + ") a[href]")].flatMap((link) => {
    const target = URL.parse(link.getAttribute("href") ?? "", page);
    const name = clean(link.textContent);
    return target?.origin === page.origin &&
      /^\/gp\/bestsellers\/books\/\d+\//.test(target.pathname) &&
      name
      ? [name]
      : [];
  });
}

function linkedProduct(link: Element, page: URL): string | undefined {
  const target = URL.parse(link.getAttribute("href") ?? "", page);
  return target ? productOf(amazon, target) : undefined;
}

// Each format selector as drawn, judged later against the page's own ASIN. The current selector
// names every choice's ASIN and nests its radio state; a choice may link its product, or, once
// rendered, not at all. The older one names a choice only by the product its radio links.
function formatSelectors(doc: Document, page: URL): FormatChoice[][] {
  const current = [...doc.querySelectorAll("#inline-twister-row-media_format li[data-asin]")].map(
    (choice): FormatChoice => ({
      asin: choice.getAttribute("data-asin")?.trim(),
      name: clean(choice.textContent),
      states: [...choice.querySelectorAll("[aria-checked]")].map((state) =>
        state.getAttribute("aria-checked"),
      ),
      links: [...choice.querySelectorAll("a[href]")].flatMap((link) => {
        const asin = linkedProduct(link, page);
        return asin ? [asin] : [];
      }),
    }),
  );
  const older = [...doc.querySelectorAll('#tmmSwatches a[role="radio"]')].map(
    (radio): FormatChoice => {
      const asin = linkedProduct(radio, page);
      return {
        asin,
        name: clean(radio.textContent),
        states: [radio.getAttribute("aria-checked")],
        links: asin ? [asin] : [],
      };
    },
  );
  return [current, older];
}

// The note on a Kindle book's length that names the print edition its page numbers follow.
function pagination(doc: Document): string[] {
  const triggers = doc.querySelectorAll(
    ":is(#rpi-attribute-book_details-ebook_pages, " + detailParts + ") [data-a-popover]",
  );
  return [...triggers].flatMap((trigger) => {
    let popover: unknown;
    try {
      popover = JSON.parse(trigger.getAttribute("data-a-popover") ?? "");
    } catch {
      return [];
    }
    const name: unknown = Reflect.get(Object(popover), "name");
    const content: unknown = Reflect.get(Object(popover), "inlineContent");
    return typeof name === "string" &&
      name.endsWith("Popover_book_details-ebook_pages") &&
      typeof content === "string"
      ? [content.replace(/<[^>]*>/g, " ")]
      : [];
  });
}

// Amazon files books under these departments, whether the product is Japanese or imported.
function bookCategory(doc: Document): boolean {
  const department = doc.querySelector("#nav-subnav")?.getAttribute("data-category");
  const top = clean(doc.querySelector("#wayfinding-breadcrumbs_feature_div li a")?.textContent);
  return department === "books" || department === "english-books" || top === "本" || top === "洋書";
}

export const amazon: Store = {
  name: "Amazon",
  url: "https://www.amazon.co.jp/",
  patterns: ["https://www.amazon.co.jp/*dp/*", "https://www.amazon.co.jp/*gp/product/*"],
  product: /\/(?:dp|gp\/product)\/([A-Z0-9]{10})(?:\/|$)/,
  parts: {
    selector: amazonParts,
    attributes: ["href", "role", "aria-checked", "data-asin", "data-a-popover"],
  },
  search: querySearch("s", "k"),
  extract,
};

// textContent drops <br>, joining a statement to the next sentence. Unlike
// innerText this also preserves line breaks in collapsed descriptions.
function descriptionText(node: Node): string {
  if (node.nodeName === "BR") return "\n";
  if (node.nodeType === 3) return node.textContent ?? "";
  let text = "";
  for (const child of node.childNodes) text += descriptionText(child);
  return text;
}

function extract(doc: Document, page: URL, id: string): ProductEvidence | undefined {
  const name = clean(doc.querySelector("#productTitle")?.textContent);
  const title = name && titleEvidence(name);
  if (!title) return undefined;
  // A linked name keeps the role Amazon writes beside the link, such as `(監修)`.
  const byline = [...doc.querySelectorAll("#bylineInfo .author")].flatMap((element) => {
    const link = clean(element.querySelector("a")?.textContent);
    const role = clean(element.querySelector(".contribution")?.textContent)?.replace(
      /[,，、]\s*$/u,
      "",
    );
    const name = link ? `${link}${role ?? ""}` : clean(element.textContent);
    return name ? [{ name, role }] : [];
  });
  const field = (name: string) =>
    clean(
      doc.querySelector(`#rpi-attribute-book_details-${name} .a-size-base.a-color-base`)
        ?.textContent,
    ) ??
    clean(doc.querySelector(`#rpi-attribute-book_details-${name}`)?.textContent)?.replace(
      /^(?:ISBN-1[03]|Publisher|出版(?:社|日)|Publication date|発売日)\s*[:：]?\s*/i,
      "",
    );
  const description = [
    ...doc.querySelectorAll("#productDescription, #feature-bullets, #bookDescription_feature_div"),
  ]
    .map((part) => clean(descriptionText(part)))
    .join("\n");
  const formats = formatSelectors(doc, page);
  const codes = amazonBook({
    asin: doc.querySelector("input#ASIN")?.getAttribute("value")?.trim() || id,
    rows: [
      ...[field("isbn13"), field("isbn10")].flatMap((isbn): Row[] =>
        isbn ? [["ISBN", isbn]] : [],
      ),
      ...detailRows(doc),
    ],
    roles: byline.map(({ role }) => role),
    bookDetails: doc.querySelector('[id^="rpi-attribute-book_details"]') !== null,
    bookCategory: bookCategory(doc),
    description,
    formats,
    pagination: pagination(doc),
  });
  if (!codes) return undefined;
  const edition = amazonEdition(title, description, codes, formats);
  return {
    ...optionalField("label", edition.label),
    title: withoutImprint(edition.title, bookCategories(doc, page)),
    authors: names(byline.map((entry) => entry.name)),
    ...codes,
    ...optionalField("publisher", field("publisher")),
    ...optionalField("publishedOn", date(field("publication_date"))),
    ...optionalField(
      "cover",
      httpsImage(doc.querySelector("#imgBlkFront,#landingImage")?.getAttribute("src"), page.href),
    ),
  };
}
