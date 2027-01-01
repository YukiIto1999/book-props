//! The identifiers of a product and the editions they name.
use crate::identity::{
    canonical_isbns, identifier_key, identity_keys, names_edition, normalize_identifiers,
};
use crate::model::{Decision, Edition, EditionIdentifier, IdentifierKind};

/// The product's ISBNs and other identifiers in canonical form, and the keys they name editions
/// by.
pub(super) struct Codes {
    pub(super) isbns: Vec<String>,
    pub(super) identifiers: Vec<EditionIdentifier>,
    pub(super) keys: Vec<String>,
}

impl Codes {
    pub(super) fn new(
        isbns: &[String],
        identifiers: &[EditionIdentifier],
    ) -> Result<Self, Decision> {
        let isbns = canonical_isbns(isbns).map_err(|input| Decision::InvalidIsbn {
            input: input.to_owned(),
        })?;
        let identifiers = normalize_identifiers(identifiers).map_err(|identifier| {
            Decision::InvalidIdentifier {
                identifier_kind: identifier.kind,
                input: identifier.value.clone(),
            }
        })?;
        let mut keys: Vec<String> = Vec::new();
        for key in identity_keys(&isbns, &identifiers) {
            if !keys.iter().any(|known| *known == key) {
                keys.push(key.into_owned());
            }
        }
        Ok(Self {
            isbns,
            identifiers,
            keys,
        })
    }

    /// Other formats of the work, each named by an ISBN, an EAN or an ASIN: a magazine or legacy
    /// book code names no edition to refer to.
    pub(super) fn references(
        isbns: &[String],
        identifiers: &[EditionIdentifier],
    ) -> Result<Self, Decision> {
        if let Some(code) = identifiers.iter().find(|code| !names_edition(code.kind)) {
            return Err(Decision::InvalidIdentifier {
                identifier_kind: code.kind,
                input: code.value.clone(),
            });
        }
        Self::new(isbns, identifiers)
    }

    pub(super) fn names(&self, key: &str) -> bool {
        self.keys.iter().any(|known| known == key)
    }

    /// Whether one of the edition's ISBNs or identifiers names the product.
    pub(super) fn identify(&self, edition: &Edition) -> bool {
        edition.keys().any(|key| self.names(&key))
    }

    /// Follow one edge in either direction. Two references to an absent
    /// third product are not a link between these two editions.
    pub(super) fn related(&self, references: &Self, edition: &Edition) -> bool {
        !references.keys.is_empty() && references.identify(edition)
            || edition
                .work_references
                .iter()
                .filter_map(identifier_key)
                .any(|key| self.names(&key))
    }

    pub(super) fn into_references(mut self) -> Vec<EditionIdentifier> {
        self.identifiers
            .extend(self.isbns.into_iter().map(|value| EditionIdentifier {
                kind: IdentifierKind::Ean,
                value,
            }));
        self.identifiers
    }
}

/// A direct reference identifies the book, but rules out the edition that cites it: the cited
/// ISBN is a key of the other side, which an EAN or ASIN of the same number also names.
/// No inference through other books or through removed ISBNs.
pub(super) fn cites(edition: &Edition, known: impl Fn(&str) -> bool) -> bool {
    edition.archived_at.is_none()
        && edition
            .predecessors
            .iter()
            .any(|link| known(&link.previous) && edition.isbns.contains(&link.isbn))
}
