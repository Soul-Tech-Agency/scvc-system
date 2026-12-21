use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_statement::ServiceStatement;
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::entities::waiver_shortfall_charge::{
    ShortfallReduction, WaiverShortfallCharge,
};
use crate::enterprise::entities::withdrawal::WaiverBalance;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::service_statement_status::ServiceStatementStatus;
use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

pub const NUMBER_KEY: &str = "service_contracts_number_key";
pub const NUMBER_SEQUENCE: &str = "finance.service_contracts_number_sequence";
pub const CONTRACT_VERSION: &str = "finance.service_contracts";
pub const LINKS_CHANGED: &str = "finance.service_ticket_links";
pub const WAIVER_LEVELING_CHANGED: &str = "finance.waiver_shortfall_charges";
pub const WAIVER_CHECK: &str = "service_contracts_waiver_check";
pub const WAIVER_START_CHECK: &str = "service_contracts_waiver_start_check";
pub const WAIVER_END_CHECK: &str = "service_contracts_waiver_end_check";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceContractFilter {
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub open: Option<bool>,
    pub number: Option<String>,
    pub signed: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceStatementFilter {
    pub service_contract_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
    pub status: Option<ServiceStatementStatus>,
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServiceContractUsage {
    pub links: i64,
    pub statements: i64,
    pub confirmed_statements: i64,
}

/// The contract's version compare-and-swap of a write that hangs on it (a link, an unlink, a
/// statement's confirm or reverse; ADR 0034 D5). `open_only` also refuses a closed contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceContractTouch {
    pub id: Uuid,
    pub company_id: Uuid,
    pub version: i64,
    pub open_only: bool,
}

/// A suggested category the first service contract register inserts when missing, with its own
/// `finance.category.register_defaults` record, written only when the row is inserted.
#[derive(Debug, Clone)]
pub struct SeededCategory {
    pub category: Category,
    pub action: ActionPerformed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShortfallChargeFilter {
    pub status: Option<ShortfallChargeStatus>,
    pub service_contract_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
}

/// A contract's measured and waived quantities, in grams (ADR 0034 D15.1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WaiverAmounts {
    pub measured: i64,
    pub waived: i64,
}

/// What a leveling read of one contract (ADR 0034 D15.6 step 3): the unit of work locks the
/// client's contracts of the product, re-reads both quantities, and refuses the commit with
/// `WAIVER_LEVELING_CHANGED` when they differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaiverGuard {
    pub company_id: Uuid,
    pub service_contract_id: Uuid,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub amounts: WaiverAmounts,
}

#[derive(Debug, Clone, Default)]
pub struct ServiceChanges {
    pub contracts: Vec<Stored<ServiceContract>>,
    pub suggested_numbers: Vec<Uuid>,
    pub seeded_categories: Vec<SeededCategory>,
    pub touched: Vec<ServiceContractTouch>,
    pub links: Vec<ServiceTicketLink>,
    pub unlinked: Vec<ServiceTicketLink>,
    pub measured: Vec<ServiceTicketLink>,
    pub waiver_guards: Vec<WaiverGuard>,
    pub shortfall_charges: Vec<Stored<WaiverShortfallCharge>>,
    pub shortfall_reductions: Vec<ShortfallReduction>,
    pub statements: Vec<Stored<ServiceStatement>>,
    pub removed_attachments: Vec<ContractAttachment>,
}

impl ServiceChanges {
    pub fn is_empty(&self) -> bool {
        self.contracts.is_empty()
            && self.touched.is_empty()
            && self.links.is_empty()
            && self.unlinked.is_empty()
            && self.measured.is_empty()
            && self.shortfall_charges.is_empty()
            && self.shortfall_reductions.is_empty()
            && self.statements.is_empty()
            && self.removed_attachments.is_empty()
    }
}

#[async_trait]
pub trait ServiceContractRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ServiceContract>, RepositoryError>;

    /// The contracts, removed ones included.
    async fn find_any(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ServiceContract>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ServiceContractFilter,
        page: &PageRequest,
    ) -> Result<Page<ServiceContract>, RepositoryError>;

    async fn number_taken(
        &self,
        company_id: Uuid,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    /// The highest `NNN/AAAA` sequence of that year among the company's service contracts,
    /// removed ones included.
    async fn highest_sequence(
        &self,
        company_id: Uuid,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError>;

    /// The contracts not removed, open or closed, of that client and product whose waiver
    /// window covers that date, in FIFO order (`created_at, id`), each with its remaining
    /// (ADR 0034 D15.1, D15.6).
    async fn waiver_balances(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
        on: NaiveDate,
    ) -> Result<Vec<WaiverBalance>, RepositoryError>;

    /// Each contract's measured and waived quantities (ADR 0034 D15.6); a contract of another
    /// company is left out.
    async fn waiver_amounts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, WaiverAmounts>, RepositoryError>;

    async fn shortfall_charge(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WaiverShortfallCharge>, RepositoryError>;

    /// The charges of those contracts, of any status.
    async fn shortfall_charges(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<WaiverShortfallCharge>, RepositoryError>;

    /// The company's charges by `created_at DESC, id DESC` (ADR 0034 D15.3, Reads).
    async fn list_shortfall_charges(
        &self,
        company_id: Uuid,
        filter: &ShortfallChargeFilter,
        page: &PageRequest,
    ) -> Result<Page<WaiverShortfallCharge>, RepositoryError>;

    /// The reductions of those charges by `created_at, id`.
    async fn shortfall_reductions(
        &self,
        company_id: Uuid,
        charge_ids: &[Uuid],
    ) -> Result<Vec<ShortfallReduction>, RepositoryError>;

    async fn usage(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<ServiceContractUsage, RepositoryError>;

    /// The links of those tickets, of any service contract of the company.
    async fn links_of_tickets(
        &self,
        company_id: Uuid,
        ticket_ids: &[Uuid],
    ) -> Result<Vec<ServiceTicketLink>, RepositoryError>;

    /// The contract's links by `(created_at, id)`; `billed` filters by `statement_id`.
    async fn links(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        billed: Option<bool>,
        page: &PageRequest,
    ) -> Result<Page<ServiceTicketLink>, RepositoryError>;

    /// The contract's first `limit` links by `(created_at, id)`, of one billed state.
    async fn first_links(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        billed: bool,
        limit: usize,
    ) -> Result<Vec<ServiceTicketLink>, RepositoryError>;

    async fn statement(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ServiceStatement>, RepositoryError>;

    /// The statements, issued_on DESC, id DESC.
    async fn statements(
        &self,
        company_id: Uuid,
        filter: &ServiceStatementFilter,
        page: &PageRequest,
    ) -> Result<Page<ServiceStatement>, RepositoryError>;

    /// The `Confirmed` statements of those contracts.
    async fn confirmed_statements(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ServiceStatement>, RepositoryError>;

    /// The numbers of those contracts, removed ones included.
    async fn numbers(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError>;

    /// The distinct `(partner_id, product_id)` of the company's contracts neither closed nor
    /// removed (ADR 0034 D14).
    async fn open_client_products(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError>;
}
