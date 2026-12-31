/* tslint:disable */
/* eslint-disable */

/** A field the shelf shows, sorts by, or limits to a range: a standard field, or `custom:` and the name of a field the user added. */
export type FieldKey =
| "title"
| "author"
| "finishedOn"
| "label"
| "isbn"
| "identifiers"
| "publisher"
| "publishedOn"
| "cover"
| "purchasedOn"
| "purchasedFrom"
| `custom:${string}`;


/**
 * A book as the shelf reads it.
 */
export interface ShelfRecord {
    /**
     * Where the runtime keeps the book; it orders books that tie on everything else.
     */
    path: string;
    title: string;
    authors: string[];
    wanted?: boolean;
    archivedAt?: string;
    readingStatus?: string;
    finishedOn?: string;
    tags?: string[];
    customFields?: ShelfValue[];
    editions: Edition[];
}

/**
 * A book note to create.
 */
export interface NewBook {
    id: string;
    title: string;
    volume?: string;
    partTitle?: string;
    authors: string[];
    wanted: boolean;
    editions: EditionWrite[];
    appliedPurchases: ReceiptWrite[];
    authorRoles?: AuthorRole[];
    classification?: string;
}

/**
 * A book stored in the Vault.
 */
export interface Book {
    id: string;
    title: string;
    volume?: string;
    partTitle?: string;
    authors: string[];
    /**
     * Only a wish stored before wishes named editions. Never infer its target.
     */
    wanted: boolean;
    archivedAt?: string;
    editions: Edition[];
    /**
     * Purchases already applied to this book, kept to recognise a retried request.
     */
    appliedPurchases: Receipt[];
    /**
     * The edition move recorded on this book that has not settled.
     */
    pendingMove?: MoveMarker;
    /**
     * Fields the user added to the book; only management needs them.
     */
    customFields?: CustomField[];
    /**
     * The roles of the authors whose role is not plain authorship.
     */
    authorRoles?: AuthorRole[];
    /**
     * The lookups of the book's ISBNs that still wait, as the core recorded them.
     */
    pendingLookup?: string;
    /**
     * The book's NDC number as stored; the user may have written it by hand.
     */
    classification?: string;
    /**
     * How far the user has read the book; absent until the user sets it.
     */
    readingStatus?: ReadingStatus;
    /**
     * The day the user finished the book, as stored; the user may have written it by hand.
     */
    finishedOn?: string;
}

/**
 * A book whose shelf entry differs from its note while a move settles.
 */
export interface ShelfBook {
    id: string;
    /**
     * Editions still being copied here, shown only on the source until the move settles.
     */
    hidden: string[];
    /**
     * Show the edition recorded with this book's marker, which the note no longer holds.
     */
    backup: boolean;
}

/**
 * A book with the answers fetched so far for its ISBNs.
 */
export interface BibliographyRequest {
    book: Book;
    answers?: LookupAnswer[];
}

/**
 * A book's reading status and the day the user finished it, as its note keeps them.
 */
export interface Reading {
    status?: ReadingStatus;
    finishedOn?: string;
}

/**
 * A change to one book note. The runtime checks it against the latest content of the note just
 * before writing.
 */
export type BookStep = { kind: "setArchivedAt"; editionId?: string; before?: string; archivedAt?: string } | { kind: "addEdition"; edition: Edition } | { kind: "editEdition"; baseline: Edition; edition: Edition } | { kind: "updateCustomField"; baseline?: CustomField; value?: CustomField } | { kind: "setReading"; baseline: Reading; value: Reading } | { kind: "restoreEdition"; edition: Edition } | { kind: "markMove" } | { kind: "copyEdition"; edition: Edition } | { kind: "recordBackup"; marker: MoveMarker } | { kind: "clearMove"; marker: MoveMarker } | { kind: "cancelMove"; marker: MoveMarker };

/**
 * A command and the books it was read with.
 */
export interface ManagementRequest {
    command: ManagementCommand;
    books: Book[];
    /**
     * The runtime clock as an archive records it; the core never reads or formats time.
     */
    stamp: string;
    /**
     * The copy saved outside the Vault for the edition a `restoreMoveCopy` command names.
     */
    copy?: MoveCopy;
}

/**
 * A field the shelf can show and sort by.
 */
export interface ShelfField {
    key: FieldKey;
    /**
     * The name the user gave the field; absent for a standard field.
     */
    name?: string;
    /**
     * How a range of the field is entered; absent when the field takes no range.
     */
    range?: RangeKind;
}

/**
 * A field the user added to a book: its name, kind, and value.
 */
export type CustomField = { kind: "text"; name: string; value: string } | { kind: "date"; name: string; value: string } | { kind: "number"; name: string; value: number } | { kind: "boolean"; name: string; value: boolean } | { kind: "choice"; name: string; value: string; choices: string[] };

/**
 * A field the user added, with the text the runtime shows for its value. Search matches that
 * text, and sorting compares it unless the value is a number or a date.
 */
