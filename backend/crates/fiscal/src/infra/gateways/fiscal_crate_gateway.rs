use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use fiscal_core::state_codes::get_state_by_code;
use fiscal_core::xml_utils::escape_xml;
use fiscal_crypto::certificate::{sign_event_xml, sign_xml};
use fiscal_sefaz::request_builders::{
    build_autorizacao_request, build_cancela_request, build_consulta_request,
};
use fiscal_sefaz::services::SefazService;
use fiscal_sefaz::urls::get_sefaz_url;
use shared_kernel::{DomainError, UseCaseError};
use tokio::sync::Semaphore;

use super::nfe_xml::{
    BuildError, DATA_PENDING, PendingData, build, environment as sefaz_environment,
};
use super::pfx::Interrupted;
use super::sefaz_client::SefazClient;
use super::{danfe, icp_brasil, pfx, sefaz_answers};
use crate::application::gateways::nfe_gateway::{
    CancelReply, CancelRequest, CancellationStatus, NfeDocument, NfeGateway, QueryReply,
    SefazReply, SignedNfe, gateway_error,
};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

const TURN_WAIT: Duration = Duration::from_secs(30);

pub struct FiscalCrateGateway {
    client: SefazClient,
    pending: PendingData,
}

async fn blocking<T, F>(work: F) -> Result<T, UseCaseError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, UseCaseError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(gateway_error)?
}

async fn opening<T, F>(work: F) -> Result<T, UseCaseError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, UseCaseError> + Send + 'static,
{
    within_turn(&pfx::OPENINGS, TURN_WAIT, work).await
}

async fn within_turn<T, F>(
    openings: &'static Semaphore,
    wait: Duration,
    work: F,
) -> Result<T, UseCaseError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, UseCaseError> + Send + 'static,
{
    match pfx::off_runtime(openings, wait, work).await {
        Ok(done) => done,
        Err(Interrupted::Busy) => {
            tracing::warn!("the certificate openings stayed busy past the wait limit");
            Err(gateway_error("the certificate openings were busy"))
        }
        Err(Interrupted::Stopped(error)) => Err(gateway_error(error)),
    }
}

fn open(certificate: &CertificateSecret) -> Result<pfx::OpenedCertificate, UseCaseError> {
    pfx::open(certificate.pfx(), certificate.password())
        .map_err(|_| gateway_error("the A1 certificate does not open"))
}

const NOT_BUILDABLE: &str = "Não foi possível montar a nota com estes dados.";

fn not_buildable(error: BuildError) -> UseCaseError {
    let (code, message) = match error {
        BuildError::Pending => ("nfe_data_pending", DATA_PENDING.to_string()),
        BuildError::Refused(message) => ("nfe_not_buildable", message),
        BuildError::Engine(detail) => {
            tracing::warn!(detail = %detail, "the NF-e engine could not build the note");
            ("nfe_not_buildable", NOT_BUILDABLE.to_string())
        }
    };
    UseCaseError::Domain(DomainError::Rule { code, message })
}

pub fn key_in(signed_xml: &str) -> Option<&str> {
    let start = signed_xml.find("Id=\"NFe")? + "Id=\"NFe".len();
    signed_xml.get(start..start + 44)
}

fn state_of(access_key: &str) -> Result<&'static str, UseCaseError> {
    access_key
        .get(..2)
        .and_then(|code| get_state_by_code(code).ok())
        .ok_or_else(|| gateway_error("the access key has no known state code"))
}

fn url(
    state: &str,
    environment: NfeEnvironment,
    service: SefazService,
) -> Result<String, UseCaseError> {
    get_sefaz_url(state, sefaz_environment(environment), service.url_key()).map_err(gateway_error)
}

impl FiscalCrateGateway {
    pub fn new() -> Result<Self, String> {
        let roots = icp_brasil::bundled()?;
        Ok(Self {
            client: SefazClient::new(roots).map_err(|error| error.to_string())?,
            pending: PendingData::undefined(),
        })
    }

    async fn post(
        &self,
        certificate: &CertificateSecret,
        url: String,
        service: SefazService,
        request_xml: String,
    ) -> Result<String, UseCaseError> {
        let client = self.client.clone();
        let certificate = certificate.clone();
        let http = opening(move || client.http(&certificate).map_err(gateway_error)).await?;
        self.client
            .post(&http, &url, &service.meta(), &request_xml)
            .await
            .map_err(gateway_error)
    }
}

