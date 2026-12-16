import type { Reply } from "./outcomes.ts";

type Observation = Extract<Reply, { kind: "observed" }>;

function addOtherEditions(
  lines: string[],
  { ownership, wanted, otherOwned, otherWanted }: Observation,
) {
  if (Array.isArray(otherOwned) && Array.isArray(otherWanted)) {
    lines.push(`${otherOwned.join("、")}：所持`, `${otherWanted.join("、")}：欲しい`);
  } else if (otherOwned) {
    lines.push(ownership === "sameEdition" ? "別版も所持" : "別版所持");
  } else if (otherWanted) {
    lines.push(wanted ? "別版も欲しい" : "別版が欲しい");
  }
}

function observedLabel(observation: Observation, manual: boolean): string {
  const { ownership, wanted, unknownWish, unspecifiedWish } = observation;
  if (ownership === "undetermined") return "判定不能";
  const lines: string[] = [];
  if (ownership === "sameEdition") lines.push("所持");
  if (wanted) lines.push("欲しい");
  if (ownership === "unknownEdition") lines.push("所持（版不明）");
  if (unknownWish) lines.push("欲しい（版不明）");
  addOtherEditions(lines, observation);
  if (unspecifiedWish) lines.push("欲しい（版未指定）");
  return lines.length ? lines.join("\n") : manual ? "未所持" : "";
}

export function statusLabel(reply: Reply, manual: boolean): string {
  if (reply.kind === "observed") return observedLabel(reply, manual);
  if (reply.kind === "unreadable")
    return manual
      ? "確認不可\n読めない書籍記録があります。「Obsidianで記録を確認」から開いて修正してください。"
      : "確認不可\n読めない書籍記録があります。拡張からObsidianで確認してください。";
  // Without consent the page was never read, so there is nothing to tell on the page itself.
  if (reply.kind === "consentRequired")
    return manual
      ? "使い始めるには、データの扱いへの同意が必要です。「接続設定・対応サイト」を開き、説明を読んで同意してください。"
      : "";
  if (!manual) return "確認不可";
  switch (reply.kind) {
    case "saved":
      return "Vaultに保存しました。";
    case "replayed":
      return "Vaultへの保存を確認しました。";
    case "opened":
      return "Obsidianで開きました。";
    case "unknown":
      return "保存結果は不明です。新たに登録せず、同じ購入の結果を再確認してください。";
    case "forgotten":
      return "保留を解除しました。購入がVaultに保存されたかは確認していません。もう一度登録する前に、Obsidianで記録を確認してください。";
    case "scopeMismatch":
      return "この保留は、いまペアリングしている先とは別のVaultまたは書籍フォルダで購入したものです。購入時の書籍フォルダでペアリングし直して再確認するか、そのVaultで記録を確認してから保留を解除してください。";
    case "manualCheck":
      return "この保留には購入時のVaultと書籍フォルダの記録がないため、自動では再確認できません。Obsidianで記録を確認してから保留を解除してください。";
    case "needsInput":
      return "本か版を特定できません。Obsidianで対象を確認してください。";
    case "unauthorized":
      return "確認不可\nObsidian を開き、拡張の接続設定を確認してください。";
    case "invalidRequest":
      return "操作を受け付けられません。拡張とObsidianのBook Propsを両方とも更新してください。";
    case "conflict":
      return "競合を検出しました。対象をObsidianで確認してください。";
    case "pageChanged":
      return "開いているページの本が変わりました。書名を確かめてから、もう一度選んでください。";
    case "notSaved":
      return "保存しませんでした。";
    case "unavailable":
      return "確認不可\nObsidianを開き、Book Props の設定で書籍フォルダと受付の状態を確かめてください。";
    default:
      return "操作を完了できませんでした。";
  }
}
