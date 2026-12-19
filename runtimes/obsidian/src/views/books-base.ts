import { readingLabels } from "./shelf-fields.ts";

/** 書籍フォルダの本ページを、Obsidian標準のBasesで一覧するファイル。Vaultの直下に置く。 */
export const booksBasePath = "本の一覧.base";

/** 一覧のファイルを置くVaultの操作。同名のファイルがあるかを確かめ、なければ作る。 */
export type BooksBaseVault = Readonly<{
  exists(path: string): boolean;
  create(path: string, text: string): Promise<unknown>;
}>;

/** 一覧のファイルを作ったか、すでにあったか。 */
export type BooksBasePlacement = "created" | "existing";

const editions = 'note["book-props"].editions';
// Basesの`!`は値のない項目に対して真を返さないので、`isTruthy()`で真偽にしてから否定する。
const current = '!value["archived-at"].isTruthy()';
const withCover = `${editions}.filter(value.cover && ${current})`;
const publishers = `${editions}.filter(value.publisher && ${current}).map(value.publisher).unique()`;
const readingStatus = 'note["book-reading-status"]';
const section = 'note["book-ndc-section"]';

// 入れ子のfilterはvalueとindexを置き換えるので、現在の版の前後に同じ表記がないかを調べる。
const active = `${editions}.filter(${current})`;
const labels = "formula.edition_labels";
const label = `${labels}[index]`;
const uniqueLabel = `${label} != "" && !${labels}.slice(0, index).contains(${label}) && !${labels}.slice(index + 1).contains(${label})`;
const fallback = 'if(value.isbns.length > 0, value.isbns[0], "版 " + (index + 1).toString())';

/** 現役の版全体で決めた名前と通し番号を、所持と購入希望の両方に使う。 */
function editionNames(state: "owned" | "wanted"): string {
  return `${active}.map(if(value.${state}, formula.edition_names[index], "")).filter(value != "").join("、")`;
}

/** 読書状態の値を本棚と同じ表示名に変える。未設定や知らない値は「未設定」にする。 */
const readingFormula = Object.entries(readingLabels).reduceRight(
  (otherwise, [value, label]) =>
    `if(${readingStatus} == ${JSON.stringify(value)}, ${JSON.stringify(label)}, ${otherwise})`,
  '"未設定"',
);

/** 本ページの要目や細目の名前。分類の番号のない本は「分類なし」にまとめる。 */
const named = (property: string): string => `if(${property}, ${property}, "分類なし")`;

/**
 * 要目の名前の先頭の数字を、類の名前にする。要目の名前は番号の3桁から始まるので、番号そのものより
 * 確かに類を表す。
 * @param classes - 0から9の順の類の名前(`0 総記`など)
 */
function classFormula(classes: readonly string[]): string {
  const named = classes.reduceRight(
    (otherwise, name) =>
      `if(${section}.startsWith(${JSON.stringify(name.slice(0, 1))}), ${JSON.stringify(name)}, ${otherwise})`,
    '"分類なし"',
  );
  return `if(${section}, ${named}, "分類なし")`;
}

/** YAMLの単一引用符の文字列にする。式の先頭の`!`や`"`をYAMLの記号として読ませない。 */
const quoted = (expression: string): string => `'${expression.replaceAll("'", "''")}'`;

/** 表の分類の列と並べ順。分類の列はまとめ方より細かいものにして、同じ組の中の違いを見せる。 */
type Columns = Readonly<{ classification?: string; byNumber?: boolean }>;

/**
 * 表の列と並べ順。`classification`は分類の列(なければ置かない)。`byNumber`なら分類の番号の列を
 * 加え、番号の順(同じなら書名の順)に並べる。図書館の棚と同じ順になる。
 */
function table({ classification, byNumber = false }: Columns): string {
  const columns = [classification, byNumber ? "book-ndc" : undefined].flatMap((column) =>
    column === undefined ? [] : [`\n      - ${column}`],
  );
  const sort = [...(byNumber ? ["book-ndc"] : []), "book-title"]
    .map((property) => `      - property: ${property}\n        direction: ASC`)
    .join("\n");
  return `    order:
      - formula.title
      - book-authors
      - formula.publishers${columns.join("")}
      - formula.reading
      - book-finished-on
      - formula.owned
      - formula.wanted
      - tags
    sort:
${sort}
    columnSize:
      formula.title: 320
      note.book-authors: 240
      formula.publishers: 180
      formula.ndc_section: 200
      formula.ndc_subsection: 240
      formula.owned: 280
      formula.wanted: 280`;
}

const bySection: Columns = { classification: "formula.ndc_section" };

