import { Modal, Notice, Setting, type App } from "obsidian";
import type { Alternate, AuthorRole, BookRecord } from "../adapters/note-format/book-record.ts";
import type { Proposals } from "../catalog/bibliography.ts";
import { optionalField } from "../shared/optional-field.ts";
import type { Catalog } from "../catalog/catalog.ts";
import type { BibliographyRevision } from "../core/catalog-core.ts";
import { mountNdlCredit } from "./ndl-credit.ts";
import { editionName } from "./shelf-fields.ts";

type Review = Pick<Catalog["bibliography"], "propose" | "apply">;

function people(authors: readonly string[], roles: readonly AuthorRole[] | undefined): string {
  const named = authors.map((name) => {
    const role = roles?.find((entry) => entry.name === name)?.role;
    return role ? `${name}（${role}）` : name;
  });
  return named.join("、") || "なし";
}

function seriesText(series: readonly Readonly<{ isbn: string; name: string }>[] | undefined) {
  return series?.map(({ isbn, name }) => `${name}（${isbn}）`).join("、") || "なし";
}

function alternateText(entry: Alternate | undefined): string {
  if (!entry) return "なし";
  const fields: string[] = [];
  if (entry.title) fields.push(`書名「${entry.title}」`);
  if (entry.authors?.length) fields.push(`著者「${people(entry.authors, entry.authorRoles)}」`);
  return fields.join("、");
}

/** 一冊の本で、書き換える項目ごとの「いま → 書き換え後」。 */
function revisionLines(book: BookRecord, revision: BibliographyRevision): string[] {
  const lines: string[] = [];
  if (revision.title !== undefined) lines.push(`書名：${book.title} → ${revision.title}`);
  if (revision.volume !== undefined)
    lines.push(`巻次：${book.volume ?? "なし"} → ${revision.volume}`);
  if (revision.partTitle !== undefined)
    lines.push(`部編名：${book.partTitle ?? "なし"} → ${revision.partTitle}`);
  if (revision.authors !== undefined) {
    const before = people(book.authors, book.authorRoles);
    lines.push(`著者：${before} → ${people(revision.authors, revision.authorRoles)}`);
  }
  if (revision.classification !== undefined)
    lines.push(
      `分類（日本十進分類法）：${book.classification ?? "なし"} → ${revision.classification}`,
    );
  for (const text of revision.editions) editionChanges(book, text, lines);
  return lines;
}

function editionChanges(
  book: BookRecord,
  text: BibliographyRevision["editions"][number],
  lines: string[],
) {
  const edition = book.editions.find(({ id }) => id === text.id);
  const name = edition ? editionName(edition, book.editions) : text.id;
  if (text.publisher !== undefined)
    lines.push(`${name}の出版社：${edition?.publisher ?? "なし"} → ${text.publisher}`);
  if (text.issuers !== undefined) {
    const before = edition?.issuers?.join("、") || "なし";
    lines.push(`${name}の出版社・発売元：${before} → ${text.issuers.join("、") || "なし"}`);
  }
  if (text.publishedMonth !== undefined)
    lines.push(`${name}の出版年月：${edition?.publishedMonth ?? "なし"} → ${text.publishedMonth}`);
  if (text.label !== undefined)
    lines.push(`${name}の版：${edition?.label ?? "なし"} → ${text.label}`);
  if (text.series !== undefined)
    lines.push(`${name}のシリーズ：${seriesText(edition?.series)} → ${seriesText(text.series)}`);
  if (text.alternates !== undefined) {
    const before = edition?.alternates ?? [];
    const after = text.alternates;
    const isbns = new Set([...before, ...after].map((entry) => entry.isbn));
    for (const isbn of isbns) {
      const from = alternateText(before.find((entry) => entry.isbn === isbn));
      const to = alternateText(after.find((entry) => entry.isbn === isbn));
      if (from !== to) lines.push(`ISBN ${isbn} の照合用の別表記：${from} → ${to}`);
    }
  }
  for (const link of text.predecessors ?? []) {
    if (!edition?.predecessors?.some(({ isbn }) => isbn === link.isbn))
      lines.push(`ISBN ${link.isbn} の旧版：ISBN ${link.previous}（版元ドットコム）`);
  }
}

/**
 * 登録済みの本の書名・著者・出版社・シリーズを、保存する表記にそろえる。案を一覧で見せ、
 * 選んだ本だけを書き換える。ファイル名は変えない。
 */
export class BibliographyReview extends Modal {
  private running: AbortController | undefined;
  private readonly review: Review;
  private readonly activePath: string | undefined;

  constructor(app: App, review: Review, activePath: string | undefined) {
    super(app);
    this.review = review;
    this.activePath = activePath;
  }

  override onOpen(): void {
    this.setTitle("本の表記をそろえる");
    this.renderStart();
  }

  override onClose(): void {
    this.running?.abort();
    this.contentEl.empty();
  }

