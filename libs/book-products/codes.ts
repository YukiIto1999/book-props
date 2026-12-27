import { clean } from "./page-text.ts";

/** A number that names an edition besides its ISBN. The Vault validates it again before use. */
export type EditionIdentifier = {
  kind: "ean" | "amazonAsin" | "magazine" | "legacyBook";
  value: string;
};

/** What a page's numbers say about its book: ISBNs as read, and other identifiers in canonical form. */
export type BookCodes = { isbns: string[]; identifiers?: EditionIdentifier[] };

/**
 * Numbers a page explicitly gives for other editions of the same work. They corroborate a match
 * with a book already owned, but never name the page's own edition.
 * `workReferences` holds ASINs and canonical ISBN-13s as EANs; `workIsbns` holds ISBN-10s.
 */
export type WorkReferences = { workReferences?: EditionIdentifier[]; workIsbns?: string[] };

function digitsOf(text: string): string {
  return text.replace(/\D/g, "");
}

export function hasGtinCheck(digits: string): boolean {
  let sum = 0;
  for (let index = digits.length - 2, weight = 3; index >= 0; index--, weight = 4 - weight) {
    sum += Number(digits[index]) * weight;
  }
  return (10 - (sum % 10)) % 10 === Number(digits.at(-1));
}

function hasIsbn10Check(isbn: string): boolean {
  let sum = 0;
  for (let index = 0; index < 10; index++) {
    sum += (10 - index) * (isbn[index] === "X" ? 10 : Number(isbn[index]));
  }
  return sum % 11 === 0;
}

// An ISBN the text labels as one, as in `印刷版（ISBN 4915512371）` or `ISBN-13: 978-4-…`.
const labeledIsbn = /(?<![A-Z])ISBN(?:-?1[03])?[\s:]*(\d[\d-]{8,15}[\dX])(?![\dX-])/giu;

function labeledIsbns(texts: readonly string[]): string[] {
  return texts.flatMap((text) =>
    [...text.normalize("NFKC").matchAll(labeledIsbn)].map(([, written = ""]) =>
      written.replace(/-/g, "").toUpperCase(),
    ),
  );
}

/** The most references of each kind the wire accepts for one product. */
const referenceLimit = 16;

/**
 * The page's references to the same work apart from its own numbers, each kept once in page order,
 * up to the first `referenceLimit` of each list.
 * An ASIN stays an ASIN and an ISBN-10 an ISBN-10; neither is converted into the other.
 */
export function workReferences(
  own: BookCodes,
  asins: readonly string[],
  texts: readonly string[],
): WorkReferences {
  const ownIdentifiers = new Set(own.identifiers?.map(({ kind, value }) => `${kind}:${value}`));
  const references = new Map<string, EditionIdentifier>();
  const isbns = new Set<string>();
  const refer = (kind: "amazonAsin" | "ean", value: string) => {
    const key = `${kind}:${value}`;
    if (!ownIdentifiers.has(key) && references.size < referenceLimit) {
      references.set(key, { kind, value });
    }
  };
  for (const value of asins) if (/^[0-9A-Z]{10}$/.test(value)) refer("amazonAsin", value);
  for (const isbn of labeledIsbns(texts)) {
    if (own.isbns.includes(isbn)) continue;
    if (/^97[89]\d{10}$/.test(isbn)) {
      if (hasGtinCheck(isbn)) refer("ean", isbn);
    } else if (/^\d{9}[\dX]$/.test(isbn) && hasIsbn10Check(isbn) && isbns.size < referenceLimit) {
      isbns.add(isbn);
    }
  }
  return {
    ...(references.size ? { workReferences: [...references.values()] } : {}),
    ...(isbns.size ? { workIsbns: [...isbns] } : {}),
  };
}

// Restricted in-store numbers (prefix 2, and 02 or 04 in 13 digits) and Japan's second book barcode
// (191 or 192, price and classification) name no edition. The Vault still accepts 02 and 04, which
// notes may already hold from before pages stopped offering them.
function isEditionGtin(digits: string): boolean {
  return !digits.startsWith("2") && !(digits.length === 13 && /^(?:0[24]|19[12])/.test(digits));
}

