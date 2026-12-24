import assert from "node:assert/strict";
import test from "node:test";
import { discloseAfterInstall } from "../src/adapters/disclosure.ts";
import { consentVersion } from "../src/extension/consent.ts";
import { install, storedConsent } from "./vault-storage.mjs";

const settle = () => new Promise((resolve) => setImmediate(resolve));

// Stands in for chrome.runtime, counts the settings pages opened, and fires onInstalled with `reason`.
async function withInstallEvents(consent, run) {
  const installed = [];
  const counter = { opened: 0 };
  globalThis.chrome = {
    runtime: {
      onInstalled: { addListener: (listener) => installed.push(listener) },
      openOptionsPage: async () => void counter.opened++,
    },
  };
  const fire = async (reason) => {
    for (const listener of installed) listener({ reason });
    await settle();
    return counter.opened;
  };
  try {
    discloseAfterInstall(consent.needsDisclosure);
    await run(fire);
  } finally {
    delete globalThis.chrome;
  }
}

void test("an install, or an update without consent, opens the disclosure", async () => {
  install({}, {});
  const consent = storedConsent();
  await withInstallEvents(consent, async (fire) => {
    assert.equal(await fire("install"), 1);
    assert.equal(await fire("update"), 2);
    assert.equal(await fire("chrome_update"), 2);
    await consent.agree();
    assert.equal(await fire("update"), 2);
  });
});

for (const version of [1, 2, 3, 4, 5]) {
  void test(`consent v${version} predates the current edition disclosure and must be renewed once`, async () => {
    const { local } = install({ consent: { version, at: 1 } }, {});
    const consent = storedConsent();
    await withInstallEvents(consent, async (fire) => {
      assert.equal(await fire("update"), 1);
      // Pages and the worker read and send nothing while this is false.
      assert.equal(await consent.given(), false);
      await consent.agree();
      assert.equal(await consent.given(), true);
      assert.equal((await local.get("consent")).consent.version, consentVersion);
      assert.equal(await fire("update"), 1);
    });
  });
}
