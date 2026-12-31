import {
  Modal,
  Notice,
  Setting,
  type App,
  type ButtonComponent,
  type TextComponent,
} from "obsidian";
import type { BibliographySources } from "../adapters/bibliography-sources.ts";
import type { BookRecord } from "../adapters/note-format/book-record.ts";
import type { Catalog, Operation, Product, Selection, StoredBook } from "../catalog/catalog.ts";
import type { Outcome } from "../core/catalog-core.ts";
import { optionalField } from "../shared/optional-field.ts";
import { mountBibliography } from "./bibliography-form.ts";
import { mountIdentifierInput, type IdentifierInput } from "./identifier-input.ts";
import { isOptionKey } from "./option-keys.ts";
import {
  actionLabels,
  changedDraft,
  confirmSave,
  previewMessage,
  resultMessage,
  unreadableChoices,
  type LocalAction,
} from "./registration-messages.ts";
import {
  draftProduct,
  inputLabels,
  inputValues,
  productInputs,
  type ProductInput,
} from "./registration-draft.ts";
import {
  bookCode,
  editionDetails,
  editionLabels,
  editionName,
  editionState,
  unspecifiedWishLabel,
} from "./shelf-fields.ts";

type Decision = Outcome["decision"];
/** 対象の本や版を選んで続けられる判定。他の判定は入力を直すまで選ぶものがない。 */
const correctable: readonly string[] = ["chooseBook", "chooseEdition", "insufficientEvidence"];
/** 登録画面が使う、目録・書誌の取得先・この端末の要求元ID。 */
export type RegistrationServices = Readonly<{
  catalog: Catalog;
  sources: BibliographySources;
  clientId: string;
}>;
type RegistrationContext = RegistrationServices &
  Readonly<{
    signal: AbortSignal;
    close: () => void;
  }>;

/** Holds one registration draft: the entered bibliography, the chosen action, and the record the user picked. */
class RegistrationForm {
  private details: Product;
  private action: LocalAction;
  private selection: Selection | undefined;
  // `draft` counts changes to what would be saved and `checks` counts started checks; an answer is shown only while both still match.
  private draft = 0;
  private checks = 0;
  /** The draft whose check result is on screen. Saving any other draft first shows its result and writes nothing. */
  private shown: number | undefined;
  private readonly values: Record<ProductInput, string>;
  private readonly inputs: Partial<Record<ProductInput, TextComponent>> = {};
  /** ISBN以外の識別子の入力欄。ISBNの欄を置いたときに作る。 */
  private codes: IdentifierInput | undefined;
  private readonly bookChoice: HTMLElement;
  private readonly editionChoice: HTMLElement;
  private saveButton?: ButtonComponent;
  /** A pending or unconfirmed save must not be unlocked by another preview. */
  private saveLocked = false;
  private readonly status: HTMLElement;

  constructor(
    private readonly parent: HTMLElement,
    private readonly context: RegistrationContext,
    private readonly initial: Product,
    intent: LocalAction,
  ) {
    this.details = initial;
    this.action = intent;
    this.values = inputValues(initial, context.catalog);
    this.bookChoice = parent.doc.createElement("div");
    this.editionChoice = parent.doc.createElement("div");
    this.status = parent.doc.createElement("p");
    this.status.setAttribute("role", "status");
  }

  mount(): void {
    const { catalog, sources, signal } = this.context;
    mountBibliography(this.parent, {
      catalog,
      sources,
      signal,
      choose: (product) => this.applyProduct(product),
    });
    for (const name of productInputs) this.mountInput(name);
    new Setting(this.parent).setName("操作").addDropdown((field) => {
      field.selectEl.setAttribute("aria-label", "操作");
      field
        .addOptions(actionLabels)
        .setValue(this.action)
        .onChange((value) => {
          if (!isOptionKey(actionLabels, value)) return;
          this.action = value;
          this.change();
        });
    });
    this.parent.append(this.bookChoice, this.editionChoice, this.status);
    new Setting(this.parent).addButton((button) =>
      button.setButtonText("照合").onClick(() => this.preview()),
    );
    new Setting(this.parent).addButton((button) => {
      this.saveButton = button
        .setButtonText("保存")
        .setCta()
        .onClick(() => this.save(button));
    });
    const { title, isbns, identifiers } = this.initial;
    if (title || isbns?.length || identifiers?.length) void this.preview();
  }

  private mountInput(name: ProductInput): void {
    new Setting(this.parent).setName(inputLabels[name]).addText((field) => {
      this.inputs[name] = field;
      field.inputEl.setAttribute("aria-label", inputLabels[name]);
      field.setValue(this.values[name]).onChange((value) => {
        this.values[name] = value;
        this.change();
      });
    });
    // ISBN以外の識別子もISBNと同じく版を見分ける番号なので、ISBNの欄に続けて置く。
    if (name === "isbns")
      this.codes = mountIdentifierInput(this.parent, this.initial.identifiers, () => this.change());
  }

  /** Starts a new draft: the chosen record and the shown result described the previous entry. */
  private change(): void {
    this.draft += 1;
    this.shown = undefined;
    this.selection = undefined;
    this.bookChoice.empty();
    this.editionChoice.empty();
    this.saveButton?.setDisabled(this.saveLocked);
    this.status.setText(changedDraft);
  }

  private select(selection: Selection | undefined): void {
    this.selection = selection;
    this.draft += 1;
    this.shown = undefined;
    void this.preview();
  }

  private applyProduct(product: Product): void {
    this.details = product;
    Object.assign(this.values, inputValues(product, this.context.catalog));
    for (const key of productInputs) this.inputs[key]?.setValue(this.values[key]);
    this.codes?.replace(product.identifiers);
    this.change();
    void this.preview();
  }

