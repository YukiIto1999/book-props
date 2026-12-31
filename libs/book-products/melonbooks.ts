import { credit } from "./credits.ts";
import {
  clean,
  date,
  labelledCells,
  linkedNames,
  optionalField,
  sharedImage,
  titleStatement,
  withoutSaleNotes,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

/** The work's title without the store's sale notes and the `【小説】` it puts before a novel's title. */
export function melonbooksTitle(heading: string): string {
  return withoutSaleNotes(heading).replace(/^【小説】\s*(?=\S)/u, "");
}

function extract(doc: Document, page: URL): PageReading | undefined {
  const title = clean(doc.querySelector(".item-page h1.page-header")?.textContent);
  // The first note names the kind of product, such as `サブカル同人誌`, `電子書籍` or `同人グッズ`.
  const kind = clean(doc.querySelector(".item-page .item-notes")?.textContent);
  if (!title || !kind || !/同人誌|書籍|コミック|ノベル|小説|雑誌|画集/u.test(kind)) {
    return undefined;
  }
  const rows = labelledCells(doc, ".item-detail tr > th");
  const publisher = linkedNames(rows.get("サークル名") ?? rows.get("出版社"))[0];
  return {
    heading: titleStatement(
      melonbooksTitle(title),
      undefined,
      [],
      linkedNames(rows.get("レーベル")),
    ),
    credits: linkedNames(rows.get("作家名")).map((name) => credit(name)),
    isbns: [],
    ...optionalField("publisher", clean(publisher?.replace(/\(作品数:\d+\)$/u, ""))),
    ...optionalField(
      "publishedOn",
      date(clean((rows.get("発行日") ?? rows.get("発売日"))?.textContent)),
    ),
    ...optionalField("cover", sharedImage(doc, page.href)),
  };
}

export const melonbooks: Store = {
  name: "メロンブックス",
  url: "https://www.melonbooks.co.jp/",
  patterns: ["https://www.melonbooks.co.jp/detail/detail.php?*"],
  product: /^\/detail\/detail\.php$/,
  parameter: "product_id",
  parts: { selector: ".item-page h1.page-header, .item-page .item-notes, .item-detail" },
  search: querySearch("search/search.php", "name"),
  extract,
};
