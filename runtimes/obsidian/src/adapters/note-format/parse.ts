import { isMap, isNode, isScalar, isSeq, parseDocument, type YAMLMap, type YAMLSeq } from "yaml";
import type { CatalogCore, ReadingStatus } from "../../core/catalog-core.ts";
import { isJsonObject } from "../../shared/json-object.ts";
import { optionalField } from "../../shared/optional-field.ts";
import type {
  AppliedPurchase,
  AuthorRole,
  BookRecord,
  Capture,
  CustomField,
  EditionRecord,
  PendingMove,
  SeriesEntry,
} from "./book-record.ts";
import { classificationKey } from "./classification.ts";
import { finishedOnKey, readingStatusKey } from "./reading.ts";
import type { Frontmatter } from "./edit.ts";
import { BookNoteError, unreadable } from "./error.ts";
import { decodeCustomFields, plainMap, text } from "./values.ts";

/**
 * 本ページの書式が使うcoreの規則。保存済みのISBNが正規のISBN-13かを決め、日本十進分類法の番号から
 * 要目と細目の名前を作る。
 */
export type NoteRules = Pick<CatalogCore, "isCanonicalIsbnList" | "ndcSection" | "ndcSubsection">;

/** 読み取った本と、書き換えに使うYAMLのノード。 */
export type ParsedNote = Readonly<{
  header: Frontmatter;
  root: YAMLMap;
  managed: YAMLMap;
  editions: YAMLSeq;
  purchases: YAMLSeq;
  book: BookRecord;
}>;

const readingStates: Readonly<Record<ReadingStatus, true>> = {
  unread: true,
  reading: true,
  rereading: true,
  finished: true,
  reference: true,
};
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const digest = /^[0-9a-f]{64}$/;
const instant = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{3})?Z$/;

function frontmatter(raw: string): Frontmatter {
  const start = /^\uFEFF?---[ \t]*(\r?\n)/.exec(raw);
  if (!start) return unreadable("本ページの先頭にYAMLがありません。");
  const [opening, lineBreak = "\n"] = start;
  const offset = opening.length;
  const remaining = raw.slice(offset);
  const close = /^---[ \t]*(?:\r?\n|$)/m.exec(remaining);
  if (!close) return unreadable("本ページのYAMLが閉じられていません。");
  return {
    offset,
    end: offset + close.index,
    source: remaining.slice(0, close.index),
    lineBreak,
  };
}

export function map(node: unknown, field: string): YAMLMap {
  return isMap(node) ? node : unreadable(`${field} はYAMLのマップではありません。`);
}

function seq(node: unknown, field: string): YAMLSeq {
  return isSeq(node) ? node : unreadable(`${field} はYAMLのリストではありません。`);
}

function readId(node: unknown, field: string): string {
  const value = text(node, field);
  return uuid.test(value) ? value : unreadable(`${field} のIDを読み取れません。`);
}

function optionalText(record: YAMLMap, field: string): string | undefined {
  const node = record.get(field, true);
  const blank = isScalar(node) && (node.value === null || node.value === "");
  return node === undefined || blank ? undefined : text(node, field);
}

function flag(node: unknown, field: string): boolean {
  return isScalar(node) && typeof node.value === "boolean"
    ? node.value
    : unreadable(`${field} はtrueかfalseで指定してください。`);
}

function absent(node: unknown): boolean {
  return node === undefined || (isScalar(node) && node.value === null);
}

function texts(record: YAMLMap, field: string): string[] {
  const node = record.get(field, true);
  if (absent(node)) return [];
  return seq(node, field).items.map((item) => text(item, field));
}

/** 版のシリーズ。ISBNごとに一つまで。 */
function readSeries(edition: YAMLMap): SeriesEntry[] {
  const node = edition.get("series", true);
  if (absent(node)) return [];
  const entries = seq(node, "版のシリーズ").items.map((item) => {
    const entry = map(item, "版のシリーズ");
    return {
      isbn: text(entry.get("isbn", true), "シリーズのISBN"),
      name: text(entry.get("name", true), "シリーズ名"),
    };
  });
  if (new Set(entries.map(({ isbn }) => isbn)).size !== entries.length) {
    return unreadable("版のシリーズは、ISBNごとに一つずつ指定してください。");
  }
  return entries;
}

/** 旧版のISBNは、この版のISBNとは別に読む。 */
function readPredecessors(edition: YAMLMap, rules: NoteRules) {
  const node = edition.get("predecessors", true);
  if (absent(node)) return undefined;
  const seen = new Set<string>();
  const links = seq(node, "旧版の書誌").items.map((item) => {
    const entry = map(item, "旧版の書誌");
    const isbn = text(entry.get("isbn", true), "新版のISBN");
    const previous = text(entry.get("previous", true), "旧版のISBN");
    if (seen.has(isbn) || !rules.isCanonicalIsbnList([isbn, previous]))
      return unreadable("新版のISBNごとに、異なる旧版のISBNを一つ、ISBN-13で指定してください。");
    seen.add(isbn);
    return { isbn, previous };
  });
  return links.length ? links : undefined;
}

