// Obsidian コミュニティの自動審査と同じ設定で、版管理しているファイル全体を検査する。
// 指摘は警告も含めてすべて表示し、accepted-findings.json に理由とともに載せた指摘のほかが一つでもあれば失敗する。
// 載せられるのは Chrome 拡張の指摘だけで、載せた件数と実際の件数が違っても失敗する。
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { ESLint } from "eslint";

const root = join(import.meta.dirname, "..", "..");
process.chdir(root);
const accepted = JSON.parse(
  readFileSync(join(import.meta.dirname, "accepted-findings.json"), "utf8"),
);

const files = execFileSync(
  "git",
  ["ls-files", "-z", "--cached", "--others", "--exclude-standard"],
  {
    encoding: "utf8",
  },
)
  .split("\0")
  .filter(Boolean);
const eslint = new ESLint({
  overrideConfigFile: join(import.meta.dirname, "eslint.config.mjs"),
  warnIgnored: false,
});
const reports = await eslint.lintFiles(files);
const formatter = await eslint.loadFormatter("stylish");
process.stdout.write(await formatter.format(reports));

const key = (file, rule) => `${file}\0${rule}`;
const found = new Map();
for (const report of reports)
  for (const message of report.messages) {
    const at = key(relative(root, report.filePath), message.ruleId ?? "fatal");
    found.set(at, (found.get(at) ?? 0) + 1);
  }

const problems = [];
for (const entry of accepted) {
  if (!entry.file.startsWith("runtimes/chrome/") || !entry.reason)
    problems.push(
      `${entry.file} ${entry.rule}: only Chrome extension findings with a reason may be accepted`,
    );
  const at = key(entry.file, entry.rule);
  const count = found.get(at) ?? 0;
  if (count !== entry.count)
    problems.push(
      `${entry.file} ${entry.rule}: ${count} finding(s), accepted-findings.json lists ${entry.count}`,
    );
  found.delete(at);
}
for (const [at, count] of found) {
  const [file, rule] = at.split("\0");
  problems.push(`${file} ${rule}: ${count} finding(s) the scanner would report`);
}
if (problems.length > 0) {
  process.stderr.write(
    `obsidian-review failed:\n${problems.map((line) => `  ${line}\n`).join("")}`,
  );
  process.exitCode = 1;
}