/** 一覧の表示。書籍フォルダに依らないので、本文の末尾にそのまま置く。 */
const views = `views:
  - type: cards
    name: 表紙
    order:
      - formula.title
      - book-authors
      - formula.publishers
    sort:
      - property: book-title
        direction: ASC
    cardSize: 160
    image: formula.cover
    imageFit: contain
    imageAspectRatio: 1.45
  - type: table
    name: すべての本
${table(bySection)}
  - type: table
    name: 分類別
    groupBy:
      property: formula.ndc_section
      direction: ASC
${table({ classification: "formula.ndc_subsection", byNumber: true })}
  - type: table
    name: 細目別
    groupBy:
      property: formula.ndc_subsection
      direction: ASC
${table({ byNumber: true })}
  - type: table
    name: 類別
    groupBy:
      property: formula.ndc_class
      direction: ASC
${table({ ...bySection, byNumber: true })}
  - type: table
    name: 出版社別
    groupBy:
      property: formula.publishers
      direction: ASC
${table(bySection)}
  - type: table
    name: 著者別
    groupBy:
      property: formula.first_author
      direction: ASC
${table(bySection)}
  - type: table
    name: 欲しい本
    filters:
      and:
        - formula.wanted.isTruthy()
${table(bySection)}
  - type: table
    name: 読書状態別
    groupBy:
      property: formula.reading
      direction: ASC
${table(bySection)}
  - type: table
    name: 同じ著者の本
    filters:
      and:
        - this["book-authors"].filter(note["book-authors"].contains(value)).length > 0
${table(bySection)}
`;

/**
 * 書籍フォルダの本ページの一覧を定義する`.base`の本文。
 * 項目のキーは本ページの書式が書くものだけを使い、アーカイブした本と版は数えない。
 * Basesはリストの項目でまとめると組み合わせごとの組にするため、著者は筆頭著者で、出版社は版の出版社をつないだ名前でまとめる。
 * 分類は、本ページの要目の名前(`007 情報科学`)でまとめ、細目は細目の名前(`007.6 情報科学--データ処理．情報処理`)で、
 * 類は要目の名前の先頭の数字から名前にしてまとめる。どれも番号の順に並ぶ。要目でまとめた表には細目の列を置く。
 * 「同じ著者の本」は、本ページに埋め込むか右サイドバーで開くと、そのページの本と著者が重なる本を並べる。
 * @param classes - 日本十進分類法の0から9の順の類の名前(`0 総記`など)
 */
export function booksBase(folder: string, classes: readonly string[]): string {
  return `filters:
  and:
    - ${quoted(`file.inFolder(${JSON.stringify(folder)})`)}
    - file.ext == "md"
    - file.hasProperty("book-props")
    - ${quoted('!note["book-props"]["archived-at"].isTruthy()')}
formulas:
  title: file.asLink(note["book-title"])
  cover: if(${withCover}.length > 0, ${withCover}[0].cover, "#c8c2b4")
  publishers: if(${publishers}.length > 0, ${publishers}.join("・"), "出版社なし")
  first_author: if(note["book-authors"], note["book-authors"][0], "著者なし")
  edition_labels: ${active}.map(if(value.label, value.label.trim(), ""))
  edition_names: ${active}.map(if(${uniqueLabel}, ${label}, ${fallback}))
  owned: ${editionNames("owned")}
  wanted: ${quoted(`[${editionNames("wanted")}, if(note["book-wanted"], "版未指定", "")].filter(value != "").join("、")`)}
  reading: ${readingFormula}
  ndc_section: ${quoted(named(section))}
  ndc_subsection: ${quoted(named('note["book-ndc-subsection"]'))}
  ndc_class: ${quoted(classFormula(classes))}
properties:
  formula.title:
    displayName: 書名
  note.book-authors:
    displayName: 著者
  formula.publishers:
    displayName: 出版社
  formula.first_author:
    displayName: 筆頭著者
  formula.ndc_section:
    displayName: 分類
  formula.ndc_subsection:
    displayName: 細目
  formula.ndc_class:
    displayName: 類
  note.book-ndc:
    displayName: 分類番号
  formula.reading:
    displayName: 読書状態
  note.book-finished-on:
    displayName: 読了日
  formula.owned:
    displayName: 所持
  formula.wanted:
    displayName: 欲しい
  note.tags:
    displayName: タグ
${views}`;
}

/** 一覧のファイルがなければ作る。すでにあれば、利用者が手を入れたかもしれないので書き換えない。 */
export async function placeBooksBase(
  vault: BooksBaseVault,
  folder: string,
  classes: readonly string[],
): Promise<BooksBasePlacement> {
  if (vault.exists(booksBasePath)) return "existing";
  await vault.create(booksBasePath, booksBase(folder, classes));
  return "created";
}
