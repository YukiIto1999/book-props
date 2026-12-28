import type { BookRecord } from "../adapters/note-format/book-record.ts";
import type { NoteFormat } from "../adapters/note-format/note-format.ts";
import type { StoredBook } from "./catalog.ts";
import type { BookFiles } from "./ports.ts";
import { Refuse } from "./purchase.ts";
import { readEntry } from "./read.ts";

type Parsed = Readonly<{ version: string; book: BookRecord | undefined }>;

/** 同時に読む本ページの数。最初の読み取りと、まとめて取り込んだ後の読み取りにだけ効く。 */
const concurrentReads = 12;

/**
 * 書籍の保存範囲の本ページを読んだ結果。更新情報が変わった本ページだけを読み直す。
 * 本が千冊あると全件の読み取りに数秒かかり、保存のたびに読むと拡張の待ち時間を超える。
 * 書き換える本ページの最新の内容は、書くときに`BookFiles.process`が渡す全文から読む。
 */
export class BookIndex {
  private parsed: ReadonlyMap<string, Parsed> = new Map();
  private readonly files: Pick<BookFiles, "versions" | "read">;
  private readonly notes: NoteFormat;

  constructor(files: Pick<BookFiles, "versions" | "read">, notes: NoteFormat) {
    this.files = files;
    this.notes = notes;
  }

  /** `versions`にある本をパスの順に返す。読み取りの間に一覧が変わったかは、呼び出し側が確かめる。 */
  async entries(
    versions: ReadonlyMap<string, string>,
    signal?: AbortSignal,
  ): Promise<StoredBook[]> {
    signal?.throwIfAborted();
    const paths = [...versions.keys()].sort();
    const found = new Map<string, Parsed>();
    const pending: [path: string, version: string][] = [];
    for (const path of paths) {
      const version = versions.get(path) ?? "";
      const known = this.parsed.get(path);
      if (known?.version === version) found.set(path, known);
      else pending.push([path, version]);
    }
    if (pending.length) {
      try {
        await this.load(pending, found, signal);
      } finally {
        this.keep(found);
      }
    }
    const ids = new Set<string>();
    const books: StoredBook[] = [];
    for (const path of paths) {
      const book = found.get(path)?.book;
      if (!book) continue;
      if (ids.has(book.id)) throw new Refuse("unavailable");
      ids.add(book.id);
      books.push({ path, book });
    }
    return books;
  }

  private async load(
    pending: readonly [path: string, version: string][],
    found: Map<string, Parsed>,
    signal: AbortSignal | undefined,
  ): Promise<void> {
    const next = pending.values();
    const work = async () => {
      for (const [path, version] of next) {
        signal?.throwIfAborted();
        const book = readEntry(this.notes, path, await this.files.read(path));
        found.set(path, { version, book });
      }
    };
    await Promise.all(Array.from({ length: Math.min(concurrentReads, pending.length) }, work));
    signal?.throwIfAborted();
  }

  /** 途中で中断しても、読む間に変わらなかった本ページの結果は次の読み取りに使う。 */
  private keep(found: ReadonlyMap<string, Parsed>): void {
    const now = this.files.versions();
    this.parsed = new Map([...found].filter(([path, { version }]) => now.get(path) === version));
  }
}
