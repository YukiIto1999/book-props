# CONTRIBUTING

この文書は Book Props を変更・保守する開発者向け。利用する場合は[導入と運用](docs/installation.md)を参照する。

## 開発環境

LinuxまたはWSLでNixとdevenvを用意し、このリポジトリのルートで実行する。[`devenv.nix`](devenv.nix)と[`devenv.lock`](devenv.lock)が開発環境を、[`package.json`](package.json)と[`pnpm-lock.yaml`](pnpm-lock.yaml)がpnpmとJavaScriptの依存を定める。

```sh
devenv shell -- pnpm install --frozen-lockfile
devenv shell -- pnpm verify
```

## 変更と検証

- 利用者から見える契約は[要件](docs/requirements.md)、コードの責務と境界は[アーキテクチャ](docs/architecture.md)を確認する。生成物ではなく正本を変更し、振る舞いを変えた場合は同じ変更で要件と検査を更新する。
- 整形、lint、型、依存の境界、業務と保存のテストに加え、Obsidian コミュニティの自動審査と同じ設定で版管理しているファイル全体を調べる [`tools/obsidian-review`](tools/obsidian-review/review.mjs) が、警告を含む指摘が一つでもあれば失敗する。Chrome 拡張では従えない Obsidian 向けの警告だけを、理由とともに [`accepted-findings.json`](tools/obsidian-review/accepted-findings.json) に載せる。件数が変わっても失敗するので、拡張の該当箇所を変えたら載せた件数を直す。指摘を減らした変更では同じ変更で件数を減らし、載せる指摘を増やすのは理由を書いた明示の編集だけにする。
- Rust の `core` と Chrome 拡張の TLS の Wasm、wasm-bindgen が生成する呼び出し口と型は [`pkg/`](pkg) に版管理する。Obsidian の審査が Rust のない環境で `pnpm run build` から `main.js` を作り直すためである。[`core`](core) か [`runtimes/chrome/tls`](runtimes/chrome/tls) を変えたら、`devenv shell -- pnpm wasm` で `pkg/` を作り直し、同じコミットに含める。`verify` の `wasm-check` が作り直した結果と `pkg/` を比べ、違えば失敗する。`pkg/` は手で編集しない。
- 業務の規則は [`core/vault`](core/vault) に置く。版と、本を作った人の名前と役割の表記を読む規則は [`core/statement`](core/statement) に置き、Chrome 拡張も商品の読み取りに使う。書店の著者欄から [`libs/book-products`](libs/book-products) が取り出すのは、名前と、書店が名前と分けて示した役割の語だけにする。TypeScript 側には保存形式、ファイル操作、接続、画面を置く。層と読み込みの向きは[アーキテクチャ](docs/architecture.md#コードの配置と分担)を参照する。
- 画面や保存経路を変えた場合は、合成データの一時Vaultと別のChromeプロファイルを使い、操作後の表示とMarkdownの両方を確かめる。報告には対象のコミット、OSとアプリの版、操作、期待結果と実際の結果を添える。証明書の秘密鍵、ペアリングコード、資格情報、利用者のVaultの内容は添付しない。

### 書誌照合の順位付け

`devenv shell -- cargo test --locked -p book-props-vault --release --lib calibration -- --nocapture` で、配布する係数の再現と、書名のまとまりごとに分けた5分割の交差検証を行う。通常の Rust テストにも含む。学習と製品は[同じ特徴量と計算式](core/vault/src/matching/linkage/title/score/model.rs)を使う。点数で本を選んでよい条件と版の判定は学習の対象にしない。

[入力](core/vault/tests/data/linkage.jsonl)は、ISBNで組にした商品と書誌1,782組について、文字列や番号を残さず比較結果を記録したもの。書名の読み方が複数あれば、最初の学習で最も高い点を得た読み方で学習し直す。対応が不明な別の刷は負例から外した。`facts` は一致や相違の種類（省略は偽）、`examples` の各行は次の順である。

1. 書名で分けた組（0〜4）。欠落や別巻などを組み合わせた補助例は5とし、検証件数には含めない。
2. 同じ正例の読み方をまとめるための通し番号。負例と補助例は0。
3. 教師ラベル（0 は除外、1 は選択候補、2 は同じ本）。
4. 注記を含めた書名と含めない書名のうち、高い方の Dice 係数。
5. 重み。負例は同じ比較結果の件数をまとめてある。

[交差検証](core/vault/src/matching/linkage/title/score/calibration.rs)では、次の2方式を同じ書名の分割で比べる。結果を記録するときは、入力とコードを含むコミットを添える。

- `rules`（学習なし）は、表記をそろえた書名の語が順不同で一致すれば候補にする。さらに著者が一致するか、著者の一部が共通で出版社か刊行時期も一致すれば「強い一致」とする。
- `model` は、検証する書名の組を除いて毎回学習し直す。−1.75 点以上を候補、2 点以上を「強い一致」とする。

正例は各方式で最も高い判定を組ごとに一つ取り、候補以上（`offered`）と強い一致（`strong`）を数える。負例は読み方ごとに、重みを件数として強い一致の割合を求める。モデルには、正例の99%以上が候補、95%以上が強い一致、負例の強い一致が0.1%未満であることを求める。さらに規則だけの場合より正例の候補を減らさず、強い一致を増やせることを採用の条件とする。負例の強い一致は上限を満たしても増えることがあるので、両方式の件数を併記する。

この比較が測るのは、匿名化した比較結果から同じ本を見つける段階までである。過去の非公開データで試した規則の再現でも、全件で学習した配布係数を未知の書誌で検証した結果でもない。生の書誌から比較結果を作る部分、次点との差による選択、版や所持・希望の判定は `core/vault/tests/catalog/` の商品・書誌の例で確かめる。

### 検証の入口

入口は [`project.json`](project.json) の Nx のタスクで、手元、フック、CI が同じタスクを呼ぶ。

| 目的         | 入口                                    | 上限     | 走らせる時点                                                                                    | 中身                                                                                                             |
| ------------ | --------------------------------------- | -------- | ----------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| 受入         | `devenv shell -- verify-push`           | 600 秒   | push、完了の報告、版の公開のうち最初の時点の前に、送る内容に対して一度。pre-push のフックが呼ぶ | `verify` の中身、成果物の生成、接続用フォルダとTLSの実結合                                                       |
| 作業中の確認 | `devenv shell -- pnpm verify`           | 600 秒   | 編集の途中で触れた性質を確かめたいとき。最初の失敗の後に新しいタスクを始めない                  | 整形、lint、型、依存の境界、Obsidian の審査と同じ設定での検査、`pkg/` と Rust のソースの一致、業務と保存のテスト |
| 分析         | `devenv shell -- pnpm mutation:in-diff` | 21600 秒 | 作業の終わりに一回                                                                              | 前回分析したコミットか `main` との分岐点から HEAD までの Rust の差分の mutation                                  |
| 分析         | `devenv shell -- pnpm mutation:full`    | 50400 秒 | 差分に限らない弱点を問うとき                                                                    | Rust の全体の mutation                                                                                           |

受入を判定するのは、作業者の pre-push のフックが呼ぶ `verify-push` の一回である。
`verify-push` は送る候補（HEAD のコミット）を `.devenv/state/accept/book-props` の専用の clone に取り出し、候補自身の `pnpm verify:push` をその中で走らせる。作業木の未コミットの変更や追跡していないファイルは検証に混ざらない。
このリポジトリは既定ブランチへ直接 push するので、push が統合にあたる。
Nx の remote cache を持たないので CI は手元の判定を再利用できず、CI は push の後に走るので統合の前に判定できない。
[CI](.github/workflows/ci.yml) は、push と PR の後に同じ入口を新しい環境で走らせる再現の確認であり、統合を待たせず、作業者は結果を待たない。
版の公開は、公開するコミットでの CI の成功を前提にし、Release ワークフローではコミットの受入をやり直さない。
CI だけが落ちたら、手元にしかない入力（追跡していないファイル、cache の鍵の漏れ、環境の差）を疑って原因を直す。

同じ内容の受入を重ねて走らせず、続けて合格する回数を条件にしない。
commit ごとに受入の入口を待たず、commit はその変更が触れた検査が通った内容で作る。
各タスクの cache の鍵（[`nx.json`](nx.json) と [`project.json`](project.json) の `inputs`）は、そのタスクが読むソース、設定、lock、devenv、PATH から起動する道具の実体、読む環境変数に絞る。
Nx がすべてのタスクの環境に読み込む `.env*` は、すべてのタスクの鍵に入れる。
ワークスペースの外と git が無視するファイルのうち道具が読むもの（祖先のディレクトリと家のディレクトリの Cargo、rustfmt、oxfmt の設定、Cargo と C コンパイラの環境変数）は、[`tools/scripts/cache-inputs.sh`](tools/scripts/cache-inputs.sh) が出力して鍵に入れる。
`docs/` だけの変更ではどのタスクも cache から返り、ルートの Markdown の変更では整形だけが走り、Rust の変更では整形、lint、`test-rust`、`wasm-check` だけが走る。
タスクが新しいファイル、道具、環境変数を読むようにしたら、同じ変更で `inputs` に足す。
受入は毎回すべてのタスクを選び、省くのは同じ鍵の判定の再利用だけなので、cache を外して全量をやり直す入口は置かない。
鍵の漏れを疑う具体的な根拠があるときだけ `--skip-nx-cache` で照らし、漏れが分かれば `inputs` を直す。

上限は終わらない走行を止める値で、[`tools/verification-time.json`](tools/verification-time.json) に置く。
[`tools/scripts/limit.mjs`](tools/scripts/limit.mjs) が値を正の整数か確かめて、`package.json` の入口、pre-push のフック（devenv の起動を含めて掛ける）、mutation の分析の script に渡し、確かめられなければ起動せずに失敗する。
上限に達した走行は取り消し、合格に数えない。
値を変えるときは、測った環境と実測、余裕の量と理由を同じファイルに書く。

mutation の分析は受入と別の走行で、入口が `nice -n 19` で起動し、受入と作業中の確認より低い優先度で走る。
差分の分析は作業の終わりに一回走らせ、その変更が持ち込んだ未検出を完了の報告の前に読む。
分析が終わっていなければ、完了の報告を待たせず、分析を未完了と報告する。
未検出の数や分析の未実行を、commit、push、版の公開の条件にしない。
記録の置き場は[アーキテクチャ](docs/architecture.md#検証)にある。

配布物を実際の Obsidian と Chrome で操作する受け入れ（[`tests/e2e/large/desktop-release`](tests/e2e/large/desktop-release/desktop.mjs)）は、受入の入口に含めない。
対象がコミットではなく梱包した ZIP であり、版ごとに [Release ワークフロー](.github/workflows/release.yml)が Windows と Linux で確かめるためである（[版ごとの受け入れ](docs/architecture.md#版ごとの受け入れ)）。

### 判定器の変更

テストの置き場（`tests/`、`core/*/tests/`、`runtimes/*/tests/`）の外にある判定器は、ルートの [`.gitattributes`](.gitattributes) に `judge` 属性で宣言する。
同じ変更で変えた判定器は、統合先との分岐点 `$base` の版の宣言で次のように挙げ、期待値の出所を添えて報告する。

```sh
git --attr-source="$base" diff --name-status "$base" -- ':(attr:judge)' tests/ core/statement/tests/ core/vault/tests/ runtimes/obsidian/tests/ runtimes/chrome/tests/ .gitattributes ':(exclude,attr:-judge)'
```

判定器と他の設定が同じファイルにあるものは宣言しない。
`package.json`（入口の command と依存）、`Cargo.toml`（workspace の lint の規則と構成）、各 `tsconfig.json`（型検査の厳しさと esbuild が読む設定）、`tools/scripts/wasm-bindings.mjs`（`pkg/` の生成と照合）、`.gitignore`（整形と審査が調べるファイルの範囲）、[Release ワークフロー](.github/workflows/release.yml)（配布物の受け入れと公開）である。
これらの判定器の部分を変えたら、差分から判定器の変更として挙げて出所を示す。

### push の前の検証

追跡している [`.githooks/pre-push`](.githooks/pre-push) が、push の前に受入の入口 `devenv shell -- verify-push` を呼び、合格したときだけ push を通す。検証した内容と送る内容を一致させるため、送るコミットが HEAD と異なる場合は、検証せずに止まる。送るコミットがすべて送り先の追跡ブランチにある場合（push 済みのコミットに付けたタグなど）は、検証を省く。

dotfiles の global のフックを使う環境では、リポジトリを信頼したときだけ `.githooks/` のフックが動く。リポジトリの所有者は、フックの内容を確かめてから一度だけ次を設定する。設定するまでは、push の前に `devenv shell -- verify-push` を手で実行する。

```sh
git config dotfiles.hooks.trusted true
```

global のフックを使わない環境では、`git config core.hooksPath .githooks` で有効にする。

## コミット

一つのコミットに一つの目的を入れる。件名は `型: 日本語の要約` の一行とし、本文は付けない。変更の目的と文末は、[コミットの件名の決まり](https://github.com/YukiIto1999/architecture-standard/blob/main/means/git.md#コミットの件名には変更の対象とそこで成り立つ結果を書く)と[sentence-endings](https://github.com/YukiIto1999/architecture-standard/blob/main/principles/documentation/sentence-endings.md)に従う。

## 配布版の準備

### 初回の公開設定

以下は GitHub リポジトリの所有者が初回公開前に行う。

1. **Settings → Rules → Rulesets → New tag ruleset** で、対象 `*.*.*`、状態 **Active** のルールセットを二つ作る。Obsidian は版と同じ名前のタグの Release から `main.js` と `manifest.json` を取得するので、版タグには `v` を付けない。`*.*.*` は、0.4.0 までの `v0.4.0` のようなタグも対象に含む。
   一つは **Restrict creations** だけを有効にし、Bypass list はこのリポジトリの管理者だけに絞る。
   もう一つは **Restrict updates** と **Restrict deletions** を有効にし、Bypass list は空にする。
   こうすると公開前でも、作成済みタグの指すコミットを差し替えられない。
2. **Settings → Environments** で `release` を作る。
   **Selected branches and tags** を選び、**Tag** に `*.*.*` を追加する。
   Branch のルールは追加しない。
   版タグの push を公開の承認とするので、単独運用では Required reviewers を追加しない。
   ビルド証明の発行を版タグに限定する設定であり、環境にシークレットは置かない。
3. **Settings → General → Releases** で **Enable release immutability** を有効にする。
   公開済みの添付ファイルとタグが固定され、GitHub が版タグ・コミット・添付ファイルを結び付ける Release の証明を生成する。

署名鍵や公開用シークレットの登録は不要。

### 公開前に試す

既定ブランチから [Release ワークフロー](.github/workflows/release.yml)を手動実行すると、添付ファイルの作成、脆弱性検査、Windows・Linux での受け入れまで確認できる。
両 OS では同じ ZIP を展開し、一時 Vault と新しい Chrome プロファイルで、証明書を登録せずにペアリング、再接続、購入希望と購入の記録を試す。Windows では、公開済みの v0.1.0 で結果不明の購入を作り、同じ場所に更新して、元の書籍フォルダでだけ再照会できることも確認する。
結果は走行ログとスクリーンショットで確認できる。
手動実行ではビルドの証明を発行せず、公開もしない。

手元で同じ梱包と検査を行う場合は、依存を導入した対象コミットで次を実行する。
`0.5.0` はルートと両方のコンポーネントに共通する版に置き換える。
どのコマンドも失敗したら、次へ進まない。

```sh
devenv shell -- pnpm verify:push
mkdir -p work
devenv --profile release shell -- pnpm package:release 0.5.0 work/package-0.5.0
(cd work/package-0.5.0 && sha256sum --check SHA256SUMS)
devenv --profile release shell -- python3 tools/scripts/audit-release.py work/package-0.5.0/book-props-0.5.0.zip
```

Rust を更新する場合は、[`devenv.nix`](devenv.nix) の `rustRevision` と、同じリビジョンの Rust リポジトリ直下にある `COPYRIGHT`・`LICENSE-APACHE`・`LICENSE-MIT` の写しを一緒に更新する。
写しは [`tools/release/rust/`](tools/release/rust/) のリビジョン名のディレクトリに置き、旧リビジョンの写しは残さない。

Release には次を添付する。どれも同じビルドから作り、SBOM は ZIP を対象にする。

- `book-props-<版>.zip`：手動導入用。`obsidian/` と `chrome/`、ライセンスと依存の目録を含む。
- `main.js` と `manifest.json`：Obsidian のコミュニティプラグインとして取得されるファイル。ZIP の `obsidian/` と同じバイト列である。
- `book-props-chrome-<版>.zip`：Chrome Web Store と Edge アドオンに提出する拡張。直下に `manifest.json` があり、ZIP の `chrome/` とライセンスの目録を含む。
- `THIRD-PARTY-NOTICES.txt`：同梱した依存のライセンス。

Vault、接続設定、資格情報は配布物に入れない。

### 版タグと公開

Obsidian は、既定ブランチの `manifest.json` が示す版の [Release から配布ファイルを取得する](https://github.com/obsidianmd/obsidian-releases#how-community-plugins-are-pulled)。
版を上げたコミットを push してから Release を公開するまでは、その版のファイルがなく、Obsidian からの導入や更新に失敗しうる。
push したら、間を空けずに公開まで進める。

公開するコードが既定ブランチに入っていることを確認し、同じコミットで[公開前に試す](#公開前に試す)の手動実行を成功させてから、注釈付きタグを付ける。
同梱する依存の脆弱性は CI では検査しないので、CI に通ったコミットでも Release の走行で見つかることがある。
push したタグは動かすことも消すこともできず、公開できなかった版の番号は使い直せない。
`0.5.0` はルートと両方のコンポーネントに共通する版に置き換える。
タグを push する直前に Immutable Releases が有効であることを確認する。
Actions の標準トークンでは公開前にこの設定を照会できないため、リポジトリの管理権限がある GitHub CLI で確認する。

```bash
read -r -p 'Source のコミット SHA: ' source
test "$(gh api repos/YukiIto1999/book-props/immutable-releases --jq .enabled)" = true &&
  git tag -a 0.5.0 "$source" -m 'Book Props 0.5.0' &&
  git push origin refs/tags/0.5.0
```

タグで起動した走行は、まず同じコミットで CI が成功していることを GitHub の API で確かめ、成功していなければ止まる。
CI が終わっていないか取り消されていた場合は、その CI の走行を待つか再実行してから、タグの走行で **Re-run all jobs** を選ぶ。
続いて、梱包が読む両方の `dist/` と Wasm のリンクマップだけを作り、添付ファイルを一度だけ梱包し、SBOM と既知の脆弱性を検査する。
同じ ZIP が Windows と Linux の受け入れに合格した場合だけ、GitHub Actions が各添付ファイルと SPDX SBOM の署名付きビルド証明を発行し、成果物のハッシュ、ワークフロー、版タグ、コミットを照合する。
検証済みの添付ファイル、SBOM、`SHA256SUMS` を下書きへ添付し、GitHub 側のハッシュが一致した場合だけ Release を公開する。
公開済みのタグや成果物は上書きしない。
一時的な障害なら、公開済みでないことを確認し、元のタグの走行で **Re-run all jobs** を選ぶ。
**Re-run failed jobs** では、現在の試行で ZIP が作られず、脆弱性検査やビルド証明の前提を満たさないことがある。
コードや依存を直す必要がある場合は、元のタグを残し、次のパッチ版で出し直す。
下書きだけが残っている場合は、その下書きだけを取り除き、タグを残してから再実行する。

Chrome Web Store と Edge アドオンには、公開した Release の拡張を[新しい版の提出](docs/store-listing.md#新しい版の提出)の手順で提出する。
Obsidian のコミュニティプラグインは Release をそのまま配布するので、提出は要らない。

公開後に ZIP と証明を再確認するときは、[配布物の検証](docs/installation.md#任意配布物の検証)を参照する。

## アーキテクチャの標準

[architecture-standard](https://github.com/YukiIto1999/architecture-standard)を使用する。準拠を判断するときは作業環境の現行の標準本文と適用手順を参照する。