#[async_trait]
impl NfeGateway for FiscalCrateGateway {
    async fn validate(&self, document: &NfeDocument) -> Result<(), UseCaseError> {
        let document = document.clone();
        let pending = self.pending;
        blocking(move || build(&document, pending).map(|_| ()).map_err(not_buildable)).await
    }

    async fn sign(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        document: &NfeDocument,
    ) -> Result<SignedNfe, UseCaseError> {
        if document.environment != environment {
            return Err(gateway_error("the note was built for another environment"));
        }
        if document
            .transport
            .vehicles
            .iter()
            .any(|vehicle| vehicle.uf.is_none())
        {
            return Err(gateway_error("a vehicle of the note has no UF"));
        }
        let document = document.clone();
        let certificate = certificate.clone();
        let pending = self.pending;
        opening(move || {
            let built = build(&document, pending).map_err(not_buildable)?;
            let identity = open(&certificate)?;
            let signed = built
                .sign_with(|xml| sign_xml(xml, &identity.private_key, &identity.certificate))
                .map_err(gateway_error)?;
            Ok(SignedNfe {
                xml: signed.signed_xml().to_string(),
                access_key: AccessKey::new(signed.access_key())?,
            })
        })
        .await
    }

    async fn transmit(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        signed_xml: &str,
    ) -> Result<SefazReply, UseCaseError> {
        let access_key =
            key_in(signed_xml).ok_or_else(|| gateway_error("the signed XML has no access key"))?;
        let state = state_of(access_key)?;
        let lot = Utc::now()
            .timestamp_millis()
            .rem_euclid(1_000_000_000_000_000);
        let request = build_autorizacao_request(signed_xml, &lot.to_string(), true, false);
        let raw = self
            .post(
                certificate,
                url(state, environment, SefazService::Autorizacao)?,
                SefazService::Autorizacao,
                request,
            )
            .await?;
        sefaz_answers::authorization(&raw, signed_xml, Utc::now()).map_err(gateway_error)
    }

    async fn query(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        access_key: &AccessKey,
        signed_xml: &str,
    ) -> Result<QueryReply, UseCaseError> {
        let state = state_of(access_key.as_str())?;
        let request = build_consulta_request(access_key.as_str(), sefaz_environment(environment));
        let raw = self
            .post(
                certificate,
                url(state, environment, SefazService::ConsultaProtocolo)?,
                SefazService::ConsultaProtocolo,
                request,
            )
            .await?;
        sefaz_answers::query(&raw, signed_xml, Utc::now()).map_err(gateway_error)
    }

    async fn cancel(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CancelRequest<'_>,
    ) -> Result<CancelReply, UseCaseError> {
        let state = state_of(request.access_key.as_str())?;
        let unsigned = build_cancela_request(
            request.access_key.as_str(),
            request.protocol,
            &escape_xml(request.reason),
            1,
            sefaz_environment(environment),
            request.issuer_document.as_str(),
        );
        let identity = certificate.clone();
        let signed = opening(move || {
            let data = open(&identity)?;
            sign_event_xml(&unsigned, &data.private_key, &data.certificate).map_err(gateway_error)
        })
        .await?;
        let raw = self
            .post(
                certificate,
                url(state, environment, SefazService::RecepcaoEvento)?,
                SefazService::RecepcaoEvento,
                signed.clone(),
            )
            .await?;
        sefaz_answers::cancellation(&raw, &signed, Utc::now()).map_err(gateway_error)
    }

    async fn cancellation_status(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        access_key: &AccessKey,
        protocol: &str,
    ) -> Result<CancellationStatus, UseCaseError> {
        let state = state_of(access_key.as_str())?;
        let request = build_consulta_request(access_key.as_str(), sefaz_environment(environment));
        let raw = self
            .post(
                certificate,
                url(state, environment, SefazService::ConsultaProtocolo)?,
                SefazService::ConsultaProtocolo,
                request,
            )
            .await?;
        sefaz_answers::cancellation_status(&raw, access_key.as_str(), protocol, Utc::now())
            .map_err(gateway_error)
    }

