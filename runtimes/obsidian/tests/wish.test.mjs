import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { chooseRecord } from "../src/adapters/bibliography-sources.ts";
import { readNdlItems } from "../src/adapters/ndl-records.ts";
import { resultMessage } from "../src/views/registration-messages.ts";
import { first, key, library, original, product, row, scope } from "./catalog-fixture.mjs";
import { core, notes as noteFormat } from "./core.mjs";

const isbn = "9784569857152";

function onlyBook(notes) {
  assert.equal(notes.size, 1);
  const [[, raw]] = notes;
  return noteFormat.read(raw).book;
}

const editionsOf = (book) =>
  book.editions.map(({ owned, isbns, publisher }) => ({ owned, isbns, publisher }));

void test("商品ページから付けた購入希望は、NDLの表記を添えた後も同じ商品ページで見つかり、二度目で本を増やさない", async () => {
  const xml = readFileSync(new URL(`./fixtures/ndl/isbn-${isbn}.xml`, import.meta.url), "utf8");
  const record = chooseRecord(readNdlItems(xml), isbn, core);
  const { notes, catalog } = scope(undefined, undefined, library(new Map([[isbn, record]])));
  // Amazonの商品ページは、書名に読みを添え、イラストの担当まで著者に並べる。
  const page = {
    title: "夜廻(よまわり)三",
    authors: ["日本一ソフトウェア", "黒 史郎", "溝上 侑（日本一ソフトウェア）"],
    isbns: [isbn],
    publisher: "PHP研究所",
  };
  const wish = { action: "setWish", product: page, lookup: true };
  assert.equal((await catalog.execute(wish)).kind, "saved");
  await catalog.bibliography.request();
  const book = onlyBook(notes);
  // 本の書名と著者は商品ページのそろえた表記のまま残し、NDLの表記はISBNに添える。
  const plain = scope();
  await plain.catalog.execute({ action: "setWish", product: page });
  const aligned = onlyBook(plain.notes);
  assert.equal(book.title, aligned.title);
  assert.deepEqual(book.authors, aligned.authors);
  const [alternate, ...rest] = book.editions[0].alternates;
  assert.deepEqual(rest, []);
  assert.equal(alternate.isbn, isbn);
  assert.equal(alternate.title ?? book.title, "夜廻三");
  assert.deepEqual(alternate.authors ?? book.authors, ["日本一ソフトウェア", "黒 史郎"]);
  assert.equal(book.wanted, false);
  assert.equal(book.editions[0].wanted, true);

  const inspected = await catalog.execute({ action: "inspect", product: page });
  assert.equal(inspected.kind, "observed");
  assert.equal(inspected.outcome.wanted, true);
  assert.equal(inspected.outcome.ownership, "unowned");
  const stored = new Map(notes);
  const again = await catalog.execute(wish);
  assert.equal(again.kind, "observed");
  assert.equal(resultMessage(again, "setWish"), "この版はすでに欲しい本に入っています。");
  assert.deepEqual(notes, stored);
  assert.deepEqual(editionsOf(onlyBook(notes)), [
    { owned: false, isbns: [isbn], publisher: "PHP研究所" },
  ]);
});

void test("ISBNがなくても希望は一つの版に付き、版を選び直しての重複操作では何も書かない", async () => {
  const { notes, catalog } = scope();
  const page = { title: "夜廻三", authors: ["黒 史郎"] };
  const saved = await catalog.execute({ action: "setWish", product: page });
  assert.equal(saved.kind, "saved");
  const book = onlyBook(notes);
  assert.equal(book.wanted, false);
  assert.deepEqual(book.editions, [{ id: saved.editionId, owned: false, wanted: true, isbns: [] }]);
  const wanted = new Map(notes);
  const ambiguous = await catalog.execute({ action: "setWish", product: page });
  assert.equal(ambiguous.kind, "needsInput");
  assert.equal(ambiguous.outcome.decision.kind, "chooseEdition");
  assert.equal(ambiguous.outcome.decision.newEdition, true);
  const selected = {
    product: page,
    selection: { bookId: book.id, editionId: saved.editionId },
  };
  const added = await catalog.execute({ action: "setWish", ...selected });
  assert.equal(resultMessage(added, "setWish"), "この版はすでに欲しい本に入っています。");
  assert.deepEqual(notes, wanted);

  assert.equal((await catalog.execute({ action: "clearWish", ...selected })).kind, "saved");
  const unwanted = new Map(notes);
  const cleared = await catalog.execute({ action: "clearWish", ...selected });
  assert.equal(resultMessage(cleared, "clearWish"), "この版は欲しい本に入っていません。");
  assert.deepEqual(notes, unwanted);
  const unknown = await catalog.execute({
    action: "clearWish",
    product: { title: "別の本", authors: ["誰か"] },
  });
  assert.equal(resultMessage(unknown, "clearWish"), "変更対象がありません。");
});

