use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{DomainError, UseCaseError};
use x509_cert::Certificate;
use x509_cert::der::DecodePem;
use x509_cert::der::asn1::ObjectIdentifier;
use x509_cert::ext::pkix::SubjectAltName;
use x509_cert::ext::pkix::name::GeneralName;

use crate::application::gateways::certificate_reader::{CertificateFacts, CertificateReader};

const OPEN_LIMIT: Duration = Duration::from_secs(10);
const COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.4.3");
const ICP_BRASIL_CPF_HOLDER: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.76.1.3.1");
const ICP_BRASIL_CNPJ: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.76.1.3.3");

fn unreadable(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

fn digits(bytes: &[u8]) -> String {
    bytes
        .iter()
        .filter(|byte| byte.is_ascii_digit())
        .map(|byte| char::from(*byte))
        .collect()
}

fn common_name(certificate: &Certificate) -> Option<String> {
    certificate
        .tbs_certificate
        .subject
        .0
        .iter()
        .flat_map(|rdn| rdn.0.iter())
        .find(|attribute| attribute.oid == COMMON_NAME)
        .map(|attribute| {
            String::from_utf8_lossy(attribute.value.value())
                .trim()
                .to_string()
        })
}

pub fn facts_of(certificate: &Certificate) -> CertificateFacts {
    let expires_at = DateTime::<Utc>::from(
        certificate
            .tbs_certificate
            .validity
            .not_after
            .to_system_time(),
    );
    let name = common_name(certificate).unwrap_or_default();
    let (owner, from_name) = match name.rsplit_once(':') {
        Some((owner, tail))
            if !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            (owner.trim().to_string(), Some(tail.to_string()))
        }
        _ => (name.clone(), None),
    };

    let mut cnpj = None;
    let mut cpf = None;
    if let Ok(Some((_, SubjectAltName(names)))) =
        certificate.tbs_certificate.get::<SubjectAltName>()
    {
        for name in names {
            let GeneralName::OtherName(other) = name else {
                continue;
            };
            let content = other.value.value();
            if other.type_id == ICP_BRASIL_CNPJ {
                cnpj = Some(digits(content)).filter(|value| value.len() == 14);
            } else if other.type_id == ICP_BRASIL_CPF_HOLDER {
                cpf = content
                    .get(8..19)
                    .filter(|value| value.iter().all(u8::is_ascii_digit))
                    .map(digits);
            }
        }
    }
    if cnpj.is_none() && cpf.is_none() {
        match from_name.as_deref().map(str::len) {
            Some(14) => cnpj = from_name,
            Some(11) => cpf = from_name,
            _ => {}
        }
    }
    CertificateFacts {
        owner,
        expires_at,
        cnpj,
        cpf,
    }
}

pub fn read_pfx(pfx: &[u8], password: &str) -> Result<CertificateFacts, UseCaseError> {
    let data = fiscal_crypto::certificate::load_certificate(pfx, password).map_err(|_| {
        unreadable(
            "password",
            "Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha.",
        )
    })?;
    let certificate = Certificate::from_pem(data.certificate.as_bytes())
        .map_err(|_| unreadable("file", "O arquivo não traz um certificado digital válido."))?;
    Ok(facts_of(&certificate))
}

#[derive(Default)]
pub struct X509CertificateReader;

async fn within<F>(limit: Duration, opening: F) -> Result<CertificateFacts, UseCaseError>
where
    F: FnOnce() -> Result<CertificateFacts, UseCaseError> + Send + 'static,
{
    let opening = tokio::task::spawn_blocking(opening);
    match tokio::time::timeout(limit, opening).await {
        Ok(opened) => opened.map_err(|error| UseCaseError::Gateway {
            service: "certificate",
            source: Box::new(error),
        })?,
        Err(_) => {
            tracing::warn!("an uploaded certificate did not open within the time limit");
            Err(unreadable(
                "file",
                "O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.",
            ))
        }
    }
}

