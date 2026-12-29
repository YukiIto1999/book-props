import { siteOf } from "@book-props/book-products";
import { unavailable, type BookChange } from "../extension/outcomes.ts";
import { isPageKey } from "../extension/page-key.ts";
import type { WorkerOperations } from "../extension/worker-operations.ts";
import { readPage } from "./page-reading.ts";
import { messageField, noBook } from "./wire.ts";

function isBookChange(kind: string): kind is BookChange {
  return kind === "purchase" || kind === "setWish" || kind === "clearWish";
}

// Content scripts are trusted only in the top frame of a supported product page.
function isProductPage(sender: chrome.runtime.MessageSender): boolean {
  return Boolean(sender.tab && sender.url && siteOf(sender.url) && sender.frameId === 0);
}

async function productPageRequest(
  operations: WorkerOperations,
  tabId: number,
  documentId: string | undefined,
  kind: string,
  message: unknown,
): Promise<unknown> {
  if (kind !== "check") return unavailable;
  const book = await readPage(messageField(message, "reading"));
  if (book) return operations.check(book, tabId, documentId);
  // A mark for what the page showed before no longer applies.
  await operations.unmark(tabId);
  return noBook;
}

async function optionsRequest(
  operations: WorkerOperations,
  kind: string,
  message: unknown,
): Promise<unknown> {
  if (kind === "status") return operations.status();
  if (kind === "disconnect") return operations.disconnect();
  if (kind !== "pair") return unavailable;
  const grantId = messageField(message, "grantId");
  return typeof grantId === "string" ? operations.pair(grantId) : { kind: "invalidRequest" };
}

// A book action names the page the popup showed; a missing or malformed name counts as a page that changed.
async function popupRequest(
  operations: WorkerOperations,
  kind: string,
  message: unknown,
): Promise<unknown> {
  if (kind === "reconcile") return operations.reconcile();
  if (kind === "forget") return operations.forget();
  if (kind === "inspect") return operations.inspect();
  const field = messageField(message, "page");
  const page = isPageKey(field) ? field : undefined;
  if (kind === "open") return operations.open(page);
  return isBookChange(kind) ? operations.change(kind, page) : unavailable;
}

// The sender decides which operations a message may reach; the payload's own claims never do.
async function receive(
  operations: WorkerOperations,
  message: unknown,
  sender: chrome.runtime.MessageSender,
): Promise<unknown> {
  const kind = messageField(message, "kind");
  if (sender.id !== chrome.runtime.id || typeof kind !== "string") return unavailable;
  const tabId = sender.frameId === 0 ? sender.tab?.id : undefined;
  // A content script asks before it reads anything, even on a page that may navigate within itself to a product.
  if (kind === "consent" && tabId !== undefined) return { given: await operations.consented() };
  // A page that moved within itself off its product may only take its own tab's mark away.
  if (kind === "unmark" && tabId !== undefined) return operations.unmark(tabId);
  if (isProductPage(sender) && tabId !== undefined)
    return productPageRequest(operations, tabId, sender.documentId, kind, message);
  if (sender.url === chrome.runtime.getURL("options.html"))
    return optionsRequest(operations, kind, message);
  if (sender.url === chrome.runtime.getURL("popup.html"))
    return popupRequest(operations, kind, message);
  return unavailable;
}

/** Answers the extension's pages and content scripts in the worker. */
export function answerPages(operations: WorkerOperations): void {
  chrome.runtime.onMessage.addListener((message: unknown, sender, respond) => {
    void receive(operations, message, sender).then(respond, () => respond(unavailable));
    return true;
  });
}
