import type { ConnectionCard, Product, Request, Response } from "@book-props/vault-contract";
import { unavailable, unknownOutcome, type ConnectionStatus } from "./outcomes.ts";

/** Where the plugin listens and the certificate anchor it must present. */
export type VaultPeer = { origin: string; anchor: string };
/** Only "unsent" rules out delivery. Undefined means the request may have arrived without a valid reply. */
export type ExchangeResult = Response | "unsent" | undefined;
/** Sends one request. A read may offer the book-evidence contract. */
export type Exchange = (
  peer: VaultPeer,
  request: Request,
  token?: string,
  signal?: AbortSignal,
  bookEvidence?: boolean,
) => Promise<ExchangeResult>;
/** The session credential the plugin issued for one Vault and book folder. */
export type Connection = VaultPeer & { token: string; expiresAt: number; scope: string };
export type LiveConnection = Connection & { signal: AbortSignal };
/** Keeps the session credential for the browser session only. */
export type SessionStore = {
  read(): Promise<Connection | undefined>;
  write(connection: Connection): Promise<void>;
  /** Drops the credential only while it is still `token`, and tells whether it did. */
  forget(token: string): Promise<boolean>;
  clear(): Promise<void>;
};
type Binding = Pick<ConnectionCard, "origin" | "scope" | "grantId">;
/** The connection folder the user chose, bound to the card it held when chosen. */
export type Grant = {
  binding: Binding;
  read(): Promise<ConnectionCard | undefined>;
  prove(anchor: string): Promise<string>;
};
export type Grants = {
  read(): Promise<Grant | undefined>;
  selected(id: string): Promise<Grant | undefined>;
  commit(id: string): Promise<boolean>;
  forget(): Promise<void>;
};

/** Pairs with the plugin through the connection folder and keeps one session credential alive. */
export class VaultSession {
  private readonly exchange: Exchange;
  private readonly grants: Grants;
  private readonly store: SessionStore;
  private changes: Promise<unknown> = Promise.resolve();
  // Aborted whenever the credential is replaced or dropped, so requests made with it stop.
  private lifetime = new AbortController();
  private profile: { token: string; bookEvidence: boolean } | undefined;

  constructor(exchange: Exchange, grants: Grants, store: SessionStore) {
    this.exchange = exchange;
    this.grants = grants;
    this.store = store;
  }

  private change<T>(work: () => Promise<T>): Promise<T> {
    const next = this.changes.then(work);
    this.changes = next.catch(() => undefined);
    return next;
  }

  private resetLifetime(): void {
    this.lifetime.abort();
    this.lifetime = new AbortController();
    this.profile = undefined;
  }

  /** The usable credential for the paired folder, pairing again when it expired or changed. */
  current(): Promise<LiveConnection | undefined> {
    return this.change(async () => {
      const grant = await this.grants.read();
      const card = await grant?.read();
      if (!grant || !card) return undefined;
      const stored = await this.store.read();
      if (
        stored &&
        stored.origin === card.origin &&
        stored.anchor === card.anchor &&
        stored.scope === card.scope &&
        stored.expiresAt > Date.now()
      )
        return { ...stored, signal: this.lifetime.signal };
      const paired = await this.authenticate(grant, card);
      if (paired.kind !== "paired") return undefined;
      return this.save(card, paired);
    });
  }

  private async authenticate(grant: Grant, peer: VaultPeer): Promise<Response> {
    const code = await grant.prove(peer.anchor).catch(() => undefined);
    if (!code) return unavailable;
    const reply = await this.call(peer, { action: "pair", code });
    return reply.kind === "paired" && reply.scope !== grant.binding.scope
      ? { kind: "unauthorized" }
      : reply;
  }