void test("版のない購入希望の本にISBNを添えて購入希望を付けると、そのISBNを未所有の版として残す", async () => {
  const { notes, catalog } = scope();
  notes.set(
    "Books/夜廻三.md",
    noteFormat.create({
      id: "5b6e4d5e-8a43-4c1b-9d0e-1f2a3b4c5d6e",
      title: "夜廻三",
      authors: ["日本一ソフトウェア", "黒 史郎"],
      wanted: true,
      editions: [],
      appliedPurchases: [],
    }),
  );
  const page = { title: "夜廻三", authors: ["日本一ソフトウェア", "黒史郎"], isbns: [isbn] };
  assert.equal((await catalog.execute({ action: "setWish", product: page })).kind, "saved");
  const book = onlyBook(notes);
  assert.equal(book.wanted, false);
  assert.equal(book.editions[0].wanted, true);
  assert.deepEqual(editionsOf(book), [{ owned: false, isbns: [isbn], publisher: undefined }]);
});

void test("NDLの書名で第2版を持つ本は、Amazonの第3版のページで別版の所持と分かり、欲しい本に第3版を未所有の版として加える", async () => {
  const { notes, catalog } = scope();
  notes.set(
    "Books/体系的に学ぶ.md",
    noteFormat.create({
      id: "7bdc7e12-8a43-4c1b-9d0e-1f2a3b4c5d6e",
      title: "体系的に学ぶ安全なWebアプリケーションの作り方 : 脆弱性が生まれる原理と対策の実践",
      authors: ["徳丸 浩"],
      wanted: false,
      editions: [
        {
          id: "1e2d3c4b-5a69-4788-9a0b-c1d2e3f4a5b6",
          owned: true,
          label: "第2版",
          isbns: ["9784797393163"],
        },
      ],
      appliedPurchases: [],
    }),
  );
  const page = {
    title: "体系的に学ぶ 安全なWebアプリケーションの作り方 第3版 脆弱性が生まれる原理と対策の実践",
    authors: ["徳丸 浩"],
    isbns: ["9784815631338"],
  };
  const inspected = await catalog.execute({ action: "inspect", product: page });
  assert.equal(inspected.outcome.ownership, "otherEdition");
  assert.equal((await catalog.execute({ action: "setWish", product: page })).kind, "saved");
  const book = onlyBook(notes);
  assert.equal(book.wanted, false);
  assert.equal(book.editions[1].wanted, true);
  assert.deepEqual(
    book.editions.map(({ owned, label, isbns }) => ({ owned, label, isbns })),
    [
      { owned: true, label: "第2版", isbns: ["9784797393163"] },
      { owned: false, label: "第3版", isbns: ["9784815631338"] },
    ],
  );
});

const legacy = noteFormat.read(original).book;
const firstWish = { ...legacy.editions[0], owned: false, wanted: true };
const secondWish = {
  id: "1e2d3c4b-5a69-4788-9a0b-c1d2e3f4a5b6",
  label: product.label,
  isbns: product.isbns,
  owned: false,
  wanted: true,
};

function withEditions(editions, wanted = false) {
  return scope(noteFormat.create({ ...legacy, editions, wanted }));
}

function states(notes) {
  return onlyBook(notes).editions.map(({ owned, wanted }) =>
    owned ? "所持" : wanted ? "欲しい" : "未所持",
  );
}

void test("版の希望と版未指定の希望は互いに独立して解除できる", async () => {
  const { notes, catalog } = withEditions([firstWish, secondWish], true);
  const clear = { action: "clearWish", product: first };
  assert.equal((await catalog.execute(clear)).kind, "saved");
  assert.equal(onlyBook(notes).wanted, true);
  assert.deepEqual(states(notes), ["未所持", "欲しい"]);
  const before = notes.get(row);
  assert.equal((await catalog.execute(clear)).kind, "observed");
  assert.equal(notes.get(row), before);
  const unspecified = {
    action: "clearUnspecifiedWish",
    product: {},
    selection: { bookId: legacy.id },
  };
  assert.equal((await catalog.execute(unspecified)).kind, "saved");
  assert.equal(onlyBook(notes).wanted, false);
  assert.deepEqual(states(notes), ["未所持", "欲しい"]);
  const duplicate = await catalog.execute(unspecified);
  assert.equal(resultMessage(duplicate, unspecified.action), "版未指定の購入希望はありません。");
});

void test("以前からの所持は同じ版の希望だけを解除し、所持の取消でも希望を復活させない", async () => {
  const { notes, catalog } = withEditions([firstWish, secondWish], true);
  assert.equal((await catalog.execute({ action: "recordOwnership", product })).kind, "saved");
  assert.deepEqual(states(notes), ["欲しい", "所持"]);
  assert.equal(onlyBook(notes).wanted, true);
  const before = notes.get(row);
  const refused = await catalog.execute({ action: "setWish", product });
  assert.equal(refused.kind, "observed");
  assert.equal(
    resultMessage(refused, "setWish"),
    "この版は所持しているため、欲しい本に追加できません。",
  );
  assert.equal(notes.get(row), before);
  assert.equal((await catalog.execute({ action: "cancelOwnership", product })).kind, "saved");
  assert.deepEqual(states(notes), ["欲しい", "未所持"]);
  assert.equal(onlyBook(notes).wanted, true);
});

