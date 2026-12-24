import type { EditionRecord } from "../adapters/note-format/book-record.ts";
import { optionalField } from "../shared/optional-field.ts";

/** 版の編集画面で、一つの入力欄で直す版の項目と、その表示名。 */
export const editionFields = [
  ["label", "版"],
  ["publisher", "出版社"],
  ["publishedOn", "出版日"],
  ["cover", "表紙URL"],
  ["purchasedOn", "購入日"],
  ["purchasedFrom", "購入元"],
] as const;
export type EditionField = (typeof editionFields)[number][0];

export function isDateField(key: EditionField): boolean {
  return key === "publishedOn" || key === "purchasedOn";
}

/**
 * 編集した日付だけを保存形式に正規化するための検査
 * @param metadata - 保存する版の入力値
 * @param baseline - 編集を開始した時点の版
 * @param calendarDate - 実在する日付をYYYY-MM-DDにする、coreの日付の規則
 * @returns 最初の日付のエラー
 */
export function normalizeDates(
  metadata: Partial<Record<EditionField, string>>,
  baseline: EditionRecord | undefined,
  calendarDate: (value: string) => string | undefined,
): string | undefined {
  for (const [key, label] of editionFields) {
    const value = metadata[key];
    if (!isDateField(key) || value === undefined || value === baseline?.[key]) continue;
    const day = calendarDate(value);
    if (!day) return `${label}に実在する日付を入力してください: ${value}`;
    metadata[key] = day;
  }
  return undefined;
}

/**
 * 版の編集画面で直さない書誌のうち、保存する版に引き継ぐもの
 * @param baseline - 編集を開始した時点の版
 * @param edited - 保存する版のISBNと入力欄の値
 * @returns シリーズと旧版と別表記は残るISBNのものに限る。同じ本の別の商品の番号はそのまま渡し、
 * この版の番号になったものと重なるものは、購入の書き込みと同じくcoreが除く。出版者の表示と出版年月は、
 * 元にした出版社と出版日が変わらない間だけ引き継ぐ
 */
export function carriedFields(
  baseline: EditionRecord | undefined,
  edited: Readonly<{
    isbns: readonly string[];
    metadata: Partial<Record<EditionField, string>>;
  }>,
): Partial<EditionRecord> {
  const { isbns, metadata } = edited;
  const retained = ({ isbn }: { isbn: string }) => isbns.includes(isbn);
  const series = baseline?.series?.filter(retained);
  const alternates = baseline?.alternates?.filter(retained);
  const predecessors = baseline?.predecessors?.filter(retained);
  const samePublisher = metadata.publisher === baseline?.publisher;
  const sameDate = metadata.publishedOn === baseline?.publishedOn;
  return {
    ...optionalField("series", series?.length ? series : undefined),
    ...optionalField("alternates", alternates?.length ? alternates : undefined),
    ...optionalField("predecessors", predecessors?.length ? predecessors : undefined),
    ...optionalField("workReferences", baseline?.workReferences),
    ...optionalField("issuers", samePublisher ? baseline?.issuers : undefined),
    ...optionalField("publishedMonth", sameDate ? baseline?.publishedMonth : undefined),
  };
}
