import type { YAMLMap } from "yaml";
import type { BibliographyRevision } from "../../core/catalog-core.ts";
import type { BookRecord } from "./book-record.ts";
import { classificationEdits, type SectionRule } from "./classification.ts";
import {
  dropPair,
  fieldEdits,
  storeAlternate,
  type Edit,
  type Frontmatter,
  type Plain,
} from "./edit.ts";
import type { ParsedNote } from "./parse.ts";
import { map } from "./values.ts";

/** 値があれば書き、空なら項目ごと取り除く編集。もともとない項目を取り除く編集は作らない。 */
function setOrDrop(
  header: Frontmatter,
  node: YAMLMap,
  name: string,
  value: Plain | undefined,
): Edit[] {
  if (value === undefined) return [];
  if (value !== null) return fieldEdits(header, node, { [name]: value });
  return node.has(name) ? [dropPair(header, node, name)] : [];
}

function rolesValue(revision: BibliographyRevision): Plain | undefined {
  const roles = revision.authorRoles;
  if (!roles) return undefined;
  return roles.length ? Object.fromEntries(roles.map(({ name, role }) => [name, role])) : null;
}

/**
 * 書名・著者・著者の役割・版の書誌とISBNごとの別の表記・照会待ちの記録と、番号のない本の分類の番号を
 * 書き換える編集。別の表記は渡された一覧に置き換え、空なら項目ごと取り除く。他の項目と本文は変えない。
 */
export function revisionEdits(
  note: ParsedNote,
  revision: BibliographyRevision,
  rules: SectionRule,
): Edit[] {
  const { header, root, managed, editions, book } = note;
  const edits = fieldEdits(header, root, {
    "book-title": revision.title,
    "book-volume": revision.volume,
    "book-part-title": revision.partTitle,
    "book-authors": revision.authors,
  });
  edits.push(...setOrDrop(header, managed, "author-roles", rolesValue(revision)));
  if (revision.endsLookups && managed.has("pending-lookup"))
    edits.push(dropPair(header, managed, "pending-lookup"));
  if (revision.classification !== undefined && book.classification === undefined)
    edits.push(...classificationEdits(note, rules, revision.classification));
  for (const text of revision.editions) {
    const index = book.editions.findIndex(({ id }) => id === text.id);
    const node = map(editions.items[index], "版");
    edits.push(
      ...fieldEdits(header, node, {
        publisher: text.publisher,
        issuers: text.issuers,
        "published-month": text.publishedMonth,
        label: text.label,
        predecessors: text.predecessors?.map(({ isbn, previous }) => ({ isbn, previous })),
      }),
    );
    const series = text.series?.map(({ isbn, name }) => ({ isbn, name }));
    edits.push(...setOrDrop(header, node, "series", series && (series.length ? series : null)));
    const alternates = text.alternates?.map(storeAlternate);
    edits.push(
      ...setOrDrop(header, node, "alternates", alternates?.length === 0 ? null : alternates),
    );
  }
  return edits;
}

/** 書き換えた後の本が、書き換えの内容どおりか。 */
export function confirmsRevision(saved: BookRecord, revision: BibliographyRevision): boolean {
  const same = (left: unknown, right: unknown) => JSON.stringify(left) === JSON.stringify(right);
  const roles = (saved.authorRoles ?? []).map(({ name, role }) => ({ name, role }));
  const editionsSaved = revision.editions.every((text) => {
    const edition = saved.editions.find(({ id }) => id === text.id);
    return (
      edition !== undefined &&
      (text.publisher === undefined || edition.publisher === text.publisher) &&
      (text.issuers === undefined || same(edition.issuers ?? [], text.issuers)) &&
      (text.publishedMonth === undefined || edition.publishedMonth === text.publishedMonth) &&
      (text.label === undefined || edition.label === text.label) &&
      (text.series === undefined || same(edition.series ?? [], text.series)) &&
      (text.predecessors === undefined || same(edition.predecessors, text.predecessors)) &&
      (text.alternates === undefined ||
        same((edition.alternates ?? []).map(storeAlternate), text.alternates.map(storeAlternate)))
    );
  });
  return (
    editionsSaved &&
    (revision.title === undefined || saved.title === revision.title) &&
    (revision.volume === undefined || saved.volume === revision.volume) &&
    (revision.partTitle === undefined || saved.partTitle === revision.partTitle) &&
    (revision.authors === undefined || same(saved.authors, revision.authors)) &&
    (revision.authorRoles === undefined || same(roles, revision.authorRoles)) &&
    (!revision.endsLookups || saved.pendingLookup === undefined) &&
    (revision.classification === undefined || saved.classification !== undefined)
  );
}
