import type { EditionRecord } from "../adapters/note-format/book-record.ts";
import type { Edition } from "../core/catalog-core.ts";
import { optionalField } from "../shared/optional-field.ts";

/** 本ページの版を、照合に使う表記と版の詳細に分けてcoreへ渡す。 */
export function catalogEdition({
  id,
  owned,
  wanted,
  isbns,
  identifiers,
  workReferences,
  label,
  archivedAt,
  series,
  predecessors,
  alternates,
  issuers,
  ...details
}: EditionRecord): Edition {
  return {
    id,
    owned,
    ...optionalField("wanted", wanted || undefined),
    isbns: [...isbns],
    ...optionalField("identifiers", identifiers && [...identifiers]),
    // 同じ本の別の商品の番号は版の`details`に混ぜず、照合の手掛かりとして別に渡す。
    ...optionalField("workReferences", workReferences && [...workReferences]),
    ...optionalField("label", label),
    ...optionalField("archivedAt", archivedAt),
    details: { ...details, ...optionalField("issuers", issuers && [...issuers]) },
    ...optionalField("predecessors", predecessors && [...predecessors]),
    ...optionalField("series", series && [...series]),
    // ISBNごとの別の表記は本の書名や著者を変えず、照合の手掛かりとして版に添えて渡す。
    ...optionalField(
      "alternates",
      alternates?.map(({ authors, authorRoles, ...alternate }) => ({
        ...alternate,
        ...optionalField("authors", authors && [...authors]),
        ...optionalField("authorRoles", authorRoles && [...authorRoles]),
      })),
    ),
  };
}

/** coreが書くと決めた版を、本ページに書く版の形に戻す。 */
export function recordEdition({ details, ...edition }: Edition): EditionRecord {
  return { ...edition, ...details };
}