export interface ShelfValue {
    field: CustomField;
    text: string;
}

/**
 * A management command the user gave for one book.
 */
export type ManagementCommand = { action: "editEdition"; bookId: string; baseline: Edition; value: Edition } | { action: "addEdition"; bookId: string; value: Edition } | { action: "updateCustomField"; bookId: string; baseline?: CustomField; value?: CustomField } | { action: "setReading"; bookId: string; baseline: Reading; value: Reading } | { action: "archive"; bookId: string; editionId?: string } | { action: "restore"; bookId: string; editionId?: string } | { action: "move"; bookId: string; editionId: string; destinationId: string } | { action: "restoreMoveCopy"; bookId: string; editionId: string } | { action: "recoverMove"; bookId: string } | { action: "cancelMove"; bookId: string };

/**
 * A name as a page writes it, and the words the page sets beside it for what the person did.
 */
export interface PageCredit {
    name: string;
    role?: string;
    /**
     * Whether the page turns names around, as `Thomas,David` or `雅章, 村上`.
     */
    inverted?: boolean;
}

/**
 * A product to match against the books stored in the Vault.
 */
export interface CatalogRequest {
    action: Action;
    product: Product;
    books: Book[];
    selection?: Selection;
}

/**
 * A readable book note in the scope.
 */
export interface PresentNote {
    bookId: string;
    markdown: string;
    /**
     * The note records an edition move that has not settled.
     */
    moving: boolean;
}

/**
 * A record in the stored spelling, as a product the registration screen can fill in. An author
 * entry carries a role other than plain authorship in parentheses: `島田 浩二 (訳)`.
 */
export interface DescribedRecord {
    title: string;
    volume?: string;
    partTitle?: string;
    authors: string[];
    publisher?: string;
    /**
     * The publication statements in record order, a distributor keeping its `(発売)`; none when
     * they say no more than the publisher.
     */
    issuers?: string[];
    /**
     * The month of publication, as `YYYY-MM`.
     */
    publishedMonth?: string;
    label?: string;
    series?: string;
    /**
     * The NDC number of the record, from the newest NDC edition it states.
     */
    classification?: string;
}

/**
 * A tag as the shelf shows it, and the key that tells tags apart.
 */
export interface ShelfTag {
    name: string;
    key: string;
}

/**
 * An edition move recorded on the book the edition leaves.
 */
export interface MoveMarker {
    editionId: string;
    destinationId: string;
    /**
     * The runtime's digest of the edition's content when the move began.
     */
    digest: string;
    /**
     * The moved edition, recorded once the source no longer holds it.
     */
    backup?: MoveBackup;
}

/**
 * An edition of a stored book.
 */
export interface Edition {
    id: string;
    label?: string;
    owned: boolean;
    wanted?: boolean;
    isbns: string[];
    /**
     * Identifiers other than ISBNs, each in its canonical form.
     */
    identifiers?: EditionIdentifier[];
    /**
     * Other formats named by this listing. Never ownership, lookup or uniqueness keys.
     */
    workReferences?: EditionIdentifier[];
    archivedAt?: string;
    details?: Details;
    /**
     * The series or label a source states for each ISBN, kept with the ISBN.
     */
    series?: SeriesEntry[];
    /**
     * A cited ISBN belongs to a different edition and never implies ownership.
     */
    predecessors?: Predecessor[];
    /**
     * How the library's record of each live ISBN writes the book where it differs from the
     * stored text, so that listings in that spelling still match the book.
     */
    alternates?: Alternate[];
}

/**
 * An edition saved outside the Vault while it moved between two books.
 */
export interface MoveCopy {
    sourceId: string;
    destinationId: string;
    edition: Edition;
}

/**
 * An edition to add, or the ownership and blank values to write to a stored edition.
 */
export interface EditionWrite {
    id: string;
    owned: boolean;
    wanted: boolean;
    isbns: string[];
    identifiers?: EditionIdentifier[];
    workReferences?: EditionIdentifier[];
    issuers?: string[];
    publishedMonth?: string;
    label?: string;
    publisher?: string;
    publishedOn?: string;
    cover?: string;
    purchasedOn?: string;
    purchasedFrom?: string;
    series?: SeriesEntry[];
}

/**
 * An explicit old-edition reference, not another format of the ISBN that cites it.
 */
export interface Predecessor {
    isbn: string;
    previous: string;
}

/**
 * An identifier of an edition other than an ISBN. EANs and ASINs identify the edition as ISBNs
 * do; magazine and legacy book codes are only searched and shown, as many issues or books share
 * them.
 */
export interface EditionIdentifier {
    kind: IdentifierKind;
    value: string;
}

/**
 * Bibliographic evidence for the product.
 */
