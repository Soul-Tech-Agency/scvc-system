//! The ICP-Brasil certificates the NF-e verifier trusts, parsed once when the caller builds them.
//!
//! Roots end a path; intermediates may only sit inside one. The single certificate inside a note
//! is never added here: it is only ever the leaf. A production caller builds these from the
//! bundle in `crates/fiscal/certs/icp-brasil/` (roots) and `.../icp-brasil/acs/` (intermediates)
//! with `from_pem` or `from_der`, both of which fail on an empty list or a certificate that does
//! not parse, so `app` can refuse to start (ADR 0018 Amendment 1, H1). `empty()` exists only for
//! tests.

use std::fmt;
use std::sync::Arc;

use x509_cert::Certificate;
use x509_cert::der::{DecodePem, Encode};

use super::signature::{parse_certificate, same_name};

pub(crate) struct Anchor {
    pub der: Vec<u8>,
    pub certificate: Certificate,
}

/// The one root whose tree may use sha1WithRSA certificate signatures (ADR 0018 Erratum 3), and
/// the instant before which a note must be issued for that to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LegacyRoot {
    pub index: usize,
    pub cutoff: i64,
}

const SHA1_WITH_RSA: x509_cert::der::asn1::ObjectIdentifier =
    x509_cert::der::asn1::ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.5");

/// Hard cap on the legacy SHA-1 chain: `2021-12-31T23:59:59-03:00` (Erratum 3, condition 3).
pub const LEGACY_SHA1_HARD_CAP: &str = "2021-12-31T23:59:59-03:00";

#[derive(Clone)]
pub struct TrustAnchors {
    roots: Arc<Vec<Anchor>>,
    intermediates: Arc<Vec<Anchor>>,
    legacy: Option<LegacyRoot>,
}

impl fmt::Debug for TrustAnchors {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TrustAnchors")
            .field("roots", &self.roots.len())
            .field("intermediates", &self.intermediates.len())
            .field("legacy_sha1_root", &self.legacy.is_some())
            .finish()
    }
}

fn none_of(kind: &str) -> String {
    format!("the trust anchors hold no {kind} certificate")
}

fn parsed_der(kind: &str, certificates: &[&[u8]]) -> Result<Vec<Anchor>, String> {
    if certificates.is_empty() {
        return Err(none_of(kind));
    }
    certificates
        .iter()
        .enumerate()
        .map(|(index, der)| {
            parse_certificate(der)
                .map(|certificate| Anchor {
                    der: der.to_vec(),
                    certificate,
                })
                .ok_or_else(|| format!("{kind} certificate {index} is not a DER certificate"))
        })
        .collect()
}

fn parsed_pem(kind: &str, certificates: &[&str]) -> Result<Vec<Anchor>, String> {
    if certificates.is_empty() {
        return Err(none_of(kind));
    }
    certificates
        .iter()
        .enumerate()
        .map(|(index, pem)| {
            let not_pem = || format!("{kind} certificate {index} is not a PEM certificate");
            let certificate = Certificate::from_pem(pem.trim()).map_err(|_| not_pem())?;
            let der = certificate.to_der().map_err(|_| not_pem())?;
            let certificate = parse_certificate(&der).ok_or_else(not_pem)?;
            Ok(Anchor { der, certificate })
        })
        .collect()
}

fn sha256_hex(der: &[u8]) -> String {
    use sha2_v0_10::Digest as _;
    sha2_v0_10::Sha256::digest(der)
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect()
}

/// A root must be self-issued (subject = issuer), so an intermediate or a TLS-only authority can
/// never end a signature path (review SEC-L1 b). The self-signature itself is not checked here:
/// several ICP-Brasil roots are not RSA, and a root is trusted by configuration, not by its
/// signature.
fn self_issued(roots: Vec<Anchor>) -> Result<Vec<Anchor>, String> {
    match roots.iter().position(|anchor| {
        let tbs = &anchor.certificate.tbs_certificate;
        !same_name(&tbs.subject, &tbs.issuer)
    }) {
        Some(index) => Err(format!("root certificate {index} is not self-signed")),
        None => Ok(roots),
    }
}

