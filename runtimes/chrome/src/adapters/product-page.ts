import { extractProduct, siteOf } from "@book-props/book-products";
import { product } from "@book-props/vault-contract";
import type { PageChanges, ProductPage } from "../extension/page-watch.ts";

// Watch the same parts of the page the site's extractor uses, not every redraw or our own toast.
function productParts(url: string): string | undefined {
  switch (siteOf(url)) {
    case "amazon":
      return '#productTitle, #bylineInfo, #detailBullets_feature_div, [id^="rpi-attribute-book_details"]';
    case "rakuten":
      return 'h1[itemprop="name"], li.productInfo';
    case "valuebooks":
    case "bookoff":
      return 'script[type="application/ld+json"], link[rel~="canonical"], .productInformation__title, .productDetail__table';
  }
}

// Mutation targets and children belong to the content script's own document.
const isElement = (node: Node): node is Element => node instanceof Element;

function containsProduct(nodes: NodeList, parts: string): boolean {
  for (const node of nodes) {
    if (!isElement(node)) continue;
    if (node.matches(parts) || (node.childElementCount && node.querySelector(parts))) return true;
  }
  return false;
}

function changesProduct(event: MutationRecord, parts: string): boolean {
  const target = isElement(event.target) ? event.target : event.target.parentElement;
  if (event.type === "attributes") {
    if (target?.localName === "script") {
      return event.oldValue === "application/ld+json" || target.matches(parts);
    }
    if (target?.localName !== "link") return false;
    if (event.attributeName === "rel" && event.oldValue?.split(/\s+/).includes("canonical")) {
      return true;
    }
    return target.matches(parts);
  }
  if (target?.closest(parts)) return true;
  // Replacing the entire product reports its parent, which needn't be a product node itself.
  return (
    event.type === "childList" &&
    (containsProduct(event.addedNodes, parts) || containsProduct(event.removedNodes, parts))
  );
}

/** The document the content script runs in. */
export const productPage: ProductPage = {
  url: () => location.href,
  // Only schema-valid evidence leaves the page; anything else counts as an unidentified book.
  product() {
    const parsed = product.safeParse(extractProduct(document));
    return parsed.success ? parsed.data : undefined;
  },
};

/** Calls `changed` when the page navigates within itself or redraws its product details, until stopped. */
export const watchProductPage: PageChanges = (changed) => {
  let lastUrl = location.href;
  let parts = productParts(lastUrl);
  const navigated = () => {
    lastUrl = location.href;
    parts = productParts(lastUrl);
    changed();
  };
  const watch = new MutationObserver((events) => {
    if (location.href !== lastUrl) return navigated();
    const selector = parts;
    if (selector && events.some((event) => changesProduct(event, selector))) changed();
  });
  // JSON-LD often lives in the head. Text.data changes target a Text node, not the script.
  const site = siteOf(lastUrl);
  const observeMetadata = site === "bookoff" || site === "valuebooks";
  watch.observe(document, {
    childList: true,
    characterData: true,
    subtree: true,
    ...(observeMetadata
      ? { attributeFilter: ["href", "type", "rel"], attributeOldValue: true }
      : {}),
  });
  window.addEventListener("popstate", navigated);
  return () => {
    watch.disconnect();
    window.removeEventListener("popstate", navigated);
  };
};

/**
 * Calls `hidden` whenever the page is left and `restored` when the back-forward cache brings it back.
 * A cached page misses the worker's notices, so it must not keep acting on what it knew before.
 */
export function followPageLifecycle(hidden: () => void, restored: () => void): void {
  window.addEventListener("pagehide", hidden);
  window.addEventListener("pageshow", (event) => {
    if (event.persisted) restored();
  });
}
