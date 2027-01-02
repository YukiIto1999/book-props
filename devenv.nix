{ pkgs, ... }:
{
  # 受入。送る候補（HEAD のコミット）を $DEVENV_STATE/accept/book-props の専用の clone へ取り出し、
  # 候補自身の package.json の verify:push を走らせる。作業木の未コミットの変更は候補に混ざらない。
  # 長く走るコマンドには錠の fd を渡さない。依存の install は pnpm-lock.yaml の digest が変わったときだけ行う。
  # 強制終了された走行が clone に残した git の錠は、次の checkout を落とすので走行の前に消す。
  scripts.verify-push.exec = ''
    set -euo pipefail
    # フックから呼ばれたときの GIT_DIR などを外し、clone への git の操作を元のリポジトリへ向けない
    unset $(git rev-parse --local-env-vars)
    candidate=$(git rev-parse --verify 'HEAD^{commit}')
    accept="$DEVENV_STATE/accept"
    tree="$accept/book-props"
    mkdir -p "$accept"
    exec 9>"$accept/lock"
    ${pkgs.util-linux}/bin/flock 9
    [ -d "$tree/.git" ] || git clone --quiet --no-checkout "$DEVENV_ROOT" "$tree"
    find "$tree/.git" -name '*.lock' -type f -delete
    git -C "$tree" fetch --quiet --force --prune --update-head-ok "$DEVENV_ROOT" '+refs/*:refs/*' "$candidate"
    git -C "$tree" checkout --quiet --detach --force "$candidate"
    git -C "$tree" clean -ffdq
    echo "verify-push: 送る候補 $candidate を $tree で受け入れる" >&2
    cd "$tree"
    lock_digest=$(sha256sum pnpm-lock.yaml)
    if [ "$(cat node_modules/.accept-pnpm-lock 2>/dev/null)" != "$lock_digest" ]; then
      pnpm install --frozen-lockfile 9>&-
      echo "$lock_digest" >node_modules/.accept-pnpm-lock
    fi
    pnpm verify:push 9>&-
  '';

  languages.rust.enable = true;
  languages.javascript = {
    enable = true;
    package = pkgs.nodejs_24;
    pnpm.enable = true;
  };

  env = {
    BOOK_PROPS_WASM_CLANG = "${pkgs.llvmPackages.clang-unwrapped}/bin/clang";
    NX_DAEMON = "false";
    NX_ISOLATE_PLUGINS = "false";
  };

  packages = [
    pkgs.cargo-mutants
    pkgs.glib
    pkgs.lld
    pkgs.oxfmt
    pkgs.oxlint
    pkgs.python3
    pkgs.resvg
    pkgs.wasm-bindgen-cli
  ];

  profiles.release.module =
    let
      rustRevision = "8bab26f4f68e0e26f0bb7960be334d5b520ea452";
      rustNotices = ./tools/release/rust + "/${rustRevision}";
    in
    {
      env = {
        BOOK_PROPS_RUST_REVISION = rustRevision;
        BOOK_PROPS_RUST_LIBRARY = "${pkgs.rustPlatform.rustLibSrc}";
        BOOK_PROPS_RUST_COPYRIGHT = "${rustNotices}/COPYRIGHT";
        BOOK_PROPS_RUST_LICENSE_APACHE = "${rustNotices}/LICENSE-APACHE";
        BOOK_PROPS_RUST_LICENSE_MIT = "${rustNotices}/LICENSE-MIT";
      };
      packages = [
        pkgs.osv-scanner
        pkgs.syft
      ];
    };

}
