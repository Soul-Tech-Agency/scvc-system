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
    pub version: i64,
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

/// The purchase a received note has: the one opened from it, or the one it was linked to by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseRef {
    pub id: Uuid,
    pub purchased_on: NaiveDate,
    pub status: String,
    pub opened_from_note: bool,
}

impl PurchaseRef {
    /// A canceled purchase lets its note go; one undone with a payment still on its bill doesn't.
    pub fn holds_its_note(&self) -> bool {
        self.status != "canceled"
    }

    /// For a purchase of supplies: one undone, `canceled` or `reverted`, left the stock.
    pub fn puts_supplies_in_stock(&self) -> bool {
        self.status == "registered"
    }
}

#[async_trait]
pub trait FinanceDirectory: Send + Sync {
    async fn sales(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<SaleInfo>, UseCaseError>;

    /// Takes the sale at the `version` read, so that a change begun before this is refused; false
    /// when the sale already changed.
    async fn claim_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
        version: i64,
    ) -> Result<bool, UseCaseError>;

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

    /// The purchase opened from the note, while it holds it, before `linked`, the one the note is
    /// linked to.
    async fn purchase_of_note(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Result<Option<PurchaseRef>, UseCaseError>;

    /// `purchase_of_note`, for the purchases of supplies (#184).
    async fn input_purchase_of_note(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Result<Option<PurchaseRef>, UseCaseError>;

    async fn payroll_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;
}
