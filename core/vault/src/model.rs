//! Values that cross the seam between the Vault runtime and the catalog rules.
//!
//! The serde names are the wire contract: the TypeScript declarations are generated from them.

mod bibliography;
mod management;
mod portable;
mod shelf;

pub use bibliography::{
    Alternate, AuthorRole, BibliographyRequest, BibliographyRevision, CatalogueRecord,
    DescribedRecord, EditionText, EnrichmentPlan, LookupAnswer, Person, Predecessor, SeriesEntry,
    StatedNdc,
};
pub use management::{
    BookOptions, BookStep, BooksRequest, CopiesRequest, CopyPlace, CustomField, EditionOptions,
    ManagementCommand, ManagementPlan, ManagementRequest, MissingCopies, MoveBackup, MoveCopy,
    MoveMarker, MovePlan, MoveRequest, MoveSource, MoveStage, OptionsRequest, Reading,
    RestoreRequest, RestoreTargets, SettledShelf, ShelfBook, StepRequest,
};
pub use portable::{
    ImportPlan, ImportRequest, NoteFacts, PortableEnvelope, PortableExport, PortableNote,
    PortableNotes, PortableProblem, PortableVerdict, PresentNote,
};
use serde::{Deserialize, Serialize};
pub use shelf::{
    OwnershipFilter, RangeKind, ShelfBound, ShelfField, ShelfOverview, ShelfQuery, ShelfRange,
    ShelfRecord, ShelfRequest, ShelfSelection, ShelfTag, ShelfValue, ShelfView, WishFilter,
};
use tsify::Tsify;

/// What the caller intends to do with the product it observed.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Inspect,
    Purchase,
    RecordOwnership,
    SetWish,
    ClearWish,
    /// Remove a pre-edition wish without selecting or changing any edition.
    ClearUnspecifiedWish,
    CancelOwnership,
}

/// A product to match against the books stored in the Vault.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRequest {
    pub(crate) action: Action,
    pub(crate) product: Product,
    pub(crate) books: Vec<Book>,
    #[tsify(optional)]
    pub(crate) selection: Option<Selection>,
}

/// The book, and optionally the edition, the user chose for an ambiguous product.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub(crate) book_id: String,
    #[tsify(optional)]
    pub(crate) edition_id: Option<String>,
}

/// Bibliographic evidence for the product.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Product {
    #[serde(default)]
    pub(crate) title: String,
    #[tsify(optional)]
    pub(crate) volume: Option<String>,
    #[tsify(optional)]
    pub(crate) part_title: Option<String>,
    #[serde(default)]
    pub(crate) authors: Vec<String>,
    #[serde(default)]
    pub(crate) isbns: Vec<String>,
    /// Identifiers other than ISBNs, normalised before matching.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) identifiers: Vec<EditionIdentifier>,
    /// Other publications of this work. Never add these codes to the product's edition.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) work_isbns: Vec<String>,
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) work_references: Vec<EditionIdentifier>,
    #[tsify(optional)]
    pub(crate) label: Option<String>,
    #[serde(default)]
    pub(crate) details: Details,
    /// The series or label a source states for the product's ISBNs.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) series: Option<String>,
    /// The NDC number a source states for the product, such as `007.64`.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) classification: Option<String>,
    /// The roles split off the author entries; set when the product is normalised.
    #[serde(skip)]
    pub(crate) roles: Vec<AuthorRole>,
}

/// A book stored in the Vault.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub(crate) id: String,
    pub(crate) title: String,
    #[tsify(optional)]
    pub(crate) volume: Option<String>,
    #[tsify(optional)]
    pub(crate) part_title: Option<String>,
    pub(crate) authors: Vec<String>,
    /// Only a wish stored before wishes named editions. Never infer its target.
    pub(crate) wanted: bool,
    #[tsify(optional)]
    pub(crate) archived_at: Option<String>,
    pub(crate) editions: Vec<Edition>,
    /// Purchases already applied to this book, kept to recognise a retried request.
    pub(crate) applied_purchases: Vec<Receipt>,
    /// The edition move recorded on this book that has not settled.
    #[tsify(optional)]
    pub(crate) pending_move: Option<MoveMarker>,
    /// Fields the user added to the book; only management needs them.
    #[serde(default)]
    pub(crate) custom_fields: Vec<CustomField>,
    /// The roles of the authors whose role is not plain authorship.
    #[serde(default)]
    pub(crate) author_roles: Vec<AuthorRole>,
    /// The lookups of the book's ISBNs that still wait, as the core recorded them.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) pending_lookup: Option<String>,
    /// The book's NDC number as stored; the user may have written it by hand.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) classification: Option<String>,
    /// How far the user has read the book; absent until the user sets it.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) reading_status: Option<ReadingStatus>,
    /// The day the user finished the book, as stored; the user may have written it by hand.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) finished_on: Option<String>,
}

