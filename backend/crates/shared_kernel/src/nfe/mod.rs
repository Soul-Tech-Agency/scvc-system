mod access_key;
mod anchors;
pub mod depth;
mod locate;
mod read;
mod verdict;

use chrono::{DateTime, FixedOffset, NaiveDate};

use crate::error::DomainError;
use crate::value_objects::Document;

pub use access_key::{AccessKey, KeyIssuer, KeyParts, check_digit};
pub use anchors::TrustAnchors;
pub use read::{cents, read};
pub use verdict::{SignatureProblem, SignatureVerdict};

pub const MAX_XML_BYTES: usize = 1024 * 1024;
pub const MAX_DUPLICATAS: usize = 120;
pub const SIGNATURE_UNAVAILABLE: &str = "signature_verification_unavailable";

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

#[derive(Debug, Clone, PartialEq, Eq)]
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
    pub protocol: Option<Protocol>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanyRole {
    Recipient,
    Issuer,
}

/// Reads the note and verifies its XMLDSig signature. Until slice S0b lands, it runs the same
/// hostile-input checks and locator as `read` and then always answers the `Rule` error
/// `SIGNATURE_UNAVAILABLE`, so no caller can mistake an unverified note for a verified one.
pub fn read_verified(
    bytes: &[u8],
    anchors: &TrustAnchors,
) -> Result<(NfeData, SignatureVerdict), DomainError> {
    let _ = anchors;
    read(bytes)?;
    Err(DomainError::Rule {
        code: SIGNATURE_UNAVAILABLE,
        message: "Não foi possível verificar a assinatura digital deste XML.".to_string(),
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
