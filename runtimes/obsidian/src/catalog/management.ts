import type { CustomField, EditionRecord } from "../adapters/note-format/book-record.ts";
import { BookNoteError } from "../adapters/note-format/error.ts";
import { confirmsReading } from "../adapters/note-format/reading.ts";
import { confirmsEdition } from "../adapters/note-format/update.ts";
import { decodeCustomField } from "../adapters/note-format/values.ts";
import type { BookStep, Reading } from "../core/catalog-core.ts";
import { change, Stop, type BookContext, type Scope } from "./book-change.ts";
import type { StoredBook } from "./catalog.ts";
import { runMove } from "./edition-move.ts";
import { restoreMoveCopy } from "./edition-recovery.ts";
import { assertUnchanged, CatalogChanged } from "./purchase.ts";
import { readCatalog, type StableRead } from "./read.ts";
import { recordEdition } from "./edition.ts";

export type Management =
  | { action: "editEdition"; bookId: string; baseline: EditionRecord; value: EditionRecord }
  | { action: "addEdition"; bookId: string; value: EditionRecord }
  | { action: "updateCustomField"; bookId: string; baseline?: CustomField; value?: CustomField }
  | { action: "setReading"; bookId: string; baseline: Reading; value: Reading }
  | { action: "archive" | "restore"; bookId: string; editionId?: string }
  | { action: "move"; bookId: string; editionId: string; destinationId: string }
  | { action: "restoreMoveCopy"; bookId: string; editionId: string }
  | { action: "recoverMove" | "cancelMove"; bookId: string };
export type ManagementResult = "saved" | "conflict" | "unavailable" | "pending";
type Step<K extends BookStep["kind"]> = Extract<BookStep, { kind: K }>;

async function addEdition({ context, source, versions }: Scope, step: Step<"addEdition">) {
  const value = recordEdition(step.edition);
  const path = await change(context, source, step, (raw, book) => {
    assertUnchanged(versions, context.files.versions(), source.path, source.path);
    return context.notes.writeUpdate(raw, { wanted: book.wanted, edition: value });
  });
  const saved = context.notes.readScoped(await context.files.read(path));
  return saved?.editions.some((stored) => confirmsEdition(stored, value)) ? "saved" : "pending";
}

async function reviseEdition({ context, source, versions }: Scope, step: Step<"editEdition">) {
  const value = recordEdition(step.edition);
  const path = await change(context, source, step, (raw) => {
    assertUnchanged(versions, context.files.versions(), source.path, source.path);
    return context.notes.editEdition(raw, value);
  });
  const saved = context.notes.readScoped(await context.files.read(path));
  const actual = saved?.editions.find(({ id }) => id === value.id);
  return actual && confirmsEdition(actual, value) && actual.publisher === value.publisher
    ? "saved"
    : "pending";
}

async function changeCustomField({ context, source }: Scope, step: Step<"updateCustomField">) {
  const { baseline, value } = step;
  const path = await change(context, source, step, (raw) =>
    context.notes.updateCustomField(raw, baseline, value),
  );
  const book = context.notes.readScoped(await context.files.read(path));
  if (book?.id !== source.book.id) return "pending";
  const field = book.customFields?.find(({ name }) => name === (value?.name ?? baseline?.name));
  const expected = value && decodeCustomField(value);
  return JSON.stringify(field) === JSON.stringify(expected) ? "saved" : "pending";
}

/** 読書状態と読了日のうち、見たときから変える部分だけを書く。購入希望、版、本文は変えない。 */
async function setReading({ context, source }: Scope, step: Step<"setReading">) {
  const { baseline, value } = step;
  const path = await change(context, source, step, (raw) =>
    context.notes.setReading(raw, baseline, value),
  );
  const saved = context.notes.readScoped(await context.files.read(path));
  return saved?.id === source.book.id && confirmsReading(saved, baseline, value)
    ? "saved"
    : "pending";
}

/** 本または版をアーカイブ、または元に戻す。記録は消さず、アーカイブした時刻だけを書き換える。 */
async function setArchive({ context, source, versions }: Scope, step: Step<"setArchivedAt">) {
  const { editionId, archivedAt } = step;
  const path = await change(context, source, step, (raw) => {
    if (!archivedAt) assertUnchanged(versions, context.files.versions());
    return context.notes.setArchivedAt(raw, editionId, archivedAt ?? null);
  });
  const saved = context.notes.readScoped(await context.files.read(path));
  const target =
    saved?.id !== source.book.id
      ? undefined
      : editionId
        ? saved.editions.find(({ id }) => id === editionId)
        : saved;
  return target && target.archivedAt === archivedAt ? "saved" : "pending";
}

/** coreが決めた一つの変更を、操作の対象の本に書く。 */
async function write(scope: Scope, step: BookStep): Promise<ManagementResult> {
  switch (step.kind) {
    case "addEdition":
      return addEdition(scope, step);
    case "editEdition":
      return reviseEdition(scope, step);
    case "updateCustomField":
      return changeCustomField(scope, step);
    case "setReading":
      return setReading(scope, step);
    case "setArchivedAt":
      return setArchive(scope, step);
    default:
      throw new Error(`操作の計画に、書けない変更があります: ${step.kind}`);
  }
}

async function dispatch(scope: Scope, command: Management): Promise<ManagementResult> {
  if (command.action === "restoreMoveCopy") return restoreMoveCopy(scope, command.editionId);
  const plan = scope.context.rules.manage(command, scope.entries);
  switch (plan.kind) {
    case "conflict":
    case "pending":
      return plan.kind;
    case "write":
      return write(scope, plan.step);
    case "move":
      return runMove(scope, command, plan.stages);
  }
}

function failureOf(error: unknown): ManagementResult {
  if (error instanceof CatalogChanged) return "conflict";
  if (error instanceof Stop) return error.reason;
  return error instanceof BookNoteError && error.code === "conflict" ? "conflict" : "unavailable";
}

/** 書籍の保存範囲の本を読む。操作を受け付けていないか読めなければ、その結果を返す。 */
export async function readBooks(
  context: BookContext,
): Promise<StableRead<StoredBook[]> | ManagementResult> {
  if (!context.active()) return "unavailable";
  try {
    return await readCatalog(context);
  } catch (error: unknown) {
    return failureOf(error);
  }
}

/** 読んだ本で、一つの操作をcoreに判定させて書く。 */
export async function manageRead(
  context: BookContext,
  { value: entries, versions }: StableRead<StoredBook[]>,
  command: Management,
): Promise<ManagementResult> {
  const progress = { moveStarted: false };
  try {
    const source = entries.find(({ book }) => book.id === command.bookId);
    if (!source) return "conflict";
    return await dispatch({ context, source, entries, versions, progress }, command);
  } catch (error: unknown) {
    return progress.moveStarted ? "pending" : failureOf(error);
  }
}

export async function manageBooks(
  context: BookContext,
  command: Management,
): Promise<ManagementResult> {
  const books = await readBooks(context);
  return typeof books === "string" ? books : manageRead(context, books, command);
}
