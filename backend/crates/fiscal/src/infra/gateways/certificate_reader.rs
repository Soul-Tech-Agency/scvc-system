use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{DomainError, UseCaseError};
use tokio::sync::{Semaphore, TryAcquireError};
use x509_cert::Certificate;
use x509_cert::der::DecodePem;
use x509_cert::der::asn1::ObjectIdentifier;
use x509_cert::ext::pkix::SubjectAltName;
use x509_cert::ext::pkix::name::GeneralName;
use zeroize::Zeroizing;

use super::pfx::{self, Refusal};
use crate::application::gateways::certificate_reader::{CertificateFacts, CertificateReader};

const OPEN_LIMIT: Duration = Duration::from_secs(10);
const NOT_A_CERTIFICATE: &str = "O arquivo não traz um certificado digital válido.";
const BUSY: &str =
    "O sistema está ocupado agora. Tente enviar o certificado de novo em alguns instantes.";
const TOO_SLOW: &str =
    "O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.";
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
    let opened = pfx::open(pfx, password).map_err(|refusal| match refusal {
        Refusal::TooCostly => {
            tracing::warn!("an uploaded certificate asks for more key derivation than allowed");
            unreadable("file", NOT_A_CERTIFICATE)
        }
        Refusal::Unreadable => unreadable(
            "password",
            "Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha.",
        ),
    })?;
    let certificate = Certificate::from_pem(opened.certificate.as_bytes())
        .map_err(|_| unreadable("file", NOT_A_CERTIFICATE))?;
    Ok(facts_of(&certificate))
}

pub struct X509CertificateReader {
    uploads: &'static Semaphore,
}

impl Default for X509CertificateReader {
    fn default() -> Self {
        Self {
            uploads: &pfx::UPLOADS,
        }
    }
}

fn stopped(source: impl std::error::Error + Send + Sync + 'static) -> UseCaseError {
    UseCaseError::Gateway {
        service: "certificate",
        source: Box::new(source),
    }
}

async fn within<F>(
    uploads: &'static Semaphore,
    limit: Duration,
    opening: F,
) -> Result<CertificateFacts, UseCaseError>
where
    F: FnOnce() -> Result<CertificateFacts, UseCaseError> + Send + 'static,
{
    let turn = match pfx::free_turn(uploads) {
        Ok(turn) => turn,
        Err(TryAcquireError::NoPermits) => {
            tracing::warn!("an uploaded certificate found another upload opening");
            return Err(unreadable("file", BUSY));
        }
        Err(closed @ TryAcquireError::Closed) => return Err(stopped(closed)),
    };
    match tokio::time::timeout(limit, turn.run(opening)).await {
        Ok(opened) => opened.map_err(stopped)?,
        Err(_) => {
            tracing::warn!("an uploaded certificate did not open within the time limit");
            Err(unreadable("file", TOO_SLOW))
        }
    }
}

