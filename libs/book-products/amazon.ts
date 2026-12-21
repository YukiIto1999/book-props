import { amazonBook, type Row } from "./evidence.ts";
import {
  clean,
  date,
  httpsImage,
  names,
  optionalField,
  titleEvidence,
  type ProductEvidence,
} from "./page-text.ts";

import { querySearch, type Store } from "./store.ts";

const amazonParts =
  '#productTitle, #bylineInfo, #detailBullets_feature_div, [id^="rpi-attribute-"], #prodDetails, #productDetails_feature_div, #wayfinding-breadcrumbs_feature_div, #nav-subnav, #productDescription, #feature-bullets, #bookDescription_feature_div, #ASIN';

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
  parts: { selector: amazonParts },
  search: querySearch("s", "k"),
  extract,
};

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
    description: [
      ...doc.querySelectorAll(
        "#productDescription, #feature-bullets, #bookDescription_feature_div",
      ),
    ]
      .map((part) => clean(part.textContent) ?? "")
      .join("\n"),
  });
  if (!codes) return undefined;
  return {
    ...title,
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
