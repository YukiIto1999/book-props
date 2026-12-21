import type { BookRecord } from "../adapters/note-format/book-record.ts";
import type { BibliographyRevision, LookupAnswer } from "../core/catalog-core.ts";
import { optionalField } from "../shared/optional-field.ts";
import type { BookContext, Serial } from "./book-change.ts";
import type { StoredBook } from "./catalog.ts";
import { filterAnswers, filterCitations, guardRevisions, missingPredecessor } from "./citations.ts";
import type { BibliographyLookup } from "./ports.ts";
import { assertUnchanged, CatalogChanged, Refuse } from "./purchase.ts";
import { readCatalog, readEntry } from "./read.ts";

/** 表記をそろえる案の一冊分。`raw`は案を作ったときの本ページの全文。 */
export type Proposal = StoredBook & Readonly<{ raw: string; revision: BibliographyRevision }>;

/** 本ページに残す書名と、巻次・部編名が合わなかった図書館の書名。 */
export type TitleConflict = Readonly<{ path: string; title: string; incoming: string }>;

/** 問い合わせ先は別々に選ぶ。指定しない限り、Vaultの外には問い合わせない。 */
type ReviewSources = Readonly<{ library?: boolean; predecessors?: boolean; path?: string }>;
export type Proposals = Readonly<{
  proposals: Proposal[];
  titleConflicts: TitleConflict[];
  failedLookups: number;
  failedPredecessors: number;
  conflictingPredecessors: string[];
}>;

export type RevisionResult = Readonly<{ applied: number; changed: number; failed: number }>;

function changes(revision: BibliographyRevision): boolean {
  return (
    revision.title !== undefined ||
    revision.volume !== undefined ||
    revision.partTitle !== undefined ||
    revision.authors !== undefined ||
    revision.classification !== undefined ||
    revision.editions.length > 0 ||
    revision.endsLookups === true
  );
}

/**
 * 日本十進分類法の番号と要目・細目の名前が合わない本ページの名前を、番号に合わせる。番号を手で書き換えた
 * 本のためにある。合っている本ページは書き換えず、書き換えられない本ページは次の機会に回す。
 */
export async function followClassifications(
  context: BookContext,
  paths: Iterable<string>,
): Promise<void> {
  const { files, notes } = context;
  for (const path of paths) {
    if (!context.active()) break;
    try {
      const raw = await files.read(path);
      if (!notes.readScoped(raw) || notes.followClassification(raw) === raw) continue;
      await files.process(path, (latest, currentPath) => {
        const current = notes.readScoped(latest);
        if (
          !context.active() ||
          !files.canUpdate(currentPath, latest) ||
          !current ||
          current.pendingMove
        )
          throw new Refuse("unavailable");
        return notes.followClassification(latest);
      });
    } catch {
      continue;
    }
  }
}

/**
 * 登録を先に済ませ、照会を待つ本の書誌を一件ずつ補う。図書館への問い合わせが失敗したら
 * その回はそこでやめて次の機会に回す。任意の旧版照会だけの失敗では登録を照会待ちに戻さない。
 * 書き換える内容は、本ページの最新の内容でcoreが決め直す。表記をそろえる案と、手で書き換えた
 * 分類の番号に要目の名前を合わせることも受け持つ。
 */
export class LibraryLookups {
  private running: Promise<void> | undefined;
  private again = false;
  private readonly stopped = new AbortController();
  private automatic: AbortController | undefined;
  private readonly context: BookContext;
  private readonly lookup: BibliographyLookup;
  private readonly serial: Serial;
  private readonly onTitleConflict: ((conflict: TitleConflict) => void) | undefined;

  constructor(
    context: BookContext,
    lookup: BibliographyLookup,
    serial: Serial,
    onTitleConflict?: (conflict: TitleConflict) => void,
  ) {
    this.context = context;
    this.lookup = lookup;
    this.serial = serial;
    this.onTitleConflict = onTitleConflict;
  }

  /** 照会を待つ本を探して書き換える。実行中なら、終わった後にもう一度探す。 */
  request(): Promise<void> {
    if (this.running) {
      this.again = true;
      return this.running;
    }
    this.running = this.drain().finally(() => {
      this.running = undefined;
    });
    return this.running;
  }

