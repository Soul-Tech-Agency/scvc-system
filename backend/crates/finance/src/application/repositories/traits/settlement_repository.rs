use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_credit::{PartnerCredit, PartnerCreditMove};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettlementFilter {
    pub title_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub period: DatePeriod,
    /// Without what pays a payroll bill, nor one between companies of a payroll payment (#158).
    pub hide_pay: bool,
}

/// #140 A16.7: a category's live payables with a live `creditor_forgave` amount above 0 (`count`)
/// and the sum of those amounts in cents (`amount`); both 0 when there are none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForgivenPayables {
    pub count: i64,
    pub amount: i64,
}

/// A "Não cobrar" offset (`not_charged`, `creditor_forgave`, `intercompany_not_charged`), live or
/// reversed, with its settlements on the titles asked for, removed ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotChargedOfTitles {
    pub offset: Offset,
    pub settlements: Vec<Settlement>,
    /// The broker's commission was taken back with it.
    pub commission_reversed: bool,
}

/// What settled one installment without money: `amount`, the live "Não cobrar" share
/// (`not_charged`, `creditor_forgave`, `intercompany_not_charged`), and `reversed`, what a
/// `reversal` took from it. Amounts only, no reason and no author.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotChargedShare {
    pub title_id: Uuid,
    pub installment_number: i16,
    pub amount: i64,
    pub reversed: i64,
    /// The live `encontro` share; never part of `amount`.
    pub encontro: i64,
    /// The live share a contract's advance settled; never part of `amount`.
    pub advance: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayableAuthor {
    /// Who entered the payable also recorded the encontro.
    Same,
    Different,
    /// Written before the author was recorded.
    Unknown,
    System,
    Integration,
}

impl PayableAuthor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Different => "different",
            Self::Unknown => "unknown",
            Self::System => "system",
            Self::Integration => "integration",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EncontroStatus {
    Live,
    Reversed,
    #[default]
    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EncontroFilter {
    pub period: DatePeriod,
    pub partner_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub payable_created_by: Option<Uuid>,
    pub payable_author: Option<PayableAuthor>,
    pub status: EncontroStatus,
    /// Leaves out every encontro with a payroll title on either side.
    pub hide_payroll: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroLineSide {
    pub title_id: Uuid,
    pub description: String,
    pub installment_number: i16,
}

/// One "Encontro de contas", live or reversed, with its two accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncontroLine {
    pub offset_id: Uuid,
    pub settled_on: NaiveDate,
    pub amount: i64,
    pub reason: Option<String>,
    pub partner_id: Option<Uuid>,
    pub payable: EncontroLineSide,
    pub receivable: EncontroLineSide,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub payable_created_by_kind: Option<String>,
    /// The member, of a payable a user or the assistant entered.
    pub payable_created_by: Option<Uuid>,
    pub payable_created_at: DateTime<Utc>,
    pub reversed_at: Option<DateTime<Utc>>,
    pub reversed_by: Option<Uuid>,
    pub reversal_reason: Option<String>,
}

/// A customer's credit and the reversed payment it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerCreditLine {
    pub credit: PartnerCredit,
    pub title_id: Uuid,
    pub title_description: String,
    pub settled_on: NaiveDate,
    pub reason: Option<String>,
    /// What was used or returned of it, oldest first, undone ones included.
    pub moves: Vec<CreditMoveLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditMoveLine {
    pub entry: PartnerCreditMove,
    /// The bill a use paid; `None` of a return.
    pub title: Option<(Uuid, String)>,
}

impl PartnerCreditLine {
    pub fn balance(&self) -> i64 {
        let moved: i64 = self
            .moves
            .iter()
            .filter(|used| used.entry.is_live())
            .map(|used| used.entry.amount)
            .sum();
        self.credit.amount - moved
    }
}

#[async_trait]
pub trait SettlementRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Settlement>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError>;

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError>;

    /// The title's payments reversed since, the first reversed first. An offset has no money to
    /// go back.
    async fn reversed_payments(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError>;

    async fn of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError>;

    /// ADR 0048 D3.4: whether any settlement of the title, live or reversed, belongs to an offset
    /// of a purpose other than `barter`.
    async fn has_offset_history(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Every settlement, reversed ones included, of the `encontro` offsets that touch the title.
    async fn encontros_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError>;

    /// Whether any of the titles has a live settlement of a live `encontro` offset.
    async fn has_live_encontro(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError>;

    /// #140 A11.2: whether any of the titles has a live settlement of a live `not_charged` or
    /// `creditor_forgave` offset.
    async fn has_live_not_charged(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError>;

    /// The sum of the title's live settlements of live `not_charged` or `creditor_forgave`
    /// offsets.
    async fn live_not_charged_amount(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<i64, RepositoryError>;

    /// #140 A16.7: the live forgiven payables of the category (live settlements of live
    /// `creditor_forgave` offsets on live payables), read without locking.
    async fn forgiven_payables(
        &self,
        company_id: Uuid,
        category_id: Uuid,
    ) -> Result<ForgivenPayables, RepositoryError>;

    /// #140 A2.6: the live "Não cobrar" and reversed shares of the titles' installments, in one
    /// read.
    async fn not_charged_shares(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<NotChargedShare>, RepositoryError>;

    /// #140 A2.6: every "Não cobrar" offset with a settlement on one of the titles, oldest first.
    async fn not_charged_of_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<NotChargedOfTitles>, RepositoryError>;

    async fn offset(&self, company_id: Uuid, id: Uuid) -> Result<Option<Offset>, RepositoryError>;

    async fn offsets(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<Offset>, RepositoryError>;

    async fn offsets_of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError>;

    async fn offsets_of_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError>;

    /// Newest first: `settled_on`, then `created_at`, then the id.
    async fn encontros(
        &self,
        company_id: Uuid,
        filter: &EncontroFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<EncontroLine>, RepositoryError>;

    async fn count_encontros(
        &self,
        company_id: Uuid,
        filter: &EncontroFilter,
    ) -> Result<i64, RepositoryError>;

    /// The credits kept from the partner's reversed payments, oldest first.
    async fn partner_credits(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerCreditLine>, RepositoryError>;

    async fn partner_credit(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerCreditLine>, RepositoryError>;

    /// What is left of the company's customer credits together.
    async fn open_partner_credits(&self, company_id: Uuid) -> Result<i64, RepositoryError>;

    /// The members who recorded an encontro or entered its payable.
    async fn encontro_authors(
        &self,
        company_id: Uuid,
        hide_payroll: bool,
    ) -> Result<Vec<Uuid>, RepositoryError>;
}
