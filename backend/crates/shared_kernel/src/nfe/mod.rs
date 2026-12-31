mod access_key;
mod anchors;
mod c14n;
mod content_digest;
pub mod depth;
mod locate;
mod read;
mod signature;
mod verdict;

use chrono::{DateTime, FixedOffset, NaiveDate};

use crate::error::DomainError;
use crate::value_objects::Document;

pub use access_key::{AccessKey, KeyIssuer, KeyParts, check_digit};
pub use anchors::{LEGACY_SHA1_HARD_CAP, TrustAnchors};
pub use content_digest::{ContentDigest, same_content};
pub use read::{cents, named_notes, read};
pub use verdict::{ChainTrust, SignatureProblem, SignatureVerdict};

pub const MAX_XML_BYTES: usize = 1024 * 1024;
pub const MAX_DUPLICATAS: usize = 120;
pub const MAX_ITEMS: usize = 990;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NfeKind {
    Nfe,
    Cte,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Production,
    Homologation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteDirection {
    Inbound,
    Outbound,
}

/// Which note of a sale for future delivery it is: the one of the whole value, before the goods, or
/// the one that goes with each trip (backlog #109).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FutureDelivery {
    Invoice,
    Trip,
}

impl FutureDelivery {
    pub fn code(self) -> &'static str {
        match self {
            Self::Invoice => "invoice",
            Self::Trip => "trip",
        }
    }
}

/// What a kept note says that decides whether its duplicatas may make a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteReading {
    pub direction: NoteDirection,
    pub future_delivery: Option<FutureDelivery>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAddress {
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub district: Option<String>,
    pub city: Option<String>,
    pub city_code: Option<String>,
    pub state: Option<String>,
    pub zip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Party {
    pub document: Document,
    pub name: String,
    pub trade_name: Option<String>,
    pub state_registration: Option<String>,
    pub address: Option<RawAddress>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicata {
    pub position: u16,
    pub number: Option<String>,
    pub due_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Duplicatas {
    None,
    Read(Vec<Duplicata>),
    Unreadable,
}

/// One item of the note, as printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteItem {
    pub description: String,
    /// `None` when it is not eight digits.
    pub ncm: Option<String>,
    pub unit: String,
    /// In ten-thousandths of `unit`.
    pub quantity: i64,
    /// Of one `unit`, in ten-billionths of a real.
    pub unit_price: i64,
    /// The same quantity in ten-thousandths of a kilogram, when the note is taxed by the kilogram.
    pub kilograms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteItems {
    None,
    Read(Vec<NoteItem>),
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protocol {
    pub status: u16,
    pub number: Option<String>,
    pub received_at: Option<DateTime<FixedOffset>>,
    pub digest_matches: bool,
    pub key_matches: bool,
}

impl Protocol {
    pub fn is_shown(&self) -> bool {
        self.status == 100 && self.key_matches && self.digest_matches
    }
}

/// Not `PartialEq`: `content_digest` must only be compared with `nfe::same_content` (SEC-L6).
#[derive(Debug, Clone)]
pub struct NfeData {
    pub kind: NfeKind,
    pub model: u8,
    pub environment: Environment,
    pub direction: NoteDirection,
    pub access_key: AccessKey,
    pub number: String,
    pub series: Option<String>,
    pub issued_on: NaiveDate,
    pub issued_at: Option<DateTime<FixedOffset>>,
    pub issuer: Party,
    pub recipient: Option<Party>,
    pub total: i64,
    pub duplicatas: Duplicatas,
    /// Its "natureza da operação"; `None` too when it is odd.
    pub nature: Option<String>,
    pub items: NoteItems,
    /// From the CFOP of its items; `None` too when a code is missing or odd, and for a
    /// complementary note.
    pub future_delivery: Option<FutureDelivery>,
    pub protocol: Option<Protocol>,
    /// The digest of the canonical signed `infNFe`, **computed** by `read_verified` and set only
    /// when the digest step ran and matched the signature's `DigestValue`. `None` on
    /// `DigestMismatch`, on every earlier problem, without a signature, and always from `read`.
    /// The file's own `DigestValue` is never exposed (review SEC-M2).
    ///
    /// For callers (ADR 0016 Amendment 5, M8): "same content" uses **only**
    /// `nfe::same_content`, which is false whenever either side is `None` (review SEC-L6);
    /// "upgrade to verified" additionally needs `verdict.is_valid()`. Store it with `as_str()`
    /// and read it back with `ContentDigest::parse`.
    pub content_digest: Option<ContentDigest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyRole {
    Recipient,
    Issuer,
}

/// Reads the note and verifies its XMLDSig signature against `anchors` (ADR 0018 Decision 2 and
/// Amendment 1). It runs the same hostile-input checks and the same locator as `read`, so it
/// refuses exactly what `read` refuses, and the verdict is about the very `infNFe` node every
/// field was read from. Only `SignatureVerdict::is_valid()` (a checked chain) means verified.
pub fn read_verified(
    bytes: &[u8],
    anchors: &TrustAnchors,
) -> Result<(NfeData, SignatureVerdict), DomainError> {
    read::with_located(bytes, |located, mut data| {
        let (verdict, content_digest) = signature::verify(located, &data, anchors);
        data.content_digest = content_digest;
        (data, verdict)
    })
}

pub fn company_role(data: &NfeData, company_documents: &[Document]) -> Option<CompanyRole> {
    let is_issuer = company_documents.contains(&data.issuer.document);
    let is_recipient = data
        .recipient
        .as_ref()
        .is_some_and(|recipient| company_documents.contains(&recipient.document));
    match (is_issuer, is_recipient) {
        (true, true) if data.direction == NoteDirection::Inbound => Some(CompanyRole::Recipient),
        (true, _) => Some(CompanyRole::Issuer),
        (false, true) => Some(CompanyRole::Recipient),
        (false, false) => None,
    }
}

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod signature_tests;
