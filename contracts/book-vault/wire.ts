// The contract is TypeScript source because both ends, the Chrome extension and the Obsidian
// plugin, validate with these schemas directly. Reconsider how it is supplied when a consumer that
// cannot use them directly is added.
import { z } from "zod";

export const endpoint = "/book-props/v1";
export const maxRequestBytes = 24 * 1024;
export const maxReplyBytes = 2048;
const code = z.string().regex(/^[A-Za-z0-9_-]{22}$/);
const token = z.string().regex(/^[A-Za-z0-9_-]{43}$/);
const text = z.string().min(1).max(512);
const pageText = z.string().min(1).max(2048);
const id = z.uuid();
const ownership = z.enum([
  "sameEdition",
  "otherEdition",
  "unknownEdition",
  "unowned",
  "undetermined",
]);
const editionIdentifier = z.strictObject({
  kind: z.enum(["ean", "amazonAsin", "magazine", "legacyBook"]),
  value: z.string().min(1).max(40),
});
export type EditionIdentifier = z.output<typeof editionIdentifier>;
// Numbers a page gives for other products of the same work, such as other formats. They help find
// the book but never name the edition at hand, so they are neither the product's identifiers nor
// saved as an edition's. An ISBN-13 travels as an EAN; an ISBN-10 has no EAN form and goes in `workIsbns`.
const workReference = z.discriminatedUnion("kind", [
  z.strictObject({ kind: z.literal("ean"), value: z.string().regex(/^\d{13}$/) }),
  z.strictObject({ kind: z.literal("amazonAsin"), value: z.string().regex(/^[0-9A-Z]{10}$/) }),
]);
const workIsbn = z.string().regex(/^\d{9}[\dX]$/);

// The first ones still tell a book of more authors apart.
const authorLimit = 24;

// An absent field has no key, so the inferred type matches the extension's and the plugin's own records.
export const product = z.strictObject({
  title: text.exactOptional(),
  authors: z.array(text).max(authorLimit).exactOptional(),
  isbns: z.array(z.string().min(1).max(40)).max(12).exactOptional(),
  identifiers: z.array(editionIdentifier).max(24).exactOptional(),
  workReferences: z.array(workReference).min(1).max(16).exactOptional(),
  workIsbns: z.array(workIsbn).min(1).max(16).exactOptional(),
  label: text.exactOptional(),
  publisher: text.exactOptional(),
  publishedOn: text.exactOptional(),
  cover: pageText.exactOptional(),
});
export type Product = z.output<typeof product>;

/**
 * A book as a product, naming only the authors a product has room for: the first ones, past any text too
 * long for a name. None when another of its fields does not fit.
 */
export function asProduct(
  book: Readonly<{ authors: readonly string[]; [field: string]: unknown }>,
): Product | undefined {
  const authors = book.authors.filter((author) => text.safeParse(author).success);
  const parsed = product.safeParse({ ...book, authors: authors.slice(0, authorLimit) });
  return parsed.success ? parsed.data : undefined;
}

const purchaseKey = z.strictObject({
  clientId: id,
  requestId: id,
  issuedAt: z.number().int().nonnegative(),
});
/** An opaque name for the paired Vault and book folder; equal values mean the same folder. */
export const vaultScope = z.string().regex(/^[0-9a-f]{64}$/);
export const request = z.discriminatedUnion("action", [
  z.strictObject({ action: z.literal("pair"), code }),
  z.strictObject({ action: z.literal("status") }),
  z.strictObject({ action: z.literal("inspect"), product }),
  z.strictObject({ action: z.literal("purchase"), product, purchase: purchaseKey }),
  z.strictObject({ action: z.literal("setWish"), product }),
  z.strictObject({ action: z.literal("clearWish"), product }),
  z.strictObject({ action: z.literal("reconcile"), product, purchase: purchaseKey }),
  z.strictObject({
    action: z.literal("open"),
    product,
    intent: z.enum(["purchase", "setWish", "clearWish"]).optional(),
  }),
]);
// Keep the marker outside the stored purchase. Either older peer must reject a
// write with different wish semantics, but a pending purchase can still be checked.
function requiresEditionWishes(input: Request): boolean {
  return (
    input.action === "purchase" ||
    input.action === "setWish" ||
    input.action === "clearWish" ||
    (input.action === "open" && input.intent !== undefined)
  );
}

