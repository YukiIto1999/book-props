import type { BookRecord } from "../adapters/note-format/book-record.ts";
import type { NoteFormat } from "../adapters/note-format/note-format.ts";
import type { StoredBook } from "./catalog.ts";
import type { BookFiles } from "./ports.ts";
import { Refuse } from "./purchase.ts";
import { readEntry } from "./read.ts";

type Read = Readonly<{ version: string; book: Promise<BookRecord | undefined> }>;

/** 同時に読む本ページの数。最初の読み取りと、まとめて取り込んだ後の読み取りにだけ効く。 */
const concurrentReads = 12;

/** `signal`が中断したら、`work`の終わりを待たずに例外にする。`work`は止めない。 */
async function untilAborted<T>(work: Promise<T>, signal: AbortSignal | undefined): Promise<T> {
  if (!signal) return work;
  const aborted = Promise.withResolvers<never>();
  const abort = () => aborted.reject(signal.reason);
  signal.addEventListener("abort", abort, { once: true });
  try {
    return await Promise.race([aborted.promise, work]);
  } finally {
    signal.removeEventListener("abort", abort);
  }
}

/**
 * 書籍の保存範囲の本ページを読んだ結果。更新情報が変わった本ページだけを読み直す。
 * 本が千冊あると全件の読み取りに数秒かかり、保存のたびに読むと拡張の待ち時間を超える。
 * 読み取りは本ページごとに一つで、同時に求めた操作が分け合う。求めた操作が時間切れになっても
 * 最後まで読み、次の操作に使う。
 * 書き換える本ページの最新の内容は、書くときに`BookFiles.process`が渡す全文から読む。
 */
export class BookIndex {
  private readonly reads = new Map<string, Read>();
  private readonly waiting: (() => void)[] = [];
  private running = 0;
  private readonly files: Pick<BookFiles, "read">;
  private readonly notes: NoteFormat;

  constructor(files: Pick<BookFiles, "read">, notes: NoteFormat) {
    this.files = files;
    this.notes = notes;
  }

  /** `versions`にある本をパスの順に返す。読み取りの間に一覧が変わったかは、呼び出し側が確かめる。 */
  async entries(
    versions: ReadonlyMap<string, string>,
    signal?: AbortSignal,
  ): Promise<StoredBook[]> {
    signal?.throwIfAborted();
    for (const path of this.reads.keys()) if (!versions.has(path)) this.reads.delete(path);
    const listed = [...versions].sort(([a], [b]) => (a < b ? -1 : 1));
    const found = await untilAborted(
      Promise.all(
        listed.map(async ([path, version]) => ({ path, book: await this.book(path, version) })),
      ),
      signal,
    );
    const ids = new Set<string>();
    const books: StoredBook[] = [];
    for (const { path, book } of found) {
      if (!book) continue;
      if (ids.has(book.id)) throw new Refuse("unavailable");
      ids.add(book.id);
      books.push({ path, book });
    }
    return books;
  }

  /** 同じ更新情報の読み取りがあればその結果を返す。失敗した読み取りは残さず、次に読み直す。 */
  private book(path: string, version: string): Promise<BookRecord | undefined> {
    const known = this.reads.get(path);
    if (known?.version === version) return known.book;
    const read = { version, book: this.load(path) };
    this.reads.set(path, read);
    read.book.catch(() => {
      if (this.reads.get(path) === read) this.reads.delete(path);
    });
    return read.book;
  }

  private async load(path: string): Promise<BookRecord | undefined> {
    if (this.running < concurrentReads) this.running++;
    else {
      const turn = Promise.withResolvers<void>();
      this.waiting.push(turn.resolve);
      await turn.promise;
    }
    try {
      return readEntry(this.notes, path, await this.files.read(path));
    } finally {
      const next = this.waiting.shift();
      if (next) next();
      else this.running--;
    }
  }
}
