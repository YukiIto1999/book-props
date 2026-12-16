import type { CatalogCore } from "../core/catalog-core.ts";

// HTMLを開かず、書誌欄のタグだけを読む。コメント、スクリプトなどの本文や属性の中のタグは読まない。
const comment = /<!--[\s\S]*?(?:-->|$)/;
const rawElement =
  /<(script|style|iframe|textarea|title|xmp|noembed|noframes|noscript)(?=[\s/>])(?:[^<>"']|"[^"]*"|'[^']*')*>[\s\S]*?(?:<\/\1\s*>|$)/;
const tag = /<(\/?)([a-z][\w:-]*)(?=[\s/>])((?:[^<>"']|"[^"]*"|'[^']*')*)>/;
const tags = new RegExp(`${comment.source}|${rawElement.source}|${tag.source}`, "gi");
const attributes = /\s+([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;

function attribute(source: string, name: string): string | undefined {
  let value: string | undefined;
  for (const [, key, doubleQuoted, singleQuoted, unquoted] of source.matchAll(attributes)) {
    if (key?.toLowerCase() !== name) continue;
    if (value !== undefined) return undefined;
    value = doubleQuoted ?? singleQuoted ?? unquoted ?? "";
  }
  return value;
}

type Section = Readonly<{ scope: string; block: string; isbn: string }>;

const currentSection: Section = {
  scope: "book-isbn-section",
  block: "book-info-more",
  isbn: "data-book-isbn13",
};
const previousSection: Section = {
  scope: "book-excuse-section",
  block: "book-old-edition",
  isbn: "data-book-old-edition",
};

function sectionOf(source: string): Section | undefined {
  const classes = attribute(source, "class")?.split(/\s+/);
  if (classes?.includes(currentSection.scope)) return currentSection;
  if (classes?.includes(previousSection.scope)) return previousSection;
  return undefined;
}

function* bibliographyTags(html: string) {
  let templates = 0;
  for (const [, , closing, rawName, source = ""] of html.matchAll(tags)) {
    const name = rawName?.toLowerCase();
    if (name === "template") {
      templates = Math.max(0, templates + (closing ? -1 : 1));
    } else if (!templates && (name === "section" || name === "div")) {
      yield { name, closing, source };
    }
  }
}

function* isbnFields(html: string) {
  const sections: (Section | undefined)[] = [];
  for (const { name, closing, source } of bibliographyTags(html)) {
    if (name === "section") {
      if (closing) sections.pop();
      else sections.push(sectionOf(source));
      continue;
    }
    const section = sections.at(-1);
    if (closing || !section || !source.includes("book-codes")) continue;
    const classes = attribute(source, "class")?.split(/\s+/);
    if (classes?.includes("book-codes") && classes.includes(section.block)) {
      yield { section, isbn: attribute(source, section.isbn) };
    }
  }
}

/** 書誌欄のISBNが一致し、旧版ISBN欄が一つだけある場合に、その旧版の正規形を返す。 */
export function previousEditionIsbn(
  html: string,
  isbn: string,
  rules: Pick<CatalogCore, "normalizeIsbns">,
): string | undefined {
  const codes = new Map<Section, string>();
  for (const { section, isbn: code } of isbnFields(html)) {
    if (!code || codes.has(section) || (section === currentSection && code !== isbn)) {
      return undefined;
    }
    codes.set(section, code);
  }
  const previous = codes.get(previousSection);
  if (!codes.has(currentSection) || previous === undefined) return undefined;
  const normalized = rules.normalizeIsbns([previous]);
  if (normalized.kind !== "valid" || normalized.values.length !== 1) return undefined;
  const [canonical] = normalized.values;
  return canonical === isbn ? undefined : canonical;
}
