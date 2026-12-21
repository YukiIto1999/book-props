import { siteOf, sites } from "@book-props/book-products";

const checkMenuId = "book-props-check";

/** Offers a manual re-check from the page's context menu on product pages. */
export function offerRecheck(recheck: (tabId: number, pageUrl: string) => Promise<void>): void {
  chrome.runtime.onInstalled.addListener(() => {
    chrome.contextMenus.create({
      id: checkMenuId,
      title: "Book Props: 所有と購入希望を再確認",
      contexts: ["page"],
      documentUrlPatterns: sites.flatMap((site) => site.patterns),
    });
  });
  chrome.contextMenus.onClicked.addListener((clicked, tab) => {
    const tabId = tab?.id;
    const { pageUrl } = clicked;
    if (clicked.menuItemId !== checkMenuId || !tabId || !pageUrl || !siteOf(pageUrl)) return;
    void recheck(tabId, pageUrl).catch(() => undefined);
  });
}