    async fn danfe(&self, authorized_xml: &str) -> Result<Vec<u8>, UseCaseError> {
        let xml = authorized_xml.to_string();
        blocking(move || danfe::render(&xml).map_err(gateway_error)).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::infra::gateways::nfe_xml::tests::{document, sample_data};

    pub fn gateway(pending: PendingData) -> FiscalCrateGateway {
        FiscalCrateGateway {
            client: SefazClient::new(vec![reqwest::Certificate::from_der(&[0x30, 0x00]).unwrap()])
                .unwrap(),
            pending,
        }
    }

    #[tokio::test]
    async fn while_the_accountants_data_is_pending_validation_refuses_the_note() {
        match gateway(PendingData::undefined())
            .validate(&document())
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "nfe_data_pending");
                assert_eq!(message, DATA_PENDING);
            }
            other => panic!("expected nfe_data_pending, got {other:?}"),
        }
    }

    fn rule_of(result: Result<(), UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_text_over_an_nfe_limit_is_refused_with_its_own_message() {
        let mut long = document();
        long.items[0].description = "M".repeat(121);

        let (code, message) = rule_of(gateway(sample_data()).validate(&long).await);

        assert_eq!(code, "nfe_not_buildable");
        assert!(message.starts_with("O nome do produto passa de 120 caracteres"));
    }

    #[tokio::test]
    async fn what_the_engine_cannot_build_is_told_in_portuguese_without_its_details() {
        let mut series_too_long = document();
        series_too_long.series = 1_000;

        let (code, message) = rule_of(gateway(sample_data()).validate(&series_too_long).await);

        assert_eq!(code, "nfe_not_buildable");
        assert_eq!(message, NOT_BUILDABLE);
    }

    #[tokio::test]
    async fn the_mei_regime_is_refused_with_a_portuguese_message() {
        let mut mei = document();
        mei.emitter.tax_regime = crate::enterprise::value_objects::tax_regime::TaxRegime::Mei;

        let (code, message) = rule_of(gateway(sample_data()).validate(&mei).await);

        assert_eq!(code, "nfe_not_buildable");
        assert_eq!(
            message,
            "O motor de NF-e ainda não emite pelo regime MEI (CRT 4)."
        );
    }

    #[tokio::test]
    async fn with_complete_data_the_note_validates() {
        assert!(gateway(sample_data()).validate(&document()).await.is_ok());
    }

    #[tokio::test]
    async fn signing_needs_a_certificate_that_opens() {
        let result = gateway(sample_data())
            .sign(
                &CertificateSecret::new(b"not a pfx".to_vec(), "senha".to_string()),
                NfeEnvironment::Homologation,
                &document(),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
    }

    #[tokio::test]
    async fn signing_refuses_fast_a_certificate_that_asks_for_too_many_iterations() {
        let started = std::time::Instant::now();

        let result = gateway(sample_data())
            .sign(
                &CertificateSecret::new(
                    crate::infra::gateways::pfx::tests::costly_certificate(),
                    crate::infra::gateways::pfx::tests::PASSWORD.to_string(),
                ),
                NfeEnvironment::Homologation,
                &document(),
            )
            .await;

        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
    }

    #[tokio::test]
    async fn a_certificate_that_never_gets_its_turn_is_a_gateway_failure_without_opening() {
        static TAKEN: Semaphore = Semaphore::const_new(0);
        let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let opening = opened.clone();

        let result = within_turn(&TAKEN, Duration::from_millis(10), move || {
            opening.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        })
        .await;

        match result {
            Err(UseCaseError::Gateway { source, .. }) => {
                assert_eq!(source.to_string(), "the certificate openings were busy");
            }
            other => panic!("expected a gateway failure, got {other:?}"),
        }
        assert!(!opened.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(TURN_WAIT, Duration::from_secs(30));
    }

    #[tokio::test]
    async fn certificate_openings_never_run_more_at_once_than_there_are_turns() {
        static TWO: Semaphore = Semaphore::const_new(2);
        let running = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut openings = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let (running, most) = (running.clone(), most.clone());
            openings.spawn(within_turn(&TWO, Duration::from_secs(30), move || {
                let now = running.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                most.fetch_max(now, std::sync::atomic::Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(40));
                running.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }));
        }

        while let Some(opening) = openings.join_next().await {
            assert!(opening.unwrap().is_ok());
        }

        assert!(most.load(std::sync::atomic::Ordering::SeqCst) <= 2);
        assert_eq!(TWO.available_permits(), 2);
    }

    #[tokio::test]
    async fn an_opening_that_panics_is_a_gateway_failure_and_gives_its_turn_back() {
        static ONE: Semaphore = Semaphore::const_new(1);

        let result: Result<(), UseCaseError> = within_turn(&ONE, TURN_WAIT, || {
            if true {
                panic!("the opening stopped");
            }
            Ok(())
        })
        .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(ONE.available_permits(), 1);
    }

    #[tokio::test]
    async fn a_wait_that_ran_out_leaves_the_running_opening_its_turn() {
        static ONE: Semaphore = Semaphore::const_new(1);
        let running = tokio::spawn(within_turn(&ONE, TURN_WAIT, || {
            std::thread::sleep(Duration::from_millis(300));
            Ok(())
        }));
        tokio::time::sleep(Duration::from_millis(50)).await;

        let waiting = within_turn(&ONE, Duration::from_millis(20), || Ok(())).await;
        let finished = running.await.unwrap();
        let later = within_turn(&ONE, Duration::from_secs(5), || Ok(())).await;

        assert!(matches!(waiting, Err(UseCaseError::Gateway { .. })));
        assert!(finished.is_ok());
        assert!(later.is_ok());
        assert_eq!(ONE.available_permits(), 1);
    }

    #[tokio::test]
    async fn the_wait_limit_counts_the_wait_for_a_turn_and_not_the_opening() {
        static ONE: Semaphore = Semaphore::const_new(1);

        let result = within_turn(&ONE, Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_millis(250));
            Ok(())
        })
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn signing_a_certificate_that_panics_fiscal_crypto_is_a_gateway_failure() {
        let result = gateway(sample_data())
            .sign(
                &CertificateSecret::new(
                    crate::infra::gateways::pfx::tests::panicking_certificate(),
                    crate::infra::gateways::pfx::tests::PASSWORD.to_string(),
                ),
                NfeEnvironment::Homologation,
                &document(),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
    }

    fn costly_certificate() -> CertificateSecret {
        CertificateSecret::new(
            crate::infra::gateways::pfx::tests::costly_certificate(),
            crate::infra::gateways::pfx::tests::PASSWORD.to_string(),
        )
    }

    async fn within_two_seconds<T>(work: impl std::future::Future<Output = T>) -> T {
        tokio::time::timeout(std::time::Duration::from_secs(2), work)
            .await
            .expect("the certificate was derived instead of refused")
    }

    #[tokio::test]
    async fn cancelling_refuses_fast_a_certificate_that_asks_for_too_many_iterations() {
        use crate::application::usecases::fixtures::{COMPANY_CNPJ, access_key, document};

        let issuer = document(COMPANY_CNPJ);
        let key = access_key(1);

        let result = within_two_seconds(gateway(sample_data()).cancel(
            &costly_certificate(),
            NfeEnvironment::Homologation,
            CancelRequest {
                issuer_document: &issuer,
                access_key: &key,
                protocol: "135260000000001",
                reason: "Nota emitida com dados incorretos",
            },
        ))
        .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
    }

    #[tokio::test]
    async fn the_sefaz_calls_refuse_fast_a_certificate_that_asks_for_too_many_iterations() {
        use crate::application::usecases::fixtures::access_key;

        let key = access_key(1);
        let signed = format!("<NFe><infNFe Id=\"NFe{}\"></infNFe></NFe>", key.as_str());

        let transmitted = within_two_seconds(gateway(sample_data()).transmit(
            &costly_certificate(),
            NfeEnvironment::Homologation,
            &signed,
        ))
        .await;
        let queried = within_two_seconds(gateway(sample_data()).query(
            &costly_certificate(),
            NfeEnvironment::Homologation,
            &key,
            &signed,
        ))
        .await;

        assert!(matches!(transmitted, Err(UseCaseError::Gateway { .. })));
        assert!(matches!(queried, Err(UseCaseError::Gateway { .. })));
    }

    #[tokio::test]
    async fn renders_the_danfe_off_the_runtime() {
        let pdf = gateway(sample_data())
            .danfe(&crate::infra::gateways::danfe::data::tests::authorized_xml())
            .await
            .unwrap();

        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn finds_the_access_key_and_its_state_in_a_signed_note() {
        let xml =
            "<NFe><infNFe Id=\"NFe41261011222333000181550010000000421123456784\" versao=\"4.00\">";

        let key = key_in(xml).unwrap();

        assert_eq!(key, "41261011222333000181550010000000421123456784");
        assert_eq!(state_of(key).unwrap(), "PR");
        assert!(key_in("<NFe/>").is_none());
        assert!(state_of("99").is_err());
    }

    #[test]
    fn every_state_has_the_services_this_gateway_calls() {
        for state in ["PR", "SP", "MT", "GO", "RS", "MG", "BA"] {
            for service in [
                SefazService::Autorizacao,
                SefazService::ConsultaProtocolo,
                SefazService::RecepcaoEvento,
            ] {
                let address = url(state, NfeEnvironment::Homologation, service).unwrap();
                assert!(address.starts_with("https://"), "{state} {address}");
            }
        }
    }
}