impl Book {
    /// Whether the book has no NDC number, so a source's number may fill it.
    pub(crate) fn unclassified(&self) -> bool {
        self.classification
            .as_deref()
            .is_none_or(|number| number.trim().is_empty())
    }

    pub(crate) fn edition(&self, id: &str) -> Option<&Edition> {
        self.editions.iter().find(|edition| edition.id == id)
    }

    pub(crate) fn has_edition(&self, id: &str) -> bool {
        self.edition(id).is_some()
    }

    pub(crate) const fn moving(&self) -> bool {
        self.pending_move.is_some()
    }
}

/// How far the user has read a book. Any status may follow any other, and purchases never set
/// one.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub enum ReadingStatus {
    Unread,
    Reading,
    Rereading,
    Finished,
    /// A book the user consults, like a dictionary, rather than reads through.
    Reference,
}

/// An edition of a stored book.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Edition {
    pub(crate) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) label: Option<String>,
    pub(crate) owned: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[tsify(optional)]
    pub(crate) wanted: bool,
    pub(crate) isbns: Vec<String>,
    /// Identifiers other than ISBNs, each in its canonical form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) identifiers: Vec<EditionIdentifier>,
    /// Other formats named by this listing. Never ownership, lookup or uniqueness keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) work_references: Vec<EditionIdentifier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) archived_at: Option<String>,
    #[serde(default)]
    pub(crate) details: Details,
    /// The series or label a source states for each ISBN, kept with the ISBN.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) series: Vec<SeriesEntry>,
    /// A cited ISBN belongs to a different edition and never implies ownership.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) predecessors: Vec<Predecessor>,
    /// How the library's record of each live ISBN writes the book where it differs from the
    /// stored text, so that listings in that spelling still match the book.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) alternates: Vec<Alternate>,
}

/// The standard an edition identifier other than an ISBN follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub enum IdentifierKind {
    /// A JAN or EAN barcode: 8 or 13 digits with a valid check digit. One that starts with 978 or
    /// 979 is the ISBN-13 of the same number. A store's own code, starting with 2, and the second
    /// barcode of a Japanese book, starting with 191 or 192, name no edition and are refused.
    Ean,
    /// An Amazon ASIN: 10 upper-case letters or digits. A printed book's ASIN is its ISBN-10.
    AmazonAsin,
    /// A Japanese magazine code: 5 digits, or 7 with the issue.
    Magazine,
    /// A Japanese book code from before ISBNs, as printed: 4 digits of classification, 4 to 6 of
    /// title, and 4 of publisher joined by hyphens, as `0095-200412-3104`.
    LegacyBook,
}

/// An identifier of an edition other than an ISBN. EANs and ASINs identify the edition as ISBNs
/// do; magazine and legacy book codes are only searched and shown, as many issues or books share
/// them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct EditionIdentifier {
    pub(crate) kind: IdentifierKind,
    pub(crate) value: String,
}

/// Edition facts that only fill gaps; they never identify an edition.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) publisher: Option<String>,
    /// Publication statements, including distributor roles, in catalogue order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) issuers: Vec<String>,
    /// Month-precision evidence, not an invented first day of the month.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) published_month: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) published_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) purchased_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) purchased_from: Option<String>,
}

/// Values the product adds to an edition that lacks them.
#[derive(Default, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct EditionPatch {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) isbns: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) identifiers: Vec<EditionIdentifier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) publisher: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) issuers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) published_month: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) published_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) purchased_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) purchased_from: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) series: Vec<SeriesEntry>,
}

/// How the product relates to what the user already owns.
#[derive(Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub enum Ownership {
    SameEdition,
    OtherEdition,
    UnknownEdition,
    Unowned,
    Undetermined,
}