/** 著者の役割。著者の名前から役割へのマップ。 */
function readAuthorRoles(managed: YAMLMap): AuthorRole[] {
  const node = managed.get("author-roles", true);
  if (absent(node)) return [];
  return map(node, "著者の役割").items.map(({ key, value }) => ({
    name: text(key, "役割を持つ著者"),
    role: text(value, "著者の役割"),
  }));
}

function readEdition(node: unknown, rules: NoteRules): EditionRecord {
  const edition = map(node, "版");
  const isbns = texts(edition, "isbns");
  if (!rules.isCanonicalIsbnList(isbns)) {
    return unreadable("版のISBNは、重複しないISBN-13の文字列で指定してください。");
  }
  const owned = flag(edition.get("owned", true), "版の所持");
  const wish = edition.get("wanted", true);
  const wanted = wish !== undefined && flag(wish, "版の購入希望");
  if (owned && wanted) return unreadable("同じ版の所持と購入希望を両方trueにはできません。");
  const series = readSeries(edition);
  return {
    id: readId(edition.get("id", true), "版"),
    owned,
    ...optionalField("wanted", wanted || undefined),
    isbns,
    ...optionalField("label", optionalText(edition, "label")),
    ...optionalField("publisher", optionalText(edition, "publisher")),
    ...optionalField("publishedOn", optionalText(edition, "published-on")),
    ...optionalField("cover", optionalText(edition, "cover")),
    ...optionalField("purchasedOn", optionalText(edition, "purchased-on")),
    ...optionalField("purchasedFrom", optionalText(edition, "purchased-from")),
    ...optionalField("archivedAt", optionalText(edition, "archived-at")),
    ...optionalField("series", series.length ? series : undefined),
    ...optionalField("predecessors", readPredecessors(edition, rules)),
  };
}

export function readEditionBackup(
  signature: string,
  rules: NoteRules,
): Capture & { edition: EditionRecord } {
  const document = parseDocument(signature);
  if (document.errors.length) return unreadable("移動中の版の控えを読めません。");
  const edition = readEdition(document.contents, rules);
  const content = plainMap(map(document.contents, "移動中の版の控え"));
  return { edition, content, signature: JSON.stringify(content) };
}

/** 適用済み購入の記録が、この本についての正しい形式であることを確かめる。 */
export function checkPurchase(purchase: AppliedPurchase, bookId: string): AppliedPurchase {
  const valid =
    uuid.test(purchase.requestId) &&
    uuid.test(purchase.clientId) &&
    digest.test(purchase.inputHash) &&
    purchase.bookId === bookId &&
    uuid.test(purchase.editionId) &&
    instant.test(purchase.appliedAt) &&
    Number.isFinite(Date.parse(purchase.appliedAt));
  return valid ? purchase : unreadable("適用済み購入の記録の形式が正しくありません。");
}

function readPurchase(node: unknown, bookId: string): AppliedPurchase {
  const record = map(node, "適用済み購入");
  const applied = map(record.get("result", true), "購入結果");
  return checkPurchase(
    {
      requestId: text(record.get("request-id", true), "要求ID"),
      clientId: text(record.get("client-id", true), "要求元ID"),
      inputHash: text(record.get("input-hash", true), "要求の指紋"),
      appliedAt: text(record.get("applied-at", true), "適用時刻"),
      bookId: text(applied.get("book-id", true), "購入結果の本"),
      editionId: text(applied.get("edition-id", true), "購入結果の版"),
    },
    bookId,
  );
}

function readMove(
  encoded: string | undefined,
  bookId: string,
  rules: NoteRules,
): PendingMove | undefined {
  if (!encoded) return undefined;
  let value: unknown;
  try {
    value = JSON.parse(encoded);
  } catch {
    return unreadable("版の移動記録を読めません。");
  }
  if (!isJsonObject(value)) return unreadable("版の移動記録を読めません。");
  const { editionId, destinationId, digest: signature, backup } = value;
  const valid =
    typeof editionId === "string" &&
    uuid.test(editionId) &&
    typeof destinationId === "string" &&
    uuid.test(destinationId) &&
    destinationId !== bookId &&
    typeof signature === "string" &&
    digest.test(signature);
  if (!valid || (backup !== undefined && typeof backup !== "string"))
    return unreadable("版の移動記録を読めません。");
  if (backup !== undefined && readEditionBackup(backup, rules).edition.id !== editionId)
    return unreadable("移動中の版の控えが移動記録と一致しません。");
  return { editionId, destinationId, digest: signature, ...optionalField("backup", backup) };
}

