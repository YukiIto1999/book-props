import assert from "node:assert/strict";
import test from "node:test";
import { notes as noteFormat } from "./core.mjs";

const readable = "9784873115658";
const ndlAlternate = {
  isbn: readable,
  title: "別の書名",
  authors: ["Dustin Boswell", "角 征典"],
  authorRoles: [{ name: "角 征典", role: "訳" }],
};
const editionId = "9b6e4d5e-8a43-4c1b-9d0e-1f2a3b4c5d6e";
const otherIsbn = "9784062880046";
const aliasNote = () =>
  noteFormat.create({
    id: "8b6e4d5e-8a43-4c1b-9d0e-1f2a3b4c5d6e",
    title: "リーダブルコード",
    volume: "1",
    authors: ["ダスティン・ボズウェル"],
    wanted: false,
    editions: [
      {
        id: editionId,
        owned: true,
        isbns: [readable, otherIsbn],
        alternates: [
          ndlAlternate,
          { isbn: otherIsbn, title: "リーダブルコード 第2巻", volume: "2", partTitle: "応用" },
        ],
      },
    ],
    appliedPurchases: [],
  });

void test("ISBNごとの別の表記は、役割を含めて本ページに書き、そのまま読み、案の一覧で置き換えられる", () => {
  const raw = aliasNote();
  assert.match(raw, /alternates:/);
  assert.match(raw, /part-title: 応用/);
  const { book } = noteFormat.read(raw);
  assert.equal(book.title, "リーダブルコード");
  assert.deepEqual(book.authors, ["ダスティン・ボズウェル"]);
  assert.deepEqual(book.editions[0].alternates, [
    ndlAlternate,
    { isbn: otherIsbn, title: "リーダブルコード 第2巻", volume: "2", partTitle: "応用" },
  ]);

  const replaced = noteFormat.reviseBibliography(raw, {
    editions: [{ id: editionId, alternates: [{ isbn: otherIsbn, authors: ["別の著者"] }] }],
  });
  assert.deepEqual(noteFormat.read(replaced).book.editions[0].alternates, [
    { isbn: otherIsbn, authors: ["別の著者"] },
  ]);
  assert.equal(noteFormat.reviseBibliography(replaced, { editions: [] }), replaced);
  const cleared = noteFormat.reviseBibliography(replaced, {
    editions: [{ id: editionId, alternates: [] }],
  });
  assert.equal(noteFormat.read(cleared).book.editions[0].alternates, undefined);
  assert.doesNotMatch(cleared, /alternates/);
});

void test("版のISBNから外したISBNの別の表記は読まず、ISBNを戻してもよみがえらない", () => {
  const raw = aliasNote();
  // 手でISBNを外した本ページ。別の表記の行は残っている。
  const removed = raw.replace(new RegExp(`\\n +- ["']?${otherIsbn}["']?(?=\\n)`), "");
  assert.notEqual(removed, raw);
  const edition = noteFormat.read(removed).book.editions[0];
  assert.deepEqual(edition.isbns, [readable]);
  assert.deepEqual(edition.alternates, [ndlAlternate]);

  const restored = noteFormat.editEdition(removed, { ...edition, isbns: [readable, otherIsbn] });
  const back = noteFormat.read(restored).book.editions[0];
  assert.deepEqual(back.isbns, [readable, otherIsbn]);
  assert.deepEqual(back.alternates, [ndlAlternate]);
  assert.doesNotMatch(restored, /第2巻/);

  // 版のISBNを変えない編集は、別の表記の行に触れない。
  const relabeled = noteFormat.editEdition(removed, { ...edition, label: "新装版" });
  assert.match(relabeled, /第2巻/);
  assert.deepEqual(noteFormat.read(relabeled).book.editions[0].alternates, [ndlAlternate]);
});

void test("別の本へ移す版は、ISBNごとの別の表記を持ったまま移る", () => {
  const captured = noteFormat.captureEdition(aliasNote(), editionId);
  const destination = noteFormat.create({
    id: "cb6e4d5e-8a43-4c1b-9d0e-1f2a3b4c5d6e",
    title: "移動先の本",
    authors: [],
    wanted: false,
    editions: [],
    appliedPurchases: [],
  });
  const moved = noteFormat.insertTransferredEdition(destination, captured);
  assert.deepEqual(noteFormat.read(moved).book.editions[0].alternates, [
    ndlAlternate,
    { isbn: otherIsbn, title: "リーダブルコード 第2巻", volume: "2", partTitle: "応用" },
  ]);
});

void test("版の別の表記は、ISBNの重複や形式の誤りがあれば本ページを読めないものとする", () => {
  const raw = aliasNote();
  const alias = new RegExp(`isbn: ["']?${otherIsbn}["']?`);
  const duplicated = raw.replace(alias, `isbn: "${readable}"`);
  assert.notEqual(duplicated, raw);
  assert.throws(() => noteFormat.read(duplicated));
  assert.throws(() => noteFormat.read(raw.replace(alias, `isbn: "4873115655"`)));
});
