import type { PopupView } from "../extension/popup.ts";
import { required } from "./elements.ts";

type PopupHandlers = Record<"purchase" | "wish" | "open" | "reconcile" | "forget", () => void>;

/**
 * The popup's book heading, status line and action buttons. Releasing a pending purchase cannot be undone, so its
 * button first opens a confirmation in place of itself, which offers to go back as well.
 */
export function popupView(): PopupView & { bind(handlers: PopupHandlers): void } {
  const title = required("#title", HTMLElement);
  const authors = required("#authors", HTMLElement);
  const status = required("#status", HTMLElement);
  const purchase = required("#purchase", HTMLButtonElement);
  const wish = required("#wish", HTMLButtonElement);
  const open = required("#open", HTMLButtonElement);
  const reconcile = required("#reconcile", HTMLButtonElement);
  const forget = required("#forget", HTMLButtonElement);
  const confirmation = required("#forget-confirm", HTMLElement);
  const confirmForget = required("#forget-yes", HTMLButtonElement);
  const keepPending = required("#forget-no", HTMLButtonElement);
  let pending = false;
  const confirming = (shown: boolean) => {
    confirmation.hidden = !shown;
    forget.hidden = shown || !pending;
  };
  return {
    render(controls) {
      // A clamped line keeps its whole text in the tooltip.
      for (const [line, text] of [
        [title, controls.title],
        [authors, controls.authors],
      ] as const) {
        line.textContent = text;
        line.title = text;
        line.hidden = !text;
      }
      purchase.disabled = !controls.canPurchase;
      wish.disabled = !controls.canWish;
      wish.textContent = controls.wishLabel;
      open.disabled = !controls.canOpen;
      open.textContent = controls.openLabel;
      pending = controls.pending;
      reconcile.hidden = !pending;
      reconcile.disabled = forget.disabled = confirmForget.disabled = !pending;
      // A confirmation stays open across a redraw only while there is still something pending to release.
      confirming(pending && !confirmation.hidden);
    },
    say(text) {
      status.textContent = text;
    },
    lock() {
      for (const button of [purchase, wish, open, reconcile, forget, confirmForget])
        button.disabled = true;
    },
    bind(handlers) {
      purchase.addEventListener("click", handlers.purchase);
      wish.addEventListener("click", handlers.wish);
      open.addEventListener("click", handlers.open);
      reconcile.addEventListener("click", handlers.reconcile);
      forget.addEventListener("click", () => {
        confirming(true);
        keepPending.focus();
      });
      keepPending.addEventListener("click", () => {
        confirming(false);
        forget.focus();
      });
      confirmForget.addEventListener("click", () => {
        confirming(false);
        // Both pending buttons disappear once the release is done; keep the keyboard on the status line that reports it.
        status.focus();
        handlers.forget();
      });
    },
  };
}
