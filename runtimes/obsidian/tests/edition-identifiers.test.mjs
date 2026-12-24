import assert from "node:assert/strict";
import test from "node:test";
import { enteredIdentifiers, identifierProblem } from "../src/views/edition-identifiers.ts";
import { previewMessage, resultMessage } from "../src/views/registration-messages.ts";
import { editionDetails, editionName } from "../src/views/shelf-fields.ts";
import { editionSummary } from "../src/views/shelf-rows.ts";
import { scope } from "./catalog-fixture.mjs";

const jan = { kind: "ean", value: "4910123450124" };
const legacy = { kind: "legacyBook", value: "0395-110300-3524" };
const magazine = { kind: "magazine", value: "1234505" };

void test("空の行と前後の空白は保存せず、種類と値の組を入力の順に残す", () => {
  assert.deepEqual(
    enteredIdentifiers([
      { kind: "ean", value: " 4910123450124 " },
      { kind: "amazonAsin", value: "  " },
      { kind: "legacyBook", value: "0395-110300-3524" },
    ]),
    [jan, legacy],
  );
});

void test("保存できない識別子は、受け付けない一つの値と、その種類の直し方を示す", () => {
  const { catalog } = scope();
  assert.equal(identifierProblem(catalog, []), undefined);
  assert.equal(identifierProblem(catalog, [jan, legacy, magazine]), undefined);
  const wrongDigit = { kind: "ean", value: "4910123450123" };
  const problem = identifierProblem(catalog, [legacy, wrongDigit]);
  assert.match(problem, /^JAN \/ EANは.*: 4910123450123$/);
  // 確認数字は合っていて、先頭の番号だけで版の番号にならないJAN。
  for (const value of ["2000000000008", "20000004", "1910000000001", "1920000000000"]) {
    const hint = identifierProblem(catalog, [{ kind: "ean", value }]);
    assert.match(hint, new RegExp(`^JAN / EANは.*: ${value}$`));
  }
  const lower = { kind: "amazonAsin", value: "b00example" };
  assert.match(identifierProblem(catalog, [jan, lower]), /^ASINは.*: b00example$/);
});

void test("coreが受け付けなかった識別子は、照合の結果に種類ごとの直し方で出す", () => {
  const outcome = {
    ownership: "undetermined",
    wanted: false,
    unknownWish: false,
    unspecifiedWish: false,
    otherOwned: [],
    otherWanted: [],
    decision: { kind: "invalidIdentifier", identifierKind: "magazine", input: "123" },
  };
  assert.match(resultMessage({ kind: "needsInput", outcome }, "purchase"), /^雑誌コードは.*: 123$/);
});

void test("本を判定できなくても、候補に所持本や欲しい本があることは選ぶ前に示す", () => {
  const outcome = {
    ownership: "undetermined",
    wanted: false,
    unknownWish: false,
    unspecifiedWish: false,
    otherOwned: ["設計入門"],
    otherWanted: [],
    decision: { kind: "chooseBook", bookIds: ["a", "b"], newBook: true },
  };
  assert.deepEqual(previewMessage(outcome, "purchase").lines, [
    "判定不能",
    "候補に所持本あり",
    "本を一つに特定できません。候補から対象を選んでください。",
  ]);
});

void test("ISBN以外の識別子は版の名前を変えず、版の選択と本棚ではISBNと分けて並べる", () => {
  const isbn = "9784000000017";
  const editions = [
    { id: "a", owned: true, isbns: [isbn], identifiers: [jan] },
    { id: "b", owned: false, isbns: [], identifiers: [magazine, legacy] },
  ];
  const names = editions.map((edition) => editionName(edition, editions));
  assert.deepEqual(names, [isbn, "版 2"]);
  assert.equal(editionDetails(editions[0], names[0]), "JAN 4910123450124");
  assert.equal(
    editionDetails(editions[1], names[1]),
    "雑誌コード 1234505、旧書籍コード 0395-110300-3524",
  );
  const columns = new Set(["label", "isbn", "identifiers"]);
  assert.equal(
    editionSummary(editions[0], editions, columns),
    `ISBN ${isbn} · 所持 · JAN 4910123450124`,
  );
  assert.equal(
    editionSummary(editions[1], editions, columns),
    "版 2 · 未所持 · 雑誌コード 1234505、旧書籍コード 0395-110300-3524",
  );
  columns.delete("identifiers");
  assert.equal(editionSummary(editions[1], editions, columns), "版 2 · 未所持");
});
