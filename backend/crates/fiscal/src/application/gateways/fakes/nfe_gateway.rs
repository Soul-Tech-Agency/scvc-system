use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use shared_kernel::UseCaseError;
use tokio::sync::Notify;

use crate::application::gateways::nfe_gateway::{
    CancelReply, CancelRequest, CancellationStatus, CorrectionReply, CorrectionRequest,
    NfeDocument, NfeGateway, QueryReply, RegisteredCancellation, RegisteredCorrection,
    RegisteredVoiding, SefazReply, SequenceStatus, SignedNfe, VoidingReply, VoidingRequest,
    gateway_error,
};
use crate::enterprise::entities::number_voiding::NumberRange;
use crate::enterprise::value_objects::access_key::{AccessKey, check_digit};
use crate::enterprise::value_objects::invoice::IssueStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

pub fn access_key_for(number: i64) -> AccessKey {
    let body = format!(
        "4126101122233300018155001{number:09}1{:08}",
        number % 100_000_000
    );
    let digit = check_digit(body.as_bytes());
    AccessKey::new(&format!("{body}{digit}")).unwrap()
}

pub fn reply(result: IssueStatus, code: &str, reference: Option<&str>) -> SefazReply {
    SefazReply {
        result,
        code: code.to_string(),
        message: match result {
            IssueStatus::Authorized => "Autorizado o uso da NF-e",
            IssueStatus::Rejected => "Rejeição: CNPJ do destinatário inválido",
            IssueStatus::Denied => "Uso Denegado: Irregularidade fiscal do destinatário",
            IssueStatus::Processing => "Lote recebido com sucesso",
            IssueStatus::Canceled => "Cancelamento homologado",
            IssueStatus::Voided => "Inutilização de número homologado",
        }
        .to_string(),
        reference: reference.map(str::to_string),
        answered_at: Utc::now(),
        authorized_xml: (result == IssueStatus::Authorized)
            .then(|| "<nfeProc>autorizada</nfeProc>".to_string()),
    }
}

pub fn authorized() -> SefazReply {
    reply(IssueStatus::Authorized, "100", Some("141260000000001"))
}

#[allow(dead_code)]
pub fn registered_cancellation() -> CancellationStatus {
    CancellationStatus::Registered(RegisteredCancellation {
        code: "101".to_string(),
        message: "Cancelamento de NF-e homologado".to_string(),
        protocol: "135260000000077".to_string(),
        registered_at: Utc::now(),
        event_xml: "<procEventoNFe>consultado</procEventoNFe>".to_string(),
    })
}

pub fn registered_correction() -> RegisteredCorrection {
    RegisteredCorrection {
        code: "135".to_string(),
        message: "Evento registrado e vinculado a NF-e".to_string(),
        protocol: "141260000000088".to_string(),
        registered_at: Utc::now(),
        event_xml: "<procEventoNFe>carta</procEventoNFe>".to_string(),
    }
}

