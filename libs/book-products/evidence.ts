import { Codes, workReferences, type BookCodes, type WorkReferences } from "./codes.ts";

/** A detail row as the store labels it, such as `["ISBN-13", "978-4-…"]` or `["大型本", "320ページ"]`. */
export type Row = readonly [label: string, value: string];

/** What an Amazon product page says about whether it sells a book, read before any judgment. */
export type AmazonFacts = {
  /** The ASIN of the product the page shows. A detail row naming one takes precedence. */
  asin?: string | undefined;
  rows: readonly Row[];
  /** The role Amazon writes beside each name in the byline, such as `(著)`, if any. */
  roles: readonly (string | undefined)[];
  /** Whether the page has Amazon's book details section. */
  bookDetails: boolean;
  /** Whether the store files the product under its book departments. */
  bookCategory: boolean;
  /** The product description and feature bullets. */
  description: string;
  /** The ASINs of the other products the page offers as the same work, in the order shown. */
  workAsins: readonly string[];
  /** What the page says its page numbers follow, such as `印刷版（ISBN 4915512371）に基づく…`. */
  pagination: readonly string[];
};

/** What a Rakuten Books product page says about whether it sells a book. */
export type RakutenFacts = { rows: readonly Row[]; authors: number };

// A page count is the length of the book itself, as in `大型本 : 320ページ` or `ページ数：320p`.
function countsPages([label, value]: Row): boolean {
  const text = value.normalize("NFKC").trim();
  return (
    /^\d[\d,]*\s*(?:ページ|頁|pages?)$/iu.test(text) ||
    (/^(?:ページ数|本の長さ)/.test(label.normalize("NFKC").trim()) && /^\d[\d,]*\s*p?$/i.test(text))
  );
}

// Names that only performers or makers of recordings carry; any other role, or none, is an author's.
const mediaRole =
  /^[(（]?(?:出演|アーティスト|監督|演奏|歌|Actor|Artist|Director|Performer)[)）]?$/iu;

function writtenBy(roles: readonly (string | undefined)[]): boolean {
  return roles.some((role) => !role?.trim() || !mediaRole.test(role.trim()));
}

// "本書" says the description is of a book. A preceding kanji makes another word, such as 日本書紀.
function describesBook(text: string): boolean {
  return (
    /(?<!\p{Script=Han})本書(?=[はでのをにがもと、。,.\s]|$)/u.test(text) ||
    /\bthis book (?:is|includes|contains|covers|provides)\b/i.test(text) ||
    /(?:製品タイプ|商品種別|商品タイプ)\s*[:：]\s*[^\s、。]{0,20}(?:ルール集|ルールブック|書籍|資料集|画集)(?:[\s、。]|$)/u.test(
      text,
    ) ||
    /ページ数\s*[:：]?\s*\d/.test(text) ||
    /(?:ハード|ソフト)カバー\s*[0-9０-９]+\s*(?:頁|ページ)(?:フルカラー)?(?=[、。(\s›]|$)(?!\s*(?:付き|付属|同梱))/u.test(
      text,
    )
  );
}

/**
 * The codes of the book an Amazon page sells, or undefined when nothing on the page says it is a book.
 * An ASIN may match an ISBN-10 by chance. Only use it for lookup once the page identifies a book.
 * The other editions of the same work the page names stay references and never join its codes.
 */
export function amazonBook(facts: AmazonFacts): (BookCodes & WorkReferences) | undefined {
  const codes = new Codes();
  let stated: string | undefined;
  for (const [label, value] of facts.rows) {
    if (label.normalize("NFKC").trim().toUpperCase() === "ASIN") stated ??= value.trim();
    else codes.row(label, value);
  }
  const asin = [stated, facts.asin].find((value) => value && /^[0-9A-Z]{10}$/.test(value));
  const book =
    codes.publicationCode() ||
    facts.bookDetails ||
    facts.bookCategory ||
    facts.rows.some(countsPages) ||
    writtenBy(facts.roles) ||
    describesBook(facts.description);
  if (!book) return undefined;
  if (asin) codes.asin(asin);
  const own = codes.collected();
  return { ...own, ...workReferences(own, facts.workAsins, facts.pagination) };
}

/** Keep only the added material, never the blurb or the format it advertises. */
export function addedMaterial(description: string): string | undefined {
  const added = /(あとがき|後書き|序文|解説|短編|新章|番外編)[」』]?[をも]追加収録(?=[。！!\s]|しました|$)/u.exec(
    description,
  );
  return added?.[1] ? `${added[1]}追加収録` : undefined;
}

// Rows only discs, recordings and games carry.
const mediaRow = /^(?:収録時間|ディスク枚数|品番|収録曲|対応機種|機種)$/;

/** The codes of the book a Rakuten Books page sells, or undefined when it shows no book. */
export function rakutenBook({ rows, authors }: RakutenFacts): BookCodes | undefined {
  const codes = new Codes();
  for (const [label, value] of rows) codes.row(label, value);
  const media = rows.some(([label]) => mediaRow.test(label.normalize("NFKC").trim()));
  const book = codes.publicationCode() || rows.some(countsPages) || (authors > 0 && !media);
  return book ? codes.collected() : undefined;
}
