//! The NF-e reading the documents use, over the one shared verifier
//! `shared_kernel::nfe::read_verified` (ADR 0016 Amendment 5: "one verifier, one code path").
//! Finance only maps the kernel's verdict to what it stores; it has no XML reading of its own.
use shared_kernel::DomainError;
use shared_kernel::nfe::{self, NfeData, SIGNATURE_UNAVAILABLE, SignatureVerdict, TrustAnchors};

/// What the shared reader hands back. `verdict` is `None` while the verifier is not available
/// (S0b not landed: the kernel answers `signature_verification_unavailable`), which takes the
/// not-verified path (confirm-to-keep) like any verdict but `Valid` with a checked chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedNfe {
    pub data: NfeData,
    pub verdict: Option<SignatureVerdict>,
    /// The `DigestValue` of the signed `infNFe` (Amendment 5, M8); the kernel does not expose it
    /// yet, so it is `None` until S0b does.
    pub signed_digest: Option<String>,
}

impl VerifiedNfe {
    pub fn is_verified(&self) -> bool {
        self.verdict
            .as_ref()
            .is_some_and(SignatureVerdict::is_valid)
    }

    /// The value stored in `document_invoices.signature`: the kernel's `stored()`, or
    /// `invalid` (not verified) while the verifier is unavailable.
    pub fn stored_signature(&self) -> &'static str {
        self.verdict
            .as_ref()
            .map_or("invalid", SignatureVerdict::stored)
    }
}

pub trait NfeReader: Send + Sync {
    fn read_verified(&self, bytes: &[u8]) -> Result<VerifiedNfe, DomainError>;
}

/// Kernel errors name the field `xml`; the documents routes answer on `file`.
fn on_file(error: DomainError) -> DomainError {
    match error {
        DomainError::Invalid { message, .. } => DomainError::Invalid {
            field: "file",
            message,
        },
        other => other,
    }
}

/// The adapter over `nfe::read_verified` with the trust anchors `app` builds once (S3).
pub struct KernelNfeReader {
    anchors: TrustAnchors,
}

impl KernelNfeReader {
    pub fn new(anchors: TrustAnchors) -> Self {
        Self { anchors }
    }
}

impl NfeReader for KernelNfeReader {
    fn read_verified(&self, bytes: &[u8]) -> Result<VerifiedNfe, DomainError> {
        match nfe::read_verified(bytes, &self.anchors) {
            Ok((data, verdict)) => Ok(VerifiedNfe {
                data,
                verdict: Some(verdict),
                signed_digest: None,
            }),
            Err(DomainError::Rule { code, .. }) if code == SIGNATURE_UNAVAILABLE => {
                Ok(VerifiedNfe {
                    data: nfe::read(bytes).map_err(on_file)?,
                    verdict: None,
                    signed_digest: None,
                })
            }
            Err(error) => Err(on_file(error)),
        }
    }
}
