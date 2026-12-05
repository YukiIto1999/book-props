// tools/verification-time.json の <入口>.limit_seconds を、timeout に渡す秒数として出力する。
// 使い方: node tools/scripts/limit.mjs verify|verify-push|mutation-in-diff|mutation-full|mutant
// 値が正の整数でなければ、入口を起動させないよう失敗する。
import { readFileSync } from "node:fs";

const [name] = process.argv.slice(2);
const limits = JSON.parse(
  readFileSync(new URL("../verification-time.json", import.meta.url), "utf8"),
);
const seconds = Object.hasOwn(limits, name ?? "") ? limits[name].limit_seconds : undefined;
if (!Number.isSafeInteger(seconds) || seconds <= 0) {
  process.stderr.write(
    `tools/verification-time.json: ${name}.limit_seconds is not a positive integer: ${JSON.stringify(seconds)}\n`,
  );
  process.exit(1);
}
process.stdout.write(`${seconds}\n`);
