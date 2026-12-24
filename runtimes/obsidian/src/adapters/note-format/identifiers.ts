import type { EditionIdentifier } from "@book-props/vault-contract";
import { isMap, type YAMLMap } from "yaml";
import type { CatalogCore } from "../../core/catalog-core.ts";
import { unreadable } from "./error.ts";
import { absent, seq, text } from "./values.ts";

const identifierKinds: Readonly<Record<EditionIdentifier["kind"], true>> = {
  ean: true,
  amazonAsin: true,
  magazine: true,
  legacyBook: true,
};

function isIdentifierKind(kind: string): kind is EditionIdentifier["kind"] {
  return Object.hasOwn(identifierKinds, kind);
}

/** 識別子のリストを持つ版の項目と、その表示名、値を確かめるcoreの規則、値に求める形式。 */
const identifierLists = {
  identifiers: ["版の識別子", "validIdentifiers", "種類ごとに正しい形式の値"],
  "work-references": ["同じ本の別の商品の番号", "validWorkReferences", "EANかASINの正しい形式の値"],
} as const;

/**
 * 版のISBN以外の識別子(`identifiers`)か、同じ本の別の商品の番号(`work-references`)。どちらも
 * 種類と値の組のリストで、値の形式と重複はcoreの規則で確かめる。同じ本の別の商品の番号は、一つの版を
 * 名指すEANかASINに限る。項目がない、空、または空のリストなら`undefined`。
 */
export function readIdentifiers(
  edition: YAMLMap,
  rules: Pick<CatalogCore, "validIdentifiers" | "validWorkReferences">,
  field: keyof typeof identifierLists = "identifiers",
): EditionIdentifier[] | undefined {
  const node = edition.get(field, true);
  if (absent(node)) return undefined;
  const [label, rule, form] = identifierLists[field];
  const identifiers = seq(node, label).items.map((item) => {
    if (!isMap(item)) return unreadable(`${label} はYAMLのマップではありません。`);
    const kind = text(item.get("kind", true), "識別子の種類");
    const value = text(item.get("value", true), "識別子の値");
    return isIdentifierKind(kind)
      ? { kind, value }
      : unreadable(`識別子の種類 ${kind} は使えません。`);
  });
  if (!identifiers.length) return undefined;
  if (!rules[rule](identifiers)) {
    return unreadable(`${label}は、${form}を、重複しないように指定してください。`);
  }
  return identifiers;
}
