import type { BookCodes, WorkReferences } from "./codes.ts";
import type { Credit } from "./credits.ts";

// What a page states about a book besides its title and people. A recognized book may have no numbers.
type BookFacts = BookCodes &
  WorkReferences & {
    publisher?: string;
    publishedOn?: string;
    cover?: string;
  };

export function clean(text?: string | null): string | undefined {
  return (
    text
      ?.replace(/[\u200e\u200f]/g, "")
      .replace(/\s+/g, " ")
      .trim() || undefined
  );
}

export function direct(element: Element | null): string | undefined {
  return clean(
    element &&
      [...element.childNodes]
        .filter((node) => node.nodeType === Node.TEXT_NODE)
        .map((node) => node.textContent)
        .join(" "),
  );
}

/** Each label `selector` finds in a detail table with the cell beside it, in the page's order. */
export function labelledRows(doc: Document, selector: string): [label: string, cell: Element][] {
  const rows: [string, Element][] = [];
  for (const label of doc.querySelectorAll(selector)) {
    const name = clean(label.textContent);
    const value = label.nextElementSibling;
    if (name && value && /^(?:td|dd)$/.test(value.localName)) rows.push([name, value]);
  }
  return rows;
}

/** The cell beside each label, for a table that writes each label once. */
export function labelledCells(doc: Document, selector: string): ReadonlyMap<string, Element> {
  return new Map(labelledRows(doc, selector));
}

/** The names detail cells link, each once and without their buttons; a cell's own text when it links none. */
export function linkedNames(...cells: readonly (Element | undefined)[]): string[] {
  const found = new Map<string, string>();
  for (const cell of cells) {
    const links = [...(cell?.querySelectorAll('a[href]:not([href^="#"])') ?? [])];
    const texts = links.length ? links.map((link) => link.textContent) : [direct(cell ?? null)];
    for (const text of texts) {
      const name = clean(text);
      // A store may list one name twice, in full-width and half-width letters.
      const key = name?.normalize("NFKC");
      if (name && key && !found.has(key)) found.set(key, name);
    }
  }
  return [...found.values()];
}

