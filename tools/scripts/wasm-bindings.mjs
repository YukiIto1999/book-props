// Rust の Wasm と wasm-bindgen の型と呼び出し口を作り、版管理している pkg/ と照らす。
// 使い方: node tools/scripts/wasm-bindings.mjs write|check
// write は pkg/ を作り直す。check は一時ディレクトリに作り直し、pkg/ と 1 バイトでも違えば失敗する。
// pkg/ を版管理するのは、Node だけの環境（Obsidian の審査など）でも main.js を同じバイト列で作れるようにするためである。
// どちらも、梱包時にリンクされた Rust の標準ライブラリを確かめるリンクマップを target/wasm-link/ に書く。
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "..", "..");
const crates = [
  { name: "book-props-statement", lib: "book_props_statement", outName: "book_props_statement" },
  { name: "book-props-vault", lib: "book_props_vault", outName: "book_props_vault" },
  {
    name: "book-props-browser-tls",
    lib: "book_props_browser_tls",
    outName: "vault_tls",
    clang: true,
  },
];

function run(command, args, env = {}) {
  return execFileSync(command, args, {
    cwd: root,
    env: { ...process.env, ...env },
    encoding: "utf8",
    maxBuffer: 1 << 28,
    stdio: ["ignore", "pipe", "inherit"],
  });
}

function targetDirectory() {
  const metadata = JSON.parse(
    run("cargo", ["metadata", "--format-version=1", "--no-deps", "--locked"]),
  );
  return metadata.target_directory;
}

// 依存の crate のパニック位置には CARGO_HOME の絶対パスが入るため、置き換えて作業環境ごとの差をなくす
function rustflags() {
  const cargoHome = process.env.CARGO_HOME || join(homedir(), ".cargo");
  return `--remap-path-prefix=${cargoHome}=/cargo`;
}

function compile(crate, linkMap) {
  const env = { CARGO_ENCODED_RUSTFLAGS: rustflags() };
  if (crate.clang) {
    // ring の C を Wasm に変換するため、devenv が置く clang を使う
    const clang = process.env.BOOK_PROPS_WASM_CLANG;
    if (!clang) throw new Error("BOOK_PROPS_WASM_CLANG is unset: run inside devenv");
    env.CC_wasm32_unknown_unknown = clang;
  }
  const messages = run(
    "cargo",
    [
      "rustc",
      "--locked",
      "-p",
      crate.name,
      "--lib",
      "--target",
      "wasm32-unknown-unknown",
      "--release",
      "--message-format=json-render-diagnostics",
      "--",
      `-Clink-arg=-Map=${linkMap}`,
    ],
    env,
  );
  const artifact = messages
    .split("\n")
    .filter((line) => line.startsWith("{"))
    .map((line) => JSON.parse(line))
    .filter(
      (message) => message.reason === "compiler-artifact" && message.target.name === crate.lib,
    )
    .flatMap((message) => message.filenames)
    .find((filename) => filename.endsWith(".wasm"));
  if (!artifact) throw new Error(`cargo produced no Wasm for ${crate.name}`);
  return artifact;
}

function generate(outRoot) {
  const maps = join(targetDirectory(), "wasm-link");
  mkdirSync(maps, { recursive: true });
  for (const crate of crates) {
    const artifact = compile(crate, join(maps, `${crate.name}.map`));
    const outDir = join(outRoot, crate.name);
    rmSync(outDir, { recursive: true, force: true });
    run("wasm-bindgen", [
      artifact,
      "--target",
      "web",
      "--out-name",
      crate.outName,
      "--out-dir",
      outDir,
    ]);
  }
}

/** @returns {Map<string, Buffer>} 相対パスから中身への対応 */
function snapshot(directory) {
  const files = new Map();
  for (const entry of readdirSync(directory, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile()) continue;
    const path = join(entry.parentPath, entry.name);
    files.set(path.slice(directory.length + 1), readFileSync(path));
  }
  return files;
}

function drift(expected, actual) {
  const names = new Set([...expected.keys(), ...actual.keys()]);
  return [...names]
    .sort((a, b) => a.localeCompare(b))
    .filter((name) => {
      const left = expected.get(name);
      const right = actual.get(name);
      return !left || !right || !left.equals(right);
    });
}

const committed = join(root, "pkg");
const mode = process.argv[2];
if (mode === "write") {
  generate(committed);
} else if (mode === "check") {
  const fresh = mkdtempSync(join(tmpdir(), "book-props-wasm-"));
  try {
    generate(fresh);
    const stale = drift(snapshot(committed), snapshot(fresh));
    if (stale.length > 0) {
      process.stderr.write(
        `pkg/ does not match the Rust sources: ${stale.join(", ")}\n` +
          "Run `devenv shell -- pnpm wasm` and commit pkg/.\n",
      );
      process.exitCode = 1;
    }
  } finally {
    rmSync(fresh, { recursive: true, force: true });
  }
} else {
  process.stderr.write("Usage: node tools/scripts/wasm-bindings.mjs write|check\n");
  process.exitCode = 2;
}
