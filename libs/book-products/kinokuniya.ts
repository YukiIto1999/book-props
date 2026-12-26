import { Codes } from "./codes.ts";
import {
  clean,
  names,
  optionalField,
  sharedImage,
  titleStatement,
  type PageReading,
} from "./page-text.ts";
import { querySearch, type Store } from "./store.ts";

/** The title and the edition the store closes it with, as in `吾輩は猫である （改版）` or `… （2ND）`. */
export function splitEdition(heading: string): readonly [title: string, edition?: string] {
  const [, title, edition] =
    /^(.*\S)\s*[（(]([^（）()]*版|\d+(?:ST|ND|RD|TH))[)）]$/u.exec(heading) ?? [];
  return title && edition ? [title, edition] : [heading];
}

function extract(doc: Document, page: URL, id: string): PageReading | undefined {
  // The heading puts the series on a line of its own, above the title.
  const lines = [...(doc.querySelector('h3[itemprop="name"]')?.childNodes ?? [])].flatMap(
    (node) => clean(node.textContent) ?? [],
  );
  const heading = lines.pop();
  if (!heading) return undefined;
  const [title, edition] = splitEdition(heading);
  const codes = new Codes();
  codes.isbnText(id);
  // A name may carry its role and its spelling abroad, as in `フォシェ，トレバー【著】〈Ｆｏｕｃｈｅｒ，Ｔｒｅｖｏｒ〉`.
  const authors = [...doc.querySelectorAll('.infobox a[href*="author="]')].flatMap(
    (link) => clean(link.textContent?.replace(/【[^】]*】|〈[^〉]*〉/gu, "")) ?? [],
  );
  const publisher = doc.querySelector('.infobox a[href*="publisher-key="]');
  return {
    heading: titleStatement(title, edition, [], lines),
    authors: names(authors),
    ...codes.collected(),
    ...optionalField("publisher", clean(publisher?.textContent)),
    ...optionalField("cover", sharedImage(doc, page.href)),
  };
}

export const kinokuniya: Store = {
  name: "紀伊國屋書店",
  url: "https://www.kinokuniya.co.jp/",
  patterns: [
    "https://www.kinokuniya.co.jp/f/dsg-01-*",
    "https://www.kinokuniya.co.jp/f/dsg-02-*",
    "https://www.kinokuniya.co.jp/f/dsg-08-*",
  ],
  // 01 is Japanese books and 02 foreign ones, numbered by ISBN; 08 is e-books, by the store's own number.
  product: /^\/f\/dsg-(?:0[12]|08)-([0-9]{13}|EK-[0-9]+)\/?$/,
  parts: { selector: 'h3[itemprop="name"], .infobox' },
  search: querySearch("disp/CSfDispListPage_001.jsp?qs=true&ptk=07", "q"),
  extract,
};