#[async_trait]
impl CertificateReader for X509CertificateReader {
    async fn read(&self, pfx: &[u8], password: &str) -> Result<CertificateFacts, UseCaseError> {
        let pfx = pfx.to_vec();
        let password = password.to_string();
        within(OPEN_LIMIT, move || read_pfx(&pfx, &password)).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::str::FromStr;
    use std::time::Duration;

    use x509_cert::der::Encode;
    use x509_cert::der::asn1::{Any, BitString, OctetString, PrintableStringRef, UtcTime};
    use x509_cert::ext::Extension;
    use x509_cert::ext::pkix::name::OtherName;
    use x509_cert::name::Name;
    use x509_cert::serial_number::SerialNumber;
    use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
    use x509_cert::time::{Time, Validity};
    use x509_cert::{TbsCertificate, Version};

    use super::*;

    const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.11");

    fn other(oid: ObjectIdentifier, content: &str) -> GeneralName {
        GeneralName::OtherName(OtherName {
            type_id: oid,
            value: Any::from(PrintableStringRef::new(content).unwrap()),
        })
    }

    pub fn certificate(subject: &str, names: Vec<GeneralName>, not_after_unix: u64) -> Certificate {
        let algorithm = AlgorithmIdentifierOwned {
            oid: RSA,
            parameters: None,
        };
        let extensions = (!names.is_empty()).then(|| {
            vec![Extension {
                extn_id: ObjectIdentifier::new_unwrap("2.5.29.17"),
                critical: false,
                extn_value: OctetString::new(SubjectAltName(names).to_der().unwrap()).unwrap(),
            }]
        });
        Certificate {
            tbs_certificate: TbsCertificate {
                version: Version::V3,
                serial_number: SerialNumber::new(&[1]).unwrap(),
                signature: algorithm.clone(),
                issuer: Name::from_str("CN=AC Teste").unwrap(),
                validity: Validity {
                    not_before: Time::UtcTime(
                        UtcTime::from_unix_duration(Duration::from_secs(1_700_000_000)).unwrap(),
                    ),
                    not_after: Time::UtcTime(
                        UtcTime::from_unix_duration(Duration::from_secs(not_after_unix)).unwrap(),
                    ),
                },
                subject: Name::from_str(subject).unwrap(),
                subject_public_key_info: SubjectPublicKeyInfoOwned {
                    algorithm: algorithm.clone(),
                    subject_public_key: BitString::from_bytes(&[0]).unwrap(),
                },
                issuer_unique_id: None,
                subject_unique_id: None,
                extensions,
            },
            signature_algorithm: algorithm,
            signature: BitString::from_bytes(&[0]).unwrap(),
        }
    }

    #[test]
    fn reads_the_cnpj_of_an_ecnpj_from_its_icp_brasil_field() {
        let certificate = certificate(
            "CN=CEREALISTA BOA SAFRA LTDA:11222333000181",
            vec![
                other(ICP_BRASIL_CNPJ, "11222333000181"),
                other(
                    ObjectIdentifier::new_unwrap("2.16.76.1.3.4"),
                    "0101198052998224725000000000000000000000000000",
                ),
            ],
            1_800_000_000,
        );

        let facts = facts_of(&certificate);

        assert_eq!(facts.owner, "CEREALISTA BOA SAFRA LTDA");
        assert_eq!(facts.cnpj.as_deref(), Some("11222333000181"));
        assert_eq!(facts.cpf, None);
        assert_eq!(facts.expires_at.timestamp(), 1_800_000_000);
        assert!(facts.belongs_to("11222333"));
    }

    #[test]
    fn reads_the_cpf_of_an_ecpf_after_the_birth_date() {
        let certificate = certificate(
            "CN=JOAO DA SILVA:52998224725",
            vec![other(
                ICP_BRASIL_CPF_HOLDER,
                "0101198052998224725000000000000000000000000000",
            )],
            1_800_000_000,
        );

        let facts = facts_of(&certificate);

        assert_eq!(facts.owner, "JOAO DA SILVA");
        assert_eq!(facts.cpf.as_deref(), Some("52998224725"));
        assert!(facts.belongs_to("52998224725"));
    }

    #[test]
    fn without_the_icp_brasil_fields_the_document_comes_from_the_name() {
        let certificate = certificate("CN=JOAO DA SILVA:52998224725", vec![], 1_800_000_000);

        let facts = facts_of(&certificate);

        assert_eq!(facts.cpf.as_deref(), Some("52998224725"));
        assert_eq!(facts.cnpj, None);
        let unnamed = facts_of(&super::tests::certificate(
            "CN=Sem documento",
            vec![],
            1_800_000_000,
        ));
        assert_eq!(unnamed.owner, "Sem documento");
        assert!(!unnamed.belongs_to("52998224725"));
    }

    #[tokio::test]
    async fn a_file_that_does_not_open_in_time_is_refused_on_the_file() {
        let result = within(Duration::from_millis(10), || {
            std::thread::sleep(Duration::from_millis(300));
            read_pfx(b"not a pfx", "senha")
        })
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                ..
            }))
        ));
    }

    #[test]
    fn a_file_that_does_not_open_is_refused_on_the_password() {
        assert!(matches!(
            read_pfx(b"not a pfx", "senha"),
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                ..
            }))
        ));
    }
}