export interface Product {
    title?: string;
    volume?: string;
    partTitle?: string;
    authors?: string[];
    isbns?: string[];
    /**
     * Identifiers other than ISBNs, normalised before matching.
     */
    identifiers?: EditionIdentifier[];
    /**
     * Other publications of this work. Never add these codes to the product's edition.
     */
    workIsbns?: string[];
    workReferences?: EditionIdentifier[];
    label?: string;
    details?: Details;
    /**
     * The series or label a source states for the product's ISBNs.
     */
    series?: string;
    /**
     * The NDC number a source states for the product, such as `007.64`.
     */
    classification?: string;
}

/**
 * Checked notes to write as a portable library.
 */
export interface PortableExport {
    notes: PortableNote[];
}

/**
 * Edition facts that only fill gaps; they never identify an edition.
 */
export interface Details {
    publisher?: string;
    /**
     * Publication statements, including distributor roles, in catalogue order.
     */
    issuers?: string[];
    /**
     * Month-precision evidence, not an invented first day of the month.
     */
    publishedMonth?: string;
    publishedOn?: string;
    cover?: string;
    purchasedOn?: string;
    purchasedFrom?: string;
}

/**
 * Editions saved outside the Vault, to check against the books.
 */
export interface CopiesRequest {
    books: Book[];
    editionIds: string[];
}

/**
 * For each receipt in request order, whether it is past the retention period.
 */
export interface ReceiptExpiry {
    expired: boolean[];
}

/**
 * For each saved copy in request order, the books it may go back to: its source, then its
 * destination.
 */
export interface RestoreTargets {
    targets: string[][];
}

/**
 * For each saved edition in request order, whether no book holds or is moving it.
 */
export interface MissingCopies {
    missing: boolean[];
}

/**
 * How a recorded move continues.
 */
export type MovePlan = { kind: "pending" } | { kind: "continue"; from: MoveSource; stages: MoveStage[] };

/**
 * How far the user has read a book. Any status may follow any other, and purchases never set
 * one.
 */
export type ReadingStatus = "unread" | "reading" | "rereading" | "finished" | "reference";

/**
 * How the National Diet Library record of one live ISBN of an edition writes the book, where it
 * differs from the stored text: kept so that listing spelling still matches the book. An absent
 * field is the book's own value. A title carries the whole heading, with the volume and part
 * when they differ from the book's.
 */
export interface Alternate {
    isbn: string;
    title?: string;
    volume?: string;
    partTitle?: string;
    /**
     * The whole author list the record names, with the roles in `author_roles`.
     */
    authors?: string[];
    authorRoles?: AuthorRole[];
}

/**
 * How the product relates to what the user already owns.
 */
export type Ownership = "sameEdition" | "otherEdition" | "unknownEdition" | "unowned" | "undetermined";

/**
 * How the shelf shows one book.
 */
export interface ShelfView {
    /**
     * The book's tags in its order.
     */
    tags: ShelfTag[];
    /**
     * Positions of the editions the book currently holds.
     */
    editions: number[];
}

/**
 * How unsettled moves change what the shelf shows.
 */
export interface SettledShelf {
    /**
     * Some move has not settled.
     */
    moving: boolean;
    /**
     * The books whose editions the shelf shows differently from their notes.
     */
    books: ShelfBook[];
}

/**
 * ISBNs in canonical ISBN-13 form, or the first input that is not an ISBN.
 */
export type IsbnList = { kind: "valid"; values: string[] } | { kind: "invalid"; input: string };

/**
 * Independent observations about one ISBN. Neither source supplies the other's fields.
 */
export interface LookupAnswer {
    isbn: string;
    record?: CatalogueRecord;
    previousIsbn?: string;
}

/**
 * Independent observations behind the catalog's judgement, never stored on a book.
 */
export type MatchReason = "identifier" | "predecessor" | "workReference" | "selection" | "title" | "listingTitle" | "similarTitle" | "authors" | "partialAuthors" | "creatorImprint" | "publisher" | "sameDay" | "sameMonth" | "editionLabel" | "companion" | "reissue" | "inferredBook" | "inferredEdition" | "competingBooks" | "competingEditions";

/**
 * One NDC number a record states, such as NDC10 `007.64`, with the edition it follows; no
 * edition when the record names none (`dcndl:NDC`).
 */
export interface StatedNdc {
    edition?: number;
    number: string;
}

/**
 * One National Diet Library record as the runtime read it, before normalisation.
 */
export interface CatalogueRecord {
    title: string;
    volume?: string;
    partTitle?: string;
    /**
     * The catalogue forms of the creators, such as `Boswell, Dustin`.
     */
    creators?: string[];
    /**
     * The responsibility statement, such as `Dustin Boswell, Trevor Foucher 著,角征典 訳`.
     */
    statement?: string;
    /**
     * The publishers in record order; a distributor carries `(発売)`.
     */
    publishers?: string[];
    /**
     * The month the record says the book was published, as `YYYY-MM`.
     */
    publishedMonth?: string;
    series?: string[];
    /**
     * The edition statement, such as `第2版`.
     */
    edition?: string;
    /**
     * The NDC numbers the record states, each with the NDC edition it follows.
     */
    ndc?: StatedNdc[];
}

