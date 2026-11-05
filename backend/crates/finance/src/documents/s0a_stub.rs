//! # S0a STUB — replace mechanically when ADR 0016 slice S0a lands
//!
//! Every item here stands in for a `shared_kernel` piece that slice S0a (`build/be-attach-s0a`)
//! adds. S0a was put on hold for the alphanumeric-CNPJ check (Amendment 6), so S1/S2 build
//! against these minimal local copies. Each item names its replacement; the replacement keeps
//! the same name and shape, so the swap is a `use` change plus deleting this file:
//!
//! | Stub here | Replaced by |
//! |---|---|
//! | `FISCAL_DOCUMENT_YEARS` | `shared_kernel::retention::FISCAL_DOCUMENT_YEARS` |
//! | `PAYROLL_READ` | `shared_kernel::value_objects::permission::PAYROLL_READ` |
//! | `normalize_for_search` | `shared_kernel::text::normalize_for_search` |
//! | `OriginalName` | `shared_kernel::storage::OriginalName` |
//! | `AccessKey` | `shared_kernel::nfe::AccessKey` |
//! | `MAX_XML_BYTES`, `looks_like_xml` | `shared_kernel::nfe::MAX_XML_BYTES`, `MediaType::Xml` sniffing |
//! | `NfeData`, `NfeParty`, `NfeEnvironment`, `SignatureVerdict`, `VerifiedNfe` | `shared_kernel::nfe::{NfeData, Party, SignatureVerdict, ...}` |
//! | `NfeReader` + `UnavailableNfeReader` | an adapter over `shared_kernel::nfe::read_verified(bytes, &TrustAnchors)` handed in by `app` (S3) |
//! | `FiscalNoteChanged` | `shared_kernel::events::fiscal::FiscalNoteChanged` |
//!
//! Nothing outside `finance` sees these types.

use std::fmt;

use chrono::NaiveDate;
use serde::Deserialize;
use shared_kernel::DomainError;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use uuid::Uuid;

/// Stub of `shared_kernel::retention::FISCAL_DOCUMENT_YEARS` ("confirmar com o contador").
pub const FISCAL_DOCUMENT_YEARS: i32 = 5;

/// Stub of `shared_kernel::value_objects::permission::PAYROLL_READ` ("Folha").
pub const PAYROLL_READ: &str = "payroll:read";

/// Stub of `shared_kernel::nfe::MAX_XML_BYTES` (fiscal's limit).
pub const MAX_XML_BYTES: u64 = 1024 * 1024;

/// Stub of `shared_kernel::text::normalize_for_search`: party's `NormalizedName` rule (NFD,
/// lowercase, combining marks removed, alphanumerics and spaces kept, spaces collapsed).
pub fn normalize_for_search(input: &str) -> String {
    let cleaned: String = input
        .nfd()
        .flat_map(char::to_lowercase)
        .filter(|character| !is_combining_mark(*character))
        .filter(|character| character.is_alphanumeric() || character.is_whitespace())
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

const ORIGINAL_NAME_MAX: usize = 255;

/// Stub of `shared_kernel::storage::OriginalName` (Decision 14): the last path segment, NFC,
/// trimmed, control and bidi characters removed, cut to 255 characters; empty is `None`. Its
/// `Debug` hides the value so it never lands in a log.
#[derive(Clone, PartialEq, Eq)]
pub struct OriginalName(String);

fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

impl OriginalName {
    pub fn new(input: &str) -> Option<Self> {
        let segment = input.rsplit(['/', '\\']).next().unwrap_or_default();
        let cleaned: String = segment
            .nfc()
            .filter(|character| !character.is_control() && !is_bidi_control(*character))
            .collect();
        let trimmed: String = cleaned.trim().chars().take(ORIGINAL_NAME_MAX).collect();
        let trimmed = trimmed.trim();
        (!trimmed.is_empty()).then(|| Self(trimmed.to_string()))
    }

    /// The stored text, already clean (no new cleaning; `None` for an empty value).
    pub fn restore(stored: String) -> Option<Self> {
        (!stored.is_empty()).then_some(Self(stored))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The search form of Decision 2 (L1): `.`, `_` and `-` become spaces, then the kernel
    /// normalizer.
    pub fn search_form(&self) -> String {
        normalize_for_search(&self.0.replace(['.', '_', '-'], " "))
    }
}

impl fmt::Debug for OriginalName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OriginalName(..)")
    }
}

