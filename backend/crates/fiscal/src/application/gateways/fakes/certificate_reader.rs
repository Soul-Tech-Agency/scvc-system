use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use shared_kernel::{DomainError, UseCaseError};

use crate::application::gateways::certificate_reader::{CertificateFacts, CertificateReader};

pub struct FakeCertificateReader {
    facts: CertificateFacts,
    password: String,
    calls: AtomicUsize,
}

impl FakeCertificateReader {
    pub fn new(facts: CertificateFacts, password: &str) -> Self {
        Self {
            facts,
            password: password.to_string(),
            calls: AtomicUsize::new(0),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl CertificateReader for FakeCertificateReader {
    async fn read(&self, _pfx: &[u8], password: &str) -> Result<CertificateFacts, UseCaseError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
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
