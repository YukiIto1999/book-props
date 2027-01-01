import type { EditionRecord } from "../adapters/note-format/book-record.ts";
import type { FieldKey, RangeKind, ReadingStatus, ShelfField } from "../core/catalog-core.ts";
import { identifiersLabel, identifierText } from "./edition-identifiers.ts";

type StandardKey = Exclude<FieldKey, `custom:${string}`>;
export type ShelfFields = Readonly<{
  labels: Readonly<Record<FieldKey, string>>;
  rangeKinds: ReadonlyMap<FieldKey, RangeKind>;
}>;

export const editionLabels = { neutral: "未所持", owned: "所持", wanted: "欲しい" } as const;
export const unspecifiedWishLabel = "欲しい（版未指定）";

export function editionState(edition?: EditionRecord): keyof typeof editionLabels {
  return edition?.owned ? "owned" : edition?.wanted ? "wanted" : "neutral";
}

/**
 * 照合結果と同じく、候補や所持状態で絞る前の現役の版で名前を決める。
 * 管理画面で一緒に並ぶアーカイブは、現役の名前と番号を変えずに区別する。
 */
export function editionName(edition: EditionRecord, editions: readonly EditionRecord[]): string {
  const archived = edition.archivedAt !== undefined;
  const label = edition.label?.trim();
  if (
    label &&
    !editions.some(
      (other) =>
        other.id !== edition.id &&
        (archived || other.archivedAt === undefined) &&
        other.label?.trim() === label,
    )
  )
    return label;
  const isbn = edition.isbns[0];
  if (isbn !== undefined) return isbn;
  let ordinal = 1;
  for (const other of editions) {
    if (other.id === edition.id) break;
    if ((other.archivedAt !== undefined) === archived) ordinal++;
  }
  return archived ? `アーカイブ版 ${ordinal}` : `版 ${ordinal}`;
}

/** 版を選ぶとき、名前として使わなかった版の表記と出版社、ISBN、ISBN以外の識別子も確認できるようにする。 */
export function editionDetails(edition: EditionRecord, name: string): string {
  const identifiers = (edition.identifiers ?? []).map(identifierText);
  return [edition.label?.trim(), edition.publisher, ...edition.isbns, ...identifiers]
    .filter((part) => part && part !== name)
    .join("、");
}

/** 本を選ぶ候補に添える、現役の版の最初のISBN。ISBNのない本は最初のISBN以外の識別子を使う。 */
export function bookCode(book: { editions: readonly EditionRecord[] }): string | undefined {
  const current = book.editions.filter((edition) => !edition.archivedAt);
  const isbn = current.find((edition) => edition.isbns.length)?.isbns[0];
  if (isbn !== undefined) return isbn;
  const identifier = current.find((edition) => edition.identifiers?.length)?.identifiers?.[0];
  return identifier && identifierText(identifier);
}

export const readingLabels: Record<ReadingStatus, string> = {
  unread: "未読",
  reading: "読書中",
  rereading: "再読中",
  finished: "読了",
  reference: "参照用",
};
/** 読書状態を付ける選択肢。`unset`は読書状態を外して未設定に戻す。 */
export const readingChoices: Readonly<Record<ReadingStatus | "unset", string>> = {
  unset: "未設定",
  ...readingLabels,
};

const standardLabels: Record<StandardKey, string> = {
  title: "書名",
  author: "著者",
  finishedOn: "読了日",
  label: "版",
  isbn: "ISBN",
  identifiers: identifiersLabel,
  publisher: "出版社",
  publishedOn: "出版日",
  cover: "表紙",
  purchasedOn: "購入日",
  purchasedFrom: "購入元",
};
export const defaultColumns: readonly StandardKey[] = [
  "author",
  "label",
  "isbn",
  "identifiers",
  "publisher",
  "purchasedOn",
];

/** coreが示す本棚の項目に表示名を付け、範囲を指定できる項目をまとめる。 */
export function shelfFields(fields: readonly ShelfField[]): ShelfFields {
  const labels: Record<FieldKey, string> = { ...standardLabels };
  const rangeKinds = new Map<FieldKey, RangeKind>();
  for (const { key, name, range } of fields) {
    if (name !== undefined) labels[key] = name;
    if (range !== undefined) rangeKinds.set(key, range);
  }
  return { labels, rangeKinds };
}
