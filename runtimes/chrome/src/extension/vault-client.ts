import type { Product, Request, Response } from "@book-props/vault-contract";
import type { BookChange, ConnectionStatus, Reply } from "./outcomes.ts";
import { PendingPurchases, type PendingStore } from "./pending-purchase.ts";
import { VaultSession, type Exchange, type Grants, type SessionStore } from "./vault-session.ts";

export type VaultPorts = {
  exchange: Exchange;
  grants: Grants;
  sessions: SessionStore;
  pending: PendingStore;
};

/** The requests the extension makes of the paired Vault, each under the current session. */
export class VaultClient {
  private readonly session: VaultSession;
  private readonly purchases: PendingPurchases;

  constructor({ exchange, grants, sessions, pending }: VaultPorts) {
    this.session = new VaultSession(exchange, grants, sessions);
    this.purchases = new PendingPurchases(this.session, pending);
  }

  // Purchases and their read-only checks must go through PendingPurchases.
  send = async (request: Extract<Request, { action: "inspect" | "open" }>): Promise<Response> => {
    const ready = await this.session.forProduct(request.product);
    if ("kind" in ready) return ready;
    return this.session.authorized(ready.current, { ...request, product: ready.product });
  };

  /** Changes a book, then opens its note when the Vault needs the user to pick the book or edition. */
  changeBook = async (kind: BookChange, book: Product): Promise<Response> => {
    const ready = await this.session.forProduct(book);
    if ("kind" in ready) return ready;
    const { current, product } = ready;
    const outcome =
      kind === "purchase"
        ? await this.purchases.record(product, current)
        : await this.session.authorized(current, { action: kind, product });
    if (outcome.kind === "needsInput" && !current.signal.aborted)
      await this.session.authorized(current, { action: "open", product, intent: kind });
    return outcome;
  };

  hasPending = (): Promise<boolean> => this.purchases.has();
  forgetPending = (): Promise<Reply> => this.purchases.forget();
  reconcilePending = (): Promise<Reply> => this.purchases.reconcile();
  connectionStatus = (): Promise<ConnectionStatus> => this.session.status();
  pair = (id: string): Promise<Response> => this.session.pair(id);
  disconnect = (): Promise<Response> => this.session.disconnect();
}
