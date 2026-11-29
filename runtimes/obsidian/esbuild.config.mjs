// Obsidian が取得する main.js と manifest.json を dist/ に作る。
// Release も Obsidian の審査もルートの `pnpm run build` からここを動かすので、Node と依存だけで同じバイト列になる。
// core の Wasm と型は版管理している pkg/ から読み、Rust の道具は使わない。
import { copyFile, mkdir, rm } from "node:fs/promises";
import { join } from "node:path";
import { build } from "esbuild";

const root = import.meta.dirname;
const out = join(root, "dist");
await rm(out, { recursive: true, force: true });
await mkdir(out);
await build({
  absWorkingDir: root,
  entryPoints: ["src/main.ts"],
  bundle: true,
  format: "cjs",
  platform: "node",
  target: "es2022",
  external: ["obsidian"],
  loader: { ".wasm": "binary" },
  minify: true,
  outfile: join(out, "main.js"),
});
await copyFile(join(root, "..", "..", "manifest.json"), join(out, "manifest.json"));
