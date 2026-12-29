import { unavailable, type Reply } from "../extension/outcomes.ts";
import type { PageDescription, PageWorker } from "../extension/page-watch.ts";
import { decodeConsent, decodeResponse, messageField, noBook, type PageMessage } from "./wire.ts";

/** Reaches the worker from a product page's content script. */
export const pageWorker: PageWorker = {
  async consented() {
    const answer: unknown = await chrome.runtime.sendMessage({
      kind: "consent",
    } satisfies PageMessage);
    return decodeConsent(answer);
  },
  async check(reading) {
    const reply: unknown = await chrome.runtime.sendMessage({
      kind: "check",
      reading,
    } satisfies PageMessage);
    return messageField(reply, "kind") === noBook.kind
      ? undefined
      : decodeResponse(reply, unavailable);
  },
  async unmark() {
    await chrome.runtime.sendMessage({ kind: "unmark" } satisfies PageMessage);
  },
};

/** Answers the worker's messages to this tab: what it shows, a re-check result to show, and that consent changed. */
export function answerWorker(page: {
  describe(): PageDescription;
  showRecheck(url: string, reply: Reply): void;
  refresh(): Promise<void>;
}): void {
  // The worker's port to this page carries nothing: it only has to be accepted, and closes with the document.
  chrome.runtime.onConnect.addListener(() => undefined);
  chrome.runtime.onMessage.addListener((message: unknown, sender, reply) => {
    if (sender.id !== chrome.runtime.id) return;
    const kind = messageField(message, "kind");
    const url = messageField(message, "url");
    if (kind === "reading") reply(page.describe());
    else if (kind === "consent") void page.refresh();
    else if (kind === "show" && typeof url === "string")
      page.showRecheck(url, decodeResponse(messageField(message, "reply"), unavailable));
  });
}
