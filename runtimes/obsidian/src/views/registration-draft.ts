import type { EditionIdentifier } from "@book-props/vault-contract";
import type { Catalog, Product } from "../catalog/catalog.ts";
import { optionalField } from "../shared/optional-field.ts";

export type ProductInput = "title" | "authors" | "isbns" | "label" | "publisher";
type DraftValues = Record<ProductInput, string>;
type AuthorReader = Pick<Catalog, "authorEntries">;
type IsbnReader = Pick<Catalog, "normalizeIsbns">;

export const inputLabels: Record<ProductInput, string> = {
  title: "書名",
  authors: "著者",
  isbns: "ISBN",
  label: "版",
  publisher: "出版社",
};
export const productInputs: readonly ProductInput[] = [
  "title",
  "authors",
  "isbns",
  "label",
  "publisher",
];

/**
 * 取得した書誌を入力欄に出す値
 * @param details - 拡張か書誌検索から受け取った書誌
 * @param catalog - 著者を読む蔵書
 * @returns 著者は一人ずつに分け、保存する役割を添える。並べて書いた名前のまま出すと、欄を直した
 * ときに、最後の名前に付いた役割がほかの人から落ちる
 */
export function inputValues(details: Product, catalog: AuthorReader): DraftValues {
  return {
    title: details.title ?? "",
    authors: catalog.authorEntries(details.authors ?? []).join("、"),
    isbns: details.isbns?.join("、") ?? "",
    label: details.label ?? "",
    publisher: details.publisher ?? "",
  };
}

function listedValues(text: string): string[] {
  return text
    .split(/[、,]/)
    .map((value) => value.trim())
    .filter(Boolean);
}

function readIsbns(catalog: IsbnReader, isbns: readonly string[] | undefined): string[] {
  const normalized = catalog.normalizeIsbns(isbns ?? []);
  return normalized.kind === "invalid" ? [] : normalized.values;
}

function sameList(entered: readonly string[] | undefined, shown: readonly string[]): boolean {
  return (entered ?? []).join("\n") === shown.join("\n");
}

/** 著者欄の項目。直していない欄は取得した項目のままとし、「Martin, Robert C.」のような名前を分けない。 */
function enteredAuthors(source: Product, shown: DraftValues, values: DraftValues): string[] {
  return values.authors.trim() === shown.authors.trim()
    ? [...(source.authors ?? [])]
    : listedValues(values.authors);
}

// 出版日と表紙は取得元の版に、別商品の番号と巻次・部編名は取得したままの書誌に属する。
function retainedSource(
  source: Product,
  shown: DraftValues,
  entered: Product,
  catalog: IsbnReader,
): "none" | "edition" | "all" {
  const sameHeading =
    entered.title === shown.title.trim() &&
    entered.label === (shown.label.trim() || undefined) &&
    sameList(entered.authors, source.authors ?? []);
  const fetched = readIsbns(catalog, source.isbns);
  if (fetched.length) {
    const current = readIsbns(catalog, entered.isbns);
    if (!current.length || !current.every((isbn) => fetched.includes(isbn))) return "none";
  } else if (!sameHeading) return "none";

  const identifiers = (source.identifiers ?? []).flatMap(({ kind, value }) =>
    value.trim() ? [`${kind}:${value.trim()}`] : [],
  );
  return sameHeading &&
    sameList(entered.isbns, listedValues(shown.isbns)) &&
    sameList(
      entered.identifiers?.map(({ kind, value }) => `${kind}:${value}`),
      identifiers,
    )
    ? "all"
    : "edition";
}

/**
 * 照合と保存で共有する現在の書誌入力
 * @param details - 出版日や表紙を含む取得済みの書誌
 * @param values - 画面に表示している入力値
 * @param identifiers - 画面に表示しているISBN以外の識別子。空の行を除いたもの
 * @param catalog - 著者とISBNを読む蔵書
 * @returns 取得元の版を引き続き指定している場合だけ表示していない項目を含む書誌。同じ本の別の
 * 商品の番号は取得元の商品についての手掛かりなので、本や版を名指す入力を直したら引き継がない。
 * 出版者の表示は出版社の入力を直したら引き継がない
 */
export function draftProduct(
  details: Product,
  values: DraftValues,
  identifiers: readonly EditionIdentifier[],
  catalog: AuthorReader & IsbnReader,
): Product {
  const original = inputValues(details, catalog);
  const entered = {
    title: values.title.trim(),
    authors: enteredAuthors(details, original, values),
    isbns: listedValues(values.isbns),
    ...optionalField("identifiers", identifiers.length ? [...identifiers] : undefined),
    ...optionalField("label", values.label.trim() || undefined),
    ...optionalField("publisher", values.publisher.trim() || undefined),
  };
  // 画面の入力欄にある項目は、空欄でも取得した書誌の値を引き継がない。
  const {
    identifiers: _identifiers,
    label: _label,
    publisher: _publisher,
    volume,
    partTitle,
    workReferences,
    workIsbns,
    issuers,
    ...hidden
  } = details;
  const retained = retainedSource(details, original, entered, catalog);
  if (retained === "none") return entered;
  const shown = {
    ...hidden,
    ...optionalField("issuers", entered.publisher === details.publisher ? issuers : undefined),
  };
  if (retained === "edition") return { ...shown, ...entered };
  return {
    ...shown,
    ...entered,
    ...optionalField("volume", volume),
    ...optionalField("partTitle", partTitle),
    ...optionalField("workReferences", workReferences),
    ...optionalField("workIsbns", workIsbns),
  };
}
