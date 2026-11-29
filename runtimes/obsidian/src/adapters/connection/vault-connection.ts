import { Notice } from "obsidian";
import type { Configuration, GrantRecord } from "../configuration.ts";
import { removeLegacyGrant, vaultGrant, type ConnectionGrant } from "./connection-grant.ts";
import {
  connectionSetupError,
  establish,
  listenerProblemText,
  SetupFailure,
  type ListenerProblem,
} from "./connection-setup.ts";
import { scopeOf, StartFailure, type Connection, type StartProblem } from "./connection.ts";
import { optionalField } from "../../shared/optional-field.ts";
import { createHost } from "./tls-identity.ts";

// 旧受付の後始末や、拡張が接続情報を読んでいる間だけ続く失敗を待つ間隔
const retryDelaysMs = [1_000, 3_000, 10_000];
const retried: Record<StartProblem, boolean> = {
  portInUse: true,
  folderBusy: true,
  portDenied: false,
  other: false,
};

function sleep(ms: number): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  window.setTimeout(resolve, ms);
  return promise;
}

type Owner = Readonly<{
  /** Vault の絶対パス */
  vaultPath(): string;
  /** 書籍フォルダ、未設定なら空文字列 */
  folder(): string;
  /** 保存済みの接続設定 */
  config(): Configuration;
  /** 接続設定の保存 */
  save(next: Configuration): Promise<void>;
  /** 拡張の要求を書籍フォルダへ渡す受付の開始 */
  listen(host: string, port: number, scope: string, grant: ConnectionGrant): Promise<Connection>;
  /** プラグインの無効化の有無 */
  unloaded(): boolean;
  /** 受付が始まった・止まったことの通知 */
  changed(): void;
}>;

/** 一つの Vault で拡張からの要求を受け付ける接続 */
export class VaultConnection {
  private connection: Connection | undefined;
  private problem: ListenerProblem | undefined;

  constructor(private readonly owner: Owner) {}

  /** 受け付けている接続、途中で止まっていればなし */
  private get live(): Connection | undefined {
    return this.connection?.listening ? this.connection : undefined;
  }

  /** 受付中の接続用フォルダ、受付を止めていればなし */
  get directory(): string | undefined {
    return this.live?.grant.directory;
  }

  /** 受付の有無 */
  get running(): boolean {
    return this.live !== undefined;
  }

  /** 接続を保存したまま受付が止まっている理由の文、受け付けているか未接続ならなし */
  get stopReason(): string | undefined {
    if (this.running || !this.owner.config().grant?.name) return undefined;
    return listenerProblemText((!this.connection && this.problem) || { kind: "stopped" });
  }

  /**
   * 受付の停止
   * @returns 停止させた受付の接続用フォルダ
   */
  take(): ConnectionGrant | undefined {
    const connection = this.connection;
    this.connection = undefined;
    this.problem = undefined;
    connection?.stop();
    return connection?.grant;
  }

  /**
   * 使わなくなった接続用フォルダの削除
   * @param running - 停止させた受付の接続用フォルダ
   * @param saved - 外した接続の記録
   */
  async release(
    running: ConnectionGrant | undefined,
    saved: GrantRecord | undefined,
  ): Promise<void> {
    if (running) return running.clear().catch(() => undefined);
    if (!saved) return;
    if (!saved.name) return removeLegacyGrant(saved.id).catch(() => undefined);
    // 同じ名前を別の接続が使っていれば開けず残るフォルダ
    const grant = await vaultGrant(this.owner.vaultPath(), {
      id: saved.id,
      name: saved.name,
      scope: saved.scope,
    }).catch(() => undefined);
    await grant?.clear().catch(() => undefined);
  }

