/**
 * An entry of the page's people as the store writes it, and the words the store sets apart from it
 * for what they did, such as `【監修・翻訳】` or a row's label. An entry may name several people, name
 * nobody, hold their roles itself, or turn a name around where the store does so: only the reader
 * knows the words for a role and the order of a name.
 */
export type Credit = { name: string; role?: string; inverted?: true };

export function credit(name: string, role?: string): Credit {
  return role ? { name, role } : { name };
}

/** A credit of a store that turns names around, as `Thomas,David`, `マーチン，ロバート・Ｃ．` or `雅章, 村上`. */
export function invertedCredit(name: string, role?: string): Credit {
  return { ...credit(name, role), inverted: true };
}

/**
 * Each person of a list that turns names around and writes the role after them, as in
 * `フォシェ，トレバー【著】〈Ｆｏｕｃｈｅｒ，Ｔｒｅｖｏｒ〉` with the spelling abroad. The people listed before a role
 * without one of their own share it.
 */
export function listedCredits(entries: readonly string[]): Credit[] {
  let shared = "";
  return entries
    .toReversed()
    .map((entry) => {
      const [, name = entry, role = shared] = /^([^【〈]+)(?:【([^】]*)】)?/u.exec(entry) ?? [];
      shared = role;
      return invertedCredit(name.trim(), role);
    })
    .toReversed();
}
