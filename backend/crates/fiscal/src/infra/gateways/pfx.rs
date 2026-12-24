use std::panic::catch_unwind;
use std::time::Duration;

use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use fiscal_crypto::certificate::load_certificate;
use pkcs12::kdf::{Pkcs12KeyType, derive_key_utf8};
use pkcs12::pfx::Pfx;
use pkcs12::safe_bag::SafeContents;
use tokio::sync::{AcquireError, Semaphore, SemaphorePermit, TryAcquireError};
use tokio::task::JoinError;
use x509_cert::der::Decode;
use zeroize::Zeroizing;

pub const MAX_ITERATIONS: u64 = 1_000_000;
pub const MAX_TOTAL_ITERATIONS: u64 = 3 * MAX_ITERATIONS;
pub const MAX_OPENINGS: usize = 2;
pub const MAX_UPLOADS: usize = 1;

pub static OPENINGS: Semaphore = Semaphore::const_new(MAX_OPENINGS);
pub static UPLOADS: Semaphore = Semaphore::const_new(MAX_UPLOADS);

const ID_DATA: &str = "1.2.840.113549.1.7.1";
const ID_ENCRYPTED_DATA: &str = "1.2.840.113549.1.7.6";
const PBE_SHA1_RC2_40: &str = "1.2.840.113549.1.12.1.6";
const PBE_SHA1_3DES: &str = "1.2.840.113549.1.12.1.3";
const PBES2: &str = "1.2.840.113549.1.5.13";
const SHROUDED_KEY_BAG: &str = "1.2.840.113549.1.12.10.1.2";
const CERTIFICATE_BAG: &str = "1.2.840.113549.1.12.10.1.3";
const X509_CERTIFICATE_BAG: &str = "1.2.840.113549.1.9.22.1";
const MAC_SHA1: &str = "1.3.14.3.2.26";
const MAC_SHA256: &str = "2.16.840.1.101.3.4.2.1";

const INTEGER: u8 = 0x02;
const OCTET_STRING: u8 = 0x04;
const OBJECT_IDENTIFIER: u8 = 0x06;
const SEQUENCE: u8 = 0x30;
const IMPLICIT_0: u8 = 0x80;
const EXPLICIT_0: u8 = 0xA0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    TooCostly,
    Unreadable,
}

pub struct OpenedCertificate {
    pub private_key: Zeroizing<String>,
    pub certificate: String,
}

pub fn open(pfx: &[u8], password: &str) -> Result<OpenedCertificate, Refusal> {
    bounded(pfx, password)?;
    let data = catch_unwind(|| load_certificate(pfx, password))
        .map_err(|_| {
            tracing::warn!("fiscal-crypto panicked while opening a certificate");
            Refusal::Unreadable
        })?
        .map_err(|_| Refusal::Unreadable)?;
    drop(Zeroizing::new(data.pfx_buffer));
    drop(Zeroizing::new(data.passphrase));
    Ok(OpenedCertificate {
        private_key: Zeroizing::new(data.private_key),
        certificate: data.certificate,
    })
}

pub struct Turn(SemaphorePermit<'static>);

pub async fn turn(openings: &'static Semaphore) -> Result<Turn, AcquireError> {
    openings.acquire().await.map(Turn)
}

pub fn free_turn(openings: &'static Semaphore) -> Result<Turn, TryAcquireError> {
    openings.try_acquire().map(Turn)
}

impl Turn {
    pub async fn run<T, F>(self, work: F) -> Result<T, JoinError>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let permit = self.0;
        let span = tracing::Span::current();
        tokio::task::spawn_blocking(move || {
            let _turn = permit;
            span.in_scope(work)
        })
        .await
    }
}

#[derive(Debug)]
pub enum Interrupted {
    Busy,
    Stopped(Box<dyn std::error::Error + Send + Sync>),
}

pub async fn off_runtime<T, F>(
    openings: &'static Semaphore,
    wait: Duration,
    work: F,
) -> Result<T, Interrupted>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let turn = tokio::time::timeout(wait, turn(openings))
        .await
        .map_err(|_| Interrupted::Busy)?
        .map_err(|error| Interrupted::Stopped(Box::new(error)))?;
    turn.run(work)
        .await
        .map_err(|error| Interrupted::Stopped(Box::new(error)))
}

struct Budget(u64);