  /**
   * 拡張からの受付の開始と接続設定の保存
   * @returns 保存まで済めば `true`、失敗すれば利用者に伝える文
   */
  async connect(): Promise<true | string> {
    const { owner } = this;
    const previous = owner.config();
    const host = previous.host ?? createHost();
    try {
      const vault = owner.vaultPath();
      const scope = scopeOf(vault, owner.folder());
      const started = await establish({
        vault,
        scope,
        ...optionalField("saved", previous.grant),
        ...optionalField("running", this.take()),
        start: (grant) => owner.listen(host, previous.port ?? 0, scope, grant),
        save: async (grant, connection) => {
          if (owner.unloaded()) throw new Error("Book Props が無効になりました。");
          await owner.save({
            ...previous,
            host,
            port: connection.listeningPort,
            grant,
          });
        },
        reopen: (grant) => this.resume(grant),
      });
      if (owner.unloaded()) {
        started.stop();
        return "Book Props が無効になりました。";
      }
      this.adopt(started);
      return true;
    } catch (error) {
      if (owner.unloaded()) return "Book Props が無効になりました。";
      if (error instanceof SetupFailure && error.cause instanceof StartFailure)
        this.problem = { kind: "start", failure: error.cause, port: previous.port ?? 0 };
      return connectionSetupError(error, previous.port ?? 0);
    }
  }

  /** 起動時の受付の再開と、v0.3.0 までの接続用フォルダからの移行 */
  async restore(): Promise<void> {
    const { grant } = this.owner.config();
    if (!this.owner.folder() || !grant || grant.name || this.connection) return this.resume();
    const migrated = await this.connect();
    new Notice(
      migrated === true
        ? "Book Props: 接続用フォルダを移しました。ブラウザ拡張の接続設定で新しい接続用フォルダを選び直してください。"
        : `Book Props: ${migrated}`,
      12_000,
    );
  }

  /** 保存済みの接続設定での受付の開き直し、途中で止まった受付があれば片付けてから */
  async reopen(): Promise<string | undefined> {
    if (this.running) return undefined;
    this.take();
    await this.resume();
    return this.stopReason;
  }

  /**
   * 保存済みの接続設定での受付の再開
   * @param reopened - 保存の失敗後に旧識別子の接続情報を公開し直すフォルダ、起動時ならなし
   */
  private async resume(reopened?: ConnectionGrant): Promise<void> {
    const { owner } = this;
    const snapshot = owner.config();
    const { host, port, grant } = snapshot;
    const folder = owner.folder();
    if (!folder || !host || !port || !grant?.name || this.connection) return;
    if (owner.unloaded()) return;
    const directory =
      reopened ??
      (await this.savedDirectory(folder, { id: grant.id, name: grant.name, scope: grant.scope }));
    if (!directory) return owner.changed();
    const current = () => !owner.unloaded() && owner.config() === snapshot && !this.connection;
    const problem = await this.listenWithRetries(
      () => owner.listen(host, port, grant.scope, directory),
      current,
      port,
    );
    owner.changed();
    if (problem) new Notice(`Book Props: ${listenerProblemText(problem)}`, 12_000);
  }

  /**
   * 受付の開始、旧受付の後始末や接続情報の読み取りで断られた間は待ってやり直す
   * @returns 最後まで始められなかった理由、始めたか状況が変わって止めればなし
   */
  private async listenWithRetries(
    start: () => Promise<Connection>,
    current: () => boolean,
    port: number,
  ): Promise<ListenerProblem | undefined> {
    let problem: ListenerProblem | undefined;
    for (const delay of [0, ...retryDelaysMs]) {
      if (delay) await sleep(delay);
      if (!current()) return undefined;
      const failure = await start().then(
        (restored) => {
          if (current()) this.adopt(restored);
          else restored.stop();
        },
        (error: unknown) =>
          error instanceof StartFailure ? error : new StartFailure("other", error),
      );
      if (!failure) return undefined;
      problem = this.problem = { kind: "start", failure, port };
      if (!retried[failure.problem]) break;
    }
    return problem;
  }

  private adopt(connection: Connection): void {
    this.connection = connection;
    this.problem = undefined;
    connection.onStopped(() => this.owner.changed());
  }

  /** 保存した接続の接続用フォルダ、書籍フォルダが変わったか開けなければ理由を残してなし */
  private async savedDirectory(
    folder: string,
    grant: Required<GrantRecord>,
  ): Promise<ConnectionGrant | undefined> {
    try {
      const vault = this.owner.vaultPath();
      if (grant.scope === scopeOf(vault, folder)) return await vaultGrant(vault, grant);
      this.problem = { kind: "scopeChanged" };
    } catch {
      this.problem = { kind: "folderUnusable" };
      new Notice(`Book Props: ${listenerProblemText(this.problem)}`);
    }
    return undefined;
  }
}
