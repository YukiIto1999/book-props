/** A detail row as the store labels it, such as `["ISBN-13", "978-4-…"]` or `["大型本", "320ページ"]`. */
export type Row = readonly [label: string, value: string];

// A page count is the length of the book itself, as in `大型本 : 320ページ` or `ページ数：320p`.
export function countsPages([label, value]: Row): boolean {
  const text = value.normalize("NFKC").trim();
  return (
    /^\d[\d,]*\s*(?:ページ|頁|pages?)$/iu.test(text) ||
    (/^(?:ページ数|本の長さ)/.test(label.normalize("NFKC").trim()) && /^\d[\d,]*\s*p?$/i.test(text))
  );
}

// "本書" says the description is of a book. A preceding kanji makes another word, such as 日本書紀.
export function describesBook(text: string): boolean {
  return (
    /(?<!\p{Script=Han})本書(?=[はでのをにがもと、。,.\s]|$)/u.test(text) ||
    /\bthis\s+book\s+(?:is|includes|contains|covers|provides)\b/i.test(text) ||
    /(?:製品タイプ|商品種別|商品タイプ)\s*[:：]\s*[^\s、。]{0,20}(?:ルール集|ルールブック|書籍|資料集|画集)(?:[\s、。]|$)/u.test(
      text,
    ) ||
    /ページ数\s*[:：]?\s*\d/.test(text) ||
    /(?:ハード|ソフト)カバー\s*[0-9０-９]+\s*(?:頁|ページ)(?:フルカラー)?(?=[、。(\s›]|$)(?!\s*(?:付き|付属|同梱))/u.test(
      text,
    )
  );
}
