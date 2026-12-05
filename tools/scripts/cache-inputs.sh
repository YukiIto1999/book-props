#!/bin/sh
# Nx の runtime input。道具が読むのに Nx の file の入力に入らないもの（workspace の root と祖先の
# ディレクトリの設定、家のディレクトリの設定、環境変数）を出力し、変われば task の cache を外す。
# git が無視するために Nx が hash しない root の設定も、ここで読む。
# 使い方: sh tools/scripts/cache-inputs.sh cargo|rustfmt|oxfmt
set -eu
cd -- "$(dirname -- "$0")/../.."

# root から / までの各ディレクトリで、引数の相対パスの file があれば、パスと中身を出力する
ancestors() {
  dir=$(pwd -P)
  while :; do
    for name in "$@"; do
      if [ -f "$dir/$name" ]; then
        printf '== %s\n' "$dir/$name"
        cat -- "$dir/$name"
      fi
    done
    [ "$dir" = / ] && break
    dir=$(dirname -- "$dir")
  done
}

# 引数のパスの file があれば、パスと中身を出力する
files() {
  for path in "$@"; do
    if [ -f "$path" ]; then
      printf '== %s\n' "$path"
      cat -- "$path"
    fi
  done
}

case "${1:-}" in
  cargo)
    # Cargo の設定と toolchain の指定、cargo、rustc、clippy、cc crate が読む環境変数
    ancestors .cargo/config .cargo/config.toml rust-toolchain rust-toolchain.toml
    cargo_home=${CARGO_HOME:-$HOME/.cargo}
    files "$cargo_home/config" "$cargo_home/config.toml"
    printf 'CARGO_HOME=%s\n' "$cargo_home"
    env | grep -E '^(CARGO|RUST|NIX_RUSTFLAGS|CLIPPY|CC|CXX|AR|CFLAGS|CXXFLAGS|LDFLAGS|TARGET_|HOST_|CRATE_CC)' | LC_ALL=C sort || true
    ;;
  rustfmt)
    ancestors rustfmt.toml .rustfmt.toml
    config_home=${XDG_CONFIG_HOME:-$HOME/.config}
    files "$config_home/rustfmt/rustfmt.toml" "$config_home/rustfmt/.rustfmt.toml"
    ;;
  oxfmt)
    ancestors .oxfmtrc.json .oxfmtrc.jsonc .editorconfig
    ;;
  *)
    echo "usage: sh tools/scripts/cache-inputs.sh cargo|rustfmt|oxfmt" >&2
    exit 2
    ;;
esac
