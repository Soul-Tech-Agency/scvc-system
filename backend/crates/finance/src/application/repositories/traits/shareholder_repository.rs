use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;

pub const LIVE_MARK_KEY: &str = "shareholder_bill_marks_live_title_key";

pub const TITLE_HAS_SHAREHOLDER_MARK: &str = "finance.title_has_shareholder_mark";

#[derive(Debug, Clone, Default)]
pub struct ShareholderChanges {
    pub reference_prices: Vec<ShareholderReferencePrice>,
    pub bill_marks: Vec<Stored<ShareholderBillMark>>,
    pub farm_choices: Vec<FarmChoiceChange>,
}

/// The sócio an owner chose for a farm (SOC-P7). It may outlive the sócio's place on the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmChoice {
    pub farm_company_id: Uuid,
    pub partner_id: Uuid,
    pub linked_by: Uuid,
    pub linked_at: DateTime<Utc>,
}

/// Written only while the stored choice is still `seen`; otherwise a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmChoiceChange {
    pub company_id: Uuid,
    pub farm_company_id: Uuid,
    pub seen: Option<Uuid>,
    /// `None` takes the choice away.
    pub partner_id: Option<Uuid>,
    pub linked_by: Uuid,
    pub linked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseBreakdown {
    pub purchase_id: Uuid,
    pub occurred_on: NaiveDate,
    pub gross_value: i128,
    pub withheld: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleLine {
    pub title_id: Uuid,
    pub partner_id: Uuid,
    pub description: String,
    pub origin: TitleOriginKind,
    pub category_name: Option<String>,
    /// Of a payroll title, by its category of now.
    pub payroll: bool,
    pub next_due_on: Option<NaiveDate>,
    pub amount: i128,
    /// Without what a reversal took back, which is `reversed_amount`.
    pub settled_amount: i128,
    /// The part of `settled_amount` settled by an encontro de contas.
    pub encontro_amount: i128,
    pub reversed_amount: i128,
    pub open_amount: i128,
    pub purchase: Option<PurchaseBreakdown>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidBillLine {
    pub mark_id: Uuid,
    pub title_id: Uuid,
    pub partner_id: Uuid,
    pub payee_id: Option<Uuid>,
    pub description: String,
    /// Of a payroll title, by its category of now.
    pub payroll: bool,
    pub last_settled_on: Option<NaiveDate>,
    pub paid_amount: i128,
    pub marked_by: Uuid,
    pub marked_at: DateTime<Utc>,
}

/// What is left of what was advanced to the sócio on one purchase contract, open or closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceLine {
    pub contract_id: Option<Uuid>,
    pub contract_number: Option<String>,
    pub closed: bool,
    pub balance: i128,
}

/// The money paid on a bill of an undone operation, to be returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnLine {
    pub title_id: Uuid,
    pub description: String,
    /// Of a payroll title, by its category of now.
    pub payroll: bool,
    pub last_settled_on: NaiveDate,
    pub amount: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines<T> {
    pub items: Vec<T>,
    pub count: i64,
    pub total: i128,
}

impl<T> Default for Lines<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            count: 0,
            total: 0,
        }
    }
}

impl<T> Lines<T> {
    pub fn truncated(&self) -> bool {
        usize::try_from(self.count).map_or(true, |count| count > self.items.len())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartnerLines {
    pub open_payables: Lines<TitleLine>,
    pub open_receivables: Lines<TitleLine>,
    pub paid_bills: Lines<PaidBillLine>,
    pub advances: Lines<AdvanceLine>,
    /// What he paid of undone operations, and what was paid to him.
    pub returns_to_him: Lines<ReturnLine>,
    pub returns_from_him: Lines<ReturnLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PositionSnapshot {
    pub shareholder_ids: Vec<Uuid>,
    pub lines: HashMap<Uuid, PartnerLines>,
    pub prices: Vec<ShareholderReferencePrice>,
}

impl PositionSnapshot {
    pub fn lines_of(&self, partner_id: Uuid) -> PartnerLines {
        self.lines.get(&partner_id).cloned().unwrap_or_default()
    }

    pub fn price_of(
        &self,
        partner_id: Uuid,
        product_id: Uuid,
    ) -> Option<&ShareholderReferencePrice> {
        self.prices
            .iter()
            .find(|price| price.partner_id() == partner_id && price.product_id() == product_id)
    }
}

/// The sócio's position (ADR 0042 D8.3): read-only, computed at each request.
#[async_trait]
pub trait ShareholderRepository: Send + Sync {
    /// One read-only `REPEATABLE READ` read: the company's current sócios (`settings_shareholders`),
    /// all of them or only `partner_id` when it is one, and for each, at most `limit` lines of each
    /// list with the count and the total of every line; the current reference prices.
    async fn position(
        &self,
        company_id: Uuid,
        partner_id: Option<Uuid>,
        limit: usize,
    ) -> Result<PositionSnapshot, RepositoryError>;

    /// What is open of the receivables another company owes this one (a payment made for it, or a
    /// refund it kept), by that company; only above zero.
    async fn owed_by_companies(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, i128)>, RepositoryError>;

    /// The sócio chosen for each farm, in force or not.
    async fn farm_choices(&self, company_id: Uuid) -> Result<Vec<FarmChoice>, RepositoryError>;

    async fn price(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShareholderReferencePrice>, RepositoryError>;

    /// The latest price of that sócio and product, by `(created_at, id)`.
    async fn current_price(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<ShareholderReferencePrice>, RepositoryError>;

    async fn live_mark(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShareholderBillMark>, RepositoryError>;

    /// Every mark of the title, live and unmarked.
    async fn marks_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<ShareholderBillMark>, RepositoryError>;

    async fn live_mark_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Option<ShareholderBillMark>, RepositoryError>;
}
