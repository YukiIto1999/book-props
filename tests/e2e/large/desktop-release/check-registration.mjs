import assert from "node:assert/strict";
import { join } from "node:path";
import { field } from "./obsidian.mjs";
import { text } from "./pair-evidence.mjs";
import { timeout } from "./wait.mjs";

export async function checkWishPopup(wish, migration) {
  await text(wish, "#status", migration ? "未所有" : "未所持");
  await wish.locator("#wish").click();
  await text(
    wish,
    "#status",
    migration ? "Vaultに保存しました。" : "Vaultに保存しました。\n欲しい",
  );
}

export function checkWishedNote(wished, isbn, migration) {
  // The legacy plugin only marked the book. New wishes identify the edition instead.
  if (migration) {
    assert.match(wished, /^book-wanted: true$/m);
    assert.match(wished, /^  editions: \[\]$/m);
  } else {
    assert.match(wished, /^book-wanted: false$/m);
    assert.match(wished, /^\s+wanted: true$/m);
    assert.match(wished, /^\s+owned: false$/m);
    assert(wished.includes(isbn));
  }
}

export async function checkOwnedPopup(popup, evidence) {
  await text(popup, "#status", "所持");
  await popup.screenshot({ path: join(evidence, "03-owned-reopened.png") });
  await popup.close();
}

export async function checkRegistrationStatus(obsidian, isbn, wantedLabel) {
  const view = await obsidian.vaultPage();
  await view.bringToFront();
  await view.keyboard.press("Escape");
  const modal = '.modal:has(select[aria-label="操作"])';
  const status = `${modal} .modal-content > p[role=status]:last-of-type`;
  const open = async (editionIsbn) => {
    const opened = await view.evaluate(() =>
      window.app.commands.executeCommandById("book-props:register-book"),
    );
    assert(opened);
    await (await field(view, "ISBN", editionIsbn)).dispose();
  };
  const button = (label) => view.locator(`${modal} button::-p-text(${label})`).setTimeout(timeout);
  const checkLines = async (...lines) => {
    await text(view, status, lines.join(""));
    assert.equal(await view.$eval(status, (element) => element.innerText), lines.join("\n"));
  };

  await open(isbn);
  await view.locator(`${modal} select[aria-label="操作"]`).fill("setWish");
  await button("照合").click();
  await checkLines("所持", "この版は所持しているため、欲しい本に追加できません。");
  assert(
    await button("保存")
      .map((element) => element.disabled)
      .wait(),
  );

  // A wish for a different revision is allowed even though the first edition is owned.
  const revision = "9780201633610";
  await (await field(view, "ISBN", revision)).dispose();
  await (await field(view, "版", "改訂版")).dispose();
  await button("照合").click();
  const bookPicker = `${modal} select[aria-label="対象の本"]`;
  const candidate = await view.waitForSelector(
    `${bookPicker} option:not([value=""], [value="new"])`,
    { timeout },
  );
  await view.locator(bookPicker).fill(await candidate.evaluate((option) => option.value));
  await candidate.dispose();
  await checkLines("別版所持");
  await button("保存").click();
  await view.waitForSelector(modal, { hidden: true, timeout });

  await open(revision);
  await button("照合").click();
  await checkLines(wantedLabel, "別版所持");
  await (await field(view, "ISBN", isbn)).dispose();
  await button("照合").click();
  await checkLines("所持", "別版が欲しい");
}