const ACCESS_KEY_LENGTH: usize = 44;

/// Stub of `shared_kernel::nfe::AccessKey`, already with Amendment 6 (NT Conjunta 2025.001):
/// `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`, spaces and dots stripped and upper-cased first, mod-11 over
/// the first 43 characters valued at ASCII − 48, weights 2–9 from the right.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccessKey(String);

fn access_key_invalid() -> DomainError {
    DomainError::Invalid {
        field: "access_key",
        message: "Chave de acesso inválida.".to_string(),
    }
}

pub fn access_key_check_digit(first_43: &[u8]) -> u8 {
    let mut weight = 2u32;
    let mut sum = 0u32;
    for byte in first_43.iter().rev() {
        sum += u32::from(byte - b'0') * weight;
        weight = if weight == 9 { 2 } else { weight + 1 };
    }
    let remainder = sum % 11;
    if remainder < 2 {
        0
    } else {
        u8::try_from(11 - remainder).unwrap_or(0)
    }
}

impl AccessKey {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !matches!(character, ' ' | '.'))
            .map(|character| character.to_ascii_uppercase())
            .collect();
        let bytes = value.as_bytes();
        if bytes.len() != ACCESS_KEY_LENGTH {
            return Err(access_key_invalid());
        }
        let shape = bytes.iter().enumerate().all(|(index, byte)| {
            if (6..18).contains(&index) {
                byte.is_ascii_digit() || byte.is_ascii_uppercase()
            } else {
                byte.is_ascii_digit()
            }
        });
        if !shape || access_key_check_digit(&bytes[..43]) != bytes[43] - b'0' {
            return Err(access_key_invalid());
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The model, positions 21–22 (`55` NF-e, `65` NFC-e).
    pub fn model(&self) -> &str {
        &self.0[20..22]
    }
}

/// Stub of the kernel's `MediaType::Xml` sniffing: an optional UTF-8 BOM, optional whitespace,
/// then `<?xml`, `<nfeProc` or `<NFe`.
pub fn looks_like_xml(first_bytes: &[u8]) -> bool {
    let rest = first_bytes
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(first_bytes);
    let start = rest
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(rest.len());
    let rest = &rest[start..];
    [b"<?xml".as_slice(), b"<nfeProc", b"<NFe"]
        .iter()
        .any(|prefix| rest.starts_with(prefix))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NfeEnvironment {
    Production,
    Homologation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeParty {
    pub document: Option<String>,
    pub name: Option<String>,
}

/// Stub of the fields `shared_kernel::nfe::NfeData` carries that attachments use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeData {
    pub model: String,
    pub environment: NfeEnvironment,
    pub access_key: AccessKey,
    pub number: Option<String>,
    pub series: Option<String>,
    pub issued_on: Option<NaiveDate>,
    pub issuer: NfeParty,
    pub recipient: Option<NfeParty>,
    pub total: Option<i64>,
}

/// Stub of `shared_kernel::nfe::SignatureVerdict` (ADR 0018 Decision 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureVerdict {
    Valid { chain_checked: bool },
    Invalid,
    Absent,
}

impl SignatureVerdict {
    /// Amendment 5, H1: valid only with a checked chain.
    pub fn is_valid(self) -> bool {
        matches!(
            self,
            SignatureVerdict::Valid {
                chain_checked: true
            }
        )
    }
}

/// What `read_verified` hands back, with the signed `infNFe` `DigestValue` (Amendment 5, M8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedNfe {
    pub data: NfeData,
    pub verdict: SignatureVerdict,
    pub signed_digest: Option<String>,
}

/// Stub of the one entry point `shared_kernel::nfe::read_verified` (Amendment 5, "One
/// verifier, one code path"). Finance's XML path calls only this; S3 hands in an adapter over
/// the kernel function with the `TrustAnchors` `app` builds.
pub trait NfeReader: Send + Sync {
    fn read_verified(&self, bytes: &[u8]) -> Result<VerifiedNfe, DomainError>;
}

/// Until S0a: every XML is refused as "not an NF-e". Never wired in production (S3 wires the
/// kernel adapter).
pub struct UnavailableNfeReader;

impl NfeReader for UnavailableNfeReader {
    fn read_verified(&self, _bytes: &[u8]) -> Result<VerifiedNfe, DomainError> {
        Err(DomainError::Invalid {
            field: "file",
            message: "Este XML não é de uma NF-e.".to_string(),
        })
    }
}

