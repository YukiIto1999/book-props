import {
  connectionOrigin,
  encodeEnvelope,
  endpoint,
  maxReplyBytes,
  maxRequestBytes,
  response,
} from "@book-props/vault-contract";
import type { Exchange, ExchangeResult, VaultPeer } from "../extension/vault-session.ts";
import initialize, {
  type Channel,
  type InitOutput,
  VaultTrust,
} from "../../../../pkg/book-props-browser-tls/vault_tls.js";

const encoder = new TextEncoder();
const maxCarrierFrame = 64 * 1024;
const replyTimeoutMs = 12_000;
let wasm: Promise<InitOutput> | undefined;
let trust: (VaultPeer & { client: VaultTrust }) | undefined;

function trustPeer(peer: VaultPeer, hostname: string): VaultTrust {
  if (trust?.origin === peer.origin && trust.anchor === peer.anchor) return trust.client;
  const client = new VaultTrust(
    Uint8Array.from(atob(peer.anchor), (c) => c.charCodeAt(0)),
    hostname,
  );
  trust?.client.free();
  trust = { origin: peer.origin, anchor: peer.anchor, client };
  return client;
}

/** Gives up when the caller does, or once the reply has taken longer than `replyTimeoutMs`. */
function deadline(signal: AbortSignal | undefined): AbortSignal {
  return AbortSignal.any([AbortSignal.timeout(replyTimeoutMs), ...(signal ? [signal] : [])]);
}

function requestOverTls(
  socket: WebSocket,
  tls: Channel,
  plaintext: Uint8Array,
  signal: AbortSignal,
  expired: AbortSignal,
): Promise<ExchangeResult> {
  const pending = Promise.withResolvers<ExchangeResult>();
  let queued = false;
  let sent = false;
  const unavailable = () => pending.resolve(sent ? undefined : "unsent");
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let text = "";
  let length = 0;
  const flush = () => {
    const output = tls.drain();
    if (!output.length || !(output.buffer instanceof ArrayBuffer)) return;
    if (socket.readyState !== WebSocket.OPEN) return unavailable();
    // Handshake frames cannot deliver the request. Once its bytes reach send(), assume delivery is possible.
    if (queued) sent = true;
    socket.send(new Uint8Array(output.buffer, output.byteOffset, output.byteLength));
  };
  socket.addEventListener(
    "open",
    () => {
      try {
        flush();
      } catch {
        unavailable();
      }
    },
    { signal },
  );
  socket.addEventListener(
    "message",
    (event: MessageEvent<unknown>) => {
      try {
        const frame = event.data;
        if (!(frame instanceof ArrayBuffer) || frame.byteLength > maxCarrierFrame)
          return unavailable();
        const content = tls.receive(new Uint8Array(frame));
        if (!queued && tls.ready()) {
          tls.send(plaintext);
          plaintext.fill(0);
          queued = true;
        }
        flush();
        if (!content.length) return;
        length += content.length;
        if (length > maxReplyBytes) return unavailable();
        const end = content.indexOf(10);
        if (end < 0) text += decoder.decode(content, { stream: true });
        else if (end === content.length - 1 && sent) {
          text += decoder.decode(content);
          const parsed = response.safeParse(JSON.parse(text));
          pending.resolve(parsed.success ? parsed.data : undefined);
        } else unavailable();
      } catch {
        unavailable();
      }
    },
    { signal },
  );
  socket.addEventListener("close", unavailable, { once: true, signal });
  expired.addEventListener("abort", unavailable, { signal });
  socket.addEventListener("error", unavailable, { once: true, signal });
  if (expired.aborted) unavailable();
  return pending.promise;
}

export const exchange: Exchange = async (peer, request, token, signal, bookEvidence) => {
  const origin = connectionOrigin(peer.origin);
  if (!origin) return "unsent";
  const { host, hostname } = new URL(origin);
  const events = new AbortController();
  let plaintext: Uint8Array | undefined;
  let socket: WebSocket | undefined;
  let channel: Channel | undefined;
  try {
    try {
      await (wasm ??= initialize({ module_or_path: chrome.runtime.getURL("vault_tls_bg.wasm") }));
      signal?.throwIfAborted();
      plaintext = encoder.encode(
        `${JSON.stringify(encodeEnvelope(request, token, bookEvidence))}\n`,
      );
      if (plaintext.byteLength > maxRequestBytes) return { kind: "invalidRequest" };
      // Chrome logs failed WebSockets but not failed fetches. Probe without sending the request;
      // even the plugin's 404 is enough to establish that something is listening.
      await fetch(`http://${host}${endpoint}`, {
        mode: "no-cors",
        cache: "no-store",
        credentials: "omit",
        signal: deadline(signal),
      });
      channel = trustPeer(peer, hostname).connect();
      socket = new WebSocket(`ws://${host}${endpoint}`);
      socket.binaryType = "arraybuffer";
    } catch {
      return "unsent";
    }
    return await requestOverTls(socket, channel, plaintext, events.signal, deadline(signal));
  } finally {
    events.abort();
    socket?.close();
    plaintext?.fill(0);
    channel?.free();
  }
};
