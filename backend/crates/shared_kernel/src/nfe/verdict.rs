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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureVerdict {
    Valid {
        signer: Document,
        chain_checked: bool,
    },
    Invalid(SignatureProblem),
    Absent,
}

impl SignatureVerdict {
    pub fn is_valid(&self) -> bool {
        matches!(
            self,
            Self::Valid {
                chain_checked: true,
                ..
            }
        )
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Valid {
                chain_checked: true,
                ..
            } => "valid",
            Self::Valid {
                chain_checked: false,
                ..
            } => "valid_unchained",
            Self::Invalid(problem) => problem.code(),
            Self::Absent => "absent",
        }
    }

    pub fn stored(&self) -> &'static str {
        match self {
            Self::Valid {
                chain_checked: true,
                ..
            } => "valid",
            Self::Valid {
                chain_checked: false,
                ..
            } => "valid_unchained",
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

    #[test]
    fn only_a_signature_whose_chain_was_checked_is_valid() {
        let chained = SignatureVerdict::Valid {
            signer: signer(),
            chain_checked: true,
        };
        let unchained = SignatureVerdict::Valid {
            signer: signer(),
            chain_checked: false,
        };

        assert!(chained.is_valid());
        assert!(!unchained.is_valid());
        assert!(!SignatureVerdict::Absent.is_valid());
        for problem in SignatureProblem::ALL {
            assert!(!SignatureVerdict::Invalid(*problem).is_valid());
        }
    }

    #[test]
    fn every_verdict_has_its_code_and_its_stored_value() {
        let unchained = SignatureVerdict::Valid {
            signer: signer(),
            chain_checked: false,
        };
        let chained = SignatureVerdict::Valid {
            signer: signer(),
            chain_checked: true,
        };

        assert_eq!((chained.code(), chained.stored()), ("valid", "valid"));
        assert_eq!(
            (unchained.code(), unchained.stored()),
            ("valid_unchained", "valid_unchained")
        );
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