impl Budget {
    fn spend(&mut self, iterations: u64) -> Result<(), Refusal> {
        self.0 = self.0.saturating_add(iterations);
        if iterations > MAX_ITERATIONS || self.0 > MAX_TOTAL_ITERATIONS {
            return Err(Refusal::TooCostly);
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum LegacyCipher {
    Rc2,
    TripleDes,
}

#[derive(Clone, Copy)]
enum Scheme<'a> {
    Pbes1 {
        cipher: LegacyCipher,
        salt: &'a [u8],
        iterations: u64,
    },
    Pbes2 {
        salt: &'a [u8],
        iterations: u64,
        sha256: bool,
        aes256: bool,
        iv: &'a [u8],
    },
}

impl Scheme<'_> {
    fn iterations(&self) -> u64 {
        match self {
            Scheme::Pbes1 { iterations, .. } | Scheme::Pbes2 { iterations, .. } => *iterations,
        }
    }
}

fn bounded(pfx: &[u8], password: &str) -> Result<(), Refusal> {
    let pfx = Pfx::from_der(pfx).map_err(|_| Refusal::Unreadable)?;
    let mut budget = Budget(0);
    if let Some(mac) = &pfx.mac_data {
        let digest_length = match mac.mac.algorithm.oid.to_string().as_str() {
            MAC_SHA1 => 20,
            MAC_SHA256 => 32,
            _ => return Err(Refusal::TooCostly),
        };
        if mac.mac.digest.as_bytes().len() != digest_length {
            return Err(Refusal::TooCostly);
        }
        budget.spend(u64::try_from(mac.iterations).unwrap_or(0))?;
    }
    let (mut sections, _) = expect(pfx.auth_safe.content.value(), SEQUENCE)?;
    let mut encrypted = Vec::new();
    while !sections.is_empty() {
        let (section, rest) = expect(sections, SEQUENCE)?;
        sections = rest;
        let (kind, after_kind) = oid(section)?;
        let (content, _) = expect(after_kind, EXPLICIT_0)?;
        match kind.as_str() {
            ID_DATA => bags(expect(content, OCTET_STRING)?.0, &mut budget)?,
            ID_ENCRYPTED_DATA => {
                let (scheme, ciphertext) = encrypted_data(expect(content, SEQUENCE)?.0)?;
                budget.spend(scheme.iterations())?;
                encrypted.push((scheme, ciphertext));
            }
            _ => {}
        }
    }
    for (scheme, ciphertext) in encrypted {
        bags(&decrypt(scheme, ciphertext, password)?, &mut budget)?;
    }
    Ok(())
}

fn encrypted_data(data: &[u8]) -> Result<(Scheme<'_>, &[u8]), Refusal> {
    let (_, after_version) = expect(data, INTEGER)?;
    let (info, _) = expect(after_version, SEQUENCE)?;
    let (_, after_type) = oid(info)?;
    let (algorithm, after_algorithm) = expect(after_type, SEQUENCE)?;
    let (ciphertext, _) = expect(after_algorithm, IMPLICIT_0)?;
    Ok((scheme(algorithm)?, ciphertext))
}

fn bags(contents: &[u8], budget: &mut Budget) -> Result<(), Refusal> {
    let bags = SafeContents::from_der(contents).map_err(|_| Refusal::Unreadable)?;
    for bag in &bags {
        match bag.bag_id.to_string().as_str() {
            SHROUDED_KEY_BAG => {
                let (wrapped, _) = expect(&bag.bag_value, EXPLICIT_0)?;
                let (info, _) = expect(wrapped, SEQUENCE)?;
                let (algorithm, after_algorithm) = expect(info, SEQUENCE)?;
                expect(after_algorithm, OCTET_STRING)?;
                budget.spend(scheme(algorithm)?.iterations())?;
            }
            CERTIFICATE_BAG | X509_CERTIFICATE_BAG => {
                let (wrapped, _) = expect(&bag.bag_value, EXPLICIT_0)?;
                let (inner, _) = expect(wrapped, SEQUENCE)?;
                let (_, after_type) = oid(inner)?;
                let (value, _) = expect(after_type, EXPLICIT_0)?;
                expect(value, OCTET_STRING)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn scheme(algorithm: &[u8]) -> Result<Scheme<'_>, Refusal> {
    let (id, params) = oid(algorithm)?;
    match id.as_str() {
        PBE_SHA1_RC2_40 => pbes1(LegacyCipher::Rc2, params),
        PBE_SHA1_3DES => pbes1(LegacyCipher::TripleDes, params),
        PBES2 => pbes2(params),
        _ => Err(Refusal::Unreadable),
    }
}

fn pbes1(cipher: LegacyCipher, params: &[u8]) -> Result<Scheme<'_>, Refusal> {
    let (inner, _) = expect(params, SEQUENCE)?;
    let (salt, rest) = expect(inner, OCTET_STRING)?;
    let iterations = if rest.is_empty() {
        1
    } else {
        count(expect(rest, INTEGER)?.0)?
    };
    Ok(Scheme::Pbes1 {
        cipher,
        salt,
        iterations,
    })
}

fn pbes2(params: &[u8]) -> Result<Scheme<'_>, Refusal> {
    let (inner, _) = expect(params, SEQUENCE)?;
    let (kdf, encryption) = expect(inner, SEQUENCE)?;
    let (_, kdf_params) = oid(kdf)?;
    let (kdf_inner, _) = expect(kdf_params, SEQUENCE)?;
    let (salt, rest) = expect(kdf_inner, OCTET_STRING)?;
    let (iterations, mut rest) = expect(rest, INTEGER)?;
    let iterations = count(iterations)?;
    if rest.first() == Some(&INTEGER)
        && let Ok((_, after_length)) = expect(rest, INTEGER)
    {
        rest = after_length;
    }
    let sha256 = rest.first() == Some(&SEQUENCE)
        && expect(rest, SEQUENCE)
            .and_then(|(prf, _)| oid(prf))
            .is_ok_and(|(prf, _)| prf.contains(".2.9"));
    let (encryption, _) = expect(encryption, SEQUENCE)?;
    let (cipher, after_cipher) = oid(encryption)?;
    let (iv, _) = expect(after_cipher, OCTET_STRING)?;
    Ok(Scheme::Pbes2 {
        salt,
        iterations,
        sha256,
        aes256: cipher.contains(".42"),
        iv,
    })
}

fn decrypt(
    scheme: Scheme<'_>,
    ciphertext: &[u8],
    password: &str,
) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    let mut buffer = Zeroizing::new(ciphertext.to_vec());
    let length = match scheme {
        Scheme::Pbes1 {
            cipher,
            salt,
            iterations,
        } => {
            let rounds = i32::try_from(iterations).map_err(|_| Refusal::TooCostly)?;
            let key_length = match cipher {
                LegacyCipher::Rc2 => 5,
                LegacyCipher::TripleDes => 24,
            };
            let key = Zeroizing::new(
                derive_key_utf8::<sha1::Sha1>(
                    password,
                    salt,
                    Pkcs12KeyType::EncryptionKey,
                    rounds,
                    key_length,
                )
                .map_err(|_| Refusal::Unreadable)?,
            );
            let iv = derive_key_utf8::<sha1::Sha1>(password, salt, Pkcs12KeyType::Iv, rounds, 8)
                .map_err(|_| Refusal::Unreadable)?;
            match cipher {
                LegacyCipher::Rc2 => unpad(
                    cbc::Decryptor::<rc2::Rc2>::new_from_slices(&key, &iv),
                    &mut buffer,
                )?,
                LegacyCipher::TripleDes => unpad(
                    cbc::Decryptor::<des::TdesEde3>::new_from_slices(&key, &iv),
                    &mut buffer,
                )?,
            }
        }
        Scheme::Pbes2 {
            salt,
            iterations,
            sha256,
            aes256,
            iv,
        } => {
            let rounds = u32::try_from(iterations).map_err(|_| Refusal::TooCostly)?;
            let mut key = Zeroizing::new(vec![0; if aes256 { 32 } else { 16 }]);
            if sha256 {
                pbkdf2::pbkdf2_hmac::<sha2_v0_10::Sha256>(
                    password.as_bytes(),
                    salt,
                    rounds,
                    &mut key,
                );
            } else {
                pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), salt, rounds, &mut key);
            }
            if aes256 {
                unpad(
                    cbc::Decryptor::<aes::Aes256>::new_from_slices(&key, iv),
                    &mut buffer,
                )?
            } else {
                unpad(
                    cbc::Decryptor::<aes::Aes128>::new_from_slices(&key, iv),
                    &mut buffer,
                )?
            }
        }
    };
    buffer.truncate(length);
    Ok(buffer)
}

fn unpad<D: BlockModeDecrypt, E>(
    decryptor: Result<D, E>,
    buffer: &mut [u8],
) -> Result<usize, Refusal> {
    decryptor
        .map_err(|_| Refusal::Unreadable)?
        .decrypt_padded::<Pkcs7>(buffer)
        .map(<[u8]>::len)
        .map_err(|_| Refusal::Unreadable)
}

fn count(integer: &[u8]) -> Result<u64, Refusal> {
    if integer.iter().skip_while(|byte| **byte == 0).count() > 4 {
        return Err(Refusal::TooCostly);
    }
    Ok(integer
        .iter()
        .fold(0, |value, byte| (value << 8) | u64::from(*byte)))
}

fn oid(data: &[u8]) -> Result<(String, &[u8]), Refusal> {
    let (value, rest) = expect(data, OBJECT_IDENTIFIER)?;
    let (first, arcs) = value.split_first().ok_or(Refusal::Unreadable)?;
    let mut text = format!("{}.{}", first / 40, first % 40);
    let mut arc: u32 = 0;
    for (index, byte) in arcs.iter().enumerate() {
        arc = (arc << 7) | u32::from(byte & 0x7F);
        if byte & 0x80 == 0 || index + 1 == arcs.len() {
            text.push_str(&format!(".{arc}"));
            arc = 0;
        }
    }
    Ok((text, rest))
}

