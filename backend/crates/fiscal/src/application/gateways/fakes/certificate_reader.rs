use async_trait::async_trait;
use shared_kernel::{DomainError, UseCaseError};

use crate::application::gateways::certificate_reader::{CertificateFacts, CertificateReader};

pub struct FakeCertificateReader {
    facts: CertificateFacts,
    password: String,
}

impl FakeCertificateReader {
    pub fn new(facts: CertificateFacts, password: &str) -> Self {
        Self {
            facts,
            password: password.to_string(),
        }
    }
}

#[async_trait]
impl CertificateReader for FakeCertificateReader {
    async fn read(&self, _pfx: &[u8], password: &str) -> Result<CertificateFacts, UseCaseError> {
        if password != self.password {
            return Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                message: "Não foi possível abrir o certificado. Confira o arquivo e a senha."
                    .to_string(),
            }));
        }
        Ok(self.facts.clone())
    }
}
