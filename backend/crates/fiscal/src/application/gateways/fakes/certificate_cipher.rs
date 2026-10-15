use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::gateways::certificate_cipher::{CertificateCipher, SecretField};
use crate::enterprise::value_objects::sealed_secret::SealedSecret;

const PREFIX: &[u8] = b"sealed:";

#[derive(Default)]
pub struct FakeCertificateCipher;

fn context(company_id: Uuid, field: SecretField) -> Vec<u8> {
    [
        PREFIX,
        company_id.as_bytes().as_slice(),
        field.as_str().as_bytes(),
        b":",
    ]
    .concat()
}

impl FakeCertificateCipher {
    pub fn sealed(company_id: Uuid, field: SecretField, plain: &[u8]) -> SealedSecret {
        SealedSecret::new(
            context(company_id, field)
                .into_iter()
                .chain(plain.iter().rev().copied())
                .collect(),
        )
    }
}

#[async_trait]
impl CertificateCipher for FakeCertificateCipher {
    async fn seal(
        &self,
        company_id: Uuid,
        field: SecretField,
        plain: Vec<u8>,
    ) -> Result<SealedSecret, UseCaseError> {
        Ok(Self::sealed(company_id, field, &plain))
    }

    async fn open(
        &self,
        company_id: Uuid,
        field: SecretField,
        sealed: &SealedSecret,
    ) -> Result<Vec<u8>, UseCaseError> {
        match sealed
            .as_bytes()
            .strip_prefix(context(company_id, field).as_slice())
        {
            Some(rest) => Ok(rest.iter().rev().copied().collect()),
            None => Err(UseCaseError::Gateway {
                service: "certificate_key",
                source: "not sealed by this key for this company and field".into(),
            }),
        }
    }
}