  private renderStart(): void {
    const content = this.contentEl;
    content.empty();
    content.createEl("p", {
      text: "書名・著者・出版社・シリーズの表記をそろえる案を作ります。案を確かめてから、選んだ本だけを書き換えます。ファイル名は変えません。書名を書き換えた本のファイル名は、「ファイル名を書名に合わせる」で合わせられます。",
    });
    let path = this.activePath;
    if (this.activePath) {
      new Setting(content)
        .setName("開いている本だけを調べる")
        .setDesc(`${this.activePath}。オフにすると書籍フォルダ全体が対象です。`)
        .addToggle((toggle) =>
          toggle.setValue(true).onChange((enabled) => {
            path = enabled ? this.activePath : undefined;
          }),
        );
    } else
      content.createEl("p", {
        text: "書籍フォルダ全体が対象です。1冊だけ調べるには、その本のノートを開いてから実行してください。",
      });
    let predecessors = false;
    new Setting(content)
      .setName("版元ドットコムで旧版のISBNを調べる")
      .setDesc(
        "対象の本のISBNを版元ドットコムに送ります。書名が変わっても別版と分かるよう、書誌に明記された旧版のISBNを記録します。未所持の版は追加しません。",
      )
      .addToggle((toggle) =>
        toggle.setValue(false).onChange((enabled) => {
          predecessors = enabled;
        }),
      );
    let library = false;
    new Setting(content)
      .setName("国立国会図書館サーチで確かめる")
      .setDesc(
        "登録済みの書名と著者は残し、図書館での別表記を照合に使います。巻次・部編名や未登録の著者を補い、出版社・発売元・出版年月・シリーズも照らし合わせます。分類が空欄なら日本十進分類法の番号を入れます。ISBNごとに間をあけて問い合わせるため、混み合うと1冊に数十秒から1分ほどかかることがあります。",
      )
      .addToggle((toggle) =>
        toggle.setValue(false).onChange((value) => {
          library = value;
        }),
      );
    mountNdlCredit(content);
    const status = content.createEl("p", { attr: { role: "status" } });
    new Setting(content).addButton((button) =>
      button
        .setButtonText("案を作る")
        .setCta()
        .onClick(() => {
          button.setDisabled(true);
          void this.propose({ library, predecessors, ...optionalField("path", path) }, status);
        }),
    );
  }

  private async propose(
    sources: Parameters<Review["propose"]>[0],
    status: HTMLElement,
  ): Promise<void> {
    const controller = new AbortController();
    this.running = controller;
    this.contentEl.empty();
    this.contentEl.append(status);
    new Setting(this.contentEl).addButton((button) =>
      button.setButtonText("中止").onClick(() => controller.abort()),
    );
    status.setText("本を確かめています…");
    try {
      const review = await this.review.propose(sources, controller.signal, (done, total) =>
        status.setText(`${total}件中${done}件を確かめました。`),
      );
      this.renderProposals(review, sources.library === true);
    } catch {
      this.renderStart();
      if (!controller.signal.aborted)
        this.contentEl.createEl("p", {
          text: "対象の本を確認できません。書籍フォルダを確認してください。",
        });
    } finally {
      if (this.running === controller) this.running = undefined;
    }
  }

  private renderProposals(review: Proposals, library: boolean): void {
    const {
      proposals,
      titleConflicts,
      failedLookups,
      failedPredecessors,
      conflictingPredecessors,
    } = review;
    const content = this.contentEl;
    content.empty();
    const failed = [
      failedLookups
        ? `国立国会図書館サーチに問い合わせられなかったISBNが${failedLookups}件あります。`
        : "",
      failedPredecessors
        ? `版元ドットコムに問い合わせられなかったISBNが${failedPredecessors}件あります。`
        : "",
      conflictingPredecessors.length
        ? `旧版のISBN ${conflictingPredecessors.join("、")} は複数の本を指すため、案から外しました。「本・版を管理」で版の所属を確認してください。`
        : "",
    ].join("");
    if (titleConflicts.length) {
      content.createEl("p", {
        text: "巻次または部編名が異なるため、次の本の書名は変更しません。",
      });
      for (const { path, title, incoming } of titleConflicts) {
        const row = new Setting(content).setName(path);
        row.descEl.createDiv({ text: `本ページ：${title}` });
        row.descEl.createDiv({ text: `国立国会図書館サーチ：${incoming}` });
      }
    }
    const summary = proposals.length
      ? `${proposals.length}冊に書き換えの案があります。書き換える本を選んでください。`
      : "書き換えの案はありません。";
    content.createEl("p", { text: summary + failed });
    if (library && (proposals.length || titleConflicts.length)) mountNdlCredit(content);
    if (!proposals.length) return;
    const chosen = new Set(proposals);
    for (const proposal of proposals) {
      const row = new Setting(content).setName(`${proposal.book.title}（${proposal.path}）`);
      const lines = row.descEl.createEl("ul");
      for (const line of revisionLines(proposal.book, proposal.revision))
        lines.createEl("li", { text: line });
      row.addToggle((toggle) =>
        toggle.setValue(true).onChange((value) => {
          if (value) chosen.add(proposal);
          else chosen.delete(proposal);
        }),
      );
    }
    const status = content.createEl("p", { attr: { role: "status" } });
    new Setting(content).addButton((button) =>
      button
        .setButtonText("選んだ本を書き換える")
        .setCta()
        .onClick(async () => {
          button.setDisabled(true);
          await this.apply([...chosen], status);
        }),
    );
  }

  private async apply(chosen: Proposals["proposals"], status: HTMLElement): Promise<void> {
    try {
      const { applied, changed, failed } = await this.review.apply(chosen);
      const parts = [`${applied}冊を書き換えました。`];
      if (changed)
        parts.push(`${changed}冊は本ページか旧版の参照先が変わったため、書き換えていません。`);
      if (failed)
        parts.push(`${failed}冊は書き換えられませんでした。編集中でないか確かめてください。`);
      status.setText(parts.join(""));
      new Notice(parts.join(""));
    } catch {
      status.setText("書籍フォルダを確認できません。");
    }
  }
}