  /** 登録後の照会の許可を取り消したら、送信待ちの分も取り消す。 */
  setAutomaticPredecessors(enabled: boolean): void {
    if (enabled) this.automatic ??= new AbortController();
    else {
      this.automatic?.abort();
      this.automatic = undefined;
    }
  }

  stop(): void {
    this.stopped.abort();
    this.setAutomaticPredecessors(false);
  }

  /** 本ごとに表記をそろえる案を作る。書誌の問い合わせは時間がかかるので、目録の操作を止めない。 */
  propose(
    sources: ReviewSources,
    signal: AbortSignal,
    progress: (done: number, total: number) => void,
  ): Promise<Proposals> {
    return proposeRevisions(this.context, this.lookup, {
      ...sources,
      signal: AbortSignal.any([signal, this.stopped.signal]),
      progress,
    });
  }

  /** 選んだ案を、案を作った後に変わっていない本ページにだけ書く。 */
  apply(chosen: readonly Proposal[]): Promise<RevisionResult> {
    return this.serial(() => applyRevisions(this.context, chosen));
  }

  /** 変わった本ページの分類の名前を、日本十進分類法の番号に合わせる。目録の操作と順に行う。 */
  followClassification(path: string): Promise<void> {
    return this.serial(() => followClassifications(this.context, [path]));
  }

  private async drain(): Promise<void> {
    do {
      this.again = false;
      try {
        await this.pass();
      } catch {
        return;
      }
    } while (this.again && this.context.active());
  }

  private async pass(): Promise<void> {
    const { files, notes, rules } = this.context;
    const { value: entries, versions } = await this.serial(() => readCatalog(this.context));
    for (const entry of entries) {
      if (!this.context.active()) return;
      if (entry.book.pendingLookup === undefined || entry.book.pendingMove) continue;
      const { path } = entry;
      const latest = async () => {
        const version = files.versions().get(path);
        if (version === undefined) return undefined;
        return version === versions.get(path)
          ? entry.book
          : notes.readScoped(await files.read(path));
      };
      const current = await latest();
      if (current?.id !== entry.book.id || current.pendingMove) continue;
      const plan = rules.enrichment(current, []);
      const isbns = plan.kind === "lookup" ? plan.isbns : [];
      const answers: LookupAnswer[] = [];
      for (const isbn of isbns) {
        const record = await this.lookup.record(isbn, this.stopped.signal);
        const automatic = this.automatic;
        // 図書館の応答待ちに移動・編集した版のISBNを次の問い合わせ先へ送らない。
        const previousIsbn =
          automatic && missingPredecessor(await latest(), isbn, current)
            ? await this.lookup.previousIsbn(isbn, automatic.signal).catch(() => undefined)
            : undefined;
        answers.push({
          isbn,
          ...optionalField("record", record),
          ...optionalField("previousIsbn", previousIsbn),
        });
      }
      await this.serial(() => this.write({ path: entry.path, book: current }, answers)).catch(
        () => undefined,
      );
    }
  }

  private async write({ path, book }: StoredBook, answers: LookupAnswer[]): Promise<void> {
    const { files, notes, rules } = this.context;
    const check = await filterAnswers(this.context, book.id, answers);
    let conflict: TitleConflict | undefined;
    await files.process(path, (raw, currentPath) => {
      if (!this.context.active() || !files.canUpdate(currentPath, raw))
        throw new Refuse("unavailable");
      const latest = notes.readScoped(raw);
      if (
        latest?.id !== book.id ||
        latest.pendingMove ||
        latest.pendingLookup !== book.pendingLookup
      )
        throw new Refuse("conflict");
      if (check) assertUnchanged(check.versions, files.versions(), path, currentPath);
      const plan = rules.enrichment(latest, answers);
      if (plan.kind !== "write") throw new Refuse("conflict");
      const incoming = plan.revision.titleConflict;
      if (incoming !== undefined) conflict = { path: currentPath, title: latest.title, incoming };
      return notes.reviseBibliography(raw, plan.revision);
    });
    if (conflict && this.context.active()) this.onTitleConflict?.(conflict);
  }
}