/**
 * One book note in the portable library. Importing names the file from `bookId` alone and never
 * carries the path the note had.
 */
export interface PortableNote {
    bookId: string;
    markdown: string;
}

/**
 * One end of a range as entered. An empty text leaves that end open; a number field compares
 * the number the runtime read from the text, and no number matches no value.
 */
export interface ShelfBound {
    text: string;
    number?: number;
}

/**
 * One read of the catalog while changing it for a product.
 */
export interface ChangeRequest {
    catalog: CatalogRequest;
    purchase?: PurchaseKey;
    /**
     * The runtime's fingerprint of the request contents; present with a purchase key.
     */
    inputHash?: string;
    /**
     * The revision planned on the first read. Absent on the first read itself.
     */
    expected?: string;
    /**
     * The runtime clock in milliseconds since the epoch, stamped on a new receipt.
     */
    now: number;
    /**
     * The id a new book takes.
     */
    newBookId: string;
    /**
     * The id a new edition takes.
     */
    newEditionId: string;
    /**
     * Record the bibliographic values the write leaves, to replace them from the National Diet
     * Library afterwards.
     */
    lookup?: boolean;
}

/**
 * One stage of an edition move. The runtime runs the stages in order and stops at the first that
 * does not land.
 */
export type MoveStage = "keepCopy" | "markMove" | "resume" | "copyEdition" | "recordBackup" | "clearMove" | "cancelMove";

/**
 * The bibliographic text of one book to write; an absent value stays as it is.
 */
export interface BibliographyRevision {
    title?: string;
    volume?: string;
    partTitle?: string;
    titleConflict?: string;
    /**
     * The author list and the roles kept beside it; both change together.
     */
    authors?: string[];
    authorRoles?: AuthorRole[];
    /**
     * The NDC number for a book that has none; a number the book has always stays.
     */
    classification?: string;
    editions: EditionText[];
    /**
     * The revision ends the lookups the book waited for, and removes their record.
     */
    endsLookups?: boolean;
}

/**
 * The bibliographic text of one edition to write; an absent value stays as it is.
 */
export interface EditionText {
    id: string;
    publisher?: string;
    /**
     * The publication statements beside the publisher, replacing the stored ones.
     */
    issuers?: string[];
    /**
     * The month of publication, as `YYYY-MM`; a day-precise publication date stays as it is.
     */
    publishedMonth?: string;
    label?: string;
    series?: SeriesEntry[];
    predecessors?: Predecessor[];
    /**
     * The record spellings of the edition's live ISBNs, replacing the stored ones.
     */
    alternates?: Alternate[];
}

/**
 * The book or change to write, and the revision that must still hold when it is written.
 */
export interface WritePlan {
    revision: string;
    bookId: string;
    editionId?: string;
    /**
     * The wish, edition, and receipt the book holds after the write.
     */
    change: BookWrite;
    /**
     * The book note to create; absent when an existing book changes.
     */
    newBook?: NewBook;
    /**
     * The lookups the book waits for after the write.
     */
    pendingLookup?: string;
}

/**
 * The book to offer management commands for, and the books read with it.
 */
export interface OptionsRequest {
    books: Book[];
    bookId: string;
}

/**
 * The book, and optionally the edition, the user chose for an ambiguous product.
 */
export interface Selection {
    bookId: string;
    editionId?: string;
}

/**
 * The books a query selects, in order.
 */
export interface ShelfSelection {
    /**
     * Positions of the selected books in the request.
     */
    books: number[];
    /**
     * The key of each tag in the query, in its order.
     */
    tags: string[];
}

/**
 * The books as read while resuming a move, and the source as read again just now.
 */
export interface MoveRequest {
    books: Book[];
    /**
     * The source as the move knew it; its marker names the move.
     */
    source: Book;
    /**
     * The latest content of the source note.
     */
    latest: Book;
}

/**
 * The books of the moves whose editions were saved outside the Vault.
 */
export interface RestoreRequest {
    books: Book[];
    copies: CopyPlace[];
}

/**
 * The books one shelf shows, in the runtime's order.
 */
export interface ShelfRequest {
    books: ShelfRecord[];
}

/**
 * The books the shelf shows.
 */
export interface BooksRequest {
    books: Book[];
}

/**
 * The catalog's judgement of a product, without any Vault I/O.
 */
export interface Outcome {
    reasons?: MatchReason[];
    ownership: Ownership;
    /**
     * Whether the edition identified by the product is wanted.
     */
    wanted: boolean;
    /**
     * Some edition is wanted but the product's edition is uncertain.
     */
    unknownWish: boolean;
    unspecifiedWish: boolean;
    /**
     * Display names of other active editions, only when the relationship is known. When the
     * ownership is undetermined, the titles of the books the product may be that are owned.
     */
    otherOwned: string[];
    /**
     * As `other_owned`, for wanted editions or books.
     */
    otherWanted: string[];
    bookId: string | null;
    editionId: string | null;
    decision: Decision;
    isbns: string[];
}

