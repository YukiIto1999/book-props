[English](README.md) | [日本語](README.ja.md)

# Book Props

Keep your books in Obsidian, one note per book, and see on bookstore pages whether you already own a book or want it. Book Props is an Obsidian plugin with a companion extension for Chrome and other Chromium-based browsers.

## Features

- One Markdown note per book. A revised edition counts as a separate edition; print and digital copies with the same content count as one edition. You can own the first edition and want the second, or want both.
- Register and edit books, browse and filter your shelf, move editions between books, archive and restore records, and import or export JSON, all from Obsidian commands.
- Look up bibliographic data by ISBN or title in the National Diet Library Search, or from a supported product page.
- Register books without an ISBN. Record and search for JAN/EAN, Amazon ASIN, Japanese magazine codes and legacy Japanese book codes by edition. Magazine and legacy codes alone do not identify an edition.
- On supported product pages (Amazon.co.jp, Rakuten Books, VALUE BOOKS, BOOKOFF Online, NETOFF, Kinokuniya, BOOK☆WALKER, Suruga-ya, Nihon no Furuhon-ya, BOOTH, Toranoana, Melonbooks), the extension shows whether you own or want the edition on the page and lists other editions separately. From its popup you can record a purchase or a wish, or open the note in Obsidian.

The interface is in Japanese.

## Requirements

- Obsidian 1.13.7 or later on Windows or Linux desktop.
- Chrome or another Chromium-based browser on the same computer, for the extension. Vivaldi is also tested.
- On mobile you can read the synced notes, but the plugin and the extension do not run.

## Installation