void test("版の編集は購入希望を保持し、所持に切り替えた版だけ希望を解除する", async () => {
  const { notes, catalog } = withEditions([firstWish, secondWish], true);
  const edit = (baseline, value) =>
    catalog.manage({ action: "editEdition", bookId: legacy.id, baseline, value });
  const edited = { ...secondWish, publisher: "手入力" };
  assert.equal(await edit(secondWish, edited), "saved");
  assert.deepEqual(onlyBook(notes).editions, [firstWish, edited]);
  assert.equal(await edit(edited, { ...edited, owned: true }), "conflict");
  assert.deepEqual(onlyBook(notes).editions, [firstWish, edited]);
  assert.equal(await edit(edited, { ...edited, owned: true, wanted: false }), "saved");
  assert.deepEqual(states(notes), ["欲しい", "所持"]);
  assert.equal(onlyBook(notes).wanted, true);
});

void test("希望した版の購入だけが、版数または直接の旧版ISBNで分かる旧版の希望を同時に解除する", async () => {
  const direct = {
    ...firstWish,
    id: "874c79b8-f25d-4c6b-8c84-3582922a7120",
    label: "別装",
    isbns: [isbn],
  };
  const purchased = {
    ...secondWish,
    publishedOn: "2020-01-01",
    predecessors: [{ isbn: product.isbns[0], previous: isbn }],
  };
  const unknown = {
    ...firstWish,
    id: "9d3c1b2a-7e6f-4a5b-9c8d-0e1f2a3b4c5d",
    label: "旧装版",
    isbns: ["9784000000017"],
    publishedOn: "1999-01-01",
  };
  const archived = {
    ...firstWish,
    id: "1138d5a4-65fe-4e5d-8df6-221d6292ead5",
    isbns: ["9784000000024"],
    archivedAt: "2025-01-01T00:00:00Z",
  };
  const newer = {
    ...firstWish,
    id: "44c09e2e-4f07-4bed-9a59-300146205363",
    label: "第3版",
    isbns: ["9784000000031"],
  };
  const editions = [firstWish, direct, purchased, unknown, archived, newer];
  const { notes, catalog } = withEditions(editions, true);
  const purchase = { action: "purchase", product, purchase: key() };
  assert.equal((await catalog.execute(purchase)).kind, "saved");
  assert.deepEqual(states(notes), ["未所持", "未所持", "所持", "欲しい", "欲しい", "欲しい"]);
  assert.equal(onlyBook(notes).wanted, false);
  assert.equal(onlyBook(notes).appliedPurchases[0].editionId, purchased.id);
  assert.equal((await catalog.execute({ action: "cancelOwnership", product })).kind, "saved");
  assert.deepEqual(states(notes), ["未所持", "未所持", "未所持", "欲しい", "欲しい", "欲しい"]);
});

void test("希望のない新版を買っても、希望のある旧版を買っても、別版の希望を残す", async () => {
  const { notes, catalog } = withEditions([firstWish, { ...secondWish, wanted: false }], true);
  const purchaseNew = { action: "purchase", product, purchase: key() };
  assert.equal((await catalog.execute(purchaseNew)).kind, "saved");
  assert.equal(onlyBook(notes).wanted, false);
  assert.deepEqual(states(notes), ["欲しい", "所持"]);

  const older = withEditions([firstWish, secondWish]);
  const purchase = { action: "purchase", product: first, purchase: key() };
  assert.equal((await older.catalog.execute(purchase)).kind, "saved");
  assert.deepEqual(states(older.notes), ["所持", "欲しい"]);
});

void test("購入直前に別の版へ付いた希望は、古い判定で解除しない", async () => {
  const { notes, catalog, files } = withEditions([{ ...firstWish, wanted: false }, secondWish]);
  const changed = noteFormat.create({
    ...legacy,
    editions: [firstWish, secondWish],
    wanted: false,
  });
  const process = files.process;
  files.process = async (path, change) => {
    notes.set(path, changed);
    return process(path, change);
  };
  const purchase = { action: "purchase", product, purchase: key() };
  assert.equal((await catalog.execute(purchase)).kind, "conflict");
  assert.equal(notes.get(row), changed);
});

void test("解除後に同じ版の希望が残っていたら保存できたと答えない", async () => {
  const { notes, catalog, files } = withEditions([firstWish]);
  const before = notes.get(row);
  const process = files.process;
  files.process = async (path, change) => {
    const saved = await process(path, change);
    notes.set(path, before);
    return saved;
  };
  assert.equal((await catalog.execute({ action: "clearWish", product: first })).kind, "unknown");
  assert.equal(notes.get(row), before);
});
