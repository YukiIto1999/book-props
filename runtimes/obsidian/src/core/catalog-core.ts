// 子プロセスやネイティブライブラリにせず、Wasmとして`main.js`に同梱する。どちらもOSごとのファイルを
// 別に配る必要があるが、コミュニティプラグインとして取得されるのは`main.js`、`manifest.json`、
// `styles.css`だけである。どちらかを別添のファイルや追加の導入なしに配れるようになるか、Wasmで
// 必要な動作と停止を保てなくなったら見直す。
import wasm from "../../../../pkg/book-props-vault/book_props_vault_bg.wasm";
import {
  admits,
  allowsStep,
  authorEntries,
  bookOptions,
  calendarDate,
  checkPortableNotes,
  conflictingPredecessors,
  decodePortableLibrary,
  describeRecord,
  encodePortableLibrary,
  expiredReceipts,
  initSync,
  inspect,
  isCanonicalIsbnList,
  missingMoveCopies,
  ndcClasses,
  ndcSection,
  ndcSubsection,
  normalizeIsbns,
  openShelf,
  pageAuthors,
  pageEdition,
  planChange,
  planEnrichment,
  planImport,
  planManagement,
  planMove,
  planReview,
  reconcile,
  restoreTargets,
  settleShelf,
  validIdentifiers,
  validWorkReferences,
} from "../../../../pkg/book-props-vault/book_props_vault.js";

export type {
  Action,
  Admission,
  BibliographyRequest,
  BibliographyRevision,
  Book,
  BookOptions,
  BooksRequest,
  BookStep,
  BookWrite,
  CatalogRequest,
  CatalogueRecord,
  ChangePlan,
  ChangeRequest,
  Citation,
  CitationRequest,
  CopiesRequest,
  CustomField,
  DescribedRecord,
  Edition,
  EditionOptions,
  EnrichmentPlan,
  ExpiryRequest,
  FieldKey,
  ImportPlan,
  ImportRequest,
  IsbnList,
  LookupAnswer,
  ManagementCommand,
  ManagementPlan,
  ManagementRequest,
  MoveCopy,
  MoveMarker,
  MovePlan,
  MoveRequest,
  MoveStage,
  NewBook,
  NoteFacts,
  OpenShelf,
  OptionsRequest,
  Outcome,
  PortableExport,
  PortableNote,
  PortableNotes,
  PortableProblem,
  PresentNote,
  RangeKind,
  Reading,
  ReadingStatus,
  ReceiptExpiry,
  ReceiptWrite,
  ReconcileRequest,
  Reconciliation,
  RestoreRequest,
  SettledShelf,
  ShelfBound,
  ShelfField,
  ShelfQuery,
  ShelfRecord,
  ShelfRequest,
  ShelfTag,
  ShelfView,
  StepRequest,
} from "../../../../pkg/book-props-vault/book_props_vault.js";

/**
 * 目録の規則を判定するcore。Vaultの読み書き、乱数、時計は持たない。
 * 使う側はこの値を受け取って呼び、coreの本体を自分では読み込まない。
 */
export type CatalogCore = Readonly<{
  inspect: typeof inspect;
  pageEdition: typeof pageEdition;
  pageAuthors: typeof pageAuthors;
  normalizeIsbns: typeof normalizeIsbns;
  isCanonicalIsbnList: typeof isCanonicalIsbnList;
  validIdentifiers: typeof validIdentifiers;
  validWorkReferences: typeof validWorkReferences;
  admits: typeof admits;
  planChange: typeof planChange;
  reconcile: typeof reconcile;
  expiredReceipts: typeof expiredReceipts;
  planManagement: typeof planManagement;
  allowsStep: typeof allowsStep;
  bookOptions: typeof bookOptions;
  planMove: typeof planMove;
  settleShelf: typeof settleShelf;
  missingMoveCopies: typeof missingMoveCopies;
  restoreTargets: typeof restoreTargets;
  calendarDate: typeof calendarDate;
  openShelf: typeof openShelf;
  decodePortableLibrary: typeof decodePortableLibrary;
  checkPortableNotes: typeof checkPortableNotes;
  conflictingPredecessors: typeof conflictingPredecessors;
  encodePortableLibrary: typeof encodePortableLibrary;
  planImport: typeof planImport;
  authorEntries: typeof authorEntries;
  describeRecord: typeof describeRecord;
  planEnrichment: typeof planEnrichment;
  planReview: typeof planReview;
  ndcSection: typeof ndcSection;
  ndcSubsection: typeof ndcSubsection;
  ndcClasses: typeof ndcClasses;
}>;

/** バンドルに埋め込んだcoreの本体を読み込み、使える状態にして返す。プラグインの起動で一度だけ呼ぶ。 */
export function startCatalogCore(): CatalogCore {
  initSync({ module: wasm });
  return {
    inspect,
    pageEdition,
    pageAuthors,
    normalizeIsbns,
    isCanonicalIsbnList,
    validIdentifiers,
    validWorkReferences,
    admits,
    planChange,
    reconcile,
    expiredReceipts,
    planManagement,
    allowsStep,
    bookOptions,
    planMove,
    settleShelf,
    missingMoveCopies,
    restoreTargets,
    calendarDate,
    openShelf,
    decodePortableLibrary,
    checkPortableNotes,
    conflictingPredecessors,
    encodePortableLibrary,
    planImport,
    authorEntries,
    describeRecord,
    planEnrichment,
    planReview,
    ndcSection,
    ndcSubsection,
    ndcClasses,
  };
}
