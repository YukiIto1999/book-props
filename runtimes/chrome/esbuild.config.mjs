// Chrome Web Store に出す拡張を dist/ に作る。TLS と、版や著者の記載の読み取りの Wasm は版管理している pkg/ から写す。
// アイコンの PNG は devenv の resvg で SVG から書き出す。
import { execFileSync } from "node:child_process";
import { copyFile, mkdir, rm } from "node:fs/promises";
import { join } from "node:path";
import { build } from "esbuild";

const root = import.meta.dirname;
const out = join(root, "dist");
const shared = {
  absWorkingDir: root,
  bundle: true,
  platform: "browser",
  target: "chrome130",
  minify: true,
  outdir: out,
};
await rm(out, { recursive: true, force: true });
await mkdir(out);
await build({ ...shared, entryPoints: ["src/composition/worker.ts"], format: "esm" });
await build({
  ...shared,
  entryPoints: ["content", "options", "popup"].map((name) => `src/composition/${name}.ts`),
  format: "iife",
});
const copies = [
  "manifest.json",
  "ui/popup.html",
  "ui/options.html",
  "ui/ui.css",
  "../../pkg/book-props-browser-tls/vault_tls_bg.wasm",
  "../../pkg/book-props-statement/book_props_statement_bg.wasm",
];
await Promise.all(
  copies.map((path) =>
    copyFile(join(root, path), join(out, path.slice(path.lastIndexOf("/") + 1))),
  ),
);
// 既定の言語を日本語にして、ストアの掲載の言語を日本語にする
await mkdir(join(out, "_locales/ja"), { recursive: true });
await copyFile(join(root, "_locales/ja/messages.json"), join(out, "_locales/ja/messages.json"));
const icons = [
  ["icons/icon-16.svg", 16],
  ["icons/icon.svg", 32],
  ["icons/icon.svg", 48],
  ["icons/icon.svg", 128],
];
for (const [source, size] of icons) {
  const width = String(size);
  execFileSync("resvg", ["--width", width, "--height", width, source, `dist/icon-${width}.png`], {
    cwd: root,
    stdio: "inherit",
  });
}
