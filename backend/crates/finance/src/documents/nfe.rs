//! The NF-e reading the documents use, over the one shared verifier
//! `shared_kernel::nfe::read_verified` (ADR 0016 Amendment 5: "one verifier, one code path").
//! Finance only maps the kernel's verdict to what it stores; it has no XML reading of its own.
use shared_kernel::DomainError;
use shared_kernel::nfe::{self, NfeData, SignatureVerdict, TrustAnchors};

/// What the shared reader hands back. `data.content_digest` is the digest the verifier recomputed
/// and found equal to the signed one (S0b SEC-M2); compare it only with `nfe::same_content`
/// (SEC-L6). The file's claimed `DigestValue` is never used.
#[derive(Debug, Clone)]
pub struct VerifiedNfe {
    pub data: NfeData,
    pub verdict: SignatureVerdict,
}

impl VerifiedNfe {
    /// Only a checked chain is verified (`valid`, or `valid_legacy_chain` when enabled).
    pub fn is_verified(&self) -> bool {
        self.verdict.is_valid()
    }

    /// The value stored in `document_invoices.signature`.
    pub fn stored_signature(&self) -> &'static str {
        self.verdict.stored()
    }

    /// What the member reads about a signature that is not verified; `None` when verified.
    pub fn signature_text(&self) -> Option<&'static str> {
        (!self.is_verified()).then(|| signature_text(self.verdict.code()))
    }
}

/// One text per verdict (invoice-import AC-35, the same policy for attachments, ADR 0018
/// Decision 2): says what was found, without suggesting fraud or safety that is not known.
pub fn signature_text(code: &str) -> &'static str {
    match code {
        "digest_mismatch" | "bad_signature" | "reference_mismatch" | "malformed" => {
            "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado."
        }
        "signer_not_issuer" => "Esta nota foi assinada por um certificado que não é do emitente.",
        "certificate_not_valid_at_issue" => {
            "O certificado que assinou esta nota não era válido na data de emissão."
        }
        "absent" => "Este XML não tem assinatura digital.",
        "untrusted_chain" | "valid_unchained" => {
            "Não reconhecemos o certificado que assinou esta nota."
        }
        "unsupported_algorithm" => {
            "Esta nota usa um tipo de assinatura que o sistema não consegue conferir."
        }
        _ => "Não foi possível verificar a assinatura digital desta nota.",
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

/// The adapter over `nfe::read_verified` with the trust anchors `app` builds once at startup
/// (an empty or unparsable bundle fails the startup, Amendment 5 H1; never a stored verdict).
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
        let (data, verdict) = nfe::read_verified(bytes, &self.anchors).map_err(on_file)?;
        Ok(VerifiedNfe { data, verdict })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::nfe::SignatureProblem;

    use super::*;

    #[test]
    fn every_signature_problem_has_its_ac_35_text() {
        let altered = "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado.";
        for (problem, text) in [
            (SignatureProblem::DigestMismatch, altered),
            (SignatureProblem::BadSignature, altered),
            (SignatureProblem::ReferenceMismatch, altered),
            (SignatureProblem::Malformed, altered),
            (
                SignatureProblem::SignerNotIssuer,
                "Esta nota foi assinada por um certificado que não é do emitente.",
            ),
            (
                SignatureProblem::CertificateNotValidAtIssue,
                "O certificado que assinou esta nota não era válido na data de emissão.",
            ),
            (
                SignatureProblem::UntrustedChain,
                "Não reconhecemos o certificado que assinou esta nota.",
            ),
            (
                SignatureProblem::UnsupportedAlgorithm,
                "Esta nota usa um tipo de assinatura que o sistema não consegue conferir.",
            ),
        ] {
            assert_eq!(signature_text(problem.code()), text, "{problem:?}");
        }
        assert_eq!(SignatureProblem::ALL.len(), 8);
    }

    #[test]
    fn the_other_verdicts_have_their_ac_35_text() {
        assert_eq!(
            signature_text("absent"),
            "Este XML não tem assinatura digital."
        );
        assert_eq!(
            signature_text("valid_unchained"),
            "Não reconhecemos o certificado que assinou esta nota."
        );
        assert_eq!(
            signature_text("a_code_from_a_later_kernel"),
            "Não foi possível verificar a assinatura digital desta nota."
        );
    }
}
