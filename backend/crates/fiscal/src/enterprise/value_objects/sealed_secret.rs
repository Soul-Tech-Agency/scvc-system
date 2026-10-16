use std::fmt;

use zeroize::Zeroizing;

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
    pfx: Zeroizing<Vec<u8>>,
    password: Zeroizing<String>,
}

impl CertificateSecret {
    pub fn new(pfx: Vec<u8>, password: String) -> Self {
        Self {
            pfx: Zeroizing::new(pfx),
            password: Zeroizing::new(password),
        }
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
    fn keeps_the_pfx_and_the_password_in_buffers_wiped_on_drop() {
        let secret = CertificateSecret::new(b"pfx".to_vec(), "senha".to_string());

        let _: &Zeroizing<Vec<u8>> = &secret.pfx;
        let _: &Zeroizing<String> = &secret.password;
        assert_eq!(secret.clone(), secret);
    }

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
