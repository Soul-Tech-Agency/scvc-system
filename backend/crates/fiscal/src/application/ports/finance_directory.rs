use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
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
}

impl SaleInfo {
    pub fn is_priced(&self) -> bool {
        self.status == PRICED && self.fully_priced && !self.items.is_empty()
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

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn sales(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<SaleInfo>, UseCaseError>;

    async fn operation_ids(
        &self,
        company_id: Uuid,
        kind: OperationKind,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;
}
