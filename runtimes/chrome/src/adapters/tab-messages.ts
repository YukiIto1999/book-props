import { siteOf } from "@book-props/book-products";
import type { FollowPage } from "../extension/badge.ts";
import type { PageAnswer } from "../extension/outcomes.ts";
import type { PageTabs } from "../extension/worker-operations.ts";
import { readPage } from "./page-reading.ts";
import { messageField, type TabMessage } from "./wire.ts";

// Only the content script in a tab's top frame speaks for its page.
const topFrame = { frameId: 0 };

// The tab only reads its page; the book it shows is read here.
async function askTab(tabId: number): Promise<PageAnswer> {
  const answer: unknown = await chrome.tabs.sendMessage(
    tabId,
    { kind: "reading" } satisfies TabMessage,
    topFrame,
  );
  const url = messageField(answer, "url");
  const book = await readPage(messageField(answer, "reading"));
  return {
    ...(book ? { product: book } : {}),
    ...(typeof url === "string" && siteOf(url) ? { url } : {}),
  };
}

/**
 * Follows a page through a port to its content script, which closes when the document goes away. A tab's "loading"
 * status cannot tell: Chrome also reports it when a page only updates its history, as Amazon's product pages do.
 */
export const followPage: FollowPage = (tabId, documentId, left) => {
  const port = chrome.tabs.connect(tabId, documentId === undefined ? topFrame : { documentId });
  port.onDisconnect.addListener(() => {
    // A tab without a content script refuses the port; reading the refusal keeps it off the extension's error list.
    void chrome.runtime.lastError;
    left();
  });
  return () => port.disconnect();
};

/** Reaches product page content scripts from the worker. */
export const pageTabs: PageTabs = {
  async active() {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    const tabId = tab?.id;
    if (tabId === undefined) return {};
    try {
      return { tabId, ...(await askTab(tabId)) };
    } catch {
      return { tabId };
    }
  },
  inTab: askTab,
  async show(tabId, url, reply) {
    await chrome.tabs.sendMessage(
      tabId,
      { kind: "show", url, reply } satisfies TabMessage,
      topFrame,
    );
  },
  // Tabs without a content script reject the message, which only means there is nobody to tell.
  async consentChanged() {
    const tabs = await chrome.tabs.query({});
    await Promise.allSettled(
      tabs.flatMap(({ id }) =>
        id ? [chrome.tabs.sendMessage(id, { kind: "consent" } satisfies TabMessage, topFrame)] : [],
      ),
    );
  },
};
