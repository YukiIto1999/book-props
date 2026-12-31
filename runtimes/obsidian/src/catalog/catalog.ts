import type { EditionIdentifier, Product as WireProduct } from "@book-props/vault-contract";
import type { BookRecord, EditionRecord } from "../adapters/note-format/book-record.ts";
import type { NoteFormat } from "../adapters/note-format/note-format.ts";
import type { Action, BookOptions, CatalogCore, IsbnList, Outcome } from "../core/catalog-core.ts";
import { optionalField } from "../shared/optional-field.ts";
import { BookIndex } from "./book-index.ts";
import { LibraryLookups, type TitleConflict } from "./bibliography.ts";
import type { BookContext, Serial } from "./book-change.ts";
import { followClassifications } from "./classification.ts";
import { missingMoveCopies, settledShelf, type MissingCopy } from "./edition-recovery.ts";
import { exportNotes, importNotes, maintainBooks, type ImportResult } from "./maintenance.ts";
import { manageBooks, type Management, type ManagementResult } from "./management.ts";
import { noteNaming, NoteNames } from "./note-name.ts";
import type { BibliographyLookup, BookFiles } from "./ports.ts";
import { PortableLibrary } from "./portable-library.ts";
import {
  assertUnchanged,
  CatalogChanged,
  confirmedWrite,
  inputHash,
  Refuse,
  type Write,
  type WriteProgress,
} from "./purchase.ts";
import { readCatalog, readEntry, readFailure } from "./read.ts";
import { previewOperation } from "./preview.ts";
import { ReadingRecords } from "./reading-records.ts";
import { bookUpdate, newBookRecord } from "./book-write.ts";
import { CatalogRules, type Commit, type Stamp } from "./rules.ts";
import { ShelfQuery } from "./shelf-query.ts";

/**
 * 拡張から届く書誌に、登録画面で扱う購入の記録と、国立国会図書館サーチの書誌が示す本と版の項目を
 * 加えたもの。シリーズは版のシリーズ名だけ。
 */
export type Product = Readonly<
  WireProduct &
    Pick<EditionRecord, "purchasedOn" | "purchasedFrom" | "issuers" | "publishedMonth"> &
    Pick<BookRecord, "volume" | "partTitle" | "classification"> & { series?: string }
>;
export type PurchaseKey = Readonly<{ clientId: string; requestId: string; issuedAt: number }>;
export type Selection = Readonly<{ bookId: string; editionId?: string }>;
/** `lookup`が真なら、書いた書誌を後で国立国会図書館サーチの書誌で書き換える。 */
export type Operation = Readonly<{
  action: Action;
  product: Product;
  purchase?: PurchaseKey;
  selection?: Selection;
  lookup?: boolean;
}>;
export type StoredBook = Readonly<{ path: string; book: BookRecord }>;
export type Result =
  | { kind: "observed"; outcome: Outcome; path?: string | undefined }
  | { kind: "needsInput"; outcome: Outcome }
  | { kind: "saved"; bookId: string; editionId?: string }
  | { kind: "replayed"; bookId: string; editionId: string }
  | { kind: "unreadable"; path: string; reason: string }
  | { kind: "unknown" | "unavailable" | "conflict" | "notSaved" };
type Request = Pick<Write, "operation" | "signal" | "hash">;

/**
 * 書籍の保存範囲の本と版の操作を、一つずつ順に受け付ける。本ページを読み、coreに判定させ、
 * 判定どおりに書く。書く直前に読み直して、判定が変わっていれば書かない。
 */
export class Catalog {
  private tail: Promise<unknown> = Promise.resolve();
  private accepting = true;

  private readonly core: CatalogCore;
  private readonly context: BookContext;
  private readonly portable: PortableLibrary;
  /** 国立国会図書館サーチでの照会と、表記をそろえる案。 */
  readonly bibliography: LibraryLookups;
  /** 本ページの名前を、いまの書名と本IDから決まる名前に合わせる操作。 */
  readonly noteNames: NoteNames;
  /** 本の読書状態と読了日の記録。 */
  readonly reading: ReadingRecords;

  constructor(
    files: BookFiles,
    core: CatalogCore,
    notes: NoteFormat,
    library: BibliographyLookup,
    onTitleConflict?: (conflict: TitleConflict) => void,
  ) {
    this.core = core;
    const rules = new CatalogRules(core, notes);
    this.context = {
      files,
      index: new BookIndex(files, notes),
      notes,
      rules,
      active: () => this.accepting,
    };
    this.portable = new PortableLibrary(core, notes);
    const serial: Serial = (work) => this.serial(work);
    this.bibliography = new LibraryLookups(this.context, library, serial, onTitleConflict);
    this.noteNames = new NoteNames(this.context, serial);
    this.reading = new ReadingRecords(this.context, serial);
  }

