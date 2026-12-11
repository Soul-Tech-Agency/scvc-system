use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::CompanyRole;
use uuid::Uuid;

use crate::enterprise::value_objects::invoice::OperationKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreightTerms {
    Cif,
    Fob,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleItemInfo {
    pub quantity: i64,
    pub price_per_sack: i64,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallmentInfo {
    pub due_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreightInfo {
    pub terms: FreightTerms,
    pub carrier_id: Uuid,
}

pub const PRICED: &str = "priced";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleInfo {
    pub id: Uuid,
    pub buyer_id: Option<Uuid>,
    pub product_id: Uuid,
    pub quantity: i64,
    pub sold_on: NaiveDate,
    pub ticket_id: Option<Uuid>,
    pub status: String,
    pub fully_priced: bool,
    pub items: Vec<SaleItemInfo>,
    pub value: i64,
    pub installments: Vec<InstallmentInfo>,
    pub freight: Option<FreightInfo>,
    pub contract_buyer_ids: Vec<Uuid>,
    pub version: i64,
}

impl SaleInfo {
    pub fn is_priced(&self) -> bool {
        self.status == PRICED && self.fully_priced && !self.items.is_empty()
    }

    pub fn is_priced_part(&self) -> bool {
        !matches!(self.status.as_str(), "canceled" | "reverted")
            && self.fully_priced
            && !self.items.is_empty()
    }

    pub fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            PRICED => "com preço parcial",
            "pending" => "sem preço",
            "canceled" => "cancelada",
            "reverted" => "estornada",
            _ => "em uma situação que não permite a nota",
        }
    }
}

pub const MAX_MATCHES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visibility {
    pub titles: bool,
    pub payroll: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchQuery {
    pub partner_id: Uuid,
    pub total: i64,
    pub role: CompanyRole,
    pub issued_on: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationRef {
    pub kind: OperationKind,
    pub id: Uuid,
    pub date: NaiveDate,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationMatch {
    pub query: usize,
    pub operation: OperationRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleKind {
    Payable,
    Receivable,
}

impl TitleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TitleKind::Payable => "payable",
            TitleKind::Receivable => "receivable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleRef {
    pub id: Uuid,
    pub kind: TitleKind,
    pub description: String,
    pub payroll: bool,
}

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn sales(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<SaleInfo>, UseCaseError>;

    async fn sale_part(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
        contract_id: Option<Uuid>,
    ) -> Result<Option<SaleInfo>, UseCaseError>;

    async fn operation_ids(
        &self,
        company_id: Uuid,
        kind: OperationKind,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn matching_operations(
        &self,
        company_id: Uuid,
        queries: &[MatchQuery],
        visibility: Visibility,
    ) -> Result<Vec<OperationMatch>, UseCaseError>;

    async fn title_by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<TitleRef>, UseCaseError>;

    async fn payroll_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;
}
