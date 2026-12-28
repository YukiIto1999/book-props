import type { BookRecord } from "../adapters/note-format/book-record.ts";
import { BookNoteError } from "../adapters/note-format/error.ts";
import type { NoteFormat } from "../adapters/note-format/note-format.ts";
import type { BookContext } from "./book-change.ts";
import type { Result, StoredBook } from "./catalog.ts";
import type { BookFiles } from "./ports.ts";
import { assertUnchanged, CatalogChanged } from "./purchase.ts";

/** 一覧が読み取りの間に変わらなかった試行の値と、その一覧の更新情報。 */
export type StableRead<T> = Readonly<{ value: T; versions: ReadonlyMap<string, string> }>;

class UnreadableNote extends Error {
  readonly path: string;

  constructor(path: string, reason: string) {
    super(reason);
    this.path = path;
  }
}

export function readEntry(notes: NoteFormat, path: string, raw: string): BookRecord | undefined {
  try {
    return notes.readScoped(raw);
  } catch (error: unknown) {
    if (error instanceof BookNoteError) throw new UnreadableNote(path, error.message);
    throw error;
  }
}

export function readFailure(error: unknown): Extract<Result, { kind: "unreadable" }> | undefined {
  if (error instanceof UnreadableNote)
    return { kind: "unreadable", path: error.path, reason: error.message };
  return undefined;
}

/**
 * 一時点のファイル一覧に基づく読み取り
 * @typeParam T - 一覧全体を読み取った結果の型
 * @param files - 同じ書籍範囲の更新情報を返すファイル群
 * @param read - 一度の試行で同じ一覧だけを読む処理
 * @returns 一覧が読取中に変わらなかった試行の値と更新情報
 */
export async function readStable<T>(
  files: Pick<BookFiles, "versions">,
  read: (versions: ReadonlyMap<string, string>) => Promise<T>,
): Promise<StableRead<T>> {
  const attempt = async () => {
    const versions = files.versions();
    let value: T;
    try {
      value = await read(versions);
    } catch (error: unknown) {
      assertUnchanged(versions, files.versions());
      throw error;
    }
    assertUnchanged(versions, files.versions());
    return { value, versions };
  };
  try {
    return await attempt();
  } catch (error: unknown) {
    if (!(error instanceof CatalogChanged)) throw error;
    return attempt();
  }
}

export function readCatalog(
  { files, index }: Pick<BookContext, "files" | "index">,
  signal?: AbortSignal,
): Promise<StableRead<StoredBook[]>> {
  return readStable(files, (versions) => index.entries(versions, signal));
}