// A read can negotiate both directions of the book-evidence contract. Acceptance means that
// products may carry same-work numbers and observations may describe candidates and inferences.
// The marker is never part of a write or its receipt.
export const requestEnvelope = z
  .strictObject({
    request,
    token: token.optional(),
    editionWishes: z.literal(true).optional(),
    bookEvidence: z.literal(true).optional(),
  })
  .refine((value) => (value.request.action === "pair") === (value.token === undefined))
  .refine((value) => !requiresEditionWishes(value.request) || value.editionWishes === true)
  .refine(
    ({ request, bookEvidence }) =>
      !bookEvidence || request.action === "inspect" || request.action === "status",
  );

export function encodeEnvelope(
  request: Request,
  token?: string,
  bookEvidence = false,
): z.input<typeof requestEnvelope> {
  return {
    request,
    token,
    editionWishes: requiresEditionWishes(request) ? true : undefined,
    bookEvidence:
      bookEvidence && (request.action === "inspect" || request.action === "status")
        ? true
        : undefined,
  };
}

// Only mixed states need names. Even at six escaped JSON bytes per UTF-16 unit,
// both lists together take at most 1536 bytes of label text in a 2048-byte reply,
// leaving room for the other fields and the under 100 bytes of `inference`.
// An undetermined product tells only whether a book it may be is owned or wanted, never which.
const labelLimit = 32;
const listLimit = 4;
const otherEditions = z.union([
  z.boolean(),
  z.array(z.string().min(1).max(labelLimit)).min(1).max(listLimit),
]);
// The kinds of bibliographic fields an inferred match rests on, in display order; never their values.
const inferenceEvidence = z.enum(["title", "authors", "publisher", "date", "label"]);
type InferenceEvidence = z.output<typeof inferenceEvidence>;
// Whether the book, its edition, or both were inferred from similar bibliographic fields
// rather than identified by a number or a unique match.
const inferredMatch = z.strictObject({
  of: z.enum(["book", "edition", "bookAndEdition"]),
  evidence: z
    .array(inferenceEvidence)
    .max(inferenceEvidence.options.length)
    .refine((kinds) => new Set(kinds).size === kinds.length),
});
const observation = z
  .strictObject({
    kind: z.literal("observed"),
    ownership,
    wanted: z.boolean(),
    unknownWish: z.boolean(),
    unspecifiedWish: z.boolean(),
    otherOwned: otherEditions,
    otherWanted: otherEditions,
    inference: inferredMatch.exactOptional(),
  })
  .refine(({ ownership, otherOwned, otherWanted }) =>
    otherOwned && otherWanted && ownership !== "undetermined"
      ? Array.isArray(otherOwned) && Array.isArray(otherWanted)
      : typeof otherOwned === "boolean" && typeof otherWanted === "boolean",
  )
  .refine(({ ownership, inference }) => !inference || ownership !== "undetermined");

function editionLabels(labels: readonly string[]): string[] {
  const more = labels.length > listLimit;
  const names = labels.slice(0, more ? listLimit - 1 : listLimit).map((label) => {
    const line = label.replace(/[\s\p{Cc}\p{Bidi_Control}]+/gu, " ").trim();
    if (line.length <= labelLimit) return line || "版名不明";
    return `${line.slice(0, labelLimit - 1).replace(/[\uD800-\uDBFF]$/, "")}…`;
  });
  if (more) names.push("…");
  return names;
}

// The catalog's reasons, by name, that tell what an inferred match rests on. Any other reason,
// such as a matching identifier or competing candidates, is not shown as its basis.
const evidenceOfReason: Readonly<Record<string, readonly InferenceEvidence[]>> = {
  title: ["title"],
  listingTitle: ["title"],
  similarTitle: ["title"],
  authors: ["authors"],
  partialAuthors: ["authors"],
  creatorImprint: ["publisher"],
  publisher: ["publisher"],
  sameDay: ["date"],
  sameMonth: ["date"],
  editionLabel: ["label"],
  companion: ["label"],
  reissue: ["label", "date"],
};
// The fields that tell one edition of a book from another.
const editionEvidence: readonly InferenceEvidence[] = ["publisher", "date", "label"];

