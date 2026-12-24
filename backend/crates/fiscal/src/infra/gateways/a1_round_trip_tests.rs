//! An A1 certificate generated at run time (no private key is stored in the repository), read,
//! used to sign a note and a cancellation event, and each signature verified.

use std::str::FromStr;
use std::sync::OnceLock;
use std::time::Duration;

use fiscal_core::types::SefazEnvironment;
use fiscal_crypto::certificate::sign_event_xml;
use fiscal_sefaz::request_builders::build_cancela_request;
use getrandom::SysRng;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use rsa::{PrivateKey, PublicKey};
use sha2_v0_10::Digest as _;
use shared_kernel::nfe::{
    ChainTrust, SignatureProblem, SignatureVerdict, TrustAnchors, read_verified,
};
use shared_kernel::{DomainError, UseCaseError};
use x509_cert::Certificate;
use x509_cert::certificate::{TbsCertificate, Version};
use x509_cert::der::asn1::{Any, BitString, ObjectIdentifier, OctetString, UtcTime};
use x509_cert::der::{Decode, Encode, Tag};
use x509_cert::ext::Extension;
use x509_cert::ext::pkix::name::{GeneralName, OtherName};
use x509_cert::ext::pkix::{BasicConstraints, KeyUsage, KeyUsages, SubjectAltName};
use x509_cert::name::Name;
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
use x509_cert::time::{Time, Validity};

use super::certificate_reader::read_pfx;
use super::fiscal_crate_gateway::tests::gateway;
use super::nfe_xml::tests::{document, sample_data};
use super::pfx::tests::{
    PASSWORD, Protection, certificate_bag_of, encrypted, key_bag_of, pfx, plain,
};
use super::pfx::{Refusal, open};
use crate::application::gateways::nfe_gateway::NfeGateway;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

const ISSUER: &str = "11222333000181";
const NFE_NS: &str = "http://www.portalfiscal.inf.br/nfe";
const DSIG_NS: &str = "http://www.w3.org/2000/09/xmldsig#";
const SHA256_WITH_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");
const SHA1_PREFIX: &[u8] = &[
    0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14,
];
const SHA256_PREFIX: &[u8] = &[
    0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05,
    0x00, 0x04, 0x20,
];

struct Generated {
    root: Certificate,
    leaf: Certificate,
    leaf_key: PrivateKey,
}

fn extension(oid: &str, critical: bool, value: Vec<u8>) -> Extension {
    Extension {
        extn_id: ObjectIdentifier::new_unwrap(oid),
        critical,
        extn_value: OctetString::new(value).unwrap(),
    }
}

fn time(unix: u64) -> Time {
    Time::UtcTime(UtcTime::from_unix_duration(Duration::from_secs(unix)).unwrap())
}

fn issue(
    serial: u32,
    subject: &str,
    key: &PublicKey,
    signer: &PrivateKey,
    extensions: Vec<Extension>,
) -> Certificate {
    let algorithm = AlgorithmIdentifierOwned {
        oid: SHA256_WITH_RSA,
        parameters: Some(Any::new(Tag::Null, [0u8; 0]).unwrap()),
    };
    let tbs = TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::from(serial),
        signature: algorithm.clone(),
        issuer: Name::from_str("CN=AC Raiz Gerada no Teste,O=ICP-Brasil,C=BR").unwrap(),
        validity: Validity {
            not_before: time(1_700_000_000),
            not_after: time(1_900_000_000),
        },
        subject: Name::from_str(subject).unwrap(),
        subject_public_key_info: SubjectPublicKeyInfoOwned::from_der(
            key.to_public_key_der().unwrap().as_bytes(),
        )
        .unwrap(),
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions: Some(extensions),
    };
    let digest = sha2_v0_10::Sha256::digest(tbs.to_der().unwrap());
    let scheme = Pkcs1v15Sign {
        hash_len: Some(digest.len()),
        prefix: SHA256_PREFIX.into(),
    };
    let signature = signer.sign(scheme, &digest).unwrap();
    Certificate {
        tbs_certificate: tbs,
        signature_algorithm: algorithm,
        signature: BitString::from_bytes(&signature).unwrap(),
    }
}

