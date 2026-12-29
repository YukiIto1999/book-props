import type { Reply } from "./outcomes.ts";
import { statusLabel } from "./status.ts";

/** What the dot on a tab's toolbar icon says about the book its page shows. */
export type BadgeTone = "owned" | "ownedUnconfirmed" | "wanted" | "unchecked";
/** A tab's dot and the tooltip that spells it out. */
export type Badge = { tone: BadgeTone; title: string };
/** Draws a tab's toolbar icon; without a badge, the plain icon and title. */
export type ToolbarIcon = {
  show(tabId: number, badge: Badge | undefined): Promise<void>;
  /** Restores the plain icon on every tab. */
  clearAll(): Promise<void>;
};

/**
 * Follows the page a tab shows, or the document named by `documentId`, and calls `left` once it is gone, even if it
 * already is. Returns how to stop.
 */
export type FollowPage = (
  tabId: number,
  documentId: string | undefined,
  left: () => void,
) => () => void;

/**
 * The dot for a checked book: ownership before a wish, and none when the book is neither owned nor wanted.
 * A book that could not be determined is grey, even when a book it may be is owned or wanted.
 */
export function badgeFor(reply: Reply): Badge | undefined {
  const tone = toneOf(reply);
  return tone && { tone, title: `Book Props：${statusLabel(reply, true)}` };
}

function toneOf(reply: Reply): BadgeTone | undefined {
  // Without consent nothing was read, so there is nothing to mark.
  if (reply.kind === "consentRequired") return undefined;
  if (reply.kind !== "observed") return "unchecked";
  switch (reply.ownership) {
    case "sameEdition":
      return "owned";
    case "otherEdition":
    case "unknownEdition":
      return "ownedUnconfirmed";
    case "unowned":
      return reply.wanted || reply.otherWanted || reply.unknownWish || reply.unspecifiedWish
        ? "wanted"
        : undefined;
    case "undetermined":
      return "unchecked";
  }
}

/** A tab's turn to be marked: `mark` draws the answer only while `current`, that is, while nothing newer claimed the tab. */
export type BadgeClaim = {
  current(): boolean;
  mark(reply: Reply | undefined): Promise<void>;
};

/**
 * Keeps each tab's dot on the newest thing known about its page. Every check and clear claims the tab in turn, and
 * a result arriving after a newer claim, or after the tab left the page, is dropped, so a slow answer cannot mark
 * another page. The dot already drawn needs no clearing then: the browser resets a tab's icon when it shows another
 * document. Drawing never fails the check it follows: a tab that closed meanwhile has no icon to draw.
 */
export class TabBadges {
  private readonly icon: ToolbarIcon;
  private readonly follow: FollowPage;
  // The newest claim on each tab, by how to stop following its page.
  private readonly latest = new Map<number, () => void>();
  private drawing: Promise<void> = Promise.resolve();

  constructor(icon: ToolbarIcon, follow: FollowPage) {
    this.icon = icon;
    this.follow = follow;
  }

  /** Claims the tab for a check or change of the page it shows, or of the document named by `documentId`. */
  claim(tabId: number, documentId?: string): BadgeClaim {
    let live = true;
    const current = (): boolean => live;
    const drop = (): void => {
      live = false;
    };
    this.latest.get(tabId)?.();
    const unfollow = this.follow(tabId, documentId, drop);
    this.latest.set(tabId, () => {
      drop();
      unfollow();
    });
    return {
      current,
      mark: (reply) => this.draw(current, () => this.icon.show(tabId, reply && badgeFor(reply))),
    };
  }

  /** Removes the tab's dot, and drops an answer still on its way to it. */
  clear = (tabId: number): Promise<void> => {
    this.release(tabId);
    // A check that claims the tab before this is drawn is drawn after it.
    return this.draw(
      () => true,
      () => this.icon.show(tabId, undefined),
    );
  };

  /** Removes every dot, and drops every answer still on its way. */
  clearAll = (): Promise<void> => {
    for (const tabId of this.latest.keys()) this.release(tabId);
    return this.draw(
      () => true,
      () => this.icon.clearAll(),
    );
  };

  private release(tabId: number): void {
    this.latest.get(tabId)?.();
    this.latest.delete(tabId);
  }

  // Draws one at a time and decides at drawing time, so that the last drawing is the newest claim's.
  private draw(current: () => boolean, paint: () => Promise<void>): Promise<void> {
    const drawn = this.drawing.then(() => (current() ? paint() : undefined)).catch(() => undefined);
    this.drawing = drawn;
    return drawn;
  }
}
