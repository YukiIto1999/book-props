import type { PageReading } from "@book-props/book-products";
import { product, response, type Response } from "@book-props/vault-contract";
import { z } from "zod";
import type { ConnectionStatus, PageAction, PageState, Reply } from "../extension/outcomes.ts";
import { isPageKey } from "../extension/page-key.ts";

// Messages exchanged between the extension's contexts over chrome.runtime and chrome.tabs messaging.
// An action on the page's book names the page the popup showed, as `inspect` gave it.
export type PopupMessage =
  | { kind: "inspect" | "reconcile" | "forget" }
  | { kind: PageAction; page: string };
export type OptionsMessage = { kind: "status" | "disconnect" } | { kind: "pair"; grantId: string };
// A content script asks for consent with `consent` before it reads its page, and sends `unmark` only after it checked a book.
// The worker answers `check` with a reply, or with `noBook` once it has taken away the tab's mark for a reading that shows no book.
export type PageMessage = { kind: "check"; reading: PageReading } | { kind: "consent" | "unmark" };
export const noBook = { kind: "noBook" } as const;
// `reading` asks a tab what its page shows. `consent` only says that consent changed; the page asks again rather
// than trusting an order of notices.
export type TabMessage =
  | { kind: "reading" }
  | { kind: "show"; url: string; reply: Reply }
  | { kind: "consent" };

// Within a heading, the title and each statement, added work and imprint are bounded as the Vault bounds a title.
const headingText = product.shape.title.unwrap();
const headingTexts = z.array(headingText).max(32);
// A store may write what someone did without saying who, so a credit's name may be empty, or everyone in one line.
const credit = z.strictObject({
  name: z.string().max(4096),
  role: headingText.exactOptional(),
  inverted: z.literal(true).exactOptional(),
});
/**
 * A product page as its content script reads it. The facts are bounded as the Vault bounds a product's; the worker
 * makes the title and label of the heading, and the authors of the credits.
 */
export const pageReading = product.omit({ title: true, label: true, authors: true }).extend({
  credits: z.array(credit).max(1024),
  isbns: product.shape.isbns.unwrap(),
  heading: z.strictObject({
    title: headingText,
    statements: headingTexts,
    works: headingTexts,
    imprints: headingTexts,
  }),
});

// Reads one field of a runtime message or stored record without trusting its shape.
export function messageField(message: unknown, key: string): unknown {
  return typeof message === "object" && message !== null ? Reflect.get(message, key) : undefined;
}

export function decodeResponse(value: unknown, fallback: Response): Reply {
  const kind = messageField(value, "kind");
  if (
    kind === "forgotten" ||
    kind === "scopeMismatch" ||
    kind === "manualCheck" ||
    kind === "consentRequired" ||
    kind === "pageChanged"
  )
    return { kind };
  const parsed = response.safeParse(value);
  return parsed.success ? parsed.data : fallback;
}

// Of a book, a page state carries only its title and authors.
const bookHeading = product.pick({ title: true, authors: true });

export function decodePageState(value: unknown): PageState | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const book = bookHeading.safeParse(messageField(value, "book"));
  const page = messageField(value, "page");
  return {
    supported: messageField(value, "supported") === true,
    ...(book.success ? { book: book.data } : {}),
    ...(isPageKey(page) ? { page } : {}),
    pending: messageField(value, "pending") === true,
    reply: decodeResponse(messageField(value, "reply"), { kind: "unavailable" }),
  };
}

export function decodeConnectionStatus(value: unknown): ConnectionStatus {
  const configured = messageField(value, "configured");
  const state = messageField(value, "state");
  return {
    configured: typeof configured === "string" ? configured : undefined,
    state:
      state === "paired" || state === "unpaired" || state === "consentRequired" ? state : "unknown",
  };
}

/** The worker's answer to whether the user consented; anything else counts as no consent. */
export function decodeConsent(answer: unknown): boolean {
  return messageField(answer, "given") === true;
}
