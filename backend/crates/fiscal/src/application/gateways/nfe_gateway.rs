use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{Address, Document};

use crate::enterprise::entities::number_voiding::NumberRange;
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::invoice::IssueStatus;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;
use crate::enterprise::value_objects::state_registration::StateRegistration;
use crate::enterprise::value_objects::tax_regime::TaxRegime;
use crate::enterprise::value_objects::vehicle::{VehicleRole, VehicleUf};

pub const SERVICE: &str = "sefaz";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeEmitter {
    pub document: Document,
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub state_registration: String,
    pub tax_regime: TaxRegime,
    pub address: Address,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeParty {
    pub document: Document,
    pub name: String,
    pub state_registration: Option<StateRegistration>,
    pub address: Address,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeRecipient {
    pub party: NfeParty,
    pub registration_indicator: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NfeItem {
    pub product_code: String,
    pub description: String,
    pub ncm: String,
    pub unit: String,
    pub cfop: String,
    pub quantity_grams: i64,
    pub unit_price: i64,
    pub unit_price_decimal: String,
    pub value: i64,
    pub taxes: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreightMode {
    ByIssuer,
    ByRecipient,
    NoFreight,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeCarrier {
    pub document: Document,
    pub name: String,
    pub state_registration: Option<StateRegistration>,
    pub address: Option<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeVehicle {
    pub role: VehicleRole,
    pub plate: String,
    pub uf: Option<VehicleUf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeTransport {
    pub mode: FreightMode,
    pub carrier: Option<NfeCarrier>,
    pub vehicles: Vec<NfeVehicle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NfeInstallment {
    pub number: String,
    pub due_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NfeDocument {
    pub environment: NfeEnvironment,
    pub series: i32,
    pub number: i64,
    pub issued_at: DateTime<Utc>,
    pub nature: String,
    pub destination: Destination,
    pub emitter: NfeEmitter,
    pub recipient: NfeRecipient,
    pub items: Vec<NfeItem>,
    pub transport: NfeTransport,
    pub payment_means: PaymentMeans,
    pub installments: Vec<NfeInstallment>,
    pub total: i64,
    pub additional_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedNfe {
    pub xml: String,
    pub access_key: AccessKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SefazReply {
    pub result: IssueStatus,
    pub code: String,
    pub message: String,
    pub reference: Option<String>,
    pub answered_at: DateTime<Utc>,
    pub authorized_xml: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryReply {
    Answered(SefazReply),
    Unknown { code: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelReply {
    pub accepted: bool,
    pub code: String,
    pub message: String,
    pub protocol: Option<String>,
    pub answered_at: DateTime<Utc>,
    pub event_xml: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredCancellation {
    pub code: String,
    pub message: String,
    pub protocol: String,
    pub registered_at: DateTime<Utc>,
    pub event_xml: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancellationStatus {
    Registered(RegisteredCancellation),
    NotCanceled,
}

pub struct CancelRequest<'a> {
    pub issuer_document: &'a Document,
    pub access_key: &'a AccessKey,
    pub protocol: &'a str,
    pub reason: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredCorrection {
    pub code: String,
    pub message: String,
    pub protocol: String,
    pub registered_at: DateTime<Utc>,
    pub event_xml: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CorrectionReply {
    Registered(RegisteredCorrection),
    Refused { code: String, message: String },
    Duplicate { code: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SequenceStatus {
    Registered(RegisteredCorrection),
    Free,
    TakenByAnotherText,
}

pub struct CorrectionRequest<'a> {
    pub issuer_document: &'a Document,
    pub access_key: &'a AccessKey,
    pub protocol: &'a str,
    pub sequence: i16,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredVoiding {
    pub code: String,
    pub message: String,
    pub protocol: String,
    pub registered_at: DateTime<Utc>,
    pub xml: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoidingReply {
    Registered(RegisteredVoiding),
    Refused {
        code: String,
        message: String,
    },
    /// SEFAZ already has these numbers voided and did not say under which protocol.
    Duplicate {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct VoidingRequest<'a> {
    pub issuer_document: &'a Document,
    pub state: &'a str,
    pub year: i16,
    pub range: NumberRange,
    pub reason: &'a str,
}

#[async_trait]
pub trait NfeGateway: Send + Sync {
    async fn validate(&self, document: &NfeDocument) -> Result<(), UseCaseError>;

    async fn sign(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        document: &NfeDocument,
    ) -> Result<SignedNfe, UseCaseError>;

    async fn transmit(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        signed_xml: &str,
    ) -> Result<SefazReply, UseCaseError>;

    async fn query(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        access_key: &AccessKey,
        signed_xml: &str,
    ) -> Result<QueryReply, UseCaseError>;

    async fn cancel(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CancelRequest<'_>,
    ) -> Result<CancelReply, UseCaseError>;

    async fn cancellation_status(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        access_key: &AccessKey,
        protocol: &str,
    ) -> Result<CancellationStatus, UseCaseError>;

    async fn correct(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CorrectionRequest<'_>,
    ) -> Result<CorrectionReply, UseCaseError>;

    async fn correction_status(
        &self,
        certificate: &CertificateSecret,
        environment: NfeEnvironment,
        request: CorrectionRequest<'_>,
    ) -> Result<SequenceStatus, UseCaseError>;

    async fn void_numbers(
        &self,
        certificate: &CertificateSecret,
        request: VoidingRequest<'_>,
    ) -> Result<VoidingReply, UseCaseError>;

    async fn danfe(&self, authorized_xml: &str) -> Result<Vec<u8>, UseCaseError>;
}

pub fn gateway_error(error: impl std::fmt::Display) -> UseCaseError {
    UseCaseError::Gateway {
        service: SERVICE,
        source: error.to_string().into(),
    }
}