/**
 * The content of a moved edition, kept on the source while the move settles.
 */
export interface MoveBackup {
    /**
     * The content exactly as recorded; two markers are the same move only with the same text.
     */
    signature: string;
    edition: Edition;
}

/**
 * The idempotency key the browser attaches to a purchase.
 */
export interface PurchaseKey {
    clientId: string;
    requestId: string;
    /**
     * Milliseconds since the epoch; `null` when JavaScript held no finite number.
     */
    issuedAt: number;
}

/**
 * The kind of value a range is entered as.
 */
export type RangeKind = "date" | "number";

/**
 * The latest content of a book note and the change about to be written to it.
 */
export interface StepRequest {
    latest: Book;
    step: BookStep;
}

/**
 * The library to import, and the book notes the scope holds now.
 */
export interface ImportRequest {
    desired: PortableNote[];
    present: PresentNote[];
}

/**
 * The notes read from a portable library, up to the first problem with the document itself.
 */
export interface PortableEnvelope {
    notes: PortableNote[];
    /**
     * What is wrong with the document. Problems in the notes read before it come first.
     */
    problem?: PortableProblem;
}

/**
 * The record that a purchase request was applied, as stored with the book it changed. Recognising
 * a retried request needs no time, so the stored time stays with the runtime.
 */
export interface Receipt {
    requestId: string;
    clientId: string;
    /**
     * The runtime's fingerprint of the request contents.
     */
    inputHash: string;
    bookId: string;
    editionId: string;
}

/**
 * The record to store for a purchase this change applies.
 */
export interface ReceiptWrite {
    requestId: string;
    clientId: string;
    inputHash: string;
    /**
     * When the purchase was applied, in milliseconds since the epoch: the runtime clock it sent.
     */
    appliedAtMs: number;
    bookId: string;
    editionId: string;
}

/**
 * The role an author of a book played, stored apart from the author list.
 */
export interface AuthorRole {
    name: string;
    role: string;
}

/**
 * The series or label a source states for one ISBN of an edition.
 */
export interface SeriesEntry {
    isbn: string;
    name: string;
}

/**
 * The standard an edition identifier other than an ISBN follows.
 */
export type IdentifierKind = "ean" | "amazonAsin" | "magazine" | "legacyBook";

/**
 * The title and display label after reconciling the page's independent edition statements.
 */
export interface PageEdition {
    title: string;
    label?: string;
}

/**
 * The two books of the move an edition was saved outside the Vault for.
 */
export interface CopyPlace {
    sourceId: string;
    destinationId: string;
}

/**
 * The values of one field a book must have one of.
 */
export interface ShelfRange {
    key: FieldKey;
    from: ShelfBound;
    through: ShelfBound;
}

/**
 * The wish, and optionally the edition and receipt, to write to one book.
 */
export interface BookWrite {
    wanted: boolean;
    /**
     * Edition ids to clear atomically with the purchased edition.
     */
    clearedWishes?: string[];
    edition?: EditionWrite;
    receipt?: ReceiptWrite;
    /**
     * The NDC number for a stored book that has none.
     */
    classification?: string;
}

/**
 * Values the product adds to an edition that lacks them.
 */
export interface EditionPatch {
    isbns?: string[];
    identifiers?: EditionIdentifier[];
    label?: string;
    publisher?: string;
    issuers?: string[];
    publishedMonth?: string;
    publishedOn?: string;
    cover?: string;
    purchasedOn?: string;
    purchasedFrom?: string;
    series?: SeriesEntry[];
}

/**
 * What a management command leads to.
 */
export type ManagementPlan = { kind: "conflict" } | { kind: "pending" } | { kind: "write"; step: BookStep } | { kind: "move"; stages: MoveStage[] };

/**
 * What finishing the lookups a book waits for leads to.
 */
export type EnrichmentPlan = { kind: "none" } | { kind: "lookup"; isbns: string[] } | { kind: "write"; revision: BibliographyRevision };

/**
 * What importing does with the scope as it is now.
 */
export type ImportPlan = { kind: "conflict" } | { kind: "ready"; missing: string[] };

/**
 * What makes a portable library unusable. Positions count notes from zero.
 */
export type PortableProblem = { kind: "notJson" } | { kind: "notObject"; position?: number } | { kind: "unexpectedKeys"; position?: number; keys: string[] } | { kind: "wrongFormat"; format: string } | { kind: "versionNotInteger" } | { kind: "unsupportedVersion"; version: number } | { kind: "notesNotArray" } | { kind: "noteNotText"; position: number } | { kind: "unreadableNote"; position: number } | { kind: "carriesPurchases"; position: number } | { kind: "carriesPendingWork"; position: number } | { kind: "conflictingIsbn"; position: number; isbn: string } | { kind: "inconsistentId"; position: number } | { kind: "duplicateBook"; id: string } | { kind: "duplicateEdition"; id: string };

/**
 * What one edition of an open book takes.
 */
