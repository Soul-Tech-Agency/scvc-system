//! The ICP-Brasil anchors for NF-e **signature** verification (ADR 0018 Decision 2 step 9,
//! Amendment 1 H1, Erratum 2). They are the current roots (`certs/icp-brasil/*.pem`, the same files
//! the SEFAZ TLS client trusts), the expired signature-only roots
//! (`certs/icp-brasil-signature/roots/`), and the intermediates of both trees
//! (`certs/icp-brasil/acs/`, `certs/icp-brasil-signature/acs/`).
//!
//! Nothing here is ever handed to the SEFAZ client: that client reads only `icp_brasil::ROOTS`.
//! `app` calls `signature_anchors()` at startup and refuses to start on an error (H1).

use shared_kernel::nfe::TrustAnchors;

use super::icp_brasil::ROOTS;

include!(concat!(env!("OUT_DIR"), "/icp_brasil_signature.rs"));

fn texts<'a>(files: &[&[(&'a str, &'a [u8])]]) -> Result<Vec<&'a str>, String> {
    files
        .iter()
        .flat_map(|list| list.iter())
        .map(|(name, bytes)| {
            std::str::from_utf8(bytes).map_err(|_| format!("{name} is not a PEM text file"))
        })
        .collect()
}

/// SHA-256 of the DER of "Autoridade Certificadora Raiz Brasileira v1"
/// (`certs/icp-brasil-signature/roots/ac-raiz-brasileira-v1.pem`): the only root whose tree may use
/// sha1WithRSA certificate signatures (ADR 0018 Erratum 3).
pub const RAIZ_V1_SHA256: &str = "CBD8ED38D4A2D677D453D70DD8890AF4F6374CBA6299943F1AB3A6936C6FD795";

/// Kill switch for the legacy SHA-1 chain (Erratum 3). **false** until the user accepts the
/// residual risk; flipping it to `true` is the whole change (no schema change either way).
pub const ALLOW_LEGACY_SHA1_CHAIN: bool = false;

/// The trust anchors for NF-e signatures. Fails when any list is empty, a file does not parse,
/// a root is not self-signed, or (with the legacy chain on) the Raiz v1 pin names no root.
pub fn signature_anchors() -> Result<TrustAnchors, String> {
    signature_anchors_with(ALLOW_LEGACY_SHA1_CHAIN)
}