fn generated() -> &'static Generated {
    static GENERATED: OnceLock<Generated> = OnceLock::new();
    GENERATED.get_or_init(|| {
        let root_key = PrivateKey::new(&mut SysRng, 2048).unwrap();
        let leaf_key = PrivateKey::new(&mut SysRng, 2048).unwrap();
        let constraints = BasicConstraints {
            ca: true,
            path_len_constraint: None,
        };
        let root = issue(
            1,
            "CN=AC Raiz Gerada no Teste,O=ICP-Brasil,C=BR",
            &root_key.to_public_key(),
            &root_key,
            vec![
                extension("2.5.29.19", true, constraints.to_der().unwrap()),
                extension(
                    "2.5.29.15",
                    true,
                    KeyUsage(KeyUsages::KeyCertSign | KeyUsages::CRLSign)
                        .to_der()
                        .unwrap(),
                ),
            ],
        );
        let names = vec![GeneralName::OtherName(OtherName {
            type_id: ObjectIdentifier::new_unwrap("2.16.76.1.3.3"),
            value: Any::new(Tag::OctetString, ISSUER.as_bytes()).unwrap(),
        })];
        let leaf = issue(
            2,
            "CN=CEREALISTA BOA SAFRA LTDA:11222333000181,O=ICP-Brasil,C=BR",
            &leaf_key.to_public_key(),
            &root_key,
            vec![
                extension(
                    "2.5.29.15",
                    true,
                    KeyUsage(KeyUsages::DigitalSignature | KeyUsages::NonRepudiation)
                        .to_der()
                        .unwrap(),
                ),
                extension("2.5.29.17", false, SubjectAltName(names).to_der().unwrap()),
            ],
        );
        Generated {
            root,
            leaf,
            leaf_key,
        }
    })
}

fn files() -> [Vec<u8>; 2] {
    let generated = generated();
    let key = generated.leaf_key.to_pkcs8_der().unwrap();
    let certificate = certificate_bag_of(&generated.leaf);
    [
        (Protection::Rc2(2_048), Protection::TripleDes(2_048)),
        (
            Protection::Aes256Sha256(2_048),
            Protection::Aes256Sha256(2_048),
        ),
    ]
    .map(|(outer, inner)| {
        pfx(
            &[
                encrypted(outer, std::slice::from_ref(&certificate)),
                plain(&[key_bag_of(inner, key.as_bytes())]),
            ],
            2_048,
        )
    })
}

fn anchors() -> TrustAnchors {
    let root = generated().root.to_der().unwrap();
    TrustAnchors::from_der(&[&root], &[&root]).unwrap()
}

async fn signed_note(file: Vec<u8>, password: &str) -> Result<String, UseCaseError> {
    gateway(sample_data())
        .sign(
            &CertificateSecret::new(file, password.to_string()),
            NfeEnvironment::Homologation,
            &document(),
        )
        .await
        .map(|signed| signed.xml)
}

fn verdict(xml: &str) -> SignatureVerdict {
    read_verified(xml.as_bytes(), &anchors()).unwrap().1
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap() + start.len();
    let length = text[from..].find(end).unwrap();
    &text[from..from + length]
}

fn decoded(base64: &str) -> Vec<u8> {
    let lines: Vec<&str> = base64
        .as_bytes()
        .chunks(64)
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect();
    let armored = format!(
        "-----BEGIN VALUE-----\n{}\n-----END VALUE-----\n",
        lines.join("\n")
    );
    x509_cert::der::pem::decode_vec(armored.as_bytes())
        .unwrap()
        .1
}

