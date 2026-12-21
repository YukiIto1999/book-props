import type { BookRecord } from "../adapters/note-format/book-record.ts";
import type { BookContext } from "./book-change.ts";
import type { Operation, Result, StoredBook } from "./catalog.ts";
import { hasPendingMove, Refuse } from "./purchase.ts";
import { readEntry, readFailure, readStable, type StableRead } from "./read.ts";

/** Only inspections reuse parsed notes. Writes always read the actual files again. */
export class InspectionIndex {
  private previous?: StableRead<{
    parsed: Map<string, BookRecord | undefined>;
    entries: StoredBook[];
  }>;

  private readonly source: BookContext;
  constructor(source: BookContext) {
    this.source = source;
  }

  async preview(operation: Operation): Promise<Result> {
    try {
      const entries = await this.entries();
      if (!this.source.active() || hasPendingMove(entries)) return { kind: "unavailable" };
      return { kind: "observed", outcome: this.source.rules.inspect(operation, entries) };
    } catch (error: unknown) {
      return readFailure(error) ?? { kind: "unavailable" };
    }
  }

  async entries(signal?: AbortSignal): Promise<readonly StoredBook[]> {
    const source = this.source;
    const previous = this.previous;
    const snapshot = await readStable(source.files, async (versions) => {
      signal?.throwIfAborted();
      const pending: string[] = [];
      for (const [path, version] of versions) {
        if (previous?.versions.get(path) !== version) pending.push(path);
      }
      if (previous && pending.length === 0 && versions.size === previous.versions.size)
        return previous.value;

      const parsed = new Map<string, BookRecord | undefined>();
      // Bound outstanding Vault reads on first use and after bulk imports.
      const next = pending.values();
      const load = async () => {
        for (const path of next) {
          signal?.throwIfAborted();
          parsed.set(path, readEntry(source.notes, path, await source.files.read(path)));
        }
      };
      await Promise.all(Array.from({ length: Math.min(12, pending.length) }, load));
      const entries: StoredBook[] = [];
      const ids = new Set<string>();
      for (const path of [...versions.keys()].sort()) {
        if (!parsed.has(path)) parsed.set(path, previous?.value.parsed.get(path));
        const book = parsed.get(path);
        if (!book) continue;
        if (ids.has(book.id)) throw new Refuse("unavailable");
        ids.add(book.id);
        entries.push({ path, book });
      }
      return { parsed, entries };
    });
    signal?.throwIfAborted();
    this.previous = snapshot;
    return snapshot.value.entries;
  }
}