fn signature_anchors_with(allow_legacy_sha1_chain: bool) -> Result<TrustAnchors, String> {
    let roots = texts(&[ROOTS, SIGNATURE_ONLY_ROOTS])?;
    let intermediates = texts(&[SIGNATURE_INTERMEDIATES, SIGNATURE_ONLY_INTERMEDIATES])?;
    TrustAnchors::from_pem(&roots, &intermediates)?
        .with_legacy_sha1_root(RAIZ_V1_SHA256, allow_legacy_sha1_chain)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn pem_names(folder: &str) -> Vec<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "pem"))
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn names(list: &[(&str, &[u8])]) -> Vec<String> {
        let mut names: Vec<String> = list.iter().map(|(name, _)| (*name).to_string()).collect();
        names.sort();
        names
    }

    #[test]
    fn signature_only_roots_are_not_tls_anchors() {
        // The TLS set is exactly certs/icp-brasil/*.pem, byte for byte.
        assert_eq!(names(ROOTS), pem_names("certs/icp-brasil"));
        for (name, bytes) in ROOTS {
            let on_disk = std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("certs/icp-brasil")
                    .join(name),
            )
            .unwrap();
            assert_eq!(*bytes, on_disk.as_slice(), "{name}");
        }
        // No signature-only or intermediate file is in it.
        for (name, bytes) in SIGNATURE_ONLY_ROOTS
            .iter()
            .chain(SIGNATURE_ONLY_INTERMEDIATES)
            .chain(SIGNATURE_INTERMEDIATES)
        {
            assert!(
                !ROOTS.iter().any(|(_, tls)| tls == bytes),
                "{name} must never be a TLS anchor"
            );
        }
        assert_eq!(
            names(SIGNATURE_ONLY_ROOTS),
            pem_names("certs/icp-brasil-signature/roots")
        );
        assert_eq!(
            names(SIGNATURE_ONLY_INTERMEDIATES),
            pem_names("certs/icp-brasil-signature/acs")
        );
        assert_eq!(
            names(SIGNATURE_INTERMEDIATES),
            pem_names("certs/icp-brasil/acs")
        );
    }

    /// The SEFAZ TLS roots, pinned by the SHA-256 of their DER (`certs/icp-brasil/README.md`):
    /// Raiz v5, v10, v11, v12, v13. Any other file in that folder fails this test (SEC-L1 a).
    const TLS_ROOT_FINGERPRINTS: &[&str] = &[
        "CAA53FC6091C6951887C976E378F6EF89AA6377C55D97B6475422B71ED7E9B17",
        "6E0BFF069A26994C15DE2C4888CC54AF84882E5495B7FBF66BE9CCFFEC7489F6",
        "1406710058180FA4081AAB3F246F1702429C552A11FA3143B84C88CB3AB8E5E7",
        "D8478E37CE19C690CF657381E68FE600E4E1A042536830F06847E03E554C4B01",
        "2B07D0BC02C4A6E0478ED22D0D99E8F97E1827B269097696A7FEB6AAD30C3AC8",
    ];

    fn fingerprints(list: &[(&str, &[u8])]) -> Vec<String> {
        use sha2_v0_10::Digest as _;
        use x509_cert::der::{DecodePem, Encode};
        let mut found: Vec<String> = list
            .iter()
            .map(|(name, pem)| {
                let text = std::str::from_utf8(pem).unwrap();
                let certificate = x509_cert::Certificate::from_pem(text.trim())
                    .unwrap_or_else(|_| panic!("{name} is not one PEM certificate"));
                sha2_v0_10::Sha256::digest(certificate.to_der().unwrap())
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect()
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn the_tls_roots_are_exactly_the_pinned_icp_brasil_roots() {
        let mut pinned: Vec<String> = TLS_ROOT_FINGERPRINTS
            .iter()
            .map(|fingerprint| (*fingerprint).to_string())
            .collect();
        pinned.sort();

        assert_eq!(fingerprints(ROOTS), pinned);
    }

    #[test]
    fn no_signature_only_or_intermediate_certificate_is_a_tls_root_by_fingerprint() {
        let tls = fingerprints(ROOTS);
        for list in [
            SIGNATURE_ONLY_ROOTS,
            SIGNATURE_ONLY_INTERMEDIATES,
            SIGNATURE_INTERMEDIATES,
        ] {
            for fingerprint in fingerprints(list) {
                assert!(!tls.contains(&fingerprint), "{fingerprint} is a TLS root");
            }
        }
    }

    #[test]
    fn the_production_anchors_follow_the_kill_switch() {
        // Today the switch is off (until the user accepts the residual risk); flipping the one
        // constant turns the pin on with no other change.
        assert_eq!(
            signature_anchors().unwrap().allows_legacy_sha1_chain(),
            ALLOW_LEGACY_SHA1_CHAIN
        );
    }

    #[test]
    fn both_kill_switch_settings_build_and_the_pin_names_the_bundled_v1_root() {
        assert!(
            !signature_anchors_with(false)
                .unwrap()
                .allows_legacy_sha1_chain()
        );
        assert!(
            signature_anchors_with(true)
                .unwrap()
                .allows_legacy_sha1_chain()
        );

        let v1 = SIGNATURE_ONLY_ROOTS
            .iter()
            .find(|(name, _)| *name == "ac-raiz-brasileira-v1.pem")
            .expect("Raiz v1 is bundled");
        assert_eq!(fingerprints(&[*v1]), [RAIZ_V1_SHA256.to_string()]);
    }

    #[test]
    fn the_signature_anchors_load_every_bundled_file() {
        let anchors = signature_anchors().unwrap();

        assert_eq!(
            anchors.roots().count(),
            ROOTS.len() + SIGNATURE_ONLY_ROOTS.len()
        );
        assert_eq!(
            anchors.intermediates().count(),
            SIGNATURE_INTERMEDIATES.len() + SIGNATURE_ONLY_INTERMEDIATES.len()
        );
        assert!(!SIGNATURE_ONLY_ROOTS.is_empty());
    }
}