/// What to confirm with the user, or what to write.
///
/// A decision that asks the user to pick a book or an edition lists the picks the action allows:
/// the runtime only renders them.
#[derive(Serialize, Tsify)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Decision {
    None,
    InvalidIsbn {
        input: String,
    },
    /// A product identifier other than an ISBN is not of its kind.
    InvalidIdentifier {
        identifier_kind: IdentifierKind,
        input: String,
    },
    /// The product names no book; the user may pick any unarchived book.
    InsufficientEvidence {
        book_ids: Vec<String>,
        /// The action may record the product as a book not stored yet.
        new_book: bool,
    },
    ConflictingEvidence,
    /// One or more candidates need confirmation; the user may pick an unarchived one.
    ChooseBook {
        book_ids: Vec<String>,
        /// The action may record the product as a book not stored yet.
        new_book: bool,
    },
    /// The book's unarchived editions do not settle on one; the user may pick one of them.
    ChooseEdition {
        edition_ids: Vec<String>,
        /// The action may record the product as an edition the book does not hold yet.
        new_edition: bool,
    },
    CreateBook,
    AddEdition,
    ClearUnspecifiedWish,
    Update {
        owned_after: bool,
        wanted_after: bool,
        /// Other editions whose purchase wish this purchase also satisfies.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[tsify(optional)]
        cleared_wishes: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        edition_patch: Option<Box<EditionPatch>>,
    },
}

/// Independent observations behind the catalog's judgement, never stored on a book.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub enum MatchReason {
    Identifier,
    Predecessor,
    WorkReference,
    Selection,
    Title,
    ListingTitle,
    SimilarTitle,
    Authors,
    PartialAuthors,
    CreatorImprint,
    Publisher,
    SameDay,
    SameMonth,
    EditionLabel,
    Companion,
    Reissue,
    InferredBook,
    InferredEdition,
    CompetingBooks,
    CompetingEditions,
}

/// The catalog's judgement of a product, without any Vault I/O.
#[derive(Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct Outcome {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) reasons: Vec<MatchReason>,
    pub(crate) ownership: Ownership,
    /// Whether the edition identified by the product is wanted.
    pub(crate) wanted: bool,
    /// Some edition is wanted but the product's edition is uncertain.
    pub(crate) unknown_wish: bool,
    pub(crate) unspecified_wish: bool,
    /// Display names of other active editions, only when the relationship is known. When the
    /// ownership is undetermined, the titles of the books the product may be that are owned.
    pub(crate) other_owned: Vec<String>,
    /// As `other_owned`, for wanted editions or books.
    pub(crate) other_wanted: Vec<String>,
    pub(crate) book_id: Option<String>,
    pub(crate) edition_id: Option<String>,
    pub(crate) decision: Decision,
    pub(crate) isbns: Vec<String>,
    /// The product's other identifiers in canonical form, for the edition a change writes.
    #[serde(skip)]
    pub(crate) identifiers: Vec<EditionIdentifier>,
    #[serde(skip)]
    pub(crate) work_references: Vec<EditionIdentifier>,
}

impl Outcome {
    pub(crate) fn undetermined(decision: Decision) -> Self {
        Self {
            reasons: Vec::new(),
            ownership: Ownership::Undetermined,
            wanted: false,
            unknown_wish: false,
            unspecified_wish: false,
            other_owned: Vec::new(),
            other_wanted: Vec::new(),
            book_id: None,
            edition_id: None,
            decision,
            isbns: Vec::new(),
            identifiers: Vec::new(),
            work_references: Vec::new(),
        }
    }
}

/// ISBNs in canonical ISBN-13 form, or the first input that is not an ISBN.
#[derive(Serialize, Tsify)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum IsbnList {
    Valid { values: Vec<String> },
    Invalid { input: String },
}

/// The idempotency key the browser attaches to a purchase.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseKey {
    pub(crate) client_id: String,
    pub(crate) request_id: String,
    /// Milliseconds since the epoch; `null` when JavaScript held no finite number.
    #[tsify(type = "number")]
    pub(crate) issued_at: Option<f64>,
}

/// The record that a purchase request was applied, as stored with the book it changed. Recognising
/// a retried request needs no time, so the stored time stays with the runtime.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub(crate) request_id: String,
    pub(crate) client_id: String,
    /// The runtime's fingerprint of the request contents.
    pub(crate) input_hash: String,
    pub(crate) book_id: String,
    pub(crate) edition_id: String,
}

/// The record to store for a purchase this change applies.
#[derive(Clone, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptWrite {
    pub(crate) request_id: String,
    pub(crate) client_id: String,
    pub(crate) input_hash: String,
    /// When the purchase was applied, in milliseconds since the epoch: the runtime clock it sent.
    pub(crate) applied_at_ms: i64,
    pub(crate) book_id: String,
    pub(crate) edition_id: String,
}

