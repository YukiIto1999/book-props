import { extractProduct, productParts } from "@book-props/book-products";
import { product } from "@book-props/vault-contract";
import type { PageChanges, ProductPage } from "../extension/page-watch.ts";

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
    if (target?.localName !== "link") return Boolean(target?.closest(parts));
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
  // Watch the same parts of the page the site's extractor uses, not every redraw or our own toast.
  let parts = productParts(lastUrl);
  const watch = new MutationObserver((events) => {
    if (location.href !== lastUrl) return navigated();
    const selector = parts?.selector;
    if (selector && events.some((event) => changesProduct(event, selector))) changed();
  });
  const observe = () => {
    const attributes = parts?.attributes;
    watch.observe(document, {
      childList: true,
      characterData: true,
      subtree: true,
      ...(attributes ? { attributeFilter: [...attributes], attributeOldValue: true } : {}),
    });
  };
  function navigated() {
    lastUrl = location.href;
    const previousAttributes = parts?.attributes;
    parts = productParts(lastUrl);
    if (parts?.attributes !== previousAttributes) observe();
    changed();
  }
  observe();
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
