import type { EditionIdentifier } from "@book-props/vault-contract";
import type { Catalog } from "../catalog/catalog.ts";

export type IdentifierKind = EditionIdentifier["kind"];
type IdentifierReader = Pick<Catalog, "validIdentifiers">;

/** 画面で扱う、ISBN以外に版へ付ける番号の総称。 */
export const identifiersLabel = "ISBN以外の識別子";

const identifierLabels: Readonly<Record<IdentifierKind, string>> = {
  ean: "JAN",
  amazonAsin: "ASIN",
  magazine: "雑誌コード",
  legacyBook: "旧書籍コード",
};
/** 種類を選ぶ選択肢。JANは国際的にはEANと呼ぶため、どちらの呼び方でも分かるようにする。 */
export const identifierChoices: Readonly<Record<IdentifierKind, string>> = {
  ...identifierLabels,
  ean: "JAN / EAN",
};

/** 種類ごとの書式。入力を受け付けなかったときに、直し方として示す。 */
const identifierHints: Readonly<Record<IdentifierKind, string>> = {
  ean: "JAN / EANは8桁か13桁の数字で、末尾の確認数字が合うものを入力してください。2で始まる店内用のコードと、191・192で始まる13桁のコードは版の番号ではないため使えません",
  amazonAsin: "ASINは英大文字と数字の10文字で入力してください",
  magazine: "雑誌コードは5桁か、号を含む7桁の数字で入力してください",
  legacyBook: "旧書籍コードは0395-110300-3524のように、4桁-4〜6桁-4桁で入力してください",
};

/** 受け付けなかった識別子の直し方と、その値。 */
export function identifierHint(kind: IdentifierKind, input: string): string {
  return `${identifierHints[kind]}: ${input}`;
}

export function identifierText({ kind, value }: EditionIdentifier): string {
  return `${identifierLabels[kind]} ${value}`;
}

export function identifiersText(identifiers: readonly EditionIdentifier[] | undefined): string {
  return (identifiers ?? []).map(identifierText).join("、");
}

/** 入力欄の一行。値を空にした行は保存しない。 */
export type IdentifierDraft = { kind: IdentifierKind; value: string };

/** 値の前後の空白を除き、空の行を除いた識別子。 */
export function enteredIdentifiers(rows: readonly IdentifierDraft[]): EditionIdentifier[] {
  return rows.flatMap(({ kind, value }) => {
    const entered = value.trim();
    return entered ? [{ kind, value: entered }] : [];
  });
}

/**
 * 保存できない識別子の直し方。形式の判定はcoreが持ち、ここでは受け付けない値を一つ選んで示す。
 * @returns 保存できるなら`undefined`
 */
export function identifierProblem(
  catalog: IdentifierReader,
  identifiers: readonly EditionIdentifier[],
): string | undefined {
  if (catalog.validIdentifiers(identifiers)) return undefined;
  const rejected = identifiers.find((identifier) => !catalog.validIdentifiers([identifier]));
  if (rejected) return identifierHint(rejected.kind, rejected.value);
  return `同じ${identifiersLabel}は一度だけ入力してください。`;
}
