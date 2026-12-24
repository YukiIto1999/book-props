import type { EditionIdentifier } from "@book-props/vault-contract";
import type { Catalog, Product } from "../catalog/catalog.ts";
import { optionalField } from "../shared/optional-field.ts";

export type ProductInput = "title" | "authors" | "isbns" | "label" | "publisher";
type DraftValues = Record<ProductInput, string>;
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

export function inputValues(details: Product): DraftValues {
  return {
    title: details.title ?? "",
    authors: details.authors?.join("、") ?? "",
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

/**
 * 出版日や表紙の取得元の版を引き続き指定しているかの判定
 * @param source - 選択した書誌
 * @param entered - 現在の入力
 * @param catalog - ISBNの正規化に使う蔵書
 * @returns 正規化したISBNが一致するかISBNのない取得元の書名・著者・版が一致する場合に真
 */
function namesSource(source: Product, entered: Product, catalog: IsbnReader): boolean {
  const fetched = readIsbns(catalog, source.isbns);
  if (fetched.length) {
    const current = readIsbns(catalog, entered.isbns);
    return current.length > 0 && current.every((isbn) => fetched.includes(isbn));
  }
  const named = inputValues(source);
  return (
    entered.title === named.title.trim() &&
    entered.label === (named.label.trim() || undefined) &&
    entered.authors?.join("\n") === listedValues(named.authors).join("\n")
  );
}

function sameList(entered: readonly string[] | undefined, shown: readonly string[]): boolean {
  return (entered ?? []).join("\n") === shown.join("\n");
}

/**
 * 取得した書誌を、本や版を名指す入力欄で一つも直していないかの判定
 * @param source - 選択した書誌
 * @param entered - 現在の入力
 * @returns 書名・著者・ISBN・ISBN以外の識別子・版が取得したときのままの場合に真
 */
function untouched(source: Product, entered: Product): boolean {
  const shown = inputValues(source);
  const identifiers = (source.identifiers ?? []).flatMap(({ kind, value }) =>
    value.trim() ? [`${kind}:${value.trim()}`] : [],
  );
  return (
    entered.title === shown.title.trim() &&
    entered.label === (shown.label.trim() || undefined) &&
    sameList(entered.authors, listedValues(shown.authors)) &&
    sameList(entered.isbns, listedValues(shown.isbns)) &&
    sameList(
      entered.identifiers?.map(({ kind, value }) => `${kind}:${value}`),
      identifiers,
    )
  );
}

/**
 * 照合と保存で共有する現在の書誌入力
 * @param details - 出版日や表紙を含む取得済みの書誌
 * @param values - 画面に表示している入力値
 * @param identifiers - 画面に表示しているISBN以外の識別子。空の行を除いたもの
 * @param catalog - ISBNの正規化に使う蔵書
 * @returns 取得元の版を引き続き指定している場合だけ表示していない項目を含む書誌。同じ本の別の
 * 商品の番号は取得元の商品についての手掛かりなので、本や版を名指す入力を直したら引き継がない。
 * 出版者の表示は出版社の入力を直したら引き継がない
 */
export function draftProduct(
  details: Product,
  values: DraftValues,
  identifiers: readonly EditionIdentifier[],
  catalog: IsbnReader,
): Product {
  const entered = {
    title: values.title.trim(),
    authors: listedValues(values.authors),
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
  if (!namesSource(details, entered, catalog)) return entered;
  const shown = {
    ...hidden,
    ...optionalField("issuers", entered.publisher === details.publisher ? issuers : undefined),
  };
  if (!untouched(details, entered)) return { ...shown, ...entered };
  return {
    ...shown,
    ...entered,
    ...optionalField("volume", volume),
    ...optionalField("partTitle", partTitle),
    ...optionalField("workReferences", workReferences),
    ...optionalField("workIsbns", workIsbns),
  };
}
