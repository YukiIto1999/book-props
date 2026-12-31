// The Vault's words for roles a store writes otherwise: in the kana a picture book prints, cut short,
// as plain authorship, or two run together.
const vaultRoles: Readonly<Record<string, string>> = {
  さく: "作",
  ぶん: "文",
  え: "絵",
  やく: "訳",
  へん: "編",
  監: "監修",
  共著: "著",
  執筆: "著",
  原案企画: "原案・企画",
  編集企画: "編集・企画",
};

/**
 * A word a store writes for a role as the Vault knows it. `料理監修` and `翻訳協力` also say what the
 * role was for, and the Vault would take the whole word for a name. Any other word ending in `企画`
 * stays as it is, since it may be a name, such as `翔企画`.
 */
export function vaultRole(word: string): string {
  const [role = word] =
    /(?:キャラクター原案|総合監修|監修|協力|構成|原作|原案|翻訳|イラスト|デザイン|カバー|制作|製作|線画|仕上げ)$/u.exec(
      word,
    ) ?? [];
  return vaultRoles[role] ?? role;
}

// The roles the Vault keeps beside a name, and authorship, which it takes off.
const known =
  /^(?:著|著者|作者|編|共編|編集|編者|編修|編集委員|編集主幹|編集幹事|総編集|編著|共編著|編著者|編訳|責任編集|訳|訳者|翻訳|日本語訳|共訳|監訳|訳注|監修|総合監修|原作|原著|原案|作|文|絵|画|作画|漫画|まんが|マンガ|写真|解説|構成|協力|協力者|イラスト|挿絵|挿画)$/u;

/**
 * The roles the Vault knows in a phrase such as `原作・脚本`, `絵と文`, `監修、翻訳` or `編集代表`,
 * when it knows any.
 */
export function knownRoles(phrase: string): string | undefined {
  const roles = phrase
    .split(/\s*(?:[・／/、,，と]|及び)\s*/u)
    .flatMap((word) => vaultRole(word.replace(/^ほか|代表$/gu, "")).split("・"))
    .filter((role) => known.test(role));
  return roles.length ? [...new Set(roles)].join("・") : undefined;
}

/**
 * A name with the roles `phrase` gives it. The Vault would take a phrase it does not know, such as
 * `音楽`, for a part of the name, so the name stands alone then.
 */
export function credited(name: string, phrase: string): string {
  const roles = knownRoles(phrase);
  return roles ? `${name}(${roles})` : name;
}

// What stays behind the whole name, wherever the store writes it.
const suffix = /^(?:[JS]r\.?|I{2,3}|IV|\d|Inc\.?|Ltd\.?|LLC)$/u;

/**
 * A name a store turns around, such as `Thomas,David`, `マーチン，ロバート・Ｃ．` or `雅章, 村上`, in the
 * order and with the marks a book prints: `David Thomas`, `ロバート・Ｃ・マーチン` and `村上 雅章`.
 */
export function displayName(name: string): string {
  const [first = "", ...rest] = name.split(/\s*[,，]\s*/u);
  const ends = rest.filter((part) => suffix.test(part.normalize("NFKC")));
  const [second, ...more] = rest.filter((part) => !ends.includes(part));
  if (!first || !second || more.length) return name;
  const katakana = /^[\p{Script=Katakana}ー・＝=A-ZＡ-Ｚ.．]+$/u;
  let turned = `${second} ${first}`;
  if (katakana.test(first) && katakana.test(second) && /\p{Script=Katakana}/u.test(first)) {
    // `J.K.ローリング` needs no mark after its initials, and `ロバート・Ｃ・マーチン` no dot.
    const given = second.replace(/(?<=・\p{L})[.．]$/u, "");
    turned = /[.．]$/u.test(given) ? given + first : `${given}・${first}`;
  }
  return [turned, ...ends].join(" ");
}

/**
 * Each person of a list that writes the role after the name, as in `フォシェ，トレバー【著】〈Ｆｏｕｃｈｅｒ，Ｔｒｅｖｏｒ〉`
 * with the spelling abroad. The people listed before a role without one of their own share it.
 */
export function listedCredits(entries: readonly string[]): string[] {
  let role = "";
  return entries
    .toReversed()
    .map((entry) => {
      const [, name = entry, stated = role] = /^([^【〈]+)(?:【([^】]*)】)?/u.exec(entry) ?? [];
      role = stated;
      return credited(displayName(name.trim()), role);
    })
    .toReversed();
}
