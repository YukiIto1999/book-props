import type { BookContext, Serial } from "./book-change.ts";
import { Refuse } from "./purchase.ts";

/**
 * 日本十進分類法の番号と要目・細目の名前が合わない本ページの名前を、番号に合わせる。番号を手で書き換えた
 * 本のためにある。合っている本ページは書き換えず、書き換えられない本ページは次の機会に回す。
 * 目録の操作を待たせないように、書き換える本ページの書き込みだけを順番に入れる。
 */
export async function followClassifications(
  context: BookContext,
  serial: Serial,
  paths: Iterable<string>,
): Promise<void> {
  const { files, notes } = context;
  for (const path of paths) {
    if (!context.active()) break;
    try {
      const raw = await files.read(path);
      if (!notes.readScoped(raw) || notes.followClassification(raw) === raw) continue;
      await serial(() =>
        files.process(path, (latest, currentPath) => {
          const current = notes.readScoped(latest);
          if (
            !context.active() ||
            !files.canUpdate(currentPath, latest) ||
            !current ||
            current.pendingMove
          )
            throw new Refuse("unavailable");
          return notes.followClassification(latest);
        }),
      );
    } catch {
      continue;
    }
  }
}
