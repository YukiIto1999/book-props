import type { Response } from "@book-props/vault-contract";
import type { ConnectionFolder } from "./options.ts";
import type { PageAction, PageState, Reply } from "./outcomes.ts";
import { statusLabel } from "./status.ts";

export type PopupAction = PageAction | "reconcile" | "forget";
/** The popup's requests to the worker about the active tab. */
export type PopupRequests = {
  /** The active tab's state; undefined when the worker cannot answer. */
  inspect(): Promise<PageState | undefined>;
  /**
   * Asks for an action on the page named `page`, as `inspect` gave it; the pending purchase's actions ignore it.
   * Throws when the worker cannot be reached; an unreadable answer becomes `failure`.
   */
  request(action: PopupAction, page: string, failure: Response): Promise<Reply>;
};
type PopupControls = {
  canPurchase: boolean;
  canWish: boolean;
  canOpen: boolean;
  wishLabel: string;
  openLabel: string;
  pending: boolean;
  /** The open book's title, and its authors in one line; empty when the page gave none or shows no book. */
  title: string;
  authors: string;
};
export type PopupView = {
  render(controls: PopupControls): void;
  say(text: string): void;
  /** Disables every action while one runs. */
  lock(): void;
};

/** Decides what the popup offers for the active tab, and runs one action at a time. */
export class Popup {
  private readonly requests: PopupRequests;
  private readonly folder: Pick<ConnectionFolder, "permission">;
  private readonly view: PopupView;
  private wishAction: "setWish" | "clearWish" | undefined;
  // The page the popup shows, so that the worker acts only while the tab still shows it.
  private page = "";
  private busy = false;

  constructor(
    requests: PopupRequests,
    folder: Pick<ConnectionFolder, "permission">,
    view: PopupView,
  ) {
    this.requests = requests;
    this.folder = folder;
    this.view = view;
  }

  refresh = async (outcome?: Reply): Promise<void> => {
    const state = await this.requests.inspect();
    // A no-op reports a snapshot. Use the newer inspection for both the label and the action.
    const message = outcome && outcome.kind !== "observed" ? statusLabel(outcome, true) : "";
    if (!state) {
      this.view.lock();
      this.wishAction = undefined;
      const failure = "確認不可\n拡張を開き直してください。";
      this.view.say(message ? `${message}\n${failure}` : failure);
      return;
    }
    this.render(state);
    if (state.reply.kind === "consentRequired")
      return this.view.say(statusLabel(state.reply, true));
    if (message && outcome?.kind !== "saved" && outcome?.kind !== "replayed")
      return this.view.say(message);
    const current = await this.stateText(state);
    this.view.say(message ? `${message}\n${current}` : current);
  };

  private render(state: PageState): void {
    const { reply, book } = state;
    this.page = state.page ?? "";
    // Before consent the worker read nothing, so no action is offered and the popup only points to the disclosure.
    const agreed = reply.kind !== "consentRequired";
    const canSend = Boolean(book) && reply.kind === "observed";
    this.wishAction =
      !canSend || reply.ownership === "sameEdition"
        ? undefined
        : reply.wanted
          ? "clearWish"
          : "setWish";
    const shown = agreed ? book : undefined;
    this.view.render({
      canPurchase: canSend && !state.pending,
      canWish: this.wishAction !== undefined,
      canOpen: agreed,
      wishLabel: this.wishAction === "clearWish" ? "購入希望を解除" : "欲しい本に追加",
      openLabel: reply.kind === "unreadable" ? "Obsidianで記録を確認" : "Obsidianで開く",
      pending: agreed && state.pending,
      title: shown?.title ?? "",
      authors: shown?.authors?.join("、") ?? "",
    });
  }

  act = async (action: PopupAction): Promise<void> => {
    if (this.busy) return;
    this.busy = true;
    this.view.lock();
    // A purchase whose reply is lost may still have been saved, so it stays unknown rather than unavailable.
    const failure: Response = action === "purchase" ? { kind: "unknown" } : { kind: "unavailable" };
    try {
      const outcome = await this.requests
        .request(action, this.page, failure)
        .catch((): Reply => failure);
      await this.refresh(outcome);
    } finally {
      this.busy = false;
    }
  };

  toggleWish = async (): Promise<void> => {
    if (this.wishAction) await this.act(this.wishAction);
  };

  private async stateText(state: PageState): Promise<string> {
    if (state.pending) return statusLabel({ kind: "unknown" }, true);
    // A one-time folder grant ends with the browser, an extension reload, or the last extension page, and the extension cannot pair again until the user allows it.
    const blocked = state.reply.kind === "unavailable" || state.reply.kind === "unauthorized";
    if (blocked && (await this.folder.permission().catch(() => undefined)) === "prompt")
      return "確認不可\n接続用フォルダの許可が切れています。「接続設定・対応サイト」を開いて許可してください。";
    if (state.book) return statusLabel(state.reply, true);
    return state.supported
      ? "判定不能\n書誌を確認できません。Obsidianで本を指定してください。"
      : "このページは対象外です。Obsidianで本を指定できます。";
  }
}
