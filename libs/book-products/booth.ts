import { describesBook } from "./evidence.ts";
import { clean, httpsImage, optionalField, titleStatement, type PageReading } from "./page-text.ts";
import { entries, hasType } from "./schema-book.ts";
import { pathSearch, type Store } from "./store.ts";

// BOOTH's category numbers. The page draws the category's name later, by script.
const books: ReadonlySet<string | null> = new Set([
  "25", // 絵本
  "45", // 写真集
  "56", // 漫画・マンガ
  "57", // 4コマ漫画
  "59", // 小説・ライトノベル
  "141", // その他書籍
  "186", // 技術書
  "218", // クイズ
  "219", // 評論
  "220", // エッセイ
  "221", // 旅行
  "222", // 歴史
  "223", // 料理・グルメ
  "224", // 詩・俳句・短歌
]);
// Categories that hold books beside picture data, game rooms and boxed games.
const mixed: ReadonlySet<string | null> = new Set([
  "7", // イラスト集・CG集
  "142", // ゲーム関連商品
  "143", // テーブルゲーム
  "153", // メイキング・講座
  "204", // TRPG
  "226", // マーダーミステリー
]);

const bookTitle =
  /ルールブック|ソースブック|アートブック|リプレイ|サプリメント|シナリオ|画集|イラスト集|作品集|資料集|設定集|アンソロ|合同誌|再録|冊子|書籍|本(?![\p{Script=Han}])/u;
const otherTitle = /素材|サウンドトラック|グッズ|セッションルーム|ルームデータ/u;

/** Whether BOOTH sells a book here, by its category, its title and what its description says. */
export function boothBook(category: string | null, title: string, description: string): boolean {
  if (books.has(category)) return true;
  if (!mixed.has(category) || otherTitle.test(title)) return false;
  return (
    bookTitle.test(title) || /シナリオ(?:です|$)/mu.test(description) || describesBook(description)
  );
}

/** The work's title without a closing note of what kind of book it is, as in `（TRPGルールブック）`. */
export function boothTitle(name: string): string {
  return name.replace(
    /(?<=\S)\s*[（(【](?:TRPG\s*)?(?:(?:基本|拡張)?ルールブック|サプリメント|リプレイ|シナリオ(?:集)?|同人誌)[）)】]$/u,
    "",
  );
}

// The page titles itself `商品名 - ショップ名 - BOOTH`; either name may itself contain ` - `.
export function shopName(heading: string | undefined, name: string): string | undefined {
  const start = `${name} - `;
  const end = " - BOOTH";
  return heading?.startsWith(start) && heading.endsWith(end)
    ? clean(heading.slice(start.length, -end.length))
    : undefined;
}

function extract(doc: Document, page: URL, id: string): PageReading | undefined {
  const category = doc
    .querySelector(`[data-tracking="detail_item"][data-product-id="${id}"]`)
    ?.getAttribute("data-product-category");
  const product = [...doc.querySelectorAll('script[type="application/ld+json"]')]
    .flatMap((script) => [...entries(script.textContent)])
    .find((entry) => hasType(entry, "Product"));
  const name = typeof product?.name === "string" ? clean(product.name) : undefined;
  if (!category || !product || !name) return undefined;
  const description = typeof product.description === "string" ? product.description : "";
  if (!boothBook(category, name, description)) return undefined;
  const heading = doc.querySelector('meta[property="og:title"]')?.getAttribute("content");
  return {
    heading: titleStatement(boothTitle(name)),
    // 作者の欄はない。同人誌の発行者にあたるのは、商品を出しているショップである。
    authors: [],
    isbns: [],
    ...optionalField("publisher", shopName(clean(heading), name)),
    ...optionalField("cover", httpsImage(product.image, page.href)),
  };
}

export const booth: Store = {
  name: "BOOTH",
  url: "https://booth.pm/",
  hosts: ["*.booth.pm"],
  patterns: ["https://*.booth.pm/items/*", "https://*.booth.pm/*/items/*"],
  product: /^\/(?:[a-z]{2}(?:-[a-z]{2})?\/)?items\/([0-9]+)\/?$/,
  parts: {
    selector: 'script[type="application/ld+json"], [data-tracking="detail_item"]',
    attributes: ["type", "data-product-id", "data-product-category"],
  },
  search: pathSearch("ja/search/"),
  extract,
};
