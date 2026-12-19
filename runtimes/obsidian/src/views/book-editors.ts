import { Modal, Setting, type App } from "obsidian";
import type { CustomField, EditionRecord } from "../adapters/note-format/book-record.ts";
import type { Catalog, StoredBook } from "../catalog/catalog.ts";
import { optionalField } from "../shared/optional-field.ts";
import { actionMessage, validDate } from "./management-ui.ts";
import { isOptionKey } from "./option-keys.ts";
import { editionLabels, editionName, editionState } from "./shelf-fields.ts";

const editionFields = [
  ["label", "版"],
  ["publisher", "出版社"],
  ["publishedOn", "出版日"],
  ["cover", "表紙URL"],
  ["purchasedOn", "購入日"],
  ["purchasedFrom", "購入元"],
] as const;
type EditionField = (typeof editionFields)[number][0];

function isDateField(key: EditionField): boolean {
  return key === "publishedOn" || key === "purchasedOn";
}

/**
 * 編集した日付だけを保存形式に正規化するための検査
 * @param metadata - 保存する版の入力値
 * @param baseline - 編集を開始した時点の版
 * @param calendarDate - 実在する日付をYYYY-MM-DDにする、coreの日付の規則
 * @returns 最初の日付のエラー
 */
function normalizeDates(
  metadata: Partial<Record<EditionField, string>>,
  baseline: EditionRecord | undefined,
  calendarDate: (value: string) => string | undefined,
): string | undefined {
  for (const [key, label] of editionFields) {
    const value = metadata[key];
    if (!isDateField(key) || value === undefined || value === baseline?.[key]) continue;
    const day = calendarDate(value);
    if (!day) return `${label}に実在する日付を入力してください: ${value}`;
    metadata[key] = day;
  }
  return undefined;
}

export class EditionEditor extends Modal {
  private state: keyof typeof editionLabels;

  constructor(
    app: App,
    private readonly catalog: Catalog,
    private readonly target: StoredBook,
    private readonly baseline: EditionRecord | undefined,
    private readonly done: () => void,
  ) {
    super(app);
    this.state = editionState(baseline);
  }

  override onOpen(): void {
    const { baseline } = this;
    const { id: bookId, editions } = this.target.book;
    this.setTitle(baseline ? `版を編集：${editionName(baseline, editions)}` : "版を追加");
    let isbn = baseline?.isbns.join("、") ?? "";
    const metadata: Partial<Record<EditionField, string>> = {};
    new Setting(this.contentEl).setName("ISBN").addText((field) => {
      field.inputEl.setAttribute("aria-label", "ISBN");
      field.setValue(isbn).onChange((value) => {
        isbn = value;
      });
    });
    this.mountMetadata(metadata);
    this.mountState();
    const status = this.contentEl.createEl("p", { attr: { role: "status" } });
    new Setting(this.contentEl).addButton((button) =>
      button
        .setButtonText("版を保存")
        .setCta()
        .onClick(async () => {
          const parts = isbn
            .split(/[、,]/)
            .map((part) => part.trim())
            .filter(Boolean);
          const normalized = this.catalog.normalizeIsbns(parts);
          if (normalized.kind === "invalid") {
            status.setText(`ISBNの確認数字を確認してください: ${normalized.input}`);
            return;
          }
          const invalidDate = normalizeDates(metadata, baseline, (value) =>
            this.catalog.calendarDate(value),
          );
          if (invalidDate) {
            status.setText(invalidDate);
            return;
          }
          if (metadata.cover) {
            try {
              if (new URL(metadata.cover).protocol !== "https:") throw new Error("non-HTTPS image");
            } catch {
              status.setText("表紙はHTTPSのURLを入力してください。");
              return;
            }
          }
          // この画面で編集しない書誌は、残るISBNに限って引き継ぐ。
          const retained = ({ isbn }: { isbn: string }) => normalized.values.includes(isbn);
          const series = baseline?.series?.filter(retained);
          const predecessors = baseline?.predecessors?.filter(retained);
          const value = {
            ...metadata,
            id: baseline?.id ?? crypto.randomUUID(),
            isbns: normalized.values,
            owned: this.state === "owned",
            ...optionalField("wanted", this.state === "wanted" ? true : undefined),
            ...optionalField("archivedAt", baseline?.archivedAt),
            ...optionalField("series", series?.length ? series : undefined),
            ...optionalField("predecessors", predecessors?.length ? predecessors : undefined),
          };
          button.setDisabled(true);
          const outcome = await this.catalog.manage(
            baseline
              ? { action: "editEdition", bookId, baseline, value }
              : { action: "addEdition", bookId, value },
          );
          status.setText(actionMessage[outcome]);
          button.setDisabled(outcome === "pending");
          if (outcome === "saved") {
            this.close();
            this.done();
          }
        }),
    );
  }

  private mountState(): void {
    const setting = new Setting(this.contentEl).setName("この版の状態");
    const transfer = this.target.book.wanted && !this.baseline?.wanted;
    setting.addDropdown((field) => {
      field.selectEl.setAttribute("aria-label", "この版の状態");
      field.addOptions(editionLabels);
      if (this.baseline?.owned || transfer) {
        field.selectEl.querySelector('option[value="wanted"]')?.setAttribute("disabled", "");
        setting.setDesc(
          this.baseline?.owned
            ? "欲しい本に追加するには、先に「未所持」で保存してください。"
            : "版未指定の購入希望を移すには「書籍の登録・編集」で「欲しい本に追加」を選んでください。",
        );
      }
      field.setValue(this.state).onChange((value) => {
        if (isOptionKey(editionLabels, value)) this.state = value;
      });
    });
  }