function inferenceOf(reasons: readonly string[]): z.output<typeof inferredMatch> | undefined {
  const book = reasons.includes("inferredBook");
  const edition = reasons.includes("inferredEdition");
  if (!book && !edition) return undefined;
  const found = new Set(reasons.flatMap((reason) => evidenceOfReason[reason] ?? []));
  return {
    of: book ? (edition ? "bookAndEdition" : "book") : "edition",
    evidence: inferenceEvidence.options.filter(
      (kind) => found.has(kind) && (book || editionEvidence.includes(kind)),
    ),
  };
}

/**
 * Project only the states needed by the extension, never the matched book or its identifiers.
 * Without book evidence, an undetermined observation has no other editions. A candidate is
 * not an edition of a known book, and a plain reader requires names for two positive flags.
 */
export function observedResponse(
  {
    reasons = [],
    ownership,
    wanted,
    unknownWish,
    unspecifiedWish,
    otherOwned,
    otherWanted,
  }: {
    reasons?: readonly string[];
    ownership: z.output<typeof observation>["ownership"];
    wanted: boolean;
    unknownWish: boolean;
    unspecifiedWish: boolean;
    otherOwned: readonly string[];
    otherWanted: readonly string[];
  },
  bookEvidence: boolean,
): z.output<typeof observation> {
  const determined = ownership !== "undetermined";
  const mixed = determined && otherOwned.length > 0 && otherWanted.length > 0;
  const inferred = bookEvidence && determined ? inferenceOf(reasons) : undefined;
  const report = determined || bookEvidence;
  return {
    kind: "observed",
    ownership,
    wanted,
    unknownWish,
    unspecifiedWish,
    otherOwned: mixed ? editionLabels(otherOwned) : report && otherOwned.length > 0,
    otherWanted: mixed ? editionLabels(otherWanted) : report && otherWanted.length > 0,
    ...(inferred ? { inference: inferred } : {}),
  };
}

export const response = z.discriminatedUnion("kind", [
  z.strictObject({
    kind: z.literal("paired"),
    token,
    expiresAt: z.number().int(),
    scope: vaultScope,
  }),
  z.strictObject({ kind: z.literal("connected") }),
  observation,
  z.strictObject({ kind: z.literal("needsInput") }),
  z.strictObject({ kind: z.literal("opened") }),
  z.strictObject({ kind: z.literal("saved") }),
  z.strictObject({ kind: z.literal("replayed") }),
  z.strictObject({ kind: z.literal("unknown") }),
  z.strictObject({ kind: z.literal("unavailable") }),
  z.strictObject({ kind: z.literal("unreadable") }),
  z.strictObject({ kind: z.literal("conflict") }),
  z.strictObject({ kind: z.literal("notSaved") }),
  z.strictObject({ kind: z.literal("unauthorized") }),
  z.strictObject({ kind: z.literal("invalidRequest") }),
]);
export type Response = z.output<typeof response>;
export type Request = z.output<typeof request>;
/** The book operations a paired extension may ask for: every request but pairing and the status probe. */
export type RequestAction = Exclude<Request["action"], "pair" | "status">;

export function connectionOrigin(value: string): string | undefined {
  if (!/^https:\/\/bp-[0-9a-f]{32}\.localhost:[1-9][0-9]{0,4}$/.test(value)) return undefined;
  try {
    const origin = new URL(value).origin;
    return origin === value ? origin : undefined;
  } catch {
    return undefined;
  }
}

export const connectionFile = "connection.json";
export const pairingProofFile = "proof.sha256";

export const connectionCard = z.strictObject({
  version: z.literal(1),
  origin: z.string().refine((value) => connectionOrigin(value) !== undefined),
  anchor: z.base64().min(4).max(1400),
  scope: vaultScope,
  grantId: id,
});
export type ConnectionCard = z.output<typeof connectionCard>;

export function decodeConnectionCard(text: string): ConnectionCard | undefined {
  if (text.length > maxReplyBytes) return undefined;
  try {
    const decoded = connectionCard.safeParse(JSON.parse(text));
    return decoded.success ? decoded.data : undefined;
  } catch {
    return undefined;
  }
}

export function pairingChallenge(anchor: string, code: string): string {
  return `book-props/v1/pair\n${anchor}\n${code}`;
}
