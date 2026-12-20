import type {
  AppliedPurchase,
  BookRecord,
  BookUpdate,
} from "../adapters/note-format/book-record.ts";
import type { BookWrite, NewBook, ReceiptWrite } from "../core/catalog-core.ts";
import { optionalField } from "../shared/optional-field.ts";

function appliedPurchase({ appliedAtMs, ...receipt }: ReceiptWrite): AppliedPurchase {
  return { ...receipt, appliedAt: new Date(appliedAtMs).toISOString() };
}

/**
 * coreが書くと決めた版を、本ページに書く値にする。日付の表記は本ページの書式が決める。
 * @param pendingLookup - 書き込みの後に本が待つ国立国会図書館サーチへの照会の記録
 */
export function bookUpdate(
  { wanted, edition, clearedWishes, receipt, classification }: BookWrite,
  pendingLookup: string | undefined,
): BookUpdate {
  return {
    wanted,
    ...optionalField("edition", edition),
    ...optionalField("clearedWishes", clearedWishes),
    ...optionalField("receipt", receipt && appliedPurchase(receipt)),
    ...optionalField("pendingLookup", pendingLookup),
    ...optionalField("classification", classification),
  };
}

export function newBookRecord(book: NewBook, pendingLookup: string | undefined): BookRecord {
  return {
    ...book,
    appliedPurchases: book.appliedPurchases.map(appliedPurchase),
    ...optionalField("pendingLookup", pendingLookup),
  };
}
