import assert from "node:assert/strict";
import test from "node:test";
import { watchProductPage } from "../src/adapters/product-page.ts";

// Elements that match the selector forms a store's parts use: `#id` and `[id^="prefix"]`.
class FakeElement {
  constructor(localName, attributes = {}, parentElement = null) {
    this.localName = localName;
    this.attributes = attributes;
    this.parentElement = parentElement;
  }
  matches(selector) {
    return selector.split(",").some((part) => {
      const simple = part.trim();
      const id = /^#([\w-]+)$/.exec(simple)?.[1];
      if (id) return this.attributes.id === id;
      const prefix = /^\[id\^="([^"]+)"\]$/.exec(simple)?.[1];
      if (prefix) return this.attributes.id?.startsWith(prefix) ?? false;
      throw new Error(`unsupported selector ${simple}`);
    });
  }
  closest(selector) {
    for (let element = this; element; element = element.parentElement) {
      if (element.matches(selector)) return element;
    }
    return null;
  }
}

/** An Amazon page whose redraws the test reports as Chrome would, through the attributes observed. */
function amazonPage() {
  const observers = [];
  const saved = {};
  const globals = {
    Element: FakeElement,
    location: { href: "https://www.amazon.co.jp/dp/B0BWH4X4LJ" },
    document: {},
    window: { addEventListener() {}, removeEventListener() {} },
    MutationObserver: class {
      constructor(callback) {
        this.callback = callback;
        observers.push(this);
      }
      observe(_target, options) {
        this.options = options;
      }
      disconnect() {
        this.options = undefined;
      }
    },
  };
  for (const [name, value] of Object.entries(globals)) {
    saved[name] = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  }
  const restore = () => {
    for (const [name, descriptor] of Object.entries(saved)) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor);
      else delete globalThis[name];
    }
  };
  const report = (record) => {
    for (const observer of observers) {
      const filter = observer.options?.attributeFilter;
      if (!observer.options) continue;
      if (record.type === "attributes" && filter && !filter.includes(record.attributeName))
        continue;
      observer.callback([record]);
    }
  };
  return { report, restore };
}

// The format selector of the page, and a recommendation that shares its markup.
const body = new FakeElement("body");
const row = new FakeElement("div", { id: "inline-twister-row-media_format" }, body);
const list = new FakeElement("ul", {}, row);
const paper = new FakeElement("li", { "data-asin": "4041130662" }, list);
const radio = new FakeElement("input", { role: "radio", "aria-checked": "false" }, paper);
const carousel = new FakeElement("div", { id: "sims-carousel" }, body);
const recommended = new FakeElement("li", { "data-asin": "4041101735" }, carousel);
const recommendedRadio = new FakeElement("input", { "aria-checked": "false" }, recommended);

const attribute = (target, attributeName, oldValue) => ({
  type: "attributes",
  target,
  attributeName,
  oldValue,
});

void test("a redraw of the format selector re-reads the product, and a recommendation's does not", () => {
  const page = amazonPage();
  let changes = 0;
  const stop = watchProductPage(() => changes++);
  try {
    const seen = (record) => {
      const before = changes;
      page.report(record);
      return changes - before;
    };
    // Switching the checked format, or the ASIN a choice names, may show another edition.
    assert.equal(seen(attribute(radio, "aria-checked", "true")), 1);
    assert.equal(seen(attribute(paper, "data-asin", "B0BWH4X4LJ")), 1);
    assert.equal(seen({ type: "childList", target: list, addedNodes: [], removedNodes: [] }), 1);
    assert.equal(seen({ type: "childList", target: body, addedNodes: [row], removedNodes: [] }), 1);
    assert.equal(seen(attribute(recommendedRadio, "aria-checked", "true")), 0);
    assert.equal(seen(attribute(recommended, "data-asin", "4041119049")), 0);
  } finally {
    stop();
    page.restore();
  }
});