export interface EditionOptions {
    id: string;
    /**
     * The edition is archived and can only be restored; otherwise it can be edited and archived.
     */
    archived: boolean;
    /**
     * The books the edition may move to.
     */
    destinations: string[];
}

/**
 * What the caller intends to do with the product it observed.
 */
export type Action = "inspect" | "purchase" | "recordOwnership" | "setWish" | "clearWish" | "clearUnspecifiedWish" | "cancelOwnership";

/**
 * What the catalog records about a purchase request.
 */
export type Reconciliation = { kind: "replayed"; bookId: string; editionId: string } | { kind: "conflict" } | { kind: "unknown" };

/**
 * What the runtime does with one read of the catalog.
 */
export type ChangePlan = { kind: "replayed"; bookId: string; editionId: string } | { kind: "conflict" } | { kind: "unavailable" } | { kind: "observed"; outcome: Outcome } | { kind: "needsInput"; outcome: Outcome } | ({ kind: "write" } & WritePlan);

/**
 * What the runtime read from each note of a library, in order.
 */
export interface PortableNotes {
    notes: NoteFacts[];
}

/**
 * What the runtime read from one note.
 */
export type NoteFacts = { kind: "unreadable" } | { kind: "readable"; declaredId?: string; bookId: string; editions: Edition[]; pending: boolean; purchases: boolean };

/**
 * What the shelf offers before any query: its fields, its tags, and each book's view.
 */
export interface ShelfOverview {
    /**
     * Standard fields first, then the fields the user added, in the order the shelf shows them.
     */
    fields: ShelfField[];
    /**
     * The distinct tags of the current books, in the order they first appear.
     */
    tags: ShelfTag[];
    /**
     * For each requested book in order, its tags and current editions.
     */
    books: ShelfView[];
}

/**
 * What to confirm with the user, or what to write.
 *
 * A decision that asks the user to pick a book or an edition lists the picks the action allows:
 * the runtime only renders them.
 */
export type Decision = { kind: "none" } | { kind: "invalidIsbn"; input: string } | { kind: "invalidIdentifier"; identifierKind: IdentifierKind; input: string } | { kind: "insufficientEvidence"; bookIds: string[]; newBook: boolean } | { kind: "conflictingEvidence" } | { kind: "chooseBook"; bookIds: string[]; newBook: boolean } | { kind: "chooseEdition"; editionIds: string[]; newEdition: boolean } | { kind: "createBook" } | { kind: "addEdition" } | { kind: "clearUnspecifiedWish" } | { kind: "update"; ownedAfter: boolean; wantedAfter: boolean; clearedWishes?: string[]; editionPatch?: EditionPatch };

/**
 * When each stored receipt was applied, to check against the retention period.
 */
export interface ExpiryRequest {
    /**
     * Milliseconds since the epoch, in the runtime's order of receipts; `null` when the runtime
     * cannot read the stored time.
     */
    appliedAtMs: (number | null)[];
    /**
     * The runtime clock in milliseconds since the epoch.
     */
    now: number;
}

/**
 * Where the content of a moving edition is read from.
 */
export type MoveSource = "source" | "backup";

/**
 * Whether a book must be on the wish list.
 */
export type WishFilter = "any" | "wanted" | "unwanted";

/**
 * Whether a book must hold a current edition the user owns.
 */
export type OwnershipFilter = "any" | "owned" | "unowned";

/**
 * Whether a purchase was applied before, asked after the browser lost the answer.
 */
export interface ReconcileRequest {
    purchase: PurchaseKey;
    inputHash: string;
    books: Book[];
}

/**
 * Whether an operation may start, checked before the catalog is read.
 */
export interface Admission {
    action: Action;
    purchase?: PurchaseKey;
    /**
     * The runtime clock in milliseconds since the epoch.
     */
    now: number;
}

/**
 * Whether the notes may travel together.
 */
export interface PortableVerdict {
    /**
     * The first problem, in the notes' order.
     */
    problem?: PortableProblem;
}

/**
 * Which books the shelf shows, and in what order.
 */
export interface ShelfQuery {
    /**
     * Words a book must all match: a word with `#` names a tag, an ISBN names an edition, and
     * any other word matches part of a field.
     */
    text: string;
    ownership: OwnershipFilter;
    wish: WishFilter;
    /**
     * `any`, `unset`, or the reading status a book must have.
     */
    reading: string;
    /**
     * Tags a book must all have, as entered.
     */
    tags: string[];
    author?: string;
    publisher?: string;
    range?: ShelfRange;
    sort: FieldKey;
    descending: boolean;
}

/**
 * Which management commands the user may give for one book.
 */
export type BookOptions = { kind: "missing" } | { kind: "moving" } | { kind: "archived" } | { kind: "open"; editions: EditionOptions[] };

export interface Citation {
    bookId: string;
    previous: string;
}

export interface CitationRequest {
    books: Book[];
    citations: Citation[];
}


/**
 * One shelf the runtime opened. Its books stay in the core while the user changes the query, so
 * each query crosses the seam alone.
 */
