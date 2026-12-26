import { Codes, workReferences, type BookCodes, type WorkReferences } from "./codes.ts";
import { clean, titleStatement, type TitleStatement } from "./page-text.ts";

/** A detail row as the store labels it, such as `["ISBN-13", "978-4-…"]` or `["大型本", "320ページ"]`. */
export type Row = readonly [label: string, value: string];

/** One choice of a format selector on an Amazon page, as the page draws it. */
export type FormatChoice = {
  /** The ASIN the choice names, such as its `data-asin`, if any. */
  asin?: string | undefined;
  /** The selected format's name, not the description shared by all formats. */
  name?: string | undefined;
  /** The value of every selection state drawn in the choice, such as each `aria-checked`. */
  states: readonly (string | null)[];
  /** The products on this store that links in the choice open, if it has any links. */
  links: readonly string[];
};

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
  /** Each format selector the page shows, as its choices in the order shown. */
  formats: readonly (readonly FormatChoice[])[];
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
export function describesBook(text: string): boolean {
  return (
    /(?<!\p{Script=Han})本書(?=[はでのをにがもと、。,.\s]|$)/u.test(text) ||
    /\bthis\s+book\s+(?:is|includes|contains|covers|provides)\b/i.test(text) ||
    /(?:製品タイプ|商品種別|商品タイプ)\s*[:：]\s*[^\s、。]{0,20}(?:ルール集|ルールブック|書籍|資料集|画集)(?:[\s、。]|$)/u.test(
      text,
    ) ||
    /ページ数\s*[:：]?\s*\d/.test(text) ||
    /(?:ハード|ソフト)カバー\s*[0-9０-９]+\s*(?:頁|ページ)(?:フルカラー)?(?=[、。(\s›]|$)(?!\s*(?:付き|付属|同梱))/u.test(
      text,
    )
  );
}

// A choice counts with a well-formed ASIN, one explicit state, and links only to the ASIN it names.
function choiceState({ asin, states, links }: FormatChoice): "true" | "false" | undefined {
  const [state] = states;
  return asin &&
    /^[0-9A-Z]{10}$/.test(asin) &&
    states.length === 1 &&
    (state === "true" || state === "false") &&
    links.every((link) => link === asin)
    ? state
    : undefined;
}

// A selector left from another product or redrawn halfway offers no reliable evidence.
function selected(own: string | undefined, choices: readonly FormatChoice[]) {
  const checked = choices.filter(({ states }) => states.includes("true"));
  const [current] = checked;
  return checked.length === 1 && own && current?.asin === own && choiceState(current) === "true"
    ? current
    : undefined;
}

function otherFormats(own: string | undefined, choices: readonly FormatChoice[]): string[] {
  if (!selected(own, choices)) return [];
  return choices.flatMap((choice) =>
    choice.asin && choice.asin !== own && choiceState(choice) === "false" ? [choice.asin] : [],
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
  const formats = facts.formats.flatMap((choices) => otherFormats(asin, choices));
  return { ...own, ...workReferences(own, formats, facts.pagination) };
}

// Match the work and the assertion together. A shared blurb on a print page may say
// `電子限定書き下ろし短編を追加収録`: the suffix `短編を追加収録` is NOT a second, common work.
const inclusion =
  /(?:((?:描き|書き)(?:下ろし|おろし))\s*)?(漫画|マンガ|短編|小説|SS|ショートストーリー|あとがき|後書き|序文|解説|新章|番外編)[」』]?\s*(?:\d+\s*(?:P|ページ|頁)\s*)?(?:([をも])\s*)?(追加|特別)?収録(?:しました|しています|されています)?(?=[」』】)\s]|$)/gu;
const exclusive = /電子(?:書籍)?版?(?:には|では|に)?限定/u;

function addedMaterial(description: string, digital: boolean) {
  const works: string[] = [];
  let hasExclusive = false;
  for (const clause of description.normalize("NFKC").split(/[。!、;+]/u)) {
    const onlyDigital = exclusive.test(clause);
    if (onlyDigital && !digital) continue;
    for (const [, original, kind = "", particle, addition] of clause.matchAll(inclusion)) {
      if (!(particle && addition === "追加") && !(onlyDigital && original)) continue;
      const work = (original?.replace("おろし", "下ろし") ?? "") + kind.replace("マンガ", "漫画");
      works.push(work);
      hasExclusive ||= onlyDigital;
    }
  }
  return { works, hasExclusive };
}

// A bracket that only advertises the digital-only bonus or the format, as 【電子限定特典つき】 or
// 【コミックス版/電子限定描き下ろし漫画付き】. Anything else, such as a volume, keeps it in the title.
const bonusNote = /【([^【】]*)】/gu;
const bonusPart =
  /^電子(?:書籍)?版?限定(?:特典|(?:描き|書き)(?:下ろし|おろし)(?:漫画|マンガ|イラスト|短編|小説|SS|ショートストーリー)?)+(?:付き?|つき|入り|収録)?$/u;
const formatPart = /^コミックス?版$/u;

function withoutBonusNote(title: string): string {
  const stripped = title.replace(bonusNote, (note, inner: string) => {
    const parts = inner
      .normalize("NFKC")
      .split(/[/・+&\s]+/u)
      .filter(Boolean);
    return parts.some((part) => bonusPart.test(part)) &&
      parts.every((part) => bonusPart.test(part) || formatPart.test(part))
      ? ""
      : note;
  });
  return stripped === title ? title : (clean(stripped) ?? title);
}

/**
 * What an Amazon page states about the title and edition of the book it sells, which the reader
 * labels as the title's own statement, then each material the description says was added, joined
 * by a space, as `新装版 描き下ろし漫画追加収録`. Material only the digital edition adds counts when the selected
 * format is digital: a Kindle book can have its own ISBN, and a print page may repeat the digital
 * blurb. The title drops a bonus note only once the label keeps the material it advertises.
 */
export function amazonEdition(
  title: string,
  description: string,
  own: BookCodes,
  formats: AmazonFacts["formats"],
  imprints: string[] = [],
): TitleStatement {
  const asin = own.identifiers?.find((code) => code.kind === "amazonAsin")?.value;
  const digital = formats.some((choices) =>
    /^(?:Kindle(?:版| Edition)|電子書籍)/iu.test(selected(asin, choices)?.name ?? ""),
  );
  const { works, hasExclusive } = addedMaterial(description, digital);
  return titleStatement(hasExclusive ? withoutBonusNote(title) : title, undefined, works, imprints);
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
