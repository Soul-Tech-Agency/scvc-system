use crate::value_objects::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureProblem {
    Malformed,
    UnsupportedAlgorithm,
    ReferenceMismatch,
    DigestMismatch,
    BadSignature,
    SignerNotIssuer,
    CertificateNotValidAtIssue,
    UntrustedChain,
}

impl SignatureProblem {
    pub const ALL: &'static [SignatureProblem] = &[
        SignatureProblem::Malformed,
        SignatureProblem::UnsupportedAlgorithm,
        SignatureProblem::ReferenceMismatch,
        SignatureProblem::DigestMismatch,
        SignatureProblem::BadSignature,
        SignatureProblem::SignerNotIssuer,
        SignatureProblem::CertificateNotValidAtIssue,
        SignatureProblem::UntrustedChain,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::UnsupportedAlgorithm => "unsupported_algorithm",
            Self::ReferenceMismatch => "reference_mismatch",
            Self::DigestMismatch => "digest_mismatch",
            Self::BadSignature => "bad_signature",
            Self::SignerNotIssuer => "signer_not_issuer",
            Self::CertificateNotValidAtIssue => "certificate_not_valid_at_issue",
            Self::UntrustedChain => "untrusted_chain",
        }
    }
}

/// How far the certificate chain of a valid signature was established (review CR-L4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainTrust {
    /// A strict path (sha256/sha512WithRSA) to a bundled root: `valid`.
    Checked,
    /// A path to the pinned Raiz v1 root that needed sha1WithRSA certificate signatures, for a
    /// note issued before the cutoff (ADR 0018 Erratum 3): `valid_legacy_chain`, still verified.
    Legacy,
    /// No path was built because the anchors are empty (tests only): `valid_unchained`, never
    /// verified (H1).
    Unchecked,
}

impl ChainTrust {
    pub fn code(self) -> &'static str {
        match self {
            Self::Checked => "valid",
            Self::Legacy => "valid_legacy_chain",
            Self::Unchecked => "valid_unchained",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureVerdict {
    Valid { signer: Document, chain: ChainTrust },
    Invalid(SignatureProblem),
    Absent,
}

impl SignatureVerdict {
    /// Verified: a valid signature whose chain was checked (strictly or on the legacy path).
    pub fn is_valid(&self) -> bool {
        matches!(
            self,
            Self::Valid {
                chain: ChainTrust::Checked | ChainTrust::Legacy,
                ..
            }
        )
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Valid { chain, .. } => chain.code(),
            Self::Invalid(problem) => problem.code(),
            Self::Absent => "absent",
        }
    }

    /// The stored and audited value: valid | valid_legacy_chain | valid_unchained | invalid | absent.
    pub fn stored(&self) -> &'static str {
        match self {
            Self::Valid { chain, .. } => chain.code(),
            Self::Invalid(_) => "invalid",
            Self::Absent => "absent",
        }
    }

    pub fn problem(&self) -> Option<SignatureProblem> {
        match self {
            Self::Invalid(problem) => Some(*problem),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signer() -> Document {
        Document::new("11222333000181").unwrap()
    }

    fn valid(chain: ChainTrust) -> SignatureVerdict {
        SignatureVerdict::Valid {
            signer: signer(),
            chain,
        }
    }

    #[test]
    fn only_a_signature_whose_chain_was_checked_is_valid() {
        assert!(valid(ChainTrust::Checked).is_valid());
        assert!(valid(ChainTrust::Legacy).is_valid());
        assert!(!valid(ChainTrust::Unchecked).is_valid());
        assert!(!SignatureVerdict::Absent.is_valid());
        for problem in SignatureProblem::ALL {
            assert!(!SignatureVerdict::Invalid(*problem).is_valid());
        }
    }

    #[test]
    fn every_verdict_has_its_code_and_its_stored_value() {
        for (chain, code) in [
            (ChainTrust::Checked, "valid"),
            (ChainTrust::Legacy, "valid_legacy_chain"),
            (ChainTrust::Unchecked, "valid_unchained"),
        ] {
            assert_eq!((valid(chain).code(), valid(chain).stored()), (code, code));
        }
        assert_eq!(
            (
                SignatureVerdict::Absent.code(),
                SignatureVerdict::Absent.stored()
            ),
            ("absent", "absent")
        );
        let codes: Vec<_> = SignatureProblem::ALL
            .iter()
            .map(|problem| {
                let verdict = SignatureVerdict::Invalid(*problem);
                assert_eq!(verdict.stored(), "invalid");
                assert_eq!(verdict.problem(), Some(*problem));
                verdict.code()
            })
            .collect();
        assert_eq!(
            codes,
            [
                "malformed",
                "unsupported_algorithm",
                "reference_mismatch",
                "digest_mismatch",
                "bad_signature",
                "signer_not_issuer",
                "certificate_not_valid_at_issue",
                "untrusted_chain"
            ]
        );
    }
}
