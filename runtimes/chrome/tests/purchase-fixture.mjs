import { vaultClient } from "./vault-storage.mjs";

const origin = "https://bp-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.localhost:4242";
const anchor = "AQID";
const scope = "a".repeat(64);
const otherScope = "b".repeat(64);
const clientId = "4fa20a45-80a4-4c8c-b74c-c3e307076da5";
const requestId = "1cf19174-6b31-4060-b2b5-df47987ed56b";
const code = "A".repeat(22);
const firstToken = "F".repeat(43);
const secondToken = "S".repeat(43);
const grantId = "955d60ba-36ca-4263-b469-202f97034c09";

function connection(token, connectionScope = scope) {
  return { origin, anchor, token, expiresAt: Date.now() + 60_000, scope: connectionScope };
}

function grants(currentScope = scope, selectedScope = scope) {
  const grant = (scope) => {
    const binding = { origin, scope, grantId };
    return {
      binding,
      read: async () => ({ version: 1, ...binding, anchor }),
      prove: async () => code,
    };
  };
  let remembered = currentScope === null ? undefined : grant(currentScope);
  const selected = grant(selectedScope);
  return {
    read: async () => remembered,
    selected: async (id) => (id === grantId ? selected : undefined),
    commit: async () => {
      remembered = selected;
      return true;
    },
    forget: async () => {
      remembered = undefined;
    },
  };
}

function purchaseOf(title, id = requestId) {
  return {
    action: "purchase",
    product: { title },
    purchase: { clientId, requestId: id, issuedAt: Date.now() },
  };
}

// Records what reaches the plugin and answers from `reply`, which may also throw or wait.
function plugin(reply, authorization = grants()) {
  const sent = [];
  const client = vaultClient(({ origin, anchor }, body, token) => {
    sent.push({ origin, anchor, body, token });
    return reply(body);
  }, authorization);
  return Object.assign(client, { sent });
}

export {
  origin,
  anchor,
  scope,
  otherScope,
  clientId,
  requestId,
  code,
  firstToken,
  secondToken,
  grantId,
  connection,
  grants,
  purchaseOf,
  plugin,
};
