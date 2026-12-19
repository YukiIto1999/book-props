import { Setting } from "obsidian";
import type { Catalog, StoredBook } from "../catalog/catalog.ts";
import type { MissingCopy } from "../catalog/edition-recovery.ts";
import type { Management } from "../catalog/management.ts";
import { downloadText } from "./management-ui.ts";
import { editionDetails, editionName } from "./shelf-fields.ts";

type Restore = (command: Extract<Management, { action: "restoreMoveCopy" }>) => Promise<void>;

export async function renderMoveCopies(
  content: HTMLElement,
  entries: readonly StoredBook[],
  catalog: Pick<Catalog, "moveCopiesMissingFrom">,
  restore: Restore,
): Promise<void> {
  try {
    const copies = await catalog.moveCopiesMissingFrom(entries);
    if (!copies.length) return;
    const editions = copies.map(({ edition }) => edition);
    for (const copy of copies)
      renderMoveCopy(content, entries, copy, editionName(copy.edition, editions), restore);
  } catch {
    content.createEl("p", { text: "この端末に保存した版の控えを読み取れません。" });
  }
}

function renderMoveCopy(
  content: HTMLElement,
  entries: readonly StoredBook[],
  { edition, restoreTo, ...copy }: MissingCopy,
  name: string,
  restore: Restore,
): void {
  const from = entries.find(({ book }) => book.id === copy.sourceId);
  const to = entries.find(({ book }) => book.id === copy.destinationId);
  const row = new Setting(content).setName(`見つからない版：${name}`);
  row.setDesc(
    [
      editionDetails(edition, name),
      `移動元：${from?.path ?? "見つかりません"}`,
      `移動先：${to?.path ?? "見つかりません"}`,
    ]
      .filter(Boolean)
      .join(" ／ "),
  );
  for (const [bookId, buttonLabel] of [
    [copy.sourceId, "移動元に戻す"],
    [copy.destinationId, "移動先に戻す"],
  ] as const) {
    if (!restoreTo.includes(bookId)) continue;
    row.addButton((button) =>
      button
        .setButtonText(buttonLabel)
        .onClick(() => restore({ action: "restoreMoveCopy", bookId, editionId: copy.editionId })),
    );
  }
  row.addButton((button) =>
    button
      .setButtonText("控えをファイルに保存")
      .onClick(() =>
        downloadText(
          content,
          `${copy.editionId}.json`,
          "application/json",
          JSON.stringify(copy, null, 2),
        ),
      ),
  );
}
