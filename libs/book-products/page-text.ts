import type { BookCodes, WorkReferences } from "./codes.ts";

// A recognized book has a title, but may have neither authors nor numbers.
export type ProductEvidence = BookCodes &
  WorkReferences & {
    title: string;
    label?: string;
    authors: string[];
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

export function names(source: unknown): string[] {
  return (Array.isArray(source) ? source : [source]).flatMap((item: unknown) => {
    const name = clean(personName(item))?.replace(
      /\s*(?:\((?:著|著者|Author)\)|（(?:著|著者)）| 著)$/u,
      "",
    );
    return name ? [name] : [];
  });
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
const presentation = "固定(?:レイアウト)?版|リフロー版|電子(?:書籍)?版|紙版|文庫版|単行本版";
const presentationNote = new RegExp(
  `[（(［\\[【〔](?:${presentation})[）)］\\]】〕]|\\s+(?:${presentation})$`,
  "gu",
);
const presentationOnly = new RegExp(`^(?:${presentation})$`, "u");

const editionWord =
  "改訂新版|増補改訂版|改訂増補版|新装改訂版|新装合本版|新装版|改訂版|増補版|新版|初版|(?:改訂)?第?[０-９0-9一二三四五六七八九十]+版";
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
export function titleEvidence(
  input: string,
  stated?: unknown,
): { title: string; label?: string } | undefined {
  let label: string | undefined;
  for (const value of Array.isArray(stated) ? stated : [stated]) {
    const text =
      typeof value === "string" ? clean(value.replace(presentationNote, " ")) : undefined;
    if (
      !text ||
      presentationOnly.test(text) ||
      /^(?:不明|なし|指定なし|N\/A|[-ー—]+)$/iu.test(text)
    )
      continue;
    if (label && editionKey(label) !== editionKey(text)) return undefined;
    label = text;
  }
  let conflict = false;
  const stripped = input
    .replace(presentationNote, " ")
    .replace(editionInTitle, (_, word: string | undefined, bracketed: string) => {
      const token = word ?? bracketed;
      if (label && editionKey(label) !== editionKey(token)) conflict = true;
      label ??= token;
      return "";
    });
  if (conflict) return undefined;
  const title = stripped === input ? input : clean(stripped);
  return title ? { title, ...optionalField("label", label) } : undefined;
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
