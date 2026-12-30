use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use fiscal_core::FiscalError;
use fiscal_core::state_codes::get_state_by_code;
use fiscal_crypto::certificate::{sign_event_xml, sign_inutilizacao_xml, sign_xml};
use fiscal_sefaz::request_builders::{
    build_autorizacao_request, build_cancela_request, build_cce_request, build_consulta_request,
    build_inutilizacao_request,
};
use fiscal_sefaz::services::SefazService;
use fiscal_sefaz::urls::get_sefaz_url;
use shared_kernel::{DomainError, UseCaseError};
use tokio::sync::Semaphore;

use super::nfe_xml::{BuildError, build, engine_detail, environment as sefaz_environment};
use super::pfx::Interrupted;
use super::sefaz_client::SefazClient;
use super::{danfe, icp_brasil, pfx, sefaz_answers, sefaz_corrections, sefaz_voidings};
use crate::application::gateways::nfe_gateway::{
    CancelReply, CancelRequest, CancellationStatus, CorrectionReply, CorrectionRequest,
    NfeDocument, NfeGateway, QueryReply, SefazReply, SequenceStatus, SignedNfe, VoidingReply,
    VoidingRequest, gateway_error,
};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;
use crate::enterprise::value_objects::technical_supplier::{SupplierGroup, TechnicalSupplier};

const NFE_MODEL: &str = "55";
const TURN_WAIT: Duration = Duration::from_secs(30);

pub struct FiscalCrateGateway {
    client: SefazClient,
    supplier: TechnicalSupplier,
}

async fn blocking<T, F>(work: F) -> Result<T, UseCaseError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, UseCaseError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| gateway_error("the work on the note stopped"))?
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
        Err(Interrupted::Stopped) => Err(gateway_error("the work with the certificate stopped")),
    }
}

fn open(certificate: &CertificateSecret) -> Result<pfx::OpenedCertificate, UseCaseError> {
    pfx::open(certificate.pfx(), certificate.password())
        .map_err(|_| gateway_error("the A1 certificate does not open"))
}

fn engine_failed(error: FiscalError) -> UseCaseError {
    gateway_error(engine_detail(&error))
}

const NOT_BUILDABLE: &str = "Não foi possível montar a nota com estes dados.";

