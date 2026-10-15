use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct SealedSecret(Vec<u8>);

impl SealedSecret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SealedSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SealedSecret([sealed])")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct CertificateSecret {
    pfx: Vec<u8>,
    password: String,
}

impl CertificateSecret {
    pub fn new(pfx: Vec<u8>, password: String) -> Self {
        Self { pfx, password }
    }

    pub fn pfx(&self) -> &[u8] {
        &self.pfx
    }

    pub fn password(&self) -> &str {
        &self.password
    }
}

impl fmt::Debug for CertificateSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CertificateSecret([redacted])")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_prints_what_it_holds() {
        let sealed = SealedSecret::new(b"cipher".to_vec());
        let secret = CertificateSecret::new(b"pfx".to_vec(), "senha-secreta".to_string());

        assert!(!format!("{sealed:?}").contains("cipher"));
        assert!(!format!("{secret:?}").contains("senha-secreta"));
        assert_eq!(secret.password(), "senha-secreta");
        assert_eq!(sealed.as_bytes(), b"cipher");
    }
}
