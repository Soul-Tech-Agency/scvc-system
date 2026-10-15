use reqwest::Certificate;

include!(concat!(env!("OUT_DIR"), "/icp_brasil_roots.rs"));

pub fn parse(roots: &[(&str, &[u8])]) -> Result<Vec<Certificate>, String> {
    let mut certificates = Vec::new();
    for (name, pem) in roots {
        let parsed = Certificate::from_pem_bundle(pem)
            .map_err(|error| format!("{name} is not a PEM certificate: {error}"))?;
        if parsed.is_empty() {
            return Err(format!("{name} holds no certificate"));
        }
        certificates.extend(parsed);
    }
    if certificates.is_empty() {
        return Err(
            "no ICP-Brasil root certificate is bundled in crates/fiscal/certs/icp-brasil (see its README.md)"
                .to_string(),
        );
    }
    Ok(certificates)
}

pub fn bundled() -> Result<Vec<Certificate>, String> {
    parse(ROOTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_file_is_a_pem_certificate() {
        for (name, pem) in ROOTS {
            assert!(parse(&[(name, pem)]).is_ok(), "{name}");
        }
    }

    #[test]
    fn an_empty_bundle_or_a_file_that_is_not_pem_is_refused() {
        assert!(parse(&[]).is_err());
        assert!(parse(&[("broken.pem", b"not a certificate")]).is_err());
    }
}