function normalized(label: string): string {
  return label
    .normalize("NFKC")
    .replace(/[\s:]+/g, "")
    .toUpperCase();
}

const isbnLabel = /^ISBN/;
const gtinLabel = /^(?:JAN|EAN|GTIN)(?:-?(?:13|8))?(?:コード)?$/;
const magazineLabel = /^雑誌コード/;
const legacyLabel = /^旧?書籍コード$/;

/** Collects the explicit codes a page shows for its book, in the order the page shows them. */
export class Codes {
  private readonly isbns = new Set<string>();
  private readonly identifiers = new Map<string, EditionIdentifier>();

  /** ISBN text as the page wrote it; the Vault reports any that is not a valid ISBN. */
  isbnText(...values: unknown[]): void {
    for (const value of values.flat()) {
      if (typeof value !== "string") continue;
      const found = clean(value)?.match(/\b(?:97[89][\d\s-]{10,20}\d|\d[\d\s-]{8,14}[\dXx])\b/g);
      for (const isbn of found ?? []) this.isbns.add(isbn.replace(/[\s-]/g, ""));
    }
  }

  /**
   * A number the page calls a JAN, EAN or GTIN. One with the prefix 978 or 979 is an ISBN as well,
   * by which catalogues are asked for the book; the Vault stores the two once. Only a valid check
   * digit makes it a number at all.
   */
  gtin(value: unknown): void {
    if (typeof value !== "string" && typeof value !== "number") return;
    for (const run of String(value)
      .normalize("NFKC")
      .match(/\d[\d\s-]*\d/g) ?? []) {
      // Spaces may group one number's digits or separate several numbers.
      const whole = digitsOf(run);
      const numbers = whole.length === 8 || whole.length === 13 ? [whole] : run.split(/\s+/);
      for (const digits of numbers.map(digitsOf)) {
        if (/^(?:\d{8}|\d{13})$/.test(digits) && hasGtinCheck(digits) && isEditionGtin(digits)) {
          this.add("ean", digits);
          if (/^97[89]\d{10}$/.test(digits)) this.isbns.add(digits);
        }
      }
    }
  }

  asin(value: string): void {
    this.add("amazonAsin", value);
  }

  /** Reads a labeled detail row; rows for anything but a book's codes are ignored. */
  row(label: string, value: string): void {
    const key = normalized(label);
    if (isbnLabel.test(key)) return this.isbnText(value);
    if (gtinLabel.test(key)) return this.gtin(value);
    const text = value.normalize("NFKC").replace(/[‐‑‒–—―−ーｰ]/g, "-");
    if (magazineLabel.test(key)) {
      const code = digitsOf(/\d[\d\s-]*\d/.exec(text)?.[0] ?? "");
      if (code.length === 5 || code.length === 7) this.add("magazine", code);
    } else if (legacyLabel.test(key)) {
      // The pre-1981 book code: classification, publisher and title, as in 0095-110300-3524.
      const code = /(?<![\d-])\d{4}-\d{4,6}-\d{4}(?![\d-])/.exec(text)?.[0];
      if (code) this.add("legacyBook", code);
    }
  }

  /**
   * Whether the page names a number only publications carry: an ISBN, a magazine code or a
   * pre-ISBN book code. A JAN or ASIN in general says nothing about a book.
   */
  publicationCode(): boolean {
    return (
      this.isbns.size > 0 ||
      [...this.identifiers.values()].some(
        ({ kind }) => kind === "magazine" || kind === "legacyBook",
      )
    );
  }

  collected(): BookCodes {
    const identifiers = [...this.identifiers.values()];
    return { isbns: [...this.isbns], ...(identifiers.length ? { identifiers } : {}) };
  }

  private add(kind: EditionIdentifier["kind"], value: string): void {
    this.identifiers.set(`${kind}:${value}`, { kind, value });
  }
}