fn not_buildable(error: BuildError) -> UseCaseError {
    let (code, message) = match error {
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

/// The signature is made over the text as written, and it is checked over its canonical
/// form, where only these three are escaped.
fn signed_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The note's texts leave the engine with their quotes as entities, and the signature is
/// checked over the canonical form, where a text has them as they are. Attributes keep theirs.
fn canonical_quotes(xml: &str) -> String {
    xml.split_inclusive('>')
        .map(|piece| {
            let (text, tag) = piece.split_at(piece.find('<').unwrap_or(piece.len()));
            text.replace("&quot;", "\"").replace("&apos;", "'") + tag
        })
        .collect()
}

fn signed_event(
    certificate: &CertificateSecret,
    unsigned: String,
) -> impl FnOnce() -> Result<String, UseCaseError> + Send + use<> {
    let identity = certificate.clone();
    move || {
        let data = open(&identity)?;
        sign_event_xml(&unsigned, &data.private_key, &data.certificate).map_err(engine_failed)
    }
}

fn cancellation_event(environment: NfeEnvironment, request: &CancelRequest<'_>) -> String {
    build_cancela_request(
        request.access_key.as_str(),
        request.protocol,
        &signed_text(request.reason),
        1,
        sefaz_environment(environment),
        request.issuer_document.as_str(),
    )
}

fn correction_event(environment: NfeEnvironment, request: &CorrectionRequest<'_>) -> String {
    build_cce_request(
        request.access_key.as_str(),
        &signed_text(request.text),
        request.sequence.unsigned_abs().into(),
        sefaz_environment(environment),
        request.issuer_document.as_str(),
    )
}

fn unsigned_voiding(request: &VoidingRequest<'_>) -> Result<String, UseCaseError> {
    let part = |value: i64| u32::try_from(value).map_err(gateway_error);
    Ok(build_inutilizacao_request(
        (request.year % 100).unsigned_abs(),
        request.issuer_document.as_str(),
        NFE_MODEL,
        part(request.range.series.into())?,
        part(request.range.first)?,
        part(request.range.last)?,
        &signed_text(request.reason),
        sefaz_environment(request.range.environment),
        request.state,
    ))
}

impl FiscalCrateGateway {
    pub fn new(supplier: TechnicalSupplier) -> Result<Self, String> {
        let roots = icp_brasil::bundled()?;
        Ok(Self {
            client: SefazClient::new(roots).map_err(|error| error.to_string())?,
            supplier,
        })
    }

    fn supplier_of(&self, document: &NfeDocument) -> Result<Option<SupplierGroup>, UseCaseError> {
        Ok(self
            .supplier
            .group_for(document.emitter.address.state(), document.environment)?)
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
        document.environment.require_open()?;
        let supplier = self.supplier_of(document)?;
        let document = document.clone();
        blocking(move || {
            build(&document, supplier.as_ref())
                .map(|_| ())
                .map_err(not_buildable)
        })
        .await
    }

    async fn sign(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        document: &NfeDocument,
    ) -> Result<SignedNfe, UseCaseError> {
        environment.require_open()?;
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
        let supplier = self.supplier_of(document)?;
        let document = document.clone();
        let certificate = certificate.clone();
        opening(move || {
            let built = build(&document, supplier.as_ref()).map_err(not_buildable)?;
            let identity = open(&certificate)?;
            let xml = canonical_quotes(built.xml());
            Ok(SignedNfe {
                xml: sign_xml(&xml, &identity.private_key, &identity.certificate)
                    .map_err(engine_failed)?,
                access_key: AccessKey::new(built.access_key())?,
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
        environment.require_open()?;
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
        let signed = opening(signed_event(
            certificate,
            cancellation_event(environment, &request),
        ))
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

    async fn correct(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CorrectionRequest<'_>,
    ) -> Result<CorrectionReply, UseCaseError> {
        let state = state_of(request.access_key.as_str())?;
        let signed = opening(signed_event(
            certificate,
            correction_event(environment, &request),
        ))
        .await?;
        let raw = self
            .post(
                certificate,
                url(state, environment, SefazService::RecepcaoEvento)?,
                SefazService::RecepcaoEvento,
                signed.clone(),
            )
            .await?;
        sefaz_corrections::correction(&raw, &signed, Utc::now()).map_err(gateway_error)
    }

    async fn correction_status(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CorrectionRequest<'_>,
    ) -> Result<SequenceStatus, UseCaseError> {
        let access_key = request.access_key.as_str();
        let state = state_of(access_key)?;
        let raw = self
            .post(
                certificate,
                url(state, environment, SefazService::ConsultaProtocolo)?,
                SefazService::ConsultaProtocolo,
                build_consulta_request(access_key, sefaz_environment(environment)),
            )
            .await?;
        sefaz_corrections::correction_status(&raw, &request, Utc::now()).map_err(gateway_error)
    }

    async fn void_numbers(
        &self,
        certificate: &CertificateSecret,
        request: VoidingRequest<'_>,
    ) -> Result<VoidingReply, UseCaseError> {
        request.range.environment.require_open()?;
        let url = url(
            request.state,
            request.range.environment,
            SefazService::Inutilizacao,
        )?;
        let unsigned = unsigned_voiding(&request)?;
        let identity = certificate.clone();
        let signed = opening(move || {
            let data = open(&identity)?;
            sign_inutilizacao_xml(&unsigned, &data.private_key, &data.certificate)
                .map_err(engine_failed)
        })
        .await?;
        let raw = self
            .post(certificate, url, SefazService::Inutilizacao, signed.clone())
            .await?;
        sefaz_voidings::voiding(&raw, &signed, Utc::now()).map_err(gateway_error)
    }

    async fn danfe(&self, authorized_xml: &str) -> Result<Vec<u8>, UseCaseError> {
        let xml = authorized_xml.to_string();
        blocking(move || danfe::render(&xml).map_err(gateway_error)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::technical_supplier::SupplierField;
    use crate::enterprise::value_objects::technical_supplier::tests::{configured, with};
    use crate::infra::gateways::nfe_xml::tests::{code_hash, document, sixty_five_thousand, taxed};

    fn gateway() -> FiscalCrateGateway {
        FiscalCrateGateway {
            client: SefazClient::new(vec![reqwest::Certificate::from_der(&[0x30, 0x00]).unwrap()])
                .unwrap(),
            supplier: configured(),
        }
    }

    fn canonical(node: roxmltree::Node<'_, '_>, namespace: Option<&str>) -> String {
        if let Some(text) = node.text().filter(|_| node.is_text()) {
            return signed_text(text);
        }
        let name = node.tag_name();
        let declared = if name.namespace() == namespace {
            String::new()
        } else {
            format!(" xmlns=\"{}\"", name.namespace().unwrap_or_default())
        };
        let mut attributes: Vec<String> = node
            .attributes()
            .map(|attribute| format!(" {}=\"{}\"", attribute.name(), attribute.value()))
            .collect();
        attributes.sort();
        let children: String = node
            .children()
            .map(|child| canonical(child, name.namespace()))
            .collect();
        format!(
            "<{0}{declared}{1}>{children}</{0}>",
            name.name(),
            attributes.concat()
        )
    }

    pub(crate) fn assert_signed_as_read(signed: &str, element: &str) {
        use sha1::{Digest, Sha1};
        use x509_cert::der::pem::{LineEnding, encode_string};

        let document = roxmltree::Document::parse(signed).unwrap();
        let find = |name: &str| {
            document
                .descendants()
                .find(|node| node.tag_name().name() == name)
                .unwrap()
        };
        let digest = Sha1::digest(canonical(find(element), None).as_bytes());
        let armored = encode_string("SHA", LineEnding::LF, &digest).unwrap();

        assert_eq!(
            find("DigestValue").text(),
            armored.lines().nth(1),
            "{signed}"
        );
    }

    #[test]
    fn the_signature_of_a_free_text_matches_the_text_the_reader_finds() {
        use crate::enterprise::entities::number_voiding::NumberRange;
        use shared_kernel::value_objects::Document;

        let certificate = CertificateSecret::new(
            pfx::tests::real_file_bytes().remove(0),
            pfx::tests::PASSWORD.to_string(),
        );
        let issuer = Document::new("11222333000181").unwrap();
        let key = AccessKey::new("41261011222333000181550010000000421123456780").unwrap();
        for text in [
            "Transportadora correta: Silva e Filhos",
            "Silva & Filhos <matriz>",
            "Rua Joana d'Arc, 100",
            "Milho \"tipo 1\" ensacado",
            "Correção: ç ã é º &quot;",
        ] {
            let correction = correction_event(
                NfeEnvironment::Homologation,
                &CorrectionRequest {
                    issuer_document: &issuer,
                    access_key: &key,
                    protocol: "141260000000001",
                    sequence: 1,
                    text,
                },
            );
            let cancellation = cancellation_event(
                NfeEnvironment::Homologation,
                &CancelRequest {
                    issuer_document: &issuer,
                    access_key: &key,
                    protocol: "141260000000001",
                    reason: text,
                },
            );
            let data = open(&certificate).unwrap();
            let voiding = unsigned_voiding(&VoidingRequest {
                issuer_document: &issuer,
                state: "PR",
                year: 2026,
                range: NumberRange {
                    environment: NfeEnvironment::Homologation,
                    series: 1,
                    first: 42,
                    last: 45,
                },
                reason: text,
            })
            .unwrap();
            for (signed, element, field) in [
                (
                    signed_event(&certificate, correction)().unwrap(),
                    "infEvento",
                    "xCorrecao",
                ),
                (
                    signed_event(&certificate, cancellation)().unwrap(),
                    "infEvento",
                    "xJust",
                ),
                (
                    sign_inutilizacao_xml(&voiding, &data.private_key, &data.certificate).unwrap(),
                    "infInut",
                    "xJust",
                ),
            ] {
                assert_signed_as_read(&signed, element);
                let read = roxmltree::Document::parse(&signed).unwrap();
                assert_eq!(sefaz_answers::text_of(read.root(), field), Some(text));
            }
        }
    }

    #[test]
    fn only_the_quotes_of_a_text_are_written_as_they_are() {
        for (engine, canonical) in [
            (
                "<a>Sant&apos;Ana &quot;1&quot;</a>",
                "<a>Sant'Ana \"1\"</a>",
            ),
            (
                "<a b=\"&quot;x&apos;\">d&apos;Arc</a>",
                "<a b=\"&quot;x&apos;\">d'Arc</a>",
            ),
            (
                "<a>&amp;quot; &amp;apos; &amp; &lt; &gt;</a>",
                "<a>&amp;quot; &amp;apos; &amp; &lt; &gt;</a>",
            ),
        ] {
            assert_eq!(canonical_quotes(engine), canonical);
        }
        let without_quotes = build(&document(), None).unwrap();
        assert_eq!(canonical_quotes(without_quotes.xml()), without_quotes.xml());
    }

    #[tokio::test]
    async fn the_signature_of_a_note_matches_the_texts_the_reader_finds() {
        const NAME: &str = "Sant'Ana \"Matriz\" & Filhos <PR>";
        const TYPED_ENTITY: &str = "Lote d'água \"A\" &quot; & < 5 > 3";
        let gateway = FiscalCrateGateway {
            supplier: with(SupplierField::Contact, Some(NAME)).0,
            ..gateway()
        };
        let certificate = CertificateSecret::new(
            pfx::tests::real_file_bytes().remove(0),
            pfx::tests::PASSWORD.to_string(),
        );
        let mut quoted = document();
        quoted.emitter.legal_name = NAME.to_string();
        quoted.items[0].description = NAME.to_string();
        quoted.transport.carrier.as_mut().unwrap().name = NAME.to_string();
        quoted.additional_info = Some(TYPED_ENTITY.to_string());

        for note in [document(), quoted] {
            let signed = gateway
                .sign(&certificate, NfeEnvironment::Homologation, &note)
                .await
                .unwrap()
                .xml;

            assert_signed_as_read(&signed, "infNFe");
            let read = roxmltree::Document::parse(&signed).unwrap();
            let texts = |name: &str| -> Vec<&str> {
                read.descendants()
                    .filter(|node| node.tag_name().name() == name)
                    .filter_map(|node| node.text())
                    .collect()
            };
            assert_eq!(texts("xContato"), [NAME]);
            assert_eq!(texts("xProd"), [note.items[0].description.as_str()]);
            assert_eq!(texts("infCpl"), [note.additional_info.as_deref().unwrap()]);
            assert_eq!(
                texts("xNome"),
                [
                    note.emitter.legal_name.as_str(),
                    note.recipient.party.name.as_str(),
                    note.transport.carrier.as_ref().unwrap().name.as_str(),
                ]
            );
        }
    }

    fn rule_of(result: Result<(), UseCaseError>) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn the_signature_covers_the_price_and_the_taxes_written_after_the_build() {
        let certificate = CertificateSecret::new(
            pfx::tests::real_file_bytes().remove(0),
            pfx::tests::PASSWORD.to_string(),
        );
        let mut note = sixty_five_thousand();
        note.items[0].taxes = taxed();

        let signed = gateway()
            .sign(&certificate, NfeEnvironment::Homologation, &note)
            .await
            .unwrap();

        assert_signed_as_read(&signed.xml, "infNFe");
        let read = roxmltree::Document::parse(&signed.xml).unwrap();
        for (field, expected) in [
            ("vUnCom", "2.1666666667"),
            ("vUnTrib", "2.1666666667"),
            ("vICMSDif", "3900.00"),
            ("vNF", "65000.00"),
        ] {
            assert_eq!(
                sefaz_answers::text_of(read.root(), field),
                Some(expected),
                "{field}"
            );
        }
        assert_eq!(key_in(&signed.xml), Some(signed.access_key.as_str()));
    }

    #[tokio::test]
    async fn production_is_never_validated_signed_transmitted_or_voided() {
        use crate::enterprise::entities::number_voiding::NumberRange;
        use crate::enterprise::value_objects::nfe_environment::PRODUCTION_CLOSED;
        use shared_kernel::value_objects::Document;

        let issuer = Document::new("11222333000181").unwrap();
        let mut production = document();
        production.environment = NfeEnvironment::Production;
        let certificate = CertificateSecret::new(
            pfx::tests::real_file_bytes().remove(0),
            pfx::tests::PASSWORD.to_string(),
        );

        let refused = [
            gateway().validate(&production).await,
            gateway()
                .sign(&certificate, NfeEnvironment::Production, &production)
                .await
                .map(|_| ()),
            gateway()
                .transmit(&certificate, NfeEnvironment::Production, "<NFe/>")
                .await
                .map(|_| ()),
            gateway()
                .void_numbers(
                    &certificate,
                    VoidingRequest {
                        issuer_document: &issuer,
                        state: "PR",
                        year: 2026,
                        range: NumberRange {
                            environment: NfeEnvironment::Production,
                            series: 1,
                            first: 42,
                            last: 45,
                        },
                        reason: "Numeração pulada pelo sistema",
                    },
                )
                .await
                .map(|_| ()),
        ];

        for result in refused {
            assert_eq!(
                rule_of(result),
                ("production_issuing_closed", PRODUCTION_CLOSED.to_string())
            );
        }
    }

    #[tokio::test]
    async fn no_failure_carries_the_suppliers_code_the_certificate_or_its_key() {
        let certificate = CertificateSecret::new(
            pfx::tests::real_file_bytes().remove(0),
            pfx::tests::PASSWORD.to_string(),
        );
        let opened = open(&certificate).unwrap();
        let group = configured()
            .group_for("PR", NfeEnvironment::Homologation)
            .unwrap()
            .unwrap();
        let secrets = [
            group.code.expose(),
            opened.certificate.as_str(),
            opened.private_key.as_str(),
            certificate.password(),
        ];
        let all = secrets.join(" ");
        let text = || all.clone();
        let panicking =
            |message: String| move || -> Result<(), UseCaseError> { panic!("{message}") };
        let mut failures: Vec<UseCaseError> = [
            FiscalError::InvalidTaxData(text()),
            FiscalError::UnsupportedIcmsCst(text()),
            FiscalError::UnsupportedIcmsCsosn(text()),
            FiscalError::MissingRequiredField { field: text() },
            FiscalError::InvalidGtin(text()),
            FiscalError::XmlGeneration(text()),
            FiscalError::XmlParsing(text()),
            FiscalError::Certificate(text()),
            FiscalError::InvalidStateCode(text()),
            FiscalError::Contingency(text()),
            FiscalError::WrongDocument(text()),
            FiscalError::ConfigValidation(text()),
        ]
        .into_iter()
        .map(engine_failed)
        .collect();
        failures.push(blocking(panicking(text())).await.unwrap_err());
        failures.push(opening(panicking(text())).await.unwrap_err());

        for failure in failures {
            let UseCaseError::Gateway { source, .. } = failure else {
                panic!("expected a gateway failure");
            };
            let logged = format!("{source} {source:?}");
            assert!(
                secrets.iter().all(|secret| !logged.contains(secret)),
                "a secret would be logged"
            );
        }
    }

    #[tokio::test]
    async fn a_text_over_an_nfe_limit_is_refused_with_its_own_message() {
        let mut long = document();
        long.items[0].description = "M".repeat(121);

        let (code, message) = rule_of(gateway().validate(&long).await);

        assert_eq!(code, "nfe_not_buildable");
        assert!(message.starts_with("O nome do produto passa de 120 caracteres"));
    }

    #[tokio::test]
    async fn what_the_engine_cannot_build_is_told_in_portuguese_without_its_details() {
        let mut series_too_long = document();
        series_too_long.series = 1_000;

        let (code, message) = rule_of(gateway().validate(&series_too_long).await);

        assert_eq!(code, "nfe_not_buildable");
        assert_eq!(message, NOT_BUILDABLE);
    }

    #[tokio::test]
    async fn the_mei_regime_is_refused_with_a_portuguese_message() {
        let mut mei = document();
        mei.emitter.tax_regime = crate::enterprise::value_objects::tax_regime::TaxRegime::Mei;

        let (code, message) = rule_of(gateway().validate(&mei).await);

        assert_eq!(code, "nfe_not_buildable");
        assert_eq!(
            message,
            "O motor de NF-e ainda não emite pelo regime MEI (CRT 4)."
        );
    }

    #[tokio::test]
    async fn with_complete_data_the_note_validates() {
        assert!(gateway().validate(&document()).await.is_ok());
    }

    #[tokio::test]
    async fn without_the_suppliers_code_only_a_note_of_parana_is_refused() {
        let unconfigured = FiscalCrateGateway {
            supplier: TechnicalSupplier::default(),
            ..gateway()
        };
        let mut sao_paulo = document();
        sao_paulo.emitter.address = crate::application::usecases::fixtures::address("SP");

        let validated = unconfigured.validate(&document()).await;
        let signed = unconfigured
            .sign(
                &CertificateSecret::new(b"not a pfx".to_vec(), "senha".to_string()),
                NfeEnvironment::Homologation,
                &document(),
            )
            .await
            .map(|_| ());

        for refused in [validated, signed] {
            let (code, message) = rule_of(refused);
            assert_eq!(code, "nfe_not_buildable");
            assert_eq!(
                message,
                "A Receita do Paraná exige o código do responsável técnico (CSRT), e ele ainda não foi configurado neste sistema. Fale com o suporte."
            );
        }
        assert!(unconfigured.validate(&sao_paulo).await.is_ok());
    }

    #[tokio::test]
    async fn a_note_signed_again_has_a_new_key_and_the_hash_of_that_key() {
        let certificate = CertificateSecret::new(
            pfx::tests::real_file_bytes().remove(0),
            pfx::tests::PASSWORD.to_string(),
        );
        let group = configured()
            .group_for("PR", NfeEnvironment::Homologation)
            .unwrap()
            .unwrap();
        let mut keys = Vec::new();
        for number in [42, 43] {
            let mut note = document();
            note.number = number;

            let signed = gateway()
                .sign(&certificate, NfeEnvironment::Homologation, &note)
                .await
                .unwrap();

            let key = signed.access_key.as_str().to_string();
            let hash = code_hash(group.code.expose(), &key);
            assert!(signed.xml.contains(&format!(
                "<hashCSRT>{hash}</hashCSRT></infRespTec></infNFe>"
            )));
            assert!(!signed.xml.contains(group.code.expose()));
            keys.push(key);
        }
        assert_ne!(keys[0], keys[1]);
    }

    #[tokio::test]
    async fn signing_needs_a_certificate_that_opens() {
        let result = gateway()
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

        let result = gateway()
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
        let result = gateway()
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

        let result = within_two_seconds(gateway().cancel(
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

        let transmitted = within_two_seconds(gateway().transmit(
            &costly_certificate(),
            NfeEnvironment::Homologation,
            &signed,
        ))
        .await;
        let queried = within_two_seconds(gateway().query(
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
        let pdf = gateway()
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
