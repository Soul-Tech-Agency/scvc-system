use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{DomainError, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::usecases::reversal::UNDONE_LEFT_ZERO_ACTIVE;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

/// Who inserted the title; a title with none was written before this or by the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleAuthor {
    User(Uuid),
    /// The assistant, at this member's request.
    Assistant(Uuid),
    Integration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleStatusFilter {
    Open,
    Overdue,
    Settled,
    /// Closed only by "Não cobrar" (#140 W-8 (a)); `Settled` leaves these out.
    NotCharged,
    /// "Estornado": closed only by a reversal; `Settled` leaves these out too.
    Reversed,
}

impl std::str::FromStr for TitleStatusFilter {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "open" => Ok(TitleStatusFilter::Open),
            "overdue" => Ok(TitleStatusFilter::Overdue),
            "settled" => Ok(TitleStatusFilter::Settled),
            "not_charged" => Ok(TitleStatusFilter::NotCharged),
            "reversed" => Ok(TitleStatusFilter::Reversed),
            _ => Err(DomainError::Invalid {
                field: "status",
                message: "Situação inválida: use open, overdue, settled, not_charged ou reversed."
                    .to_string(),
            }),
        }
    }
}

/// `receipt=with|without` and `invoice=with|without` (ADR 0016 Decision 3, Amendment 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    With,
    Without,
}

impl std::str::FromStr for Presence {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "with" => Ok(Presence::With),
            "without" => Ok(Presence::Without),
            _ => Err(DomainError::Invalid {
                field: "receipt",
                message: "Use with ou without.".to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TitleFilter {
    pub kind: Option<TitleKind>,
    pub partner_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub status: Option<TitleStatusFilter>,
    pub due: DatePeriod,
    pub origin: Option<TitleOriginKind>,
    pub origin_id: Option<Uuid>,
    pub planting_id: Option<Uuid>,
    pub machine_id: Option<Uuid>,
    /// Derived from the documents, Folha-restricted ones included (ADR 0016 Decision 9).
    pub receipt: Option<Presence>,
    pub invoice: Option<Presence>,
    pub mismatch: bool,
    /// `Some(false)` leaves payroll titles out (the "Vincular também a" picker of a member
    /// without Folha); `Some(true)` keeps only them.
    pub payroll: Option<bool>,
    /// Searches the description, case-insensitively (bound as `$15`).
    pub q: Option<String>,
    /// `q` finds a bill of a payroll payment between companies only by `PAYROLL_LINE`, the text
    /// who can't see the payroll reads in it.
    pub hide_payroll: bool,
    /// Leaves out the payroll bills and those of a payroll payment between companies, for who may
    /// not see each person's pay (#158).
    pub hide_pay: bool,
    /// Only the titles with a live "Não cobrar" (#140 A2.6).
    pub not_charged: bool,
    /// Only the titles an encontro accepts (ADR 0048 D2.2): no payroll, withheld tax,
    /// inter-company, monthly withholding or "Pago em nome do sócio" mark. Used with
    /// `partner_id`: something open is between the company and that partner, by
    /// `Title::creditor_of`.
    pub offsettable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitlePage {
    pub items: Vec<Title>,
    pub total: i64,
    pub open_amount: i64,
    pub overdue_amount: i64,
}

#[async_trait]
pub trait TitleRepository: Send + Sync {
    async fn author(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TitleAuthor>, RepositoryError>;

    /// The known authors of the titles; one with none is left out.
    async fn authors(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, TitleAuthor>, RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError>;

    async fn find_any(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError>;

    /// The payable of an employee payment, removed ones included (a canceled payment keeps its
    /// payable's id for the audit and for `staff`'s ledger).
    async fn find_employee_payment_title_any(
        &self,
        company_id: Uuid,
        payment_id: Uuid,
    ) -> Result<Option<Title>, RepositoryError>;

    /// The active titles of the operations: neither removed nor reversed.
    async fn by_origins(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<Vec<Title>, RepositoryError>;

    /// As `by_origins` with the reversed ones, by `origin_seq` (ADR 0037 R2 §14.2).
    async fn by_origins_with_history(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<Vec<Title>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<TitlePage, RepositoryError>;

    /// Of these records of the company, whatever they are, the ones that show a person's pay: the
    /// rule of `find_payroll_among` (#158).
    async fn payroll_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    /// `UNDONE_LEFT_ZERO_ACTIVE`, which the tests turn on.
    fn undone_left_zero(&self) -> bool {
        UNDONE_LEFT_ZERO_ACTIVE
    }

    /// Of these bills, the ones of an operation undone after a part of them was settled: what is
    /// left of them nobody owes. A fixation's bill counts only when every load it priced was undone,
    /// and one owed to who paid it never does. Empty until `UNDONE_LEFT_ZERO_ACTIVE`.
    async fn undone_bills(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    async fn origin_statuses(
        &self,
        company_id: Uuid,
        origins: &[TitleOrigin],
    ) -> Result<HashMap<Uuid, String>, RepositoryError>;
}