export class OpenShelf {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Takes the rank of each collation text of a field; texts that compare equal share a rank.
     *
     * # Errors
     * Throws when the ranks do not follow the collation texts one for one.
     */
    collate(key: string, ranks: Uint32Array): void;
    /**
     * The distinct texts a field holds, for the runtime to rank in its locale.
     */
    collationTexts(key: string): string[];
    /**
     * The fields and tags the shelf offers, and how it shows each book.
     *
     * # Errors
     * Throws when the overview cannot be passed back to JavaScript.
     */
    overview(): ShelfOverview;
    /**
     * The books the JSON text of a `ShelfQuery` selects, in order.
     *
     * # Errors
     * Throws when the query is malformed or its sort field and the title were not collated.
     */
    select(query: string): ShelfSelection;
}

/**
 * Whether an operation may start before the catalog is read: a purchase needs a well-formed key
 * issued within the retry window.
 *
 * # Errors
 * Throws when the request is not a well-formed `Admission`.
 */
export function admits(request: string): boolean;

/**
 * Whether a change may be written to the latest content of its book note, from the JSON text of
 * a `StepRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `StepRequest`.
 */
export function allowsStep(request: string): boolean;

/**
 * Author entries with one person each, in the spelling and with the role the book is saved with.
 */
export function authorEntries(authors: string[]): string[];

/**
 * Which management commands one book takes, from the JSON text of an `OptionsRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `OptionsRequest`.
 */
export function bookOptions(request: string): BookOptions;

/**
 * The calendar date a person wrote, as `YYYY-MM-DD`, or nothing when it names no real day.
 */
export function calendarDate(value: string): string | undefined;

/**
 * Whether notes may travel together, from the JSON text of `PortableNotes`.
 *
 * # Errors
 * Throws when the request is not well-formed `PortableNotes`.
 */
export function checkPortableNotes(request: string): PortableVerdict;

/**
 * Previous ISBNs claimed by incompatible books in the catalog or in the proposed batch.
 *
 * # Errors
 * Throws when the request is not a well-formed `CitationRequest`.
 */
export function conflictingPredecessors(request: string): string[];

/**
 * Reads the JSON text of a portable library into its notes, up to the first problem with the
 * document.
 *
 * # Errors
 * Throws when the result cannot be passed back to JavaScript.
 */
export function decodePortableLibrary(json: string): PortableEnvelope;

/**
 * A National Diet Library record in the stored spelling, from the JSON text of a
 * `CatalogueRecord`.
 *
 * # Errors
 * Throws when the request is not a well-formed `CatalogueRecord`.
 */
export function describeRecord(request: string): DescribedRecord;

/**
 * The JSON text of a portable library, from the JSON text of a `PortableExport` of checked notes.
 *
 * # Errors
 * Throws when the request is not a well-formed `PortableExport`.
 */
export function encodePortableLibrary(request: string): string;

/**
 * Which receipts are past the retention period, from the JSON text of an `ExpiryRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `ExpiryRequest`.
 */
export function expiredReceipts(request: string): ReceiptExpiry;

/**
 * Inspects a catalog request from the runtime.
 *
 * The request arrives as the JSON text of a `CatalogRequest`: one parse is faster than converting
 * every stored book across the boundary field by field. The outcome is small and returns as an
 * object.
 *
 * # Errors
 * Throws when the request is not a well-formed `CatalogRequest`.
 */
export function inspect(request: string): Outcome;

/**
 * Whether the ISBNs a book note stores are canonical ISBN-13s without duplicates.
 */
export function isCanonicalIsbnList(values: string[]): boolean;

/**
 * Which saved edition copies no book holds, from the JSON text of a `CopiesRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `CopiesRequest`.
 */
export function missingMoveCopies(request: string): MissingCopies;

/**
 * The ten NDC main classes in order, as digit and name (`0 総記`).
 */
export function ndcClasses(): string[];

/**
 * The NDC section a book's number falls in, as its three digits and name (`007 情報科学`), or
 * nothing when the text is no NDC number.
 */
export function ndcSection(value: string): string | undefined;

/**
 * The four-digit NDC class a book's number falls in, as its digits and name in context
 * (`007.6 情報科学--データ処理．情報処理`), its section when NDC9 names no such class, or
 * nothing when the text is no NDC number.
 */
export function ndcSubsection(value: string): string | undefined;

/**
 * Normalizes ISBNs entered or observed by the runtime.
 *
 * # Errors
 * Throws when the result cannot be passed back to JavaScript.
 */
export function normalizeIsbns(values: string[]): IsbnList;

/**
 * Opens a shelf over the JSON text of a `ShelfRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `ShelfRequest`.
 */
export function openShelf(request: string): OpenShelf;

/**
 * [`page_authors`] for a runtime.
 *
 * # Errors
 * Throws when a value is no `PageCredit`.
 */
export function pageAuthors(credits: PageCredit[]): string[];

