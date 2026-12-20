import type { EditionIdentifier } from "@book-props/vault-contract";
import { Setting } from "obsidian";
import {
  enteredIdentifiers,
  identifierChoices,
  identifiersLabel,
  type IdentifierDraft,
} from "./edition-identifiers.ts";
import { isOptionKey } from "./option-keys.ts";

/** 入力欄に並べた、ISBN以外の版の識別子。 */
export type IdentifierInput = Readonly<{
  /** 保存する識別子。値が空の行は含めない。 */
  values: () => EditionIdentifier[];
  /** 選んだ書誌の識別子で入力を置き換える。 */
  replace: (identifiers: readonly EditionIdentifier[] | undefined) => void;
}>;

function saved(rows: readonly IdentifierDraft[]): string {
  return JSON.stringify(enteredIdentifiers(rows));
}

/**
 * 識別子を一行ずつ、種類と値で入力する欄。保存する識別子が変わったときに`changed`を呼び、
 * 空の行を足しただけでは呼ばない。足した行と消した行の位置へ入力の焦点を移し、キーボードだけで
 * 続けて操作できるようにする。
 */
export function mountIdentifierInput(
  parent: HTMLElement,
  initial: readonly EditionIdentifier[] | undefined,
  changed: () => void = () => undefined,
): IdentifierInput {
  // 入力で書き換える行なので、受け取った識別子を写して持つ。
  let rows: IdentifierDraft[] = (initial ?? []).map(({ kind, value }) => ({ kind, value }));
  let shown = saved(rows);
  const touch = (): void => {
    const next = saved(rows);
    if (next === shown) return;
    shown = next;
    changed();
  };
  let add: HTMLButtonElement | undefined;
  new Setting(parent)
    .setName(identifiersLabel)
    .setDesc(
      "JAN / EANとASINは版の照合にも使います。雑誌コードと旧書籍コードは記録と検索に使います。",
    )
    .addButton((button) => {
      add = button.buttonEl;
      button.setButtonText(`${identifiersLabel}を追加`).onClick(() => {
        rows.push({ kind: "ean", value: "" });
        draw(rows.length - 1);
      });
    });
  const list = parent.createDiv();

  const focusRow = (index: number): void => {
    const inputs = list.querySelectorAll<HTMLInputElement>('input[type="text"]');
    const input = inputs.item(Math.min(index, inputs.length - 1));
    (input ?? add)?.focus();
  };

  const drawRow = (row: IdentifierDraft, index: number): void => {
    const name = `${identifiersLabel} ${index + 1}`;
    new Setting(list)
      .addDropdown((field) => {
        field.selectEl.setAttribute("aria-label", `${name}の種類`);
        field
          .addOptions(identifierChoices)
          .setValue(row.kind)
          .onChange((value) => {
            if (!isOptionKey(identifierChoices, value)) return;
            row.kind = value;
            touch();
          });
      })
      .addText((field) => {
        field.inputEl.setAttribute("aria-label", name);
        field.setValue(row.value).onChange((value) => {
          row.value = value;
          touch();
        });
      })
      .addButton((button) => {
        button.buttonEl.setAttribute("aria-label", `${name}を削除`);
        button.setButtonText("削除").onClick(() => {
          rows.splice(index, 1);
          draw(index);
          touch();
        });
      });
  };

  function draw(focus?: number): void {
    list.empty();
    rows.forEach(drawRow);
    if (focus !== undefined) focusRow(focus);
  }

  draw();
  return {
    values: () => enteredIdentifiers(rows),
    replace: (identifiers) => {
      rows = (identifiers ?? []).map(({ kind, value }) => ({ kind, value }));
      shown = saved(rows);
      draw();
    },
  };
}
