import { siteOf, type PageReading } from "@book-props/book-products";
import { unavailable, type Reply } from "./outcomes.ts";
import { statusLabel } from "./status.ts";

/**
 * The page the content script runs in. The page only reads what it shows; the worker reads the edition, because a
 * product page's CSP may forbid compiling the Wasm reader in its content scripts.
 */
export type ProductPage = {
  url(): string;
  /** The schema-valid reading of the book the page shows, if any. */
  read(): PageReading | undefined;
};
/** What a page tells the worker it shows: its URL when it is a product page, and the reading of its book. */
export type PageDescription = { url?: string; reading?: PageReading };
/** The worker as a product page reaches it; each call throws when the worker cannot be reached. */
export type PageWorker = {
  /** Whether the user consents now. */
  consented(): Promise<boolean>;
  /**
   * Asks about the book a reading shows, and has the tab's toolbar icon marked with the answer. Undefined means the
   * reading shows no book after all, and the worker has taken the tab's mark away.
   */
  check(reading: PageReading): Promise<Reply | undefined>;
  /** Removes the tab's mark, because the page no longer shows the book it checked. */
  unmark(): Promise<void>;
};
export type Toast = { show(text: string, duration: number): void; clear(): void };
/** Starts calling `changed` whenever the page may show another book, and returns how to stop. */
export type PageChanges = (changed: () => void) => () => void;

// Product pages redraw in bursts; one check covers the whole burst.
const settleDelay = 375;

/** Checks the book on a product page once its details settle, and shows the answer as a toast; reads nothing until the user consents. */
export class PageWatch {
  private readonly page: ProductPage;
  private readonly worker: PageWorker;
  private readonly toast: Toast;
  private readonly changes: PageChanges;
  private last = "";
  private check = 0;
  // Whether the tab may carry a mark for a book this page checked.
  private marked = false;
  private scheduled = false;
  private reading = false;
  private asked = 0;
  private stopWatching: () => void = () => undefined;

  constructor(page: ProductPage, worker: PageWorker, toast: Toast, changes: PageChanges) {
    this.page = page;
    this.worker = worker;
    this.toast = toast;
    this.changes = changes;
  }

  /**
   * Asks again whether the user consents, at start and after each change, and follows only the newest answer:
   * an older answer that a withdrawal overtook must not restart reading. An unreachable worker counts as no consent.
   */
  refresh = async (): Promise<void> => {
    const ticket = ++this.asked;
    const given = await this.worker.consented().catch(() => false);
    if (ticket === this.asked) this.follow(given);
  };

  /** Stops reading while the page is hidden, and drops any answer still on its way, until `refresh` asks again. */
  suspend = (): void => {
    this.asked++;
    this.follow(false);
  };

  // When reading stops, the worker clears the marks itself: on withdrawal for every tab, and on leaving for this one.
  private follow(given: boolean): void {
    if (given === this.reading) return;
    this.reading = given;
    if (given) {
      this.stopWatching = this.changes(this.schedule);
      // The initial page is already available. Coalesce only subsequent redraws.
      void this.lookup();
      return;
    }
    this.stopWatching();
    this.check++;
    this.last = "";
    this.marked = false;
    this.toast.clear();
  }

  schedule = (): void => {
    if (!this.reading || this.scheduled) return;
    this.scheduled = true;
    window.setTimeout(() => {
      this.scheduled = false;
      if (this.reading) void this.lookup();
    }, settleDelay);
  };

  describe = (): PageDescription => {
    if (!this.reading) return {};
    const url = this.page.url();
    const shown = this.page.read();
    return { ...(siteOf(url) ? { url } : {}), ...(shown ? { reading: shown } : {}) };
  };

  /** Shows a re-check the user asked for, unless the tab has moved on to another page. */
  showRecheck = (url: string, reply: Reply): void => {
    if (!this.reading || url !== this.page.url()) return;
    this.check++;
    this.show(reply, true);
  };

  private show(reply: Reply, manual: boolean): void {
    const text = statusLabel(reply, manual);
    if (text) this.toast.show(text, manual ? 6500 : 4500);
  }

  private async lookup(): Promise<void> {
    const url = this.page.url();
    const shown = siteOf(url) ? this.page.read() : undefined;
    const key = shown ? JSON.stringify([url, shown]) : "";
    if (key === this.last) return;
    this.last = key;
    const check = ++this.check;
    this.toast.clear();
    if (!shown) {
      // The page moved within itself away from the book it checked, so its mark no longer applies.
      if (this.marked) void this.worker.unmark().catch(() => undefined);
      this.marked = false;
      return;
    }
    this.marked = true;
    const reply = await this.worker.check(shown).catch((): Reply => unavailable);
    if (this.check !== check) return;
    if (!reply) this.marked = false;
    else if (this.page.url() === url) this.show(reply, false);
  }
}
