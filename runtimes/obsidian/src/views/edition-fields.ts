import type { EditionRecord } from "../adapters/note-format/book-record.ts";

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
