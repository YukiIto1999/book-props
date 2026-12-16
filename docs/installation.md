# Windows・Linux での導入と運用

Obsidian と Chrome は同じ端末で起動する。デスクトップ版 Obsidian 1.13.7 以降と Chrome が必要。プラグインは Obsidian のコミュニティプラグインから、拡張は Chrome Web Store から入れる。証明書の登録、追加の実行ファイル、コマンド操作は不要。

この手順は、接続用フォルダから自動で再接続する版が対象です。[v0.2.0 の導入手順](https://github.com/YukiIto1999/book-props/blob/v0.2.0/docs/installation.md)とはペアリングの操作が異なります。
v0.1.0 を新たに入れる場合は[旧版の導入手順](https://github.com/YukiIto1999/book-props/blob/6d4b75edeed2ccf85e052d2b91f85eaee5679cb7/docs/installation.md)を使います。
v0.1.0 から切り替える場合は[更新と切り戻し](#更新と切り戻し)へ進みます。

普段の Vault に入れる前に、以下の操作を一時 Vault と別の Chrome プロファイルで試せる。普段の Vault に導入する前には、ノートと `.obsidian` を含むバックアップを取る。

## ObsidianとChromeに入れる

1. Obsidian の「設定」→「コミュニティプラグイン」→「閲覧」で「Book Props」を探し、「インストール」と「有効化」を押す。[ディレクトリのページ](https://community.obsidian.md/plugins/book-props)からも入れられる。
2. Vaultに `Books` などの書籍フォルダを作る。Obsidianの「設定」→「Book Props」で、Vaultからの相対パス（例：`Books`）を「書籍フォルダ」に入れて「適用」を押す。
3. Chrome Web Store の [Book Props](https://chromewebstore.google.com/detail/book-props/nicjffaofhbhahkdmknplongeakgmffp) で「Chrome に追加」を押す。Vivaldi など Chromium 系のブラウザでも同じページから入れられる。入れると、拡張の接続設定が新しいタブで開く。
4. Obsidian の Book Props 設定の「Chromeとの接続」で「接続を始める」を押す。

### ストアを使わずに入れる

特定の版を使うときは、[GitHub Releases](https://github.com/YukiIto1999/book-props/releases/latest) の **Assets** から `book-props-<版>.zip` をダウンロードして展開する（0.4.0 までは `book-props-v<版>.zip`）。GitHub が自動で添付する `Source code (zip)` は導入用ではない。配布物を手元で検証したい場合は、展開前に[任意の検証手順](#任意配布物の検証)を使う。

- Obsidian：Obsidianを閉じ、Vaultの `.obsidian/plugins/book-props/` に ZIP の `obsidian/` の `main.js` と `manifest.json` を置く。Vaultの設定フォルダを変更している場合は、その中の `plugins/book-props/` を使う。Vaultを開き直し、「設定」→「コミュニティプラグイン」で Book Props を有効にする。
- Chrome：ZIP の `chrome/` をフォルダごと端末の固定した場所に置く。`chrome://extensions/` で「デベロッパー モード」を有効にし、「パッケージ化されていない拡張機能を読み込む」でそのフォルダを選ぶ。

ライセンスと依存の目録は読み込み先に置かない。

## ペアリングして確認する

1. Obsidian の Book Props 設定で「接続用フォルダ」の場所を確認する。ホームの `Book Props` の中に Vault 名で作られる（例：`C:\Users\<ユーザー名>\Book Props\<Vault名>`）。「パスをコピー」でパスを写せる。**書籍フォルダや Vault ではなく、この専用フォルダだけを使う。**
2. 拡張の接続設定を開く（読み込んだときに開いたタブか、ポップアップの「接続設定・対応サイト」）。最初は、拡張が読み取るページと内容、送り先、使い道の説明だけが表示される。読んだうえで「同意して使い始める」を押す。同意するまで、拡張は商品ページを読み取らず、Obsidian にも接続しない。同意は同じ画面の「同意を取り消す」でいつでも取り消せる。
3. 同意すると、接続の操作が表示される。「接続用フォルダを選ぶ」で手順1のフォルダを選び、ブラウザの編集許可を承認する。「ペアリングしました。」と表示されれば接続できている。
4. 接続設定を閉じた後やブラウザを開き直した後に、ポップアップや接続設定に「接続用フォルダの許可が切れています」と表示されることがある。そのときは接続設定で「今後も自動で接続する」を押し、確認で許可する。確認に毎回許可する選択肢（Chrome の「毎回許可」(`Allow on every visit`)、Vivaldi の「サイトアクセス時は常に許可」）があれば、それを選ぶ。「許可」と「許可しない」だけの確認なら「許可」を選び、次に同じ表示が出たときに毎回許可する選択肢を選ぶ。毎回許可した後は、ブラウザを開き直しても自動で接続する。
5. [対応商品ページ](requirements.md#対応サイト)を開き、既知の本の所持・購入希望を確認する。空の一時 Vault で保存まで試すなら、[楽天ブックスの『リーダブルコード』](https://books.rakuten.co.jp/rb/11753651/)などを開き、ポップアップで「未所持」を確認して「欲しい本に追加」を選ぶ。開き直すと「欲しい」と表示され、書籍フォルダに本ページが一つできる。注文は行わず、開いた版の購入希望だけを記録する。「購入希望を解除」でその版の希望を外せる。

## 日常の運用と復旧

- **再接続：** ふだんは Chrome と対象の Vault を開くだけでよい。次の照合・登録時に自動で再接続する。接続を解除した、書籍フォルダを変更した、または Chrome でフォルダの許可を取り消した場合は、接続を始め直してペアリングする。
- **Chrome 拡張フォルダの移動：** 移動前に結果不明の購入を確認する。新しい場所から読み込み直した拡張は別の拡張として扱われ、保留記録や選んだフォルダを引き継がない。拡張の接続設定で接続用フォルダを選び直す。
- **Chrome Web Store 版への切り替え：** ストアから入れた拡張も、手動で読み込んだ拡張とは別の拡張として扱われ、保留記録や選んだフォルダを引き継がない。切り替える前に、結果不明の購入を「同じ購入の結果を再確認」で確かめておく。手動で読み込んだ拡張を削除してからストア版を入れ、接続用フォルダを選び直す。
- **購入結果が不明：** 別の購入として登録し直さず、購入時と同じVault・書籍フォルダに接続し、「同じ購入の結果を再確認」を選ぶ。再確認できない場合はObsidianで本ページの記録を確認する。「保留を解除」は未保存を意味しない。
- **取り下げと復元：** 誤登録は Obsidian の「本・版を管理」からアーカイブ・復元する。版の移動で移動元・移動先の両方から版が消えた場合は、移動した端末の同じ Vault・書籍フォルダで「本・版を管理」を開き、控えを確認する。控えは Windows では `%LOCALAPPDATA%\BookProps\edition-moves\`、Linux では `$XDG_DATA_HOME/BookProps/edition-moves/`（未設定時は `~/.local/share` 配下）にある。Vault や書籍 JSON には含まれない。
- **同期：** 書籍ノートは既存の方法で同期できるが、Book Props の設定ファイル `plugins/book-props/data.json` は端末間で上書きしない。接続先は端末ごとに設定する。[同期で検出できない競合](requirements.md#端末と同期)にも注意する。

## 更新と切り戻し

**拡張とプラグインは一緒に更新する。** 版ごとの購入希望に片方しか対応していないと、接続済みでも照合や版の登録・変更はできない。ペアリング、接続状態の確認、「同じ購入の結果を再確認」は引き続き使える。

1. Vault と現在の両成果物をバックアップする。Chrome 拡張と Obsidian プラグインを無効にし、Obsidian を閉じる。結果不明の購入があっても、拡張をアンインストールしたり、保留を解除したりしない。
2. 同じ新版の ZIP から両方を置き換える。Obsidian は `main.js` と `manifest.json` だけを差し替え、`data.json` は残す。Chrome は元の拡張フォルダの中身を差し替える。別の場所から読み込むと、以前の保留記録を引き継げない。
3. 両方を有効にし、`chrome://extensions/` で Book Props を再読み込みする。まだデータの扱いに同意していないか、同意した後に説明が変わった場合は拡張の接続設定が開くので、[ペアリングして確認する](#ペアリングして確認する)の手順2に従って同意する。0.13.0 以前から更新した場合は、同意していても初回だけ同意し直す。再読み込みで接続用フォルダの許可が切れた場合は、同じ節の手順4に従って許可し直す。v0.2.0 以前から更新した場合は、接続用フォルダを使った新しいペアリングを初回だけ行う。v0.3.0 から更新した場合は、接続用フォルダがホームの `Book Props\<Vault名>` に移り、旧フォルダ `Book Props <識別子>` は自動で削除される。新しいフォルダで初回だけペアリングし直す。0.4.0 から更新した場合は、接続用フォルダを選び直さなくてよい。結果不明の購入が残っている場合は、購入した Vault と書籍フォルダに接続し、「同じ購入の結果を再確認」を選ぶ。

従来の購入希望は「欲しい（版未指定）」として残る。希望する版で「欲しい本に追加」を選ぶと、その版に希望が移る。購入を登録すれば版未指定の希望は外れる。「所持を記録」では外れない。版を指定せずに希望だけを外すときは、Obsidian の「書籍を登録・編集」で「版未指定の購入希望を解除」を選ぶ。[購入希望と解除](requirements.md#購入希望と解除)を参照。

以前作った `本の一覧.base` は自動では変わらない。「欲しい本」に版ごとの希望も含めるには、手を加えた一覧を別名で残してから「本の一覧を作る」で作り直す。

v0.1.0 で Chrome に登録した証明書は、新版では使わない。旧版へ戻さないことを確認した後、登録した Chrome プロファイルの `chrome://certificate-manager/` で、旧版で控えた SHA-256 指紋と一致する Book Props の証明書だけを削除できる。一致を確認できない証明書には触れない。

問題が起きたら、先に両方を無効にする。書籍ノートは通常の Markdown なので、プラグインなしで開ける。旧版に戻すには、両方の成果物を同じ旧版に戻し、Obsidian を閉じて更新前の `data.json` を復元する。v0.3.0 へ戻した場合、旧接続用フォルダは削除済みなので、接続設定を適用し直してペアリングする。通常はノートを戻す必要はない。ノートも戻す場合は、更新後の変更を失わないよう現在の Vault を別に保存し、バックアップとの差分を確認する。

利用をやめる場合は、Obsidian の Book Props 設定で「ペアリングを解除」を押してから、Chrome の拡張を削除し、Obsidian のプラグインを無効にする。Obsidian を閉じれば `plugins/book-props/` を取り除ける。書籍ノートは削除しなくてよい。

## 任意：配布物の検証

ZIP の SHA-256 を確認する場合は、同じ Release から `SHA256SUMS` も取得し、ZIP と同じフォルダに置く。
そのフォルダで Windows PowerShell を開き、ファイル名を取得した版に合わせて実行する。
ハッシュが一致しなければ、その ZIP は展開しない。

```powershell
$zip = 'book-props-0.5.0.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip -ErrorAction Stop).Hash.ToLowerInvariant()
$listed = Get-Content -LiteralPath '.\SHA256SUMS' -ErrorAction Stop
if ($listed -cnotcontains "$hash  $zip") { throw 'ダウンロードした ZIP の SHA-256 が一致しません。' }
'SHA-256 が一致しました。'
```

その ZIP が GitHub Release に登録された添付ファイルであり、指定したワークフローでビルドされたことまで確認する場合は、`github.com` に認証済みの [GitHub CLI](https://cli.github.com/) で次を実行する。
`$tag` は取得した版に合わせる。
どちらかが失敗したら、その ZIP は展開しない。

```powershell
& {
  $tag = '0.5.0'
  $zip = "book-props-$tag.zip"
  Get-Command gh -CommandType Application -ErrorAction Stop | Out-Null
  gh release verify-asset $tag $zip --repo YukiIto1999/book-props
  if ($LASTEXITCODE -ne 0) { throw '公式 Release の添付ファイルとして検証できません。' }
  gh attestation verify $zip --repo YukiIto1999/book-props --signer-workflow YukiIto1999/book-props/.github/workflows/release.yml --source-ref "refs/tags/$tag"
  if ($LASTEXITCODE -ne 0) { throw 'ビルドの証明を検証できません。' }
}
```

0.4.0 までの Release では、タグとファイル名の版に `v` が付く（例：`v0.4.0`、`book-props-v0.4.0.zip`）。

Linux で SHA-256 だけを確認する場合は、ダウンロードした添付ファイルと `SHA256SUMS` を置いたフォルダで `sha256sum --check --ignore-missing SHA256SUMS` を実行する。
