use aes_gcm::aead::{Aead, Generate, KeyInit, Nonce, Payload};
use aes_gcm::{Aes256Gcm, Key};
use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::application::gateways::certificate_cipher::{CertificateCipher, SERVICE, SecretField};
use crate::enterprise::value_objects::sealed_secret::SealedSecret;

const VERSION: u8 = 2;
const KEY_ID: u8 = 1;
const HEADER_LENGTH: usize = 2;
const NONCE_LENGTH: usize = 12;
const AAD_LABEL: &[u8] = b"fiscal.certificates";

fn failure(message: &'static str) -> UseCaseError {
    UseCaseError::Gateway {
        service: SERVICE,
        source: message.into(),
    }
}

fn associated_data(key_id: u8, company_id: Uuid, field: SecretField) -> Vec<u8> {
    [
        AAD_LABEL,
        &[VERSION, key_id],
        company_id.as_bytes().as_slice(),
        field.as_str().as_bytes(),
    ]
    .concat()
}

#[derive(Clone)]
pub struct AesCertificateCipher {
    cipher: Aes256Gcm,
}

impl AesCertificateCipher {
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            cipher: Aes256Gcm::new(&Key::<Aes256Gcm>::from(key)),
        }
    }

    fn seal_now(
        &self,
        company_id: Uuid,
        field: SecretField,
        plain: &[u8],
    ) -> Result<Vec<u8>, UseCaseError> {
        let nonce = Nonce::<Aes256Gcm>::try_generate()
            .map_err(|_| failure("no random source for the nonce"))?;
        let aad = associated_data(KEY_ID, company_id, field);
        let sealed = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plain,
                    aad: &aad,
                },
            )
            .map_err(|_| failure("could not seal the certificate"))?;
        let mut out = Vec::with_capacity(HEADER_LENGTH + NONCE_LENGTH + sealed.len());
        out.push(VERSION);
        out.push(KEY_ID);
        out.extend_from_slice(nonce.as_slice());
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    fn open_now(
        &self,
        company_id: Uuid,
        field: SecretField,
        sealed: &[u8],
    ) -> Result<Vec<u8>, UseCaseError> {
        let (header, rest) = sealed
            .split_at_checked(HEADER_LENGTH)
            .ok_or_else(|| failure("unknown sealed certificate format"))?;
        if header[0] != VERSION || rest.len() < NONCE_LENGTH {
            return Err(failure("unknown sealed certificate format"));
        }
        if header[1] != KEY_ID {
            return Err(failure("the certificate was sealed with another key"));
        }
        let (nonce, body) = rest.split_at(NONCE_LENGTH);
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce)
            .map_err(|_| failure("unknown sealed certificate format"))?;
        let aad = associated_data(header[1], company_id, field);
        self.cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: body,
                    aad: &aad,
                },
            )
            .map_err(|_| failure("the certificate does not open with CERTIFICATE_KEY"))
    }
}

#[async_trait]
impl CertificateCipher for AesCertificateCipher {
    async fn seal(
        &self,
        company_id: Uuid,
        field: SecretField,
        plain: Vec<u8>,
    ) -> Result<SealedSecret, UseCaseError> {
        let cipher = self.clone();
        let plain = Zeroizing::new(plain);
        tokio::task::spawn_blocking(move || {
            cipher
                .seal_now(company_id, field, &plain)
                .map(SealedSecret::new)
        })
        .await
        .map_err(|_| failure("the sealing task stopped"))?
    }

