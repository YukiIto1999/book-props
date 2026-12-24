import type { Result } from "../catalog/catalog.ts";
import type { Action, Outcome } from "../core/catalog-core.ts";
import { identifierHint } from "./edition-identifiers.ts";
import { unspecifiedWishLabel } from "./shelf-fields.ts";

/** 登録画面から選べる操作。照合だけの操作は、拡張から届くときにしか使わない。 */
export type LocalAction = Exclude<Action, "inspect">;

export const actionLabels: Record<LocalAction, string> = {
  purchase: "購入として登録",
  recordOwnership: "所持を記録",
  setWish: "欲しい本に追加",
  clearWish: "購入希望を解除",
  clearUnspecifiedWish: "版未指定の購入希望を解除",
  cancelOwnership: "所持を取り消す",
};
/** 保存する前に、対象の選択か入力の修正が要る判定。 */
const choiceDecisions: readonly string[] = [
  "chooseBook",
  "chooseEdition",
  "insufficientEvidence",
  "conflictingEvidence",
  "invalidIsbn",
  "invalidIdentifier",
];
export const unreadableChoices = "確認不可。書籍フォルダを確認して、もう一度照合してください。";
export const changedDraft = "入力が変わりました。保存する前に照合結果を確認してください。";
export const confirmSave = "結果を確認し、もう一度「保存」を押してください。";

const operationMessages = {
  saved: "Vaultに保存しました。",
  replayed: "保存済みです。",
  conflict: "競合を検出しました。対象の本・版を確認してください。",
  unavailable: "確認不可。書籍フォルダと開いている編集画面を確認してください。",
  unknown: "保存結果を確認できません。再登録する前に本ページを確認してください。",
  notSaved: "保存しませんでした。",
  observed: "変更対象がありません。",
};

function unchangedMessage(action: LocalAction, { bookId, ownership, wanted }: Outcome): string {
  if (!bookId) return operationMessages.observed;
  if (action === "setWish" && ownership === "sameEdition")
    return "この版は所持しているため、欲しい本に追加できません。";
  if (action === "setWish" && wanted) return "この版はすでに欲しい本に入っています。";
  if (action === "clearWish" && !wanted) return "この版は欲しい本に入っていません。";
  if (action === "clearUnspecifiedWish") return "版未指定の購入希望はありません。";
  return operationMessages.observed;
}

/** 判定できない商品は、候補の本に所持本や欲しい本があることだけを示す。 */
function undeterminedLines({ otherOwned, otherWanted }: Outcome): string[] {
  const lines = ["判定不能"];
  if (otherOwned.length) lines.push("候補に所持本あり");
  if (otherWanted.length) lines.push("候補に欲しい本あり");
  return lines;
}

/** 閲覧中の版、別版、版未指定の順に、該当する状態だけを一行ずつ表示する。 */
function stateLines(outcome: Outcome): string[] {
  const { ownership, wanted, otherOwned, otherWanted, unknownWish, unspecifiedWish } = outcome;
  if (ownership === "undetermined") return undeterminedLines(outcome);
  const lines: string[] = [];
  if (ownership === "sameEdition") lines.push("所持");
  if (wanted) lines.push("欲しい");
  if (ownership === "unknownEdition") lines.push("所持（版不明）");
  if (unknownWish) lines.push("欲しい（版不明）");
  if (otherOwned.length && otherWanted.length) {
    lines.push(`${otherOwned.join("、")}：所持`, `${otherWanted.join("、")}：欲しい`);
  } else if (otherOwned.length) {
    lines.push(ownership === "sameEdition" ? "別版も所持" : "別版所持");
  } else if (otherWanted.length) {
    lines.push(wanted ? "別版も欲しい" : "別版が欲しい");
  }
  if (unspecifiedWish) lines.push(unspecifiedWishLabel);
  return lines.length ? lines : ["未所持"];
}

/** 変更できない理由と、他の購入希望にも及ぶ変更は、保存前に示す。 */
export function previewMessage(outcome: Outcome, action: LocalAction) {
  const { decision, unspecifiedWish } = outcome;
  const lines = stateLines(outcome);
  const needsInput = choiceDecisions.includes(decision.kind);
  if (needsInput) lines.push(resultMessage({ kind: "needsInput", outcome }, action));
  else if (decision.kind === "none") lines.push(unchangedMessage(action, outcome));
  else {
    if (unspecifiedWish && action === "setWish")
      lines.push("版未指定の購入希望をこの版に移します。");
    if (unspecifiedWish && action === "purchase") lines.push("版未指定の購入希望も解除します。");
    if (decision.kind === "update" && decision.clearedWishes?.length)
      lines.push(`旧版の購入希望も${decision.clearedWishes.length}件解除します。`);
  }
  return { lines, needsInput, canSave: !needsInput && decision.kind !== "none" };
}

/** 照合や保存の結果を、選んだ操作に合わせた一文にする。 */
export function resultMessage(catalogResult: Result, action: LocalAction): string {
  if (catalogResult.kind === "unreadable")
    return `確認不可。「${catalogResult.path}」を読み取れません。${catalogResult.reason} 記録を確認してください。`;
  if (catalogResult.kind === "observed") return unchangedMessage(action, catalogResult.outcome);
  if (catalogResult.kind !== "needsInput") return operationMessages[catalogResult.kind];
  const decision = catalogResult.outcome.decision;
  if (decision.kind === "invalidIsbn") return `ISBNを確認してください: ${decision.input}`;
  if (decision.kind === "invalidIdentifier")
    return identifierHint(decision.identifierKind, decision.input);
  if (decision.kind === "chooseEdition") return "版を特定できません。対象の版を選んでください。";
  if (decision.kind === "chooseBook")
    return "本を一つに特定できません。候補から対象を選んでください。";
  if (decision.kind === "conflictingEvidence")
    return "書誌と選択した記録が一致しません。対象と、ISBNなどの識別子を確認してください。";
  return "書誌だけでは特定できません。書名を入力し、対象の本を選ぶこともできます。";
}