fn expect(data: &[u8], tag: u8) -> Result<(&[u8], &[u8]), Refusal> {
    let (&found, rest) = data.split_first().ok_or(Refusal::Unreadable)?;
    let (&first, rest) = rest.split_first().ok_or(Refusal::Unreadable)?;
    let (length, rest) = match first {
        0x00..=0x7F => (usize::from(first), rest),
        0x81..=0x84 => {
            let (length, rest) = rest
                .split_at_checked(usize::from(first & 0x7F))
                .ok_or(Refusal::Unreadable)?;
            (
                length
                    .iter()
                    .fold(0, |value, byte| (value << 8) | usize::from(*byte)),
                rest,
            )
        }
        _ => return Err(Refusal::Unreadable),
    };
    if found != tag {
        return Err(Refusal::Unreadable);
    }
    rest.split_at_checked(length).ok_or(Refusal::Unreadable)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use cbc::cipher::BlockModeEncrypt;
    use pbkdf2::hmac::{Hmac, Mac};
    use x509_cert::Certificate;
    use x509_cert::der::asn1::ObjectIdentifier;
    use x509_cert::der::{DecodePem, Encode};

    use super::*;
    use crate::infra::gateways::certificate_reader::tests::certificate;

    pub const PASSWORD: &str = "senha-do-teste";
    const SALT: &[u8] = b"sal-fixo";
    const IV: &[u8] = b"vetor-de-16-byte";
    const KEY: &[u8] = b"chave privada de teste";
    const DERIVED_UP_TO: u64 = 10_000;
    const CERT_BAG: &str = "1.2.840.113549.1.12.10.1.3";
    const X509_CERTIFICATE: &str = "1.2.840.113549.1.9.22.1";
    const PBKDF2: &str = "1.2.840.113549.1.5.12";
    const HMAC_SHA256: &str = "1.2.840.113549.2.9";
    const AES_128_CBC: &str = "2.16.840.1.101.3.4.1.2";
    const AES_256_CBC: &str = "2.16.840.1.101.3.4.1.42";
    const SHA1: &str = "1.3.14.3.2.26";

    fn der(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        if content.len() < 0x80 {
            out.push(content.len() as u8);
        } else {
            let length: Vec<u8> = content
                .len()
                .to_be_bytes()
                .into_iter()
                .skip_while(|byte| *byte == 0)
                .collect();
            out.push(0x80 | length.len() as u8);
            out.extend(length);
        }
        out.extend_from_slice(content);
        out
    }

    fn sequence(parts: &[&[u8]]) -> Vec<u8> {
        der(SEQUENCE, &parts.concat())
    }

    fn object(id: &str) -> Vec<u8> {
        der(
            OBJECT_IDENTIFIER,
            ObjectIdentifier::new(id).unwrap().as_bytes(),
        )
    }

    fn integer(value: u64) -> Vec<u8> {
        let mut bytes: Vec<u8> = value
            .to_be_bytes()
            .into_iter()
            .skip_while(|byte| *byte == 0)
            .collect();
        if bytes.first().is_none_or(|byte| byte & 0x80 != 0) {
            bytes.insert(0, 0);
        }
        der(INTEGER, &bytes)
    }

    fn seal<E: BlockModeEncrypt>(encryptor: E, plain: &[u8]) -> Vec<u8> {
        let mut buffer = plain.to_vec();
        buffer.resize(plain.len() + 16, 0);
        let length = encryptor
            .encrypt_padded::<Pkcs7>(&mut buffer, plain.len())
            .unwrap()
            .len();
        buffer.truncate(length);
        buffer
    }

    #[derive(Clone, Copy)]
    pub enum Protection {
        Rc2(u64),
        TripleDes(u64),
        Aes256Sha256(u64),
        Aes128Sha1(u64),
    }

    impl Protection {
        fn iterations(self) -> u64 {
            match self {
                Protection::Rc2(iterations)
                | Protection::TripleDes(iterations)
                | Protection::Aes256Sha256(iterations)
                | Protection::Aes128Sha1(iterations) => iterations,
            }
        }

        fn algorithm(self) -> Vec<u8> {
            let pbes1 = |id: &str| {
                sequence(&[
                    &object(id),
                    &sequence(&[&der(OCTET_STRING, SALT), &integer(self.iterations())]),
                ])
            };
            let pbes2 = |prf: Option<&str>, cipher: &str| {
                let prf = prf
                    .map(|prf| sequence(&[&object(prf), &der(0x05, &[])]))
                    .unwrap_or_default();
                sequence(&[
                    &object(PBES2),
                    &sequence(&[
                        &sequence(&[
                            &object(PBKDF2),
                            &sequence(&[
                                &der(OCTET_STRING, SALT),
                                &integer(self.iterations()),
                                &prf,
                            ]),
                        ]),
                        &sequence(&[&object(cipher), &der(OCTET_STRING, IV)]),
                    ]),
                ])
            };
            match self {
                Protection::Rc2(_) => pbes1(PBE_SHA1_RC2_40),
                Protection::TripleDes(_) => pbes1(PBE_SHA1_3DES),
                Protection::Aes256Sha256(_) => pbes2(Some(HMAC_SHA256), AES_256_CBC),
                Protection::Aes128Sha1(_) => pbes2(None, AES_128_CBC),
            }
        }

        fn encrypt(self, plain: &[u8]) -> Vec<u8> {
            if self.iterations() > DERIVED_UP_TO {
                return vec![0; 16];
            }
            let rounds = self.iterations() as u32;
            let legacy = |length: usize| {
                let key = derive_key_utf8::<sha1::Sha1>(
                    PASSWORD,
                    SALT,
                    Pkcs12KeyType::EncryptionKey,
                    rounds as i32,
                    length,
                )
                .unwrap();
                let iv = derive_key_utf8::<sha1::Sha1>(
                    PASSWORD,
                    SALT,
                    Pkcs12KeyType::Iv,
                    rounds as i32,
                    8,
                )
                .unwrap();
                (key, iv)
            };
            let modern = |sha256: bool, length: usize| {
                let mut key = vec![0; length];
                if sha256 {
                    pbkdf2::pbkdf2_hmac::<sha2_v0_10::Sha256>(
                        PASSWORD.as_bytes(),
                        SALT,
                        rounds,
                        &mut key,
                    );
                } else {
                    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(PASSWORD.as_bytes(), SALT, rounds, &mut key);
                }
                key
            };
            match self {
                Protection::Rc2(_) => {
                    let (key, iv) = legacy(5);
                    seal(
                        cbc::Encryptor::<rc2::Rc2>::new_from_slices(&key, &iv).unwrap(),
                        plain,
                    )
                }
                Protection::TripleDes(_) => {
                    let (key, iv) = legacy(24);
                    seal(
                        cbc::Encryptor::<des::TdesEde3>::new_from_slices(&key, &iv).unwrap(),
                        plain,
                    )
                }
                Protection::Aes256Sha256(_) => seal(
                    cbc::Encryptor::<aes::Aes256>::new_from_slices(&modern(true, 32), IV).unwrap(),
                    plain,
                ),
                Protection::Aes128Sha1(_) => seal(
                    cbc::Encryptor::<aes::Aes128>::new_from_slices(&modern(false, 16), IV).unwrap(),
                    plain,
                ),
            }
        }
    }

    pub fn key_bag(protection: Protection) -> Vec<u8> {
        key_bag_of(protection, KEY)
    }

    pub fn key_bag_of(protection: Protection, key: &[u8]) -> Vec<u8> {
        sequence(&[
            &object(SHROUDED_KEY_BAG),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &protection.algorithm(),
                    &der(OCTET_STRING, &protection.encrypt(key)),
                ]),
            ),
        ])
    }

    pub fn certificate_bag() -> Vec<u8> {
        let certificate = certificate(
            "CN=CEREALISTA BOA SAFRA LTDA:11222333000181",
            vec![],
            1_900_000_000,
        );
        certificate_bag_of(&certificate)
    }

    pub fn certificate_bag_of(certificate: &Certificate) -> Vec<u8> {
        sequence(&[
            &object(CERT_BAG),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &object(X509_CERTIFICATE),
                    &der(
                        EXPLICIT_0,
                        &der(OCTET_STRING, &certificate.to_der().unwrap()),
                    ),
                ]),
            ),
        ])
    }

    pub fn plain(bags: &[Vec<u8>]) -> Vec<u8> {
        let bags: Vec<&[u8]> = bags.iter().map(Vec::as_slice).collect();
        sequence(&[
            &object(ID_DATA),
            &der(EXPLICIT_0, &der(OCTET_STRING, &sequence(&bags))),
        ])
    }

    pub fn encrypted(protection: Protection, bags: &[Vec<u8>]) -> Vec<u8> {
        let bags: Vec<&[u8]> = bags.iter().map(Vec::as_slice).collect();
        sequence(&[
            &object(ID_ENCRYPTED_DATA),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &integer(0),
                    &sequence(&[
                        &object(ID_DATA),
                        &protection.algorithm(),
                        &der(IMPLICIT_0, &protection.encrypt(&sequence(&bags))),
                    ]),
                ]),
            ),
        ])
    }

    pub fn pfx(sections: &[Vec<u8>], mac_iterations: u64) -> Vec<u8> {
        let sections: Vec<&[u8]> = sections.iter().map(Vec::as_slice).collect();
        let auth_safe = sequence(&sections);
        let mac_key = if mac_iterations <= DERIVED_UP_TO {
            derive_key_utf8::<sha1::Sha1>(
                PASSWORD,
                SALT,
                Pkcs12KeyType::Mac,
                mac_iterations as i32,
                20,
            )
            .unwrap()
        } else {
            vec![0; 20]
        };
        let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&mac_key).unwrap();
        mac.update(&auth_safe);
        let digest = mac.finalize().into_bytes().to_vec();
        sequence(&[
            &integer(3),
            &sequence(&[
                &object(ID_DATA),
                &der(EXPLICIT_0, &der(OCTET_STRING, &auth_safe)),
            ]),
            &sequence(&[
                &sequence(&[
                    &sequence(&[&object(SHA1), &der(0x05, &[])]),
                    &der(OCTET_STRING, &digest),
                ]),
                &der(OCTET_STRING, SALT),
                &integer(mac_iterations),
            ]),
        ])
    }

    pub fn legacy_certificate() -> Vec<u8> {
        pfx(
            &[
                encrypted(Protection::Rc2(2_048), &[certificate_bag()]),
                plain(&[key_bag(Protection::TripleDes(2_048))]),
            ],
            2_048,
        )
    }

    pub fn costly_certificate() -> Vec<u8> {
        pfx(
            &[
                encrypted(Protection::Aes256Sha256(2_048), &[certificate_bag()]),
                plain(&[key_bag(Protection::Aes256Sha256(u64::from(u32::MAX)))]),
            ],
            2_048,
        )
    }

    fn refused_fast(pfx: &[u8]) -> Refusal {
        let started = Instant::now();
        let refusal = open(pfx, PASSWORD).err().unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        refusal
    }

    #[test]
    fn opens_a_legacy_certificate_within_the_limits() {
        let opened = open(&legacy_certificate(), PASSWORD).unwrap();

        assert!(Certificate::from_pem(opened.certificate.as_bytes()).is_ok());
        assert!(
            opened
                .private_key
                .starts_with("-----BEGIN PRIVATE KEY-----")
        );
    }

    #[test]
    fn opens_a_modern_certificate_within_the_limits() {
        let pfx = pfx(
            &[
                encrypted(Protection::Aes256Sha256(2_048), &[certificate_bag()]),
                plain(&[key_bag(Protection::Aes128Sha1(2_048))]),
            ],
            2_048,
        );

        let opened = open(&pfx, PASSWORD).unwrap();

        assert!(Certificate::from_pem(opened.certificate.as_bytes()).is_ok());
    }

    #[test]
    fn a_wrong_password_does_not_open() {
        assert_eq!(
            open(&legacy_certificate(), "outra-senha").err(),
            Some(Refusal::Unreadable)
        );
    }

    #[test]
    fn refuses_a_mac_over_the_limit_without_deriving() {
        let pfx = pfx(
            &[plain(&[
                certificate_bag(),
                key_bag(Protection::TripleDes(2_048)),
            ])],
            i32::MAX as u64,
        );

        assert_eq!(refused_fast(&pfx), Refusal::TooCostly);
    }

    #[test]
    fn refuses_a_key_over_the_limit_without_deriving() {
        assert_eq!(refused_fast(&costly_certificate()), Refusal::TooCostly);
    }

    #[test]
    fn refuses_an_encrypted_section_over_the_limit_without_deriving() {
        let pfx = pfx(
            &[
                encrypted(Protection::TripleDes(i32::MAX as u64), &[certificate_bag()]),
                plain(&[key_bag(Protection::TripleDes(2_048))]),
            ],
            2_048,
        );

        assert_eq!(refused_fast(&pfx), Refusal::TooCostly);
    }

    #[test]
    fn refuses_a_key_over_the_limit_hidden_in_an_encrypted_section() {
        let pfx = pfx(
            &[encrypted(
                Protection::Aes256Sha256(2_048),
                &[
                    certificate_bag(),
                    key_bag(Protection::Aes128Sha1(u64::from(u32::MAX))),
                ],
            )],
            2_048,
        );

        assert_eq!(refused_fast(&pfx), Refusal::TooCostly);
    }

    #[test]
    fn refuses_counts_that_add_up_past_the_total_limit() {
        let pfx = pfx(
            &[plain(&[
                certificate_bag(),
                key_bag(Protection::TripleDes(MAX_ITERATIONS)),
                key_bag(Protection::Aes256Sha256(MAX_ITERATIONS)),
                key_bag(Protection::Aes128Sha1(MAX_ITERATIONS)),
            ])],
            2,
        );

        assert_eq!(refused_fast(&pfx), Refusal::TooCostly);
        assert_eq!(MAX_ITERATIONS, 1_000_000);
        assert_eq!(MAX_TOTAL_ITERATIONS, 3_000_000);
    }

    #[test]
    fn refuses_an_iteration_count_wider_than_four_bytes() {
        assert_eq!(count(&[0, 0, 0, 0, 0, 0x08, 0x00]), Ok(2_048));
        assert_eq!(count(&[0x01, 0, 0, 0, 0]), Err(Refusal::TooCostly));
    }

    #[test]
    fn a_file_that_is_not_a_pfx_does_not_open() {
        assert_eq!(
            open(b"not a pfx", PASSWORD).err(),
            Some(Refusal::Unreadable)
        );
    }

    #[tokio::test]
    async fn never_more_than_two_openings_run_at_once() {
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let mut openings = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let (running, most) = (running.clone(), most.clone());
            openings.spawn(off_runtime(&OPENINGS, Duration::from_secs(30), move || {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(50));
                running.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        while let Some(opened) = openings.join_next().await {
            opened.unwrap().unwrap();
        }

        assert!(most.load(Ordering::SeqCst) <= MAX_OPENINGS);
        assert_eq!(MAX_OPENINGS, 2);
    }

    #[tokio::test]
    async fn an_opening_that_never_gets_its_turn_is_busy_and_never_runs() {
        static TAKEN: Semaphore = Semaphore::const_new(0);
        let ran = Arc::new(AtomicUsize::new(0));
        let running = ran.clone();

        let result = off_runtime(&TAKEN, Duration::from_millis(10), move || {
            running.fetch_add(1, Ordering::SeqCst);
        })
        .await;

        assert!(matches!(result, Err(Interrupted::Busy)));
        assert_eq!(ran.load(Ordering::SeqCst), 0);
    }

    fn sections() -> Vec<Vec<u8>> {
        vec![plain(&[
            certificate_bag(),
            key_bag(Protection::TripleDes(2)),
        ])]
    }

    #[test]
    fn a_mac_digest_must_have_the_length_of_its_algorithm() {
        for (algorithm, length) in [
            (SHA1, 32),
            (SHA1, 19),
            (SHA256_DIGEST, 20),
            (SHA256_DIGEST, 33),
        ] {
            let file = pfx_with_mac(&sections(), Some((algorithm, 2, &vec![0; length])));

            assert_eq!(
                bounded(&file, PASSWORD),
                Err(Refusal::TooCostly),
                "{algorithm} {length}"
            );
        }
        for (algorithm, length) in [(SHA1, 20), (SHA256_DIGEST, 32)] {
            let file = pfx_with_mac(&sections(), Some((algorithm, 2, &vec![0; length])));

            assert_eq!(bounded(&file, PASSWORD), Ok(()), "{algorithm} {length}");
        }
    }

    #[test]
    fn a_mac_of_another_algorithm_is_refused() {
        for (algorithm, length) in [("2.16.840.1.101.3.4.2.3", 64), ("1.2.840.113549.2.5", 16)] {
            let file = pfx_with_mac(&sections(), Some((algorithm, 2, &vec![0; length])));

            assert_eq!(
                bounded(&file, PASSWORD),
                Err(Refusal::TooCostly),
                "{algorithm}"
            );
        }
    }

    #[test]
    fn a_cert_bag_the_walk_cannot_follow_is_a_file_that_does_not_open() {
        let broken = sequence(&[
            &object(CERT_BAG),
            &der(EXPLICIT_0, &sequence(&[&object(X509_CERTIFICATE)])),
        ]);

        assert_eq!(
            walked(&[plain(&[broken, key_bag(Protection::TripleDes(2))])]),
            Err(Refusal::Unreadable)
        );
    }

    #[test]
    fn a_panic_inside_fiscal_crypto_is_a_file_that_does_not_open() {
        let key_length_overflowing_fiscal_crypto = [
            INTEGER, 0x88, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0,
        ];
        let algorithm = sequence(&[
            &object(PBES2),
            &sequence(&[
                &sequence(&[
                    &object(PBKDF2),
                    &sequence(&[
                        &der(OCTET_STRING, SALT),
                        &integer(2),
                        &key_length_overflowing_fiscal_crypto,
                    ]),
                ]),
                &sequence(&[&object(AES_256_CBC), &der(OCTET_STRING, IV)]),
            ]),
        ]);
        let file = pfx(&[plain(&[certificate_bag(), shrouded_bag(&algorithm)])], 2);

        assert_eq!(bounded(&file, PASSWORD), Ok(()));
        assert!(quiet(|| load_certificate(&file, PASSWORD)).is_err());
        assert_eq!(
            quiet(|| open(&file, PASSWORD).err()).ok().flatten(),
            Some(Refusal::Unreadable)
        );
    }

    const SHA256_DIGEST: &str = "2.16.840.1.101.3.4.2.1";
    const SAFE_CONTENTS_BAG: &str = "1.2.840.113549.1.12.10.1.6";
    const ENVELOPED_DATA: &str = "1.2.840.113549.1.7.3";
    const SIGNED_DATA: &str = "1.2.840.113549.1.7.2";
    const UNKNOWN_SCHEME: &str = "1.2.3.4.5";

    fn sample(base64: &str) -> Vec<u8> {
        let armored = format!("-----BEGIN SAMPLE-----\n{base64}-----END SAMPLE-----\n");
        x509_cert::der::pem::decode_vec(armored.as_bytes())
            .unwrap()
            .1
    }

    pub fn real_file_bytes() -> Vec<Vec<u8>> {
        real_files().into_iter().map(|(_, file)| file).collect()
    }

    fn real_files() -> [(&'static str, Vec<u8>); 4] {
        [
            ("openssl legacy", sample(OPENSSL_LEGACY)),
            ("aes-256 and sha-256", sample(AES_256_SHA_256)),
            ("3des and sha-1", sample(TRIPLE_DES_SHA_1)),
            ("one iteration", sample(ONE_ITERATION)),
        ]
    }

    fn pfx_with_mac(sections: &[Vec<u8>], mac: Option<(&str, u64, &[u8])>) -> Vec<u8> {
        let sections: Vec<&[u8]> = sections.iter().map(Vec::as_slice).collect();
        let auth_safe = sequence(&sections);
        let content = sequence(&[
            &object(ID_DATA),
            &der(EXPLICIT_0, &der(OCTET_STRING, &auth_safe)),
        ]);
        match mac {
            Some((algorithm, iterations, digest)) => sequence(&[
                &integer(3),
                &content,
                &sequence(&[
                    &sequence(&[
                        &sequence(&[&object(algorithm), &der(0x05, &[])]),
                        &der(OCTET_STRING, digest),
                    ]),
                    &der(OCTET_STRING, SALT),
                    &integer(iterations),
                ]),
            ]),
            None => sequence(&[&integer(3), &content]),
        }
    }

    fn pbes1_with_count(id: &str, count: &[u8]) -> Vec<u8> {
        sequence(&[
            &object(id),
            &sequence(&[&der(OCTET_STRING, SALT), &der(INTEGER, count)]),
        ])
    }

    fn pbes2_with_count(count: &[u8]) -> Vec<u8> {
        sequence(&[
            &object(PBES2),
            &sequence(&[
                &sequence(&[
                    &object(PBKDF2),
                    &sequence(&[&der(OCTET_STRING, SALT), &der(INTEGER, count)]),
                ]),
                &sequence(&[&object(AES_256_CBC), &der(OCTET_STRING, IV)]),
            ]),
        ])
    }

    fn shrouded_bag(algorithm: &[u8]) -> Vec<u8> {
        sequence(&[
            &object(SHROUDED_KEY_BAG),
            &der(
                EXPLICIT_0,
                &sequence(&[algorithm, &der(OCTET_STRING, &[0; 16])]),
            ),
        ])
    }

    fn encrypted_with(algorithm: &[u8]) -> Vec<u8> {
        sequence(&[
            &object(ID_ENCRYPTED_DATA),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &integer(0),
                    &sequence(&[&object(ID_DATA), algorithm, &der(IMPLICIT_0, &[0; 16])]),
                ]),
            ),
        ])
    }

    fn other_section(kind: &str, content: &[u8]) -> Vec<u8> {
        sequence(&[&object(kind), &der(EXPLICIT_0, content)])
    }

    fn walked(sections: &[Vec<u8>]) -> Result<(), Refusal> {
        bounded(&pfx_with_mac(sections, Some((SHA1, 2, &[0; 20]))), PASSWORD)
    }

    fn big_endian(value: u64, width: usize) -> Vec<u8> {
        value.to_be_bytes()[8 - width..].to_vec()
    }

    fn answered_in_time(file: Vec<u8>) -> Option<Result<(), Refusal>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(open(&file, PASSWORD).map(|_| ()));
        });
        receiver.recv_timeout(Duration::from_secs(2)).ok()
    }

    fn assert_opens_like_fiscal_crypto(file: &[u8]) {
        let ours = open(file, PASSWORD).unwrap();
        let theirs = load_certificate(file, PASSWORD).unwrap();

        assert_eq!(ours.certificate, theirs.certificate);
        assert_eq!(*ours.private_key, theirs.private_key);
        assert!(ours.private_key.starts_with("-----BEGIN PRIVATE KEY-----"));
        assert!(Certificate::from_pem(ours.certificate.as_bytes()).is_ok());
    }

    fn digest_bomb(algorithm: &str) -> Vec<u8> {
        pfx_with_mac(
            &[plain(&[
                certificate_bag(),
                key_bag(Protection::TripleDes(2)),
            ])],
            Some((algorithm, MAX_ITERATIONS, &[7; 60_000])),
        )
    }

    #[test]
    fn a_mac_with_a_long_digest_does_not_multiply_the_derivation_sha_1() {
        let file = digest_bomb(SHA1);

        assert!(file.len() < 64 * 1024);
        assert!(matches!(answered_in_time(file), Some(Err(_))));
    }

    #[test]
    fn a_mac_with_a_long_digest_does_not_multiply_the_derivation_sha_256() {
        let file = digest_bomb(SHA256_DIGEST);

        assert!(file.len() < 64 * 1024);
        assert!(matches!(answered_in_time(file), Some(Err(_))));
    }

    #[test]
    fn opens_a_file_exported_by_openssl_with_rc2_and_3des() {
        assert_opens_like_fiscal_crypto(&sample(OPENSSL_LEGACY));
    }

    #[test]
    fn opens_a_file_protected_with_aes_256_and_sha_256() {
        assert_opens_like_fiscal_crypto(&sample(AES_256_SHA_256));
    }

    #[test]
    fn opens_a_windows_style_file_with_3des_in_both_places() {
        assert_opens_like_fiscal_crypto(&sample(TRIPLE_DES_SHA_1));
    }

    #[test]
    fn opens_a_file_whose_mac_leaves_out_the_iteration_count() {
        assert_opens_like_fiscal_crypto(&sample(ONE_ITERATION));
    }

    #[test]
    fn opens_a_file_whose_key_is_inside_the_encrypted_section() {
        let file = pfx(
            &[encrypted(
                Protection::Aes256Sha256(2),
                &[certificate_bag(), key_bag(Protection::TripleDes(2))],
            )],
            2,
        );

        assert_opens_like_fiscal_crypto(&file);
    }

    #[test]
    fn opens_a_pbes2_file_whose_kdf_declares_its_key_length() {
        let algorithm = sequence(&[
            &object(PBES2),
            &sequence(&[
                &sequence(&[
                    &object(PBKDF2),
                    &sequence(&[
                        &der(OCTET_STRING, SALT),
                        &integer(2),
                        &integer(32),
                        &sequence(&[&object(HMAC_SHA256), &der(0x05, &[])]),
                    ]),
                ]),
                &sequence(&[&object(AES_256_CBC), &der(OCTET_STRING, IV)]),
            ]),
        ]);
        let certificates = sequence(&[&certificate_bag()]);
        let section = sequence(&[
            &object(ID_ENCRYPTED_DATA),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &integer(0),
                    &sequence(&[
                        &object(ID_DATA),
                        &algorithm,
                        &der(
                            IMPLICIT_0,
                            &Protection::Aes256Sha256(2).encrypt(&certificates),
                        ),
                    ]),
                ]),
            ),
        ]);
        let file = pfx(&[section, plain(&[key_bag(Protection::TripleDes(2))])], 2);

        assert_opens_like_fiscal_crypto(&file);
    }

    #[test]
    fn opens_a_file_without_a_mac() {
        let file = pfx_with_mac(
            &[plain(&[
                certificate_bag(),
                key_bag(Protection::TripleDes(2)),
            ])],
            None,
        );

        assert_opens_like_fiscal_crypto(&file);
    }

    #[test]
    fn opens_a_pbes1_key_whose_parameters_leave_out_the_count() {
        let bag = sequence(&[
            &object(SHROUDED_KEY_BAG),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &sequence(&[
                        &object(PBE_SHA1_3DES),
                        &sequence(&[&der(OCTET_STRING, SALT)]),
                    ]),
                    &der(OCTET_STRING, &Protection::TripleDes(1).encrypt(KEY)),
                ]),
            ),
        ]);
        let file = pfx(
            &[
                encrypted(Protection::Rc2(1), &[certificate_bag()]),
                plain(&[bag]),
            ],
            1,
        );

        assert_opens_like_fiscal_crypto(&file);
    }

    #[test]
    fn the_real_files_pass_the_iteration_check() {
        for (name, file) in real_files() {
            assert_eq!(bounded(&file, PASSWORD), Ok(()), "{name}");
        }
    }

    #[test]
    fn the_real_files_do_not_open_with_another_password() {
        for (name, file) in real_files() {
            for password in ["errada", "SENHA-DO-TESTE", ""] {
                assert_eq!(
                    open(&file, password).err(),
                    Some(Refusal::Unreadable),
                    "{name} with {password:?}"
                );
            }
        }
    }

    #[test]
    fn the_opened_private_key_is_kept_wiped_on_drop() {
        let opened = open(&sample(OPENSSL_LEGACY), PASSWORD).unwrap();

        let _: &Zeroizing<String> = &opened.private_key;
    }

    #[test]
    fn a_count_of_exactly_the_limit_is_charged_and_one_more_is_refused() {
        assert_eq!(Budget(0).spend(MAX_ITERATIONS), Ok(()));
        assert_eq!(Budget(0).spend(MAX_ITERATIONS + 1), Err(Refusal::TooCostly));
    }

    #[test]
    fn counts_adding_up_to_exactly_the_total_are_charged_and_one_more_is_refused() {
        let mut budget = Budget(0);

        for _ in 0..3 {
            assert_eq!(budget.spend(MAX_ITERATIONS), Ok(()));
        }

        assert_eq!(budget.spend(1), Err(Refusal::TooCostly));
    }

    #[test]
    fn a_sum_past_the_range_of_the_counter_is_refused_and_not_wrapped() {
        let mut budget = Budget(u64::MAX - 1);

        assert_eq!(budget.spend(MAX_ITERATIONS), Err(Refusal::TooCostly));
    }

    #[test]
    fn a_count_is_read_by_its_value_whatever_its_leading_zeros() {
        let padded: Vec<u8> = [&[0u8; 20][..], &[0x08, 0x00]].concat();

        assert_eq!(count(&[]), Ok(0));
        assert_eq!(count(&[0x00]), Ok(0));
        assert_eq!(count(&[0x0F, 0x42, 0x40]), Ok(1_000_000));
        assert_eq!(count(&padded), Ok(2_048));
        assert_eq!(count(&[0xFF, 0xFF, 0xFF, 0xFF]), Ok(4_294_967_295));
        assert_eq!(count(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF]), Ok(4_294_967_295));
    }

    #[test]
    fn a_count_with_more_than_four_significant_bytes_is_refused_however_it_is_padded() {
        assert_eq!(count(&[0x01, 0, 0, 0, 0]), Err(Refusal::TooCostly));
        assert_eq!(count(&[0, 0, 0x01, 0, 0, 0, 0]), Err(Refusal::TooCostly));
        assert_eq!(count(&[0xFF; 9]), Err(Refusal::TooCostly));
        assert_eq!(
            count(&[0x80, 0, 0, 0, 0, 0, 0, 0, 0]),
            Err(Refusal::TooCostly)
        );
    }

    #[test]
    fn a_key_count_padded_with_zeros_is_charged_by_its_value() {
        let within = big_endian(2_048, 6);
        let at_the_limit = big_endian(MAX_ITERATIONS, 7);
        let over = big_endian(MAX_ITERATIONS + 1, 7);

        for scheme in 0..3 {
            let algorithm = |count: &[u8]| match scheme {
                0 => pbes1_with_count(PBE_SHA1_3DES, count),
                1 => pbes1_with_count(PBE_SHA1_RC2_40, count),
                _ => pbes2_with_count(count),
            };

            assert_eq!(
                walked(&[plain(&[shrouded_bag(&algorithm(&within))])]),
                Ok(())
            );
            assert_eq!(
                walked(&[plain(&[shrouded_bag(&algorithm(&at_the_limit))])]),
                Ok(())
            );
            assert_eq!(
                walked(&[plain(&[shrouded_bag(&algorithm(&over))])]),
                Err(Refusal::TooCostly)
            );
        }
    }

    #[test]
    fn a_key_count_wider_than_four_bytes_is_refused_in_each_scheme() {
        for wide in [&[1u8, 0, 0, 0, 0][..], &[0, 1, 0, 0, 0, 0], &[0xFF; 8]] {
            for algorithm in [
                pbes1_with_count(PBE_SHA1_3DES, wide),
                pbes1_with_count(PBE_SHA1_RC2_40, wide),
                pbes2_with_count(wide),
            ] {
                assert_eq!(
                    walked(&[plain(&[shrouded_bag(&algorithm)])]),
                    Err(Refusal::TooCostly)
                );
            }
        }
    }

    #[test]
    fn a_count_with_the_high_bit_set_is_never_taken_as_negative() {
        for count in [
            [0xFF, 0xFF, 0xFF, 0xFF],
            [0x80, 0, 0, 0],
            [0xFF, 0xFF, 0xFF, 0xFE],
        ] {
            assert_eq!(
                walked(&[plain(&[shrouded_bag(&pbes1_with_count(
                    PBE_SHA1_3DES,
                    &count
                ))])]),
                Err(Refusal::TooCostly)
            );
            assert_eq!(
                walked(&[encrypted_with(&pbes2_with_count(&count))]),
                Err(Refusal::TooCostly)
            );
        }
    }

    #[test]
    fn an_encrypted_section_count_wider_than_four_bytes_is_refused_without_deriving() {
        let section = encrypted_with(&pbes1_with_count(PBE_SHA1_RC2_40, &[1, 0, 0, 0, 0]));
        let file = pfx(&[section], 2);

        assert_eq!(refused_fast(&file), Refusal::TooCostly);
    }

    #[test]
    fn encrypted_sections_are_added_up_before_any_of_them_is_decrypted() {
        let section = encrypted_with(&pbes1_with_count(PBE_SHA1_3DES, &big_endian(800_000, 4)));
        let file = pfx(
            &[section.clone(), section.clone(), section.clone(), section],
            2,
        );

        assert_eq!(refused_fast(&file), Refusal::TooCostly);
    }

    #[test]
    fn a_second_key_bag_in_a_section_is_charged_even_though_fiscal_crypto_skips_it() {
        let costly = shrouded_bag(&pbes1_with_count(
            PBE_SHA1_3DES,
            &big_endian(MAX_ITERATIONS + 1, 4),
        ));

        assert_eq!(
            walked(&[plain(&[key_bag(Protection::TripleDes(2)), costly])]),
            Err(Refusal::TooCostly)
        );
    }

    #[test]
    fn key_bags_in_many_sections_are_added_up_to_exactly_the_total() {
        let section = |count: u64| {
            plain(&[shrouded_bag(&pbes1_with_count(
                PBE_SHA1_3DES,
                &big_endian(count, 4),
            ))])
        };
        let up_to_the_total = [
            section(MAX_ITERATIONS),
            section(MAX_ITERATIONS),
            section(MAX_ITERATIONS - 2),
        ];
        let one_more = [up_to_the_total.to_vec(), vec![section(1)]].concat();

        assert_eq!(walked(&up_to_the_total), Ok(()));
        assert_eq!(walked(&one_more), Err(Refusal::TooCostly));
    }

    #[test]
    fn a_key_bag_nested_in_a_safe_contents_bag_is_not_followed_as_fiscal_crypto_does_not() {
        let costly = shrouded_bag(&pbes1_with_count(
            PBE_SHA1_3DES,
            &big_endian(u64::from(u32::MAX), 4),
        ));
        let nested = sequence(&[
            &object(SAFE_CONTENTS_BAG),
            &der(EXPLICIT_0, &sequence(&[&costly])),
        ]);
        let file = pfx(
            &[plain(&[
                certificate_bag(),
                key_bag(Protection::TripleDes(2)),
                nested,
            ])],
            2,
        );

        assert_opens_like_fiscal_crypto(&file);
    }

    #[test]
    fn sections_of_other_types_are_skipped_as_fiscal_crypto_skips_them() {
        let costly_looking = sequence(&[&encrypted_with(&pbes1_with_count(
            PBE_SHA1_3DES,
            &big_endian(u64::from(u32::MAX), 4),
        ))]);
        let file = pfx(
            &[
                other_section(ENVELOPED_DATA, &costly_looking),
                plain(&[certificate_bag(), key_bag(Protection::TripleDes(2))]),
                other_section(SIGNED_DATA, &[0xFF; 40]),
                other_section(UNKNOWN_SCHEME, &[]),
            ],
            2,
        );

        assert_opens_like_fiscal_crypto(&file);
    }

    #[test]
    fn an_unknown_scheme_is_a_file_that_does_not_open() {
        let file = pfx(
            &[encrypted_with(&pbes1_with_count(UNKNOWN_SCHEME, &[2]))],
            2,
        );
        let bag = pfx(
            &[plain(&[shrouded_bag(&pbes1_with_count(
                UNKNOWN_SCHEME,
                &[2],
            ))])],
            2,
        );

        for file in [file, bag] {
            assert_eq!(open(&file, PASSWORD).err(), Some(Refusal::Unreadable));
            assert!(load_certificate(&file, PASSWORD).is_err());
        }
    }

    #[test]
    fn an_indefinite_length_inside_a_section_is_a_file_that_does_not_open() {
        let section = sequence(&[
            &object(ID_DATA),
            &der(
                EXPLICIT_0,
                &[OCTET_STRING, 0x80, SEQUENCE, 0x00, 0x00, 0x00],
            ),
        ]);
        let file = pfx(&[section], 2);

        assert_eq!(open(&file, PASSWORD).err(), Some(Refusal::Unreadable));
        assert!(load_certificate(&file, PASSWORD).is_err());
    }

    #[test]
    fn a_length_that_claims_gigabytes_is_refused_without_allocating() {
        let section = sequence(&[
            &object(ID_DATA),
            &der(EXPLICIT_0, &[OCTET_STRING, 0x84, 0xFF, 0xFF, 0xFF, 0xFF]),
        ]);
        let outer = [SEQUENCE, 0x84, 0xFF, 0xFF, 0xFF, 0xFF, INTEGER, 0x01, 0x03];

        assert_eq!(
            open(&pfx(&[section], 2), PASSWORD).err(),
            Some(Refusal::Unreadable)
        );
        assert_eq!(open(&outer, PASSWORD).err(), Some(Refusal::Unreadable));
    }

    #[test]
    fn a_cert_bag_with_a_nine_byte_length_is_refused_and_does_not_panic_the_opening() {
        let hostile = sequence(&[
            &object(CERT_BAG),
            &der(
                EXPLICIT_0,
                &[
                    SEQUENCE, 0x88, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0,
                ],
            ),
        ]);
        let file = pfx(&[plain(&[hostile, key_bag(Protection::TripleDes(2))])], 2);

        let answer = quiet(|| open(&file, PASSWORD).err());

        assert_eq!(answer.ok().flatten(), Some(Refusal::Unreadable));
    }

    pub fn panicking_certificate() -> Vec<u8> {
        let overflowing_key_length = [
            INTEGER, 0x88, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0,
        ];
        let algorithm = sequence(&[
            &object(PBES2),
            &sequence(&[
                &sequence(&[
                    &object(PBKDF2),
                    &sequence(&[
                        &der(OCTET_STRING, SALT),
                        &integer(2),
                        &overflowing_key_length,
                    ]),
                ]),
                &sequence(&[&object(AES_256_CBC), &der(OCTET_STRING, IV)]),
            ]),
        ]);
        pfx(&[plain(&[certificate_bag(), shrouded_bag(&algorithm)])], 2)
    }

    fn with_key_length(key_length: u64, cipher: &str, protection: Protection) -> Vec<u8> {
        let prf = match protection {
            Protection::Aes256Sha256(_) => sequence(&[&object(HMAC_SHA256), &der(0x05, &[])]),
            _ => Vec::new(),
        };
        let algorithm = sequence(&[
            &object(PBES2),
            &sequence(&[
                &sequence(&[
                    &object(PBKDF2),
                    &sequence(&[
                        &der(OCTET_STRING, SALT),
                        &integer(2),
                        &integer(key_length),
                        &prf,
                    ]),
                ]),
                &sequence(&[&object(cipher), &der(OCTET_STRING, IV)]),
            ]),
        ]);
        let certificates = sequence(&[&certificate_bag()]);
        let section = sequence(&[
            &object(ID_ENCRYPTED_DATA),
            &der(
                EXPLICIT_0,
                &sequence(&[
                    &integer(0),
                    &sequence(&[
                        &object(ID_DATA),
                        &algorithm,
                        &der(IMPLICIT_0, &protection.encrypt(&certificates)),
                    ]),
                ]),
            ),
        ]);
        pfx(&[section, plain(&[key_bag(Protection::TripleDes(2))])], 2)
    }

    #[test]
    fn the_key_length_a_file_declares_is_ignored_whatever_its_size() {
        for key_length in [16, 32, 60_000, 1 << 31] {
            assert_opens_like_fiscal_crypto(&with_key_length(
                key_length,
                AES_128_CBC,
                Protection::Aes128Sha1(2),
            ));
            assert_opens_like_fiscal_crypto(&with_key_length(
                key_length,
                AES_256_CBC,
                Protection::Aes256Sha256(2),
            ));
        }
    }

    #[test]
    fn an_empty_or_zero_count_is_read_without_panicking_in_every_scheme() {
        let counts: [&[u8]; 4] = [&[], &[0], &[0, 0, 0, 0, 0], &[1]];

        for count in counts {
            for algorithm in [
                pbes1_with_count(PBE_SHA1_3DES, count),
                pbes1_with_count(PBE_SHA1_RC2_40, count),
                pbes2_with_count(count),
            ] {
                let answer = quiet(|| walked(&[encrypted_with(&algorithm)]));

                assert!(answer.is_ok(), "count {count:?} panicked");
                assert!(answer.unwrap().is_err(), "count {count:?} was accepted");
            }
        }
    }

    #[test]
    fn real_files_with_a_mac_fiscal_crypto_cannot_verify_are_refused_and_not_opened() {
        for (name, file) in [
            ("sha-512 mac", sample(SHA_512_MAC)),
            ("pbmac1", sample(PBMAC1_MAC)),
        ] {
            assert!(
                quiet(|| load_certificate(&file, PASSWORD))
                    .unwrap()
                    .is_err(),
                "{name}: fiscal-crypto opens it now, so the MAC rule must follow it"
            );
            assert_eq!(
                open(&file, PASSWORD).err(),
                Some(Refusal::TooCostly),
                "{name}"
            );
        }
    }

    #[test]
    fn a_mac_that_is_not_the_standard_one_is_refused_before_anything_is_derived() {
        for (algorithm, length) in [(SHA1, 0), (SHA256_DIGEST, 0), (SHA1, 60_000)] {
            let file = pfx_with_mac(
                &sections(),
                Some((algorithm, MAX_ITERATIONS, &vec![7; length])),
            );

            assert_eq!(
                refused_fast(&file),
                Refusal::TooCostly,
                "{algorithm} {length}"
            );
        }
    }

    #[test]
    fn bytes_after_the_pfx_are_a_file_that_does_not_open() {
        let mut file = legacy_certificate();
        file.push(0);

        assert_eq!(open(&file, PASSWORD).err(), Some(Refusal::Unreadable));
    }

    #[test]
    fn a_mac_count_that_does_not_fit_the_parser_is_refused_without_deriving() {
        for iterations in [u64::from(u32::MAX), 1 << 40] {
            let file = pfx_with_mac(
                &[plain(&[
                    certificate_bag(),
                    key_bag(Protection::TripleDes(2)),
                ])],
                Some((SHA1, iterations, &[0; 20])),
            );

            assert!(matches!(answered_in_time(file), Some(Err(_))));
        }
    }

    #[test]
    fn a_mac_count_over_the_limit_is_charged_before_the_keys() {
        let file = pfx_with_mac(
            &[plain(&[
                certificate_bag(),
                key_bag(Protection::TripleDes(2)),
            ])],
            Some((SHA1, MAX_ITERATIONS + 1, &[0; 20])),
        );

        assert_eq!(bounded(&file, PASSWORD), Err(Refusal::TooCostly));
    }

    #[test]
    fn a_negative_mac_count_costs_nothing() {
        let negative = |count: &[u8]| {
            let content = sequence(&[
                &object(ID_DATA),
                &der(
                    EXPLICIT_0,
                    &der(
                        OCTET_STRING,
                        &sequence(&[&plain(&[
                            certificate_bag(),
                            key_bag(Protection::TripleDes(2)),
                        ])]),
                    ),
                ),
            ]);
            sequence(&[
                &integer(3),
                &content,
                &sequence(&[
                    &sequence(&[
                        &sequence(&[&object(SHA1), &der(0x05, &[])]),
                        &der(OCTET_STRING, &[0; 20]),
                    ]),
                    &der(OCTET_STRING, SALT),
                    &der(INTEGER, count),
                ]),
            ])
        };

        assert_eq!(bounded(&negative(&[0xFF]), PASSWORD), Ok(()));
        assert_eq!(bounded(&negative(&[0x80, 0, 0, 0]), PASSWORD), Ok(()));
    }

    fn quiet<T>(work: impl FnOnce() -> T + std::panic::UnwindSafe) -> std::thread::Result<T> {
        std::panic::catch_unwind(work)
    }

    #[test]
    fn no_prefix_of_a_real_file_panics_or_takes_long() {
        for (name, file) in real_files() {
            let started = Instant::now();
            for length in 0..file.len() {
                let prefix = &file[..length];

                let answer = quiet(|| open(prefix, PASSWORD).err());

                assert!(answer.is_ok(), "{name} cut at {length} panicked");
                assert!(answer.unwrap().is_some(), "{name} cut at {length} opened");
            }
            assert!(started.elapsed() < Duration::from_secs(10), "{name}");
        }
    }

    #[test]
    fn no_single_byte_change_of_a_real_file_panics_or_takes_long() {
        let original = sample(ONE_ITERATION);
        let started = Instant::now();

        for position in 0..original.len() {
            for value in [0x00, 0x01, 0x30, 0x7F, 0x80, 0x81, 0x84, 0x88, 0xFF] {
                let mut changed = original.clone();
                changed[position] = value;

                let answer = quiet(|| open(&changed, PASSWORD).is_ok());

                assert!(
                    answer.is_ok(),
                    "byte {position} set to {value:#04x} panicked"
                );
            }
        }

        assert!(started.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn no_garbled_copy_of_a_cheap_file_panics_or_takes_long() {
        let cheap = [
            sample(ONE_ITERATION),
            pfx(
                &[
                    encrypted(Protection::Rc2(2), &[certificate_bag()]),
                    plain(&[key_bag(Protection::Aes256Sha256(2))]),
                ],
                2,
            ),
        ];
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let started = Instant::now();

        for round in 0..3_000 {
            let mut file = cheap[round % cheap.len()].clone();
            for _ in 0..=(next() % 5) {
                let position = (next() as usize) % file.len();
                match next() % 5 {
                    0 => file[position] = next() as u8,
                    1 => file.insert(position, next() as u8),
                    2 => {
                        file.remove(position);
                    }
                    3 => file.truncate(position.max(1)),
                    _ => {
                        let end = (position + (next() as usize) % 40).min(file.len());
                        let chunk = file[position..end].to_vec();
                        file.splice(position..position, chunk);
                    }
                }
                if file.is_empty() {
                    file.push(0x30);
                }
            }

            let answer = quiet(|| open(&file, PASSWORD).is_ok());

            assert!(answer.is_ok(), "round {round} panicked");
        }

        assert!(started.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn nothing_written_about_the_pfx_reaches_a_message() {
        let password = "segredo-que-nao-pode-vazar";
        let files = [
            costly_certificate(),
            legacy_certificate(),
            sample(OPENSSL_LEGACY),
            b"not a pfx".to_vec(),
        ];

        for file in files {
            let refusal = open(&file, password).err().unwrap();

            assert!(!format!("{refusal:?}").contains(password));
        }
    }

    const OPENSSL_LEGACY: &str = r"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
";

    const AES_256_SHA_256: &str = r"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
fqNJru06/gICB9A=
";

    const TRIPLE_DES_SHA_1: &str = r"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
";

    const ONE_ITERATION: &str = r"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
";

    const SHA_512_MAC: &str = r"MIIHRwIBAzCCBtUGCSqGSIb3DQEHAaCCBsYEggbCMIIGvjCCA3oGCSqGSIb3DQEH
BqCCA2swggNnAgEAMIIDYAYJKoZIhvcNAQcBMF8GCSqGSIb3DQEFDTBSMDEGCSqG
SIb3DQEFDDAkBBB8+fXI/+rezz4Wd3FekEG7AgIIADAMBggqhkiG9w0CCQUAMB0G
CWCGSAFlAwQBKgQQs4t5LvOPrYotQPlhluKDb4CCAvA1yc9zndgqJEUtP4HwVOia
bF83TH+qqgpc9jGhSWDo4Nk1RfiKmZ1TbdR1cl40vla+92J8g4TIXU0QErxA937J
dpctBtgxPO5wtJMw+IRDt+rS7IEjPF+pZ1FPgl9Ww2WyxyyO/2qCnJSoSefcoVmO
RIL2FAc7xIDJf/sZ2YAmVfLLTjG12nHx0toa2b2n0VBbZ+ll7zFZN4tytUUllT11
ecYPwWAS5uN+9kMxErd9cVNYCTw6KUPGUpqOPxh5JFxcC5AjJsTBDBILQg4smzln
PI7C/hTjkSEVkGHjV8NcwHl1XIlE+5dJGelNl5Zu72CByV5f9Pkr3MbYXLI4da82
OhRv6tbqavJ7LpltzuqvbzLzkG898m0zZ6KyuXJ3qtMY0G43V27pl/IzQEFzPYcY
mVqrUQkAg55FA10TzZh3lEgXx/Jr0UCTwZ92Cv7fY1cEy7cOF9liMwd77GgmnJZS
cOUYyxEQYOwk2IqbIfll5HsgnkTsksTt+YS/PGjFNtazQFROWKjYhu+chmdn7F8D
kQfeijQo4IyoOlRYB1NeUD1VvzI755zy+4cah6rugefQOJmF24EEWwJRDvk9INef
oib0tIYOcqwGlPAU5Pvn+sDkzrGrYUkw7xf2QkV4b52mi2Ts+Sg4QiKrzVStIj6/
MqEopYOr3weHi6MbryARkUtOghgSP+/tq1uMCVR3zq5u8l/+yugHAjiNJftbQZ3Z
D497EHkebRFPHoCuQAgwCcNPk48Gosvnfie+ic+V3FqRADYSN+CN9D+sgLAteRcl
Ai5r6Ir9bkJGYX+w+DM35ljYX26XseHnIJ6s7xlYXg/a+w1dzbit1i8Iyq6h3X1R
oTBF053EvbccpXJEjRSwUu7xYT+GRDIAMAEJsDJ9xbHXqf+Y8Ct2RuACZBaon/oZ
3mphhEAd0DQhqeV1NMbjk4+9f8W3cV9MKjgp/CL70QofnrkdJa106vya4q4uK3Nq
P+hhqZScr2d3DZx5ML9jWjCCAzwGCSqGSIb3DQEHAaCCAy0EggMpMIIDJTCCAyEG
CyqGSIb3DQEMCgECoIIC6TCCAuUwXwYJKoZIhvcNAQUNMFIwMQYJKoZIhvcNAQUM
MCQEEPJ7KacxiSuC/3P4skCcvBICAggAMAwGCCqGSIb3DQIJBQAwHQYJYIZIAWUD
BAEqBBC8nuZQsR4pavmoxVSmY7e/BIICgBRcPXHUqH9TPkmqyUZg5RGAOB8szVsu
x2VK8Zb0hSQOoP0ccK6JeG7iQTypx68bgpife1la+cVkribSi0AR1yjogp6WIzou
+mJXMJX6LBPfAi+z5gL7rVTyyQPORuPUcQYpjFKbYNSRfzSfzMh10YuCnzJhQqvD
JMWNm8vyFzJO4kBDml0DqFCzX2Od+n7UO12RZxYqw6CK7NYQ7xuoogDXzOwoKC6s
ItrItmmNG/g+FUVf3m61Ss1GOKamdHhuzyldCXWSKmTIefp+7pykyRVWlbQfbjc/
TmyXMaSAAzcnxaZLmnqZSUqIBoXxWJUjns1WNvWl5CtuBaW5G2Ico9Yj9BkjM2Hz
89Zg4USv6/Q5kin5OUPlkqzFVd2Cewg9BQmIfYpij1XTsd+j5JrxxmOd6gj/xHFN
5gIF6U1TFjSxaTM6vTyYESFfBRGH8mMamnmX4Wn8DXlbWysfXs63dlzg2tphPwLu
BIkd8LkockVNiPMg6yexpsqNRC2TfBeWz7vdPlPGfIgDrXHLaNMIiDOnF1qVa2Vc
vxIN5mpG+UVHHuivTKUWdcwnunRhnX79QtfHqDtl95xZ3YXtKjiF+G64Pffc8yPo
WuFtKpEDmu7KssdjykaLEul/TYlvk0+PEmAMeUsftHmkgN/HPrLdwVckgKW0xym1
1OqCdi66SV2T2a+mdGo7aJvkexF6uJysFiApfhYZUPsdE2ZqAVTl2yqUgr+C+98q
qFyP8j62cNtpam73s1oHzUwCqR8mz4iHkwdE2E8+NekGiyyvsBt4m6PkkvFu+0Md
9QC++Ty2jrZ0+q0F2JS8PzKWfus4LX+gfV19JSNXlcit4fByfSWzXaQxJTAjBgkq
hkiG9w0BCRUxFgQU4rhB4srbYThg1UTv0S/LIffGkT8waTBRMA0GCWCGSAFlAwQC
AwUABEAf6+gh7IlfOZw6Z0gaGZtIpYv7vpJaDBi0Xdx9xob+1ZGFriKMMBDPLKKA
I+fMIhToA1Lkiio6RNE45yPwUStUBBAuhvZX8LUDi3KSY0R4UrMcAgIIAA==
";

    const PBMAC1_MAC: &str = r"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
";
}