pub fn registered_voiding() -> RegisteredVoiding {
    RegisteredVoiding {
        code: "102".to_string(),
        message: "Inutilização de número homologado".to_string(),
        protocol: "141260000000102".to_string(),
        registered_at: Utc::now(),
        xml: "<ProcInutNFe>inutilizada</ProcInutNFe>".to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Validate,
    Sign {
        number: i64,
        recipient: String,
    },
    Transmit,
    Query,
    Cancel {
        reason: String,
    },
    CancellationStatus {
        protocol: String,
    },
    Correct {
        environment: NfeEnvironment,
        sequence: i16,
        text: String,
    },
    CorrectionStatus {
        sequence: i16,
        protocol: String,
    },
    VoidNumbers {
        range: NumberRange,
        year: i16,
        reason: String,
    },
    Danfe,
}

#[derive(Default)]
pub struct Hold {
    asked: Notify,
    answer: Notify,
}

impl Hold {
    pub async fn asked(&self) {
        self.asked.notified().await;
    }

    pub fn answer(&self) {
        self.answer.notify_one();
    }

    async fn keep(&self) {
        self.asked.notify_one();
        self.answer.notified().await;
    }
}

#[derive(Default)]
pub struct FakeNfeGateway {
    calls: Mutex<Vec<Call>>,
    documents: Mutex<Vec<NfeDocument>>,
    signed: Mutex<Vec<NfeDocument>>,
    transmitted: Mutex<Vec<String>>,
    invalid: Option<String>,
    sign_fails: bool,
    transmissions: Mutex<VecDeque<Result<SefazReply, String>>>,
    queries: Mutex<VecDeque<QueryReply>>,
    cancellation: Option<CancelReply>,
    cancellations: Mutex<VecDeque<Result<CancelReply, String>>>,
    cancellation_statuses: Mutex<VecDeque<Result<CancellationStatus, String>>>,
    corrections: Mutex<VecDeque<Result<CorrectionReply, String>>>,
    correction_statuses: Mutex<VecDeque<Result<SequenceStatus, String>>>,
    held_correction: Mutex<Option<Arc<Hold>>>,
    voidings: Mutex<VecDeque<Result<VoidingReply, String>>>,
    held_voiding: Mutex<Option<Arc<Hold>>>,
    danfe_fails: bool,
    held_transmission: Mutex<Option<Arc<Hold>>>,
    held_cancellation: Mutex<Option<Arc<Hold>>>,
    silent_queries: bool,
    yields: bool,
}

impl FakeNfeGateway {
    pub fn hold_next_transmission(&self) -> Arc<Hold> {
        let hold = Arc::new(Hold::default());
        *self.held_transmission.lock().unwrap() = Some(hold.clone());
        hold
    }

    pub fn hold_next_cancellation(&self) -> Arc<Hold> {
        let hold = Arc::new(Hold::default());
        *self.held_cancellation.lock().unwrap() = Some(hold.clone());
        hold
    }

    /// The queries never answer.
    pub fn silent_queries(mut self) -> Self {
        self.silent_queries = true;
        self
    }

    pub fn hold_next_correction(&self) -> Arc<Hold> {
        let hold = Arc::new(Hold::default());
        *self.held_correction.lock().unwrap() = Some(hold.clone());
        hold
    }

    pub fn hold_next_voiding(&self) -> Arc<Hold> {
        let hold = Arc::new(Hold::default());
        *self.held_voiding.lock().unwrap() = Some(hold.clone());
        hold
    }

    pub fn yielding(mut self) -> Self {
        self.yields = true;
        self
    }

    async fn pause(&self) {
        if self.yields {
            tokio::task::yield_now().await;
        }
    }

    pub fn authorizing() -> Self {
        Self::default().transmitting(authorized())
    }

    pub fn transmitting(self, reply: SefazReply) -> Self {
        self.transmissions.lock().unwrap().push_back(Ok(reply));
        self
    }

    pub fn failing_transmission(self) -> Self {
        self.transmissions
            .lock()
            .unwrap()
            .push_back(Err("SEFAZ fora do ar".to_string()));
        self
    }

    pub fn answering_query(self, reply: QueryReply) -> Self {
        self.queries.lock().unwrap().push_back(reply);
        self
    }

    pub fn refusing(mut self, message: &str) -> Self {
        self.invalid = Some(message.to_string());
        self
    }

    pub fn failing_signature(mut self) -> Self {
        self.sign_fails = true;
        self
    }

    pub fn failing_danfe(mut self) -> Self {
        self.danfe_fails = true;
        self
    }

    pub fn canceling(mut self, reply: CancelReply) -> Self {
        self.cancellation = Some(reply);
        self
    }

    pub fn canceling_in_turn(self, reply: CancelReply) -> Self {
        self.cancellations.lock().unwrap().push_back(Ok(reply));
        self
    }

    pub fn failing_cancellation(self) -> Self {
        self.cancellations
            .lock()
            .unwrap()
            .push_back(Err("o tempo de espera da SEFAZ acabou".to_string()));
        self
    }

    pub fn answering_cancellation_status(self, status: CancellationStatus) -> Self {
        self.cancellation_statuses
            .lock()
            .unwrap()
            .push_back(Ok(status));
        self
    }

    pub fn failing_cancellation_status(self) -> Self {
        self.cancellation_statuses
            .lock()
            .unwrap()
            .push_back(Err("SEFAZ fora do ar".to_string()));
        self
    }

    pub fn correcting(self, reply: CorrectionReply) -> Self {
        self.corrections.lock().unwrap().push_back(Ok(reply));
        self
    }

    pub fn failing_correction(self) -> Self {
        self.corrections
            .lock()
            .unwrap()
            .push_back(Err("o tempo de espera da SEFAZ acabou".to_string()));
        self
    }

    pub fn answering_correction_status(self, status: SequenceStatus) -> Self {
        self.correction_statuses
            .lock()
            .unwrap()
            .push_back(Ok(status));
        self
    }

    pub fn failing_correction_status(self) -> Self {
        self.correction_statuses
            .lock()
            .unwrap()
            .push_back(Err("SEFAZ fora do ar".to_string()));
        self
    }

    pub fn voiding(self, reply: VoidingReply) -> Self {
        self.voidings.lock().unwrap().push_back(Ok(reply));
        self
    }

    pub fn failing_voiding(self) -> Self {
        self.voidings
            .lock()
            .unwrap()
            .push_back(Err("o tempo de espera da SEFAZ acabou".to_string()));
        self
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    pub fn documents(&self) -> Vec<NfeDocument> {
        self.documents.lock().unwrap().clone()
    }

    pub fn signed_documents(&self) -> Vec<NfeDocument> {
        self.signed.lock().unwrap().clone()
    }

    pub fn transmitted(&self) -> Vec<String> {
        self.transmitted.lock().unwrap().clone()
    }

    fn record(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl NfeGateway for FakeNfeGateway {
    async fn validate(&self, document: &NfeDocument) -> Result<(), UseCaseError> {
        self.pause().await;
        self.record(Call::Validate);
        self.documents.lock().unwrap().push(document.clone());
        match &self.invalid {
            Some(message) => Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "nfe_data_pending",
                message: message.clone(),
            })),
            None => Ok(()),
        }
    }

    async fn sign(
        &self,
        _certificate: &CertificateSecret,
        _environment: NfeEnvironment,
        document: &NfeDocument,
    ) -> Result<SignedNfe, UseCaseError> {
        self.pause().await;
        self.record(Call::Sign {
            number: document.number,
            recipient: document.recipient.party.name.clone(),
        });
        self.signed.lock().unwrap().push(document.clone());
        if self.sign_fails {
            return Err(gateway_error("não foi possível assinar"));
        }
        Ok(SignedNfe {
            xml: format!("<NFe><nNF>{}</nNF><Signature/></NFe>", document.number),
            access_key: access_key_for(document.number),
        })
    }

    async fn transmit(
        &self,
        _certificate: &CertificateSecret,
        _environment: NfeEnvironment,
        signed_xml: &str,
    ) -> Result<SefazReply, UseCaseError> {
        self.pause().await;
        self.record(Call::Transmit);
        self.transmitted
            .lock()
            .unwrap()
            .push(signed_xml.to_string());
        let held = self.held_transmission.lock().unwrap().take();
        if let Some(hold) = held {
            hold.keep().await;
        }
        match self.transmissions.lock().unwrap().pop_front() {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(message)) => Err(gateway_error(message)),
            None => Ok(authorized()),
        }
    }

    async fn query(
        &self,
        _certificate: &CertificateSecret,
        _environment: NfeEnvironment,
        _access_key: &AccessKey,
        _signed_xml: &str,
    ) -> Result<QueryReply, UseCaseError> {
        self.pause().await;
        self.record(Call::Query);
        if self.silent_queries {
            std::future::pending::<()>().await;
        }
        Ok(self
            .queries
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| QueryReply::Answered(authorized())))
    }

    async fn cancel(
        &self,
        _certificate: &CertificateSecret,
        _environment: NfeEnvironment,
        request: CancelRequest<'_>,
    ) -> Result<CancelReply, UseCaseError> {
        self.pause().await;
        self.record(Call::Cancel {
            reason: request.reason.to_string(),
        });
        let queued = self.cancellations.lock().unwrap().pop_front();
        let held = self.held_cancellation.lock().unwrap().take();
        if let Some(hold) = held {
            hold.keep().await;
        }
        match queued {
            Some(Ok(reply)) => return Ok(reply),
            Some(Err(message)) => return Err(gateway_error(message)),
            None => {}
        }
        Ok(self.cancellation.clone().unwrap_or_else(|| CancelReply {
            accepted: true,
            code: "135".to_string(),
            message: "Evento registrado e vinculado a NF-e".to_string(),
            protocol: Some("135260000000009".to_string()),
            answered_at: Utc::now(),
            event_xml: Some("<procEventoNFe/>".to_string()),
        }))
    }

    async fn cancellation_status(
        &self,
        _certificate: &CertificateSecret,
        _environment: NfeEnvironment,
        _access_key: &AccessKey,
        protocol: &str,
    ) -> Result<CancellationStatus, UseCaseError> {
        self.pause().await;
        self.record(Call::CancellationStatus {
            protocol: protocol.to_string(),
        });
        match self.cancellation_statuses.lock().unwrap().pop_front() {
            Some(Ok(status)) => Ok(status),
            Some(Err(message)) => Err(gateway_error(message)),
            None => Ok(CancellationStatus::NotCanceled),
        }
    }

    async fn correct(
        &self,
        _certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CorrectionRequest<'_>,
    ) -> Result<CorrectionReply, UseCaseError> {
        self.pause().await;
        self.record(Call::Correct {
            environment,
            sequence: request.sequence,
            text: request.text.to_string(),
        });
        let queued = self.corrections.lock().unwrap().pop_front();
        let held = self.held_correction.lock().unwrap().take();
        if let Some(hold) = held {
            hold.keep().await;
        }
        match queued {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(message)) => Err(gateway_error(message)),
            None => Ok(CorrectionReply::Registered(registered_correction())),
        }
    }

    async fn correction_status(
        &self,
        _certificate: &CertificateSecret,
        _environment: NfeEnvironment,
        request: CorrectionRequest<'_>,
    ) -> Result<SequenceStatus, UseCaseError> {
        self.pause().await;
        self.record(Call::CorrectionStatus {
            sequence: request.sequence,
            protocol: request.protocol.to_string(),
        });
        if self.silent_queries {
            std::future::pending::<()>().await;
        }
        match self.correction_statuses.lock().unwrap().pop_front() {
            Some(Ok(status)) => Ok(status),
            Some(Err(message)) => Err(gateway_error(message)),
            None => Ok(SequenceStatus::Free),
        }
    }

    async fn void_numbers(
        &self,
        _certificate: &CertificateSecret,
        request: VoidingRequest<'_>,
    ) -> Result<VoidingReply, UseCaseError> {
        self.pause().await;
        self.record(Call::VoidNumbers {
            range: request.range,
            year: request.year,
            reason: request.reason.to_string(),
        });
        let queued = self.voidings.lock().unwrap().pop_front();
        let held = self.held_voiding.lock().unwrap().take();
        if let Some(hold) = held {
            hold.keep().await;
        }
        match queued {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(message)) => Err(gateway_error(message)),
            None => Ok(VoidingReply::Registered(registered_voiding())),
        }
    }

    async fn danfe(&self, _authorized_xml: &str) -> Result<Vec<u8>, UseCaseError> {
        self.pause().await;
        self.record(Call::Danfe);
        if self.danfe_fails {
            return Err(gateway_error("falha no DANFE"));
        }
        Ok(b"%PDF-danfe".to_vec())
    }
}
