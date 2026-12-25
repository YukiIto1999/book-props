import { siteOf } from "@book-props/book-products";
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