  async entries(): Promise<StoredBook[]> {
    return (await readCatalog(this.context)).value;
  }
  /** Vaultの外に控えた版のうち、どの本にも見当たらないものと、それぞれを戻してよい本。 */
  moveCopiesMissingFrom(entries: readonly StoredBook[]): Promise<MissingCopy[]> {
    return missingMoveCopies(this.context, entries);
  }
  /** 一冊の本に、どの管理の操作を勧めるか。 */
  bookOptions(entries: readonly StoredBook[], bookId: string): BookOptions {
    return this.context.rules.options(entries, bookId);
  }
  shelf(): Promise<{ entries: StoredBook[]; moving: boolean }> {
    return this.serial(async () => {
      if (!this.accepting) throw new Refuse("unavailable");
      const versions = this.context.files.versions();
      const entries = await this.context.index.entries(versions);
      assertUnchanged(versions, this.context.files.versions());
      return settledShelf(this.context, entries);
    });
  }
  /** 本棚を開く。閉じるときは`query.close()`を呼ぶ。 */
  async openShelf(): Promise<{ query: ShelfQuery<StoredBook>; moving: boolean }> {
    const { entries, moving } = await this.shelf();
    return { query: ShelfQuery.open(this.core, entries), moving };
  }

  preview(operation: Operation): Promise<Result> {
    return previewOperation(this.context, operation);
  }

  validIdentifiers(identifiers: readonly EditionIdentifier[]): boolean {
    return this.core.validIdentifiers([...identifiers]);
  }

  normalizeIsbns(isbns: readonly string[]): IsbnList {
    return this.context.rules.normalizeIsbns(isbns);
  }

  /** 著者の一覧を、一人ずつに保存する役割を添えた表記(「島田 浩二 (訳)」など)にする。 */
  authorEntries(authors: readonly string[]): string[] {
    return this.core.authorEntries([...authors]);
  }

  /** 人が書いた実在する日付をYYYY-MM-DDにする。実在しない日付なら`undefined`。 */
  calendarDate(value: string): string | undefined {
    return this.context.rules.calendarDate(value);
  }

  async reconcile(operation: Operation, signal?: AbortSignal): Promise<Result> {
    const { purchase } = operation;
    if (
      this.halted(signal) ||
      operation.action !== "purchase" ||
      !purchase ||
      !this.context.rules.admits(operation)
    )
      return { kind: "unknown" };
    try {
      const { value: entries } = await readCatalog(this.context, signal);
      const hash = await inputHash(operation);
      if (this.halted(signal)) return { kind: "unknown" };
      return this.context.rules.reconcile(purchase, hash, entries);
    } catch {
      return { kind: "unknown" };
    }
  }

  private serial<T>(work: () => Promise<T>): Promise<T> {
    const next = this.tail.then(work);
    this.tail = next.catch(() => undefined);
    return next;
  }

  manage(command: Management): Promise<ManagementResult> {
    return this.serial(() => manageBooks(this.context, command));
  }

  exportLibrary(): Promise<string> {
    return this.serial(async () => this.portable.encode(await exportNotes(this.context)));
  }

  importLibrary(json: string): Promise<ImportResult> {
    const desired = this.portable.decode(json);
    return this.serial(() => importNotes(this.context, desired));
  }

  maintain(): Promise<void> {
    const maintained = this.serial(() => maintainBooks(this.context));
    return maintained
      .then(() => this.followClassifications())
      .then(() => this.bibliography.request());
  }

  /** 手で書き換えた分類の番号に名前を合わせる。`paths`がなければ、すべての本ページを調べる。 */
  async followClassifications(paths?: Iterable<string>): Promise<void> {
    if (!this.accepting) return;
    const found = paths ?? (await this.entries().catch(() => [])).map(({ path }) => path);
    await followClassifications(this.context, (work) => this.serial(work), found);
  }

  stop(): Promise<unknown> {
    this.accepting = false;
    this.bibliography.stop();
    return this.tail;
  }

  /** 購入などを順に処理する。書誌の照会を求める操作は、保存した後で照会を始め、その終わりは待たない。 */
  execute(operation: Operation, signal?: AbortSignal): Promise<Result> {
    if (operation.action === "inspect") return this.run(operation, signal);
    const done = this.serial(() => this.run(operation, signal));
    if (operation.lookup)
      void done.then(({ kind }) => (kind === "saved" ? this.bibliography.request() : undefined));
    return done;
  }

  /** この端末の登録画面から保存する。購入には、この端末で作った再確認の要求IDを付ける。 */
  save(operation: Operation, clientId: string, signal?: AbortSignal): Promise<Result> {
    const purchase =
      operation.action === "purchase"
        ? { clientId, requestId: crypto.randomUUID(), issuedAt: Date.now() }
        : undefined;
    return this.execute({ ...operation, ...optionalField("purchase", purchase) }, signal);
  }

  private halted(signal: AbortSignal | undefined): boolean {
    return !this.accepting || signal?.aborted === true;
  }