    async fn open(
        &self,
        company_id: Uuid,
        field: SecretField,
        sealed: &SealedSecret,
    ) -> Result<Vec<u8>, UseCaseError> {
        let cipher = self.clone();
        let sealed = sealed.as_bytes().to_vec();
        tokio::task::spawn_blocking(move || cipher.open_now(company_id, field, &sealed))
            .await
            .map_err(|_| failure("the opening task stopped"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PFX: SecretField = SecretField::Pfx;

    fn company() -> Uuid {
        Uuid::from_u128(0x0192_f1c2_7a3b_7c4d_8e5f_6071_8293_a4b5)
    }

    #[tokio::test]
    async fn seals_and_opens_back_with_a_fresh_nonce_each_time() {
        let cipher = AesCertificateCipher::new([7; 32]);

        let first = cipher
            .seal(company(), PFX, b"senha".to_vec())
            .await
            .unwrap();
        let second = cipher
            .seal(company(), PFX, b"senha".to_vec())
            .await
            .unwrap();

        assert_ne!(first, second);
        assert!(!first.as_bytes().windows(5).any(|window| window == b"senha"));
        assert_eq!(cipher.open(company(), PFX, &first).await.unwrap(), b"senha");
        assert_eq!(
            cipher.open(company(), PFX, &second).await.unwrap(),
            b"senha"
        );
    }

    #[tokio::test]
    async fn the_sealed_secret_starts_with_its_format_version_and_key_id() {
        let cipher = AesCertificateCipher::new([7; 32]);

        let sealed = cipher.seal(company(), PFX, b"pfx".to_vec()).await.unwrap();

        assert_eq!(sealed.as_bytes()[..HEADER_LENGTH], [VERSION, KEY_ID]);
        let mut other_key = sealed.as_bytes().to_vec();
        other_key[1] = KEY_ID + 1;
        let mut other_version = sealed.as_bytes().to_vec();
        other_version[0] = 1;
        for changed in [other_key, other_version] {
            assert!(
                cipher
                    .open(company(), PFX, &SealedSecret::new(changed))
                    .await
                    .is_err()
            );
        }
    }

    #[tokio::test]
    async fn a_secret_opens_only_for_the_company_and_the_field_it_was_sealed_for() {
        let cipher = AesCertificateCipher::new([7; 32]);

        let sealed = cipher.seal(company(), PFX, b"pfx".to_vec()).await.unwrap();

        assert_eq!(cipher.open(company(), PFX, &sealed).await.unwrap(), b"pfx");
        assert!(cipher.open(Uuid::now_v7(), PFX, &sealed).await.is_err());
        assert!(
            cipher
                .open(company(), SecretField::Password, &sealed)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn no_nonce_repeats_across_many_seals_of_the_same_secret() {
        let cipher = AesCertificateCipher::new([7; 32]);
        let mut nonces = std::collections::HashSet::new();

        for _ in 0..2_000 {
            let sealed = cipher
                .seal(company(), PFX, b"mesma senha".to_vec())
                .await
                .unwrap();
            let bytes = sealed.as_bytes();
            assert_eq!(bytes[0], VERSION);
            assert_eq!(
                bytes.len(),
                HEADER_LENGTH + NONCE_LENGTH + b"mesma senha".len() + 16
            );
            assert!(nonces.insert(bytes[HEADER_LENGTH..HEADER_LENGTH + NONCE_LENGTH].to_vec()));
        }
    }

    #[tokio::test]
    async fn a_secret_opens_back_empty_or_large_and_a_cut_secret_does_not_open() {
        let cipher = AesCertificateCipher::new([3; 32]);
        let large = vec![0xA5; 64 * 1024];

        for plain in [Vec::new(), large] {
            let sealed = cipher.seal(company(), PFX, plain.clone()).await.unwrap();
            assert_eq!(cipher.open(company(), PFX, &sealed).await.unwrap(), plain);
        }
        let sealed = cipher.seal(company(), PFX, b"pfx".to_vec()).await.unwrap();
        for cut in 0..sealed.as_bytes().len() {
            let truncated = SealedSecret::new(sealed.as_bytes()[..cut].to_vec());
            assert!(
                cipher.open(company(), PFX, &truncated).await.is_err(),
                "cut at {cut}"
            );
        }
    }

    #[tokio::test]
    async fn the_failure_texts_never_hold_the_secret_or_the_key() {
        let cipher = AesCertificateCipher::new([9; 32]);
        let sealed = cipher
            .seal(
                company(),
                SecretField::Password,
                b"senha-que-nao-pode-vazar".to_vec(),
            )
            .await
            .unwrap();
        let mut tampered = sealed.as_bytes().to_vec();
        tampered[20] ^= 0xFF;

        let error = cipher
            .open(
                company(),
                SecretField::Password,
                &SealedSecret::new(tampered),
            )
            .await
            .unwrap_err();

        let text = format!("{error} {error:?}");
        assert!(!text.contains("senha-que-nao-pode-vazar"));
        assert!(!text.contains("[9, 9"));
    }

    #[tokio::test]
    async fn another_key_or_a_tampered_secret_does_not_open() {
        let cipher = AesCertificateCipher::new([7; 32]);
        let sealed = cipher.seal(company(), PFX, b"pfx".to_vec()).await.unwrap();
        let mut tampered = sealed.as_bytes().to_vec();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;

        assert!(
            AesCertificateCipher::new([8; 32])
                .open(company(), PFX, &sealed)
                .await
                .is_err()
        );
        for broken in [tampered, vec![9, 1, 2], Vec::new()] {
            assert!(
                cipher
                    .open(company(), PFX, &SealedSecret::new(broken))
                    .await
                    .is_err()
            );
        }
    }
}