  private async save(
    peer: VaultPeer,
    { scope, token, expiresAt }: Extract<Response, { kind: "paired" }>,
  ): Promise<LiveConnection> {
    this.resetLifetime();
    const connection: Connection = {
      origin: peer.origin,
      anchor: peer.anchor,
      scope,
      token,
      expiresAt,
    };
    await this.store.write(connection);
    return { ...connection, signal: this.lifetime.signal };
  }

  private async call(
    peer: VaultPeer,
    request: Request,
    token?: string,
    signal?: AbortSignal,
    bookEvidence?: boolean,
  ): Promise<Response> {
    const failure = request.action === "purchase" ? unknownOutcome : unavailable;
    try {
      const reply = await this.exchange(peer, request, token, signal, bookEvidence);
      if (reply === "unsent")
        return request.action === "purchase" ? { kind: "notSaved" } : unavailable;
      return reply ?? failure;
    } catch {
      return failure;
    }
  }

  /**
   * Resolve the product before recording a pending purchase. With no successful read yet,
   * probe with status alone: refusing a particular product must never discard evidence.
   * Reconciliation bypasses this step because it names the original purchase verbatim.
   */
  async forProduct(
    book: Product,
  ): Promise<{ current: LiveConnection; product: Product } | Response> {
    const current = await this.current();
    if (!current) return { kind: "unauthorized" };
    if (!book.workReferences && !book.workIsbns) return { current, product: book };
    if (this.profile?.token !== current.token) {
      const status = await this.authorized(current, { action: "status" });
      if (status.kind !== "connected") return status;
    }
    if (this.profile?.token !== current.token) return unavailable;
    if (this.profile.bookEvidence) return { current, product: book };
    const { workReferences: _references, workIsbns: _isbns, ...product } = book;
    return { current, product };
  }

  private async send(current: LiveConnection, request: Request): Promise<Response> {
    const { token, signal } = current;
    if (request.action !== "inspect" && request.action !== "status")
      return this.call(current, request, token, signal);
    if (this.profile?.token === token)
      return this.call(current, request, token, signal, this.profile.bookEvidence);
    let reply = await this.call(current, request, token, signal, true);
    const bookEvidence = reply.kind !== "invalidRequest";
    if (!bookEvidence && !signal.aborted)
      reply = await this.call(current, request, token, signal, false);
    if (!signal.aborted && reply.kind === (request.action === "status" ? "connected" : "observed"))
      this.profile = { token, bookEvidence };
    return reply;
  }

  /** Sends with the credential, and drops it once the plugin rejects it. */
  async authorized(current: LiveConnection, request: Request): Promise<Response> {
    if (current.signal.aborted || current.expiresAt <= Date.now()) return { kind: "unauthorized" };
    const reply = await this.send(current, request);
    if (reply.kind === "unauthorized") {
      await this.change(async () => {
        if (await this.store.forget(current.token)) this.resetLifetime();
      });
    }
    return reply;
  }

  async status(): Promise<ConnectionStatus> {
    const configured = (await this.grants.read())?.binding.origin;
    const current = await this.current();
    if (!current) return { configured, state: configured ? "unknown" : "unpaired" };
    const reply = await this.authorized(current, { action: "status" });
    if (reply.kind === "connected") return { configured, state: "paired" };
    return { configured, state: reply.kind === "unauthorized" ? "unpaired" : "unknown" };
  }

  /** Pairs with the folder the user just selected, replacing the previous pairing only on success. */
  pair(id: string): Promise<Response> {
    return this.change(async (): Promise<Response> => {
      const grant = await this.grants.selected(id);
      const card = await grant?.read();
      if (!grant || !card) return { kind: "invalidRequest" };
      const reply = await this.authenticate(grant, card);
      if (reply.kind !== "paired") return reply;
      if (!(await this.grants.commit(id))) return unavailable;
      await this.save(card, reply);
      return { kind: "saved" };
    });
  }

  async disconnect(): Promise<Response> {
    await this.change(async () => {
      this.resetLifetime();
      await this.grants.forget();
      await this.store.clear();
    });
    return { kind: "saved" };
  }
}