impl TrustAnchors {
    /// Builds the anchors from DER certificates. Fails when either list is empty, any
    /// certificate does not parse as strict DER, or a root is not self-signed.
    pub fn from_der(roots: &[&[u8]], intermediates: &[&[u8]]) -> Result<Self, String> {
        Ok(Self {
            roots: Arc::new(self_issued(parsed_der("root", roots)?)?),
            intermediates: Arc::new(parsed_der("intermediate", intermediates)?),
            legacy: None,
        })
    }

    /// Builds the anchors from PEM texts, one certificate each (the bundle's format). Fails when
    /// either list is empty or any text is not one PEM certificate.
    pub fn from_pem(roots: &[&str], intermediates: &[&str]) -> Result<Self, String> {
        Ok(Self {
            roots: Arc::new(self_issued(parsed_pem("root", roots)?)?),
            intermediates: Arc::new(parsed_pem("intermediate", intermediates)?),
            legacy: None,
        })
    }

    /// No anchors: the verifier then skips the path and answers `valid_unchained` at best.
    /// Tests only; production never builds it (H1).
    #[cfg(any(test, feature = "nfe-testing"))]
    pub fn empty() -> Self {
        Self {
            roots: Arc::new(Vec::new()),
            intermediates: Arc::new(Vec::new()),
            legacy: None,
        }
    }

    /// Lets the tree of one root, named by the SHA-256 of its DER (hex, any case), use
    /// sha1WithRSA certificate signatures for notes issued before the earlier of that root's
    /// `notAfter` and `LEGACY_SHA1_HARD_CAP` (ADR 0018 Erratum 3). With `allow` false the anchors
    /// are returned unchanged (the kill switch). With `allow` true it is an error when the
    /// fingerprint names no bundled root, or names a root that is not itself signed with
    /// sha1WithRSA or that expires after `LEGACY_SHA1_HARD_CAP` (review SEC-L5), so a wrong pin
    /// refuses to start instead of silently disabling or widening.
    pub fn with_legacy_sha1_root(mut self, fingerprint: &str, allow: bool) -> Result<Self, String> {
        if !allow {
            self.legacy = None;
            return Ok(self);
        }
        let wanted = fingerprint.to_ascii_uppercase();
        let index = self
            .roots
            .iter()
            .position(|anchor| sha256_hex(&anchor.der) == wanted)
            .ok_or_else(|| "the legacy SHA-1 root is not among the roots".to_string())?;
        let cap = chrono::DateTime::parse_from_rfc3339(LEGACY_SHA1_HARD_CAP)
            .map_err(|_| "the legacy SHA-1 hard cap does not parse".to_string())?
            .timestamp();
        let not_after = i64::try_from(
            self.roots[index]
                .certificate
                .tbs_certificate
                .validity
                .not_after
                .to_unix_duration()
                .as_secs(),
        )
        .unwrap_or(i64::MAX);
        // Review SEC-L5: only a genuine SHA-1-era root may be pinned. It must itself be signed
        // with sha1WithRSA and expire no later than the hard cap, so pinning a current root
        // (v2's successors, v5, ...) by mistake fails instead of opening SHA-1 for its tree.
        let root = &self.roots[index].certificate;
        if root.signature_algorithm.oid != SHA1_WITH_RSA {
            return Err("the legacy SHA-1 root is not signed with sha1WithRSA".to_string());
        }
        if not_after > cap {
            return Err("the legacy SHA-1 root expires after the hard cap".to_string());
        }
        self.legacy = Some(LegacyRoot {
            index,
            cutoff: not_after.min(cap),
        });
        Ok(self)
    }

    pub fn allows_legacy_sha1_chain(&self) -> bool {
        self.legacy.is_some()
    }

    pub(crate) fn legacy_root(&self) -> Option<(&Anchor, i64)> {
        self.legacy
            .map(|legacy| (&self.roots[legacy.index], legacy.cutoff))
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    pub fn roots(&self) -> impl Iterator<Item = &[u8]> {
        self.roots.iter().map(|anchor| anchor.der.as_slice())
    }

    pub fn intermediates(&self) -> impl Iterator<Item = &[u8]> {
        self.intermediates
            .iter()
            .map(|anchor| anchor.der.as_slice())
    }

    /// Every certificate that may issue another, with whether it ends a path.
    pub(crate) fn candidates(&self) -> impl Iterator<Item = (&Anchor, bool)> {
        self.roots
            .iter()
            .map(|anchor| (anchor, true))
            .chain(self.intermediates.iter().map(|anchor| (anchor, false)))
    }
}