/** 片方の照会が失敗しても、もう一方の書誌を使って案を作る。中止ならどちらも打ち切る。 */
async function reviewAnswers(
  book: BookRecord,
  lookup: BibliographyLookup,
  { library, predecessors, signal }: ReviewSources & { signal: AbortSignal },
  failures: { failedLookups: number; failedPredecessors: number },
): Promise<LookupAnswer[]> {
  if (!library && !predecessors) return [];
  const answers: LookupAnswer[] = [];
  const isbns = new Set(book.editions.flatMap((edition) => edition.isbns));
  for (const isbn of isbns) {
    signal.throwIfAborted();
    const record = library
      ? await lookup.record(isbn, signal).catch(() => {
          signal.throwIfAborted();
          failures.failedLookups++;
          return undefined;
        })
      : undefined;
    const previousIsbn =
      predecessors && missingPredecessor(book, isbn)
        ? await lookup.previousIsbn(isbn, signal).catch(() => {
            signal.throwIfAborted();
            failures.failedPredecessors++;
            return undefined;
          })
        : undefined;
    answers.push({
      isbn,
      ...optionalField("record", record),
      ...optionalField("previousIsbn", previousIsbn),
    });
  }
  return answers;
}

/**
 * 本ごとに表記をそろえる案を作る。選んだ書誌をISBNごとに問い合わせる。読めない本ページは飛ばす。
 */
async function proposeRevisions(
  context: BookContext,
  lookup: BibliographyLookup,
  options: ReviewSources &
    Readonly<{
      signal: AbortSignal;
      progress: (done: number, total: number) => void;
    }>,
): Promise<Proposals> {
  const { files, notes, rules } = context;
  const { signal, progress } = options;
  const versions = files.versions();
  const paths = options.path === undefined ? [...versions.keys()].sort() : [options.path];
  if (options.path !== undefined && !versions.has(options.path)) throw new Refuse("unavailable");
  const proposals: Proposal[] = [];
  const titleConflicts: TitleConflict[] = [];
  const failures = { failedLookups: 0, failedPredecessors: 0 };
  for (const [index, path] of paths.entries()) {
    signal.throwIfAborted();
    const raw = await files.read(path);
    let book: BookRecord | undefined;
    try {
      book = readEntry(notes, path, raw);
    } catch {
      book = undefined;
    }
    if (book) {
      const answers = await reviewAnswers(book, lookup, options, failures);
      const revision = rules.review(book, answers);
      if (revision.titleConflict !== undefined)
        titleConflicts.push({ path, title: book.title, incoming: revision.titleConflict });
      if (changes(revision)) proposals.push({ path, raw, book, revision });
    } else if (options.path !== undefined) throw new Refuse("unavailable");
    progress(index + 1, paths.length);
  }
  signal.throwIfAborted();
  const conflictingPredecessors = await filterCitations(context, proposals);
  return {
    proposals: proposals.filter(({ revision }) => changes(revision)),
    titleConflicts,
    conflictingPredecessors,
    ...failures,
  };
}

/**
 * 選んだ案を本ページに書く。案を作った後に変わった本ページと、利用者が編集中の本ページは書かない。
 * 名前は変えない。
 */
async function applyRevisions(
  context: BookContext,
  chosen: readonly Proposal[],
): Promise<RevisionResult> {
  const { files, notes } = context;
  let applied = 0;
  let changed = 0;
  let failed = 0;
  const guard = await guardRevisions(context, chosen);
  for (const proposal of chosen) {
    const { path, raw, book, revision } = proposal;
    try {
      let written = raw;
      const saved = await files.process(path, (latest, currentPath) => {
        if (!context.active() || !files.canUpdate(currentPath, latest))
          throw new Refuse("unavailable");
        if (latest !== raw || notes.readScoped(latest)?.id !== book.id)
          throw new Refuse("conflict");
        guard?.before(proposal);
        written = notes.reviseBibliography(latest, revision);
        return written;
      });
      if (guard) await guard.after(saved, written);
      applied++;
    } catch (error: unknown) {
      if (error instanceof CatalogChanged || (error instanceof Refuse && error.kind === "conflict"))
        changed++;
      else failed++;
    }
  }
  return { applied, changed, failed };
}