Install the Obsidian plugin from **Settings → Community plugins → Browse** by searching for “Book Props”, or from its [directory page](https://community.obsidian.md/plugins/book-props).

Install the browser extension from the [Chrome Web Store](https://chromewebstore.google.com/detail/book-props/nicjffaofhbhahkdmknplongeakgmffp); it also works in Chromium-based browsers such as Vivaldi. For Microsoft Edge, it is also available from [Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/cdlonibcchipnjamcpjpipacapdimjmb). The [installation guide (Japanese)](docs/installation.md) shows how to pair the plugin and the extension. Setup does not need certificate registration, a helper executable, or the GitHub CLI.

To install a specific version by hand, download `book-props-<version>.zip` from the [latest GitHub Release](https://github.com/YukiIto1999/book-props/releases/latest); it contains both the plugin and the extension.

Each release also attaches `main.js` and `manifest.json` for Obsidian, and `book-props-chrome-<version>.zip` for the Chrome Web Store and Edge Add-ons. They hold the same files as the ZIP.

The browser automatically updates an extension installed from a store. To update the plugin, select **Check for updates** under **Settings → Community plugins** in Obsidian. The two work together when both are 0.16.0 or later, even if their version numbers differ. If only one of them is older than that, the extension may be unable to check or change your records. If you installed them from the ZIP, [replace both with the same version (Japanese)](docs/installation.md#更新と切り戻し).

## Usage

1. In Obsidian, open **Settings → Book Props** and set the books folder of your vault.
2. Under **Chromeとの接続** (Connection with Chrome), select **接続を始める** (Start connecting). The plugin creates a connection folder named after your vault under `Book Props` in your home folder.
3. When you install the extension, it opens its connection settings with a notice of the data it reads and where it sends it. Read it and select **同意して使い始める** (Agree and start). Until you agree, the extension reads no pages and does not connect to Obsidian. You can withdraw with **同意を取り消す** (Withdraw consent) on the same page.
4. In the extension's connection settings, select **接続用フォルダを選ぶ** (Choose the connection folder), choose that folder, and allow the browser to edit it.
5. Open a book on a supported store. Use the popup to check ownership and wishes, and change the record of that edition with **購入として登録** (Record as purchased), **欲しい本に追加** (Add to wanted books), or **購入希望を解除** (Remove the wish).
6. If the extension shows **接続用フォルダの許可が切れています** (The permission for the connection folder has expired), which can happen after you close its settings or restart the browser, select **今後も自動で接続する** (Connect automatically from now on) in its settings and allow access again. Choosing the option to allow on every visit keeps it connected from then on.

Use the commands **書籍を登録・編集** (Register or edit a book), **本棚を開く** (Open the bookshelf), and **本・版を管理** (Manage books and editions) to work with your books in Obsidian. New book notes are named after the title with an eight-character code of the book ID, such as `リーダブルコード (7b91b5a8).md`. Books with the same title get different names in the same folder. Even when two devices register books with the same title before syncing, the names practically never match: both books would also need the same eight-character code, a chance of about one in four billion. You may rename notes freely. Notes created by 0.7.0 or earlier are named after the book ID, and notes whose title you normalised with **本の表記をそろえる** (Normalise book details) keep a name built from the older title; the command **ファイル名を書名に合わせる** (Rename files to match titles) lists each such note with its current and new name and renames the ones you choose. Links to them are updated only when **Automatically update internal links** is on under **Settings → Files and links**, so turn it on before running the command if other notes link to your book notes.

To record how far you have read a book (未読 unread, 読書中 reading, 再読中 rereading, 読了 finished, 参照用 reference), open its note and use the command **読書状態を変える** (Change the reading status), or pick a status in the row of the book in **本棚を開く**. Both can also set it back to 未設定 (unset). A status picked in a shelf row is saved at once, and the focus moves to the next book's status. To set many books at once, set the shelf's reading-status filter to 未設定, tick the books or select **表示中の本をすべて選ぶ** (Select all shown books), then choose a status under **選んだ本の読書状態** (Reading status for the selected books) and select **選んだ本に付ける** (Apply to the selected books). The shelf never changes the finish date (読了日). When **読書状態を変える** switches a book to 読了 and its finish date is empty, it fills in today's date, which you can change or clear before saving; a finish date already in the note changes only when you edit it. A finished book without a finish date shows **読了日を入れる** (Enter the finish date) in its shelf row.

The command **本の一覧を作る** (Create the book list) creates `本の一覧.base` ("book list") at the root of your vault and opens it. This Obsidian Bases file lists the books in your books folder in the views 表紙 (covers), すべての本 (all books), 分類別 (by classification section), 細目別 (by classification subsection), 類別 (by main class), 出版社別 (by publisher), 著者別 (by author), 欲しい本 (wanted), and 読書状態別 (by reading status). The classification views use the three-digit sections, four-digit subsections, and ten main classes of the Nippon Decimal Classification. If a file with that name already exists, the command opens it without changing it; to create it again, for example after changing the books folder, delete the file first. Grouping by a list would put each combination of authors or publishers in its own group, so the author view groups by the first author and the publisher view by the edition publishers joined with 「・」. To see the books that share an author with the book you are reading, embed `![[本の一覧.base#同じ著者の本]]` in its note, or move `本の一覧.base` to the right sidebar and choose the view 同じ著者の本 (books by the same author).

### Purchases and wishes

An edition can be owned, wanted, or neither. If you want both the first and second editions, buying the first leaves the second on your list. Buying the second clears both wishes. Other wishes are cleared only when you buy an edition you wanted and a publisher's previous ISBN or comparable edition numbers identify an older edition. Recording a copy you already own (**所持を記録**, Record as owned) clears only that edition's wish. Undoing ownership never restores wishes.

Wishes saved without an edition in earlier versions appear as **欲しい（版未指定）** (Wanted, edition not specified). Use **欲しい本に追加** on a particular edition to move the wish there, or record a purchase to clear it. To remove just the unspecified wish, choose **書籍を登録・編集 → 版未指定の購入希望を解除** (Remove the wish without an edition) in Obsidian. If you use a previously generated `本の一覧.base`, rename the file and run **本の一覧を作る** again to include edition wishes in the **欲しい本** (wanted) view.

## Network use, files outside the vault, and privacy

- **National Diet Library Search.** When you look up a book by ISBN or title, the plugin sends what you typed to `https://ndlsearch.ndl.go.jp/api/opensearch` and reads the results.
- **National Diet Library Search, after a registration from the extension.** When the extension records a purchase, an owned book, or a wish for a book with an ISBN, the plugin saves the note first and then sends that ISBN to the same address to align the title, authors, publisher, and series with the library's record, and to add the library's Nippon Decimal Classification number when the book has none. Requests go one at a time with a pause between them. When the service answers that it is busy, the plugin waits and asks again, up to three more times. Books whose check could not finish stay marked in their notes, and the plugin asks again for them when Obsidian starts and every hour while it is open. It never does this for the ownership check that shows the badge. The command **本の表記をそろえる** (Normalise book details) sends the ISBNs of your books only when you tick its National Diet Library option.
- **Hanmoto.com (optional).** To recognise an older edition even when the title or subtitle changed, open a book note, run **本の表記をそろえる** and select **版元ドットコムで旧版のISBNを調べる** (Look up earlier ISBNs on Hanmoto.com). The plugin sends the selected books' ISBNs to `https://www.hanmoto.com/bd/isbn/`. It records explicit references to earlier ISBNs only on notes you approve. You need not register the older edition. Enable **登録後に旧版のISBNを調べる** (Look up earlier ISBNs after registration) in the plugin settings to do this automatically after registrations from the extension. Looking at a product page never triggers this request.
- **Store product pages.** When you look up a book by a product URL, the plugin downloads that page from the supported store, without its query string.
- **Cover images.** A book note keeps the address of its cover image, taken from the product page or typed by you. The plugin itself does not download covers, but when you open the 表紙 (covers) view of `本の一覧.base`, Obsidian loads each image from its address, usually the store's image server.
- **Connection to the browser extension.** The plugin listens only on `127.0.0.1` and accepts the extension on the same computer. Book data travels inside TLS 1.3. Book Props has no server of its own.
- **Files outside the vault.** The connection folder `~/Book Props/<vault name>/` holds the local address, an opaque identifier of the books folder, the current TLS trust anchor, and one-time pairing proofs. It holds no books, keys, or session tokens, and is deleted when you unpair or change the books folder. Moving an edition between books keeps a recovery copy of the moved edition in `%LOCALAPPDATA%\BookProps\edition-moves\` on Windows or `$XDG_DATA_HOME/BookProps/edition-moves/` on Linux (`~/.local/share` when unset).
- **External program.** On Windows, the plugin runs the built-in Windows PowerShell to check that only your account can write to the connection folder.
- **Browser extension.** After you agree in its settings, the extension checks whether a supported product page describes a book. It sends book details and identifiers only to Obsidian on the same computer, never the page address or description. See the [privacy policy](PRIVACY.md).

Book Props has no telemetry, ads, accounts, or payments.

## Development

[CONTRIBUTING (Japanese)](CONTRIBUTING.md) covers the development environment, verification, and releases. See the [documentation index (Japanese)](docs/README.md) for requirements and architecture.

## License

Book Props is available under the [MIT License](LICENSE). Licenses of bundled third-party code and data are in `THIRD-PARTY-NOTICES.txt` attached to each release.

The plugin compares traditional and modern kanji using a table adapted from [hakatashi/kyujitai.js](https://github.com/hakatashi/kyujitai.js) ([MIT License](core/vault/data/kyujitai/NOTICE.txt)).

The plugin uses the API of the [National Diet Library Search](https://ndlsearch.ndl.go.jp/). Lookup results, and the titles, authors, publishers, series, and Nippon Decimal Classification numbers that the plugin writes into book notes after registrations from the extension or through **本の表記をそろえる** (Normalise book details), come from the [National Diet Library catalogue (国立国会図書館蔵書)](https://ndlsearch.ndl.go.jp/help/api/provider#opac), provided by the National Diet Library and obtained through the National Diet Library Search API. They are licensed under the [Creative Commons Attribution 4.0 International License](https://creativecommons.org/licenses/by/4.0/legalcode).

The Nippon Decimal Classification (NDC) class names that the plugin writes next to a book's classification number come from the [NDC9 data of the Japan Library Association Classification Committee](https://www.jla.or.jp/committees/bunrui/ndc-data/) (日本図書館協会分類委員会「NDCデータ」ndc9), licensed under [CC BY](https://creativecommons.jp/licenses/). Book Props extracts only the names; the changes are described in [`core/vault/data/ndc9/NOTICE.txt`](core/vault/data/ndc9/NOTICE.txt).
