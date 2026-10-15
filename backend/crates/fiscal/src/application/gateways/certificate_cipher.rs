use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::sealed_secret::SealedSecret;

pub const SERVICE: &str = "certificate_key";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretField {
    Pfx,
    Password,
}

impl SecretField {
    pub fn as_str(self) -> &'static str {
        match self {
            SecretField::Pfx => "pfx",
            SecretField::Password => "password",
        }
    }
}

#[async_trait]
pub trait CertificateCipher: Send + Sync {
    async fn seal(
        &self,
        company_id: Uuid,
        field: SecretField,
        plain: Vec<u8>,
    ) -> Result<SealedSecret, UseCaseError>;

    async fn open(
        &self,
        company_id: Uuid,
        field: SecretField,
        sealed: &SealedSecret,
    ) -> Result<Vec<u8>, UseCaseError>;
}