/// Stub of `shared_kernel::events::fiscal::FiscalNoteChanged` (Decision 6, Amendment 4).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FiscalNoteChanged {
    pub company_id: Uuid,
    pub invoice_id: Uuid,
    pub access_key: Option<String>,
    pub direction: String,
    pub status: String,
    pub operation: Option<String>,
    pub operation_id: Option<Uuid>,
    pub version: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_check_digit(first_43: &str) -> String {
        let digit = access_key_check_digit(first_43.as_bytes());
        format!("{first_43}{digit}")
    }

    #[test]
    fn the_manuals_example_key_is_valid_and_a_wrong_digit_is_not() {
        let key = AccessKey::new("5206 0433 0099 1100 2506 5501 2000 0007 8002 6730 1615").unwrap();
        assert_eq!(key.as_str(), "52060433009911002506550120000007800267301615");
        assert_eq!(key.model(), "55");
        assert!(AccessKey::new("52060433009911002506550120000007800267301614").is_err());
        assert_eq!(
            AccessKey::new("41260712ABC34501DE35550010000000011123456781")
                .unwrap()
                .model(),
            "55"
        );
    }

    #[test]
    fn an_alphanumeric_cnpj_key_uses_ascii_minus_48_and_lower_case_is_upper_cased() {
        let key = with_check_digit("41260712ABC34501DE3555001000000001112345678");
        assert!(AccessKey::new(&key).is_ok());
        assert!(AccessKey::new(&key.to_lowercase()).is_ok());
        // 'A' weighs 17, not 10: a digit-valued weighting would give another check digit.
        let as_digits: String = key[..43]
            .chars()
            .map(|character| {
                if character.is_ascii_uppercase() {
                    '0'
                } else {
                    character
                }
            })
            .collect();
        assert_ne!(
            access_key_check_digit(as_digits.as_bytes()),
            access_key_check_digit(&key.as_bytes()[..43])
        );
    }

    #[test]
    fn a_letter_outside_the_cnpj_positions_is_refused() {
        let key = with_check_digit("41A60712ABC34501DE3555001000000001112345678");
        assert!(AccessKey::new(&key).is_err());
        let key = with_check_digit("41260712ABC34501DE355500100000000111234567A");
        assert!(AccessKey::new(&key).is_err());
    }

    #[test]
    fn an_original_name_keeps_the_last_segment_without_controls_or_bidi() {
        let name = OriginalName::new("C:\\fotos\\..\\recibo\u{202E}fdp.exe\u{0007}  ").unwrap();
        assert_eq!(name.as_str(), "recibofdp.exe");
        assert_eq!(
            OriginalName::new("/tmp/a/nota_123.pdf").unwrap().as_str(),
            "nota_123.pdf"
        );
        assert!(OriginalName::new("  \u{200F} ").is_none());
        assert!(OriginalName::new("pasta/").is_none());
        let long = "a".repeat(300);
        assert_eq!(OriginalName::new(&long).unwrap().as_str().len(), 255);
        assert_eq!(format!("{name:?}"), "OriginalName(..)");
    }

    #[test]
    fn an_original_name_is_nfc_and_searchable_without_accents_or_separators() {
        let decomposed = "Recibo Jose\u{0301}_nota-123.PDF";
        let name = OriginalName::new(decomposed).unwrap();
        assert_eq!(name.as_str(), "Recibo José_nota-123.PDF");
        assert_eq!(name.search_form(), "recibo jose nota 123 pdf");
    }

    #[test]
    fn xml_is_recognized_after_a_bom_and_spaces_and_a_pdf_is_not() {
        assert!(looks_like_xml(b"\xEF\xBB\xBF  \n<?xml version=\"1.0\"?>"));
        assert!(looks_like_xml(b"<nfeProc versao=\"4.00\">"));
        assert!(looks_like_xml(b"<NFe xmlns="));
        assert!(!looks_like_xml(b"%PDF-1.7"));
        assert!(!looks_like_xml(b"<html>"));
    }

    #[test]
    fn only_a_checked_chain_is_valid() {
        assert!(
            SignatureVerdict::Valid {
                chain_checked: true
            }
            .is_valid()
        );
        assert!(
            !SignatureVerdict::Valid {
                chain_checked: false
            }
            .is_valid()
        );
        assert!(!SignatureVerdict::Invalid.is_valid());
        assert!(!SignatureVerdict::Absent.is_valid());
    }
}
