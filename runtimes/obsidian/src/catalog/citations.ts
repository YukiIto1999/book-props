import type { BookRecord } from "../adapters/note-format/book-record.ts";
import type { BibliographyRevision, Citation, LookupAnswer } from "../core/catalog-core.ts";
import type { BookContext } from "./book-change.ts";
import { assertUnchanged, hasPendingMove, Refuse } from "./purchase.ts";
import { readCatalog } from "./read.ts";

type Revision = Readonly<{ book: BookRecord; revision: BibliographyRevision }>;

/** 既存の参照を残したまま、新たに加える旧版のISBNだけを取り出す。 */
function additions({ book, revision }: Revision): Citation[] {
  const citations: Citation[] = [];
  for (const text of revision.editions) {
    if (!text.predecessors) continue;
    const stored = book.editions.find(({ id }) => id === text.id)?.predecessors;
    for (const { isbn, previous } of text.predecessors) {
      if (!stored?.some((link) => link.isbn === isbn))
        citations.push({ bookId: book.id, previous });
    }
  }
  return citations;
}

/** 旧版の参照を加えるときだけ、対象外の本と同時に選ぶ案も含めて確かめる。 */
async function checkCitations(context: BookContext, citations: Citation[]) {
  if (!citations.length) return undefined;
  const { value, versions } = await readCatalog(context);
  if (hasPendingMove(value)) throw new Refuse("conflict");
  const conflicts = new Set(context.rules.conflictingPredecessors(value, citations));
  return { conflicts, versions };
}

export function missingPredecessor(
  latest: BookRecord | undefined,
  isbn: string,
  expected?: BookRecord,
): boolean {
  if (
    !latest ||
    (expected && (latest.id !== expected.id || latest.pendingLookup !== expected.pendingLookup))
  )
    return false;
  return (
    !latest.archivedAt &&
    !latest.pendingMove &&
    latest.editions.some(
      (edition) =>
        !edition.archivedAt &&
        edition.isbns.includes(isbn) &&
        !edition.predecessors?.some((link) => link.isbn === isbn),
    )
  );
}

/** 登録後の自動照会でも、別の本を指す旧版の参照だけを除く。 */
export async function filterAnswers(context: BookContext, bookId: string, answers: LookupAnswer[]) {
  const check = await checkCitations(
    context,
    answers.flatMap(({ previousIsbn }) =>
      previousIsbn ? [{ bookId, previous: previousIsbn }] : [],
    ),
  );
  if (check?.conflicts.size) {
    for (const answer of answers) {
      if (answer.previousIsbn && check.conflicts.has(answer.previousIsbn))
        delete answer.previousIsbn;
    }
  }
  return check;
}

/** 一致しない参照だけを案から外す。出版社など、同時に得た別の書誌は残す。 */
export async function filterCitations(
  context: BookContext,
  proposals: Revision[],
): Promise<string[]> {
  const check = await checkCitations(context, proposals.flatMap(additions));
  if (!check?.conflicts.size) return [];
  for (const { book, revision } of proposals) {
    revision.editions = revision.editions.filter((text) => {
      if (!text.predecessors) return true;
      const stored = book.editions.find(({ id }) => id === text.id)?.predecessors;
      text.predecessors = text.predecessors.filter(
        ({ isbn, previous }) =>
          !check.conflicts.has(previous) || stored?.some((link) => link.isbn === isbn),
      );
      if (text.predecessors.length === (stored?.length ?? 0)) delete text.predecessors;
      return Object.keys(text).length > 1;
    });
  }
  return [...check.conflicts];
}

/** 書き込む直前に目録を読み直す。承認した案の内容は変えず、競合した本は書かない。 */
export async function guardRevisions(context: BookContext, chosen: readonly Revision[]) {
  const check = await checkCitations(context, chosen.flatMap(additions));
  if (!check) return undefined;
  const { files } = context;
  const versions = new Map(check.versions);
  return {
    before(proposal: Revision) {
      if (additions(proposal).some(({ previous }) => check.conflicts.has(previous)))
        throw new Refuse("conflict");
      assertUnchanged(versions, files.versions());
    },
    async after(path: string, written: string) {
      const version = files.versions().get(path);
      if (version !== undefined && (await files.read(path)) === written)
        versions.set(path, version);
    },
  };
}