// An absent value leaves no key, matching the exact-optional fields consumers decode.
export function optionalField<K extends string, V>(key: K, value: V | undefined): { [P in K]?: V } {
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

/** The names a page lists, as it writes them. */
export function names(source: unknown): string[] {
  return (Array.isArray(source) ? source : [source]).flatMap(
    (item: unknown) => clean(personName(item)) ?? [],
  );
}

/** The publisher a page names, past any mark such as `-` that a store writes in place of one. */
export function publisherName(source: unknown): string | undefined {
  return names(source).find((name) => /[\p{L}\p{N}]/u.test(name));
}

export function httpsImage(value: unknown, base: string): string | undefined {
  const source: unknown = Array.isArray(value) ? value[0] : value;
  if (typeof source !== "string" || !source) return undefined;
  try {
    const url = new URL(source, base);
    return url.protocol === "https:" ? url.href : undefined;
  } catch {
    return undefined;
  }
}

/** The picture a page offers for sharing, which these stores set to the product's cover. */
export function sharedImage(doc: Document, base: string): string | undefined {
  return httpsImage(doc.querySelector('meta[property="og:image"]')?.getAttribute("content"), base);
}

export function date(value?: string): string | undefined {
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

// A layout or binding annotation can touch an edition statement. Remove only
// complete annotations, never arbitrary words ending in 版 or a volume number.
const presentation =
  "固定(?:レイアウト)?版|リフロー版|電子(?:書籍)?版|(?:DL|ダウンロード|PDF)版|紙版|文庫版|単行本版";
const presentationNote = new RegExp(
  `[（(［\\[【〔](?:${presentation})[）)］\\]】〕]|\\s+(?:${presentation})$`,
  "gu",
);
const presentationOnly = new RegExp(`^(?:${presentation})$`, "u");

// What a shop writes about the sale rather than the work, as `メロン限定特典付`, `電子特典付き`, `再販版`
// or `C109新刊・予約`. A set, as `新刊セット`, is another product, so its note stays.
const saleNote =
  /^(?:(?:[^\s【】]{1,12}限定|電子(?:書籍)?版?)?特典(?:付き?|つき|あり)?|(?:再販|重版)(?:版|分)?|(?:C\d{2,3}|コミケ\d{2,3})?(?:新刊|既刊)|予約(?:受付中|商品)?)$/iu;

/** The title without the `【】` notes at either end that speak only of the sale; whole when nothing else is left. */
export function withoutSaleNotes(title: string): string {
  const stripped = title.replace(/^\s*【([^【】]*)】|【([^【】]*)】\s*$/gu, (note, start, end) =>
    String(start ?? end)
      .normalize("NFKC")
      .split(/[・/&+\s]+/u)
      .every((part) => saleNote.test(part))
      ? ""
      : note,
  );
  return clean(stripped) ?? title;
}

type PageEdition = { title: string; label?: string };
/** A recognized book: what its page states, with the title, label and authors the reader makes of it. */
export type ProductEvidence = BookFacts & PageEdition & { authors: string[] };

/** Both runtimes supply the same Rust reader. The page contributes only what the store shows. */
export type StatementReader = Readonly<{
  pageEdition(title: string, statements: string[], works: string[]): PageEdition | undefined;
  pageAuthors(credits: Credit[]): string[];
}>;

/**
 * What a page states about its title and edition: the title, the store's separate edition
 * statements and the works its description says were added. A closing note naming one of
 * `imprints`, the series the store files the product under, leaves the reconciled title.
 */
export type TitleStatement = {
  title: string;
  statements: string[];
  works: string[];
  imprints: string[];
};
/**
 * A product page as read, before the reader reconciles its heading and names its people. Reading
 * the page needs only its DOM; the reader is Wasm, which a product page's CSP may forbid where the
 * page is read.
 */
export type PageReading = BookFacts & { heading: TitleStatement; credits: Credit[] };

/** The book a reading shows, as `reader` reads its statements; none when the page contradicts itself. */
export function readProduct(
  { heading, credits, ...facts }: PageReading,
  reader: StatementReader,
): ProductEvidence | undefined {
  const edition = reader.pageEdition(heading.title, heading.statements, heading.works);
  return (
    edition && {
      ...optionalField("label", edition.label),
      title: withoutImprint(edition.title, heading.imprints),
      authors: reader.pageAuthors(credits),
      ...facts,
    }
  );
}

/** What a page states about its title: `input` and the store's edition statements `stated`, without layout notes. */
export function titleStatement(
  input: string,
  stated?: unknown,
  works: string[] = [],
  imprints: string[] = [],
): TitleStatement {
  const statements: string[] = [];
  for (const value of Array.isArray(stated) ? stated : [stated]) {
    if (typeof value !== "string") continue;
    const text = clean(value.replace(presentationNote, " "));
    if (
      text &&
      !presentationOnly.test(text) &&
      !/^(?:不明|なし|指定なし|N\/A|[-ー—]+)$/iu.test(text)
    ) {
      statements.push(text);
    }
  }
  return { title: input.replace(presentationNote, " "), statements, works, imprints };
}

// A catalog number within an imprint, as in `タ-34-3`; a bare volume number is not one.
const catalogNumber =
  "[\\p{Script=Katakana}\\p{Script=Hiragana}A-Za-zＡ-Ｚａ-ｚ]{1,3}[-‐－]?[0-9０-９]+(?:[-‐－][0-9０-９]+)*";
const imprintNote = new RegExp(
  `^(.*?\\S)\\s*[(（]([^()（）]+?)(?:\\s+${catalogNumber})?[)）]$`,
  "u",
);

/**
 * The title without a closing imprint such as `(ちくま学芸文庫 タ-34-3)`, which names a series of
 * 文庫 or 新書 rather than the work. Only an imprint the store itself files the product under counts.
 */
export function withoutImprint(title: string, imprints: readonly string[]): string {
  const [, work, imprint = ""] = imprintNote.exec(title) ?? [];
  const label = imprint.normalize("NFKC").trim();
  return work &&
    /^.+(?:文庫|新書)$/u.test(label) &&
    imprints.some((filed) => filed.normalize("NFKC") === label)
    ? work
    : title;
}
