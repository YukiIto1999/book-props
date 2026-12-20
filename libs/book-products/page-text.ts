import type { EditionIdentifier } from "./codes.ts";

// Evidence read from a store page. Callers validate it against their own wire schema.
export type ProductEvidence = {
  title?: string;
  label?: string;
  authors?: string[];
  isbns?: string[];
  identifiers?: EditionIdentifier[];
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
export function titleEvidence(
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