  private mountMetadata(metadata: Partial<Record<EditionField, string>>): void {
    for (const [key, label] of editionFields) {
      const stored = this.baseline?.[key];
      const day = isDateField(key) && stored ? this.catalog.calendarDate(stored) : undefined;
      if (stored !== undefined) metadata[key] = stored;
      new Setting(this.contentEl).setName(label).addText((field) => {
        field.inputEl.setAttribute("aria-label", label);
        if (isDateField(key) && (day || !stored)) field.inputEl.type = "date";
        if (key === "cover") field.inputEl.type = "url";
        field.setValue(day ?? stored ?? "").onChange((value) => {
          const entered = value.trim();
          if (entered) metadata[key] = entered;
          else delete metadata[key];
        });
      });
    }
  }
}

export const customKinds: Record<CustomField["kind"], string> = {
  text: "テキスト",
  number: "数値",
  date: "日付",
  boolean: "はい・いいえ",
  choice: "選択肢",
};

type FieldDraft = { kind: CustomField["kind"]; value: string; options: string[] };

export class FieldEditor extends Modal {
  constructor(
    app: App,
    private readonly catalog: Catalog,
    private readonly bookId: string,
    private readonly baseline: CustomField | undefined,
    private readonly done: () => void,
  ) {
    super(app);
  }

  override onOpen(): void {
    this.setTitle("独自項目");
    let name = this.baseline?.name ?? "";
    const draft: FieldDraft = {
      kind: this.baseline?.kind ?? "text",
      value: this.baseline ? String(this.baseline.value) : "",
      options: this.baseline?.kind === "choice" ? [...this.baseline.choices] : [],
    };
    new Setting(this.contentEl).setName("項目名").addText((field) => {
      field.inputEl.setAttribute("aria-label", "項目名");
      field.setValue(name).onChange((text) => {
        name = text.trim();
      });
    });
    const selector = new Setting(this.contentEl).setName("型");
    const draw = this.valueEditor(this.contentEl.createDiv(), draft);
    selector.addDropdown((field) => {
      field.selectEl.setAttribute("aria-label", "独自項目の型");
      field
        .addOptions(customKinds)
        .setValue(draft.kind)
        .onChange((type) => {
          if (!isOptionKey(customKinds, type)) return;
          draft.kind = type;
          draft.value = "";
          draw();
        });
    });
    draw();
    const status = this.contentEl.createEl("p", { attr: { role: "status" } });
    new Setting(this.contentEl).addButton((button) =>
      button
        .setButtonText("項目を保存")
        .setCta()
        .onClick(async () => {
          const { kind, value, options } = draft;
          let field: CustomField;
          if (!name) {
            status.setText("項目名を入力してください。");
            return;
          }
          if (kind === "number" && value !== "" && Number.isFinite(Number(value)))
            field = { name, kind, value: Number(value) };
          else if (kind === "boolean" && (value === "true" || value === "false"))
            field = { name, kind, value: value === "true" };
          else if ((kind === "date" && validDate(value)) || kind === "text")
            field = { name, kind, value };
          else if (kind === "choice" && options.includes(value))
            field = { name, kind, value, choices: options };
          else {
            status.setText("指定した型で読める値を選ぶか、入力してください。");
            return;
          }
          button.setDisabled(true);
          const outcome = await this.catalog.manage({
            action: "updateCustomField",
            bookId: this.bookId,
            ...optionalField("baseline", this.baseline),
            value: field,
          });
          status.setText(actionMessage[outcome]);
          button.setDisabled(outcome === "pending");
          if (outcome === "saved") {
            this.close();
            this.done();
          }
        }),
    );
  }

  private valueEditor(controls: HTMLElement, draft: FieldDraft): () => void {
    return () => {
      controls.empty();
      if (draft.kind === "choice") {
        new Setting(controls)
          .setName("選択肢")
          .setDesc("1行に1つ入力します。")
          .addTextArea((input) => {
            input.inputEl.setAttribute("aria-label", "選択肢");
            input.setValue(draft.options.join("\n")).onChange((text) => {
              draft.options = [
                ...new Set(
                  text
                    .split(/\r?\n/)
                    .map((option) => option.trim())
                    .filter(Boolean),
                ),
              ];
              if (!draft.options.includes(draft.value)) draft.value = "";
              values();
            });
          });
        const choiceBox = controls.createDiv();
        const values = () => {
          choiceBox.empty();
          new Setting(choiceBox).setName("値").addDropdown((field) => {
            field.selectEl.setAttribute("aria-label", "独自項目の値");
            field.addOption("", "選択してください");
            for (const option of draft.options) field.addOption(option, option);
            field.setValue(draft.value).onChange((choice) => {
              draft.value = choice;
            });
          });
        };
        values();
      } else if (draft.kind === "boolean") {
        new Setting(controls).setName("値").addDropdown((field) => {
          field.selectEl.setAttribute("aria-label", "独自項目の値");
          field
            .addOptions({ "": "選択してください", true: "はい", false: "いいえ" })
            .setValue(draft.value)
            .onChange((choice) => {
              draft.value = choice;
            });
        });
      } else {
        new Setting(controls).setName("値").addText((field) => {
          field.inputEl.setAttribute("aria-label", "独自項目の値");
          field.inputEl.type = draft.kind;
          if (draft.kind === "number") field.inputEl.step = "any";
          field.setValue(draft.value).onChange((text) => {
            draft.value = text;
          });
        });
      }
    };
  }
}
