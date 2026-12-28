import type { BookContext } from "./book-change.ts";
import type { Operation, Result } from "./catalog.ts";
import { hasPendingMove } from "./purchase.ts";
import { readCatalog, readFailure } from "./read.ts";

/** 書き込まずに、操作の対象になる本と版を調べる。 */
export async function previewOperation(
  context: BookContext,
  operation: Operation,
): Promise<Result> {
  try {
    const { value: entries } = await readCatalog(context);
    if (!context.active() || hasPendingMove(entries)) return { kind: "unavailable" };
    return { kind: "observed", outcome: context.rules.inspect(operation, entries) };
  } catch (error: unknown) {
    return readFailure(error) ?? { kind: "unavailable" };
  }
}