fn event_verifies(signed: &str) -> bool {
    let event = format!(
        "<infEvento xmlns=\"{NFE_NS}\" Id={}</infEvento>",
        between(signed, "<infEvento Id=", "</infEvento>")
    );
    let info = format!(
        "<SignedInfo xmlns=\"{DSIG_NS}\">{}</SignedInfo>",
        between(signed, "<SignedInfo>", "</SignedInfo>")
    );
    let digest = decoded(between(signed, "<DigestValue>", "</DigestValue>"));
    let signature = decoded(between(signed, "<SignatureValue>", "</SignatureValue>"));
    let hash = sha1::Sha1::digest(info.as_bytes());
    let scheme = Pkcs1v15Sign {
        hash_len: Some(hash.len()),
        prefix: SHA1_PREFIX.into(),
    };
    digest == sha1::Sha1::digest(event.as_bytes()).to_vec()
        && generated()
            .leaf_key
            .to_public_key()
            .verify(scheme, &hash, &signature)
            .is_ok()
}

#[test]
fn a_generated_a1_certificate_is_read() {
    for file in files() {
        let facts = read_pfx(&file, PASSWORD).unwrap();

        assert_eq!(facts.owner, "CEREALISTA BOA SAFRA LTDA");
        assert_eq!(facts.cnpj.as_deref(), Some(ISSUER));
    }
}

#[tokio::test]
async fn a_note_signed_with_a_generated_a1_certificate_verifies() {
    for file in files() {
        let xml = signed_note(file, PASSWORD).await.unwrap();

        match verdict(&xml) {
            SignatureVerdict::Valid { signer, chain } => {
                assert_eq!(signer.as_str(), ISSUER);
                assert_eq!(chain, ChainTrust::Checked);
            }
            other => panic!("expected a valid signature, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_note_changed_after_signing_does_not_verify() {
    let [file, _] = files();
    let xml = signed_note(file, PASSWORD).await.unwrap();
    let changed = xml.replacen("Milho em grão", "Milho em grao", 1);
    let value = between(&xml, "<SignatureValue>", "</SignatureValue>");
    let first = if value.starts_with('A') { "B" } else { "A" };
    let forged = xml.replacen(value, &format!("{first}{}", &value[1..]), 1);

    assert_ne!(changed, xml);
    assert_eq!(
        verdict(&changed),
        SignatureVerdict::Invalid(SignatureProblem::DigestMismatch)
    );
    assert_eq!(
        verdict(&forged),
        SignatureVerdict::Invalid(SignatureProblem::BadSignature)
    );
}

#[test]
fn a_cancellation_signed_with_a_generated_a1_certificate_verifies() {
    let unsigned = build_cancela_request(
        &"4".repeat(44),
        "141260000000042",
        "Nota emitida com o peso errado",
        1,
        SefazEnvironment::Homologation,
        ISSUER,
    );
    for file in files() {
        let identity = open(&file, PASSWORD).unwrap();
        let signed =
            sign_event_xml(&unsigned, &identity.private_key, &identity.certificate).unwrap();

        assert!(event_verifies(&signed));
        assert!(!event_verifies(&signed.replacen("peso", "Peso", 1)));
    }
}

#[tokio::test]
async fn a_generated_a1_certificate_with_a_wrong_password_neither_reads_nor_signs() {
    for file in files() {
        assert!(matches!(
            read_pfx(&file, "errada"),
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                ..
            }))
        ));
        assert!(matches!(
            signed_note(file, "errada").await,
            Err(UseCaseError::Gateway { .. })
        ));
    }
}

#[tokio::test]
async fn a_corrupted_generated_a1_certificate_neither_reads_nor_signs() {
    for file in files() {
        let mut flipped = file.clone();
        let middle = flipped.len() / 2;
        flipped[middle] ^= 0xFF;
        let truncated = file[..file.len() / 2].to_vec();

        for corrupted in [flipped, truncated] {
            assert_eq!(open(&corrupted, PASSWORD).err(), Some(Refusal::Unreadable));
            assert!(read_pfx(&corrupted, PASSWORD).is_err());
            assert!(matches!(
                signed_note(corrupted, PASSWORD).await,
                Err(UseCaseError::Gateway { .. })
            ));
        }
    }
}