/// Whether an operation may start, checked before the catalog is read.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct Admission {
    pub(crate) action: Action,
    #[tsify(optional)]
    pub(crate) purchase: Option<PurchaseKey>,
    /// The runtime clock in milliseconds since the epoch.
    pub(crate) now: i64,
}

/// One read of the catalog while changing it for a product.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRequest {
    pub(crate) catalog: CatalogRequest,
    #[tsify(optional)]
    pub(crate) purchase: Option<PurchaseKey>,
    /// The runtime's fingerprint of the request contents; present with a purchase key.
    #[tsify(optional)]
    pub(crate) input_hash: Option<String>,
    /// The revision planned on the first read. Absent on the first read itself.
    #[tsify(optional)]
    pub(crate) expected: Option<String>,
    /// The runtime clock in milliseconds since the epoch, stamped on a new receipt.
    pub(crate) now: i64,
    /// The id a new book takes.
    pub(crate) new_book_id: String,
    /// The id a new edition takes.
    pub(crate) new_edition_id: String,
    /// Record the bibliographic values the write leaves, to replace them from the National Diet
    /// Library afterwards.
    #[serde(default)]
    #[tsify(optional)]
    pub(crate) lookup: bool,
}

/// What the runtime does with one read of the catalog.
#[derive(Serialize, Tsify)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[tsify(missing_as_null)]
pub enum ChangePlan {
    /// The same request was applied before.
    Replayed {
        book_id: String,
        edition_id: String,
    },
    Conflict,
    Unavailable,
    /// Nothing to write; the outcome only reports the catalog.
    Observed {
        outcome: Outcome,
    },
    /// The user must resolve the outcome before anything is written.
    NeedsInput {
        outcome: Outcome,
    },
    Write(Box<WritePlan>),
}

/// The book or change to write, and the revision that must still hold when it is written.
#[derive(Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct WritePlan {
    pub(crate) revision: String,
    pub(crate) book_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) edition_id: Option<String>,
    /// The wish, edition, and receipt the book holds after the write.
    pub(crate) change: BookWrite,
    /// The book note to create; absent when an existing book changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) new_book: Option<NewBook>,
    /// The lookups the book waits for after the write.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) pending_lookup: Option<String>,
}

/// A book note to create.
#[derive(Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct NewBook {
    pub(crate) id: String,
    pub(crate) title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) volume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) part_title: Option<String>,
    pub(crate) authors: Vec<String>,
    pub(crate) wanted: bool,
    pub(crate) editions: Vec<EditionWrite>,
    pub(crate) applied_purchases: Vec<ReceiptWrite>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) author_roles: Vec<AuthorRole>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) classification: Option<String>,
}

/// The wish, and optionally the edition and receipt, to write to one book.
#[derive(Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct BookWrite {
    pub(crate) wanted: bool,
    /// Edition ids to clear atomically with the purchased edition.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) cleared_wishes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) edition: Option<EditionWrite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) receipt: Option<ReceiptWrite>,
    /// The NDC number for a stored book that has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) classification: Option<String>,
}

/// An edition to add, or the ownership and blank values to write to a stored edition.
#[derive(Clone, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct EditionWrite {
    pub(crate) id: String,
    pub(crate) owned: bool,
    pub(crate) wanted: bool,
    pub(crate) isbns: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) identifiers: Vec<EditionIdentifier>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) work_references: Vec<EditionIdentifier>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) issuers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) published_month: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) published_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) purchased_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[tsify(optional)]
    pub(crate) purchased_from: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[tsify(optional)]
    pub(crate) series: Vec<SeriesEntry>,
}

/// Whether a purchase was applied before, asked after the browser lost the answer.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileRequest {
    pub(crate) purchase: PurchaseKey,
    pub(crate) input_hash: String,
    pub(crate) books: Vec<Book>,
}

/// What the catalog records about a purchase request.
#[derive(Serialize, Tsify)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Reconciliation {
    Replayed {
        book_id: String,
        edition_id: String,
    },
    Conflict,
    /// No book records the request.
    Unknown,
}

/// When each stored receipt was applied, to check against the retention period.
#[derive(Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct ExpiryRequest {
    /// Milliseconds since the epoch, in the runtime's order of receipts; `null` when the runtime
    /// cannot read the stored time.
    #[tsify(type = "(number | null)[]")]
    pub(crate) applied_at_ms: Vec<Option<f64>>,
    /// The runtime clock in milliseconds since the epoch.
    pub(crate) now: i64,
}

/// For each receipt in request order, whether it is past the retention period.
#[derive(Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptExpiry {
    pub(crate) expired: Vec<bool>,
}
