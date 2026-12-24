use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPix {
    pub key_type: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerBankAccount {
    pub bank_code: String,
    pub branch: String,
    pub number: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerAccountHolder {
    pub name: String,
    pub document: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPaymentAccount {
    pub method: String,
    pub pix: Option<PartnerPix>,
    pub bank_account: Option<PartnerBankAccount>,
    pub holder: Option<PartnerAccountHolder>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerSummary {
    pub name: String,
    pub document: Option<String>,
}

#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;

    async fn types(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<PartnerType>>, UseCaseError>;

    /// The partners the assistant is not shown: employees, former ones included.
    async fn employee_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError>;

    async fn summaries(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, PartnerSummary>, UseCaseError>;

    async fn primary_payment_accounts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, PartnerPaymentAccount>, UseCaseError>;
}