  private operation(): Operation {
    const codes = this.codes?.values() ?? [];
    const product = draftProduct(this.details, this.values, codes, this.context.catalog);
    return { action: this.action, product, ...optionalField("selection", this.selection) };
  }

  /** Starts a check of the current draft; the returned test fails once the modal closes or a newer change or check begins. */
  private claim(): () => boolean {
    const draft = this.draft;
    const check = ++this.checks;
    return () => !this.context.signal.aborted && this.draft === draft && this.checks === check;
  }

  /** Offers the editions the catalog listed, and a new edition when the action may add one. */
  private chooseEdition(
    target: BookRecord,
    { editionIds, newEdition }: Extract<Decision, { kind: "chooseEdition" }>,
  ): void {
    this.editionChoice.empty();
    new Setting(this.editionChoice).setName("対象の版").addDropdown((field) => {
      field.selectEl.setAttribute("aria-label", "対象の版");
      field.addOption("", "選択してください");
      if (newEdition) field.addOption("new", "別の版を追加");
      for (const id of editionIds) {
        const edition = target.editions.find((item) => item.id === id);
        if (!edition || edition.archivedAt) continue;
        const name = editionName(edition, target.editions);
        const details = editionDetails(edition, name);
        const state = editionLabels[editionState(edition)];
        field.addOption(id, `${name}：${state}${details ? ` / ${details}` : ""}`);
      }
      field.onChange((editionId) => {
        this.select(editionId ? { bookId: target.id, editionId } : { bookId: target.id });
      });
    });
  }

  /** Offers the books the catalog listed, and a new book when the action may create one. */
  private chooseBook(
    entries: readonly StoredBook[],
    { bookIds, newBook }: Extract<Decision, { kind: "chooseBook" | "insufficientEvidence" }>,
  ): void {
    this.bookChoice.empty();
    this.editionChoice.empty();
    new Setting(this.bookChoice).setName("対象の本").addDropdown((field) => {
      field.selectEl.setAttribute("aria-label", "対象の本");
      field.addOption("", "選択してください");
      if (newBook) field.addOption("new", "別の本として登録");
      const candidates = new Set(bookIds);
      for (const { book } of entries) {
        if (book.archivedAt || !candidates.has(book.id)) continue;
        field.addOption(
          book.id,
          [book.title, ...book.authors, bookCode(book), book.wanted && unspecifiedWishLabel]
            .filter(Boolean)
            .join(" / "),
        );
      }
      field.onChange((bookId) => {
        this.editionChoice.empty();
        this.select(bookId ? { bookId } : undefined);
      });
    });
  }

  private async showChoices(outcome: Outcome, current: () => boolean): Promise<void> {
    const decision = outcome.decision;
    if (!correctable.includes(decision.kind)) return;
    const entries = await this.context.catalog.entries().catch(() => undefined);
    if (!current()) return;
    if (!entries) {
      this.status.setText(unreadableChoices);
      return;
    }
    if (decision.kind === "chooseEdition") {
      const target = entries.find(({ book }) => book.id === outcome.bookId)?.book;
      if (target && !target.archivedAt) this.chooseEdition(target, decision);
      else this.status.setText(unreadableChoices);
    } else if (decision.kind === "chooseBook" || decision.kind === "insufficientEvidence")
      this.chooseBook(entries, decision);
  }

  private async preview(): Promise<void> {
    const current = this.claim();
    this.shown = undefined;
    this.saveButton?.setDisabled(true);
    this.status.setText("照合しています…");
    const observation = await this.context.catalog.preview(this.operation());
    if (!current()) return;
    if (observation.kind !== "observed") {
      this.status.setText(resultMessage(observation, this.action));
      return;
    }
    const { lines, canSave, needsInput } = previewMessage(observation.outcome, this.action);
    this.status.empty();
    for (const line of lines) {
      if (this.status.hasChildNodes()) this.status.createEl("br");
      this.status.appendText(line);
    }
    if (canSave) {
      this.shown = this.draft;
      this.saveButton?.setDisabled(this.saveLocked);
    }
    if (needsInput) await this.showChoices(observation.outcome, current);
  }

  private async save(button: ButtonComponent): Promise<void> {
    if (this.shown !== this.draft) {
      await this.preview();
      if (this.shown === this.draft) {
        this.status.createEl("br");
        this.status.appendText(confirmSave);
      }
      return;
    }
    const { catalog, clientId, signal } = this.context;
    const current = this.claim();
    this.saveLocked = true;
    button.setDisabled(true);
    const operation = this.operation();
    const action = this.action;
    const execution = await catalog.save(operation, clientId, signal);
    const message = resultMessage(execution, action);
    if (execution.kind === "saved" || execution.kind === "replayed") {
      new Notice(message);
      this.context.close();
      return;
    }
    // The outcome of a save that ran is always shown, even when the entry changed meanwhile.
    this.status.setText(message);
    this.saveLocked = execution.kind === "unknown";
    button.setDisabled(this.saveLocked || (current() && execution.kind === "observed"));
    if (!current()) return;
    this.shown = undefined;
    if (execution.kind !== "needsInput") return;
    await this.showChoices(execution.outcome, current);
  }
}

export class Registration extends Modal {
  private readonly lookup = new AbortController();
  constructor(
    app: App,
    private readonly services: RegistrationServices,
    private readonly initial: Product = {},
    private readonly intent: LocalAction = "purchase",
  ) {
    super(app);
  }

  override onOpen(): void {
    this.setTitle("書籍の登録・編集");
    const context = {
      ...this.services,
      signal: this.lookup.signal,
      close: () => this.close(),
    };
    new RegistrationForm(this.contentEl, context, this.initial, this.intent).mount();
  }

  override onClose(): void {
    this.lookup.abort();
  }
}