/**
 * [`page_edition`] for a runtime.
 *
 * # Errors
 * Throws when the result cannot be passed back to JavaScript.
 */
export function pageEdition(title: string, statements: string[], material: string[]): PageEdition | undefined;

/**
 * Plans one read of the catalog while changing it for a product.
 *
 * The runtime calls this on the first read, again on a fresh read before writing, and on the
 * latest content of the book note it rewrites, passing the revision of the first plan as
 * `expected` on the later reads. The request arrives as the JSON text of a `ChangeRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `ChangeRequest`.
 */
export function planChange(request: string): ChangePlan;

/**
 * What finishing the National Diet Library lookups of a book leads to, from the JSON text of a
 * `BibliographyRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `BibliographyRequest`.
 */
export function planEnrichment(request: string): EnrichmentPlan;

/**
 * Plans an import from the JSON text of an `ImportRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `ImportRequest`.
 */
export function planImport(request: string): ImportPlan;

/**
 * Plans a management command from the JSON text of a `ManagementRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `ManagementRequest`.
 */
export function planManagement(request: string): ManagementPlan;

/**
 * Plans how a recorded edition move continues, from the JSON text of a `MoveRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `MoveRequest`.
 */
export function planMove(request: string): MovePlan;

/**
 * The text a stored book would have in the stored spelling, from the JSON text of a
 * `BibliographyRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `BibliographyRequest`.
 */
export function planReview(request: string): BibliographyRevision;

/**
 * Whether the catalog already applied a purchase, from the JSON text of a `ReconcileRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `ReconcileRequest`.
 */
export function reconcile(request: string): Reconciliation;

/**
 * The books each saved edition copy may go back to, from the JSON text of a `RestoreRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `RestoreRequest`.
 */
export function restoreTargets(request: string): RestoreTargets;

/**
 * How unsettled moves change the shelf, from the JSON text of a `BooksRequest`.
 *
 * # Errors
 * Throws when the request is not a well-formed `BooksRequest`.
 */
export function settleShelf(request: string): SettledShelf;

/**
 * Whether the identifiers a book note stores are canonical and without duplicates. A value that
 * is no `EditionIdentifier` is not.
 */
export function validIdentifiers(identifiers: EditionIdentifier[]): boolean;

/**
 * Whether the work references a book note stores are each a canonical EAN or ASIN without
 * duplicates. A value that is no `EditionIdentifier` is not.
 */
export function validWorkReferences(references: EditionIdentifier[]): boolean;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_openshelf_free: (a: number, b: number) => void;
    readonly admits: (a: number, b: number) => [number, number, number];
    readonly allowsStep: (a: number, b: number) => [number, number, number];
    readonly authorEntries: (a: number, b: number) => [number, number];
    readonly bookOptions: (a: number, b: number) => [number, number, number];
    readonly calendarDate: (a: number, b: number) => [number, number];
    readonly checkPortableNotes: (a: number, b: number) => [number, number, number];
    readonly conflictingPredecessors: (a: number, b: number) => [number, number, number, number];
    readonly decodePortableLibrary: (a: number, b: number) => [number, number, number];
    readonly describeRecord: (a: number, b: number) => [number, number, number];
    readonly encodePortableLibrary: (a: number, b: number) => [number, number, number, number];
    readonly expiredReceipts: (a: number, b: number) => [number, number, number];
    readonly inspect: (a: number, b: number) => [number, number, number];
    readonly isCanonicalIsbnList: (a: number, b: number) => number;
    readonly missingMoveCopies: (a: number, b: number) => [number, number, number];
    readonly ndcClasses: () => [number, number];
    readonly ndcSection: (a: number, b: number) => [number, number];
    readonly ndcSubsection: (a: number, b: number) => [number, number];
    readonly normalizeIsbns: (a: number, b: number) => [number, number, number];
    readonly openShelf: (a: number, b: number) => [number, number, number];
    readonly openshelf_collate: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly openshelf_collationTexts: (a: number, b: number, c: number) => [number, number];
    readonly openshelf_overview: (a: number) => [number, number, number];
    readonly openshelf_select: (a: number, b: number, c: number) => [number, number, number];
    readonly planChange: (a: number, b: number) => [number, number, number];
    readonly planEnrichment: (a: number, b: number) => [number, number, number];
    readonly planImport: (a: number, b: number) => [number, number, number];
    readonly planManagement: (a: number, b: number) => [number, number, number];
    readonly planMove: (a: number, b: number) => [number, number, number];
    readonly planReview: (a: number, b: number) => [number, number, number];
    readonly reconcile: (a: number, b: number) => [number, number, number];
    readonly restoreTargets: (a: number, b: number) => [number, number, number];
    readonly settleShelf: (a: number, b: number) => [number, number, number];
    readonly validIdentifiers: (a: number, b: number) => number;
    readonly validWorkReferences: (a: number, b: number) => number;
    readonly pageAuthors: (a: number, b: number) => [number, number, number, number];
    readonly pageEdition: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