function readEditions(editions: YAMLSeq, rules: NoteRules): EditionRecord[] {
  const records = editions.items.map((edition) => readEdition(edition, rules));
  if (new Set(records.map(({ id }) => id)).size !== records.length) {
    return unreadable("同じ版IDが一つの本ページに複数あります。");
  }
  return records;
}

function readPurchases(purchases: YAMLSeq, bookId: string): AppliedPurchase[] {
  const records = purchases.items.map((entry) => readPurchase(entry, bookId));
  const keys = new Set(records.map(({ clientId, requestId }) => `${clientId}:${requestId}`));
  if (keys.size !== records.length) {
    return unreadable("同じ要求元・要求IDの購入が一つの本ページに複数あります。");
  }
  return records;
}

function isReadingStatus(value: string): value is ReadingStatus {
  return Object.hasOwn(readingStates, value);
}

function readReadingStatus(root: YAMLMap): ReadingStatus | undefined {
  const status = optionalText(root, readingStatusKey);
  if (status === undefined) return undefined;
  return isReadingStatus(status) ? status : unreadable("読書状態を読み取れません。");
}

function readTags(root: YAMLMap): string[] {
  const tags = root.get("tags", true);
  if (isSeq(tags)) {
    return tags.items.flatMap((tag) =>
      isScalar(tag) && typeof tag.value === "string" ? [tag.value] : [],
    );
  }
  if (isScalar(tags) && typeof tags.value === "string") {
    return tags.value.split(/[\s,]+/).filter(Boolean);
  }
  return [];
}

function readCustomFields(managed: YAMLMap): CustomField[] {
  const custom = managed.get("custom-fields", true);
  if (custom === undefined || (isScalar(custom) && custom.value === null)) return [];
  return decodeCustomFields(seq(custom, "独自項目").items);
}

/**
 * 本の日本十進分類法の番号。Obsidianが数値として書いた番号(`7.64`)も文字列にして読み、正規の形には
 * coreがそろえる。リストのような値も、手で書いた値として上書きしないよう、YAMLの書き方のまま読む。
 */
function readClassification(root: YAMLMap): string | undefined {
  const node: unknown = root.get(classificationKey, true);
  if (!isScalar(node)) return isNode(node) ? node.toString().trim() || undefined : undefined;
  const { value } = node;
  const written = typeof value === "number" ? String(value) : value;
  return typeof written === "string" ? written.trim() || undefined : undefined;
}

function readBook(
  { root, managed, editions, purchases }: Omit<ParsedNote, "header" | "book">,
  rules: NoteRules,
): BookRecord {
  const bookId = readId(managed.get("book-id", true), "本");
  const ownedEditions = readEditions(editions, rules);
  const appliedPurchases = readPurchases(purchases, bookId);
  const readingStatus = readReadingStatus(root);
  const tags = readTags(root);
  const customFields = readCustomFields(managed);
  return {
    id: bookId,
    title: text(root.get("book-title", true), "書名"),
    authors: texts(root, "book-authors"),
    authorRoles: readAuthorRoles(managed),
    tags,
    wanted: flag(root.get("book-wanted", true), "購入希望"),
    ...optionalField("readingStatus", readingStatus),
    ...optionalField("finishedOn", optionalText(root, finishedOnKey)),
    ...optionalField("archivedAt", optionalText(managed, "archived-at")),
    editions: ownedEditions,
    appliedPurchases,
    ...optionalField("pendingMove", readMove(optionalText(managed, "pending-move"), bookId, rules)),
    ...optionalField("pendingLookup", optionalText(managed, "pending-lookup")),
    ...optionalField("classification", readClassification(root)),
    customFields,
  };
}

/** 本ページを読み取り、書き換えに使うYAMLのノードと一緒に返す。 */
export function parseNote(raw: string, rules: NoteRules): ParsedNote {
  const header = frontmatter(raw);
  const doc = parseDocument(header.source, { uniqueKeys: true, strict: true });
  if (doc.errors.length) return unreadable("本ページのYAMLが壊れています。");
  const root = map(doc.contents, "本ページ");
  const managed = map(root.get("book-props", true), "book-props");
  if (managed.get("schema") !== 1) {
    throw new BookNoteError("unsupported-format", "未対応の本ページ形式です。");
  }
  const editions = seq(managed.get("editions", true), "editions");
  const purchases = seq(managed.get("applied-purchases", true), "applied-purchases");
  const book = readBook({ root, managed, editions, purchases }, rules);
  return { header, root, managed, editions, purchases, book };
}