  private async run(operation: Operation, signal?: AbortSignal): Promise<Result> {
    const progress: WriteProgress = { started: false };
    try {
      if (this.halted(signal) || !this.context.rules.admits(operation)) return { kind: "notSaved" };
      const hash = operation.purchase && (await inputHash(operation));
      const step = await this.prepare({ operation, signal, hash });
      if (step.kind !== "write") return step;
      return await this.commitWrite(step, progress);
    } catch (error: unknown) {
      if (progress.started) return { kind: "unknown" };
      if (this.halted(signal)) return { kind: "notSaved" };
      return readFailure(error) ?? { kind: error instanceof Refuse ? error.kind : "unavailable" };
    }
  }

  private async commitWrite(step: Write, progress: WriteProgress): Promise<Result> {
    let plan = step;
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        const path = await this.write(plan, progress);
        return await confirmedWrite(this.context, path, plan, progress.change);
      } catch (error: unknown) {
        if (!(error instanceof CatalogChanged) || progress.started) throw error;
        if (attempt !== 0) return { kind: "conflict" };
        const refreshed = await this.refreshPlan(plan, plan.commit);
        if (refreshed.kind !== "write") return refreshed;
        plan = refreshed;
      }
    }
    return { kind: "conflict" };
  }

  /** 判定を二度読み、変わっていなければ書き込む内容を決める。書き込まない場合は結果を返す。 */
  private async prepare(request: Request): Promise<Result | Write> {
    const { operation, signal, hash } = request;
    const { value: entries } = await readCatalog(this.context, signal);
    if (this.halted(signal)) return { kind: "notSaved" };
    const stamp: Stamp = {
      now: Date.now(),
      newBookId: crypto.randomUUID(),
      newEditionId: crypto.randomUUID(),
    };
    const plan = this.context.rules.plan(operation, entries, hash, stamp);
    if (plan.kind === "observed" && operation.action === "inspect") {
      const path = entries.find(({ book }) => book.id === plan.outcome.bookId)?.path;
      return { ...plan, path };
    }
    if (plan.kind !== "write") return plan;
    return this.refreshPlan(request, { ...stamp, expected: plan.revision });
  }

  /** 読み直した目録で、最初の判定と同じ計画になるときだけ書き込む内容を決める。 */
  private async refreshPlan(
    { operation, signal, hash }: Request,
    planned: Commit,
  ): Promise<Result | Write> {
    if (this.halted(signal)) return { kind: "notSaved" };
    const { value: fresh, versions } = await readCatalog(this.context, signal);
    const commit = { ...planned, now: Date.now() };
    const plan = this.context.rules.plan(operation, fresh, hash, commit);
    if (plan.kind !== "write") return plan;
    if (this.halted(signal)) return { kind: "notSaved" };
    const target = plan.newBook ? undefined : fresh.find(({ book }) => book.id === plan.bookId);
    return {
      kind: "write",
      operation,
      signal,
      hash,
      commit,
      fresh,
      versions,
      plan,
      ...optionalField("target", target),
    };
  }

  private async write(step: Write, progress: WriteProgress): Promise<string> {
    if (this.halted(step.signal)) throw new Refuse("notSaved");
    const { target, plan } = step;
    const fileName = plan.newBook && (await noteNaming(plan.newBook.title, plan.bookId));
    assertUnchanged(step.versions, this.context.files.versions(), target?.path, target?.path);
    if (plan.newBook && fileName) {
      const raw = this.context.notes.create(newBookRecord(plan.newBook, plan.pendingLookup));
      progress.change = plan.change;
      progress.started = true;
      return this.context.files.create(fileName, raw);
    }
    if (!target) throw new Refuse("conflict");
    return this.context.files.process(target.path, (raw, currentPath) =>
      this.applyUpdate(step, progress, raw, currentPath),
    );
  }

  /** 本ページの最新の内容で計画し直し、変わっていなければ購入希望・版・購入の記録を書き換える。 */
  private applyUpdate(
    step: Write,
    progress: WriteProgress,
    raw: string,
    currentPath: string,
  ): string {
    const { bookId } = step.plan;
    if (this.halted(step.signal)) throw new Refuse("notSaved");
    if (!this.context.files.canUpdate(currentPath, raw)) throw new Refuse("unavailable");
    const latest = readEntry(this.context.notes, currentPath, raw);
    if (latest?.id !== bookId) throw new Refuse("conflict");
    const updated = step.fresh.map((entry) =>
      entry.book.id === bookId ? { path: currentPath, book: latest } : entry,
    );
    const verified = this.context.rules.plan(step.operation, updated, step.hash, step.commit);
    if (verified.kind !== "write" || verified.newBook) throw new Refuse("conflict");
    assertUnchanged(step.versions, this.context.files.versions(), step.target?.path, currentPath);
    const written = this.context.notes.writeUpdate(
      raw,
      bookUpdate(verified.change, verified.pendingLookup),
    );
    progress.change = verified.change;
    progress.started = true;
    return written;
  }
}