#[async_trait]
impl CertificateReader for X509CertificateReader {
    async fn read(&self, pfx: &[u8], password: &str) -> Result<CertificateFacts, UseCaseError> {
        let pfx = Zeroizing::new(pfx.to_vec());
        let password = Zeroizing::new(password.to_string());
        within(self.uploads, OPEN_LIMIT, move || read_pfx(&pfx, &password)).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::str::FromStr;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

    static PROCESS_TURNS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn reader() -> X509CertificateReader {
        static READS: Semaphore = Semaphore::const_new(8);
        X509CertificateReader { uploads: &READS }
    }

    async fn taken(turns: &'static Semaphore) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while turns.available_permits() > 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
    }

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
        static FREE: Semaphore = Semaphore::const_new(1);

        let result = within(&FREE, Duration::from_millis(10), || {
            std::thread::sleep(Duration::from_millis(300));
            read_pfx(b"not a pfx", "senha")
        })
        .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "file");
                assert_eq!(message, TOO_SLOW);
            }
            other => panic!("expected an invalid file, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn an_upload_that_never_gets_its_turn_is_told_the_system_is_busy() {
        static TAKEN: Semaphore = Semaphore::const_new(0);
        let opened = Arc::new(AtomicBool::new(false));
        let opening = opened.clone();

        let result = within(&TAKEN, Duration::from_millis(10), move || {
            opening.store(true, Ordering::SeqCst);
            read_pfx(b"not a pfx", "senha")
        })
        .await;

        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "file");
                assert_eq!(message, BUSY);
            }
            other => panic!("expected the system to be busy, got {other:?}"),
        }
        assert!(!opened.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn reads_a_certificate_within_the_iteration_limits() {
        let facts = reader()
            .read(
                &crate::infra::gateways::pfx::tests::legacy_certificate(),
                crate::infra::gateways::pfx::tests::PASSWORD,
            )
            .await
            .unwrap();

        assert_eq!(facts.owner, "CEREALISTA BOA SAFRA LTDA");
        assert_eq!(facts.cnpj.as_deref(), Some("11222333000181"));
    }

    #[tokio::test]
    async fn a_file_that_asks_for_too_many_iterations_is_refused_fast_on_the_file() {
        let started = std::time::Instant::now();

        let result = reader()
            .read(
                &crate::infra::gateways::pfx::tests::costly_certificate(),
                crate::infra::gateways::pfx::tests::PASSWORD,
            )
            .await;

        assert!(started.elapsed() < Duration::from_secs(2));
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "file");
                assert_eq!(message, NOT_A_CERTIFICATE);
            }
            other => panic!("expected an invalid file, got {other:?}"),
        }
    }

    fn invalid_file(result: Result<CertificateFacts, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                message,
            })) => message,
            other => panic!("expected an invalid file, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn an_opening_that_ran_out_of_time_keeps_its_turn_until_it_finishes() {
        static ONE: Semaphore = Semaphore::const_new(1);

        let slow = within(&ONE, Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_millis(400));
            read_pfx(b"not a pfx", "senha")
        })
        .await;
        let held_after_the_timeout = ONE.available_permits();
        let meanwhile = within(&ONE, Duration::from_millis(20), || {
            read_pfx(b"not a pfx", "senha")
        })
        .await;
        let freed = tokio::time::timeout(Duration::from_secs(5), ONE.acquire()).await;

        assert_eq!(invalid_file(slow), TOO_SLOW);
        assert_eq!(held_after_the_timeout, 0);
        assert_eq!(invalid_file(meanwhile), BUSY);
        assert!(freed.is_ok());
    }

    #[tokio::test]
    async fn an_opening_that_panics_gives_its_turn_back() {
        static ONE: Semaphore = Semaphore::const_new(1);

        let result = within(&ONE, Duration::from_secs(5), || {
            if true {
                panic!("the opening stopped");
            }
            read_pfx(b"not a pfx", "senha")
        })
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Gateway {
                service: "certificate",
                ..
            })
        ));
        assert_eq!(ONE.available_permits(), 1);
    }

    #[tokio::test]
    async fn a_second_upload_during_one_in_progress_is_refused_at_once() {
        static ONE: Semaphore = Semaphore::const_new(1);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let first = tokio::spawn(within(&ONE, Duration::from_secs(10), move || {
            let _ = held.recv();
            read_pfx(b"not a pfx", "senha")
        }));
        taken(&ONE).await;
        let opened = Arc::new(AtomicBool::new(false));
        let opening = opened.clone();
        let asked = std::time::Instant::now();

        let second = within(&ONE, Duration::from_secs(10), move || {
            opening.store(true, Ordering::SeqCst);
            read_pfx(b"not a pfx", "senha")
        })
        .await;

        let waited = asked.elapsed();
        release.send(()).unwrap();
        assert!(matches!(
            first.await.unwrap(),
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "password",
                ..
            }))
        ));
        assert_eq!(invalid_file(second), BUSY);
        assert!(waited < Duration::from_secs(1));
        assert!(!opened.load(Ordering::SeqCst));
        assert_eq!(ONE.available_permits(), 1);
    }

    #[tokio::test]
    async fn an_upload_dropped_while_opening_keeps_its_turn_until_the_opening_ends() {
        static ONE: Semaphore = Semaphore::const_new(1);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let upload = tokio::spawn(within(&ONE, Duration::from_secs(10), move || {
            let _ = held.recv();
            read_pfx(b"not a pfx", "senha")
        }));
        taken(&ONE).await;

        upload.abort();
        let _ = upload.await;
        let meanwhile = within(&ONE, Duration::from_secs(10), || {
            read_pfx(b"not a pfx", "senha")
        })
        .await;
        let held_after_the_drop = ONE.available_permits();
        release.send(()).unwrap();
        let freed = tokio::time::timeout(Duration::from_secs(5), ONE.acquire()).await;

        assert_eq!(held_after_the_drop, 0);
        assert_eq!(invalid_file(meanwhile), BUSY);
        assert!(freed.is_ok());
    }

    #[tokio::test]
    async fn an_upload_never_takes_a_signing_permit() {
        let _turns = PROCESS_TURNS.lock().await;
        let reader = X509CertificateReader::default();
        let signing = pfx::OPENINGS
            .acquire_many(u32::try_from(pfx::MAX_OPENINGS).unwrap())
            .await
            .unwrap();

        let facts = reader
            .read(
                &crate::infra::gateways::pfx::tests::legacy_certificate(),
                crate::infra::gateways::pfx::tests::PASSWORD,
            )
            .await;

        drop(signing);
        assert!(std::ptr::eq(reader.uploads, &pfx::UPLOADS));
        assert_eq!(facts.unwrap().owner, "CEREALISTA BOA SAFRA LTDA");
        assert_eq!(pfx::UPLOADS.available_permits(), pfx::MAX_UPLOADS);
    }

    #[tokio::test]
    async fn signing_proceeds_while_an_upload_runs() {
        let _turns = PROCESS_TURNS.lock().await;
        let (release, held) = std::sync::mpsc::channel::<()>();
        let upload = tokio::spawn(within(&pfx::UPLOADS, OPEN_LIMIT, move || {
            let _ = held.recv();
            read_pfx(b"not a pfx", "senha")
        }));
        taken(&pfx::UPLOADS).await;

        let signed = pfx::off_runtime(&pfx::OPENINGS, Duration::from_secs(30), || "assinada").await;

        let still_uploading = !upload.is_finished();
        release.send(()).unwrap();
        assert!(upload.await.unwrap().is_err());
        assert_eq!(signed.unwrap(), "assinada");
        assert!(still_uploading);
        assert_eq!(pfx::UPLOADS.available_permits(), pfx::MAX_UPLOADS);
    }

    #[tokio::test]
    async fn uploads_never_open_more_at_once_than_there_are_upload_turns() {
        static UPLOAD_TURNS: Semaphore = Semaphore::const_new(pfx::MAX_UPLOADS);
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let mut uploads = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let (running, most) = (running.clone(), most.clone());
            uploads.spawn(within(&UPLOAD_TURNS, Duration::from_secs(10), move || {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(40));
                running.fetch_sub(1, Ordering::SeqCst);
                read_pfx(b"not a pfx", "senha")
            }));
        }

        let (mut opened, mut busy) = (0, 0);
        while let Some(upload) = uploads.join_next().await {
            match upload.unwrap() {
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "password", ..
                })) => opened += 1,
                other => {
                    assert_eq!(invalid_file(other), BUSY);
                    busy += 1;
                }
            }
        }

        assert!(opened >= 1);
        assert_eq!(opened + busy, 6);
        assert!(most.load(Ordering::SeqCst) <= pfx::MAX_UPLOADS);
        assert_eq!(pfx::MAX_UPLOADS, 1);
        assert_eq!(UPLOAD_TURNS.available_permits(), pfx::MAX_UPLOADS);
    }

    #[tokio::test]
    async fn the_real_reader_reads_files_protected_in_the_ways_a_certificate_comes() {
        for file in crate::infra::gateways::pfx::tests::real_file_bytes() {
            let facts = reader()
                .read(&file, crate::infra::gateways::pfx::tests::PASSWORD)
                .await
                .unwrap();

            assert_eq!(facts.owner, "CEREALISTA BOA SAFRA LTDA");
            assert_eq!(facts.cnpj.as_deref(), Some("11222333000181"));
        }
    }

    #[tokio::test]
    async fn the_real_reader_asks_for_the_password_again_when_it_is_wrong() {
        for file in crate::infra::gateways::pfx::tests::real_file_bytes() {
            let result = reader().read(&file, "errada").await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "password",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn a_file_that_panics_fiscal_crypto_is_refused_on_the_password_beside_good_ones() {
        static SIX: Semaphore = Semaphore::const_new(6);
        let hostile = crate::infra::gateways::pfx::tests::panicking_certificate();
        let good = crate::infra::gateways::pfx::tests::legacy_certificate();
        let password = crate::infra::gateways::pfx::tests::PASSWORD;
        let mut uploads = tokio::task::JoinSet::new();
        for round in 0..6 {
            let file = if round % 2 == 0 {
                hostile.clone()
            } else {
                good.clone()
            };
            uploads.spawn(async move {
                let result = within(&SIX, Duration::from_secs(10), move || {
                    read_pfx(&file, password)
                })
                .await;
                (round % 2 == 0, result)
            });
        }

        while let Some(upload) = uploads.join_next().await {
            match upload.unwrap() {
                (true, Err(UseCaseError::Domain(DomainError::Invalid { field, .. }))) => {
                    assert_eq!(field, "password");
                }
                (false, Ok(facts)) => assert_eq!(facts.owner, "CEREALISTA BOA SAFRA LTDA"),
                (hostile, other) => panic!("hostile {hostile}: unexpected {other:?}"),
            }
        }

        assert_eq!(SIX.available_permits(), 6);
    }

    #[test]
    fn no_refusal_puts_the_password_in_its_message() {
        let password = "segredo-que-nao-pode-vazar";
        let files = [
            crate::infra::gateways::pfx::tests::costly_certificate(),
            crate::infra::gateways::pfx::tests::legacy_certificate(),
            b"not a pfx".to_vec(),
        ];

        for file in files {
            let error = read_pfx(&file, password).err().unwrap();

            assert!(!format!("{error:?}").contains(password));
            assert!(!error.to_string().contains(password));
        }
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
